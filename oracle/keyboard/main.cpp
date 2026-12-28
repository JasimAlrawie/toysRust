// Random remappings and keys for PowerToys' Keyboard Manager engine, with what the programs receive.
// The output uses the words of tests/data/keyboard_manager.txt, plus one line per key: "pressed > what nobody hid".
#include <cstdio>
#include <keyboardmanager/KeyboardManagerEngineLibrary/State.h>
#include <keyboardmanager/KeyboardManagerEngineLibrary/KeyboardEventHandlers.h>
#include "MockedInput.h"
using namespace KeyboardEventHandlers;

static unsigned seed = 1;
static unsigned rnd(unsigned n)
{
    seed = seed * 1103515245 + 12345;
    return (seed >> 16) % n;
}
template<size_t N> static DWORD pick(const DWORD (&from)[N]) { return from[rnd(N)]; }
static const DWORD actions[] = { 'A', 'B', 'C', VK_CAPITAL };
static const DWORD modifiers[] = { VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_SHIFT, VK_LSHIFT, 0x104, VK_LWIN };
static const DWORD physical[] = { VK_LCONTROL, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LSHIFT, VK_LWIN, 'A', 'A', 'B', 'B', 'C', VK_CAPITAL };

static Shortcut shortcut(bool chord)
{
    Shortcut s;
    for (int n = 1 + rnd(2); n > 0; n--) s.SetKey(pick(modifiers));
    s.SetKey(pick(actions));
    if (chord) s.SetSecondKey(pick(actions));
    return s;
}
static std::string text(Shortcut s)
{
    std::string out;
    for (auto k : s.GetKeyCodes()) { char b[16]; sprintf(b, "%s%lX", out.empty() ? "" : "+", k); out += b; }
    if (s.HasChord()) { char b[16]; sprintf(b, "+%lX", s.GetSecondKey()); out += b; }
    return out;
}
static std::pair<KeyShortcutTextUnion, std::string> target(bool allowText)
{
    char b[16];
    switch (rnd(allowText ? 7 : 6))
    {
    case 0: return { (DWORD)0x100, "100" };
    case 1: case 2: { DWORD k = rnd(3) ? pick(actions) : pick(modifiers); sprintf(b, "%lX", k); return { k, b }; }
    case 6: return { std::wstring(L"hi"), "'hi" };
    default: { auto s = shortcut(false); return { s, text(s) }; }
    }
}

int main()
{
    for (int test = 1; test <= 300; test++)
    {
        seed = test * 7919;
        State state;
        KeyboardManagerInput::MockedInput input;
        std::string seen;
        input.SetHookProc([&](LowlevelKeyboardEvent* e) -> intptr_t {
            auto handled = [&] {
                if (e->lParam->dwExtraInfo == KeyboardManagerConstants::KEYBOARDMANAGER_SUPPRESS_FLAG) return true;
                return HandleSingleKeyAloneRemapEvent(input, e, state) == 1 || HandleSingleKeyRemapEvent(input, e, state) == 1 ||
                       HandleAppSpecificShortcutRemapEvent(input, e, state) == 1 || HandleSingleKeyToTextRemapEvent(input, e, state) == 1 ||
                       HandleOSLevelShortcutRemapEvent(input, e, state) == 1;
            }();
            if (!handled)
            {
                char b[16];
                sprintf(b, " %lX%s", e->lParam->vkCode, e->wParam == WM_KEYUP || e->wParam == WM_SYSKEYUP ? "^" : "");
                seen += b;
            }
            return handled;
        });
        printf("test all %d\n", test);
        for (int n = 1 + rnd(5); n > 0; n--)
        {
            auto from = shortcut(rnd(4) == 0);
            from.exactMatch = rnd(5) == 0;
            auto [to, name] = target(true);
            const char* exact = from.exactMatch ? " exact" : "";
            if (rnd(4) == 0)
            {
                if (state.AddAppSpecificShortcut(L"app.exe", from, to)) printf("app app.exe %s %s%s\n", text(from).c_str(), name.c_str(), exact);
            }
            else if (state.AddOSLevelShortcut(from, to)) printf("global %s %s%s\n", text(from).c_str(), name.c_str(), exact);
        }
        for (int n = rnd(3); n > 0; n--)
        {
            DWORD from = pick(physical);
            auto [to, name] = target(false);
            if (state.AddSingleKeyRemap(from, to)) printf("single %lX %s\n", from, name.c_str());
        }
        if (rnd(4) == 0)
        {
            DWORD from = pick(physical);
            auto [to, name] = target(false);
            state.AddSingleKeyAloneRemap(from, to);
            printf("alone %lX %s\n", from, name.c_str());
        }
        if (rnd(4) == 0)
        {
            DWORD from = pick(actions);
            state.AddSingleKeyToTextRemap(from, L"hi");
            printf("text %lX hi\n", from);
        }
        if (rnd(2))
        {
            input.SetForegroundProcess(L"App.exe");
            printf("foreground App.exe\n");
        }
        std::vector<DWORD> held;
        auto press = [&](DWORD k, bool up) {
            seen.clear();
            input.SendVirtualInput({ { .type = INPUT_KEYBOARD, .ki = { .wVk = (WORD)k, .dwFlags = up ? KEYEVENTF_KEYUP : 0ul } } });
            printf("%lX%s >%s\n", k, up ? "^" : "", seen.c_str());
        };
        for (int n = 0; n < 24; n++)
        {
            // As the hands do: mostly press while few keys are held, and release them in any order.
            if (held.empty() || rnd(6) >= held.size() + 1)
            {
                DWORD k = pick(physical);
                if (std::find(held.begin(), held.end(), k) == held.end()) held.push_back(k);
                press(k, false);
            }
            else if (rnd(6) == 0) press(held.back(), false);
            else
            {
                size_t i = rnd(held.size());
                DWORD k = held[i];
                held.erase(held.begin() + i);
                press(k, true);
            }
        }
        while (!held.empty())
        {
            press(held.back(), true);
            held.pop_back();
        }
    }
}
