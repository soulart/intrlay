//! Rebinding follows reachable uses of a shared view. A collection needs both
//! a request for reusable element access and a destination that can rebind.

use intrlay::{
    Intrlay,
    schema::{Language, Registry},
};
use intrlay_codegen::generate;

use super::{Fixtures, Point};

#[derive(Intrlay)]
#[intrlay(generate_rebind = false)]
struct Pinned {
    // This name is available when the method is absent.
    rebind: u32,
}

#[derive(Intrlay)]
#[intrlay(generate_rebind = false)]
struct ReusePolicy {
    #[intrlay(generate_rebind = false)]
    points: Vec<Point>,
    fixed: [Point; 2],
    pinned: Vec<Pinned>,
}

pub(super) fn collect(fixtures: &mut Fixtures) -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<ReusePolicy>("ReusePolicy");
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
    #[intrlay(generate_rebind = false, typescript(view(generate_rebind = true)))]
    points: Vec<Point>,
}

#[derive(Intrlay)]
struct Other {
    points: Vec<Point>,
}

#[test]
fn schema_field_shorthand_matches_the_child_view_option() -> Result<(), Box<dyn std::error::Error>>
{
    let mut registry = Registry::new();
    registry.export::<Disabled>("Disabled");
    let mut schema = registry.finish();
    let language = Language::Python;
    let expected = generate(&schema, language)?;
    let field = schema
        .definitions
        .values_mut()
        .find_map(|definition| {
            let intrlay::schema::DefinitionKind::Record(fields) = &mut definition.kind else {
                return None;
            };
            fields.iter_mut().find(|field| field.name == "points")
        })
        .ok_or("missing points")?;
    let options = field.targets.get_mut(&language).ok_or("missing target")?;
    options.generate_rebind = Some(false);
    options.view = None;
    assert_eq!(generate(&schema, language)?, expected);
    Ok(())
}

#[derive(Intrlay)]
struct Projected {
    #[intrlay(project = "indexed_only")]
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
    #[intrlay(view(elements(generate_rebind = false)))]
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
