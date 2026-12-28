//! Projection helpers and ordinary views of one type have distinct destinations.

use intrlay::{
    Intrlay,
    schema::{Language, Registry, Schema},
};
use intrlay_codegen::generate;

use super::{Fixtures, Point};

#[derive(Intrlay)]
struct Sample {
    value: f32,
    // Valid on the ordinary view; only a projection requests byte-range helpers.
    value_byte_offset: u32,
}

#[derive(Intrlay)]
enum Event {
    Empty,
    Value {
        #[intrlay(project = "flatten")]
        sample: Sample,
    },
}

#[derive(Intrlay)]
#[intrlay(view(generate(setters = false)))]
struct Ordinary {
    sample: Sample,
    event: Event,
    point: Point,
}

#[derive(Intrlay)]
#[intrlay(generate(create = false, getters = false, setters = false))]
struct InlineOnly {
    value: f32,
}

#[derive(Intrlay)]
struct Projected {
    #[intrlay(project = "flatten", view(accessors(value = false, byte_range = true)))]
    flat: Sample,
    #[intrlay(project = "flatten", view(accessors(value = false, byte_range = true)))]
    nested: [[Sample; 2]; 2],
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        accessors(value = false, byte_range = true)
    ))]
    indexed: Vec<Sample>,
    #[intrlay(view(
        indexed_fields = true,
        element_getter = false,
        accessors(value = false, byte_range = true)
    ))]
    events: Vec<Event>,
    #[intrlay(project = "flatten")]
    flat_point: Point,
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    indexed_points: Vec<Point>,
    #[intrlay(
        project = "flatten",
        generate(getters = true, setters = true),
        view(generate(getters = true, setters = true))
    )]
    inline_only: InlineOnly,
}

fn schema(exported_point: bool) -> Schema {
    let mut registry = Registry::new();
    registry.export::<Ordinary>("Ordinary");
    registry.export::<Projected>("Projected");
    registry.export::<InlineOnly>("InlineOnly");
    if exported_point {
        registry.export::<Point>("Point");
    }
    registry.finish()
}

pub(super) fn collect(fixtures: &mut Fixtures) -> Result<(), Box<dyn std::error::Error>> {
    for (name, exported) in [("projection_targets", false), ("projection_exports", true)] {
        for (language, extension) in [
            (Language::TypeScript, "ts"),
            (Language::Python, "py"),
            (Language::Dart, "dart"),
        ] {
            fixtures.insert(
                format!("view-configuration/{name}.{extension}"),
                generate(&schema(exported), language)?,
            )?;
        }
    }
    Ok(())
}

#[test]
fn projection_requests_do_not_expand_the_ordinary_view() -> Result<(), Box<dyn std::error::Error>> {
    for language in [Language::TypeScript, Language::Python, Language::Dart] {
        // Each projection is valid on its own. Sharing the schema must not add
        // helpers to SampleView that collide with its value_byte_offset field.
        generate(&schema(false), language)?;
        generate(&schema(true), language)?;
    }
    let source = generate(&schema(false), Language::TypeScript)?;
    assert!(source.contains("get flatValueByteOffset()"));
    assert!(source.contains("getValueByteOffset(index:"));
    assert!(source.contains("getValueSampleValueByteOffset(index:"));
    assert!(source.contains("set flatPointX("));
    assert!(source.contains("setX(index:"));
    assert!(!source.contains("public set x("));
    assert!(!source.contains("class InlineOnlyView"));
    assert!(source.contains("get inlineOnlyValue()"));
    let exported = generate(&schema(true), Language::TypeScript)?;
    assert!(exported.contains("public set x("));
    Ok(())
}

#[derive(Intrlay)]
#[intrlay(generate(rebind = false))]
struct Pinned {
    leaf: Option<Point>,
}

#[derive(Intrlay)]
struct Mixed {
    #[intrlay(project = "flatten")]
    inner: Pinned,
    points: Vec<Point>,
    #[intrlay(view(indexed_fields = true, element_getter = false))]
    indexed: Vec<Point>,
    #[intrlay(
        view(indexed_fields = true, element_getter = false),
        accessors(value = false, byte_range = true)
    )]
    ranges: Vec<Point>,
}

#[derive(Intrlay)]
#[intrlay(view(generate(setters = true)))]
struct Marker {
    flag: u32,
}

#[test]
fn unrelated_view_options_preserve_projection_apis() -> Result<(), Box<dyn std::error::Error>> {
    for marker in [false, true] {
        let mut registry = Registry::new();
        registry.export::<Mixed>("Mixed");
        if marker {
            registry.export::<Marker>("Marker");
        }
        let schema = registry.finish();
        for (language, reuse, create) in [
            (Language::TypeScript, "getInnerLeafInto(", "static create("),
            (Language::Python, "get_inner_leaf_into(", "def create("),
            (
                Language::Dart,
                "getInnerLeafInto(",
                "static IntrlaySequenceOfPointView create(",
            ),
        ] {
            let code = generate(&schema, language)?;
            let context = format!("{language:?}, marker={marker}");
            assert!(!code.contains(reuse), "{context}");
            assert!(
                code.contains("class IntrlaySequenceOfPointViewByteRangesNoValues"),
                "{context}"
            );
            let header = if language == Language::Python {
                "class IntrlaySequenceOfPointView("
            } else {
                "class IntrlaySequenceOfPointView {"
            };
            let (_, sequence) = code
                .split_once(header)
                .ok_or("missing ordinary collection")?;
            let sequence = sequence
                .split_once("class ")
                .map_or(sequence, |(body, _)| body);
            assert!(sequence.contains(create), "{context}");
        }
    }
    Ok(())
}
