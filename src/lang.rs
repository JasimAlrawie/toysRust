//! The language of the interface. English by default; the choice lives in PowerToys' own
//! `language.json`, so both programs share it. Each text is written in English and Spanish where it
//! is used; the other languages are tables in `assets/lang`, keyed by the English text, packed into
//! the program by `build.rs` and unpacked only when chosen.
use std::{collections::HashMap, path::Path, sync::{OnceLock, atomic::{AtomicU8, Ordering}}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lang { En, Es, Fr, De, It, Pt, Ja, Zh }

/// PowerToys' tag, the name in its own language, and the table.
pub const LANGS: [(Lang, &str, &str); 8] = [
    (Lang::En, "en-US", "English"),
    (Lang::Es, "es-ES", "Español"),
    (Lang::Fr, "fr-FR", "Français"),
    (Lang::De, "de-DE", "Deutsch"),
    (Lang::It, "it-IT", "Italiano"),
    (Lang::Pt, "pt-BR", "Português (Brasil)"),
    (Lang::Ja, "ja-JP", "日本語"),
    (Lang::Zh, "zh-CN", "简体中文"),
];

const PACKED: [&[u8]; 6] = [
    include_bytes!(concat!(env!("OUT_DIR"), "/fr.json.z")),
    include_bytes!(concat!(env!("OUT_DIR"), "/de.json.z")),
    include_bytes!(concat!(env!("OUT_DIR"), "/it.json.z")),
    include_bytes!(concat!(env!("OUT_DIR"), "/pt.json.z")),
    include_bytes!(concat!(env!("OUT_DIR"), "/ja.json.z")),
    include_bytes!(concat!(env!("OUT_DIR"), "/zh.json.z")),
];

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);
static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; 6] = [const { OnceLock::new() }; 6];

pub fn current() -> Lang {
    LANGS[CURRENT.load(Ordering::Relaxed) as usize].0
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// The language of a PowerToys tag. An empty tag means Windows' own language.
pub fn of_tag(tag: &str) -> Lang {
    let tag = if tag.is_empty() { windows_tag() } else { tag.to_string() };
    let base = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
    match base.as_str() {
        "es" => Lang::Es,
        "fr" => Lang::Fr,
        "de" => Lang::De,
        "it" => Lang::It,
        "pt" => Lang::Pt,
        "ja" => Lang::Ja,
        // Traditional Chinese is not here: better English than the wrong script.
        "zh" if !tag.to_ascii_lowercase().contains("tw") && !tag.to_ascii_lowercase().contains("hant") => Lang::Zh,
        _ => Lang::En,
    }
}

#[cfg(windows)]
fn windows_tag() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n.saturating_sub(1)])
}
#[cfg(not(windows))]
fn windows_tag() -> String {
    String::new()
}

pub fn tag(lang: Lang) -> &'static str {
    LANGS[lang as usize].1
}

/// The tag saved in `language.json`; None if there is no file, which means English.
pub fn saved(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("language.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    Some(v["LanguageTag"].as_str().unwrap_or("").to_string())
}

/// Reads the choice. Returns whether the language changed.
pub fn load(root: &Path) -> bool {
    let lang = saved(root).map_or(Lang::En, |t| of_tag(&t));
    let changed = lang != current();
    set(lang);
    changed
}

/// Saves the choice as PowerToys does; an empty tag follows Windows.
pub fn save(root: &Path, tag: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    std::fs::write(root.join("language.json"), serde_json::json!({ "LanguageTag": tag }).to_string())
}

fn table(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
    let i = lang as usize - 2;
    TABLES[i].get_or_init(|| {
        let text = miniz_oxide::inflate::decompress_to_vec(PACKED[i]).unwrap_or_default();
        let map: HashMap<String, String> = serde_json::from_slice(&text).unwrap_or_default();
        map.into_iter().map(|(k, v)| (&*Box::leak(k.into_boxed_str()), &*Box::leak(v.into_boxed_str()))).collect()
    })
}

/// A text of the interface, written in English and Spanish.
pub fn tr(en: &'static str, es: &'static str) -> &'static str {
    match current() {
        Lang::En => en,
        Lang::Es => es,
        lang => table(lang).get(en).copied().unwrap_or(en),
    }
}

