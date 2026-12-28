//! Common binding options for source frontends. Rust nested attributes and
//! C++ dotted annotations resolve to the same option paths before validation.

use std::collections::BTreeMap;

use crate::{Exposure, Language, Scalar, TargetOptions};

/// Location of a binding option in a source declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// A record or an enum.
    Container,
    /// A variant and its payload fields.
    Variant,
    /// A named or positional field.
    Field,
}

const LANGUAGES: [(&str, Language); 6] = [
    ("rust", Language::Rust),
    ("cpp", Language::Cpp),
    ("typescript", Language::TypeScript),
    ("csharp", Language::CSharp),
    ("python", Language::Python),
    ("dart", Language::Dart),
];

/// Resolves a target prefix in a source annotation.
#[must_use]
pub fn language(name: &str) -> Option<Language> {
    LANGUAGES
        .iter()
        .find_map(|&(key, language)| (key == name).then_some(language))
}

/// Parses a common representation. Collection operations are configured on views.
///
/// # Errors
/// Returns an error for an unknown projection or a non-numeric lane type.
pub fn projection(value: &str) -> Result<Exposure, String> {
    Ok(match value {
        "fields" => Exposure::Fields,
        "flatten" => Exposure::Flatten,
        _ => Exposure::TypedArray(match value {
            "i8" => Scalar::I8,
            "u8" => Scalar::U8,
            "i16" => Scalar::I16,
            "u16" => Scalar::U16,
            "i32" => Scalar::I32,
            "u32" => Scalar::U32,
            "i64" => Scalar::I64,
            "u64" => Scalar::U64,
            "f32" => Scalar::F32,
            "f64" => Scalar::F64,
            _ => {
                return Err(format!(
                    "unsupported projection: {value}; expected fields, flatten, or a numeric scalar (i8, u8, i16, u16, i32, u32, i64, u64, f32, f64)"
                ));
            }
        }),
    })
}

/// Assigns a boolean leaf of a binding annotation. Repeated groups may add
/// distinct leaves, but the same leaf cannot be specified twice at one scope.
///
/// # Errors
/// Returns an error for an unknown, duplicate, or out-of-scope option.
pub fn set_flag(
    target: &mut TargetOptions,
    scope: Scope,
    language: Option<Language>,
    key: &str,
    value: bool,
) -> Result<(), String> {
    if key != "generate.create" && language.is_some_and(|lang| !lang.supports_accessor_generation())
    {
        return Err(
            "accessor generation options apply only to typescript, python, and dart".into(),
        );
    }
    let destination = if let Some(mut path) = key.strip_prefix("view.") {
        let mut view = target.view.get_or_insert_default();
        while let Some(rest) = path.strip_prefix("elements.") {
            view = view.elements.get_or_insert_default();
            path = rest;
        }
        match path {
            "generate.getters" => &mut view.generate_getters,
            "generate.setters" => &mut view.generate_setters,
            "generate.rebind" => &mut view.generate_rebind,
            "accessors.components" => &mut view.generate_component_accessors,
            "accessors.byte_range" => &mut view.generate_byte_range_accessors,
            "accessors.value" => &mut view.generate_value_accessors,
            "indexed_fields" => &mut view.indexed_fields,
            "element_getter" => &mut view.element_getter,
            _ => return Err(format!("unknown Intrlay view option: {key}")),
        }
    } else {
        match key {
            "generate.create" if scope != Scope::Container => {
                return Err("generate.create is only supported on a type".into());
            }
            "accessors.components" | "accessors.byte_range" if scope == Scope::Variant => {
                return Err(format!("{key} is not supported on a variant"));
            }
            "generate.create" => &mut target.create,
            "generate.getters" => &mut target.generate_getters,
            "generate.setters" => &mut target.generate_setters,
            "generate.rebind" => &mut target.generate_rebind,
            "accessors.components" => &mut target.generate_component_accessors,
            "accessors.byte_range" => &mut target.generate_byte_range_accessors,
            "accessors.value" => &mut target.generate_value_accessors,
            _ => return Err(format!("unknown Intrlay option: {key}")),
        }
    };
    if destination.is_some() {
        return Err(format!("duplicate or conflicting {key} option"));
    }
    *destination = Some(value);
    Ok(())
}

/// Applies common defaults before target overrides, regardless of source order.
/// Only reference-type targets need projections or accessor generation controls.
pub fn resolve_targets(common: &TargetOptions, targets: &mut BTreeMap<Language, TargetOptions>) {
    for (_, language) in LANGUAGES {
        let target = targets.entry(language).or_default();
        target.name = target.name.take().or_else(|| common.name.clone());
        target.create = target.create.or(common.create);
        if language.supports_accessor_generation() {
            target.exposure = common.exposure;
            target.generate_getters = target.generate_getters.or(common.generate_getters);
            target.generate_setters = target.generate_setters.or(common.generate_setters);
            target.generate_rebind = target.generate_rebind.or(common.generate_rebind);
            target.generate_component_accessors = target
                .generate_component_accessors
                .or(common.generate_component_accessors);
            target.generate_byte_range_accessors = target
                .generate_byte_range_accessors
                .or(common.generate_byte_range_accessors);
            target.generate_value_accessors = target
                .generate_value_accessors
                .or(common.generate_value_accessors);
            if let Some(defaults) = &common.view {
                let mut view = defaults.clone();
                if let Some(specific) = &target.view {
                    view.override_with(specific);
                }
                target.view = Some(view);
            }
        }
    }
    targets.retain(|_, options| *options != TargetOptions::default());
}
