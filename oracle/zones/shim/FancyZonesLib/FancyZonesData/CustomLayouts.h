#pragma once
#include <FancyZonesLib/FancyZonesDataTypes.h>
struct CustomLayouts
{
    static inline std::optional<FancyZonesDataTypes::CustomLayoutData> value;
    static CustomLayouts& instance() { static CustomLayouts self; return self; }
    auto GetCustomLayoutData(const GUID&) const { return value; }
};
