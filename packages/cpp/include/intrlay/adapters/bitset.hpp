#pragma once
#include "../adapter.hpp"
#include <array>
#include <bitset>
#include <cstddef>
#include <cstdint>

namespace intrlay {

/// Bit i occupies bit (i % 8) of octet (i / 8), least significant bit first.
template<std::size_t N>
struct Adapter<std::bitset<N>> {
    using schema_type = std::array<std::uint8_t, N / 8 + (N % 8 != 0)>;

    static schema_type source(const std::bitset<N>& value) noexcept {
        schema_type bytes{};
        for (std::size_t i = 0; i < N; ++i) {
            if (value[i]) bytes[i / 8] |= static_cast<std::uint8_t>(1u << (i % 8));
        }
        return bytes;
    }

    static Expected<void, DecodeError> validate(const auto& bytes) noexcept
        requires (N % 8 != 0) {
        if ((bytes.get(N / 8) >> (N % 8)) != 0) return Unexpected{DecodeError::InvalidValue};
        return {};
    }

    static std::bitset<N> from(const schema_type& bytes) noexcept {
        std::bitset<N> value;
        for (std::size_t i = 0; i < N; ++i)
            value[i] = ((bytes[i / 8] >> (i % 8)) & 1u) != 0;
        return value;
    }
};

} // namespace intrlay
