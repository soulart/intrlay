//! Resolve an accessor's location without constructing intermediate views.

use intrlay_schema::{Exposure, Scalar};

use super::{Field, Id, Kind, Node, TypeGraph};

pub enum RegionStep {
    /// Check presence, then advance to the inline payload.
    Optional(usize),
    /// Follow the relative pointer at the current location.
    FollowPointer,
}

pub struct Region {
    pub target: Id,
    pub exposure: Exposure,
    pub steps: Vec<RegionStep>,
}

impl Region {
    pub fn optional(&self) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step, RegionStep::Optional(_)))
    }
}

impl TypeGraph {
    /// Leave a sequence at its header. Rebinding needs both the offset and
    /// count, whereas a numeric component accessor needs the payload address.
    pub fn region(&self, id: Id, exposure: Exposure) -> Option<Region> {
        self.resolve_region(id, exposure, |_, _| {})
    }

    /// Indexed helpers need a navigation getter even when ordinary values
    /// are omitted. Option and Box preserve the current configuration.
    pub fn indexed_collection(&self, field: &Field, mut indexed: Option<bool>) -> bool {
        let region = self.resolve_region(field.ty, field.options.exposure, |wrapper, inner| {
            // As in view discovery, the use overrides declaration defaults
            // and the wrapper's own field has the most specific setting.
            indexed = inner
                .options
                .view
                .indexed_fields
                .or(indexed)
                .or(wrapper.options.view.indexed_fields);
        });
        indexed == Some(true)
            && region.is_some_and(|region| {
                matches!(region.exposure, Exposure::Fields)
                    && matches!(
                        self.nodes[region.target].kind,
                        Kind::Array { .. } | Kind::Sequence(_)
                    )
            })
    }

    fn resolve_region(
        &self,
        id: Id,
        exposure: Exposure,
        mut on_fold: impl FnMut(&Node, &Field),
    ) -> Option<Region> {
        let mut region = Region {
            target: id,
            exposure,
            steps: Vec::new(),
        };
        // A cycle consisting entirely of wrappers has no reachable value.
        for _ in 0..self.nodes.len() {
            if matches!(region.exposure, Exposure::TypedArray(_)) {
                return Some(region);
            }
            if let Some(field) = self.folded_field(region.target) {
                on_fold(&self.nodes[region.target], field);
                region.target = field.ty;
                region.exposure = field.options.exposure;
                continue;
            }
            region.target = match self.nodes[region.target].kind {
                Kind::Optional { value, offset } => {
                    region.steps.push(RegionStep::Optional(offset));
                    value
                }
                Kind::Boxed(value) => {
                    region.steps.push(RegionStep::FollowPointer);
                    value
                }
                _ => return Some(region),
            };
            region.exposure = self.nodes[region.target].options.exposure;
        }
        None
    }

    pub fn numeric_region(&self, field: &Field) -> Option<(Scalar, Region)> {
        if !self.backend.native_numeric_array_views {
            return None;
        }
        let mut region = self.region(field.ty, field.options.exposure)?;
        let Exposure::TypedArray(scalar) = region.exposure else {
            return None;
        };
        if matches!(self.nodes[region.target].kind, Kind::Sequence(_)) {
            region.steps.push(RegionStep::FollowPointer);
        }
        Some((scalar, region))
    }
}
