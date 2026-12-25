#include "bindings.hpp"
#include "value-enums.hpp"
#include <cassert>
#include <iostream>
#include <fstream>

template<class View>
concept CanReadWriteOnlyEnum = requires(const View& view) { view.write_only(); };

template<class View>
concept CanSetReadOnlyEnum = requires(const View& view, value_enums::PaddedState value) {
    view.set_read_only(value);
};

void value_enum_regressions() {
    using namespace value_enums;
    using Kind = PaddedState;
    static_assert(std::same_as<SparseState, StateAlias>);
    static_assert(NestedEnumValuesView::alignment == 16);
    static_assert(std::same_as<decltype(std::declval<NestedEnumValuesView>().state()), Kind>);
    static_assert(std::same_as<decltype(std::declval<NestedEnumValuesViewReadOnly>().state()), Kind>);
    static_assert(std::same_as<decltype(std::declval<NestedEnumValuesView>().optional()), std::optional<Kind>>);
    static_assert(std::same_as<decltype(std::declval<NestedEnumValuesView>().boxed()), Kind>);
    static_assert(CanReadWriteOnlyEnum<NestedEnumValuesView>);
    static_assert(CanSetReadOnlyEnum<NestedEnumValuesView>);
    static_assert(!CanSetReadOnlyEnum<NestedEnumValuesViewReadOnly>);

    NestedEnumValuesInput<> input{
        Kind::Last, Kind::Middle, std::make_unique<Kind>(Kind::First),
        {Kind::First, Kind::Last}, {Kind::Middle, Kind::First},
        {{Kind::Middle, Kind::First}}, {Kind::First, Kind::Last}, Kind::First, Kind::Middle,
    };
    auto encoded = NestedEnumValuesView::create(input);
    std::ifstream file("target/compositions/nested-enums.bin", std::ios::binary);
    std::vector<char> expected{std::istreambuf_iterator<char>(file), {}};
    assert(expected.size() == encoded.bytes().size());
    for (std::size_t index = 0; index < expected.size(); ++index)
        assert(encoded.bytes()[index] == static_cast<std::byte>(expected[index]));

    auto view = encoded.view_unchecked();
    assert(view.state() == Kind::Last && view.optional() == Kind::Middle && view.boxed() == Kind::First);
    assert(view.fixed().get(0) == Kind::First && view.fixed().get(1) == Kind::Last);
    assert(view.states().get(0) == Kind::Middle && view.states().get(1) == Kind::First);
    assert(view.indexed().get(0).state() == Kind::Middle && view.indexed().get(0).optional() == Kind::First);
    assert(view.projected().get(0) == Kind::First && view.projected().get(1) == Kind::Last);
    assert(view.read_only() == Kind::Middle);
    view.set_state(Kind::First);
    view.set_optional(Kind::Last);
    view.set_boxed(Kind::Last);
    view.fixed().set(1, Kind::Middle);
    view.states().set(0, Kind::First);
    view.indexed().get(0).set_state(Kind::Last);
    view.indexed().get(0).set_optional(std::nullopt);
    assert(!view.indexed().get(0).optional());
    view.indexed().get(0).set_optional(Kind::Last);
    view.projected().set(1, Kind::Middle);
    view.set_write_only(Kind::Last);
    view.set_read_only(Kind::First);
    assert(view.state() == Kind::First && view.optional() == Kind::Last && view.boxed() == Kind::Last);
    assert(view.fixed().get(1) == Kind::Middle && view.states().get(0) == Kind::First);
    assert(view.indexed().get(0).state() == Kind::Last && view.indexed().get(0).optional() == Kind::Last);
    assert(view.projected().get(1) == Kind::Middle);
    assert(view.write_only() == Kind::Last && view.read_only() == Kind::First);

    bool rejected = false;
    try { view.set_state(static_cast<Kind>(5)); }
    catch (const std::invalid_argument&) { rejected = true; }
    assert(rejected && view.state() == Kind::First);
    auto root = StateAliasView::create(StateAlias::Last);
    assert(root.view_unchecked().tag() == SparseState::Last);
    root.view_unchecked().replace(SparseState::First);
    assert(root.view_unchecked().tag() == StateAlias::First);
}

