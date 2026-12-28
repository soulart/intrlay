//! A reusable getter needs a single use requesting both operations and a
//! destination that can rebind.

use intrlay::{
    Intrlay,
    schema::{Language, Registry},
};
use intrlay_codegen::generate;

use super::{Choice, Fixtures, Point};

#[derive(Intrlay)]
#[intrlay(generate(rebind = false))]
struct Pinned {
    // This name is available when the method is absent.
    rebind: u32,
}

#[derive(Intrlay)]
#[intrlay(generate(rebind = false))]
struct ReusePolicy {
    #[intrlay(view(generate(rebind = false)))]
    points: Vec<Point>,
    fixed: [Point; 2],
    pinned: Vec<Pinned>,
}

#[derive(Intrlay)]
struct Nested {
    #[intrlay(view(generate(rebind = false)))]
    pinned: Point,
    optional: Vec<Option<Box<Point>>>,
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    choices: Vec<Choice>,
}

#[derive(Intrlay)]
struct Entry {
    value: u32,
}

#[derive(Intrlay)]
struct Collections {
    #[intrlay(view(element_getter = false))]
    slots: [Entry; 2],
    #[intrlay(view(elements(indexed_fields = true, element_getter = false)))]
    groups: Vec<Vec<Entry>>,
}

#[test]
fn collection_flags_apply_at_the_requested_depth() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<Collections>("Collections");
    let schema = registry.finish();
    for language in [Language::TypeScript, Language::Python, Language::Dart] {
        let source = generate(&schema, language)?;
        assert!(!source.contains("class EntryView"), "{language:?}");
        let method = if language == Language::Python {
            "get_value("
        } else {
            "getValue("
        };
        assert_eq!(source.matches(method).count(), 1, "{language:?}");
    }
    Ok(())
}

pub(super) fn collect(fixtures: &mut Fixtures) -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<ReusePolicy>("ReusePolicy");
    registry.export::<Nested>("Nested");
    registry.export::<Collections>("Collections");
    let schema = registry.finish();
    for (language, extension) in [
        (Language::TypeScript, "ts"),
        (Language::Python, "py"),
        (Language::Dart, "dart"),
    ] {
        fixtures.insert(
            format!("view-configuration/reuse.{extension}"),
            generate(&schema, language)?,
        )?;
    }
    Ok(())
}

#[derive(Intrlay)]
struct Disabled {
    #[intrlay(
        view(generate(rebind = false)),
        typescript(view(generate(rebind = true)))
    )]
    points: Vec<Point>,
}

#[derive(Intrlay)]
struct Other {
    points: Vec<Point>,
}

#[test]
fn field_and_child_reuse_are_independent() -> Result<(), Box<dyn std::error::Error>> {
    #[derive(Intrlay)]
    struct Owner {
        #[intrlay(
            generate(rebind = false),
            view(generate(rebind = true)),
            typescript(generate(rebind = true))
        )]
        points: Vec<Point>,
    }
    let mut registry = Registry::new();
    registry.export::<Owner>("Owner");
    let schema = registry.finish();
    for (language, outer, inner) in [
        (Language::TypeScript, " getPointsInto(", " getInto("),
        (Language::Python, " get_points_into(", " get_into("),
        (Language::Dart, " getPointsInto(", " getInto("),
    ] {
        let source = generate(&schema, language)?;
        assert_eq!(
            source.contains(outer),
            language == Language::TypeScript,
            "{language:?}"
        );
        assert!(source.contains(inner), "{language:?}");
    }
    Ok(())
}

#[derive(Intrlay)]
struct Projected {
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    points: Vec<Point>,
    #[intrlay(project = "flatten")]
    point: Point,
}

