#ifdef NDEBUG
#undef NDEBUG
#endif
#include "cpp-adapters.hpp"
#include "../../crates/intrlay-frontend-cpp/tests/fixtures/adapters.hpp"
#include <cassert>

namespace adapted = intrlay_generated::adapters;

// Invalid mappings fail the source concept before any encoder body instantiates.
struct MissingSource {};
struct VoidSource {};
struct CycleA {};
struct CycleB {};
struct Imprecise {};
struct BorrowedPosition { const float& x; float y, z; };
union OverlayPosition { float x, y, z; };
struct ConstPosition { const float x, y, z; };
enum LegacyKind { First = 0, Second = 1 };
enum FixedKind : std::uint8_t { Start = 1, End = 3 };
enum class WideKind { Last = 256 };
struct InvalidCheck {};
struct CircularA {};
struct CircularB {};
struct Coordinates { float x, y, z; };
template<> struct intrlay::Adapter<Coordinates> {
    using schema_type = Coordinates;
    static Coordinates source(Coordinates position) { return {position.x + 1, position.y, position.z}; }
    static intrlay::Expected<void, intrlay::DecodeError> validate(const auto& view) {
        if (view.x() < 1) return intrlay::Unexpected{intrlay::DecodeError::InvalidValue};
        return {};
    }
    static Coordinates from(Coordinates position) { return {position.x - 1, position.y, position.z}; }
};
template<> struct intrlay::Adapter<InvalidCheck> {
    using schema_type = float;
    static bool validate(const auto&) { return false; }
    static InvalidCheck from(float) { return {}; }
};
template<> struct intrlay::Adapter<CircularA> {
    using schema_type = CircularB;
    static CircularA from(CircularB) { return {}; }
};
template<> struct intrlay::Adapter<CircularB> {
    using schema_type = CircularA;
    static CircularB from(CircularA) { return {}; }
};
template<> struct intrlay::Adapter<MissingSource> { using schema_type = float; };
template<> struct intrlay::Adapter<VoidSource> {
    using schema_type = float;
    static void source(const VoidSource&) {}
};
template<> struct intrlay::Adapter<CycleA> {
    using schema_type = float;
    static CycleB source(const CycleA&) { return {}; }
};
template<> struct intrlay::Adapter<CycleB> {
    using schema_type = float;
    static CycleA source(const CycleB&) { return {}; }
};
template<> struct intrlay::Adapter<Imprecise> {
    using schema_type = float;
    static double source(const Imprecise&) { return 1.0; }
};
static_assert(!intrlay::EncodeSourceFor<MissingSource, intrlay::Scalar<float>>);
static_assert(!intrlay::EncodeSourceFor<VoidSource, intrlay::Scalar<float>>);
static_assert(!intrlay::EncodeSourceFor<CycleA, intrlay::Scalar<float>>);
static_assert(!intrlay::EncodeSourceFor<Imprecise, intrlay::Scalar<float>>);
static_assert(!intrlay::EncodeSourceFor<std::vector<Imprecise>,
    intrlay::SequenceCodec<intrlay::Scalar<float>, 4, 4>>);
static_assert(intrlay::EncodeSourceFor<external::Wrapped, intrlay::Scalar<float>>);
static_assert(intrlay::detail::native_layout<adapted::PositionView::Metadata, external::Vector3>);
static_assert(!intrlay::detail::native_layout<adapted::ShiftedView::Metadata, external::Shifted>);
static_assert(intrlay::detail::native_layout<intrlay::Scalar<float>, float>);
static_assert(intrlay::DecodeTargetFor<adapter_fixture::Message, adapted::MessageView>);
static_assert(!intrlay::DecodeTargetFor<external::Proxy, intrlay::Scalar<float>>);
static_assert(!intrlay::DecodeTargetFor<external::Wrapped, intrlay::Scalar<double>>);
static_assert(!intrlay::DecodeTargetFor<MissingSource, adapted::PositionView>);
static_assert(!intrlay::DecodeTargetFor<BorrowedPosition, adapted::PositionView>);
static_assert(!intrlay::DecodeTargetFor<OverlayPosition, adapted::PositionView>);
static_assert(intrlay::DecodeTargetFor<ConstPosition, adapted::PositionView>);
// Tag 3 fits the storage of LegacyKind but exceeds its C++ value range.
static_assert(!intrlay::DecodeTargetFor<LegacyKind, adapted::NestedKindView>);
static_assert(intrlay::DecodeTargetFor<FixedKind, adapted::NestedKindView>);
static_assert(!intrlay::DecodeTargetFor<FixedKind, intrlay::ValueEnum<WideKind, 4, 256>>);
static_assert(!intrlay::DecodeTargetFor<InvalidCheck, intrlay::Scalar<float>>);
static_assert(!intrlay::DecodeTargetFor<CircularA, intrlay::Scalar<float>>);

