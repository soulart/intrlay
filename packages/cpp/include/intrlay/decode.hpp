#pragma once
#include "codecs.hpp"
#include "validation.hpp"

namespace intrlay::detail {

// Accept a generated View or a descriptor, including scalar descriptors that
// have no generated View. ViewTraits is independent of the public casing policy.
template<class Wire, class = void>
struct DecodeDescriptor : std::type_identity<Wire> {};
template<class Wire>
struct DecodeDescriptor<Wire, std::void_t<typename ViewTraits<Wire>::descriptor_type>>
    : std::type_identity<typename ViewTraits<Wire>::descriptor_type> {};

template<class Wire>
using DescriptorOf = typename DecodeDescriptor<Wire>::type;

using Bytes = std::span<const std::byte>;
using Check = Expected<void, DecodeError>;

template<class T>
inline constexpr bool is_vector = false;
template<class T, class A>
inline constexpr bool is_vector<std::vector<T, A>> = true;

template<class T>
inline constexpr bool is_optional = false;
template<class T>
inline constexpr bool is_optional<std::optional<T>> = true;

template<class T>
inline constexpr bool is_box = false;
template<class T>
inline constexpr bool is_box<std::unique_ptr<T>> = !std::is_array_v<T>;

template<class T, class Field>
using MemberType = std::remove_cvref_t<decltype(Field::get(std::declval<const T&>()))>;

// A std::variant alternative is represented by a synthetic single field in
// C++ schemas. Named multi-field cases use the payload record itself.
template<class Case>
struct CaseLayout {
    using type = Case;
    static constexpr std::size_t offset = 0;
};
template<class Case> requires Case::is_alternative_value
struct CaseLayout<Case> {
    using Field = typename Case::template Field<0>;
    using type = typename Field::Type;
    static constexpr std::size_t offset = Field::offset;
};

enum class Support { Unsupported, Direct, Validate };

template<Support... S>
consteval Support combine() {
    if constexpr (((S == Support::Unsupported) || ...)) return Support::Unsupported;
    if constexpr (((S == Support::Validate) || ...)) return Support::Validate;
    return Support::Direct;
}

template<class T, class D, class... Seen>
consteval Support decode_support();

template<class T, class D>
T restore_native(Bytes bytes, std::size_t offset);

template<class T, class D>
struct RecordReader {
    Bytes bytes;
    std::size_t offset;

