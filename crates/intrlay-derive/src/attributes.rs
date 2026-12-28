use std::collections::{BTreeMap, BTreeSet};

pub use intrlay_schema::annotations::Scope;
use intrlay_schema::{Exposure, Language, TargetOptions, ViewOptions, annotations};
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Expr, LitInt, LitStr, Path, Type, WherePredicate};

#[derive(Default)]
pub struct Attributes {
    pub name: Option<String>,
    pub remote: Option<Type>,
    pub from: Option<Path>,
    pub validate: Option<Path>,
    pub with: Option<Type>,
    pub getter: Option<Path>,
    pub tag: Option<Expr>,
    pub alignment: usize,
    targets: BTreeMap<Language, TargetOptions>,
    pub runtime: Option<Path>,
    pub bounds: Option<Vec<WherePredicate>>,
    pub no_field_bounds: bool,
    pub transparent: bool,
    /// The adapter author proves the source's initialized bytes match its wire layout.
    pub native_layout: Option<Expr>,
}

impl Attributes {
    pub fn parse(attributes: &[Attribute], scope: Scope) -> syn::Result<Self> {
        let mut options = Self {
            alignment: 1,
            ..Self::default()
        };
        let mut seen = BTreeSet::new();
        let mut common = TargetOptions::default();
        for attribute in attributes {
            if attribute.path().is_ident("repr") {
                attribute.parse_nested_meta(|meta| {
                    if meta.path.is_ident("align") {
                        let content;
                        syn::parenthesized!(content in meta.input);
                        options.alignment = options
                            .alignment
                            .max(content.parse::<LitInt>()?.base10_parse()?);
                    } else if meta.path.is_ident("packed") {
                        return Err(
                            meta.error("packed records cannot provide aligned TypedArray access")
                        );
                    }
                    Ok(())
                })?;
            }
            if !attribute.path().is_ident("intrlay") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                let key = option_name(&meta)?;
                if key == "unsafe" {
                    check_scope(&meta, &key, scope)?;
                    options.native_layout = Some(parse_native_layout(&meta, &mut seen)?);
                    return Ok(());
                }
                if let Some(language) = annotations::language(&key) {
                    let target = options.targets.entry(language).or_default();
                    return meta.parse_nested_meta(|child| {
                        parse_binding(&child, target, scope, Some(language))
                    });
                }
                if matches!(key.as_str(), "name" | "project" | "generate" | "accessors" | "view") {
                    return parse_binding(&meta, &mut common, scope, None);
                }
                check_scope(&meta, &key, scope)?;
                unique(&meta, &key, &mut seen)?;
                match key.as_str() {
                    "remote" => options.remote = Some(meta.value()?.parse()?),
                    "from" => options.from = Some(meta.value()?.parse()?),
                    "validate" => options.validate = Some(meta.value()?.parse()?),
                    "with" => options.with = Some(meta.value()?.parse()?),
                    "getter" => options.getter = Some(meta.value()?.parse()?),
                    "tag" => options.tag = Some(meta.value()?.parse()?),
                    "crate" => options.runtime = Some(meta.value()?.parse::<LitStr>()?.parse()?),
                    "bound" => {
                        let value = meta.value()?.parse::<LitStr>()?;
                        let parser = syn::punctuated::Punctuated::<WherePredicate, syn::Token![,]>::parse_terminated;
                        options.bounds = Some(value.parse_with(parser)?.into_iter().collect());
                    }
                    "no_field_bounds" => options.no_field_bounds = true,
                    "transparent" => options.transparent = true,
                    _ => return Err(meta.error("unknown intrlay attribute")),
                }
                Ok(())
            })?;
        }
        annotations::resolve_targets(&common, &mut options.targets);
        options.name = common.name;
        options.check_consistency()?;
        Ok(options)
    }

    fn check_consistency(&self) -> syn::Result<()> {
        if !self.alignment.is_power_of_two() {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "alignment must be a power of two",
            ));
        }
        if self.from.is_some() && self.remote.is_none() {
            return Err(syn::Error::new_spanned(
                &self.from,
                "from requires a remote type",
            ));
        }
        if self.validate.is_some() && self.remote.is_none() {
            return Err(syn::Error::new_spanned(
                &self.validate,
                "validate requires a remote type",
            ));
        }
        if self.no_field_bounds && self.bounds.is_some() {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "bound replaces inferred bounds; do not combine it with no_field_bounds",
            ));
        }
        Ok(())
    }

    pub fn targets(&self, runtime: &Path) -> TokenStream {
        let entries = self.targets.iter().map(|(variant, target)| {
            let language = syn::Ident::new(&format!("{variant:?}"), proc_macro2::Span::call_site());
            let exposure = exposure_tokens(target.exposure, runtime);
            let getters = optional_bool(target.generate_getters);
            let mutators = optional_bool(target.generate_setters);
            let rebind = optional_bool(target.generate_rebind);
            let components = optional_bool(target.generate_component_accessors);
            let ranges = optional_bool(target.generate_byte_range_accessors);
            let values = optional_bool(target.generate_value_accessors);
            let create = optional_bool(target.create);
            let name = target.name.as_ref();
            let view = target.view.as_ref();
            let view = view.map_or_else(
                || quote!(::core::option::Option::None),
                |view| {
                    let view = view_tokens(view, runtime);
                    quote!(::core::option::Option::Some(#view))
                },
            );
            let name = name.map_or_else(
                || quote!(::core::option::Option::None),
                |name| quote!(::core::option::Option::Some(#name.into())),
            );
            quote!((
                #runtime::schema::Language::#language,
                #runtime::schema::TargetOptions {
                    name: #name,
                    exposure: #exposure,
                    generate_getters: #getters,
                    generate_setters: #mutators,
                    generate_rebind: #rebind,
                    generate_component_accessors: #components,
                    generate_byte_range_accessors: #ranges,
                    generate_value_accessors: #values,
                    create: #create,
                    view: #view,
                }
            ))
        });
        quote!(::std::collections::BTreeMap::from([#(#entries),*]))
    }

    pub fn create(&self) -> bool {
        self.targets
            .get(&Language::Rust)
            .and_then(|api| api.create)
            .unwrap_or(true)
    }

    pub fn rust_name(&self) -> Option<&str> {
        self.targets
            .get(&Language::Rust)
            .and_then(|api| api.name.as_deref())
    }
}

fn parse_binding(
    meta: &syn::meta::ParseNestedMeta<'_>,
    target: &mut TargetOptions,
    scope: Scope,
    language: Option<Language>,
) -> syn::Result<()> {
    let key = option_name(meta)?;
    match key.as_str() {
        "name" => {
            if target.name.is_some() {
                return Err(meta.error("duplicate or conflicting name option"));
            }
            target.name = Some(meta.value()?.parse::<LitStr>()?.value());
        }
        "project" => {
            if language.is_some() {
                return Err(
                    meta.error("project is a common option; place it outside the language scope")
                );
            }
            check_scope(meta, &key, scope)?;
            if target.exposure.is_some() {
                return Err(meta.error("duplicate or conflicting project option"));
            }
            let value = meta.value()?.parse::<LitStr>()?;
            target.exposure = Some(
                annotations::projection(&value.value())
                    .map_err(|message| syn::Error::new(value.span(), message))?,
            );
        }
        "generate" | "accessors" | "view" => {
            parse_group(meta, target, scope, language, &key)?;
        }
        _ => return Err(meta.error("expected name, generate(...), accessors(...), or view(...)")),
    }
    Ok(())
}

/// Normalize nested Rust groups to the same paths as the C++ frontend.
fn parse_group(
    meta: &syn::meta::ParseNestedMeta<'_>,
    target: &mut TargetOptions,
    scope: Scope,
    language: Option<Language>,
    path: &str,
) -> syn::Result<()> {
    let mut empty = true;
    meta.parse_nested_meta(|child| {
        empty = false;
        let key = option_name(&child)?;
        let nested = format!("{path}.{key}");
        if child.input.peek(syn::token::Paren) {
            return parse_group(&child, target, scope, language, &nested);
        }
        let value = child.value()?.parse::<syn::LitBool>()?.value;
        annotations::set_flag(target, scope, language, &nested, value)
            .map_err(|message| child.error(message))
    })?;
    if empty {
        return Err(meta.error(format!("empty {path} group")));
    }
    Ok(())
}

fn exposure_tokens(exposure: Option<Exposure>, runtime: &Path) -> TokenStream {
    let value = match exposure {
        None => return quote!(::core::option::Option::None),
        Some(Exposure::Fields) => quote!(#runtime::schema::Exposure::Fields),
        Some(Exposure::Flatten) => quote!(#runtime::schema::Exposure::Flatten),
        Some(Exposure::TypedArray(scalar)) => {
            let scalar = syn::Ident::new(&format!("{scalar:?}"), proc_macro2::Span::call_site());
            quote!(#runtime::schema::Exposure::TypedArray(#runtime::schema::Scalar::#scalar))
        }
    };
    quote!(::core::option::Option::Some(#value))
}

fn view_tokens(view: &ViewOptions, runtime: &Path) -> TokenStream {
    let getters = optional_bool(view.generate_getters);
    let setters = optional_bool(view.generate_setters);
    let rebind = optional_bool(view.generate_rebind);
    let components = optional_bool(view.generate_component_accessors);
    let ranges = optional_bool(view.generate_byte_range_accessors);
    let values = optional_bool(view.generate_value_accessors);
    let indexed_fields = optional_bool(view.indexed_fields);
    let element_getter = optional_bool(view.element_getter);
    let elements = view.elements.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |elements| {
            let elements = view_tokens(elements, runtime);
            quote!(::core::option::Option::Some(::std::boxed::Box::new(#elements)))
        },
    );
    quote!(#runtime::schema::ViewOptions {
        generate_getters: #getters,
        generate_setters: #setters,
        generate_rebind: #rebind,
        generate_component_accessors: #components,
        generate_byte_range_accessors: #ranges,
        generate_value_accessors: #values,
        indexed_fields: #indexed_fields,
        element_getter: #element_getter,
        elements: #elements,
    })
}

fn option_name(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<String> {
    meta.path
        .get_ident()
        .map(ToString::to_string)
        .ok_or_else(|| meta.error("expected an Intrlay option name"))
}

fn unique(
    meta: &syn::meta::ParseNestedMeta<'_>,
    key: &str,
    seen: &mut BTreeSet<String>,
) -> syn::Result<()> {
    if !seen.insert(key.into()) {
        return Err(meta.error(format!("duplicate or conflicting {key} option")));
    }
    Ok(())
}

fn check_scope(meta: &syn::meta::ParseNestedMeta<'_>, key: &str, scope: Scope) -> syn::Result<()> {
    let valid = match key {
        "crate" | "bound" | "no_field_bounds" | "remote" | "from" | "validate" | "transparent"
        | "unsafe" => scope == Scope::Container,
        "with" | "getter" => scope == Scope::Field,
        "tag" => scope == Scope::Variant,
        "project" => scope != Scope::Variant,
        _ => true,
    };
    if !valid {
        return Err(meta.error(format!(
            "{key} is not supported at this annotation location"
        )));
    }
    Ok(())
}

fn optional_bool(value: Option<bool>) -> TokenStream {
    value.map_or_else(
        || quote!(::core::option::Option::None),
        |value| quote!(::core::option::Option::Some(#value)),
    )
}

pub fn documentation(attributes: &[Attribute]) -> String {
    attributes
        .iter()
        .filter_map(|attribute| {
            if !attribute.path().is_ident("doc") {
                return None;
            }
            let syn::Meta::NameValue(value) = &attribute.meta else {
                return None;
            };
            let Expr::Lit(value) = &value.value else {
                return None;
            };
            let syn::Lit::Str(value) = &value.lit else {
                return None;
            };
            let value = value.value();
            let lines = value.lines().collect::<Vec<_>>();
            let decorated = lines.len() > 1
                && lines
                    .iter()
                    .skip(1)
                    .filter(|line| !line.trim().is_empty())
                    .all(|line| line.trim_start().starts_with('*'));
            Some(
                lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| {
                        let line = if decorated && index > 0 {
                            line.trim_start().strip_prefix('*').unwrap_or(line)
                        } else {
                            line
                        };
                        line.strip_prefix(' ').unwrap_or(line)
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn with_documentation(text: &str, note: &str) -> String {
    if text.is_empty() {
        note.into()
    } else {
        format!("{text}\n\n{note}")
    }
}

fn parse_native_layout(
    meta: &syn::meta::ParseNestedMeta<'_>,
    seen: &mut BTreeSet<String>,
) -> syn::Result<Expr> {
    let mut expression = None;
    meta.parse_nested_meta(|proof| {
        if !proof.path.is_ident("native_layout") {
            return Err(proof.error("expected native_layout"));
        }
        unique(&proof, "native_layout", seen)?;
        expression = Some(if proof.input.peek(syn::Token![=]) {
            proof.value()?.parse()?
        } else {
            syn::parse_quote!(true)
        });
        Ok(())
    })?;
    expression.ok_or_else(|| meta.error("expected native_layout"))
}

#[cfg(test)]
mod tests {
    use super::{Attributes, Scope};

    #[test]
    fn view_configuration_rejects_unsupported_and_duplicate_options() {
        for invalid in [
            syn::parse_quote!(#[intrlay(generate_getters = true)]),
            syn::parse_quote!(#[intrlay(create = false)]),
            syn::parse_quote!(#[intrlay(project = "indexed_only")]),
            syn::parse_quote!(#[intrlay(project = "indexed")]),
            syn::parse_quote!(#[intrlay(view(generate(create = false)))]),
            syn::parse_quote!(#[intrlay(view(indexed_fields = true), view(indexed_fields = false))]),
            syn::parse_quote!(#[intrlay(accessors(element_getter = false))]),
            syn::parse_quote!(#[intrlay(view(project = "f32"))]),
            syn::parse_quote!(#[intrlay(view(generate(setters = false, setters = true)))]),
            syn::parse_quote!(#[intrlay(view(elements(generate(getters = false, getters = true))))]),
            syn::parse_quote!(#[intrlay(rust(view(generate(getters = false))))]),
            syn::parse_quote!(#[intrlay(cpp(view(generate(setters = false))))]),
            syn::parse_quote!(#[intrlay(csharp(view(accessors(value = false))))]),
        ] {
            assert!(Attributes::parse(&[invalid], Scope::Field).is_err());
        }
    }

    #[test]
    fn native_layout_proofs_are_explicit_container_annotations() -> syn::Result<()> {
        let proof = syn::parse_quote!(#[intrlay(unsafe(native_layout))]);
        assert!(
            Attributes::parse(std::slice::from_ref(&proof), Scope::Container)?
                .native_layout
                .is_some()
        );
        for scope in [Scope::Field, Scope::Variant] {
            assert!(Attributes::parse(std::slice::from_ref(&proof), scope).is_err());
        }
        for invalid in [
            syn::parse_quote!(#[intrlay(native_layout)]),
            syn::parse_quote!(#[intrlay(unsafe())]),
            syn::parse_quote!(#[intrlay(unsafe(other))]),
            syn::parse_quote!(#[intrlay(unsafe(native_layout, native_layout))]),
        ] {
            assert!(Attributes::parse(&[invalid], Scope::Container).is_err());
        }
        assert!(Attributes::parse(&[proof.clone(), proof], Scope::Container).is_err());
        let conditional =
            syn::parse_quote!(#[intrlay(unsafe(native_layout = Child::NATIVE_LAYOUT))]);
        assert!(
            Attributes::parse(&[conditional], Scope::Container)?
                .native_layout
                .is_some()
        );
        Ok(())
    }
}
