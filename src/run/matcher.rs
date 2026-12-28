//! PowerToys Run's fuzzy search (`Wox.Infrastructure/StringMatcher.cs`).

/// Upper case without accents, one character per character, so that positions are kept.
pub fn fold(c: char) -> char {
    let c = c.to_uppercase().next().unwrap_or(c);
    match c {
        'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
        'Ç' | 'Ć' | 'Č' => 'C',
        'È'..='Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'Ì'..='Ï' | 'Ī' | 'Į' | 'İ' => 'I',
        'Ñ' | 'Ń' | 'Ň' => 'N',
        'Ò'..='Ö' | 'Ō' | 'Ő' => 'O',
        'Ù'..='Ü' | 'Ū' | 'Ů' | 'Ű' => 'U',
        'Ý' | 'Ÿ' => 'Y',
        _ => c,
    }
}

#[derive(Default, Debug)]
pub struct Match {
    pub score: i32,
    /// Positions (in characters) of what matched.
    pub at: Vec<usize>,
}

/// The best match from any starting position; None if there is none.
pub fn search(query: &str, text: &str) -> Option<Match> {
    let query = query.trim();
    let hay: Vec<char> = text.chars().map(fold).collect();
    let words: Vec<Vec<char>> = query.split(' ').filter(|w| !w.is_empty()).map(|w| w.chars().map(fold).collect()).collect();
    if words.is_empty() {
        return None;
    }
    let chars = query.chars().count() as i64;
    let mut best: Option<Match> = None;
    for start in 0..hay.len() {
        if let Some(m) = from(&hay, &words, chars, start)
            && best.as_ref().is_none_or(|b| m.score > b.score)
        {
            best = Some(m);
        }
    }
    best
}

fn from(hay: &[char], words: &[Vec<char>], chars: i64, start: usize) -> Option<Match> {
    let (mut word, mut in_word) = (0, 0);
    let (mut first, mut first_in_word, mut last) = (usize::MAX, 0, 0);
    let (mut previous, mut all_contained) = (false, true);
    let (mut at, mut spaces) = (vec![], vec![]);
    for (i, &c) in hay.iter().enumerate().skip(start) {
        if c == ' ' && word == 0 {
            spaces.push(i);
        }
        if c != words[word][in_word] {
            previous = false;
            continue;
        }
        first = first.min(i);
        if in_word == 0 {
            previous = true;
            first_in_word = i;
        } else if !previous {
            // A better match than a scattered one: everything before is right here.
            let from = i - in_word;
            if hay[from..i] == words[word][..in_word] {
                previous = true;
                if word == 0 {
                    first = from;
                }
                at.retain(|&x| x < first_in_word);
                at.extend(from..i);
            }
        }
        last = i + 1;
        at.push(i);
        in_word += 1;
        if in_word == words[word].len() {
            all_contained &= previous;
            word += 1;
            in_word = 0;
            if word == words.len() {
                break;
            }
        }
    }
    if word < words.len() {
        return None;
    }
    let space = spaces.iter().rev().find(|&&s| s < first).map_or(-1, |&s| s as i64);
    let length = (last - first) as i64;
    let mut score = 100 * (chars + 1) * 2 / ((1 + first as i64 - space - 1) + 2 * (length + 1));
    let extra = hay.len() as i64 - chars;
    score += if extra < 5 { 20 } else if extra < 10 { 10 } else { 0 };
    if all_contained {
        let n: i64 = words.iter().map(|w| w.len() as i64).sum();
        score += if n <= 4 { n * 10 } else { 40 + (n - 4) * 5 };
    }
    Some(Match { score: score as i32, at })
}

/// The matched characters of a text as (start, length) runs in UTF-16.
pub fn runs(text: &str, at: &[usize]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    let mut place = 0;
    for (i, c) in text.chars().enumerate() {
        let n = c.len_utf16() as u32;
        if at.contains(&i) {
            match out.last_mut().filter(|r| r.0 + r.1 == place) {
                Some(run) => run.1 += n,
                None => out.push((place, n)),
            }
        }
        place += n;
    }
    out
}

