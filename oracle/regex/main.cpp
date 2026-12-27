// One line per case: flags (i: ignore case, g: all matches), pattern, format, text, result ("!" if invalid).
#include <cstdio>
#include <cstring>
#include <random>
#include <regex>
#include <string>
#include <utility>
#include <vector>
using namespace std;

mt19937 rng{ 20240607 };
int roll(int n) { return static_cast<int>(rng() % n); }
template<int N> string pick(const char* const (&all)[N]) { return all[roll(N)]; }

int groups;
bool looking; // inside a lookahead, where libc++ numbers groups and finds \b wrongly
// Groups that a back reference can name here: always closed and always set. MSVC refuses open ones and
// takes unset ones as empty text (like ECMAScript), while libc++ accepts the former and fails the latter.
using Groups = vector<int>;
string alternatives(int depth, Groups usable);

string atom(int depth, Groups usable, int& group)
{
    const int kind = roll(depth > 0 ? 16 : 9);
    if (kind < 6) return pick({ "a", "b", "c", "A", "1", "-" });
    if (kind < 9) return pick({ ".", "[ab]", "[^a]", "\\w", "\\d", "\\W", "[a-c1]", "[[:alpha:]]", "\\-", "\\x61", "[\\d_]" });
    if (kind < 13) { group = ++groups; return "(" + alternatives(depth - 1, usable) + ")"; }
    if (kind == 13 && !looking && !usable.empty()) return "\\" + to_string(usable[roll(static_cast<int>(usable.size()))]);
    return "(?:" + alternatives(depth - 1, usable) + ")";
}

string term(int depth, Groups& usable)
{
    if (roll(12) == 0) return looking ? "$" : pick({ "^", "$", "\\b", "\\B" });
    if (depth > 0 && roll(14) == 0) 
    {
        const bool outer = exchange(looking, true);
        const string s = pick({ "(?=", "(?!" }) + alternatives(depth - 1, {}) + ")";
        looking = outer;
        return s;
    }
    int group = 0;
    string s = atom(depth, usable, group);
    if (roll(3) == 0) s += pick({ "*", "+", "?", "{2}", "{1,2}", "{0,1}", "{1,}", "*?", "+?", "??", "{1,2}?" });
    else if (group) usable.push_back(group);
    return s;
}

string alternatives(int depth, Groups usable)
{
    string s;
    for (int i = roll(4) ? 1 : 2; i > 0; --i)
    {
        Groups here = usable;
        for (int n = 1 + roll(3); n > 0; --n) s += term(depth, here);
        if (i > 1) s += "|";
    }
    return s;
}

// regex_replace as in MSVC's <regex>: an empty match is only forbidden right where the last one was,
// and the search stops at the end of the text.
wstring replace(const wstring& text, const wregex& re, const wstring& format, bool all)
{
    wstring out;
    auto pos = text.begin();
    bool not_empty = false;
    wsmatch m;
    const auto search = [&] {
        const auto prev = [&](auto at) { return at == text.begin() ? regex_constants::match_default : regex_constants::match_prev_avail; };
        if (!not_empty) return regex_search(pos, text.end(), m, re, prev(pos));
        if (regex_search(pos, text.end(), m, re, prev(pos) | regex_constants::match_not_null | regex_constants::match_continuous)) return true;
        const auto from = pos;
        if (pos == text.end() || !regex_search(pos + 1, text.end(), m, re, regex_constants::match_prev_avail)) return false;
        out.append(from, from + 1);
        return true;
    };
    while (search())
    {
        out.append(m.prefix().first, m.prefix().second);
        out += m.format(format);
        pos = m[0].second;
        if (!all || pos == text.end()) break;
        not_empty = m[0].length() == 0;
    }
    return out.append(pos, text.end());
}

int main()
{
    for (int n = 0; n < 3000; ++n)
    {
        groups = 0;
        const string pattern = alternatives(3, {});
        string text, format = pick({ "[$&]", "<$1>", "$2-$1", "$01$02", "$'|$&", "$$x", "", "($3)", "$" });
        for (int len = roll(9); len >= 0; --len) text += pick({ "a", "b", "c", "a", "b", "A", "1", "-", " ", "_" });
        text += " "; // libc++ never finds \b at the very end
        const bool icase = roll(2), all = roll(4) && !strpbrk(regex_replace(pattern, regex("\\[\\^"), "").c_str(), "^") && pattern.find("(?=") == string::npos; // it finds ^ after the start, and nothing in empty lookaheads
        string result = "!";
        try
        {
            const wregex re(wstring(pattern.begin(), pattern.end()), icase ? regex::ECMAScript | regex::icase : regex::ECMAScript);
            const wstring r = replace(wstring(text.begin(), text.end()), re, wstring(format.begin(), format.end()), all);
            result = string(r.begin(), r.end());
        }
        catch (const regex_error& e)
        {
            if (e.code() == regex_constants::error_complexity) continue;
        }
        printf("%s%s\t%s\t%s\t%s\t%s\n", icase ? "i" : "", all ? "g" : "", pattern.c_str(), format.c_str(), text.c_str(), result.c_str());
    }
}
