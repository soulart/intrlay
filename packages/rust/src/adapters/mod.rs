//! Explicit integrations for native owners and source-language library types.
//!
//! Select a codec with `#[intrlay(with = ...)]`; external libraries also require
//! their matching Cargo feature. [`Rc`] and [`Arc`] copy contents into independent
//! wire occurrences, preserving tree semantics rather than shared identity.
//! The original fields retain their library types. `smol_str` and `smallvec` retain the ordinary
//! string and sequence representations; their native storage strategy is not
//! part of the schema. `glam` exposes named fields and explicit aligned layouts.

mod shared;
pub use shared::{Arc, Rc};

mod numeric;
mod scalar;
pub use numeric::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroIsize, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroUsize, Reverse, Saturating, Wrapping,
};

#[cfg(feature = "derive")]
mod duration;
#[cfg(feature = "derive")]
pub use duration::{
    Duration, DurationFields, DurationInput, DurationMicros, DurationMillis, DurationNanos,
    DurationSeconds, DurationSecondsF64, DurationView,
};

#[cfg(feature = "derive")]
mod net;
#[cfg(feature = "derive")]
pub use net::*;

#[cfg(any(feature = "glam-0-33", feature = "glam-0-34"))]
#[path = "glam/size.rs"]
mod glam_size;

#[cfg(any(feature = "glam-0-33", feature = "glam-0-34"))]
macro_rules! glam_adapters {
    ($module:ident, $native:ident, $version:literal, $feature:literal) => {
        #[doc = concat!("Codecs for glam ", $version, ". Enable `", $feature, "` to use these native types.")]
        pub mod $module {
            use $native as native;
            include!("glam.rs");
        }
    };
}

#[cfg(feature = "glam-0-33")]
glam_adapters!(glam_0_33, glam_0_33, "0.33", "glam-0-33");
#[cfg(feature = "glam-0-34")]
glam_adapters!(glam_0_34, glam_0_34, "0.34", "glam-0-34");
#[cfg(feature = "smallvec")]
pub mod smallvec;
#[cfg(feature = "smol_str")]
pub mod smol_str;
