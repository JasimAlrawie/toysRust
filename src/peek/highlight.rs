//! Simple syntax colouring: comments, strings, numbers, keywords and markup tags, by line.
use super::kind::extension;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Token { Comment, Text, Number, Keyword, Name }

/// All of them, for writing their colours.
pub const TOKENS: [Token; 5] = [Token::Comment, Token::Text, Token::Number, Token::Keyword, Token::Name];

impl Token {
    /// 0xRRGGBB, as Visual Studio Code paints it.
    pub fn colour(self, dark: bool) -> u32 {
        match (self, dark) {
            (Token::Comment, true) => 0x6A9955,
            (Token::Comment, false) => 0x008000,
            (Token::Text, true) => 0xCE9178,
            (Token::Text, false) => 0xA31515,
            (Token::Number, true) => 0xB5CEA8,
            (Token::Number, false) => 0x098658,
            (Token::Keyword, true) => 0x569CD6,
            (Token::Keyword, false) => 0x0000FF,
            (Token::Name, true) => 0xDCDCAA,
            (Token::Name, false) => 0x795E26,
        }
    }
}

pub struct Language {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static [&'static str],
    keywords: &'static str,
    /// `<tags attr="x">`
    markup: bool,
    ignore_case: bool,
}

const C: Language = Language { line: &["//"], block: Some(("/*", "*/")), quotes: &["\"", "'"], markup: false, ignore_case: false, keywords: "auto bool break case catch char class const constexpr continue default delete do double else enum explicit extern false float for friend goto if inline int long namespace new nullptr operator private protected public register return short signed sizeof static struct switch template this throw true try typedef typename union unsigned using virtual void volatile while NULL #include #define #ifdef #ifndef #endif #if #else #pragma" };
const CSHARP: Language = Language { keywords: "abstract as async await base bool break byte case catch char checked class const continue decimal default delegate do double else enum event explicit extern false finally fixed float for foreach goto if implicit in int interface internal is lock long namespace new null object operator out override params private protected public readonly record ref return sbyte sealed short sizeof static string struct switch this throw true try typeof uint ulong unchecked unsafe ushort using var virtual void volatile while yield", ..C };
const JAVA: Language = Language { keywords: "abstract assert boolean break byte case catch char class const continue default do double else enum extends false final finally float for fun if implements import instanceof int interface long native new null object override package private protected public return short static super switch synchronized this throw throws transient true try val var void volatile when while", ..C };
const JS: Language = Language { quotes: &["\"", "'", "`"], keywords: "abstract any async await boolean break case catch class const continue debugger default delete do else enum export extends false finally for from function get if implements import in instanceof interface let new null number of private protected public readonly return set static string super switch this throw true try type typeof undefined var void while yield", ..C };
const RUST: Language = Language { quotes: &["\""], keywords: "as async await bool break const continue crate dyn else enum extern false f32 f64 fn for i16 i32 i64 i8 if impl in isize let loop match mod move mut pub ref return self Self static str struct super trait true type u16 u32 u64 u8 unsafe use usize where while None Some Ok Err String Vec Option Result", ..C };
const GO: Language = Language { quotes: &["\"", "'", "`"], keywords: "bool break byte case chan const continue default defer else error fallthrough false for func go goto if import int interface map nil package range return rune select string struct switch true type uint var", ..C };
const SWIFT: Language = Language { quotes: &["\""], keywords: "as break case catch class continue default defer do else enum extension false for func guard if import in init inout is let nil private protocol public return self static struct switch throw throws true try var where while", ..C };
const PHP: Language = Language { line: &["//", "#"], keywords: "abstract array as break case catch class clone const continue declare default do echo else elseif empty extends false final finally fn for foreach function global if implements include instanceof interface isset match namespace new null private protected public require return static switch throw trait true try unset use var while yield", ..C };
const CSS: Language = Language { line: &[], keywords: "important media import supports keyframes font-face", ..C };
const PYTHON: Language = Language { line: &["#"], block: None, quotes: &["\"\"\"", "'''", "\"", "'"], markup: false, ignore_case: false, keywords: "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield match case self" };
const RUBY: Language = Language { quotes: &["\"", "'"], block: Some(("=begin", "=end")), keywords: "alias and begin break case class def defined do else elsif end ensure false for if in module next nil not or redo rescue retry return self super then true undef unless until when while yield require", ..PYTHON };
const SHELL: Language = Language { quotes: &["\"", "'"], keywords: "case do done elif else esac fi for function if in local return select then until while echo export exit set source cd", ..PYTHON };
const POWERSHELL: Language = Language { quotes: &["\"", "'"], block: Some(("<#", "#>")), ignore_case: true, keywords: "begin break catch class continue data do dynamicparam else elseif end enum exit filter finally for foreach from function if in param process return switch throw trap try until using while", ..PYTHON };
const CONFIG: Language = Language { line: &["#", ";"], quotes: &["\"", "'"], keywords: "true false null yes no on off", ..PYTHON };
const SQL: Language = Language { line: &["--"], block: Some(("/*", "*/")), quotes: &["'", "\""], markup: false, ignore_case: true, keywords: "add all alter and as asc begin between by case check column commit constraint create cross database default delete desc distinct drop else end exists foreign from full group having in index inner insert into is join key left like limit not null on or order outer primary procedure references right rollback select set table then top transaction union unique update values view when where with int integer varchar nvarchar char text date datetime bit decimal float" };
const LUA: Language = Language { block: Some(("--[[", "]]")), quotes: &["\"", "'"], ignore_case: false, keywords: "and break do else elseif end false for function goto if in local nil not or repeat return then true until while", ..SQL };
const JSON: Language = Language { line: &["//"], block: Some(("/*", "*/")), quotes: &["\""], keywords: "true false null", markup: false, ignore_case: false };
const XML: Language = Language { line: &[], block: Some(("<!--", "-->")), quotes: &["\"", "'"], keywords: "", markup: true, ignore_case: false };
const BATCH: Language = Language { line: &["::", "REM ", "rem "], block: None, quotes: &["\""], keywords: "call cd cls copy del do echo else endlocal errorlevel exist exit for goto if in md mkdir move not pause popd pushd rd ren rmdir set setlocal shift start title type", markup: false, ignore_case: true };

pub fn language(name: &str) -> Option<&'static Language> {
    let file = name.rsplit(['\\', '/']).next().unwrap_or(name).to_lowercase();
    if matches!(file.as_str(), "makefile" | "dockerfile" | "cmakelists.txt" | ".gitignore" | ".gitattributes" | ".editorconfig" | ".env") {
        return Some(&CONFIG);
    }
    Some(match extension(name).as_str() {
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" | "ino" | "m" | "mm" | "hlsl" | "glsl" | "idl" | "rc" | "proto" => &C,
        "cs" | "csx" => &CSHARP,
        "java" | "kt" | "kts" | "scala" | "groovy" | "gradle" | "dart" => &JAVA,
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "vue" | "svelte" => &JS,
        "rs" => &RUST,
        "go" => &GO,
        "swift" => &SWIFT,
        "php" => &PHP,
        "css" | "scss" | "less" => &CSS,
        "py" | "pyw" | "pyi" | "r" | "pl" => &PYTHON,
        "rb" => &RUBY,
        "sh" | "bash" | "zsh" | "fish" => &SHELL,
        "ps1" | "psm1" | "psd1" => &POWERSHELL,
        "ini" | "toml" | "yaml" | "yml" | "cfg" | "conf" | "properties" | "inf" | "reg" | "mk" | "cmake" | "tf" => &CONFIG,
        "sql" => &SQL,
        "lua" => &LUA,
        "json" | "jsonc" | "json5" | "ipynb" | "lock" => &JSON,
        "xml" | "html" | "htm" | "xhtml" | "xaml" | "csproj" | "vcxproj" | "props" | "targets" | "config" | "manifest" | "resx" | "plist" | "wxs" | "xsd" | "xsl" => &XML,
        "bat" | "cmd" => &BATCH,
        _ => return None,
    })
}

