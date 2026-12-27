// Records what PowerToys' own zone code answers, one JSON object per line. See build.sh.
#include "pch.h"
#include <FancyZonesLib/Layout.h>
#include <FancyZonesLib/Settings.h>
#include <FancyZonesLib/FancyZonesData/CustomLayouts.h>
#include <random>
using namespace FancyZonesDataTypes;

static std::mt19937 rng(20261227);
static int in(int lo, int hi) { return lo + (int)(rng() % (unsigned)(hi - lo + 1)); }
template<class T, class F> static void list(const T& v, F f)
{
    printf("[");
    bool first = true;
    for (const auto& x : v) { if (!first) printf(","); first = false; f(x); }
    printf("]");
}
static void rect(const RECT& r) { printf("[%ld,%ld,%ld,%ld]", r.left, r.top, r.right, r.bottom); }
static void number(long long n) { printf("%lld", n); }
static void ids(const ZoneIndexSet& s) { list(s, number); }

static void layout(LayoutData d, int w, int h, int dpi, int points)
{
    Layout l(d);
    l.Init(RECT{ 0, 0, w, h }, (HMONITOR)(UINT_PTR)dpi);
    printf("{\"kind\":%d,\"size\":[%d,%d],\"dpi\":%d,\"count\":%d,\"spacing\":%d,\"show\":%s,\"radius\":%d", (int)d.type, w, h, dpi, d.zoneCount, d.spacing, d.showSpacing ? "true" : "false", d.sensitivityRadius);
    if (d.type == ZoneSetLayoutType::Custom)
    {
        const auto& c = *CustomLayouts::value;
        if (auto g = std::get_if<GridLayoutInfo>(&c.info))
        {
            printf(",\"grid\":{\"rows\":"); list(g->rowsPercents(), number);
            printf(",\"columns\":"); list(g->columnsPercents(), number);
            printf(",\"map\":"); list(g->cellChildMap(), [](const auto& row) { list(row, number); });
            printf("}");
        }
        else
        {
            const auto& v = std::get<CanvasLayoutInfo>(c.info);
            printf(",\"canvas\":{\"ref\":[%d,%d],\"zones\":", v.lastWorkAreaWidth, v.lastWorkAreaHeight);
            list(v.zones, [](const auto& z) { printf("[%d,%d,%d,%d]", z.x, z.y, z.width, z.height); });
            printf("}");
        }
    }
    printf(",\"zones\":");
    list(l.Zones(), [](const auto& z) { printf("[%lld,", z.first); rect(z.second.GetZoneRect()); printf("]"); });
    printf(",\"points\":[");
    ZoneIndexSet last;
    for (int i = 0; i < points; i++)
    {
        POINT p{ in(-30, w + 30), in(-30, h + 30) };
        // Edges are where the rules differ, so aim half of the points at them.
        if (i % 2 && !l.Zones().empty())
        {
            auto z = std::next(l.Zones().begin(), rng() % l.Zones().size())->second.GetZoneRect();
            p = { (in(0, 1) ? z.left : z.right) + in(-25, 25), in(0, 1) ? in(z.top, z.bottom) : (in(0, 1) ? z.top : z.bottom) + in(-25, 25) };
        }
        printf("%s[%ld,%ld", i ? "," : "", p.x, p.y);
        ZoneIndexSet hit;
        for (int a = 0; a < 4; a++)
        {
            FancyZonesSettings::value.overlappingZonesAlgorithm = (OverlappingZonesAlgorithm)a;
            hit = l.ZonesFromPoint(p);
            printf(","); ids(hit);
        }
        // Dragging with Ctrl: from the previous zones to these.
        auto range = l.GetCombinedZoneRange(last, hit);
        printf(","); ids(range); printf(","); rect(l.GetCombinedZonesRect(range)); printf("]");
        last = hit;
    }
    printf("]}\n");
}

