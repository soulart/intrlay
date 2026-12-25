//! Fixed-width adapters with native range constraints. Only whole native
//! values can be written through the mutable view.

macro_rules! scalar_codec {
    (
        $(#[$doc:meta])*
        $codec:ident: $native:ty => $wire:ty,
        native_layout = $native_layout:expr, all_bits_valid = $all_bits_valid:expr,
        zeroable = $zeroable:expr, infallible_write = $infallible:expr,
        encode($input:ident) $encode:block
        restore($raw:ident) $restore:block
    ) => {
        $(#[$doc])*
        pub struct $codec;

        impl $codec {
            fn to_wire($input: &$native) -> Option<$wire> $encode
            fn restore($raw: $wire) -> Option<$native> $restore
        }

        impl crate::schema::Describe for $codec {
            fn describe(registry: &mut crate::schema::Registry) -> crate::schema::Type {
                <$wire as crate::schema::Describe>::describe(registry)
            }
        }

        // SAFETY: The wire scalar covers the whole header. Validation and checked
        // reconstruction use the same conversion. Replacement checks the native
        // input before writing any bytes and never exposes the raw scalar for writes.
        unsafe impl crate::Intrlay for $codec {
            type Value = $native;
            type View<'a> = $native;
            type ViewMut<'a> = crate::ValueView<Self, &'a mut [u8]>;
            const LAYOUT: crate::layout::Layout = <$wire>::LAYOUT;
            const NATIVE_LAYOUT: bool = $native_layout;
            const ALL_BITS_VALID: bool = $all_bits_valid;
            const FIXED_DECODE_DEPTH: Option<usize> = if Self::ALL_BITS_VALID { Some(1) } else { None };
            const ZEROABLE: bool = $zeroable;
            const IN_PLACE_WRITE: bool = $infallible;
            const WRITES_FIXED_LAYOUT: bool = true;
            const INITIALIZATION: crate::Initialization = crate::Initialization::FIXED;

            fn measure(_: &$native, _: &mut crate::SizeCursor) -> Result<(), crate::EncodeError> {
                Ok(())
            }

            fn write(value: &$native, writer: &mut crate::Writer<'_>, offset: usize) -> Result<(), crate::EncodeError> {
                let raw = Self::to_wire(value).ok_or(crate::EncodeError::InvalidValue(
                    crate::DecodeError::ValueOutOfRange { offset },
                ))?;
                <$wire as crate::Intrlay>::write(&raw, writer, offset)
            }

            unsafe fn view_unchecked(bytes: &[u8], offset: usize) -> $native {
                // SAFETY: Valid bytes must pass the same conversion in validate_fields.
                unsafe { Self::restore(<$wire>::view_unchecked(bytes, offset)).unwrap_unchecked() }
            }

            unsafe fn view_mut_unchecked(bytes: &mut [u8], offset: usize) -> Self::ViewMut<'_> {
                // SAFETY: The caller guarantees a valid, exclusive scalar slot.
                unsafe { crate::ValueView::new_unchecked(bytes, offset) }
            }

            fn validate_fields(validator: &mut crate::Validator<'_>, offset: usize) -> Result<(), crate::DecodeError> {
                Self::restore(<$wire>::from_le_bytes(validator.read(offset)?))
                    .map(|_| ()).ok_or(crate::DecodeError::ValueOutOfRange { offset })
            }

            fn decode_from(decoder: &mut crate::Decoder<'_>, offset: usize) -> Result<$native, crate::DecodeError> {
                Self::restore(<$wire>::from_le_bytes(decoder.read(offset)?))
                    .ok_or(crate::DecodeError::ValueOutOfRange { offset })
            }

            unsafe fn decode_unchecked(bytes: &[u8], offset: usize) -> $native {
                // SAFETY: The caller guarantees a valid encoding for this codec.
                unsafe { Self::view_unchecked(bytes, offset) }
            }
        }

        // SAFETY: The input is precisely this codec's native value.
        unsafe impl crate::EncodeSource<$codec> for $native {
            const NATIVE_LAYOUT: bool = <$codec as crate::Intrlay>::NATIVE_LAYOUT;
            const WRITES_FIXED_LAYOUT: bool = true;
            const INITIALIZATION: crate::Initialization = crate::Initialization::FIXED;
            fn measure(&self, cursor: &mut crate::SizeCursor) -> Result<(), crate::EncodeError> {
                <$codec as crate::Intrlay>::measure(self, cursor)
            }
            fn write(&self, writer: &mut crate::Writer<'_>, offset: usize) -> Result<(), crate::EncodeError> {
                <$codec as crate::Intrlay>::write(self, writer, offset)
            }
        }
    };
}
pub(super) use scalar_codec;
