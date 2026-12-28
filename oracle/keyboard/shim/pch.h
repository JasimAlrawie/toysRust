// Just enough of what the engine's own files expect, to compile them without Visual Studio.
#pragma once
#define UNICODE
#include <windows.h>
#include <shlwapi.h>
#include <algorithm>
#include <chrono>
#include <functional>
#include <map>
#include <optional>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <variant>
#include <vector>
namespace winrt
{
    namespace param { struct hstring {}; }
    struct hstring : std::wstring { using std::wstring::wstring; hstring(const std::wstring& s) : std::wstring(s) {} };
    inline hstring to_hstring(unsigned v) { return std::to_wstring(v); }
    inline hstring to_hstring(const wchar_t* s) { return std::wstring(s); }
}
namespace json { struct JsonObject {}; }
struct Logger { template<typename... T> static void trace(T&&...) {} };
#define TRACE(x) static void x() {}
struct Trace
{
    TRACE(DailyKeyToKeyRemapInvoked) TRACE(DailyKeyToShortcutRemapInvoked) TRACE(DailyShortcutToKeyRemapInvoked) TRACE(DailyShortcutToShortcutRemapInvoked)
    TRACE(DailyAppSpecificShortcutToKeyRemapInvoked) TRACE(DailyAppSpecificShortcutToShortcutRemapInvoked)
};
inline std::wstring get_process_path(HWND) { return {}; }
