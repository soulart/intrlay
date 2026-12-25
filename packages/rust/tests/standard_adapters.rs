//! The standard adapters must work as nested codecs and borrowed encoding sources.

use std::{
    cmp::Reverse,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
    num::{self, Saturating, Wrapping},
    time::Duration,
};

use intrlay::{
    DecodeError, EncodeError, Intrlay, adapters as a, create, create_from,
    schema::{Layouts, Registry},
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn integer_duration_units_truncate_and_check_overflow() -> TestResult {
    let value = Duration::new(3, 123_456_789);
    macro_rules! check {
        ($codec:ty, $count:expr, $constructor:ident) => {{
            let bytes = create::<$codec>(&value)?;
            assert_eq!(u64::decode(bytes.as_ref(), 0)?, $count);
            assert_eq!(
                <$codec>::decode(bytes.as_ref(), 0)?,
                Duration::$constructor($count)
            );
            let max = Duration::$constructor(u64::MAX);
            let encoded = create_from::<$codec>(&max)?;
            assert_eq!(encoded.as_ref(), u64::MAX.to_le_bytes());
            assert_eq!(<$codec>::view(encoded.as_ref(), 0)?, max);
        }};
    }
    check!(a::DurationSeconds, 3, from_secs);
    check!(a::DurationMillis, 3_123, from_millis);
    check!(a::DurationMicros, 3_123_456, from_micros);
    check!(a::DurationNanos, 3_123_456_789, from_nanos);
    assert_eq!(
        a::DurationSeconds::decode(create::<a::DurationSeconds>(&Duration::MAX)?.as_ref(), 0)?,
        Duration::from_secs(u64::MAX),
    );

    for result in [
        create::<a::DurationMillis>(&Duration::MAX),
        create::<a::DurationMicros>(&Duration::MAX),
        create::<a::DurationNanos>(&Duration::MAX),
        create::<a::DurationSecondsF64>(&Duration::MAX),
        create_from::<Vec<a::DurationNanos>>(&[value, Duration::MAX][..]),
    ] {
        assert!(matches!(
            result,
            Err(EncodeError::InvalidValue(
                DecodeError::ValueOutOfRange { .. }
            ))
        ));
    }

    let mut bytes = create::<a::DurationNanos>(&value)?;
    let mut view = a::DurationNanos::view_mut(bytes.as_mut(), 0)?;
    assert!(view.replace(&Duration::MAX).is_err());
    assert_eq!(view.value(), value);
    Ok(())
}

#[test]
fn fractional_duration_requires_representable_seconds() -> TestResult {
    type Seconds = a::DurationSecondsF64;
    let value = Duration::from_millis(1750);
    let bytes = create::<Seconds>(&value)?;
    assert_eq!(bytes.as_ref(), 1.75_f64.to_le_bytes());
    assert_eq!(Seconds::decode(bytes.as_ref(), 0)?, value);
    assert_eq!(Seconds::view(&(-0.0_f64).to_le_bytes(), 0)?, Duration::ZERO);

    for raw in [
        f64::NEG_INFINITY,
        -0.5,
        f64::INFINITY,
        f64::NAN,
        Duration::MAX.as_secs_f64(),
    ] {
        let bytes = raw.to_le_bytes();
        let error = DecodeError::ValueOutOfRange { offset: 0 };
        assert_eq!(Seconds::view(&bytes, 0), Err(error.clone()));
        assert_eq!(Seconds::decode(&bytes, 0), Err(error));
    }
    Ok(())
}

#[test]
fn nonzero_checks_native_range_and_preserves_scalar_layout() -> TestResult {
    macro_rules! check {
        ($name:ident, $wire:ty, $value:expr) => {{
            let native = num::$name::new($value).ok_or("expected nonzero test value")?;
            let bytes = create_from::<a::$name>(&native)?;
            assert_eq!(bytes.as_ref(), <$wire>::to_le_bytes($value));
            assert_eq!(a::$name::decode(bytes.as_ref(), 0)?, native);
            let zero = <$wire>::to_le_bytes(0);
            let error = DecodeError::ValueOutOfRange { offset: 0 };
            assert_eq!(a::$name::view(&zero, 0), Err(error.clone()));
            assert_eq!(a::$name::decode(&zero, 0), Err(error));
        }};
    }
    check!(NonZeroU8, u8, u8::MAX);
    check!(NonZeroU16, u16, u16::MAX);
    check!(NonZeroU32, u32, u32::MAX);
    check!(NonZeroU64, u64, u64::MAX);
    check!(NonZeroUsize, u64, 123);
    check!(NonZeroI8, i8, i8::MIN);
    check!(NonZeroI16, i16, i16::MIN);
    check!(NonZeroI32, i32, i32::MIN);
    check!(NonZeroI64, i64, i64::MIN);
    check!(NonZeroIsize, i64, -123);
    assert_eq!(
        a::NonZeroUsize::decode(&u64::MAX.to_le_bytes(), 0).is_ok(),
        usize::BITS == 64
    );
    assert_eq!(
        a::NonZeroIsize::decode(&i64::MIN.to_le_bytes(), 0).is_ok(),
        isize::BITS == 64
    );
    Ok(())
}

#[test]
fn transparent_wrappers_reuse_the_inner_codec() -> TestResult {
    type Id = a::Reverse<a::Wrapping<a::Saturating<a::NonZeroU32>>>;
    type Labels = a::Reverse<Vec<String>>;
    let id = num::NonZeroU32::MIN;
    let ids = [Reverse(Wrapping(Saturating(id))); 3];
    let mut bytes = create_from::<Vec<Id>>(&ids[..])?;
    assert_eq!(bytes.as_ref(), create::<Vec<u32>>(&vec![1; 3])?.as_ref());
    let mut result = [Reverse(Wrapping(Saturating(num::NonZeroU32::MAX))); 3];
    Vec::<Id>::view(bytes.as_ref(), 0)?.copy_to(&mut result);
    assert_eq!(result, ids);

    let last = bytes.as_ref().len() - size_of::<u32>();
    bytes.as_mut()[last..].fill(0);
    let error = DecodeError::ValueOutOfRange { offset: last };
    assert_eq!(Vec::<Id>::validate(bytes.as_ref(), 0), Err(error.clone()));
    assert_eq!(Vec::<Id>::decode(bytes.as_ref(), 0), Err(error));

    let labels = create_from::<Labels>(&Reverse(&["one", "two"][..]))?;
    assert_eq!(
        Labels::decode(labels.as_ref(), 0)?,
        Reverse(vec!["one".into(), "two".into()])
    );
    Ok(())
}

#[derive(Debug, PartialEq, Intrlay)]
struct Endpoints {
    #[intrlay(with = Vec<a::IpAddr>)]
    addresses: Vec<IpAddr>,
    #[intrlay(with = Vec<Option<a::SocketAddr>>)]
    sockets: Vec<Option<SocketAddr>>,
}

#[test]
fn network_codecs_preserve_octets_and_ipv6_metadata() -> TestResult {
    let v4 = Ipv4Addr::new(192, 0, 2, 3);
    let v6 = Ipv6Addr::new(0x2001, 0xdb8, 1, 2, 3, 4, 5, 6);
    assert_eq!(create::<a::Ipv4Addr>(&v4)?.as_ref(), v4.octets());
    assert_eq!(create::<a::Ipv6Addr>(&v6)?.as_ref(), v6.octets());
    let socket4 = SocketAddrV4::new(v4, 443);
    let socket6 = SocketAddrV6::new(v6, 65535, 0x1234, 7);
    let native_ip = IpAddr::V4(v4);
    let ip_view = a::IpAddrView::create(&native_ip)?;
    assert_eq!(IpAddr::from(ip_view), native_ip);
    let socket_view = a::SocketAddrView::create(&socket4.into())?;
    assert_eq!(SocketAddr::from(socket_view), SocketAddr::V4(socket4));
    let endpoints = Endpoints {
        addresses: vec![v4.into(), v6.into()],
        sockets: vec![Some(socket4.into()), None, Some(socket6.into())],
    };
    let input = EndpointsInput {
        addresses: endpoints.addresses.as_slice(),
        sockets: endpoints.sockets.as_slice(),
    };
    let bytes = create_from::<Endpoints>(&input)?;
    assert_eq!(bytes.as_ref(), create::<Endpoints>(&endpoints)?.as_ref());
    assert_eq!(Endpoints::decode(bytes.as_ref(), 0)?, endpoints);
    let mut socket = create::<a::SocketAddr>(&socket6.into())?;
    let view = a::SocketAddr::view(socket.as_ref(), 0)?;
    let a::SocketAddrVariantView::V6(fields) = view.variant() else {
        return Err("wrong address family".into());
    };
    assert_eq!(fields.ip().get(0), Some(0x20));
    assert_eq!(fields.port(), 65535);
    assert_eq!(fields.flowinfo(), 0x1234);
    assert_eq!(fields.scope_id(), 7);

    socket.as_mut()[..4].copy_from_slice(&2_u32.to_le_bytes());
    assert!(a::SocketAddr::view(socket.as_ref(), 0).is_err());
    assert!(a::SocketAddr::decode(socket.as_ref(), 0).is_err());

    let mut registry = Registry::new();
    registry.export::<Endpoints>("Endpoints");
    Layouts::new(&registry.finish()).validate()?;
    Ok(())
}
