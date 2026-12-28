//! A shared view exposes the union of actual operations, not combinations of
//! read/write gates taken from unrelated uses or inactive exports.

use intrlay::{
    Intrlay,
    schema::{Language, Registry, Schema},
};
use intrlay_codegen::generate;

use super::{Fixtures, Point};

#[derive(Intrlay)]
enum Entry {
    Empty,
    Sample {
        #[intrlay(project = "flatten")]
        point: Point,
        values: [f32; 2],
    },
}

#[derive(Intrlay)]
struct CollectionRequests {
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        generate(getters = true, setters = false),
        accessors(components = true, byte_range = true),
        elements(generate(getters = false, setters = true))
    ))]
    read: Vec<Entry>,
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        generate(getters = false, setters = true),
        accessors(components = true, byte_range = true),
        elements(generate(getters = true, setters = false))
    ))]
    write: Vec<Entry>,
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        generate(getters = true, setters = false),
        accessors(components = true, byte_range = true),
        elements(generate(getters = false, setters = true))
    ))]
    fixed_read: [Entry; 2],
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        generate(getters = false, setters = true),
        accessors(components = true, byte_range = true),
        elements(generate(getters = true, setters = false))
    ))]
    fixed_write: [Entry; 2],
    // Its complete entry view must not enable indexed APIs on the collections.
    value: Entry,
}

#[derive(Intrlay)]
struct EnabledCollection {
    #[intrlay(view(
        indexed_fields = true,
        generate(getters = true, setters = true),
        accessors(components = true, byte_range = true)
    ))]
    entries: Vec<Entry>,
}

#[derive(Intrlay)]
#[intrlay(project = "f32")]
struct NumericPoint {
    x: f32,
    y: f32,
}

#[derive(Intrlay)]
#[intrlay(transparent)]
struct PointList {
    data: Vec<Point>,
}

#[derive(Intrlay)]
#[intrlay(transparent)]
struct IndexedPoints(
    #[intrlay(
        view(indexed_fields = true, element_getter = false),
        accessors(value = false, byte_range = true)
    )]
    Vec<Point>,
);

#[derive(Intrlay)]
#[intrlay(transparent, view(indexed_fields = true, element_getter = false))]
struct IndexedByDefault {
    #[intrlay(accessors(value = false, byte_range = true))]
    data: Vec<Point>,
}

#[derive(Intrlay)]
struct WrappedCollections {
    #[intrlay(accessors(value = false))]
    optional: Option<IndexedPoints>,
    #[intrlay(accessors(value = false))]
    boxed: Box<IndexedPoints>,
    #[intrlay(accessors(value = false))]
    inherited: IndexedByDefault,
    #[intrlay(accessors(value = false), view(indexed_fields = false))]
    omitted: IndexedByDefault,

    #[intrlay(view(indexed_fields = true, accessors(byte_range = true)))]
    points: Vec<Point>,
    #[intrlay(view(indexed_fields = true, accessors(byte_range = true)))]
    fixed: [Point; 2],
}

#[derive(Intrlay)]
struct CollectionPolicy {
    #[intrlay(view(indexed_fields = true))]
    numeric: Vec<NumericPoint>,

    // The same wrapped type exposes different families at each use site.
    #[intrlay(
        accessors(value = false, byte_range = true),
        view(indexed_fields = true, element_getter = false)
    )]
    ranges: Option<Box<PointList>>,
    #[intrlay(
        accessors(value = false, byte_range = true),
        view(indexed_fields = true, accessors(value = true, byte_range = false))
    )]
    values: Option<Box<PointList>>,
    #[intrlay(
        accessors(value = true),
        view(indexed_fields = true, accessors(value = false, byte_range = true))
    )]
    fixed: Option<Box<[Point; 2]>>,
}

#[derive(Intrlay)]
#[intrlay(
    project = "flatten",
    view(indexed_fields = true, element_getter = false)
)]
struct FlatRow {
    points: [Point; 2],
}

#[derive(Intrlay)]
#[intrlay(project = "flatten")]
struct FlatGrid {
    #[intrlay(view(elements(indexed_fields = true, element_getter = false)))]
    rows: [[Point; 2]; 1],
}

#[derive(Intrlay)]
struct ElementNavigation {
    #[intrlay(view(generate(getters = false, setters = false)))]
    omitted: Vec<Point>,
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    indexed: Vec<Point>,
}

#[derive(Intrlay)]
struct FlatAndNested {
    #[intrlay(project = "flatten", view(generate(setters = false)))]
    points: [Point; 2],
    ordinary: Point,
}

#[derive(Intrlay)]
#[intrlay(transparent)]
struct WrappedPoint(Point);

#[derive(Intrlay)]
struct FoldedCollections {
    #[intrlay(view(generate(setters = false)))]
    read: Vec<WrappedPoint>,
    #[intrlay(view(generate(setters = true)))]
    write: Vec<WrappedPoint>,
}

#[derive(Intrlay)]
struct Lanes {
    values: [f32; 2],
}

#[derive(Intrlay)]
struct Rows {
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    items: Vec<Lanes>,
}

#[derive(Intrlay)]
struct HelperRequests {
    #[intrlay(view(
        generate(getters = true, setters = false),
        accessors(value = false, byte_range = true)
    ))]
    ranges: Rows,
    #[intrlay(view(
        generate(getters = false, setters = true),
        accessors(value = false, components = true)
    ))]
    components: Rows,
}

