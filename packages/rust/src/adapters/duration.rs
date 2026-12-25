use std::time::Duration as Native;

use super::scalar::scalar_codec;
use crate::{DecodeError, Intrlay};

/// Lossless codec for [`std::time::Duration`] with whole seconds and subsecond nanoseconds.
#[derive(Clone, Copy, Intrlay)]
#[intrlay(remote = Native, validate = Duration::check, from = Duration::restore)]
pub struct Duration {
    /// Whole seconds.
    #[intrlay(getter = Native::as_secs)]
    pub secs: u64,
    /// Nanoseconds within the current second, always less than one billion.
    #[intrlay(getter = Native::subsec_nanos)]
    pub nanos: u32,
}

macro_rules! duration_units {
    ($codec:ident, $units:literal, $encode:ident, $restore:ident, $infallible:literal) => {
        scalar_codec! {
            #[doc = concat!("Whole ", $units, " as `u64`. Discards finer precision and rejects overflow.")]
            $codec: Native => u64,
            native_layout = false, all_bits_valid = true, zeroable = true, infallible_write = $infallible,
            encode(value) { u64::try_from(value.$encode()).ok() }
            restore(raw) { Some(Native::$restore(raw)) }
        }
    };
}

duration_units!(DurationSeconds, "seconds", as_secs, from_secs, true);
duration_units!(
    DurationMillis,
    "milliseconds",
    as_millis,
    from_millis,
    false
);
duration_units!(
    DurationMicros,
    "microseconds",
    as_micros,
    from_micros,
    false
);
duration_units!(DurationNanos, "nanoseconds", as_nanos, from_nanos, false);

scalar_codec! {
    /// Fractional seconds as `f64`, rounded to the nearest nanosecond on decode.
    /// Rejects negative, non-finite and out-of-range seconds.
    DurationSecondsF64: Native => f64,
    native_layout = false, all_bits_valid = false, zeroable = true, infallible_write = false,
    encode(value) {
        let seconds = value.as_secs_f64();
        // Duration::MAX rounds up to 2^64 seconds, outside the native domain.
        (seconds < Native::MAX.as_secs_f64()).then_some(seconds)
    }
    restore(raw) { Native::try_from_secs_f64(raw).ok() }
}

impl Duration {
    fn check(fields: &DurationFields<'_>) -> Result<(), DecodeError> {
        if fields.nanos >= 1_000_000_000 {
            return Err(DecodeError::ValueOutOfRange {
                offset: fields.byte_offset() + size_of::<u64>(),
            });
        }
        Ok(())
    }

    fn restore(value: Self) -> Native {
        Native::new(value.secs, value.nanos)
    }
}
