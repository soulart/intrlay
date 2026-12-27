//! Storage required by the final set of accessors in reference-type backends.

use intrlay_schema::Exposure;

use crate::{
    GenerateError,
    plan::{Id, Kind, Node, TypeGraph},
};

use super::{Accessor, CollectionAccessors, IndexedAccessors};

/// A variable-length collection reads its layout once on construction or rebind.
/// A length-only view never needs to follow the payload pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewStorage {
    Buffer,
    Offset,
    Count,
    Elements,
}

impl ViewStorage {
    pub fn for_view(plan: &TypeGraph, id: Id) -> Result<Self, GenerateError> {
        let node = &plan.nodes[id];
        if node.options.value_generation().setters && !plan.has_payload(id) {
            // Whole-value replacement addresses the inline header.
            return Ok(Self::Offset);
        }
        let offset = match node.kind {
            Kind::Sequence(element) => {
                return Ok(if accesses_elements(plan, node, element) {
                    Self::Elements
                } else {
                    Self::Count
                });
            }
            Kind::Array { element, .. } => accesses_elements(plan, node, element),
            Kind::Enum(_) if node.options.generation.getters => true,
            Kind::Record(_) | Kind::Enum(_) => node.fields().any(|(field, variant)| {
                let api = Accessor::field(plan, node, field, variant);
                api.setter.is_some()
                    || api.helpers.declarations(false).next().is_some()
                    || (api.getter
                        && (variant.is_some()
                            || plan.read_uses_offset(field.ty, field.options.exposure)))
            }),
            _ => {
                let api = Accessor::root(plan, id)?;
                api.setter.is_some()
                    || (api.getter && plan.read_uses_offset(id, node.options.exposure))
            }
        };
        Ok(if offset { Self::Offset } else { Self::Buffer })
    }

    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Buffer => &[],
            Self::Offset => &["offset"],
            Self::Count => &["element_count"],
            Self::Elements => &["element_offset", "element_count"],
        }
    }

    pub fn collection_fields(self) -> &'static [&'static str] {
        if self == Self::Offset {
            &[]
        } else {
            self.fields()
        }
    }
}

fn accesses_elements(plan: &TypeGraph, owner: &Node, element: Id) -> bool {
    let child = &plan.nodes[element];
    let api = CollectionAccessors::new(plan, owner, element);
    if api.setter.is_some()
        || (api.getter && plan.read_uses_offset(element, child.options.exposure))
        || IndexedAccessors::tag(plan, owner, child).is_some()
    {
        return true;
    }
    plan.folded_node(child).is_none()
        && child.fields().any(|(field, variant)| {
            let api = IndexedAccessors::new(plan, owner, child, field, variant);
            api.setter.is_some()
                || api.helpers.declarations(false).next().is_some()
                || (api.getter.is_some()
                    && (variant.is_some()
                        || plan.read_uses_offset(field.ty, field.options.exposure)))
        })
}

impl TypeGraph {
    /// Unit and empty numeric values can be read without consulting their address.
    pub fn read_uses_offset(&self, id: Id, exposure: Exposure) -> bool {
        if matches!(exposure, Exposure::TypedArray(_)) {
            return self.nodes[id].layout.size() != 0;
        }
        if let Some(field) = self.folded_field(id) {
            return self.read_uses_offset(field.ty, field.options.exposure);
        }
        !matches!(self.nodes[id].kind, Kind::Unit)
    }
}