#[derive(Intrlay)]
struct ReadPoint {
    #[intrlay(view(generate(setters = false)))]
    point: Point,
}

#[derive(Intrlay)]
#[intrlay(
    transparent,
    generate(create = false, getters = false, setters = false)
)]
struct HiddenPoint(Point);

#[derive(Intrlay)]
#[intrlay(
    transparent,
    generate(create = false, getters = false, setters = false)
)]
struct HiddenNested(Option<Box<Point>>);

#[derive(Intrlay)]
#[intrlay(transparent, generate(getters = false, setters = false))]
struct CreateOnlyPoint(Point);

fn collections(enabled: bool) -> Schema {
    let mut registry = Registry::new();
    registry.export::<CollectionRequests>("CollectionRequests");
    if enabled {
        registry.export::<EnabledCollection>("EnabledCollection");
    }
    registry.finish()
}

fn inactive_exports() -> Schema {
    let mut registry = Registry::new();
    registry.export::<ReadPoint>("ReadPoint");
    registry.export::<HiddenPoint>("HiddenPoint");
    registry.export::<HiddenNested>("HiddenNested");
    registry.export::<CreateOnlyPoint>("CreateOnlyPoint");
    registry.finish()
}

pub(super) fn collect(fixtures: &mut Fixtures) -> Result<(), Box<dyn std::error::Error>> {
    let mut policy = Registry::new();
    policy.export::<CollectionPolicy>("CollectionPolicy");
    policy.export::<PointList>("PointList");
    policy.export::<WrappedCollections>("WrappedCollections");
    policy.export::<FlatRow>("FlatRow");
    policy.export::<FlatGrid>("FlatGrid");
    let mut navigation = Registry::new();
    navigation.export::<ElementNavigation>("ElementNavigation");
    navigation.export::<FlatAndNested>("FlatAndNested");
    navigation.export::<FoldedCollections>("FoldedCollections");
    let mut helpers = Registry::new();
    helpers.export::<HelperRequests>("HelperRequests");
    for (name, schema) in [
        ("correlated", collections(false)),
        ("correlated_enabled", collections(true)),
        ("collection_policy", policy.finish()),
        ("navigation", navigation.finish()),
        ("inactive", inactive_exports()),
        ("helper_requests", helpers.finish()),
    ] {
        for (language, extension) in [
            (Language::TypeScript, "ts"),
            (Language::Python, "py"),
            (Language::Dart, "dart"),
        ] {
            fixtures.insert(
                format!("view-configuration/{name}.{extension}"),
                generate(&schema, language)?,
            )?;
        }
    }
    Ok(())
}

#[test]
fn indexed_apis_combine_only_connected_requests() -> Result<(), Box<dyn std::error::Error>> {
    let omitted = generate(&collections(false), Language::TypeScript)?;
    for method in [
        "getTag(index:",
        "getSamplePointX(index:",
        "setSamplePointX(index:",
        "getSampleValuesComponent(index:",
        "setSampleValuesComponent(index:",
        "getSampleValuesByteOffset(index:",
    ] {
        assert!(!omitted.contains(method), "unrequested API: {method}");
    }
    let enabled = generate(&collections(true), Language::TypeScript)?;
    for method in [
        "getTag(index:",
        "getSamplePointX(index:",
        "setSamplePointX(index:",
        "getSampleValuesComponent(index:",
        "setSampleValuesComponent(index:",
        "getSampleValuesByteOffset(index:",
    ] {
        assert!(enabled.contains(method), "missing requested API: {method}");
    }
    Ok(())
}

#[test]
fn inactive_exports_do_not_supply_child_requests() -> Result<(), Box<dyn std::error::Error>> {
    let source = generate(&inactive_exports(), Language::TypeScript)?;
    assert!(!source.contains("class HiddenPointView"));
    assert!(!source.contains("class HiddenNestedView"));
    assert!(source.contains("class CreateOnlyPointView"));
    assert!(!source.contains("public set x("));
    assert!(!source.contains("public set y("));
    Ok(())
}

#[test]
fn inherited_projection_hints_keep_each_request() -> Result<(), Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    registry.export::<HelperRequests>("HelperRequests");
    let source = generate(&registry.finish(), Language::TypeScript)?;
    assert!(source.contains("getValuesByteOffset(index:"));
    assert!(source.contains("setValuesComponent(index:"));
    assert!(!source.contains("getValuesComponent(index:"));
    Ok(())
}

#[test]
fn child_fields_cannot_reopen_a_disabled_operation() -> Result<(), Box<dyn std::error::Error>> {
    #[derive(Intrlay)]
    struct ExplicitPoint {
        #[intrlay(generate(getters = true, setters = true))]
        x: u32,
    }

    #[derive(Intrlay)]
    struct ReadOnly {
        #[intrlay(view(generate(setters = false)))]
        point: ExplicitPoint,
    }

    #[derive(Intrlay)]
    struct WriteOnly {
        #[intrlay(view(generate(getters = false)))]
        point: ExplicitPoint,
    }

    let mut read = Registry::new();
    read.export::<ReadOnly>("ReadOnly");
    let read = generate(&read.finish(), Language::TypeScript)?;
    assert!(read.contains("public get x("));
    assert!(!read.contains("public set x("));
    assert!(!read.contains("public setX("));

    let mut write = Registry::new();
    write.export::<WriteOnly>("WriteOnly");
    let write = generate(&write.finish(), Language::TypeScript)?;
    assert!(!write.contains("public get x("));
    assert!(write.contains("public setX("));
    Ok(())
}
