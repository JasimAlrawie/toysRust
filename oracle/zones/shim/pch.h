// Just enough for the original layout code to compile outside PowerToys.
#pragma once
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <objbase.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <functional>
#include <iterator>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <random>
#include <sstream>
#include <array>
#include <complex>
#include <tuple>
#include <unordered_map>
#include <variant>
#include <vector>
namespace wil
{
    template<class T> struct holder
    {
        T value{};
        holder() = default;
        explicit holder(T v) : value(v) {}
        T get() const { return value; }
        T* operator&() { return &value; }
        explicit operator bool() const { return value != nullptr; }
    };
    using unique_hdc = holder<HDC>;
    using unique_hmodule = holder<HMODULE>;
    using unique_cotaskmem_string = holder<LPWSTR>;
}
// The original relies on the Windows macros; defined last so the C++ headers above are not affected.
#define min(a, b) (((a) < (b)) ? (a) : (b))
#define max(a, b) (((a) > (b)) ? (a) : (b))
