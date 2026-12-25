#pragma once
#include "../adapter.hpp"
#include <complex>

namespace intrlay {

namespace detail {
struct ComplexF32 { float real, imag; };
struct ComplexF64 { double real, imag; };
}

/// Real and imaginary components in the native floating-point precision.
template<class T>
    requires (std::same_as<T, float> || std::same_as<T, double>)
struct Adapter<std::complex<T>> {
    using schema_type = std::conditional_t<std::same_as<T, float>, detail::ComplexF32, detail::ComplexF64>;

    static constexpr schema_type source(const std::complex<T>& value) noexcept {
        return {value.real(), value.imag()};
    }

    static constexpr std::complex<T> from(schema_type value) noexcept {
        return {value.real, value.imag};
    }
};

} // namespace intrlay