    template<std::size_t I>
    auto get() const -> MemberType<T, typename D::template Field<I>> {
        using Field = typename D::template Field<I>;
        return restore_native<MemberType<T, Field>, typename Field::Type>(bytes, offset + Field::offset);
    }
};

// Assignment uses the same member mapping as encoding, regardless of declaration
// order. A non-default-constructible record needs a named initializer instead.
template<class T, class D, std::size_t... I>
concept AssignableRecord = requires(T& value, RecordReader<T, D> reader) {
    T{};
    ((D::template Field<I>::member(value) = reader.template get<I>()), ...);
};

template<class T, class D, std::size_t... I>
T restore_record(const RecordReader<T, D>& reader, std::index_sequence<I...>) {
    if constexpr (is_type_tuple<T>) {
        return T{reader.template get<I>()...};
    } else if constexpr (AssignableRecord<T, D, I...>) {
        T result{};
        ((D::template Field<I>::member(result) = reader.template get<I>()), ...);
        return result;
    } else return D::template construct<T>(reader);
}

template<class T, class D, class... Seen, std::size_t... I>
consteval Support record_support(std::index_sequence<I...>) {
    constexpr bool compatible = [] {
        if constexpr (is_type_tuple<T>) {
            if constexpr (std::tuple_size_v<T> != sizeof...(I)) return false;
            else return requires { T{std::declval<MemberType<T, typename D::template Field<I>>>()...}; };
        } else if constexpr (!std::is_aggregate_v<T> || std::is_union_v<T>) {
            return false;
        } else if constexpr (AssignableRecord<T, D, I...>) {
            return true;
        } else return requires(RecordReader<T, D> reader) {
            { D::template construct<T>(reader) } -> std::same_as<T>;
        };
    }();
    if constexpr (!compatible) return Support::Unsupported;
    else if constexpr (requires {
        requires (D::template Field<I>::template owned<T>() && ...);
    }) {
        return combine<decode_support<MemberType<T, typename D::template Field<I>>,
            typename D::template Field<I>::Type, Seen...>()...>();
    } else return Support::Unsupported;
}

template<class T, class D, class... Seen, std::size_t... I>
consteval Support variant_support(std::index_sequence<I...>) {
    if constexpr (std::variant_size_v<T> != sizeof...(I)) return Support::Unsupported;
    else return combine<decode_support<std::variant_alternative_t<I, T>,
        typename CaseLayout<typename D::template Case<I>>::type, Seen...>()...>();
}

template<class T, class D>
concept HasValidation = requires(Bytes bytes) {
    { Adapter<T>::validate(D::read(bytes, 0)) } -> std::same_as<Check>;
};

template<class T>
concept HasRestore = requires(typename Adapter<T>::schema_type value) {
    { Adapter<T>::from(std::move(value)) } -> std::same_as<T>;
};

// A schema alias loop never consumes a wire field. It must be rejected even
// though revisiting a recursive record through a container is supported.
template<class T, class... Seen>
consteval bool has_terminal_schema() {
    if constexpr ((std::same_as<T, Seen> || ...) || !requires { typename Adapter<T>::schema_type; })
        return false;
    else if constexpr (std::same_as<T, typename Adapter<T>::schema_type>) return true;
    else return has_terminal_schema<typename Adapter<T>::schema_type, Seen..., T>();
}

// Match the shape of the schema itself. Its children may each have adapters.
template<class T, class D, class... Seen>
consteval Support schema_support() {
    using Pair = SourcePair<D, T>;
    if constexpr (requires { typename D::boxed_type; }) {
        if constexpr (is_box<T>) return decode_support<typename T::element_type, typename D::boxed_type, Seen..., Pair>();
        else return Support::Unsupported;
    } else if constexpr (requires { typename D::optional_type; }) {
        if constexpr (is_optional<T>) return decode_support<typename T::value_type, typename D::optional_type, Seen..., Pair>();
        else return Support::Unsupported;
    } else if constexpr (requires { typename D::element_type; }) {
        if constexpr (D::extent == std::dynamic_extent) {
            if constexpr (!is_vector<T> || !std::default_initializable<T>) return Support::Unsupported;
            else return decode_support<typename T::value_type, typename D::element_type, Seen..., Pair>();
        } else if constexpr (NativeArray<T>::value) {
            if constexpr (NativeArray<T>::length != D::extent) return Support::Unsupported;
            else return decode_support<typename NativeArray<T>::Element, typename D::element_type, Seen..., Pair>();
        } else return Support::Unsupported;
    } else if constexpr (requires { typename D::enum_type; }) {
        if constexpr (!std::is_enum_v<T>) return Support::Unsupported;
        else return []<std::size_t... I>(std::index_sequence<I...>) {
            // Direct list initialization requires a fixed underlying type and
            // rejects any tag that would narrow. A cast alone proves neither.
            if constexpr ((requires { T{D::template Case<I>::tag}; } && ...))
                return Support::Direct;
            else return Support::Unsupported;
        }(std::make_index_sequence<D::variant_count>{});
    } else if constexpr (requires { D::variant_count; }) {
        if constexpr (VariantSource<T>::value)
            return variant_support<T, D, Seen..., Pair>(std::make_index_sequence<D::variant_count>{});
        else return Support::Unsupported;
    } else if constexpr (requires { D::field_count; }) {
        return record_support<T, D, Seen..., Pair>(std::make_index_sequence<D::field_count>{});
    } else if constexpr (requires(Bytes bytes) { D::read(bytes, 0); }) {
        using Read = decltype(D::read(std::declval<Bytes>(), 0));
        if constexpr (std::same_as<Read, std::string_view>) {
            return std::same_as<T, std::string> ? Support::Direct : Support::Unsupported;
        } else return SameScalarType<T, Read> ? Support::Direct : Support::Unsupported;
    } else return Support::Unsupported;
}

// A repeated descriptor/native pair closes a recursive tree's type graph.
// An adapter may use T itself as its schema and still enforce constraints.
template<class T, class D, class... Seen>
consteval Support decode_support() {
    using Pair = SourcePair<D, T>;
    if constexpr (!std::is_object_v<T> || !std::same_as<T, std::remove_cv_t<T>>
                  || !std::move_constructible<T> || !has_terminal_schema<T>())
        return Support::Unsupported;
    else if constexpr ((std::same_as<Pair, Seen> || ...)) return Support::Direct;
    else if constexpr (!HasValidation<T, D> && (requires { &Adapter<T>::validate; }
                       || requires(Bytes bytes) { Adapter<T>::validate(D::read(bytes, 0)); }))
        return Support::Unsupported;
    else {
        using Schema = typename Adapter<T>::schema_type;
        constexpr auto check = HasValidation<T, D> ? Support::Validate : Support::Direct;
        if constexpr (std::same_as<T, Schema> && (HasRestore<T> || adapter_preserves_native_layout<T>))
            return combine<check, schema_support<T, D, Seen...>()>();
        else if constexpr (HasRestore<T>)
            return combine<check, decode_support<Schema, D, Seen..., Pair>()>();
        else return Support::Unsupported;
    }
}

template<class T, class D>
inline constexpr bool needs_check = decode_support<T, D>() == Support::Validate;

template<class T, class D>
Check check_native(Bytes bytes, std::size_t offset);

template<class T, class D, std::size_t I = 0>
Check check_fields(Bytes bytes, std::size_t offset) {
    if constexpr (I == D::field_count) return {};
    else {
        using Field = typename D::template Field<I>;
        using Member = MemberType<T, Field>;
        if constexpr (needs_check<Member, typename Field::Type>) {
            auto checked = check_native<Member, typename Field::Type>(bytes, offset + Field::offset);
            if (!checked) return checked;
        }
        return check_fields<T, D, I + 1>(bytes, offset);
    }
}

template<class D, std::size_t I = 0, class Visit>
decltype(auto) visit_case(Bytes bytes, std::size_t offset, Visit&& visit) {
    using Case = typename D::template Case<I>;
    using Layout = CaseLayout<Case>;
    // The structural verifier has already proved that the tag belongs to D.
    if constexpr (I + 1 < D::variant_count) {
        if (load<std::uint32_t>(bytes, offset) != Case::tag)
            return visit_case<D, I + 1>(bytes, offset, std::forward<Visit>(visit));
    }
    return visit.template operator()<I, typename Layout::type>(offset + Layout::offset);
}

template<class T, class D>
Check check_children(Bytes bytes, std::size_t offset) {
    if constexpr (is_box<T>) {
        return check_native<typename T::element_type, typename D::boxed_type>(bytes, dereference(bytes, offset));
    } else if constexpr (is_optional<T>) {
        if (!load<std::uint8_t>(bytes, offset)) return {};
        return check_native<typename T::value_type, typename D::optional_type>(bytes, offset + D::payload_offset);
    } else if constexpr (requires { typename D::element_type; }) {
        const auto count = D::size(bytes, offset);
        if constexpr (is_vector<T>) offset = dereference(bytes, offset);
        for (std::size_t i = 0; i < count; ++i) {
            auto result = check_native<typename T::value_type, typename D::element_type>(bytes, offset + i * D::stride);
            if (!result) return result;
        }
        return {};
    } else if constexpr (VariantSource<T>::value) {
        return visit_case<D>(bytes, offset, [&]<std::size_t I, class Payload>(std::size_t position) {
            return check_native<std::variant_alternative_t<I, T>, Payload>(bytes, position);
        });
    } else if constexpr (requires { D::field_count; }) return check_fields<T, D>(bytes, offset);
    else return {};
}

// Traverse only the branches with extra native constraints. No native object
// exists until every checked adapter in the active tree has accepted its input.
template<class T, class D>
Check check_native(Bytes bytes, std::size_t offset) {
    using Schema = typename Adapter<T>::schema_type;
    if constexpr (!needs_check<T, D>) return {};
    else {
        if constexpr (std::same_as<T, Schema>) {
            auto result = check_children<T, D>(bytes, offset);
            if (!result) return result;
        } else {
            auto result = check_native<Schema, D>(bytes, offset);
            if (!result) return result;
        }
        if constexpr (HasValidation<T, D>) return Adapter<T>::validate(D::read(bytes, offset));
        else return {};
    }
}

template<class T, class D>
T restore_schema(Bytes bytes, std::size_t offset) {
    if constexpr (is_box<T>) {
        using V = typename T::element_type;
        return std::make_unique<V>(restore_native<V, typename D::boxed_type>(bytes, dereference(bytes, offset)));
    } else if constexpr (is_optional<T>) {
        if (!load<std::uint8_t>(bytes, offset)) return std::nullopt;
        return T(std::in_place, restore_native<typename T::value_type, typename D::optional_type>(bytes, offset + D::payload_offset));
    } else if constexpr (is_vector<T>) {
        using V = typename T::value_type;
        using Element = typename D::element_type;
        const auto count = D::size(bytes, offset);
        const auto first = dereference(bytes, offset);
        T result;
        if constexpr (native_layout<Element, V> && sizeof(V) == D::stride && std::default_initializable<V>) {
            result.resize(count);
            if (count != 0) std::memcpy(result.data(), bytes.data() + first, count * D::stride);
        } else {
            result.reserve(count);
            for (std::size_t i = 0; i < count; ++i)
                result.emplace_back(restore_native<V, Element>(bytes, first + i * D::stride));
        }
        return result;
    } else if constexpr (requires { typename D::element_type; }) {
        if constexpr (std::default_initializable<T> && std::is_move_assignable_v<typename T::value_type>) {
            T result;
            for (std::size_t i = 0; i < D::extent; ++i)
                result[i] = restore_native<typename T::value_type, typename D::element_type>(bytes, offset + i * D::stride);
            return result;
        } else {
            return [&]<std::size_t... I>(std::index_sequence<I...>) {
                return T{restore_native<typename T::value_type, typename D::element_type>(bytes, offset + I * D::stride)...};
            }(std::make_index_sequence<D::extent>{});
        }
    } else if constexpr (VariantSource<T>::value) {
        return visit_case<D>(bytes, offset, [&]<std::size_t I, class Payload>(std::size_t position) {
            return T(std::in_place_index<I>, restore_native<std::variant_alternative_t<I, T>, Payload>(bytes, position));
        });
    } else if constexpr (requires { D::field_count; }) {
        return restore_record(RecordReader<T, D>{bytes, offset}, std::make_index_sequence<D::field_count>{});
    } else return static_cast<T>(D::read(bytes, offset));
}

template<class T, class D>
T restore_native(Bytes bytes, std::size_t offset) {
    using Schema = typename Adapter<T>::schema_type;
    // The caller has already established validity. Use the same layout proof
    // for a single value, an inline field or array, and a vector element.
    if constexpr (native_layout<D, T>)
        return load<T>(bytes, offset);
    else if constexpr (!std::same_as<T, Schema>)
        return Adapter<T>::from(restore_native<Schema, D>(bytes, offset));
    else if constexpr (HasRestore<T>)
        return Adapter<T>::from(restore_schema<T, D>(bytes, offset));
    else return restore_schema<T, D>(bytes, offset);
}
} // namespace intrlay::detail

