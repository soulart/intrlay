//! Member declarations shared by validation and target-specific source emission.
//!
//! These are API decisions, not a target-language syntax tree. Backends retain
//! their own method bodies and optimized load/store implementations.

mod field_helpers;
mod policy;
mod reuse;
mod view_storage;
pub use field_helpers::FieldHelpers;
pub use policy::{AccessorContext, ApiPolicy, DefaultApi, ViewName};
pub use reuse::{ReusableGetter, ReuseSource};
pub use view_storage::ViewStorage;

use intrlay_schema::ApiGeneration;

use crate::{
    GenerateError,
    plan::{Field, Id, Mutation, Node, TypeGraph, Variant, field_requests, indexed_requests},
    symbols,
};

/// Syntax supported for scalar-compatible assignments in a particular context.
#[derive(Clone, Copy)]
pub enum SetterSyntax {
    Method,
    Property,
    PropertyWithGetter,
    UntaggedProperty,
}

/// A setter's final name and the common encoding mutation it invokes.
pub struct Setter {
    pub name: String,
    pub property: bool,
    pub mutation: Mutation,
}

/// Declarations contributed by one record field, enum payload, or root value.
pub struct Accessor {
    pub name: String,
    pub generation: ApiGeneration,
    pub getter: bool,
    pub get_into: Option<ReusableGetter>,
    pub setter: Option<Setter>,
    pub mutable: Option<String>,
    pub replace: Option<String>,
    pub helpers: FieldHelpers,
}

impl Accessor {
    pub fn field(plan: &TypeGraph, node: &Node, field: &Field, variant: Option<&Variant>) -> Self {
        let (generation, reuse) = value_requests(plan, field, field_requests(node, field));
        let mut accessor = Self::new(
            plan,
            field.ty,
            |readonly| {
                variant.map_or_else(
                    || plan.backend.api.field_accessor(plan, field, readonly),
                    |variant| {
                        plan.backend
                            .api
                            .variant_accessor(plan, field, variant, readonly)
                    },
                )
            },
            generation,
            variant.is_some(),
            false,
        );
        accessor.helpers = FieldHelpers::field(plan, node, field, &accessor.name);
        accessor.get_into = ReusableGetter::resolve(
            plan,
            field.ty,
            field.options.exposure,
            reuse,
            Some(&accessor.name),
        );
        plan.backend.api.customize_accessor(
            plan,
            &mut accessor,
            AccessorContext {
                variant,
                root: false,
            },
        );
        accessor
    }

    pub fn root(plan: &TypeGraph, id: Id) -> Result<Self, GenerateError> {
        let node = &plan.nodes[id];
        let name = symbols::runtime_symbol(plan, "value")?;
        let mut accessor = Self::new(
            plan,
            id,
            |_| name,
            node.options.value_generation(),
            false,
            true,
        );
        let reuse = node
            .options
            .view_requests()
            .any(|request| request.reuse && request.value_generation().getters);
        accessor.get_into =
            ReusableGetter::resolve(plan, id, node.options.exposure, reuse, Some(&accessor.name));
        if let Some(setter) = &mut accessor.setter
            && !setter.property
        {
            setter.name = symbols::runtime_symbol(plan, "set")?;
        }
        plan.backend.api.customize_accessor(
            plan,
            &mut accessor,
            AccessorContext {
                variant: None,
                root: true,
            },
        );
        Ok(accessor)
    }

    fn new(
        plan: &TypeGraph,
        id: Id,
        name: impl FnOnce(bool) -> String,
        generation: ApiGeneration,
        tagged: bool,
        root: bool,
    ) -> Self {
        let getter = if root {
            generation.getters
        } else {
            needs_navigation_getter(plan, id, generation)
        };
        let mutation = generation.setters.then(|| plan.mutation(id)).flatten();
        let syntax = if root {
            plan.backend.root_setter
        } else {
            plan.backend.field_setter
        };
        let property = mutation.as_ref().is_some_and(|mutation| {
            mutation.property
                && match syntax {
                    SetterSyntax::Method => false,
                    SetterSyntax::Property => true,
                    SetterSyntax::PropertyWithGetter => generation.getters,
                    SetterSyntax::UntaggedProperty => !tagged,
                }
        });
        // Naming modifiers describe the emitted declaration, including whether
        // a setter shares its property or is a separate method.
        let name = name(!property);
        let setter = mutation.map(|mutation| {
            let setter_name = if property {
                name.clone()
            } else if root {
                String::new() // Resolved by `root` through the runtime naming role.
            } else {
                plan.backend.api.setter_name(plan, &name)
            };
            Setter {
                name: setter_name,
                property,
                mutation,
            }
        });
        Self {
            mutable: None,
            replace: None,
            name,
            generation,
            getter,
            get_into: None,
            setter,
            helpers: FieldHelpers::default(),
        }
    }

