//! Reusable access to fields, projected fields and collection elements.

use intrlay_schema::Exposure;

use crate::plan::{Field, Id, Kind, Region, TypeGraph};

/// Indexed fields retain their source documentation and index precondition.
#[derive(Clone, Copy)]
pub enum RebindSource<'a> {
    Field,
    Indexed(&'a Field),
    Element,
}

impl RebindSource<'_> {
    pub fn docs(self, conditional: bool) -> String {
        let docs = match self {
            Self::Indexed(field) => TypeGraph::indexed_field_docs(field, false),
            Self::Field | Self::Element => String::new(),
        };
        if conditional {
            crate::documentation::with_note(
                &docs,
                "Returns false and leaves the destination unchanged when the value is absent.",
            )
        } else {
            docs
        }
    }
}

pub struct RebindGetter {
    pub name: String,
    pub region: Region,
}

impl RebindGetter {
    pub(super) fn resolve(
        plan: &TypeGraph,
        id: Id,
        exposure: Exposure,
        requested: bool,
        field: Option<&str>,
    ) -> Option<Self> {
        if !requested || !plan.backend.language.supports_accessor_generation() {
            return None;
        }
        let region = plan.region(id, exposure)?;
        let target = &plan.nodes[region.target];
        if matches!(region.exposure, Exposure::TypedArray(_))
            || target.is_value_enum()
            || !matches!(
                target.kind,
                Kind::Record(_) | Kind::Enum(_) | Kind::Sequence(_) | Kind::Array { .. }
            )
            || !target.options.emits_rebind()
        {
            return None;
        }

        let name = match field {
            Some(name) => plan.names.method(&format!("get_{name}_into"), false),
            None => plan.names.method("get_into", false),
        };
        Some(Self { name, region })
    }
}
