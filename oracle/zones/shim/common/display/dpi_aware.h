// The "monitor" handle carries its DPI; the arithmetic is the original's.
#pragma once
namespace DPIAware
{
    constexpr inline int DEFAULT_DPI = 96;
    inline void Convert(HMONITOR m, float& w, float& h) { UINT dpi = (UINT)(UINT_PTR)m; w = w * dpi / DEFAULT_DPI; h = h * dpi / DEFAULT_DPI; }
    inline void InverseConvert(HMONITOR m, float& w, float& h) { UINT dpi = (UINT)(UINT_PTR)m; w = w * DEFAULT_DPI / dpi; h = h * DEFAULT_DPI / dpi; }
}