int main() {
    value_enum_regressions();
    using namespace composition;
    auto containers = ContainersInput{
        std::string_view("containers \xf0\x9f\xa6\x80"),
        std::array{std::tuple{11u, std::string_view("first")}, std::tuple{22u, std::string_view("second")}},
        std::tuple{std::uint8_t{7}, std::uint64_t{91}},
        std::tuple{std::tuple{53u}, std::optional{std::tuple{std::string_view("nested"), true}}},
        std::tuple{1u, 2u, 3u, 4u, 5u, 6u, 7u, 8u, 9u},
        std::make_unique<std::uint32_t>(42), std::make_unique<std::uint32_t>(42),
        std::array{3u, 5u, 8u}, std::string_view("shared"),
    };
    auto container_buffer = ContainersView::create(containers);
    std::ifstream container_file("target/compositions/containers.bin", std::ios::binary);
    std::vector<char> container_expected{std::istreambuf_iterator<char>(container_file), {}};
    assert(container_expected.size() == container_buffer.bytes().size());
    for (std::size_t i = 0; i < container_expected.size(); ++i)
        assert(container_buffer.bytes()[i] == static_cast<std::byte>(container_expected[i]));
    auto container_view = container_buffer.view_unchecked();
    assert(container_view.items().get(1).field_1() == "second");
    assert(container_view.nested().field_0().field_0() == 53);
    assert(container_view.wide().field_8() == 9);
    static_assert(std::same_as<TupleRootInput, std::tuple<std::uint32_t, std::string>>);
    auto tuple_root = TupleRootView::create(std::tuple{17u, std::string_view("borrowed")});
    assert(tuple_root.view_unchecked().field_1() == "borrowed");
    auto pair = intrlay::decode<TupleRootInput, TupleRootView>(tuple_root.bytes());
    assert(pair && std::get<0>(*pair) == 17 && std::get<1>(*pair) == "borrowed");
    static_assert(!intrlay::DecodeTargetFor<std::tuple<std::uint32_t>, TupleRootView>);
    static_assert(!intrlay::DecodeTargetFor<std::tuple<std::uint32_t, const std::string&>, TupleRootView>);
    using Pair = std::tuple<std::uint32_t, std::string_view>;
    using Single = std::tuple<std::uint32_t>;
    using TupleVariantSource = std::variant<std::tuple<Pair>, std::tuple<Single>>;
    using ExtraVariantField = std::variant<std::tuple<Pair, bool>, std::tuple<Single>>;
    static_assert(intrlay::EncodeSourceFor<TupleVariantSource, TupleChoiceView::Metadata>);
    static_assert(!intrlay::EncodeSourceFor<ExtraVariantField, TupleChoiceView::Metadata>);
    auto tuple_choice = TupleChoiceView::create(TupleVariantSource{std::in_place_index<0>, Pair{31, "variant"}});
    assert(tuple_choice.view_unchecked().value_field_0()->field_1() == "variant");
    TupleTreeInput<> tree{std::tuple{1u}, std::tuple{std::vector<TupleTreeInput<>>{
        {std::tuple{2u}, std::tuple{std::vector<TupleTreeInput<>>{}}},
    }}};
    auto tree_buffer = TupleTreeView::create(tree);
    assert(tree_buffer.view_unchecked().children().field_0().get(0).value().field_0() == 2);
    auto zero_input = ZeroedArraysInput{73u, intrlay::zeroed(3), intrlay::zeroed(4), intrlay::zeroed(),
        std::optional<intrlay::Zeroed>{intrlay::zeroed()},
        std::array{intrlay::zeroed(2), intrlay::zeroed(0)}, intrlay::zeroed()};
    auto zero_buffer = ZeroedArraysView::create(zero_input);
    std::ifstream zero_file("target/compositions/zeroed.bin", std::ios::binary);
    std::vector<char> expected{std::istreambuf_iterator<char>(zero_file), {}};
    assert(expected.size() == zero_buffer.bytes().size());
    for (std::size_t i = 0; i < expected.size(); ++i)
        assert(zero_buffer.bytes()[i] == static_cast<std::byte>(expected[i]));
    std::fill(zero_buffer.bytes().begin(), zero_buffer.bytes().end(), std::byte{0xa5});
    ZeroedArraysView::create_in_place(zero_buffer.bytes(), zero_input);
    for (std::size_t i = 0; i < expected.size(); ++i)
        assert(zero_buffer.bytes()[i] == static_cast<std::byte>(expected[i]));
    static_assert(!intrlay::EncodeSourceFor<intrlay::ZeroedSequence, intrlay::SequenceCodec<intrlay::StringCodec, 8, 4>>);
    static_assert(!intrlay::EncodeSourceFor<intrlay::ZeroedSequence, intrlay::ArrayCodec<intrlay::ScalarCodec<float>, 4, 3>>);
    auto names = RenamedListView::create(RenamedListInput<>{{RenamedInput<>{11, 22}}});
    assert(names.view_unchecked().items().get(0).first() == 11);
    names.view_unchecked().items().get(0).set_second(23u);
    assert(names.view_unchecked().items().get(0).second() == 23);

    WrappedScalarsInput<> input;
    input.present = 1;
    input.boxed = std::make_unique<std::uint32_t>(2);
    input.nested = std::make_unique<std::optional<std::uint32_t>>(3);
    input.missing_inner = std::make_unique<std::optional<std::uint32_t>>();
    input.items.push_back(std::make_unique<std::uint32_t>(4));
    input.items.push_back(std::nullopt);
    input.fixed = {5, std::nullopt};
    input.read_only = 6; input.write_only = 7;
    auto owned = WrappedScalarsView::create(input);
    auto view = owned.view_unchecked();
    view.set_read_only(100u);
    assert(view.write_only() == 7 && view.read_only() == 100);
    view.set_present(11u); view.set_absent(12u); view.set_boxed(13u);
    view.set_nested(14u); view.set_missing_inner(15u); view.set_write_only(20u);
    view.items().set(0, 16u); view.items().set(1, 17u);
    view.fixed().set(0, std::optional<std::uint32_t>{18});
    view.fixed().set(1, std::optional<std::uint32_t>{19});
    assert(view.present() == 11 && view.absent() == 12 && view.boxed() == 13);
    assert(view.nested().value().value() == 14 && view.missing_inner().value() == 15);
    assert(view.items().get(0) == 16 && !view.items().get(1));
    assert(view.fixed().get(0) == 18 && view.fixed().get(1) == 19);
    std::optional<std::unique_ptr<std::optional<std::uint32_t>>> root_value{std::make_unique<std::optional<std::uint32_t>>(2)};
    auto root = OptionalRootView::create(root_value);
    root.view_unchecked().set(9u);
    assert(root.view_unchecked().value().value().value() == 9);
    std::cout << "C++ composition regressions passed\n";
}
