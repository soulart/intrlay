use std::collections::{BTreeMap, BTreeSet};

use clang::{Entity, EntityKind};
use intrlay_schema::{
    Language, TargetOptions,
    annotations::{self, Scope},
};

use crate::FrontendError;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Annotation {
    pub export: bool,
    pub name: Option<String>,
    pub alignment: Option<usize>,
    pub targets: BTreeMap<Language, TargetOptions>,
    pub transparent: bool,
    pub alternatives: BTreeMap<usize, String>,
}

impl Annotation {
    pub fn parse(entity: Entity<'_>) -> Result<Self, FrontendError> {
        let annotations: Vec<_> = entity
            .get_children()
            .into_iter()
            .filter(|child| child.get_kind() == EntityKind::AnnotateAttr)
            .filter_map(|attribute| attribute.get_display_name())
            .collect();
        Self::parse_text(annotations.iter().map(String::as_str), entity.get_kind())
    }

    fn parse_text<'a>(
        texts: impl Iterator<Item = &'a str>,
        scope: EntityKind,
    ) -> Result<Self, FrontendError> {
        let mut result = Self::default();
        let mut common = TargetOptions::default();
        let mut seen = BTreeSet::new();
        for text in texts {
            let Some(text) = text.strip_prefix("intrlay:") else {
                continue;
            };
            result.export = true;
            for option in split_options(text)? {
                if let Some(arguments) = option
                    .strip_prefix("alternative")
                    .and_then(|text| text.trim_start().strip_prefix('('))
                {
                    result.parse_alternative(arguments, scope)?;
                    continue;
                }
                let (key, value) = option
                    .split_once('=')
                    .map_or((option, "true"), |(key, value)| {
                        (key.trim(), value.trim().trim_matches('"'))
                    });
                let (language, key) = option_key(key)?;
                let binding_scope = match scope {
                    EntityKind::TypeAliasDecl | EntityKind::TypedefDecl
                        if key != "name" || language.is_some() =>
                    {
                        return Err(FrontendError(format!("{key} is not supported on an alias")));
                    }
                    EntityKind::FieldDecl => Scope::Field,
                    EntityKind::EnumConstantDecl => Scope::Variant,
                    _ => Scope::Container,
                };
                if !seen.insert((language, key.to_owned())) {
                    return Err(FrontendError(format!(
                        "duplicate or conflicting {key} annotation"
                    )));
                }
                if language.is_none() {
                    match key {
                        "name" => result.name = Some(value.into()),
                        "align" if binding_scope == Scope::Container => {
                            let alignment: usize = value.parse().map_err(|error| {
                                FrontendError(format!("invalid alignment: {error}"))
                            })?;
                            if !alignment.is_power_of_two() {
                                return Err(FrontendError(
                                    "alignment must be a power of two".into(),
                                ));
                            }
                            result.alignment = Some(alignment);
                            continue;
                        }
                        "transparent"
                            if binding_scope == Scope::Container
                                && scope != EntityKind::EnumDecl =>
                        {
                            result.transparent = boolean(value)?;
                            continue;
                        }
                        _ => {}
                    }
                }
                let target = if let Some(language) = language {
                    result.targets.entry(language).or_default()
                } else {
                    &mut common
                };
                match key {
                    "name" => target.name = Some(value.into()),
                    "project" if language.is_some() => {
                        return Err(FrontendError(
                            "project is a common option; omit the language prefix".into(),
                        ));
                    }
                    "project" if binding_scope != Scope::Variant => {
                        target.exposure =
                            Some(annotations::projection(value).map_err(FrontendError)?);
                    }
                    _ => {
                        annotations::set_flag(
                            target,
                            binding_scope,
                            language,
                            key,
                            boolean(value)?,
                        )
                        .map_err(FrontendError)?;
                    }
                }
            }
        }
        annotations::resolve_targets(&common, &mut result.targets);
        Ok(result)
    }

    fn parse_alternative(
        &mut self,
        arguments: &str,
        scope: EntityKind,
    ) -> Result<(), FrontendError> {
        if !matches!(scope, EntityKind::TypeAliasDecl | EntityKind::TypedefDecl) {
            return Err(FrontendError(
                "alternative names must be declared on a std::variant alias".into(),
            ));
        }
        let arguments = arguments
            .strip_suffix(')')
            .ok_or_else(|| FrontendError("unterminated alternative annotation".into()))?;
        let arguments = split_options(arguments)?;
        let [index, name] = arguments.as_slice() else {
            return Err(FrontendError(
                "expected alternative(index, name = \"Name\")".into(),
            ));
        };
        let index = index
            .parse::<usize>()
            .map_err(|error| FrontendError(format!("invalid alternative index: {error}")))?;
        let name = name
            .split_once('=')
            .filter(|(key, _)| key.trim() == "name")
            .and_then(|(_, value)| value.trim().strip_prefix('"'))
            .and_then(|value| value.strip_suffix('"'))
            .filter(|value| !value.is_empty())
            .ok_or_else(|| FrontendError("alternative requires a nonempty name string".into()))?;
        if self.alternatives.insert(index, name.into()).is_some() {
            return Err(FrontendError(format!(
                "duplicate alternative name annotation at index {index}"
            )));
        }
        Ok(())
    }
}

