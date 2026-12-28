//! ZoomIt's DemoType: types a script, from the clipboard if it starts with `[start]` and otherwise from a file,
//! into the program in front, on its own or a few characters per key pressed. The script and its position are
//! pure; what reaches the programs goes through `Keyboard`, which the tests replace.

/// Largest script, in bytes of its file or of the clipboard.
pub const MAX_INPUT: usize = 1 << 20;
/// Longest control word in brackets: `[pause:000]`.
const MAX_CONTROL: usize = 11;
const START: &str = "[start]";

/// What the script does to the program in front. The keys are virtual codes.
pub trait Keyboard {
    fn text(&mut self, c: char);
    /// Presses and releases a key while others are held.
    fn key(&mut self, vk: u16, held: &[u16]);
    /// Through the clipboard, so editors do not indent or close brackets on their own.
    fn paste(&mut self, text: &str);
    /// Copies what is selected; None if nothing was.
    fn copy(&mut self) -> Option<String>;
    /// Waits, and says whether to go on.
    fn wait(&mut self, ms: u32) -> bool;
}

pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const RETURN: u16 = 0x0D;
    pub const SPACE: u16 = 0x20;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const LSHIFT: u16 = 0xA0;
}

#[derive(Default)]
pub struct Script {
    text: Vec<char>,
    pub index: usize,
    /// An `[end]` was reached: the run is over.
    pub ended: bool,
    /// Where each part already typed ended, to step back.
    ends: Vec<usize>,
    /// The last character typed.
    last: char,
    /// Indentation of the line where typing began, added after each new line.
    indent: String,
}

fn starts(text: &[char], at: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(i, c)| text.get(at + i) == Some(&c))
}

/// Drops what cannot be typed, and the new lines that only separate the control words from the text.
pub fn clean(text: &str) -> Vec<char> {
    let mut t: String = text.chars().filter(|&c| matches!(c, '\n' | '\t') || !c.is_control()).collect();
    if t.starts_with('\n') {
        t.remove(0);
    }
    for (word, left, right) in [("[end]", true, true), ("[paste]", false, true), ("[/paste]", true, false)] {
        let mut from = 0;
        while let Some(found) = t[from..].find(word) {
            let mut at = from + found;
            if left && t[..at].ends_with('\n') {
                t.remove(at - 1);
                at -= 1;
            }
            if right && t[at + word.len()..].starts_with('\n') {
                t.remove(at + word.len());
            }
            from = at + word.len();
        }
    }
    if let Some(at) = t.rfind("[end]")
        && t[at + 5..].chars().all(char::is_whitespace)
    {
        t.truncate(at + 5);
    }
    t.chars().collect()
}

/// The text of a script file: UTF-8, with or without mark, or UTF-16 of either order.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], order: fn([u8; 2]) -> u16| String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| order(*c)).collect::<Vec<_>>());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The script in the clipboard, if that is what it holds.
pub fn from_clipboard(text: &str) -> Option<&str> {
    text.strip_prefix(START).filter(|_| text.len() <= MAX_INPUT)
}

