// Records what PowerToys' own scheduler does, one JSON object per line. See build.sh.
#include "LightSwitchStateManager.h"
#include "ThemeScheduler.h"
#include <ThemeHelper.h>

static std::mt19937 rng(20261227);
static int in(int lo, int hi) { return lo + (int)(rng() % (unsigned)(hi - lo + 1)); }
static bool chance(int percent) { return in(1, 100) <= percent; }

static int bias;
DWORD fake_time_zone(TIME_ZONE_INFORMATION* tz)
{
    *tz = {};
    tz->Bias = bias;
    return TIME_ZONE_ID_UNKNOWN;
}

// Only reached through the default dependencies, which are not used here.
LightSwitchSettings::LightSwitchSettings() {}
LightSwitchSettings::~LightSwitchSettings() {}
LightSwitchSettings& LightSwitchSettings::instance() { static LightSwitchSettings s; return s; }
bool LightSwitchSettings::TryLoadSettings(LightSwitchConfig&, std::wstring&) { return false; }
SunTimesSaveResult LightSwitchSettings::SaveSunTimes(const LightSwitchConfig&, int, int, std::wstring&) { return SunTimesSaveResult::Failed; }
LSTATUS TryGetSystemTheme(bool&) { return 1; }
LSTATUS TryGetAppsTheme(bool&) { return 1; }
LSTATUS TrySetSystemTheme(bool) { return 1; }
LSTATUS TrySetAppsTheme(bool) { return 1; }
LSTATUS TryGetNightLightState(bool&) { return 1; }

using Flag = std::optional<bool>;
static const char* text(Flag f) { return !f ? "null" : *f ? "true" : "false"; }
static Flag flip(Flag f, int percent) { return chance(3) ? Flag() : !f ? Flag(chance(50)) : chance(percent) ? Flag(!*f) : f; }

struct World
{
    Flag theme[2]{ chance(50), chance(50) }, night{ chance(50) };
    bool broken = false;
    unsigned long long now = 0;
    LightSwitchConfig config;
    std::vector<bool> notes;
};

static SYSTEMTIME local(unsigned long long minutes)
{
    ULARGE_INTEGER t;
    t.QuadPart = minutes * 600000000ULL;
    FILETIME f{ t.LowPart, t.HighPart };
    SYSTEMTIME s;
    FileTimeToSystemTime(&f, &s);
    return s;
}

static void configure(LightSwitchConfig& c)
{
    static const wchar_t* places[][2] = { { L"0.0", L"0.0" }, { L"40.4", L"-3.7" }, { L"-33.9", L"151.2" } };
    if (chance(60)) c.scheduleMode = (ScheduleMode)in(0, 3);
    if (chance(20)) { auto& p = places[in(0, 2)]; c.latitude = p[0]; c.longitude = p[1]; }
    if (chance(20)) c.lightTime = in(0, 1439);
    if (chance(20)) c.darkTime = in(0, 1439);
    if (chance(20)) c.sunrise_offset = in(-90, 90);
    if (chance(20)) c.sunset_offset = in(-90, 90);
    if (chance(20)) c.changeSystem = !c.changeSystem;
    if (chance(20)) c.changeApps = !c.changeApps;
}

// Each step: call, time, themes and night light before it, whether writes fail, new settings, state after it.
static void scenario()
{
    World w;
    w.now = in(0, 1440 * 365) + 1440ULL * 155000;
    w.config.changeSystem = w.config.changeApps = true;
    LightSwitchStateManagerDependencies d;
    d.loadSettings = [&](LightSwitchConfig& c, std::wstring&) { c = w.config; return true; };
    d.readTheme = [&](bool system, bool& light) -> LSTATUS { auto t = w.theme[system]; if (t) light = *t; return t ? 0 : 2; };
    d.writeTheme = [&](bool system, bool light) -> LSTATUS { if (w.broken) return 5; w.theme[system] = light; return 0; };
    d.readNightLight = [&]() { return w.night; };
    d.localTime = [&]() { return local(w.now); };
    d.notifyThemeChanged = [&](bool light) { w.notes.push_back(light); };
    d.updateSunTimes = [&](const LightSwitchConfig&, const SYSTEMTIME&) { int day = (int)(w.now / 1440); return std::pair<int, int>{ 300 + day % 7 * 20, 1100 - day % 5 * 30 }; };
    LightSwitchStateManager m(d);
    printf("[");
    for (int i = 0; i < 40; i++)
    {
        const char* call = i == 0 ? "init" : chance(60) ? "tick" : chance(40) ? "toggle" : chance(50) ? "settings" : "night";
        const bool changed = i == 0 || (call[0] == 's' && chance(70));
        if (changed) configure(w.config);
        if (i) w.now += chance(5) ? -in(1, 300) : chance(10) ? in(1000, 3000) : in(0, 240);
        for (auto& t : w.theme) t = flip(t, 12);
        w.night = flip(w.night, 20);
        // What the original does when a manual toggle cannot be written is not ported.
        w.broken = call[1] != 'o' && chance(4);
        w.notes.clear();
        auto& c = w.config;
        printf("%s[\"%s\",%llu,%s,%s,%s,%s,", i ? "," : "", call, w.now, text(w.theme[1]), text(w.theme[0]), text(w.night), text(w.broken));
        if (changed) printf("[%d,\"%ls\",\"%ls\",%d,%d,%d,%d,%s,%s]", (int)c.scheduleMode, c.latitude.c_str(), c.longitude.c_str(), c.lightTime, c.darkTime, c.sunrise_offset, c.sunset_offset, text(c.changeSystem), text(c.changeApps));
        else printf("null");
        if (call[0] == 'i') m.SyncInitialThemeState();
        else if (call[1] == 'o') m.ToggleTheme();
        else if (call[0] == 't') m.OnTick();
        else if (call[0] == 's') m.OnSettingsChanged();
        else m.OnNightLightChange();
        auto s = m.GetState();
        printf(",[%s,%s,%s,%d,%d", text(w.theme[1]), text(w.theme[0]), text(s.isManualOverride), s.effectiveLightMinutes, s.effectiveDarkMinutes);
        for (bool n : w.notes) printf(",%s", text(n));
        printf("]]");
    }
    printf("]\n");
}

int main()
{
    for (int i = 0; i < 600; i++)
    {
        double lat = in(-9000, 9000) / 100., lon = in(-18000, 18000) / 100.;
        int y = in(2020, 2050), m = in(1, 12), d = in(1, 28);
        bias = in(-56, 48) * 15;
        auto s = CalculateSunriseSunset(lat, lon, y, m, d);
        printf("{\"place\":[%.2f,%.2f],\"date\":[%d,%d,%d],\"bias\":%d,\"out\":[%d,%d]}\n", lat, lon, y, m, d, bias, s.sunriseHour * 60 + s.sunriseMinute, s.sunsetHour * 60 + s.sunsetMinute);
    }
    for (int i = 0; i < 150; i++) scenario();
}
