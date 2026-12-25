#pragma once
#include "../adapter.hpp"
#include <chrono>
#include <cstdint>
#include <limits>

namespace intrlay {

namespace detail {
template<class Rep>
concept DurationRep = std::same_as<Rep, float> || std::same_as<Rep, double>
    || (std::integral<Rep> && !std::same_as<Rep, bool> && sizeof(Rep) <= sizeof(std::uint64_t));
}

/// Store the native tick count. Period is a property of the schema, so no
/// unit conversion or rounding happens when crossing the wire.
template<detail::DurationRep Rep, class Period>
struct Adapter<std::chrono::duration<Rep, Period>> {
    using native_type = std::chrono::duration<Rep, Period>;
    using schema_type = std::conditional_t<std::floating_point<Rep>, Rep,
        std::conditional_t<std::signed_integral<Rep>, std::int64_t, std::uint64_t>>;

    static constexpr schema_type source(native_type value) noexcept {
        return value.count();
    }

    static Expected<void, DecodeError> validate(schema_type ticks) noexcept
        requires (std::numeric_limits<Rep>::digits < std::numeric_limits<schema_type>::digits) {
        if (ticks < (std::numeric_limits<Rep>::min)() || ticks > (std::numeric_limits<Rep>::max)())
            return Unexpected{DecodeError::InvalidValue};
        return {};
    }

    static constexpr native_type from(schema_type ticks) noexcept {
        return native_type{static_cast<Rep>(ticks)};
    }
};

} // namespace intrlay
