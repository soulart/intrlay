use std::fmt::Write;

use intrlay_schema::{Exposure, Scalar};

use crate::{
    GenerateError,
    api::{Accessor, CollectionAccessors, ReuseSource, ViewStorage},
    plan::{Field, GenerationPlan, Id, Kind, Node, TypeGraph, Variant, WriterParameters},
};

mod documentation;
mod field_helpers;
mod indexed;
mod load;
mod mutation;
mod name_validation;
mod names;
mod numeric_input;

pub const BACKEND: crate::backend::Backend = crate::backend::Backend {
    language: intrlay_schema::Language::TypeScript,
    api: &crate::api::DefaultApi,
    naming_policy: names::policy,
    reserved_declarations: &["intrlay", "Some", "globalThis"],
    is_reserved_name: name_validation::is_reserved,
    generate,
    field_setter: crate::api::SetterSyntax::PropertyWithGetter,
    root_setter: crate::api::SetterSyntax::Property,
    input_field_kind: crate::SymbolKind::Field,
    input_field_modifiers: &[crate::Modifier::Readonly],
    codec_function_kind: crate::SymbolKind::Function,
    codec_function_modifiers: &[],
    numeric_collection_api: crate::backend::NumericCollectionApi::Numeric,
    native_numeric_array_views: true,
    runtime_numeric_array_writers: false,
};

pub fn generate(
    generation: &GenerationPlan,
    _options: &crate::GenerateOptions,
) -> Result<String, GenerateError> {
    name_validation::validate(generation)?;
    let plan = &generation.encoding.types;
    let mut output = String::from(include_str!("prelude.txt"));
    if !generation.views.emitted.is_empty() {
        writeln!(output, "import * as intrlay from \"@intrlay/runtime\";")?;
    }
    writeln!(output, "export type {{ Some }} from \"@intrlay/runtime\";")?;
    for (id, node) in plan.nodes.iter().enumerate() {
        if matches!(node.kind, Kind::Record(_) | Kind::Enum(_)) {
            input(
                &mut output,
                plan,
                id,
                node,
                generation.encoding.needs_input(id),
            )?;
        }
    }
    for (id, node) in plan.nodes.iter().enumerate() {
        if generation.encoding.measures.contains(&id) {
            measure(&mut output, plan, id, node)?;
        }
        if generation.encoding.writers.contains(&id) {
            write_function(&mut output, plan, id, node)?;
        }
    }
    let view_plan = &generation.views.types;
    for &id in &generation.views.emitted {
        let node = &view_plan.nodes[id];
        view(
            &mut output,
            view_plan,
            id,
            node,
            generation.views.storage[&id],
        )?;
    }
    for (alias, id) in &plan.exports {
        if *alias != plan.nodes[*id].name {
            if generation.views.emitted.contains(id) {
                writeln!(
                    output,
                    "export {{ {} as {alias}View }};",
                    plan.view_name(*id)
                )?;
            }
            if matches!(plan.nodes[*id].kind, Kind::Enum(_)) && !plan.nodes[*id].is_value_enum() {
                writeln!(
                    output,
                    "export {{ {} as {alias}Kind }};",
                    plan.nodes[*id].kind_name()
                )?;
            }
        }
        if generation.encoding.needs_input(*id)
            && (*alias != plan.nodes[*id].name
                || !matches!(plan.nodes[*id].kind, Kind::Record(_) | Kind::Enum(_)))
        {
            if plan.nodes[*id].is_value_enum() {
                writeln!(
                    output,
                    "export {{ {} as {alias} }};",
                    plan.nodes[*id].tag_type_name()
                )?;
            } else {
                writeln!(
                    output,
                    "export type {alias}Input = {};",
                    input_type(plan, *id)
                )?;
            }
        }
    }
    Ok(output)
}

