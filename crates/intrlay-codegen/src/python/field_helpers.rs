//! Direct field helpers avoid allocating memoryview slices or child wrappers.

use std::fmt::Write;

use super::{documentation, scalar_type};
use crate::{
    GenerateError,
    api::{FieldHelpers, RebindGetter, RebindSource},
    plan::{ByteRange, Field, Region, RegionStep, TypeGraph},
};

pub(super) fn emit(
    output: &mut String,
    plan: &TypeGraph,
    api: &FieldHelpers,
    field: &Field,
    offset: &str,
    tag: Option<(u32, &str)>,
    indexed: bool,
) -> Result<(), GenerateError> {
    ranges(output, plan, api, field, offset, tag, indexed)?;
    let Some((scalar, region)) = plan.numeric_region(field) else {
        return Ok(());
    };
    let index = if indexed {
        ", index: _builtins.int"
    } else {
        ""
    };
    let lane = format!(
        "self._storage.{}[position // {} + component]",
        format!("{scalar:?}").to_lowercase(),
        scalar.layout().size()
    );
    let docs = FieldHelpers::component_docs(field, indexed);
    if let Some(name) = &api.component_getter {
        let optional = if region.optional() || tag.is_some() {
            " | None"
        } else {
            ""
        };
        writeln!(
            output,
            "\n    def {name}(self{index}, component: _builtins.int) -> {}{optional}:",
            scalar_type(scalar)
        )?;
        documentation::write(output, &docs, "        ")?;
        writeln!(
            output,
            "        {}return {lane}",
            position(&region, offset, tag, "None").replace('\n', "\n        ")
        )?;
    }
    if let Some(name) = &api.component_setter {
        if api.component_getter.is_none() {
            writeln!(output)?;
        }
        writeln!(
            output,
            "    def {name}(self{index}, component: _builtins.int, value: {}) -> None:",
            scalar_type(scalar)
        )?;
        documentation::write(output, &docs, "        ")?;
        writeln!(
            output,
            "        {}{lane} = value",
            position(&region, offset, tag, "None").replace('\n', "\n        ")
        )?;
    }
    Ok(())
}

pub(super) fn get_into(
    output: &mut String,
    plan: &TypeGraph,
    getter: &RebindGetter,
    offset: &str,
    tag: Option<(u32, &str)>,
    source: RebindSource<'_>,
) -> Result<(), GenerateError> {
    let region = &getter.region;
    let conditional = tag.is_some() || region.optional();
    let docs = source.docs(conditional);
    let name = &getter.name;
    let target = plan.view_name(region.target);
    let result = if conditional {
        "_builtins.bool"
    } else {
        "None"
    };
    let index = if matches!(source, RebindSource::Field) {
        ""
    } else {
        "index: _builtins.int, "
    };
    writeln!(
        output,
        "\n    def {name}(self, {index}result: {}) -> {result}:",
        super::names::reference(&target)
    )?;
    documentation::write(output, &docs, "        ")?;
    if matches!(source, RebindSource::Element) {
        writeln!(
            output,
            "        if index < 0 or index >= _builtins.len(self):\n            raise _builtins.IndexError(index)"
        )?;
    }
    let address = if tag.is_none() && region.steps.is_empty() {
        offset
    } else {
        let prefix = position(region, offset, tag, "False");
        writeln!(
            output,
            "        {}",
            prefix.trim_end().replace('\n', "\n        ")
        )?;
        "position"
    };
    writeln!(output, "        result.$[rebind](self._storage, {address})")?;
    if conditional {
        writeln!(output, "        return True")?;
    }
    Ok(())
}

fn ranges(
    output: &mut String,
    plan: &TypeGraph,
    api: &FieldHelpers,
    field: &Field,
    offset: &str,
    tag: Option<(u32, &str)>,
    indexed: bool,
) -> Result<(), GenerateError> {
    for (name, is_offset) in [
        (api.byte_offset.as_ref(), true),
        (api.byte_length.as_ref(), false),
    ] {
        if let Some(name) = name {
            let range = plan.byte_range(field);
            let guarded = matches!(range, ByteRange::Sequence { .. }) && tag.is_some();
            let uses_index =
                is_offset || guarded || matches!(range, ByteRange::Sequence { stride: 1.. });
            writeln!(output)?;
            if !indexed {
                writeln!(output, "    @_builtins.property")?;
            }
            let index = if indexed {
                ", index: _builtins.int"
            } else {
                ""
            };
            let unused = if indexed && !uses_index {
                "  # noqa: ARG002 - Keep the public index keyword for a fixed wire extent."
            } else {
                ""
            };
            let optional = if guarded { " | None" } else { "" };
            writeln!(
                output,
                "    def {name}(self{index}) -> _builtins.int{optional}:{unused}"
            )?;
            documentation::write(
                output,
                &FieldHelpers::range_docs(plan, field, indexed, is_offset),
                "        ",
            )?;
            if guarded && let Some((tag, tag_offset)) = tag {
                writeln!(
                    output,
                    "        if self._storage.u32[({tag_offset}) // 4] != {tag}:\n            return None"
                )?;
            }
            let body = match (range, is_offset) {
                (ByteRange::Inline { .. }, true) => format!("return {offset}"),
                (ByteRange::Inline { length }, false) => format!("return {length}"),
                (ByteRange::Sequence { .. }, true) => format!(
                    "position = {offset}\n        return position + self._storage.u32[position // 4]"
                ),
                (ByteRange::Sequence { stride: 0 }, false) => "return 0".into(),
                (ByteRange::Sequence { stride }, false) => {
                    format!("return self._storage.u32[(({offset}) + 4) // 4] * {stride}")
                }
            };
            writeln!(output, "        {body}")?;
        }
    }
    Ok(())
}

fn position(region: &Region, offset: &str, tag: Option<(u32, &str)>, absent: &str) -> String {
    let mut text = String::new();
    if let Some((tag, tag_offset)) = tag {
        let _ = writeln!(
            text,
            "if self._storage.u32[({tag_offset}) // 4] != {tag}:\n    return {absent}"
        );
    }
    let _ = writeln!(text, "position = {offset}");
    for step in &region.steps {
        match step {
            RegionStep::Optional(offset) => {
                let _ = writeln!(
                    text,
                    "if self._storage.u8[position] == 0:\n    return {absent}\nposition += {offset}"
                );
            }
            RegionStep::FollowPointer => {
                text.push_str("position += self._storage.u32[position // 4]\n");
            }
        }
    }
    text
}
