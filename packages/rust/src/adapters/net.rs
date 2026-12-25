//! IP addresses use network-order octets. Socket metadata uses ordinary
//! Intrlay scalar encodings, independent of the OS socket ABI.

use std::net as native;

use crate::schema::{Describe, Registry, Type};
use crate::{
    DecodeError, Decoder, EncodeError, EncodeSource, Initialization, Intrlay, SizeCursor,
    Validator, Writer,
};

// SocketAddr + V4/V6 already names the generated variant payloads.
// Keep the standalone record names distinct across all target languages.
/// An IPv4 address and port.
#[derive(Clone, Copy, Intrlay)]
#[intrlay(
    name = "Ipv4SocketAddr",
    rust(name = "SocketAddrV4"),
    remote = native::SocketAddrV4,
    from = SocketAddrV4::restore
)]
pub struct SocketAddrV4 {
    /// IPv4 octets in network order.
    #[intrlay(with = Ipv4Addr, getter = native::SocketAddrV4::ip)]
    pub ip: native::Ipv4Addr,
    /// Port number.
    #[intrlay(getter = native::SocketAddrV4::port)]
    pub port: u16,
}

impl SocketAddrV4 {
    fn restore(value: Self) -> native::SocketAddrV4 {
        native::SocketAddrV4::new(value.ip, value.port)
    }
}

/// An IPv6 socket address, including flow information and scope.
#[derive(Clone, Copy, Intrlay)]
#[intrlay(
    name = "Ipv6SocketAddr",
    rust(name = "SocketAddrV6"),
    remote = native::SocketAddrV6,
    from = SocketAddrV6::restore
)]
pub struct SocketAddrV6 {
    /// IPv6 octets in network order.
    #[intrlay(with = Ipv6Addr, getter = native::SocketAddrV6::ip)]
    pub ip: native::Ipv6Addr,
    /// Port number.
    #[intrlay(getter = native::SocketAddrV6::port)]
    pub port: u16,
    /// IPv6 flow information.
    #[intrlay(getter = native::SocketAddrV6::flowinfo)]
    pub flowinfo: u32,
    /// IPv6 scope identifier.
    #[intrlay(getter = native::SocketAddrV6::scope_id)]
    pub scope_id: u32,
}

impl SocketAddrV6 {
    fn restore(value: Self) -> native::SocketAddrV6 {
        native::SocketAddrV6::new(value.ip, value.port, value.flowinfo, value.scope_id)
    }
}

/// IP address with a tagged address family.
#[derive(Intrlay)]
#[intrlay(remote = native::IpAddr)]
pub enum IpAddr {
    /// IPv4 octets.
    V4(#[intrlay(name = "octets", with = Ipv4Addr)] native::Ipv4Addr),
    /// IPv6 octets.
    V6(#[intrlay(name = "octets", with = Ipv6Addr)] native::Ipv6Addr),
}

/// Socket address with a tagged address family.
#[derive(Intrlay)]
#[intrlay(remote = native::SocketAddr)]
pub enum SocketAddr {
    /// IPv4 address and port.
    V4(#[intrlay(name = "address", with = SocketAddrV4)] native::SocketAddrV4),
    /// IPv6 address, port, flow information and scope.
    V6(#[intrlay(name = "address", with = SocketAddrV6)] native::SocketAddrV6),
}

macro_rules! octets {
    ($codec:ident, $size:literal) => {
        #[doc = concat!("Network-order octets for [`std::net::", stringify!($codec), "`].")]
        pub struct $codec;

        impl Describe for $codec {
            fn describe(registry: &mut Registry) -> Type {
                <[u8; $size]>::describe(registry)
            }
        }

        // SAFETY: Every sequence of exactly this many octets is a valid address.
        // Use the public conversion functions independently of native struct layout.
        unsafe impl Intrlay for $codec {
            type Value = native::$codec;
            type View<'a> = crate::SequenceView<'a, u8>;
            type ViewMut<'a> = crate::SequenceMut<'a, u8>;
            const LAYOUT: crate::layout::Layout = <[u8; $size]>::LAYOUT;
            const ALL_BITS_VALID: bool = true;
            const FIXED_DECODE_DEPTH: Option<usize> = Some(1);
            const ZEROABLE: bool = true;
            const IN_PLACE_WRITE: bool = true;
            const WRITES_FIXED_LAYOUT: bool = true;
            const INITIALIZATION: Initialization = Initialization::FIXED;

            fn measure(_: &Self::Value, _: &mut SizeCursor) -> Result<(), EncodeError> {
                Ok(())
            }

            fn write(
                value: &Self::Value,
                writer: &mut Writer<'_>,
                offset: usize,
            ) -> Result<(), EncodeError> {
                <[u8; $size] as Intrlay>::write(&value.octets(), writer, offset)
            }

            unsafe fn view_unchecked(bytes: &[u8], offset: usize) -> Self::View<'_> {
                // SAFETY: The caller supplies a valid fixed-size array.
                unsafe { <[u8; $size]>::view_unchecked(bytes, offset) }
            }

            unsafe fn view_mut_unchecked(bytes: &mut [u8], offset: usize) -> Self::ViewMut<'_> {
                // SAFETY: The caller exclusively borrows the complete octet array.
                unsafe { <[u8; $size]>::view_mut_unchecked(bytes, offset) }
            }

            fn validate_fields(_: &mut Validator<'_>, _: usize) -> Result<(), DecodeError> {
                Ok(())
            }

            fn decode_from(
                decoder: &mut Decoder<'_>,
                offset: usize,
            ) -> Result<Self::Value, DecodeError> {
                Ok(native::$codec::from(decoder.read::<$size>(offset)?))
            }

            unsafe fn decode_unchecked(bytes: &[u8], offset: usize) -> Self::Value {
                // SAFETY: The caller guarantees that the octets are in bounds.
                native::$codec::from(unsafe { <[u8; $size]>::decode_unchecked(bytes, offset) })
            }
        }

        // SAFETY: The borrowed input uses the same fixed-size octet conversion.
        unsafe impl EncodeSource<$codec> for native::$codec {
            const WRITES_FIXED_LAYOUT: bool = true;
            const INITIALIZATION: Initialization = Initialization::FIXED;
            fn measure(&self, cursor: &mut SizeCursor) -> Result<(), EncodeError> {
                $codec::measure(self, cursor)
            }
            fn write(&self, writer: &mut Writer<'_>, offset: usize) -> Result<(), EncodeError> {
                $codec::write(self, writer, offset)
            }
        }
    };
}

octets!(Ipv4Addr, 4);
octets!(Ipv6Addr, 16);