fn input(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
    needed: bool,
) -> Result<(), GenerateError> {
    if node.is_enum_input_context() {
        return Ok(());
    }
    if !needed && !matches!(node.kind, Kind::Enum(_)) {
        return Ok(());
    }
    let name = plan.input_name(id);
    writeln!(output)?;
    documentation::write(output, &node.docs, "")?;
    if let Some(ty) = numeric_input::input_type(plan, node)
        && matches!(node.kind, Kind::Record(_))
    {
        writeln!(output, "export type {name} = {ty};")?;
        return Ok(());
    }
    if let Some(field) = plan.folded_node(node) {
        writeln!(
            output,
            "export type {name} = {};",
            input_type(plan, field.ty)
        )?;
        return Ok(());
    }
    match &node.kind {
        Kind::Record(fields) if node.tuple => {
            writeln!(
                output,
                "export type {name} = readonly [{}];",
                fields
                    .iter()
                    .map(|field| input_type(plan, field.ty))
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
        }
        Kind::Record(fields) => {
            writeln!(output, "export interface {name} {{")?;
            for field in fields {
                documentation::write(output, &field.docs, "    ")?;
                writeln!(
                    output,
                    "    readonly {}: {};",
                    field.name,
                    input_type(plan, field.ty)
                )?;
            }
            writeln!(output, "}}")?;
        }
        Kind::Enum(variants) => {
            let kind = node.tag_type_name();
            writeln!(output, "export const enum {kind} {{")?;
            for variant in variants {
                documentation::write(output, &variant.docs, "    ")?;
                writeln!(output, "    {} = {},", variant.name, variant.tag)?;
            }
            writeln!(output, "}}")?;
            if node.is_value_enum() || !needed {
                return Ok(());
            }
            writeln!(output)?;
            documentation::write(output, &node.docs, "")?;
            writeln!(output, "export type {name} =")?;
            for variant in variants {
                writeln!(output, "    | {{")?;
                documentation::write(output, &variant.docs, "        ")?;
                writeln!(output, "        readonly kind: {kind}.{};", variant.name)?;
                for field in &variant.fields {
                    documentation::write(output, &field.docs, "        ")?;
                    writeln!(
                        output,
                        "        readonly {}: {};",
                        field.name,
                        input_type(plan, field.ty)
                    )?;
                }
                writeln!(output, "    }}")?;
            }
            writeln!(output, ";")?;
        }
        _ => {}
    }
    Ok(())
}

fn measure(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
) -> Result<(), GenerateError> {
    let value = plan.measure_parameter(id);
    writeln!(
        output,
        "\nfunction $[measure:{id}]({value}: {}, cursor: intrlay.Cursor): void {{",
        input_type(plan, id)
    )?;
    if let Some(numeric) = node.numeric_input {
        numeric_input::measure(output, plan, node, numeric)?;
        writeln!(output, "}}")?;
        return Ok(());
    }
    match &node.kind {
        Kind::String => writeln!(output, "    cursor.reserve(intrlay.utf8Length(value), 1);")?,
        Kind::Record(fields) => {
            for field in fields.iter().filter(|field| plan.has_payload(field.ty)) {
                writeln!(
                    output,
                    "    $[measure:{}]({}, cursor);",
                    field.ty,
                    input_member(plan, node, field)
                )?;
            }
        }
        Kind::Enum(variants) => {
            writeln!(output, "    switch (value.kind) {{")?;
            for variant in plan.measured_variants(variants) {
                writeln!(
                    output,
                    "        case {}.{}:",
                    node.kind_name(),
                    variant.name
                )?;
                for field in variant
                    .fields
                    .iter()
                    .filter(|field| plan.has_payload(field.ty))
                {
                    writeln!(
                        output,
                        "            $[measure:{}](value.{}, cursor);",
                        field.ty, field.name
                    )?;
                }
                writeln!(output, "            break;")?;
            }
            writeln!(output, "    }}")?;
        }
        Kind::Sequence(element) | Kind::Array { element, .. } => {
            let element_node = &plan.nodes[*element];
            if matches!(node.kind, Kind::Sequence(_)) {
                writeln!(
                    output,
                    "    cursor.reserve(intrlay.count(value) * {}, {});",
                    element_node.layout.size(),
                    element_node.layout.alignment()
                )?;
            }
            if plan.has_payload(*element) {
                writeln!(
                    output,
                    "    if (typeof value !== \"number\") {{\n        for (let index = 0; index < value.length; ++index) {{\n            $[measure:{element}](value[index]!, cursor);\n        }}\n    }}"
                )?;
            }
        }
        Kind::Optional { value, .. } => {
            let payload = if plan.nullable_value(*value) {
                "value.value"
            } else {
                "value"
            };
            writeln!(
                output,
                "    if (value !== null) {{\n        $[measure:{value}]({payload}, cursor);\n    }}"
            )?;
        }
        Kind::Boxed(value) => {
            let child = &plan.nodes[*value];
            writeln!(
                output,
                "    cursor.reserve({}, {});",
                child.layout.size(),
                child.layout.alignment()
            )?;
            if plan.has_payload(*value) {
                writeln!(output, "    $[measure:{value}](value, cursor);")?;
            }
        }
        _ => {}
    }
    writeln!(output, "}}")?;
    Ok(())
}

fn initialize_fixed_array(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
) -> Result<(), GenerateError> {
    if let Kind::Array { length, .. } = node.kind {
        if plan.zeroable(id) {
            writeln!(
                output,
                "    if (typeof value === \"symbol\") {{\n        storage.u8.fill(0, offset, offset + {});\n        return;\n    }}",
                node.layout.size()
            )?;
        }
        writeln!(
            output,
            "    if (value.length !== {length}) {{\n        throw new globalThis.RangeError(\"fixed array length\");\n    }}"
        )?;
    }
    Ok(())
}

fn write_function(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
) -> Result<(), GenerateError> {
    let optional = if plan.has_payload(id) {
        ""
    } else {
        " | undefined"
    };
    let WriterParameters {
        storage,
        offset,
        value,
        cursor,
    } = plan.writer_parameters(id);
    writeln!(
        output,
        "\nfunction $[write:{id}]({storage}: intrlay.Storage, {offset}: number, {value}: {}, {cursor}: intrlay.Cursor{optional}): void {{",
        input_type(plan, id)
    )?;
    if let Some(numeric) = node.numeric_input {
        numeric_input::write(output, plan, node, numeric)?;
        writeln!(output, "}}")?;
        return Ok(());
    }
    initialize_fixed_array(output, plan, id, node)?;
    match &node.kind {
        Kind::Scalar(scalar) => writeln!(output, "    {};", store(*scalar, "offset", "value"))?,
        Kind::Unit | Kind::Array { length: 0, .. } => {}
        Kind::String => writeln!(
            output,
            "    const length = intrlay.utf8Length(value);\n    const payloadOffset = cursor.reserve(length, 1, false);\n    storage.u32[offset >>> 2] = payloadOffset - offset;\n    storage.u32[(offset >>> 2) + 1] = length;\n    intrlay.encodeString(value, storage.bytes.subarray(payloadOffset, payloadOffset + length));"
        )?,
        Kind::Record(fields) => {
            for field in fields {
                writeln!(
                    output,
                    "    $[write:{}](storage, offset + {}, {}, cursor);",
                    field.ty,
                    field.offset,
                    input_member(plan, node, field)
                )?;
            }
        }
        Kind::Enum(variants) => write_enum(output, node, variants)?,
        Kind::Sequence(element) | Kind::Array { element, .. } => {
            write_array(output, plan, node, *element)?;
        }
        Kind::Optional { value, offset } => {
            let payload = if plan.nullable_value(*value) {
                "value.value"
            } else {
                "value"
            };
            writeln!(
                output,
                "    storage.u8[offset] = value === null ? 0 : 1;\n    if (value !== null) {{\n        $[write:{value}](storage, offset + {offset}, {payload}, cursor);\n    }}"
            )?;
        }
        Kind::Boxed(value) => {
            let child = &plan.nodes[*value];
            writeln!(
                output,
                "    const payloadOffset = cursor.reserve({}, {});\n    storage.u32[offset >>> 2] = payloadOffset - offset;\n    $[write:{value}](storage, payloadOffset, value, cursor);",
                child.layout.size(),
                child.layout.alignment()
            )?;
        }
    }
    writeln!(output, "}}")?;
    Ok(())
}

fn write_enum(output: &mut String, node: &Node, variants: &[Variant]) -> Result<(), GenerateError> {
    if node.is_value_enum() {
        writeln!(output, "    switch (value) {{")?;
        for variant in variants {
            writeln!(
                output,
                "        case {}.{}:",
                node.input_name(),
                variant.name
            )?;
        }
        writeln!(
            output,
            "            storage.u32[offset >>> 2] = value;\n            break;"
        )?;
    } else {
        writeln!(output, "    switch (value.kind) {{")?;
        for variant in variants {
            writeln!(
                output,
                "        case {}.{}:\n            storage.u32[offset >>> 2] = {};",
                node.kind_name(),
                variant.name,
                variant.tag
            )?;
            for field in &variant.fields {
                writeln!(
                    output,
                    "            $[write:{}](storage, offset + {}, value.{}, cursor);",
                    field.ty, field.offset, field.name
                )?;
            }
            writeln!(output, "            break;")?;
        }
    }
    writeln!(
        output,
        "        default: throw new globalThis.RangeError(\"Unknown enum tag.\");\n    }}"
    )?;
    Ok(())
}

fn write_array(
    output: &mut String,
    plan: &TypeGraph,
    node: &Node,
    element: Id,
) -> Result<(), GenerateError> {
    let element_node = &plan.nodes[element];
    if matches!(node.kind, Kind::Sequence(_)) {
        let clear = if plan.writes_all_bytes(element) {
            ", typeof value === \"number\""
        } else {
            ""
        };
        writeln!(
            output,
            "    const length = intrlay.count(value);\n    const payloadOffset = cursor.reserve(length * {}, {}{clear});\n    storage.u32[offset >>> 2] = payloadOffset - offset;\n    storage.u32[(offset >>> 2) + 1] = length;",
            element_node.layout.size(),
            element_node.layout.alignment()
        )?;
    } else {
        writeln!(output, "    const payloadOffset = offset;")?;
    }
    let count = if matches!(node.kind, Kind::Sequence(_)) {
        "length"
    } else {
        "value.length"
    };
    let bulk_scalar = plan.numeric_element(element).filter(|scalar| {
        // Node 24 / V8: set dispatch costs more than a short fixed loop.
        // Byte loops remain competitive longer than wider numeric lanes.
        let loop_limit = if scalar.layout().size() == 1 { 16 } else { 8 };
        !matches!(node.kind, Kind::Array { length, .. } if length <= loop_limit)
    });
    writeln!(output, "    if (typeof value !== \"number\") {{")?;
    let indent = if let Some(scalar) = bulk_scalar {
        // The input contract already requires ArrayLike. ArrayBuffer views here
        // are typed arrays; set also preserves conversion between numeric lanes.
        writeln!(
            output,
            "        if (globalThis.ArrayBuffer.isView(value)) {{\n            storage.{}.set(value, {});\n        }} else {{",
            storage_name(scalar),
            storage_index(scalar, "payloadOffset")
        )?;
        "            "
    } else {
        "        "
    };
    writeln!(
        output,
        "{indent}for (let index = 0; index < {count}; ++index) {{\n{indent}    $[write:{element}](storage, payloadOffset + index * {}, value[index]!, cursor);\n{indent}}}",
        element_node.layout.size()
    )?;
    if bulk_scalar.is_some() {
        writeln!(output, "        }}")?;
    }
    writeln!(output, "    }}")?;
    Ok(())
}

fn view(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
    storage: ViewStorage,
) -> Result<(), GenerateError> {
    let name = plan.view_name(id);
    writeln!(output)?;
    documentation::write(
        output,
        &crate::documentation::with_note(
            &node.docs,
            "Borrowed fixed-layout view. The caller retains the backing buffer.",
        ),
        "",
    )?;
    // Keep storage only for emitted operations, not for disabled accessors.
    let reusable = node.options.emits_wrap();
    let (binding, declaration, modifier) = if reusable {
        ("$[bound_storage]", "private $[bound_storage]", "")
    } else {
        ("$[storage]", "public readonly $[storage]", "readonly ")
    };
    let mut fields = String::new();
    let mut initializers = String::new();
    let mut updates = String::new();
    for (key, value) in [
        ("offset", "offset"),
        ("element_offset", "offset + storage.u32[offset >>> 2]!"),
        ("element_count", "storage.u32[(offset >>> 2) + 1]!"),
    ] {
        if storage.fields().contains(&key) {
            write!(fields, "\n    private {modifier}$[{key}]: number;")?;
            write!(initializers, "\n        this.$[{key}] = {value};")?;
            if reusable {
                write!(updates, "\n        reuse.$[{key}] = {value};")?;
            }
        }
    }
    let offset = if initializers.is_empty() {
        "_offset"
    } else {
        "offset"
    };
    writeln!(
        output,
        "export class {name} {{\n    public static readonly $[byte_size] = {};\n    public static readonly $[alignment] = {};\n    {declaration}: intrlay.Storage;{fields}\n\n    public constructor(bytes: globalThis.Uint8Array | intrlay.Storage, {offset} = 0) {{\n        const storage = bytes instanceof intrlay.Storage ? bytes : new intrlay.Storage(bytes);\n        this.{binding} = storage;{initializers}\n    }}",
        node.layout.size(),
        node.buffer_alignment,
    )?;
    if reusable {
        writeln!(
            output,
            r"
    public get $[storage](): intrlay.Storage {{ return this.$[bound_storage]; }}

    public static $[wrap](storage: intrlay.Storage, reuse?: {name}, offset = 0): {name} {{
        if (reuse === undefined) {{
            return new {name}(storage, offset);
        }}

        reuse.$[bound_storage] = storage;{updates}
        return reuse;
    }}"
        )?;
    }
    if node.options.generation.create {
        construction_methods(output, plan, node.codec, &name)?;
    }
    view_members(output, plan, id, node)?;
    writeln!(output, "}}")?;
    Ok(())
}

fn construction_methods(
    output: &mut String,
    plan: &TypeGraph,
    codec: Id,
    name: &str,
) -> Result<(), GenerateError> {
    let input = input_type(plan, codec);
    let compute_size = compute_size(plan, codec, name);
    let measured_value = if plan.has_payload(codec) {
        "value"
    } else {
        "_value"
    };
    let clear_header = if plan.writes_all_bytes(codec) {
        ", false"
    } else {
        ""
    };
    let (owned, borrowed, end) = if plan.has_payload(codec) {
        (
            format!(
                "const cursor = new intrlay.Cursor({name}.$[byte_size]);\n        $[write:{codec}](storage, 0, value, cursor);\n        cursor.finish(bytes.byteLength);"
            ),
            format!(
                "const cursor = intrlay.beginWrite(bytes, {name}.$[byte_size]);\n        $[write:{codec}](storage, 0, value, cursor);"
            ),
            "cursor.end".to_owned(),
        )
    } else {
        let write = format!("$[write:{codec}](storage, 0, value, undefined);");
        (write.clone(), write, format!("{name}.$[byte_size]"))
    };
    let in_place = format!(
        "const storage = intrlay.writeStorage(bytes, {name}.$[byte_size], {name}.$[alignment]{clear_header});\n        {borrowed}"
    );
    writeln!(
        output,
        r"
    public static $[compute_byte_length]({measured_value}: {input}): number {{
        {compute_size}
    }}

    public static $[create](value: {input}): {name} {{
        const bytes = new globalThis.Uint8Array({name}.$[compute_byte_length](value));
        const storage = new intrlay.Storage(bytes);
        {owned}
        return new {name}(storage);
    }}

    public static $[create_in_place](bytes: globalThis.Uint8Array | intrlay.EncodingBuffer, value: {input}): {name} {{
        {in_place}
        return new {name}(intrlay.finishWrite(bytes, storage, {end}));
    }}

    public static $[write_into](bytes: globalThis.Uint8Array | intrlay.EncodingBuffer, value: {input}): number {{
        {in_place}
        return {end};
    }}"
    )?;
    Ok(())
}

fn view_members(
    output: &mut String,
    plan: &TypeGraph,
    id: Id,
    node: &Node,
) -> Result<(), GenerateError> {
    if node.options.value_generation().setters && !plan.has_payload(id) {
        let codec = node.codec;
        method(
            output,
            &format!("public $[replace](value: {}): void", input_type(plan, id)),
            &format!("$[write:{codec}](this.$[storage], this.$[offset], value, undefined);"),
            "Replaces the inline value without reallocating its backing storage.",
        )?;
    }
    match &node.kind {
        Kind::Record(fields) => {
            for field in fields {
                let api = Accessor::field(plan, node, field, None);
                field_view(output, plan, field, &api, None)?;
            }
        }
        Kind::Enum(variants) => {
            if node.options.generation.getters {
                writeln!(
                    output,
                    "\n    public get $[tag](): {} {{ return this.$[storage].u32[this.$[offset] >>> 2]! as {}; }}",
                    node.tag_type_name(),
                    node.tag_type_name(),
                )?;
            }
            for variant in variants {
                for field in &variant.fields {
                    let api = Accessor::field(plan, node, field, Some(variant));
                    field_view(output, plan, field, &api, Some(variant.tag))?;
                }
            }
        }
        Kind::Sequence(element) | Kind::Array { element, .. } => {
            sequence_view(output, plan, node, *element)?;
        }
        _ => {
            let api = Accessor::root(plan, id)?;
            if api.getter {
                let ty = output_type(plan, id, node.options.exposure);
                let read = load::Read {
                    id,
                    offset: "this.$[offset]",
                    exposure: node.options.exposure,
                    tag: None,
                };
                getter(output, plan, &api, &ty, &read, "")?;
            }
            if let Some(setter) = &api.setter {
                let mutation = &setter.mutation;
                let signature = if setter.property {
                    format!("public set {}", setter.name)
                } else {
                    format!("public {}", setter.name)
                };
                if !api.getter {
                    writeln!(output)?;
                }
                method(
                    output,
                    &format!("{signature}(value: {})", input_type(plan, mutation.value)),
                    &mutation::body(plan, mutation, "this.$[offset]"),
                    "",
                )?;
            }
            if let Some(getter) = &api.get_into {
                field_helpers::get_into(
                    output,
                    plan,
                    getter,
                    "this.$[offset]",
                    None,
                    ReuseSource::Field,
                )?;
            }
        }
    }
    Ok(())
}

fn field_view(
    output: &mut String,
    plan: &TypeGraph,
    field: &Field,
    api: &Accessor,
    tag: Option<u32>,
) -> Result<(), GenerateError> {
    let name = &api.name;
    let position = format!("this.$[offset] + {}", field.offset);
    field_helpers::emit(
        output,
        plan,
        &api.helpers,
        field,
        &position,
        tag.map(|tag| (tag, "this.$[offset]")),
        false,
    )?;
    let has_getter = api.getter;
    if has_getter {
        let optional = if tag.is_some() { " | undefined" } else { "" };
        let ty = format!(
            "{}{optional}",
            output_type(plan, field.ty, field.options.exposure)
        );
        let read = load::Read {
            id: field.ty,
            offset: &position,
            exposure: field.options.exposure,
            tag: tag.map(|tag| (tag, "this.$[offset]")),
        };
        getter(output, plan, api, &ty, &read, &field.docs)?;
    }
    if let Some(setter) = &api.setter {
        let mutation = &setter.mutation;
        let guard = tag.map_or(String::new(), |tag| {
            format!(
                "if (this.$[storage].u32[this.$[offset] >>> 2] !== {tag}) {{\n    return;\n}}\n"
            )
        });
        let signature = if setter.property {
            format!(
                "public set {name}(value: {})",
                input_type(plan, mutation.value)
            )
        } else {
            format!(
                "public {}(value: {}): void",
                setter.name.clone(),
                input_type(plan, mutation.value)
            )
        };
        if !has_getter {
            writeln!(output)?;
        }
        method(
            output,
            &signature,
            &format!("{guard}{}", mutation::body(plan, mutation, &position)),
            &field.docs,
        )?;
    }
    if let Some(getter) = &api.get_into {
        field_helpers::get_into(
            output,
            plan,
            getter,
            &position,
            tag.map(|tag| (tag, "this.$[offset]")),
            ReuseSource::Field,
        )?;
    }
    Ok(())
}

fn getter(
    output: &mut String,
    plan: &TypeGraph,
    api: &Accessor,
    ty: &str,
    read: &load::Read<'_>,
    docs: &str,
) -> Result<(), GenerateError> {
    let name = &api.name;
    writeln!(output)?;
    method(
        output,
        &format!("public get {name}(): {ty}"),
        &load::body(plan, read),
        docs,
    )
}

fn method(
    output: &mut String,
    signature: &str,
    body: &str,
    docs: &str,
) -> Result<(), GenerateError> {
    let inline = format!("    {signature} {{ {body} }}");
    documentation::write(output, docs, "    ")?;
    if inline.len() <= 120 && !body.contains('\n') {
        writeln!(output, "{inline}")?;
    } else {
        let body = body.replace('\n', "\n        ");
        writeln!(output, "    {signature} {{\n        {body}\n    }}")?;
    }
    Ok(())
}

fn output_type(plan: &TypeGraph, id: Id, exposure: Exposure) -> String {
    if !matches!(exposure, Exposure::TypedArray(_))
        && let Some(field) = plan.folded_field(id)
    {
        return output_type(plan, field.ty, field.options.exposure);
    }
    if let Exposure::TypedArray(scalar) = exposure {
        return array_type(scalar).into();
    }
    match &plan.nodes[id].kind {
        Kind::Scalar(scalar) => scalar_type(*scalar).into(),
        Kind::Enum(_) if plan.nodes[id].is_value_enum() => plan.nodes[id].tag_type_name(),
        Kind::Unit => "null".into(),
        Kind::String => "string".into(),
        Kind::Optional { value, .. } => {
            let payload = output_type(plan, *value, plan.nodes[*value].options.exposure);
            if plan.nullable_value(*value) {
                format!("intrlay.Some<{payload}> | null")
            } else {
                format!("{payload} | null")
            }
        }
        Kind::Boxed(value) => output_type(plan, *value, plan.nodes[*value].options.exposure),
        _ => plan.view_name(id),
    }
}

fn store(scalar: Scalar, offset: &str, value: &str) -> String {
    let value = if scalar == Scalar::Bool {
        format!("({value} ? 1 : 0)")
    } else {
        value.into()
    };
    format!(
        "storage.{}[{}] = {value}",
        storage_name(scalar),
        storage_index(scalar, offset)
    )
}

fn storage_index(scalar: Scalar, offset: &str) -> String {
    // Encoded byte offsets use the full u32 range, including its sign bit.
    let shift = scalar.layout().size().trailing_zeros();
    if shift == 0 {
        offset.into()
    } else {
        format!("({offset}) >>> {shift}")
    }
}

fn storage_name(scalar: Scalar) -> &'static str {
    match scalar {
        Scalar::Bool | Scalar::U8 => "u8",
        Scalar::I8 => "i8",
        Scalar::I16 => "i16",
        Scalar::U16 => "u16",
        Scalar::I32 => "i32",
        Scalar::U32 => "u32",
        Scalar::I64 => "i64",
        Scalar::U64 => "u64",
        Scalar::F32 => "f32",
        Scalar::F64 => "f64",
    }
}
fn array_type(scalar: Scalar) -> &'static str {
    match scalar {
        Scalar::Bool | Scalar::U8 => "globalThis.Uint8Array",
        Scalar::I8 => "globalThis.Int8Array",
        Scalar::I16 => "globalThis.Int16Array",
        Scalar::U16 => "globalThis.Uint16Array",
        Scalar::I32 => "globalThis.Int32Array",
        Scalar::U32 => "globalThis.Uint32Array",
        Scalar::I64 => "globalThis.BigInt64Array",
        Scalar::U64 => "globalThis.BigUint64Array",
        Scalar::F32 => "globalThis.Float32Array",
        Scalar::F64 => "globalThis.Float64Array",
    }
}
fn scalar_type(scalar: Scalar) -> &'static str {
    match scalar {
        Scalar::Bool => "boolean",
        Scalar::I64 | Scalar::U64 => "bigint",
        _ => "number",
    }
}
fn input_type(plan: &TypeGraph, id: Id) -> String {
    if let Some(ty) = numeric_input::input_type(plan, &plan.nodes[id]) {
        return ty;
    }
    match &plan.nodes[id].kind {
        Kind::Scalar(scalar) => scalar_type(*scalar).into(),
        Kind::Unit => "null".into(),
        Kind::String => "string".into(),
        Kind::Record(_) | Kind::Enum(_) => plan.input_name(id),
        Kind::Sequence(element) => {
            let count = if plan.zeroable(*element) {
                " | intrlay.ZeroedSequence"
            } else {
                ""
            };
            format!(
                "globalThis.ArrayLike<{}>{count}",
                input_type(plan, *element)
            )
        }
        Kind::Array { element, .. } => {
            let zeroed = if plan.zeroable(id) {
                " | intrlay.Zeroed"
            } else {
                ""
            };
            format!(
                "globalThis.ArrayLike<{}>{zeroed}",
                input_type(plan, *element)
            )
        }
        Kind::Optional { value, .. } => {
            let value_type = input_type(plan, *value);
            if plan.nullable_value(*value) {
                format!("intrlay.Some<{value_type}> | null")
            } else {
                format!("{value_type} | null")
            }
        }
        Kind::Boxed(value) => input_type(plan, *value),
    }
}