/// What is still open at the end of a line.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum State {
    #[default]
    Code,
    Comment,
    String(&'static str),
    Tag,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where the closing `quote` ends, skipping escaped characters.
fn closing(s: &str, quote: &str) -> Option<usize> {
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if s[i..].starts_with(quote) {
            return Some(i + quote.len());
        }
    }
    None
}

impl Language {
    /// Coloured pieces of `line` as (start, end) in bytes. `state` carries over to the next line.
    pub fn line(&self, line: &str, state: &mut State) -> Vec<(usize, usize, Token)> {
        let mut out = vec![];
        let mut at = 0;
        while at < line.len() {
            let rest = &line[at..];
            match *state {
                State::Comment => {
                    let close = self.block.map_or("", |b| b.1);
                    let len = rest.find(close).map(|i| i + close.len());
                    out.push((at, at + len.unwrap_or(rest.len()), Token::Comment));
                    if len.is_some() {
                        *state = if self.markup { State::Code } else { State::default() };
                    }
                    at += len.unwrap_or(rest.len());
                    continue;
                }
                State::String(q) => {
                    let len = closing(rest, q);
                    out.push((at, at + len.unwrap_or(rest.len()), Token::Text));
                    if len.is_some() {
                        *state = if self.markup { State::Tag } else { State::Code };
                    }
                    at += len.unwrap_or(rest.len());
                    continue;
                }
                State::Code | State::Tag => {}
            }
            let c = rest.chars().next().unwrap();
            if let Some((open, _)) = self.block.filter(|b| rest.starts_with(b.0)) {
                *state = State::Comment;
                out.push((at, at + open.len(), Token::Comment));
                at += open.len();
            } else if self.line.iter().any(|l| rest.starts_with(l)) {
                out.push((at, line.len(), Token::Comment));
                break;
            } else if self.markup && *state == State::Code {
                if c == '<' {
                    let name = 1 + rest[1..].find(|c: char| !(word(c) || "/!?:-.".contains(c))).unwrap_or(rest.len() - 1);
                    out.push((at, at + name, Token::Keyword));
                    *state = State::Tag;
                    at += name;
                } else {
                    at += c.len_utf8();
                }
            } else if let Some(q) = self.quotes.iter().find(|q| rest.starts_with(**q)) {
                // A lone quote in Rust-like code is a lifetime or an apostrophe, not a string.
                let len = closing(&rest[q.len()..], q).map(|n| q.len() + n);
                if len.is_none() && (q.len() == 3 || *q == "`") {
                    *state = State::String(q);
                }
                let len = len.unwrap_or(rest.len());
                out.push((at, at + len, Token::Text));
                at += len;
            } else if self.markup {
                if c == '>' || rest.starts_with("/>") || rest.starts_with("?>") {
                    let n = if c == '>' { 1 } else { 2 };
                    out.push((at, at + n, Token::Keyword));
                    *state = State::Code;
                    at += n;
                } else if word(c) {
                    let n = rest.find(|c: char| !(word(c) || ":-.".contains(c))).unwrap_or(rest.len());
                    out.push((at, at + n, Token::Name));
                    at += n;
                } else {
                    at += c.len_utf8();
                }
            } else if word(c) || c == '#' {
                let n = c.len_utf8() + rest[c.len_utf8()..].find(|d: char| !(word(d) || (c.is_ascii_digit() && d == '.'))).unwrap_or(rest.len() - c.len_utf8());
                let w = &rest[..n];
                if c.is_ascii_digit() {
                    out.push((at, at + n, Token::Number));
                } else if self.keywords.split(' ').any(|k| if self.ignore_case { k.eq_ignore_ascii_case(w) } else { k == w }) {
                    out.push((at, at + n, Token::Keyword));
                } else if rest[n..].starts_with('(') {
                    out.push((at, at + n, Token::Name));
                }
                at += n;
            } else {
                at += c.len_utf8();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Token::*;

    fn run(name: &str, lines: &[&str]) -> Vec<Vec<(String, Token)>> {
        let (lang, mut state) = (language(name).unwrap(), State::Code);
        lines.iter().map(|l| lang.line(l, &mut state).into_iter().map(|(a, b, t)| (l[a..b].to_string(), t)).collect()).collect()
    }
    fn owned(v: &[(&str, Token)]) -> Vec<(String, Token)> {
        v.iter().map(|(s, t)| (s.to_string(), *t)).collect()
    }

    #[test]
    fn colours_code_across_lines() {
        let got = run("a.rs", &["let x = f(\"a\\\"b\", 12); // é", "/* one", "two */ fn"]);
        assert_eq!(got[0], owned(&[("let", Keyword), ("f", Name), ("\"a\\\"b\"", Text), ("12", Number), ("// é", Comment)]));
        assert_eq!(got[1], owned(&[("/*", Comment), (" one", Comment)]));
        assert_eq!(got[2], owned(&[("two */", Comment), ("fn", Keyword)]));
        let got = run("a.py", &["s = \"\"\"a", "b\"\"\" # c"]);
        assert_eq!(got[1], owned(&[("b\"\"\"", Text), ("# c", Comment)]));
        assert_eq!(run("a.SQL", &["Select 1"])[0], owned(&[("Select", Keyword), ("1", Number)]));
    }

    #[test]
    fn colours_markup() {
        let got = run("a.html", &["<a href=\"x\">it's</a> <!-- c -->"]);
        assert_eq!(got[0], owned(&[("<a", Keyword), ("href", Name), ("\"x\"", Text), (">", Keyword), ("</a", Keyword), (">", Keyword), ("<!--", Comment), (" c -->", Comment)]));
    }

    #[test]
    fn never_splits_a_character() {
        for name in ["a.rs", "a.html", "a.bat", "a.sql"] {
            let (lang, mut state) = (language(name).unwrap(), State::Code);
            for line in ["ñ'é\"€ <ü #€ 1.é \\", "<é> \\é", "€"] {
                for (a, b, _) in lang.line(line, &mut state) {
                    assert!(line.get(a..b).is_some(), "{name} {line}");
                }
            }
        }
    }
}
