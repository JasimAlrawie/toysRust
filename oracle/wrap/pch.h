// Replaces the calls that ask for the real monitors with the ones of the test case.
#pragma once
#define NOMINMAX
#define UNICODE
#include <windows.h>
#include <algorithm>
#include <climits>
#include <cmath>
#include <map>
#include <string>
#include <vector>
inline std::vector<RECT> g_monitors;
inline BOOL FakeEnum(HDC, LPCRECT, MONITORENUMPROC f, LPARAM p)
{
    for (size_t i = 0; i < g_monitors.size(); i++) f((HMONITOR)(i + 1), nullptr, nullptr, p);
    return TRUE;
}
inline BOOL FakeInfo(HMONITOR m, LPMONITORINFO i) { i->rcMonitor = g_monitors[(size_t)m - 1]; i->dwFlags = 0; return TRUE; }
inline HMONITOR FakeFromPoint(POINT p, DWORD)
{
    long long best = LLONG_MAX;
    size_t at = 0;
    for (size_t i = 0; i < g_monitors.size(); i++)
    {
        const RECT& r = g_monitors[i];
        long long x = p.x < r.left ? r.left - p.x : p.x >= r.right ? p.x - r.right + 1 : 0;
        long long y = p.y < r.top ? r.top - p.y : p.y >= r.bottom ? p.y - r.bottom + 1 : 0;
        if (x * x + y * y < best) { best = x * x + y * y; at = i + 1; }
    }
    return (HMONITOR)at;
}
#define EnumDisplayMonitors FakeEnum
#undef GetMonitorInfo
#define GetMonitorInfo FakeInfo
#define MonitorFromPoint FakeFromPoint
#define min(a, b) (((a) < (b)) ? (a) : (b))
#define max(a, b) (((a) > (b)) ? (a) : (b))