/// Attribute paths begin with an optional language prefix.
fn option_key(key: &str) -> Result<(Option<Language>, &str), FrontendError> {
    match key.split_once('.') {
        Some(("view" | "generate" | "accessors", _)) | None => Ok((None, key)),
        Some((prefix, key)) => annotations::language(prefix)
            .map(|language| (Some(language), key))
            .ok_or_else(|| FrontendError(format!("unknown target language: {prefix}"))),
    }
}

fn boolean(value: &str) -> Result<bool, FrontendError> {
    value
        .parse()
        .map_err(|error| FrontendError(format!("invalid boolean: {error}")))
}

/// Commas inside strings or nested options do not separate outer options.
fn split_options(text: &str) -> Result<Vec<&str>, FrontendError> {
    let mut result = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut depth = 0_usize;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    FrontendError("unexpected closing parenthesis in annotation".into())
                })?;
            }
            ',' if !quoted && depth == 0 => {
                result.push(text[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err(FrontendError("unterminated annotation string".into()));
    }
    if depth != 0 {
        return Err(FrontendError("unterminated annotation options".into()));
    }
    result.push(text[start..].trim());
    result.retain(|value| !value.is_empty());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use intrlay_schema::{Exposure, Scalar};

    const LANGUAGES: [Language; 6] = [
        Language::Rust,
        Language::Cpp,
        Language::TypeScript,
        Language::CSharp,
        Language::Python,
        Language::Dart,
    ];

    #[test]
    fn language_options_override_defaults_in_any_order() -> Result<(), FrontendError> {
        for language in ["typescript", "python", "dart"] {
            for text in [
                format!(
                    "intrlay:{language}.name=custom,name=common,{language}.generate.setters=true,generate.setters=false"
                ),
                format!(
                    "intrlay:name=common,generate.setters=false,{language}.name=custom,{language}.generate.setters=true"
                ),
            ] {
                let annotation =
                    Annotation::parse_text([text.as_str()].into_iter(), EntityKind::StructDecl)?;
                let options = &annotation.targets[&annotations::language(language)
                    .ok_or_else(|| FrontendError(language.into()))?];
                assert_eq!(options.name.as_deref(), Some("custom"));
                assert_eq!(options.generate_setters, Some(true));
            }
        }
        for language in ["typescript", "python", "dart"] {
            for option in ["accessors.byte_range", "accessors.value"] {
                for text in [
                    format!("intrlay:{language}.{option}=true,{option}=false"),
                    format!("intrlay:{option}=false,{language}.{option}=true"),
                ] {
                    let annotation =
                        Annotation::parse_text([text.as_str()].into_iter(), EntityKind::FieldDecl)?;
                    for target in [Language::TypeScript, Language::Python, Language::Dart] {
                        let options = &annotation.targets[&target];
                        let actual = if option == "accessors.value" {
                            options.generate_value_accessors
                        } else {
                            options.generate_byte_range_accessors
                        };
                        assert_eq!(
                            actual,
                            Some(
                                target
                                    == annotations::language(language)
                                        .ok_or_else(|| FrontendError(language.into()))?
                            )
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn common_accessor_options_apply_only_to_reference_targets() -> Result<(), FrontendError> {
        let annotation = Annotation::parse_text(
            ["intrlay:generate.getters=false,generate.setters=false,accessors.components=true,accessors.byte_range=true,accessors.value=false"].into_iter(),
            EntityKind::StructDecl,
        )?;
        for language in LANGUAGES {
            if language.supports_accessor_generation() {
                assert_eq!(annotation.targets[&language].generate_getters, Some(false));
                assert_eq!(annotation.targets[&language].generate_setters, Some(false));
                assert_eq!(
                    annotation.targets[&language].generate_byte_range_accessors,
                    Some(true)
                );
                assert_eq!(
                    annotation.targets[&language].generate_value_accessors,
                    Some(false)
                );
                assert_eq!(
                    annotation.targets[&language].generate_component_accessors,
                    Some(true)
                );
            } else {
                assert!(!annotation.targets.contains_key(&language));
            }
        }
        Ok(())
    }

    #[test]
    fn view_options_merge_languages_and_preserve_element_scopes() -> Result<(), FrontendError> {
        let annotation = Annotation::parse_text([
            "intrlay:view.generate.setters=false,typescript.view.generate.setters=true,view.elements.accessors.byte_range=true,python.view.elements.accessors.byte_range=false",
        ].into_iter(), EntityKind::FieldDecl)?;
        for language in LANGUAGES {
            if !language.supports_accessor_generation() {
                assert!(!annotation.targets.contains_key(&language));
                continue;
            }
            let Some(view) = annotation.targets[&language].view.as_ref() else {
                panic!("view options expected");
            };
            assert_eq!(
                view.generate_setters,
                Some(language == Language::TypeScript)
            );
            assert_eq!(
                view.elements
                    .as_ref()
                    .and_then(|elements| elements.generate_byte_range_accessors),
                Some(language != Language::Python)
            );
        }
        Ok(())
    }

    #[test]
    fn field_and_child_generation_are_independent() -> Result<(), FrontendError> {
        let annotation = Annotation::parse_text(
            ["intrlay:generate.rebind=false,view.generate.rebind=true,view.indexed_fields=true,view.element_getter=false,dart.view.element_getter=true"].into_iter(),
            EntityKind::FieldDecl,
        )?;
        for language in LANGUAGES {
            if !language.supports_accessor_generation() {
                assert!(!annotation.targets.contains_key(&language));
                continue;
            }
            let target = &annotation.targets[&language];
            assert_eq!(target.generate_rebind, Some(false));
            let Some(view) = &target.view else {
                panic!("view options expected");
            };
            assert_eq!(view.generate_rebind, Some(true));
            assert_eq!(view.indexed_fields, Some(true));
            assert_eq!(view.element_getter, Some(language == Language::Dart));
        }
        Ok(())
    }

    #[test]
    fn common_projection_preserves_value_type_targets() -> Result<(), FrontendError> {
        for (value, exposure) in [
            ("fields", Exposure::Fields),
            ("flatten", Exposure::Flatten),
            ("f32", Exposure::TypedArray(Scalar::F32)),
        ] {
            for scope in [EntityKind::StructDecl, EntityKind::FieldDecl] {
                let text = format!("intrlay:project=\"{value}\"");
                let annotation = Annotation::parse_text([text.as_str()].into_iter(), scope)?;
                for language in LANGUAGES {
                    if language.has_value_types() {
                        assert!(!annotation.targets.contains_key(&language));
                    } else {
                        assert_eq!(annotation.targets[&language].exposure, Some(exposure));
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_ignored_or_conflicting_options() {
        for text in [
            "intrlay:generate.setters=false,generate.setters=true",
            "intrlay:cpp.generate.rebind=false",
            "intrlay:project=fields,project=flatten",
            "intrlay:project=indexed",
            "intrlay:project=indexed_only",
            "intrlay:view.generate.create=false",
            "intrlay:view.indexed_fields=true,view.indexed_fields=false",
            "intrlay:cpp.view.element_getter=false",
            "intrlay:project=bool",
            "intrlay:project=quaternion",
            "intrlay:rust.project=f32",
            "intrlay:cpp.project=f32",
            "intrlay:csharp.project=f32",
            "intrlay:typescript.project=f32",
            "intrlay:python.project=f32",
            "intrlay:dart.project=f32",
            "intrlay:typescript.fields,typescript.indexed",
            "intrlay:typescript.typed_array=f32",
            "intrlay:python.typed_array=f32",
            "intrlay:dart.typed_array=f32",
            "intrlay:align=3",
            "intrlay:unknown=true",
            "intrlay:rust.typed_array=f32",
            "intrlay:cpp.typed_array=f32",
            "intrlay:csharp.typed_array=f32",
            "intrlay:cpp.indexed",
            "intrlay:csharp.indexed",
            "intrlay:typed_array=f32",
            "intrlay:read=false",
            "intrlay:write=false",
            "intrlay:rust.generate.getters=false",
            "intrlay:cpp.generate.setters=false",
            "intrlay:csharp.generate.setters=false",
            "intrlay:cpp.view.generate.setters=false",
            "intrlay:view.create=false",
            "intrlay:view.elements.project=f32",
            "intrlay:view.generate.getters=false,view.generate.getters=true",
        ] {
            assert!(
                Annotation::parse_text([text].into_iter(), EntityKind::StructDecl).is_err(),
                "{text}"
            );
        }
        assert!(
            Annotation::parse_text(["intrlay:transparent"].into_iter(), EntityKind::FieldDecl)
                .is_err()
        );
        for text in [
            "intrlay:generate.setters=false",
            "intrlay:typescript.name=Alias",
            "intrlay:transparent",
            "intrlay:project=fields",
        ] {
            assert!(Annotation::parse_text([text].into_iter(), EntityKind::TypeAliasDecl).is_err());
        }
        assert!(
            Annotation::parse_text(
                ["intrlay:project=indexed"].into_iter(),
                EntityKind::EnumConstantDecl,
            )
            .is_err()
        );
    }

    #[test]
    fn nested_alternative_options_keep_their_own_commas() -> Result<(), FrontendError> {
        let annotation = Annotation::parse_text(
            ["intrlay:name=Range,alternative(0, name = \"Start\"), alternative (1, name = \"End\")"].into_iter(),
            EntityKind::TypeAliasDecl,
        )?;
        assert_eq!(annotation.name.as_deref(), Some("Range"));
        assert_eq!(annotation.alternatives[&0], "Start");
        assert_eq!(annotation.alternatives[&1], "End");
        for text in [
            "intrlay:alternative(0, name = \"Start\"),alternative(0, name = \"End\")",
            "intrlay:alternative(-1, name = \"Start\")",
            "intrlay:alternative(0, name = \"\")",
            "intrlay:alternative(0, tag = 1)",
            "intrlay:alternative(0, name = \"Start\"",
            "intrlay:alternative(0, name = \"Start\"))",
        ] {
            assert!(
                Annotation::parse_text([text].into_iter(), EntityKind::TypeAliasDecl).is_err(),
                "{text}"
            );
        }
        assert!(
            Annotation::parse_text(
                ["intrlay:alternative(0, name = \"Start\")"].into_iter(),
                EntityKind::FieldDecl,
            )
            .is_err()
        );
        Ok(())
    }
}