fn sequence_view(
    output: &mut String,
    plan: &TypeGraph,
    node: &Node,
    element: Id,
) -> Result<(), GenerateError> {
    let child = &plan.nodes[element];
    let (position, length) = if let Kind::Array { length, .. } = node.kind {
        ("this.$[offset]".to_owned(), length.to_string())
    } else {
        (
            "this.$[element_offset]".into(),
            "this.$[element_count]".into(),
        )
    };
    writeln!(
        output,
        "\n    public get $[length](): number {{ return {length}; }}"
    )?;
    let api = CollectionAccessors::new(plan, node, element);
    let offset = format!("({position}) + index * {}", child.layout.size());
    if api.getter {
        let index = load::index_parameter(plan, element, child.options.exposure);
        writeln!(output)?;
        method(
            output,
            &format!(
                "public $[get]({index}: number): {}",
                output_type(plan, element, child.options.exposure)
            ),
            &load::body(
                plan,
                &load::Read {
                    id: element,
                    offset: &offset,
                    exposure: child.options.exposure,
                    tag: None,
                },
            ),
            "",
        )?;
    }
    if let Some(mutation) = &api.setter {
        if !api.getter {
            writeln!(output)?;
        }
        method(
            output,
            &format!(
                "public $[set](index: number, value: {}): void",
                input_type(plan, mutation.value)
            ),
            &mutation::body(plan, mutation, &offset),
            "",
        )?;
    }
    if let Some(getter) = &api.get_into {
        field_helpers::get_into(output, plan, getter, &offset, None, ReuseSource::Element)?;
    }
    // Indexed projections add field helpers without changing the wire type.
    indexed::fields(output, plan, node, element, &position)
}

fn compute_size(plan: &TypeGraph, id: Id, name: &str) -> String {
    let size = format!("{name}.$[byte_size]");
    if !plan.has_payload(id) {
        return format!("return {size};");
    }
    format!(
        "const cursor = new intrlay.Cursor({size});\n        $[measure:{id}](value, cursor);\n        return cursor.end;"
    )
}

fn input_member(plan: &TypeGraph, node: &Node, field: &Field) -> String {
    if plan.folded_node(node).is_some() {
        "value".into()
    } else if node.tuple
        && let Some(index) = field.position
    {
        format!("value[{index}]")
    } else {
        format!("value.{}", field.name)
    }
}
