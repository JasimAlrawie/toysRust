// Just enough for the original scheduling code to compile outside PowerToys.
#pragma once
#define NOMINMAX
#include <windows.h>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <random>
#include <string>
#include <vector>
// The recording must not depend on where it is made.
DWORD fake_time_zone(TIME_ZONE_INFORMATION*);
#define GetTimeZoneInformation fake_time_zone
namespace LightSwitchStrings { template<class... A> std::wstring Format(const std::wstring& s, const A&...) { return s; } }
#define GET_RESOURCE_STRING(id) std::wstring()
