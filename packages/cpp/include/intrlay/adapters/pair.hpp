#pragma once
#include "../adapter.hpp"
#include <tuple>

namespace intrlay {

/// Use the same schema as a two-element tuple. The source borrows both
/// components, so even move-only elements can be serialized in place.
template<class First, class Second>
    requires (!std::is_reference_v<First> && !std::is_reference_v<Second>)
struct Adapter<std::pair<First, Second>> {
    using native_type = std::pair<First, Second>;
    using schema_type = std::tuple<First, Second>;

    static constexpr auto source(const native_type& value) noexcept {
        return std::tie(value.first, value.second);
    }

    static constexpr native_type from(schema_type value)
        requires std::constructible_from<native_type, First&&, Second&&> {
        return {std::get<0>(std::move(value)), std::get<1>(std::move(value))};
    }
};

} // namespace intrlay