#[test]
fn reuse_requests_follow_the_element_getter() -> Result<(), Box<dyn std::error::Error>> {
    for (language, method) in [
        (Language::TypeScript, " getInto("),
        (Language::Python, " get_into("),
        (Language::Dart, " getInto("),
    ] {
        for (projected, other) in [(false, false), (true, false), (false, true)] {
            let mut registry = Registry::new();
            registry.export::<Disabled>("Disabled");
            if projected {
                registry.export::<Projected>("Projected");
            }
            if other {
                registry.export::<Other>("Other");
            }
            let code = generate(&registry.finish(), language)?;
            assert_eq!(
                code.matches(method).count(),
                usize::from(other || language == Language::TypeScript),
                "{language:?}, projected={projected}, other={other}",
            );
        }
    }
    Ok(())
}

#[derive(Intrlay)]
struct ElementOverride {
    #[intrlay(view(elements(generate(rebind = false))))]
    points: [Box<Point>; 2],
}

#[test]
fn explicit_export_can_supply_the_destination_rebind() -> Result<(), Box<dyn std::error::Error>> {
    for exported in [false, true] {
        let mut registry = Registry::new();
        registry.export::<ElementOverride>("ElementOverride");
        if exported {
            registry.export::<Point>("Point");
        }
        let code = generate(&registry.finish(), Language::TypeScript)?;
        assert!(code.contains("public get(index: number): PointView"));
        assert_eq!(code.contains("public getInto("), exported);
    }
    Ok(())
}

#[derive(Intrlay)]
struct Container {
    child: Point,
}

#[derive(Intrlay)]
struct SplitUses {
    #[intrlay(view(generate(rebind = false)))]
    reader: Container,
    #[intrlay(view(generate(getters = false)))]
    writer: Container,
    #[intrlay(
        view(generate(rebind = false)),
        typescript(view(generate(rebind = true)))
    )]
    local: Point,
}

#[derive(Intrlay)]
#[intrlay(view(generate(rebind = false)))]
struct ChildDefaults {
    inherited: Point,
    #[intrlay(view(generate(rebind = true)))]
    enabled: Point,
}

#[test]
fn child_defaults_apply_before_destination_views_are_shared()
-> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<ChildDefaults>("ChildDefaults");
    let schema = registry.finish();
    for (language, inherited, enabled) in [
        (Language::TypeScript, "getInheritedInto", "getEnabledInto"),
        (Language::Python, "get_inherited_into", "get_enabled_into"),
        (Language::Dart, "getInheritedInto", "getEnabledInto"),
    ] {
        let code = generate(&schema, language)?;
        assert!(code.contains(enabled), "{language:?}");
        assert!(!code.contains(inherited), "{language:?}");
    }
    Ok(())
}

#[test]
fn reuse_requires_a_getter_at_the_same_use_site() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<SplitUses>("SplitUses");
    let schema = registry.finish();
    for (language, child, reader, writer, local) in [
        (
            Language::TypeScript,
            "getChildInto",
            "getReaderInto",
            "getWriterInto",
            "getLocalInto",
        ),
        (
            Language::Python,
            "get_child_into",
            "get_reader_into",
            "get_writer_into",
            "get_local_into",
        ),
        (
            Language::Dart,
            "getChildInto",
            "getReaderInto",
            "getWriterInto",
            "getLocalInto",
        ),
    ] {
        let code = generate(&schema, language)?;
        // The writer needs its own rebind, but only the reader requests child reads.
        assert!(code.contains(writer), "{language:?}");
        assert!(!code.contains(reader), "{language:?}");
        assert!(!code.contains(child), "{language:?}");
        assert_eq!(code.contains(local), language == Language::TypeScript);
    }
    Ok(())
}

#[derive(Intrlay)]
struct Conflict {
    child: Point,
    get_child_into: u32,
}

#[test]
fn reusable_field_getters_participate_in_name_validation() {
    let mut registry = Registry::new();
    registry.export::<Conflict>("Conflict");
    let schema = registry.finish();
    for language in [Language::TypeScript, Language::Dart, Language::Python] {
        assert!(generate(&schema, language).is_err(), "{language:?}");
    }
}