int main()
{
    const std::pair<int, int> sizes[] = { { 1920, 1040 }, { 2560, 1392 }, { 1080, 1872 }, { 3440, 1392 }, { 1366, 728 }, { 5120, 1400 }, { 401, 303 } };
    for (int type = 0; type <= 5; type++)
        for (int count = 1; count <= 14; count++)
        {
            auto [w, h] = sizes[rng() % 7];
            LayoutData d{ .type = (ZoneSetLayoutType)type, .showSpacing = in(0, 3) > 0, .spacing = in(0, 1) ? 16 : in(-15, 40), .zoneCount = count, .sensitivityRadius = in(0, 1) ? 20 : in(0, 60) };
            layout(d, w, h, 96, 12);
        }
    for (int i = 0; i < 60; i++) // custom grids, some of them malformed
    {
        int rows = in(1, 4), cols = in(1, 5);
        std::vector<int> rp, cp;
        auto split = [](std::vector<int>& v, int n) { int left = 10000; for (int k = 1; k < n; k++) { int x = in(500, left - 500 * (n - k)); v.push_back(x); left -= x; } v.push_back(left); };
        split(rp, rows); split(cp, cols);
        std::vector<std::vector<int>> map(rows, std::vector<int>(cols));
        int id = 0;
        for (int r = 0; r < rows; r++)
            for (int c = 0; c < cols; c++)
                map[r][c] = (r && in(0, 3) == 0) ? map[r - 1][c] : (c && in(0, 3) == 0) ? map[r][c - 1] : id++;
        auto [w, h] = sizes[rng() % 7];
        CustomLayoutData c{ .name = L"g", .type = CustomLayoutType::Grid, .info = GridLayoutInfo(GridLayoutInfo::Full{ .rows = rows, .columns = cols, .rowsPercents = rp, .columnsPercents = cp, .cellChildMap = map }) };
        CustomLayouts::value = c;
        layout({ .type = ZoneSetLayoutType::Custom, .spacing = in(0, 24), .zoneCount = id, .sensitivityRadius = in(0, 40) }, w, h, 96, 10);
    }
    for (int i = 0; i < 80; i++) // canvases: overlapping zones, saved on another resolution
    {
        auto [w, h] = sizes[rng() % 7];
        auto [rw, rh] = sizes[rng() % 7];
        const int dpis[] = { 96, 120, 144, 168, 192 };
        CanvasLayoutInfo v{ .lastWorkAreaWidth = rw, .lastWorkAreaHeight = rh };
        for (int k = in(1, 7); k > 0; k--) { int zw = in(60, rw), zh = in(60, rh); v.zones.push_back({ in(-10, rw - zw), in(-10, rh - zh), zw, zh }); }
        CustomLayouts::value = CustomLayoutData{ .name = L"c", .type = CustomLayoutType::Canvas, .info = v };
        layout({ .type = ZoneSetLayoutType::Custom, .zoneCount = (int)v.zones.size(), .sensitivityRadius = in(0, 40) }, w, h, dpis[rng() % 5], 16);
    }
    for (int i = 0; i < 600; i++)
    {
        auto r = [] { int l = in(-2000, 4000), t = in(-1000, 2000); return RECT{ l, t, l + in(1, 2000), t + in(1, 1500) }; };
        const int keys[] = { VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN };
        std::vector<RECT> zones;
        for (int k = in(0, 8); k > 0; k--) zones.push_back(r());
        RECT win = zones.empty() || in(0, 2) ? r() : zones[0];
        int key = keys[rng() % 4];
        printf("{\"key\":%d,\"window\":", key); rect(win);
        printf(",\"rects\":"); list(zones, rect);
        printf(",\"next\":%zu,\"cycled\":", FancyZonesUtils::ChooseNextZoneByPosition(key, win, zones));
        rect(FancyZonesUtils::PrepareRectForCycling(win, RECT{ 0, 0, 1920, 1040 }, key));
        printf("}\n");
    }
    for (int i = 0; i < 200; i++)
    {
        std::vector<std::pair<HMONITOR, RECT>> m;
        int n = in(1, 6);
        for (int k = 0; k < n; k++) { int l = in(-3, 3) * 1920 + in(0, 1) * in(-300, 300), t = in(-2, 2) * 1080 + in(0, 1) * in(-300, 300); m.push_back({ (HMONITOR)(UINT_PTR)k, RECT{ l, t, l + 1920, t + 1080 } }); }
        printf("{\"monitors\":"); list(m, [](const auto& x) { rect(x.second); });
        FancyZonesUtils::OrderMonitors(m);
        printf(",\"order\":"); list(m, [](const auto& x) { number((long long)(UINT_PTR)x.first); });
        printf("}\n");
    }
}