template<bool Direct>
struct CheckedPosition { float x, y, z; };

template<bool Direct>
struct intrlay::Adapter<CheckedPosition<Direct>> {
    using schema_type = CheckedPosition<Direct>;
    static constexpr bool preserves_native_layout = Direct;
    static inline int restorations = 0;

    static const schema_type& source(const schema_type& value) noexcept { return value; }
    static intrlay::Expected<void, intrlay::DecodeError> validate(const auto& view) {
        if (view.x() < 0) return intrlay::Unexpected{intrlay::DecodeError::InvalidValue};
        return {};
    }
    static schema_type from(schema_type value) {
        ++restorations;
        return value;
    }
};

template<bool Direct>
void check_native_restore(std::span<const std::byte> message) {
    using Position = CheckedPosition<Direct>;
    using Adapter = intrlay::Adapter<Position>;
    using Positions = adapted::MessageView::Metadata::Field<1>;
    struct Bounds { Position min; std::array<float, 3> max; };
    static_assert(intrlay::detail::native_layout<adapted::PositionView::Metadata, Position> == Direct);
    static_assert(intrlay::detail::native_layout<adapted::FlattenedBoundsView::Metadata, Bounds> == Direct);

    // Standalone, nested and contiguous positions must honor the same adapter contract.
    auto bounds = adapted::FlattenedBoundsView::create(Bounds{{1, 2, 3}, {4, 5, 6}});
    alignas(Position) std::array<std::byte, sizeof(Position) + 1> unaligned;
    std::memcpy(unaligned.data() + 1, bounds.bytes().data(), sizeof(Position));
    auto single = intrlay::decode<Position, adapted::PositionView>(unaligned, 1);
    assert(single && single->x == 1 && single->z == 3);
    auto trusted = intrlay::decode_unchecked<Position, adapted::PositionView>(unaligned, 1);
    assert(trusted.y == 2);
    auto nested = intrlay::decode<Bounds, adapted::FlattenedBoundsView>(bounds.bytes());
    assert(nested && nested->min.y == 2 && nested->max[2] == 6);
    auto positions = intrlay::decode<std::vector<Position>, Positions::Type>(message, Positions::offset);
    assert(positions && positions->size() == 2 && positions->back().x == 7);
    assert(Adapter::restorations == (Direct ? 0 : 5));

    bounds.view_unchecked().min().set_x(-1.0f);
    auto invalid = intrlay::decode<Bounds, adapted::FlattenedBoundsView>(bounds.bytes());
    assert(!invalid && invalid.error() == intrlay::DecodeError::InvalidValue);
    assert(Adapter::restorations == (Direct ? 0 : 5));
}

