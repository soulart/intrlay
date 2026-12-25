#pragma once
#include "../adapter.hpp"
#include <cstddef>
#include <cstdint>

namespace intrlay {

/// A byte is an unsigned octet, including in arrays and sequences.
template<>
struct Adapter<std::byte> {
    using schema_type = std::uint8_t;

    static constexpr schema_type source(std::byte value) noexcept {
        return std::to_integer<schema_type>(value);
    }

    static constexpr std::byte from(schema_type value) noexcept {
        return std::byte{value};
    }
};

} // namespace intrlay
