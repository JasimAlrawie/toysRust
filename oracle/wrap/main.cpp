// Records what PowerToys' own Cursor Wrap code answers, one JSON object per line. See build.sh.
#include <random>
#include "pch.h"
#include "CursorWrapCore.h"
#include <cstdio>


static std::mt19937 rng(20261227);
static int in(int lo, int hi) { return lo + (int)(rng() % (unsigned)(hi - lo + 1)); }

int main()
{
    const std::pair<int, int> sizes[] = { { 1920, 1080 }, { 2560, 1440 }, { 1080, 1920 }, { 3440, 1440 }, { 1366, 768 }, { 3840, 2160 } };
    for (int n = 0; n < 150; n++)
    {
        g_monitors.clear();
        int count = n < 6 ? 1 : in(1, 5);
        for (int i = 0; i < count; i++)
        {
            auto [w, h] = sizes[rng() % 6];
            int x = 0, y = 0;
            if (i) // next to one of the others, sometimes with a gap or barely touching
            {
                RECT o = g_monitors[rng() % g_monitors.size()];
                int gap = in(0, 3) ? 0 : in(-60, 60);
                switch (in(0, 3))
                {
                case 0: x = o.right + gap, y = o.top + in(-1, 1) * in(0, h); break;
                case 1: x = o.left - w - gap, y = o.top + in(-1, 1) * in(0, h); break;
                case 2: y = o.bottom + gap, x = o.left + in(-1, 1) * in(0, w); break;
                default: y = o.top - h - gap, x = o.left + in(-1, 1) * in(0, w);
                }
            }
            g_monitors.push_back({ x, y, x + w, y + h });
        }
        CursorWrapCore core;
        core.UpdateMonitorInfo();
        int mode = in(0, 2);
        printf("{\"monitors\":[");
        for (size_t i = 0; i < g_monitors.size(); i++) { auto& r = g_monitors[i]; printf("%s[%ld,%ld,%ld,%ld]", i ? "," : "", r.left, r.top, r.right, r.bottom); }
        printf("],\"mode\":%d,\"path\":[", mode);
        POINT p{ g_monitors[0].left + 200, g_monitors[0].top + 200 };
        for (int i = 0; i < 60; i++)
        {
            auto& r = g_monitors[rng() % g_monitors.size()];
            // Mostly along the edges and corners, where it matters.
            int x = in(0, 3) ? (in(0, 1) ? r.left + in(-2, 3) : r.right - in(-2, 4)) : in(r.left, r.right - 1);
            int y = in(0, 3) ? (in(0, 1) ? r.top + in(-2, 3) : r.bottom - in(-2, 4)) : in(r.top, r.bottom - 1);
            POINT q = in(0, 3) ? POINT{ x, y } : POINT{ p.x + in(-40, 40), p.y + in(-40, 40) };
            POINT to = core.HandleMouseMove(q, false, mode, false);
            printf("%s[%ld,%ld,%ld,%ld,%zu]", i ? "," : "", q.x, q.y, to.x, to.y, (size_t)FakeFromPoint(q, 0) - 1);
            p = to;
        }
        printf("]}\n");
    }
}