namespace intrlay {

/// A reconstructible native type for a generated view or a wire descriptor.
template<class T, class Wire>
concept DecodeTargetFor = detail::ValidatableDescriptor<detail::DescriptorOf<Wire>>
    && (detail::decode_support<T, detail::DescriptorOf<Wire>>() != detail::Support::Unsupported);

/// Checks the wire representation and native constraints without constructing T.
template<class T, class Wire> requires DecodeTargetFor<T, Wire>
Expected<void, DecodeError> validate(std::span<const std::byte> bytes, std::size_t offset = 0) {
    using D = detail::DescriptorOf<Wire>;
    auto result = Validator(bytes).template validate<D>(offset);
    if (!result) return result;
    return detail::check_native<T, D>(bytes, offset);
}

/// Projects a trusted encoding without reconstructing T. The bytes must satisfy
/// both the wire format and T's adapter constraints for the entire borrow.
template<class T, class Wire> requires DecodeTargetFor<T, Wire>
auto view_unchecked(std::span<const std::byte> bytes, std::size_t offset = 0) noexcept {
    return detail::DescriptorOf<Wire>::read(bytes, offset);
}

/// Native constraints can span multiple fields, so this projection is read-only
/// even when the caller owns writable bytes. Do not mutate them during the borrow.
template<class T, class Wire> requires DecodeTargetFor<T, Wire>
auto view(std::span<const std::byte> bytes, std::size_t offset = 0)
    -> Expected<decltype(view_unchecked<T, Wire>(bytes, offset)), DecodeError> {
    auto valid = validate<T, Wire>(bytes, offset);
    if (!valid) return Unexpected{valid.error()};
    return view_unchecked<T, Wire>(bytes, offset);
}

/// Caller guarantees a complete valid encoding for T, including adapter invariants.
/// The bytes must stay unchanged throughout the reconstruction.
template<class T, class Wire> requires DecodeTargetFor<T, Wire>
T decode_unchecked(std::span<const std::byte> bytes, std::size_t offset = 0) {
    return detail::restore_native<T, detail::DescriptorOf<Wire>>(bytes, offset);
}

/// Checks the entire representation before constructing the source-language value.
template<class T, class Wire> requires DecodeTargetFor<T, Wire>
Expected<T, DecodeError> decode(std::span<const std::byte> bytes, std::size_t offset = 0) {
    auto valid = validate<T, Wire>(bytes, offset);
    if (!valid) return Unexpected{valid.error()};
    try {
        return decode_unchecked<T, Wire>(bytes, offset);
    } catch (const std::bad_alloc&) {
        return Unexpected{DecodeError::AllocationFailed};
    } catch (const std::length_error&) {
        return Unexpected{DecodeError::AllocationFailed};
    }
}

} // namespace intrlay