int main() {
    auto position = adapted::PositionView::create(Coordinates{3, 4, 5});
    auto coordinates = intrlay::decode<Coordinates, adapted::PositionView>(position.bytes());
    assert(coordinates && coordinates->x == 3 && position.view_unchecked().x() == 4);
    auto immutable = intrlay::decode<ConstPosition, adapted::PositionView>(position.bytes());
    assert(immutable && immutable->x == 4 && immutable->y == 4 && immutable->z == 5);
    position.view_unchecked().set_x(0.0f);
    assert((!intrlay::decode<Coordinates, adapted::PositionView>(position.bytes())));

    auto nested = adapted::NestedPayloadView::create(alias_schema::NestedPayload{11});
    assert(nested.view_unchecked().value() == 11);
    auto kind = adapted::NestedKindView::create(alias_schema::NestedKind::Last);
    assert(static_cast<std::uint32_t>(kind.view_unchecked().tag()) == 3);
    auto native_kind = intrlay::decode<alias_schema::NestedKind, adapted::NestedKindView>(kind.bytes());
    assert(native_kind && *native_kind == alias_schema::NestedKind::Last);
    auto fixed_kind = intrlay::decode<FixedKind, adapted::NestedKindView>(kind.bytes());
    assert(fixed_kind && *fixed_kind == FixedKind::End);

    // Block-local namesakes keep their own value types even when USRs collide.
    auto integer = adapted::LocalIntegerView::create(external::LocalInteger{42});
    auto floating = adapted::LocalFloatView::create(external::LocalFloat{1.5f});
    assert(integer.view_unchecked().value() == 42);
    assert(floating.view_unchecked().value() == 1.5f);
    auto local_float = local_schema::floating();
    local_float.value = 2.5f;
    adapter_fixture::LocalFloatChoices local_choice{std::in_place_index<1>, local_float};
    auto choice = adapted::LocalFloatChoicesView::create(local_choice);
    assert(!choice.view_unchecked().as_first_float());
    assert(choice.view_unchecked().as_second_float()->value() == 2.5f);

    auto one = adapted::SamplesOneView::create(structural_schema::SamplesOne{{1.5f}});
    assert(one.view_unchecked().values().get(0) == 1.5f);
    const structural_schema::ConstSamplesOne constant{{2.5f}};
    assert(adapted::ConstSamplesOneView::create(constant).view_unchecked().values().get(0) == 2.5f);
    auto three = adapted::SamplesThreeView::create(structural_schema::Samples<structural_schema::Extent{3}>{{1, 2, 3}});
    assert(three.view_unchecked().values().get(2) == 3);
    structural_schema::SampleChoices samples{structural_schema::SamplesTwo{{4, 5}}};
    auto pair = adapted::SampleChoicesView::create(samples);
    assert(!pair.view_unchecked().as_single());
    assert(pair.view_unchecked().as_pair()->values().get(1) == 5);

    adapter_fixture::Message input{
        external::Pose{{1, 2, 3}, external::Label{std::string("a\0b", 3)}},
        {{4, 5, 6}, {7, 8, 9}},
        {external::Vector3{10, 11, 12}, std::nullopt},
        std::make_unique<external::Vector3>(external::Vector3{13, 14, 15}),
        external::Shifted{16},
        {{17}, {18}},
        {19},
        {20, {{21, {{22, {}}}}}},
        {},
    };
    auto encoded = adapted::MessageView::create(input);
    check_native_restore<true>(encoded.bytes());
    check_native_restore<false>(encoded.bytes());
    auto view = encoded.view_unchecked();
    {
        auto projected = intrlay::view<adapter_fixture::Message, adapted::MessageView>(encoded.bytes());
        static_assert(std::same_as<typename decltype(projected)::value_type, adapted::MessageViewReadOnly>);
        assert(projected && projected->wrapped() == 19);
    }
    assert(view.pose().position().z() == 3);
    assert(view.pose().label() == std::string_view("a\0b", 3));
    assert(view.positions().size() == 2 && view.positions().get(1).x() == 7);
    assert(view.optional_positions().get(0)->z() == 12 && !view.optional_positions().get(1));
    assert(view.boxed_position().z() == 15);
    assert(view.choice().as_shifted()->value() == 17);
    assert(view.shifted().get(0).value() == 18 && view.shifted().get(1).value() == 19);
    assert(view.wrapped() == 19);
    assert(view.tree().children().get(0).children().get(0).value() == 22);

    auto restored = intrlay::decode<adapter_fixture::Message, adapted::MessageView>(encoded.bytes());
    assert(restored);
    assert(restored->pose.position().z == 3 && restored->pose.label().text() == input.pose.label().text());
    assert(restored->positions.values()[1].x == 7);
    assert(restored->optional_positions[0]->z == 12 && !restored->optional_positions[1]);
    assert(restored->boxed_position->z == 15);
    assert(std::get<external::Shifted>(restored->choice).value == 16);
    assert(restored->shifted[0].value == 17 && restored->wrapped.value == 19);
    assert(restored->tree.children[0].children[0].value == 22);
    auto trusted = intrlay::decode_unchecked<adapter_fixture::Message, adapted::MessageView::Metadata>(encoded.bytes());
    assert(trusted.tree.children[0].value == 21);
    view.set_wrapped(-1.0f);
    assert(encoded.view());
    auto checked = intrlay::validate<adapter_fixture::Message, adapted::MessageView>(encoded.bytes());
    assert(!checked && checked.error() == intrlay::DecodeError::InvalidValue);
    assert((!intrlay::view<adapter_fixture::Message, adapted::MessageView>(encoded.bytes())));
    auto rejected = intrlay::decode<adapter_fixture::Message, adapted::MessageView>(encoded.bytes());
    assert(!rejected && rejected.error() == intrlay::DecodeError::InvalidValue);
    auto truncated = intrlay::decode<adapter_fixture::Message, adapted::MessageView>(encoded.bytes().first(3));
    assert(!truncated && truncated.error() == intrlay::DecodeError::OutOfBounds);
    view.set_wrapped(19.0f);

    // Adapted objects encode identically to ordinary generated inputs. The
    // original records, borrowed proxies, and recursive containers need no copies.
    adapted::MessageInput<> expected{
        {{1, 2, 3}, std::string("a\0b", 3)},
        {{4, 5, 6}, {7, 8, 9}},
        {adapted::PositionInput<>{10, 11, 12}, std::nullopt},
        std::make_unique<adapted::PositionInput<>>(adapted::PositionInput<>{13, 14, 15}),
        {adapted::ShiftedInput<>{17}},
        {{18}, {19}},
        19,
        {20, {{21, {{22, {}}}}}},
        {},
    };
    auto ordinary = adapted::MessageView::create(expected);
    assert(std::ranges::equal(encoded.bytes(), ordinary.bytes()));
    adapted::MessageView::create_in_place(ordinary.bytes(), input);
    assert(std::ranges::equal(encoded.bytes(), ordinary.bytes()));

    // Every variant shape uses its adapter exactly once, including strings and
    // an adapter that returns a transformed value of its own native type.
    input.choice = external::Label{"choice"};
    assert(adapted::MessageView::create(input).view_unchecked().choice().as_string() == "choice");
    input.choice = external::Vector3{23, 24, 25};
    assert(adapted::MessageView::create(input).view_unchecked().choice().as_position()->z() == 25);
    input.choice = external::Shifted{26};
    assert(adapted::MessageView::create(input).view_unchecked().choice().as_shifted()->value() == 27);

    // Scalar setters and fixed replacements accept the same adapted sources.
    view.set_wrapped(external::Wrapped{30});
    view.positions().set(0, external::Vector3{31, 32, 33});
    view.optional_positions().set(1, std::optional{external::Vector3{34, 35, 36}});
    view.shifted().set(1, external::Shifted{40});
    assert(view.wrapped() == 30 && view.positions().get(0).y() == 32);
    assert(view.optional_positions().get(1)->z() == 36);
    assert(view.shifted().get(1).value() == 41);
    assert(adapted::ScalarView::create(external::Wrapped{42}).view_unchecked().value() == 42);

    // Root annotations address the adapter's resolved variant representation.
    external::Endpoints endpoints{std::variant<external::Vector3, external::Vector3>{
        std::in_place_index<1>, external::Vector3{43, 44, 45}}};
    auto encoded_endpoint = adapted::EndpointsView::create(endpoints);
    assert(!encoded_endpoint.view_unchecked().as_start());
    assert(encoded_endpoint.view_unchecked().as_end()->z() == 45);
    auto endpoint = intrlay::decode<external::Endpoints, adapted::EndpointsView>(encoded_endpoint.bytes());
    assert(endpoint && std::get<1>(endpoint->value).z == 45);

    // Validate through all containers before running any native constructor.
    auto timeout = std::make_shared<external::Timeout>(external::Timeout{1, 999'999'999});
    adapter_fixture::Timers timers{{timeout, std::nullopt, timeout}};
    auto frame = adapted::TimersView::create(timers);
    auto restored_timers = intrlay::decode<adapter_fixture::Timers, adapted::TimersView>(frame.bytes());
    assert(restored_timers && !restored_timers->timers[1]);
    assert((*restored_timers->timers[0])->nanos == timeout->nanos);
    assert(*restored_timers->timers[0] != *restored_timers->timers[2]);
    frame.view_unchecked().timers().get(2)->set_nanos(1'000'000'000u);
    auto invalid = intrlay::decode<adapter_fixture::Timers, adapted::TimersView>(frame.bytes());
    assert(!invalid && invalid.error() == intrlay::DecodeError::InvalidValue);
}
