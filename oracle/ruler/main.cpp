// Records what PowerToys' own Screen Ruler code answers, one JSON object per line. See build.sh.
#include "pch.h"
#include "BGRATextureView.h"
#include "EdgeDetection.h"
#include "Measurement.h"

// The test draws the same pictures, so this generator must stay equal to the one in tests/ruler_oracle.rs.
static uint32_t state;
static uint32_t next()
{
    state ^= state << 13;
    state ^= state >> 17;
    state ^= state << 5;
    return state;
}
static int in(int lo, int hi) { return lo + (int)(next() % (uint32_t)(hi - lo + 1)); }

// Flat rectangles on a flat background, plus a little noise in every channel.
static std::vector<uint32_t> picture(int w, int h, int noise)
{
    std::vector<uint32_t> px(w * h, next());
    for (int n = in(0, 6); n > 0; n--)
    {
        const uint32_t color = next();
        const int l = in(0, w - 1), t = in(0, h - 1), r = in(l, w - 1), b = in(t, h - 1);
        for (int y = t; y <= b; y++)
            for (int x = l; x <= r; x++)
                px[y * w + x] = color;
    }
    for (auto& p : px)
        for (int c = 0; c < 32; c += 8)
        {
            const int v = std::clamp((int)(p >> c & 255) + in(-noise, noise), 0, 255);
            p = (p & ~(255u << c)) | (uint32_t)v << c;
        }
    return px;
}

static void text(const std::wstring& s)
{
    printf("\"");
    for (wchar_t c : s)
        c < 128 && c != '\n' ? printf("%c", (char)c) : printf("\\u%04x", c);
    printf("\"");
}

int main()
{
    for (uint32_t seed = 1; seed <= 1500; seed++)
    {
        state = seed * 2654435761u;
        const int w = in(3, 60), h = in(3, 60), noise = in(0, 1) ? in(0, 40) : 0;
        const auto px = picture(w, h, noise);
        BGRATextureView view;
        view.pixels = px.data();
        view.pitch = view.width = w;
        view.height = h;
        const POINT at{ in(-2, w + 1), in(-2, h + 1) };
        const int tolerance = in(0, 3) ? in(0, 90) : in(0, 255);
        printf("{\"seed\":%u,\"edges\":[", seed);
        for (int channel = 0; channel < 2; channel++)
        {
            const RECT r = DetectEdges(view, at, channel == 1, (uint8_t)tolerance);
            printf("%s[%ld,%ld,%ld,%ld]", channel ? "," : "", r.left, r.top, r.right, r.bottom);
        }
        printf("]}\n");
    }

    Measurement::InitResources();
    std::mt19937 rng(20261227);
    auto pick = [&](int lo, int hi) { return lo + (int)(rng() % (unsigned)(hi - lo + 1)); };
    for (int i = 0; i < 1200; i++)
    {
        const RECT r{ 0, 0, pick(0, i % 3 ? 4000 : 40000), pick(0, i % 3 ? 3000 : 90) };
        // As the original gets them: millimetres of the screen over its pixels, or -1 when unknown.
        const int mm = pick(0, 4) ? pick(150, 1200) : 0, pixels = pick(800, 7680), dpi = pick(4, 20) * 24, unit = i % 5;
        const Measurement m(r, mm ? (float)mm / (float)pixels : -1.f, (float)dpi);
        const auto u = Measurement::GetUnitFromIndex(unit);
        printf("{\"size\":[%ld,%ld],\"mm\":%d,\"pixels\":%d,\"dpi\":%d,\"unit\":%d,\"texts\":[", r.right, r.bottom, mm, pixels, dpi, unit);
        for (int mode = 1; mode <= 3; mode++)
        {
            wchar_t buf[128] = {};
            m.Print(buf, 128, mode & 1, mode & 2, u | Measurement::Unit::Pixel);
            std::wostringstream s;
            m.PrintToStream(s, true, mode & 1, mode & 2, u);
            if (mode > 1) printf(",");
            text(buf);
            printf(",");
            text(s.str());
        }
        printf("]}\n");
    }
}
