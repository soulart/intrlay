#ifdef NDEBUG
#undef NDEBUG
#endif
#include "cpp-standard-adapters.hpp"
#include "../../crates/intrlay-frontend-cpp/tests/fixtures/standard_adapters.hpp"
#include <cassert>

namespace wire = intrlay_generated::standard_adapters;
namespace native = standard_fixture;

template<class T, class View>
void rejects_native_value(std::span<const std::byte> bytes) {
    assert(View::from_bytes(bytes));
    auto checked = intrlay::validate<T, View>(bytes);
    assert(!checked && checked.error() == intrlay::DecodeError::InvalidValue);
    assert((!intrlay::view<T, View>(bytes)));
    auto decoded = intrlay::decode<T, View>(bytes);
    assert(!decoded && decoded.error() == intrlay::DecodeError::InvalidValue);
}

void timings() {
    using namespace std::chrono_literals;
    const native::Timings input{
        -1200ms, native::Frames{-90}, {std::nullopt, native::Count{255}},
        std::chrono::duration<float>{0.75f}, std::chrono::duration<double, std::micro>{-1.25},
    };
    auto encoded = wire::TimingsView::create(input);
    auto view = encoded.view_unchecked();
    assert(view.elapsed() == -1200 && view.frames() == -90);
    assert(!view.samples().get(0) && view.samples().get(1) == 255);
    assert(view.seconds() == 0.75f && view.latency() == -1.25);
    auto result = intrlay::decode<native::Timings, wire::TimingsView>(encoded.bytes());
    assert(result && result->elapsed == input.elapsed && result->frames == input.frames);
    assert(result->samples == input.samples && result->seconds == input.seconds && result->latency == input.latency);

    view.set_frames(std::int64_t{-32769});
    rejects_native_value<native::Timings, wire::TimingsViewReadOnly>(encoded.bytes());
    view.set_frames(std::int64_t{32768});
    rejects_native_value<native::Timings, wire::TimingsViewReadOnly>(encoded.bytes());
    view.set_frames(std::int64_t{-32768});
    view.samples().set(1, std::optional<std::uint64_t>{256});
    rejects_native_value<native::Timings, wire::TimingsViewReadOnly>(encoded.bytes());
}

void data() {
    const native::Data input{
        std::byte{0xfe}, {std::byte{0}, std::byte{255}},
        std::bitset<13>{0x1081}, std::bitset<8>{0xff}, {},
        {0.25f, -2.5f}, {-0.5, 3.125},
        {std::make_unique<std::complex<float>>(1.0f, 2.0f), native::Frames{-42}},
        {{std::byte{7}, std::bitset<9>{0x101}}},
    };
    auto encoded = wire::DataView::create(input);
    auto view = encoded.view_unchecked();
    assert(view.code() == 0xfe && view.payload().get(1) == 255);
    assert(view.flags().get(0) == 0x81 && view.flags().get(1) == 0x10);
    assert(view.mask().get(0) == 255 && view.empty().size() == 0);
    assert(view.single().real() == 0.25f && view.precise().imag() == 3.125);
    auto result = intrlay::decode<native::Data, wire::DataView>(encoded.bytes());
    assert(result && result->code == input.code && result->payload == input.payload);
    assert(result->flags == input.flags && result->mask == input.mask && result->empty == input.empty);
    assert(result->single == input.single && result->precise == input.precise);
    assert(*result->entry.first == *input.entry.first && result->entry.second == input.entry.second);
    assert(result->entries == input.entries);
    auto trusted = intrlay::decode_unchecked<native::Data, wire::DataView>(encoded.bytes());
    assert(trusted.flags == input.flags && trusted.entries == input.entries);

    view.flags().set(1, std::uint8_t{0x20});
    rejects_native_value<native::Data, wire::DataViewReadOnly>(encoded.bytes());
}

int main() {
    timings();
    data();
}
