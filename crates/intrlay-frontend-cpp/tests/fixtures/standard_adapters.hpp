#pragma once
#include <intrlay/annotations.hpp>
#include <intrlay/adapters/bitset.hpp>
#include <intrlay/adapters/byte.hpp>
#include <intrlay/adapters/chrono.hpp>
#include <intrlay/adapters/complex.hpp>
#include <intrlay/adapters/pair.hpp>
#include <memory>
#include <optional>
#include <vector>

namespace standard_fixture {

using Frames = std::chrono::duration<std::int16_t, std::ratio<1, 60>>;
using Count = std::chrono::duration<std::uint8_t, std::milli>;

struct INTRLAY() Timings {
    std::chrono::milliseconds elapsed;
    Frames frames;
    std::vector<std::optional<Count>> samples;
    std::chrono::duration<float> seconds;
    std::chrono::duration<double, std::micro> latency;
};

struct INTRLAY() Data {
    std::byte code;
    std::vector<std::byte> payload;
    std::bitset<13> flags;
    std::bitset<8> mask;
    std::bitset<0> empty;
    std::complex<float> single;
    std::complex<double> precise;
    std::pair<std::unique_ptr<std::complex<float>>, Frames> entry;
    std::vector<std::pair<std::byte, std::bitset<9>>> entries;
};

} // namespace standard_fixture