    /// Distinct declarations; a property getter/setter pair occupies one name.
    pub fn declarations(&self, read_only: bool) -> Vec<(&str, &'static str)> {
        let mut members = Vec::new();
        if self.getter || (!read_only && self.setter.as_ref().is_some_and(|setter| setter.property))
        {
            members.push((self.name.as_str(), "field accessor"));
        }
        if let Some(getter) = &self.get_into {
            members.push((&getter.name, "reusable field getter"));
        }
        if !read_only {
            if let Some(name) = &self.replace {
                members.push((name, "field replacement"));
            }
            if let Some(name) = &self.mutable {
                members.push((name, "field setter"));
            } else if let Some(setter) = &self.setter
                && !setter.property
            {
                members.push((&setter.name, "field setter"));
            }
        }
        members.extend(self.helpers.declarations(read_only));
        members
    }
}

/// Nested mutable values need an access path even when value reads are omitted.
fn needs_navigation_getter(plan: &TypeGraph, id: Id, generation: ApiGeneration) -> bool {
    generation.getters || (generation.setters && plan.borrows_content(id))
}

fn value_requests(
    plan: &TypeGraph,
    field: &Field,
    requests: impl Iterator<Item = crate::plan::AccessorRequest>,
) -> (ApiGeneration, bool) {
    let mut result = ApiGeneration {
        getters: false,
        setters: false,
        create: false,
    };
    let mut reuse = false;
    for request in requests {
        let mut generation = request.value_generation();
        if request.values == Some(false)
            && plan.indexed_collection(field, request.indexed_fields_override())
        {
            generation.getters = needs_navigation_getter(plan, field.ty, request.generation());
        }
        result.getters |= generation.getters;
        result.setters |= generation.setters;
        // A setter-only use or a separate request for reuse cannot add
        // a second getter to another use of the same shared view.
        reuse |= request.reuse && request.getters && generation.getters;
    }
    (result, reuse)
}

/// Element access shared by collection emission and target-specific name checks.
/// Backends choose named methods, operators, or language-defined special methods.
pub struct CollectionAccessors {
    pub getter: bool,
    pub get_into: Option<ReusableGetter>,
    pub setter: Option<Mutation>,
}

impl CollectionAccessors {
    pub fn new(plan: &TypeGraph, owner: &Node, element: Id) -> Self {
        let generation = owner.options.value_generation();
        // Reuse must be requested by a use that actually gets the element.
        // A separate indexed-only use cannot enable getInto on its own.
        let mut getter = false;
        let mut reuse = false;
        for request in owner.options.view_requests() {
            if request.element_getter()
                && needs_navigation_getter(plan, element, request.value_generation())
            {
                getter = true;
                reuse |= request.reuse && request.getters;
            }
        }
        Self {
            getter,
            get_into: ReusableGetter::resolve(
                plan,
                element,
                plan.nodes[element].options.exposure,
                reuse,
                None,
            ),
            setter: generation.setters.then(|| plan.mutation(element)).flatten(),
        }
    }
}

/// Indexed field and numeric-lane methods for reference-language collections.
pub struct IndexedAccessors {
    pub getter: Option<String>,
    pub get_into: Option<ReusableGetter>,
    pub setter: Option<Setter>,
    pub helpers: FieldHelpers,
}

impl IndexedAccessors {
    pub fn new(
        plan: &TypeGraph,
        owner: &Node,
        element: &Node,
        field: &Field,
        variant: Option<&Variant>,
    ) -> Self {
        let (generation, reuse) =
            value_requests(plan, field, indexed_requests(owner, element, field));
        let name = variant.map_or_else(
            || plan.backend.api.field_accessor(plan, field, true),
            |variant| {
                plan.backend
                    .api
                    .variant_accessor(plan, field, variant, true)
            },
        );
        let method = |prefix, suffix| {
            plan.names
                .method(&format!("{prefix}_{name}{suffix}"), false)
        };
        let helpers = FieldHelpers::indexed(plan, owner, element, field, &name);
        Self {
            getter: needs_navigation_getter(plan, field.ty, generation).then(|| method("get", "")),
            get_into: ReusableGetter::resolve(
                plan,
                field.ty,
                field.options.exposure,
                reuse,
                Some(&name),
            ),
            setter: generation
                .setters
                .then(|| plan.mutation(field.ty))
                .flatten()
                .map(|mutation| Setter {
                    name: method("set", ""),
                    property: false,
                    mutation,
                }),
            helpers,
        }
    }

    /// Payload enums need a discriminant without constructing an element view.
    pub fn tag(plan: &TypeGraph, owner: &Node, element: &Node) -> Option<String> {
        (matches!(element.kind, crate::plan::Kind::Enum(_))
            && owner.options.view_requests().any(|parent| {
                parent.indexed_fields()
                    && parent.getters
                    && element
                        .options
                        .accessor_requests()
                        .any(|child| child.follows(parent) && child.getters)
            }))
        .then(|| plan.names.method("get_tag", false))
    }

    pub fn declarations(&self) -> impl Iterator<Item = (&str, &'static str)> {
        [
            (self.getter.as_deref(), "indexed field accessor"),
            (
                self.get_into.as_ref().map(|getter| getter.name.as_str()),
                "reusable indexed field getter",
            ),
            (
                self.setter.as_ref().map(|setter| setter.name.as_str()),
                "indexed field accessor",
            ),
        ]
        .into_iter()
        .filter_map(|(name, role)| name.map(|name| (name, role)))
        .chain(self.helpers.declarations(false))
    }
}
