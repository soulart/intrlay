use std::{
    cmp::Reverse as NativeReverse,
    marker::PhantomData,
    num::{self, Saturating as NativeSaturating, Wrapping as NativeWrapping},
};

use super::scalar::scalar_codec;
use crate::schema::{Describe, Registry, Type};
use crate::{
    DecodeError, Decoder, EncodeError, EncodeSource, Initialization, Intrlay, SizeCursor,
    Validator, Writer,
};

macro_rules! nonzero {
    ($name:ident, $integer:ty, $wire:ty) => {
        scalar_codec! {
            #[doc = concat!("Encodes [`std::num::", stringify!($name), "`] as `", stringify!($wire), "`, rejecting zero on decode.")]
            $name: num::$name => $wire,
            // NonZero has the same layout as its integer, excluding zero.
            native_layout = <$wire as Intrlay>::NATIVE_LAYOUT && <$integer>::BITS == <$wire>::BITS,
            all_bits_valid = false, zeroable = false, infallible_write = true,
            encode(value) { Some(value.get() as $wire) }
            restore(raw) { num::$name::new(<$integer>::try_from(raw).ok()?) }
        }
    };
}

nonzero!(NonZeroU8, u8, u8);
nonzero!(NonZeroU16, u16, u16);
nonzero!(NonZeroU32, u32, u32);
nonzero!(NonZeroU64, u64, u64);
nonzero!(NonZeroUsize, usize, u64);
nonzero!(NonZeroI8, i8, i8);
nonzero!(NonZeroI16, i16, i16);
nonzero!(NonZeroI32, i32, i32);
nonzero!(NonZeroI64, i64, i64);
nonzero!(NonZeroIsize, isize, i64);

macro_rules! transparent_wrapper {
    ($codec:ident, $native:ident) => {
        #[doc = concat!("Uses the inner codec `C` directly for `", stringify!($codec), "<T>`.")]
        pub struct $codec<C>(PhantomData<C>);

        impl<C: Describe> Describe for $codec<C> {
            fn describe(registry: &mut Registry) -> Type {
                C::describe(registry)
            }
        }

        // SAFETY: These standard transparent wrappers impose no extra invariants.
        // Delegation preserves the inner representation and consumes no extra depth.
        unsafe impl<C: Intrlay> Intrlay for $codec<C> {
            const FORWARDS_VALIDATION: bool = C::FORWARDS_VALIDATION;
            type Value = $native<C::Value>;
            type View<'a> = C::View<'a>;
            type ViewMut<'a> = C::ViewMut<'a>;
            const LAYOUT: crate::layout::Layout = C::LAYOUT;
            const NATIVE_LAYOUT: bool = C::NATIVE_LAYOUT;
            const VALIDATE_AFTER_COPY: bool = C::VALIDATE_AFTER_COPY;
            const ALL_BITS_VALID: bool = C::ALL_BITS_VALID;
            const FIXED_DECODE_DEPTH: Option<usize> = C::FIXED_DECODE_DEPTH;
            const ZEROABLE: bool = C::ZEROABLE;
            const HAS_PAYLOAD: bool = C::HAS_PAYLOAD;
            const IN_PLACE_WRITE: bool = C::IN_PLACE_WRITE;
            const WRITES_FIXED_LAYOUT: bool = C::WRITES_FIXED_LAYOUT;
            const INITIALIZATION: Initialization = C::INITIALIZATION;
            const WRITES_ALL_BYTES: bool = C::WRITES_ALL_BYTES;

            fn measure(value: &Self::Value, cursor: &mut SizeCursor) -> Result<(), EncodeError> {
                C::measure(&value.0, cursor)
            }
            fn write(
                value: &Self::Value,
                writer: &mut Writer<'_>,
                offset: usize,
            ) -> Result<(), EncodeError> {
                C::write(&value.0, writer, offset)
            }
            unsafe fn view_unchecked(bytes: &[u8], offset: usize) -> Self::View<'_> {
                // SAFETY: The wire layout is exactly C's.
                unsafe { C::view_unchecked(bytes, offset) }
            }
            unsafe fn view_mut_unchecked(bytes: &mut [u8], offset: usize) -> Self::ViewMut<'_> {
                // SAFETY: The exclusive borrow covers the same C value.
                unsafe { C::view_mut_unchecked(bytes, offset) }
            }
            fn validate_fields(
                validator: &mut Validator<'_>,
                offset: usize,
            ) -> Result<(), DecodeError> {
                C::validate_fields(validator, offset)
            }
            fn decode_from(
                decoder: &mut Decoder<'_>,
                offset: usize,
            ) -> Result<Self::Value, DecodeError> {
                C::decode_from(decoder, offset).map($native)
            }
            unsafe fn decode_unchecked(bytes: &[u8], offset: usize) -> Self::Value {
                // SAFETY: The caller supplies a valid C encoding.
                $native(unsafe { C::decode_unchecked(bytes, offset) })
            }
        }

        // SAFETY: Both the input and the codec have their inner layout.
        unsafe impl<C: Intrlay, S: EncodeSource<C>> EncodeSource<$codec<C>> for $native<S> {
            const NATIVE_LAYOUT: bool = S::NATIVE_LAYOUT;
            const WRITES_FIXED_LAYOUT: bool = S::WRITES_FIXED_LAYOUT;
            const INITIALIZATION: Initialization = S::INITIALIZATION;
            const WRITES_ALL_BYTES: bool = S::WRITES_ALL_BYTES;

            fn measure(&self, cursor: &mut SizeCursor) -> Result<(), EncodeError> {
                self.0.measure(cursor)
            }
            fn write(&self, writer: &mut Writer<'_>, offset: usize) -> Result<(), EncodeError> {
                self.0.write(writer, offset)
            }
        }
    };
}

transparent_wrapper!(Wrapping, NativeWrapping);
transparent_wrapper!(Saturating, NativeSaturating);
transparent_wrapper!(Reverse, NativeReverse);
