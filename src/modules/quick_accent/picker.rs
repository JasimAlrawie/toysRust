//! The characters of each key, their order, the selection and where the bar goes.
use std::collections::HashMap;

/// `LANG vk chars...` per line, in the order of the popup.
const TABLE: &str = include_str!("chars.txt");

/// Every character of the chosen languages for a key. `languages` is the `selected_lang` setting.
pub fn characters(vk: u32, languages: &str) -> Vec<String> {
    let chosen: Vec<_> = languages.split(',').map(str::trim).filter(|l| !l.is_empty()).collect();
    let all = chosen.iter().any(|l| l.eq_ignore_ascii_case("ALL"));
    let name = key_name(vk);
    let mut out: Vec<String> = vec![];
    for line in TABLE.lines() {
        let mut parts = line.split(' ');
        let (language, key) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if key == name && (all || chosen.iter().any(|l| l.eq_ignore_ascii_case(language))) {
            for c in parts {
                if !out.iter().any(|o| o == c) {
                    out.push(c.into());
                }
            }
        }
    }
    out
}

fn key_name(vk: u32) -> String {
    let punctuation = [(0xBB, "PLUS"), (0xBC, "COMMA"), (0xBE, "PERIOD"), (0xBD, "MINUS"), (0x6A, "MULTIPLY_"), (0xBF, "SLASH_"), (0x6F, "DIVIDE_"), (0xDC, "BACKSLASH")];
    match punctuation.iter().find(|(k, _)| *k == vk) {
        Some((_, name)) => format!("VK_{name}"),
        None => format!("VK_{}", char::from_u32(vk).unwrap_or(' ')),
    }
}

/// The keys of one language with their characters, in the order of the keys: (label, characters).
pub fn mappings(language: &str) -> Vec<(&'static str, Vec<&'static str>)> {
    let punctuation = [("PLUS", 0xBB), ("COMMA", 0xBC), ("PERIOD", 0xBE), ("MINUS", 0xBD), ("MULTIPLY_", 0x6A), ("SLASH_", 0xBF), ("DIVIDE_", 0x6F), ("BACKSLASH", 0xDC)];
    let mut found: Vec<(u32, &str, Vec<&str>)> = TABLE
        .lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            (parts.next() == Some(language)).then_some(())?;
            let name = parts.next()?.strip_prefix("VK_")?;
            let vk = punctuation.iter().find(|p| p.0 == name).map_or_else(|| name.chars().next().map_or(0, u32::from), |p| p.1);
            Some((vk, name.trim_end_matches('_'), parts.collect()))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, label, characters)| (label, characters)).collect()
}

/// .NET's invariant upper case: one code point to one code point.
fn simple_upper(s: &str) -> String {
    s.chars().map(|c| char::from_u32(unsafe { windows::Win32::Globalization::u_toupper(c as i32) } as u32).unwrap_or(c)).collect()
}

pub fn to_upper(characters: Vec<String>) -> Vec<String> {
    characters
        .into_iter()
        .filter_map(|c| {
            Some(match c.as_str() {
                "ß" => "ẞ".into(),
                "ǰ" => "J\u{30c}".into(),
                "ı\u{307}\u{304}" => "İ\u{304}".into(),
                "ı" => "İ".into(),
                "ᵛ" => "ⱽ".into(),
                "ⁿ" => "ᴺ".into(),
                "ϑ" => return None,
                _ => simple_upper(&c),
            })
        })
        .collect()
}

/// Times each character was chosen and when last.
pub type Usage = HashMap<String, (u64, u64)>;

pub fn rank(mut characters: Vec<String>, uppercase: bool, usage: Option<&Usage>) -> Vec<String> {
    if uppercase {
        characters = to_upper(characters);
        // Some lowercase letters share an upper case (σ and ς).
        if usage.is_some() {
            let mut seen = std::collections::HashSet::new();
            characters.retain(|c| seen.insert(c.clone()));
        }
    }
    if let Some(usage) = usage {
        characters.sort_by_key(|c| std::cmp::Reverse(usage.get(c).copied().unwrap_or_default()));
    }
    characters
}

/// The new selection after a trigger key. `selected` is None for the first one once the bar was summoned.
pub fn select(selected: Option<usize>, count: usize, trigger: u32, shift: bool, from_left: bool) -> usize {
    use super::gesture::{LEFT, SPACE};
    let last = count.saturating_sub(1);
    match selected {
        None if trigger == SPACE => if shift { last } else { 0 },
        None if from_left => 0,
        None if trigger == LEFT => (count / 2).saturating_sub(1),
        None => (count / 2).min(last),
        Some(i) if trigger == LEFT || trigger == SPACE && shift => if i == 0 { last } else { i - 1 },
        Some(i) => if i < last { i + 1 } else { 0 },
    }
}

/// Top left corner of a `size` window (DIPs) on a work area (pixels), for PowerToys' `toolbar_position`.
pub fn place(position: &str, screen: (f64, f64, f64, f64), size: (f64, f64), dpi: f64) -> (f64, f64) {
    const OFFSET: f64 = 24.;
    let (x, y, w, h) = screen;
    let (width, height) = (size.0 * dpi, size.1 * dpi);
    let left = match position {
        "Left" | "Top left corner" | "Bottom left corner" => x + OFFSET,
        "Right" | "Top right corner" | "Bottom right corner" => x + w - (width + OFFSET),
        _ => x + w / 2. - width / 2.,
    };
    let top = match position {
        "Left" | "Right" | "Center" => y + h / 2. - height / 2.,
        "Bottom center" | "Bottom left corner" | "Bottom right corner" => y + h - (height + OFFSET),
        _ => y + OFFSET,
    };
    (left, top)
}

/// Width in DIPs of the whole window: the items, the margins around them and room for the description.
pub fn width(items: usize, item: f64, chrome: f64, description: f64, max: f64) -> f64 {
    let floor = item + chrome;
    (items as f64 * item + chrome).max(description).clamp(floor, max.max(floor))
}

/// "(U+00E9) LATIN SMALL LETTER E WITH ACUTE", or each code point of a longer text.
pub fn describe(text: &str, name: impl Fn(char) -> String) -> String {
    let points: Vec<char> = text.chars().collect();
    if let [c] = points[..] {
        return format!("(U+{:04X}) {}", c as u32, name(c));
    }
    let codes: Vec<_> = points.iter().map(|&c| format!("{c}: (U+{:04X})", c as u32)).collect();
    let names: Vec<_> = points.iter().map(|&c| name(c)).collect();
    format!("{}: {}", codes.join(" - "), names.join(", "))
}
