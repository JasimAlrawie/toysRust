// Just enough for the original measuring code to compile outside PowerToys.
#pragma once
#define UNICODE
#define _UNICODE
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <d2d1_3.h>
#include <smmintrin.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <random>
#include <sstream>
#include <string>
#include <vector>
namespace winrt
{
    template<class T> struct com_ptr
    {
        T* p{};
        T* get() const { return p; }
        T* operator->() const { return p; }
        explicit operator bool() const { return p; }
    };
    inline void check_hresult(HRESULT) {}
    struct hstring : std::wstring
    {
        using std::wstring::wstring;
        hstring(std::wstring s) : std::wstring(std::move(s)) {}
    };
    // The unit names of the English resources.
    struct ResourceManager
    {
        struct Value
        {
            std::wstring key;
            hstring ValueAsString() const
            {
                if (key.ends_with(L"Pixel")) return L"px";
                if (key.ends_with(L"Inch")) return L"in";
                if (key.ends_with(L"Centimetre")) return L"cm";
                if (key.ends_with(L"Millimetre")) return L"mm";
                return L"DIP";
            }
        };
        struct Map { Value GetValue(std::wstring k) const { return { k }; } };
        Map MainResourceMap() const { return {}; }
    };
}