/// The score, 0 if it does not match.
pub fn score(query: &str, text: &str) -> i32 {
    #[cfg(windows)]
    let (query, text) = &(pinyin::spell(query), pinyin::spell(text));
    search(query, text).map_or(0, |m| m.score)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_starts_and_whole_words() {
        assert!(score("cal", "Calculator") > score("cal", "Local Disk Manager"));
        assert!(score("note", "Notepad") > score("note", "Network only test"));
        assert_eq!(search("vs code", "Visual Studio Code").unwrap().at, [0, 2, 14, 15, 16, 17]);
        assert_eq!(runs("\u{1F600}abcd", &[1, 2, 4]), [(2, 2), (5, 1)]);
        assert!(search("xyz", "Calculator").is_none());
        assert_eq!(score("cafe", "Café"), score("cafe", "Cafe"));
        // 100*(3+1)*2 / (1 + 2*(3+1)) + 20 (short) + 30 (all contained)
        assert_eq!(score("cmd", "cmd"), 88 + 50);
    }
}

pub fn set_pinyin(on: bool) {
    #[cfg(windows)]
    pinyin::ON.set(on);
    #[cfg(not(windows))]
    let _ = on;
}

/// "Use Pinyin": Chinese is matched by its romanisation, as PowerToys' `Alphabet`. The readings are
/// the ones of Windows' own ICU.
#[cfg(windows)]
mod pinyin {
    use std::{borrow::Cow, cell::{Cell, OnceCell}};
    use windows::Win32::Globalization::*;

    thread_local! {
        pub static ON: Cell<bool> = const { Cell::new(false) };
        static HAN: OnceCell<usize> = const { OnceCell::new() };
    }

    fn han(c: char) -> bool {
        matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}')
    }

    /// Without tone marks, and `v` for `ü`, as PowerToys writes it.
    fn plain(c: char) -> char {
        match c {
            'ā' | 'á' | 'ǎ' | 'à' => 'a',
            'ē' | 'é' | 'ě' | 'è' => 'e',
            'ī' | 'í' | 'ǐ' | 'ì' => 'i',
            'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
            'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => 'v',
            'ń' | 'ň' | 'ǹ' => 'n',
            c => c,
        }
    }

    fn syllable(c: char) -> Option<String> {
        let t = HAN.with(|h| {
            *h.get_or_init(|| {
                let id: Vec<u16> = "Han-Latin".encode_utf16().chain([0]).collect();
                let mut status = U_ZERO_ERROR;
                let t = unsafe { utrans_openU(id.as_ptr(), -1, UTRANS_FORWARD, std::ptr::null(), 0, std::ptr::null_mut(), &mut status) };
                if status.0 > 0 { 0 } else { t as usize }
            })
        });
        if t == 0 {
            return None;
        }
        let mut buf = [0u16; 16];
        let mut len = c.encode_utf16(&mut buf).len() as i32;
        let (mut limit, mut status) = (len, U_ZERO_ERROR);
        unsafe { utrans_transUChars(t as *const _, buf.as_mut_ptr(), &mut len, buf.len() as i32, 0, &mut limit, &mut status) };
        (status.0 <= 0).then(|| String::from_utf16_lossy(&buf[..len as usize]).chars().map(plain).filter(|c| !c.is_whitespace()).collect())
    }

    /// The initials and then the whole spelling, so that either can be typed. Other text stays.
    // shortcut: one reading per character (PowerToys tries all of a heteronym's).
    pub fn spell(text: &str) -> Cow<'_, str> {
        if !ON.get() || !text.chars().any(han) || text.chars().count() > 40 {
            return text.into();
        }
        let parts: Vec<String> = text.chars().map(|c| han(c).then(|| syllable(c)).flatten().unwrap_or_else(|| c.to_string())).collect();
        let initials: String = parts.iter().filter_map(|p| p.chars().next()).collect();
        (initials + &parts.concat()).into()
    }
}

#[cfg(all(test, windows))]
mod pinyin_tests {
    use super::*;

    #[test]
    fn chinese_is_found_by_its_pinyin() {
        let name = "\u{5FAE}\u{8F6F}\u{7EFF}";
        assert_eq!(score("wrl", name), 0);
        set_pinyin(true);
        assert!(score("wrl", name) > 0 && score("weiruan", name) > 0 && score("ruanlv", name) > 0);
        assert_eq!(score("zzz", name), 0);
        set_pinyin(false);
    }
}