/// Every pair of texts written in the code, as `tr` receives them: two string literals followed by
/// a closing parenthesis, in `tr("…", "…")`, `("…", "…")` and the helpers of the settings pages.
#[cfg(test)]
pub fn pairs_in(source: &str) -> Vec<(String, String)> {
    #[derive(PartialEq)]
    enum Tok { Str(String), P(char), Other }
    let source = source.split("#[cfg(test)]").next().unwrap_or(source);
    let c: Vec<char> = source.chars().collect();
    let mut toks = vec![];
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => while i < c.len() && c[i] != '\n' { i += 1 },
            '/' if c.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < c.len() && !(c[i] == '*' && c[i + 1] == '/') { i += 1 }
                i += 2;
            }
            'r' if (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#')) && !c.get(i.wrapping_sub(1)).is_some_and(|p| p.is_alphanumeric() || *p == '_') => {
                let mut j = i + 1;
                let mut hashes = 0;
                while c.get(j) == Some(&'#') { hashes += 1; j += 1 }
                if c.get(j) != Some(&'"') { i += 1; continue }
                let start = j + 1;
                let end_mark: Vec<char> = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
                let mut k = start;
                while k < c.len() && c[k..].iter().take(end_mark.len()).ne(end_mark.iter()) { k += 1 }
                toks.push(Tok::Other);
                i = k + end_mark.len();
            }
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' {
                        i += 1;
                        match c[i] {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            '0' => s.push('\0'),
                            'u' => {
                                let close = (i..c.len()).find(|&k| c[k] == '}').unwrap();
                                let hex: String = c[i + 2..close].iter().collect();
                                s.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                                i = close;
                            }
                            '\n' => {
                                while c.get(i + 1).is_some_and(|c| c.is_whitespace()) { i += 1 }
                            }
                            other => s.push(other),
                        }
                    } else {
                        s.push(c[i]);
                    }
                    i += 1;
                }
                i += 1;
                toks.push(Tok::Str(s));
            }
            '\'' => {
                // A character, or a lifetime.
                if c.get(i + 1) == Some(&'\\') {
                    i += 2;
                    while i < c.len() && c[i] != '\'' { i += 1 }
                    i += 1;
                } else if c.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
                toks.push(Tok::Other);
            }
            ch if ch.is_whitespace() => i += 1,
            ch @ (',' | ')') => {
                toks.push(Tok::P(ch));
                i += 1;
            }
            _ => {
                toks.push(Tok::Other);
                i += 1;
            }
        }
    }
    let mut out = vec![];
    for w in toks.windows(4) {
        if let [Tok::Str(a), Tok::P(','), Tok::Str(b), Tok::P(')')] = w
            && !a.is_empty()
        {
            out.push((a.clone(), b.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Leaves out pairs that are not texts of the interface: symbols, names of metadata and keys.
    fn is_text(en: &str, es: &str) -> bool {
        let constant = en.len() > 1 && en.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit()) && (en.contains('_') || es.contains(':'));
        // Names of properties, colors of the settings and registry types: one word that is code.
        let camel = en.as_bytes().windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
        let code = !en.contains(' ') && (en.contains(['_', ':', '<', '.']) || camel || (en.contains('-') && !en.chars().any(|c| c.is_ascii_uppercase())));
        en.chars().any(char::is_alphabetic) && !constant && !code && !en.starts_with("HKEY_")
    }

    fn all_pairs() -> BTreeMap<String, String> {
        fn walk(dir: &Path, out: &mut BTreeMap<String, String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "tests.rs" && n != "lang.rs") {
                    for (en, es) in pairs_in(&std::fs::read_to_string(&p).unwrap()) {
                        if is_text(&en, &es) {
                            out.insert(en, es);
                        }
                    }
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut out);
        out
    }

    #[test]
    fn finds_the_pairs() {
        let src = "let a = tr(\"Hi \\\"you\\\"\", \"Hola\"); // tr(\"no\", \"no\")\nconst X: Text = (\"A\\u{2192}\", \"B\"); f('\"', r\"x\", \"y\"); g(\"k\", 1, \"Up\", \"Arriba\")";
        assert_eq!(pairs_in(src), [("Hi \"you\"".into(), "Hola".into()), ("A\u{2192}".into(), "B".into()), ("Up".into(), "Arriba".into())]);
    }

    #[test]
    fn tags() {
        assert_eq!((of_tag("es-MX"), of_tag("pt-PT"), of_tag("zh-TW"), of_tag("zh-CN"), of_tag("ar-SA")), (Lang::Es, Lang::Pt, Lang::En, Lang::Zh, Lang::En));
    }

    /// Writes `target/lang/<code>.missing.json` with the texts each table lacks, for translating.
    #[test]
    fn every_language_has_every_text() {
        let pairs = all_pairs();
        assert!(pairs.len() > 500, "{}", pairs.len());
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/lang"));
        std::fs::create_dir_all(dir).unwrap();
        let mut problems = vec![];
        for (i, code) in ["fr", "de", "it", "pt", "ja", "zh"].iter().enumerate() {
            let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/lang")).join(format!("{code}.json"));
            let table: BTreeMap<String, String> = std::fs::read_to_string(&path).ok().map(|t| serde_json::from_str(&t).unwrap()).unwrap_or_default();
            let missing: BTreeMap<&String, &String> = pairs.iter().filter(|(en, _)| !table.contains_key(*en)).collect();
            let stale: BTreeSet<&String> = table.keys().filter(|k| !pairs.contains_key(*k)).collect();
            let packed: HashMap<String, String> = serde_json::from_slice(&miniz_oxide::inflate::decompress_to_vec(PACKED[i]).unwrap()).unwrap();
            assert_eq!(packed.len(), table.len(), "{code}: build again");
            std::fs::write(dir.join(format!("{code}.missing.json")), serde_json::to_string_pretty(&missing).unwrap()).unwrap();
            if !missing.is_empty() || !stale.is_empty() {
                problems.push(format!("{code}: {} missing, stale {stale:?}", missing.len()));
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    }
}