impl Script {
    pub fn new(text: &str) -> Self {
        Self { text: clean(text), ..Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Before a run.
    pub fn begin(&mut self) {
        if self.index == 0 {
            self.ends.clear();
        }
        self.ended = false;
        self.last = '\0';
    }

    /// Looks at the line under the cursor to know its indentation, by selecting back to its start and copying.
    /// Editors only show the indentation of a new line once something is typed in it (`probe`).
    pub fn read_indent(&mut self, k: &mut impl Keyboard, probe: bool) {
        self.indent.clear();
        if probe {
            k.key(vk::SPACE, &[]);
            k.key(vk::BACK, &[]);
        }
        let (mut line, mut selected) = (String::new(), false);
        for _ in 0..100 {
            k.key(vk::LEFT, &[vk::LSHIFT]);
            let Some(now) = k.copy() else { break };
            selected = true;
            let done = now.starts_with(['\n', '\r']) || now.chars().count() == line.chars().count();
            line = now;
            if done {
                break;
            }
        }
        if selected {
            k.key(vk::RIGHT, &[]);
        }
        self.indent = line.chars().skip_while(|c| matches!(c, '\n' | '\r')).take_while(|c| matches!(c, ' ' | '\t')).collect();
    }

    /// A control word at the position. False if what is there is just text.
    fn control(&mut self, k: &mut impl Keyboard, by_hand: bool) -> bool {
        let Some(close) = self.text[self.index..].iter().take(MAX_CONTROL).position(|&c| c == ']') else { return false };
        let after = self.index + close + 1;
        let word: String = self.text[self.index..after].iter().collect();
        let key = match word.as_str() {
            "[end]" => {
                self.ended = true;
                self.index = after;
                self.ends.push(after);
                return true;
            }
            "[paste]" => {
                let Some(length) = (after..self.text.len()).find(|&i| starts(&self.text, i, "[/paste]")) else { return false };
                k.paste(&self.text[after..length].iter().collect::<String>());
                self.index = length + "[/paste]".len();
                return true;
            }
            "[enter]" => vk::RETURN,
            "[up]" => vk::UP,
            "[down]" => vk::DOWN,
            "[left]" => vk::LEFT,
            "[right]" => vk::RIGHT,
            _ => {
                let Some(seconds) = word.strip_prefix("[pause:").and_then(|s| s.strip_suffix(']')).and_then(|s| s.parse::<u32>().ok()).filter(|&s| s > 0) else { return false };
                self.index = after;
                // By hand, the presenter sets the pace.
                if !by_hand {
                    k.wait(seconds * 1000);
                }
                return true;
            }
        };
        k.key(key, &[]);
        self.index = after;
        true
    }

    /// Types the next character or does the next control word. False once there is nothing left.
    pub fn step(&mut self, k: &mut impl Keyboard, by_hand: bool) -> bool {
        if self.ended || self.index >= self.text.len() {
            return false;
        }
        let c = self.text[self.index];
        if !(c == '[' && self.control(k, by_hand)) {
            let indented = self.last == '\n' && matches!(c, ' ' | '\t');
            // What makes smart editors indent, complete or close.
            let trigger = matches!(c, '\n' | '\t' | '{' | '[' | '(') || indented || (c == '*' && self.last == '/');
            self.index += 1;
            self.last = c;
            if !trigger {
                k.text(c);
            } else {
                let mut chunk = String::from(c);
                if c == '\n' {
                    chunk += &self.indent;
                }
                if indented {
                    // Editors swallow pasted indentation on its own: it goes with the first character after it.
                    while let Some(&next) = self.text.get(self.index) {
                        // A bracket may begin a control word, which the next step looks at.
                        if next == '[' {
                            break;
                        }
                        chunk.push(next);
                        self.index += 1;
                        self.last = next;
                        if next != ' ' && next != '\t' {
                            break;
                        }
                    }
                }
                k.paste(&chunk);
            }
        }
        if self.index >= self.text.len() {
            if !self.ended {
                self.ends.push(0);
            }
            self.ended = true;
            self.index = 0;
        }
        !self.ended
    }

    /// After a run cut short: the next one begins after the next `[end]`.
    pub fn skip_part(&mut self) {
        if self.ended || self.index == 0 {
            return;
        }
        self.index = match (self.index..self.text.len()).find(|&i| starts(&self.text, i, "[end]")) {
            Some(end) => {
                let next = end + 5;
                self.ends.push(next);
                if next >= self.text.len() { 0 } else { next }
            }
            None => 0,
        };
    }

    /// The other hotkey: back to where the part before began.
    pub fn back(&mut self) {
        if self.ends.last().is_some_and(|&end| self.index <= end) {
            self.ends.pop();
        }
        self.index = self.ends.last().copied().unwrap_or(0);
    }
}

/// Milliseconds between characters typed on its own: the speed of the slider (10 to 100, bigger is faster),
/// give or take all of it, `random` choosing where.
pub fn delay(slider: u32, random: u32) -> u32 {
    let speed = 110 - slider.clamp(10, 100);
    1 + random % (2 * speed)
}

/// Characters per key pressed when the presenter drives.
pub fn per_key(slider: u32) -> u32 {
    (slider / 30 + 1).clamp(1, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        done: Vec<String>,
        /// What each copy finds, in order.
        selections: Vec<&'static str>,
        waited: u32,
    }
    impl Keyboard for Fake {
        fn text(&mut self, c: char) {
            self.done.push(c.to_string());
        }
        fn key(&mut self, vk: u16, held: &[u16]) {
            self.done.push(format!("<{vk:X}{}>", if held.is_empty() { "" } else { "+" }));
        }
        fn paste(&mut self, text: &str) {
            self.done.push(format!("paste({text:?})"));
        }
        fn copy(&mut self) -> Option<String> {
            (!self.selections.is_empty()).then(|| self.selections.remove(0).to_string())
        }
        fn wait(&mut self, ms: u32) -> bool {
            self.waited += ms;
            true
        }
    }
    fn run(script: &mut Script, k: &mut Fake) -> String {
        script.begin();
        while script.step(k, false) {}
        std::mem::take(&mut k.done).join("")
    }

    #[test]
    fn reads_files_of_every_encoding() {
        assert_eq!(decode("añ".as_bytes()), "añ");
        assert_eq!(decode(b"\xEF\xBB\xBFa"), "a");
        assert_eq!(decode(b"\xFF\xFEa\0\xF1\0"), "añ");
        assert_eq!(decode(b"\xFE\xFF\0a\0\xF1"), "añ");
        assert_eq!(from_clipboard("[start]x"), Some("x"));
        assert_eq!(from_clipboard("x[start]"), None);
    }

    #[test]
    fn cleans_the_text() {
        let t: String = clean("\r\none\r\n[end]\r\ntwo [paste]\r\np\r\n[/paste]\r\n[end]\r\n\r\n  ").iter().collect();
        assert_eq!(t, "one[end]two [paste]p[/paste][end]");
    }

    #[test]
    fn types_the_parts_and_steps_back() {
        let mut s = Script::new("ab[enter][pause:2][nope]\n[end]\ncd[paste]x(y)[/paste]\n[end]\nef");
        let mut k = Fake::default();
        // The bracket of a word that means nothing is pasted like any bracket.
        assert_eq!(run(&mut s, &mut k), r#"ab<D>paste("[")nope]"#);
        assert_eq!(k.waited, 2000);
        assert!(s.ended);
        assert_eq!(run(&mut s, &mut k), r#"cdpaste("x(y)")"#);
        assert_eq!(run(&mut s, &mut k), "ef");
        assert_eq!(s.index, 0, "from the start again");
        assert_eq!(run(&mut s, &mut k), r#"ab<D>paste("[")nope]"#);
        s.back();
        assert_eq!(s.index, 0);
    }

    #[test]
    fn a_run_cut_short_goes_to_the_next_part() {
        let mut s = Script::new("abc[end]de[end]f");
        let mut k = Fake::default();
        s.begin();
        s.step(&mut k, false);
        s.skip_part();
        k.done.clear();
        assert_eq!(run(&mut s, &mut k), "de");
        s.back();
        assert_eq!(run(&mut s, &mut k), "de");
    }

    #[test]
    fn editors_get_new_lines_and_indentation_pasted() {
        let mut s = Script::new("if (a) {\n\tb\t[up]\n  [down]}");
        let mut k = Fake { selections: vec!["x", "  x", "\n  x"], ..Default::default() };
        s.read_indent(&mut k, true);
        assert_eq!(std::mem::take(&mut k.done).join(""), "<20><8><25+><25+><25+><27>");
        assert_eq!(run(&mut s, &mut k), r#"if paste("(")a) paste("{")paste("\n  ")paste("\tb")paste("\t")<26>paste("\n  ")paste("  ")<28>}"#);
        // Nothing to select: nothing to undo.
        let mut k = Fake::default();
        s.read_indent(&mut k, false);
        assert_eq!(k.done, ["<25+>"]);
    }

    #[test]
    fn paces() {
        assert_eq!((delay(100, 0), delay(100, 19), delay(10, 199)), (1, 20, 200));
        assert_eq!((per_key(10), per_key(55), per_key(100)), (1, 2, 3));
    }
}
