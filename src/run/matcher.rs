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

/// The score, 0 if it does not match.
pub fn score(query: &str, text: &str) -> i32 {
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
        assert!(search("xyz", "Calculator").is_none());
        assert_eq!(score("cafe", "Café"), score("cafe", "Cafe"));
        // 100*(3+1)*2 / (1 + 2*(3+1)) + 20 (short) + 30 (all contained)
        assert_eq!(score("cmd", "cmd"), 88 + 50);
    }
}
