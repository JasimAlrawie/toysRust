//! Small backtracking regular expressions over UTF-16, with the two dialects PowerRename offers:
//! the MSVC `std::wregex` ECMAScript one (default) and Boost's Perl one ("Use Boost library").
//! Written by hand because the crates differ in what users notice (see the module tests):
//! `\w` with non-ASCII letters, POSIX classes, replacement syntax and where empty matches happen.
//! File names have no line breaks, so `^` and `$` are simply the ends of the text.
use windows::Win32::Globalization::{CT_CTYPE1, GetStringTypeW, LCMAP_LOWERCASE, LCMAP_UPPERCASE, LCMapStringEx};
use windows::core::PCWSTR;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dialect { #[default] Std, Boost }

/// Why there is no match result: the pattern needed too much backtracking (`error_complexity`).
#[derive(Debug, PartialEq)]
pub struct TooComplex;

const MAX_STEPS: usize = 10_000_000; // as MSVC's _Max_complexity_count
const UNSET: usize = usize::MAX;

const UPPER: u16 = 1; const LOWER: u16 = 2; const DIGIT: u16 = 4; const SPACE: u16 = 8;
const PUNCT: u16 = 0x10; const CNTRL: u16 = 0x20; const BLANK: u16 = 0x40; const XDIGIT: u16 = 0x80; const ALPHA: u16 = 0x100;
const ALNUM: u16 = ALPHA | DIGIT;
const UNDERSCORE: u16 = 0x8000; // not a C1_* bit: marks the `\w` class

/// C1_* bits of a UTF-16 unit, as `iswalpha` and friends use.
pub fn ctype(c: u16) -> u16 {
    let mut t = 0;
    unsafe { let _ = GetStringTypeW(CT_CTYPE1, &[c], &mut t); }
    t
}
pub fn is_space(c: u16) -> bool { ctype(c) & SPACE != 0 }
pub fn is_punct(c: u16) -> bool { ctype(c) & PUNCT != 0 }

fn map_case(c: u16, flag: u32) -> u16 {
    let mut out = [0u16];
    let n = unsafe { LCMapStringEx(PCWSTR::null(), flag, &[c], Some(&mut out), None, None, Default::default()) };
    if n == 1 { out[0] } else { c }
}
/// `towlower` and `towupper`: one unit to one unit.
pub fn lower(c: u16) -> u16 { if c < 128 { (c as u8).to_ascii_lowercase() as u16 } else { map_case(c, LCMAP_LOWERCASE) } }
pub fn upper(c: u16) -> u16 { if c < 128 { (c as u8).to_ascii_uppercase() as u16 } else { map_case(c, LCMAP_UPPERCASE) } }

fn in_class(c: u16, mask: u16) -> bool { ctype(c) & mask & !UNDERSCORE != 0 || mask & UNDERSCORE != 0 && c == b'_' as u16 }

#[derive(Debug, Clone)]
enum Item { Range(u16, u16), Class(u16, bool) }

#[derive(Debug, Clone)]
struct Set { negated: bool, fold: bool, items: Vec<Item> }

impl Set {
    fn has(&self, c: u16) -> bool {
        let (lo, up) = if self.fold { (lower(c), upper(c)) } else { (c, c) };
        self.negated != self.items.iter().any(|i| match *i {
            Item::Range(a, b) => (a..=b).contains(&c) || (a..=b).contains(&lo) || (a..=b).contains(&up),
            Item::Class(mask, not) => {
                // Without case, "upper" and "lower" both mean any cased letter
                let mask = if self.fold && mask & (UPPER | LOWER) != 0 { mask | UPPER | LOWER } else { mask };
                in_class(c, mask) != not
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum At { Start, End, Word, NotWord, WordStart, WordEnd }

#[derive(Debug, Clone, Copy, PartialEq)]
enum Look { Ahead, Behind(usize), Atomic }

#[derive(Debug, Clone)]
enum Node {
    Char(u16, bool),
    Any,
    Set(Set),
    At(At),
    Back(usize, bool),
    Group(Box<Node>, usize),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat { body: Box<Node>, min: u32, max: u32, greedy: bool, groups: (usize, usize) },
    Look(Box<Node>, Look, bool),
}

impl Node {
    /// Length of every match, when there is only one possible (what a lookbehind needs).
    fn width(&self) -> Option<usize> {
        match self {
            Node::Char(..) | Node::Any | Node::Set(_) => Some(1),
            Node::At(_) | Node::Look(..) => Some(0),
            Node::Back(..) => None,
            Node::Group(n, _) => n.width(),
            Node::Cat(v) => v.iter().map(Node::width).sum(),
            Node::Alt(v) => { let first = v[0].width()?; v.iter().all(|n| n.width() == Some(first)).then_some(first) }
            Node::Repeat { body, min, max, .. } => (min == max).then_some(body.width()? * *min as usize),
        }
    }
}

#[derive(Debug)]
enum Op {
    Char(u16, bool),
    Any,
    Set(Set),
    At(At),
    Back(usize, bool),
    Save(usize),
    Jump(usize),
    /// Try the next op, then this one
    Split(usize),
    RepeatInit(usize),
    /// `slot` holds the finished iterations, `slot + 1` where the last one started
    Repeat { slot: usize, min: u32, max: u32, greedy: bool, exit: usize },
    RepeatEnter { slot: usize, groups: (usize, usize) },
    Look { kind: Look, negated: bool, next: usize },
    Match,
}

#[derive(Debug)]
pub struct Regex { ops: Vec<Op>, groups: usize, slots: usize, names: Vec<(Vec<u16>, usize)>, dialect: Dialect }

struct Parser<'a> { p: &'a [u16], i: usize, boost: bool, fold: bool, extended: bool, opened: usize, closed: Vec<usize>, max_back: usize, names: Vec<(Vec<u16>, usize)> }

const fn u(c: char) -> u16 { c as u16 }
fn digit(c: u16, radix: u32) -> Option<u32> { char::from_u32(c as u32)?.to_digit(radix) }

impl Parser<'_> {
    fn peek(&self) -> Option<u16> { self.p.get(self.i).copied() }
    fn at(&self, s: &str) -> bool { self.p[self.i..].iter().copied().take(s.len()).eq(s.bytes().map(u16::from)) }
    fn eat(&mut self, s: &str) -> bool { let ok = self.at(s); if ok { self.i += s.len() } ok }
    fn next(&mut self) -> Option<u16> { let c = self.peek()?; self.i += 1; Some(c) }

    fn number(&mut self, radix: u32, max_digits: usize) -> Option<u32> {
        let (start, mut n) = (self.i, 0u32);
        while self.i - start < max_digits && let Some(d) = self.peek().and_then(|c| digit(c, radix)) { n = n.checked_mul(radix)?.checked_add(d)?; self.i += 1; }
        (self.i > start).then_some(n)
    }

    fn alternatives(&mut self) -> Option<Node> {
        let mut all = vec![self.sequence()?];
        while self.eat("|") { all.push(self.sequence()?); }
        Some(if all.len() == 1 { all.pop()? } else { Node::Alt(all) })
    }

    fn sequence(&mut self) -> Option<Node> {
        let mut seq = vec![];
        loop {
            if self.extended {
                while let Some(c) = self.peek() && (is_space(c) || c == u('#')) {
                    if c == u('#') { self.i = self.p.len() } else { self.i += 1 }
                }
            }
            if self.boost && self.eat("(?#") { while self.next()? != u(')') {} continue; }
            let Some(c) = self.peek() else { break };
            if c == u('|') || c == u(')') { break; }
            if self.boost && self.eat("\\Q") {
                while self.i < self.p.len() && !self.eat("\\E") { let c = self.next()?; seq.push(Node::Char(self.folded(c), self.fold)); }
                continue;
            }
            let opened = self.opened;
            let atom = self.atom()?;
            let repeatable = !matches!(atom, Node::At(_) | Node::Look(_, Look::Ahead | Look::Behind(_), _));
            seq.push(self.quantified(atom, repeatable, opened)?);
        }
        Some(Node::Cat(seq))
    }

    fn quantified(&mut self, mut atom: Node, repeatable: bool, opened: usize) -> Option<Node> {
        let start = self.i;
        let (min, max) = match self.peek() {
            Some(c) if c == u('*') => (0, u32::MAX),
            Some(c) if c == u('+') => (1, u32::MAX),
            Some(c) if c == u('?') => (0, 1),
            Some(c) if c == u('{') => {
                self.i += 1;
                let range = self.bounds();
                match range {
                    Some((min, max)) if min <= max => { self.i -= 1; (min, max) }
                    // Boost takes a brace that is not a repeat as text
                    None if self.boost => { self.i = start; return Some(atom); }
                    _ => return None,
                }
            }
            _ => return Some(atom),
        };
        self.i += 1;
        if !repeatable { return None; }
        let greedy = !self.eat("?");
        let possessive = self.boost && greedy && self.eat("+");
        atom = Node::Repeat { body: Box::new(atom), min, max, greedy, groups: (opened + 1, self.opened + 1) };
        Some(if possessive { Node::Look(Box::new(atom), Look::Atomic, false) } else { atom })
    }

    /// The inside of `{n}`, `{n,}` or `{n,m}`, up to and including the brace.
    fn bounds(&mut self) -> Option<(u32, u32)> {
        let min = self.number(10, 9)?;
        let max = if !self.eat(",") { min } else if self.at("}") { u32::MAX } else { self.number(10, 9)? };
        self.eat("}").then_some((min, max))
    }

    fn folded(&self, c: u16) -> u16 { if self.fold { lower(c) } else { c } }

    fn atom(&mut self) -> Option<Node> {
        let c = self.next()?;
        Some(match char::from_u32(c as u32).unwrap_or('\u{fffd}') {
            '.' => Node::Any,
            '^' => Node::At(At::Start),
            '$' => Node::At(At::End),
            '(' => return self.group(),
            '[' => Node::Set(self.set()?),
            '\\' => return self.escape(),
            '*' | '+' | '?' => return None,
            '{' if !self.boost => return None,
            _ => Node::Char(self.folded(c), self.fold),
        })
    }

    fn group(&mut self) -> Option<Node> {
        let outer = (self.fold, self.extended);
        let look = if self.eat("?:") { None }
            else if self.eat("?=") { Some((Look::Ahead, false)) }
            else if self.eat("?!") { Some((Look::Ahead, true)) }
            else if self.boost && self.eat("?<=") { Some((Look::Behind(0), false)) }
            else if self.boost && self.eat("?<!") { Some((Look::Behind(0), true)) }
            else if self.boost && self.eat("?>") { Some((Look::Atomic, false)) }
            else if self.boost && (self.at("?<") || self.at("?'") || self.at("?P<")) {
                while !matches!(self.next()?, c if c == u('<') || c == u('\'')) {}
                let name = self.name()?;
                self.names.push((name, self.opened + 1));
                return self.capture();
            } else if self.boost && self.eat("?") {
                let mut on = true;
                loop {
                    match char::from_u32(self.next()? as u32)? {
                        '-' => on = false,
                        'i' => self.fold = on,
                        'x' => self.extended = on,
                        's' | 'm' => {} // about line breaks
                        ')' => return Some(Node::Cat(vec![])), // until the enclosing group ends
                        ':' => break,
                        _ => return None,
                    }
                }
                None
            } else { return self.capture(); };
        let body = Box::new(self.alternatives()?);
        (self.fold, self.extended) = outer;
        if !self.eat(")") { return None; }
        Some(match look {
            None => Node::Cat(vec![*body]),
            Some((Look::Behind(_), negated)) => { let width = body.width()?; Node::Look(body, Look::Behind(width), negated) }
            Some((kind, negated)) => Node::Look(body, kind, negated),
        })
    }

    fn capture(&mut self) -> Option<Node> {
        self.opened += 1;
        let (group, outer) = (self.opened, (self.fold, self.extended));
        let body = self.alternatives()?;
        (self.fold, self.extended) = outer;
        self.closed.push(group);
        self.eat(")").then_some(Node::Group(Box::new(body), group))
    }

    /// A group name up to its closing delimiter.
    fn name(&mut self) -> Option<Vec<u16>> {
        let start = self.i;
        while let Some(c) = self.next() {
            if !in_class(c, ALNUM | UNDERSCORE) { return (self.i - 1 > start).then(|| self.p[start..self.i - 1].to_vec()); }
        }
        None
    }

    fn back_reference(&mut self, n: usize) -> Option<Node> {
        if n == 0 || !self.boost && !self.closed.contains(&n) { return None; }
        self.max_back = self.max_back.max(n);
        Some(Node::Back(n, self.fold))
    }

    fn escape(&mut self) -> Option<Node> {
        let c = char::from_u32(self.peek()? as u32)?;
        if c.is_ascii_digit() && c != '0' { let n = self.number(10, 9)? as usize; return self.back_reference(n); }
        let at = match c {
            'b' => Some(At::Word),
            'B' => Some(At::NotWord),
            'A' | '`' if self.boost => Some(At::Start),
            'z' | 'Z' | '\'' if self.boost => Some(At::End),
            '<' if self.boost => Some(At::WordStart),
            '>' if self.boost => Some(At::WordEnd),
            _ => None,
        };
        if let Some(at) = at { self.i += 1; return Some(Node::At(at)); }
        if self.boost && (self.eat("k<") || self.eat("k'") || self.eat("k{") || self.eat("g{") || c == 'g' && self.eat("g")) {
            if let Some(n) = self.number(10, 9) { self.eat("}"); self.eat(">"); return self.back_reference(n as usize); }
            let name = self.name()?;
            let n = self.names.iter().find(|n| n.0 == name)?.1;
            return self.back_reference(n);
        }
        if let Some((mask, not)) = self.class_escape() { return Some(Node::Set(Set { negated: not, fold: false, items: vec![Item::Class(mask, false)] })); }
        let c = self.char_escape()?;
        Some(Node::Char(self.folded(c), self.fold))
    }

    fn class_escape(&mut self) -> Option<(u16, bool)> {
        let c = char::from_u32(self.peek()? as u32)?;
        let mask = match c.to_ascii_lowercase() {
            'd' => DIGIT,
            's' => SPACE,
            'w' => ALNUM | UNDERSCORE,
            'h' if self.boost => BLANK,
            'l' if self.boost => LOWER,
            'u' if self.boost => UPPER,
            _ => return None,
        };
        self.i += 1;
        Some((mask, c.is_ascii_uppercase()))
    }

    fn char_escape(&mut self) -> Option<u16> {
        let c = self.next()?;
        Some(match char::from_u32(c as u32).unwrap_or('\u{fffd}') {
            'f' => 0xC, 'n' => 0xA, 'r' => 0xD, 't' => 0x9, 'v' => 0xB,
            'a' if self.boost => 0x7,
            'e' if self.boost => 0x1B,
            'c' => { let c = self.next()?; if !in_class(c, ALPHA) && !self.boost { return None; } c % 32 }
            'x' if self.boost && self.eat("{") => { let n = self.number(16, 4)?; if !self.eat("}") { return None; } n as u16 }
            'x' => { let start = self.i; let n = self.number(16, 2)?; if !self.boost && self.i - start != 2 { return None; } n as u16 }
            'u' if !self.boost => { let start = self.i; let n = self.number(16, 4)?; if self.i - start != 4 { return None; } n as u16 }
            '0' => if self.boost { self.number(8, 3).unwrap_or(0) as u16 } else { 0 },
            _ if in_class(c, ALNUM) => return None,
            _ => c,
        })
    }

    /// The rest of a bracket expression, after `[`.
    fn set(&mut self) -> Option<Set> {
        let mut set = Set { negated: self.eat("^"), fold: self.fold, items: vec![] };
        let first = self.i;
        loop {
            if self.at("]") && !(self.boost && self.i == first) { self.i += 1; return Some(set); }
            let Some(lo) = self.set_item(&mut set.items)? else { continue };
            if self.at("-") && self.p.get(self.i + 1).is_some_and(|&c| c != u(']')) {
                self.i += 1;
                let hi = self.set_item(&mut set.items)??;
                if lo > hi { return None; }
                set.items.push(Item::Range(lo, hi));
            } else { set.items.push(Item::Range(lo, lo)); }
        }
    }

    /// One character, or `Some(None)` after adding a whole class.
    fn set_item(&mut self, items: &mut Vec<Item>) -> Option<Option<u16>> {
        if self.eat("[:") {
            let start = self.i;
            while !self.at(":]") { self.next()?; }
            let mut name = String::from_utf16_lossy(&self.p[start..self.i]);
            self.i += 2;
            let not = self.boost && name.starts_with('^');
            if not { name.remove(0); }
            let mask = match &*name {
                "alnum" => ALNUM, "alpha" => ALPHA, "blank" => BLANK, "cntrl" => CNTRL, "digit" | "d" => DIGIT, "graph" => ALNUM | PUNCT, "lower" => LOWER,
                "print" => ALNUM | PUNCT | BLANK, "punct" => PUNCT, "space" | "s" => SPACE, "upper" => UPPER, "xdigit" => XDIGIT, "w" => ALNUM | UNDERSCORE,
                _ => return None,
            };
            items.push(Item::Class(mask, not));
            return Some(None);
        }
        for (open, close) in [("[.", ".]"), ("[=", "=]")] {
            if self.eat(open) { let c = self.next()?; return self.eat(close).then_some(Some(c)); }
        }
        let c = self.next()?;
        if c != u('\\') { return Some(Some(c)); }
        if self.eat("b") { return Some(Some(8)); }
        if let Some((mask, not)) = self.class_escape() { items.push(Item::Class(mask, not)); return Some(None); }
        self.char_escape().map(Some)
    }
}

impl Regex {
    /// `None` when the expression is not valid in that dialect.
    pub fn new(pattern: &[u16], dialect: Dialect, ignore_case: bool) -> Option<Regex> {
        let mut p = Parser { p: pattern, i: 0, boost: dialect == Dialect::Boost, fold: ignore_case, extended: false, opened: 0, closed: vec![], max_back: 0, names: vec![] };
        let root = p.alternatives()?;
        if p.i < pattern.len() || p.max_back > p.opened { return None; }
        let groups = p.opened + 1;
        let mut re = Regex { ops: vec![], groups, slots: groups * 2, names: p.names, dialect };
        re.compile(root);
        re.ops.push(Op::Match);
        Some(re)
    }

    fn compile(&mut self, node: Node) {
        match node {
            Node::Char(c, fold) => self.ops.push(Op::Char(c, fold)),
            Node::Any => self.ops.push(Op::Any),
            Node::Set(s) => self.ops.push(Op::Set(s)),
            Node::At(a) => self.ops.push(Op::At(a)),
            Node::Back(n, fold) => self.ops.push(Op::Back(n, fold)),
            Node::Group(n, g) => { self.ops.push(Op::Save(g * 2)); self.compile(*n); self.ops.push(Op::Save(g * 2 + 1)); }
            Node::Cat(v) => for n in v { self.compile(n) },
            Node::Alt(v) => {
                let (last, mut jumps) = (v.len() - 1, vec![]);
                for (i, n) in v.into_iter().enumerate() {
                    if i == last { self.compile(n); break; }
                    let split = self.ops.len();
                    self.ops.push(Op::Match);
                    self.compile(n);
                    jumps.push(self.ops.len());
                    self.ops.push(Op::Match);
                    self.ops[split] = Op::Split(self.ops.len());
                }
                for j in jumps { self.ops[j] = Op::Jump(self.ops.len()); }
            }
            Node::Repeat { body, min, max, greedy, groups } => {
                let slot = self.slots;
                self.slots += 2;
                self.ops.push(Op::RepeatInit(slot));
                let head = self.ops.len();
                self.ops.push(Op::Match);
                self.ops.push(Op::RepeatEnter { slot, groups });
                self.compile(*body);
                self.ops.push(Op::Jump(head));
                self.ops[head] = Op::Repeat { slot, min, max, greedy, exit: self.ops.len() };
            }
            Node::Look(n, kind, negated) => {
                let at = self.ops.len();
                self.ops.push(Op::Match);
                self.compile(*n);
                self.ops.push(Op::Match);
                self.ops[at] = Op::Look { kind, negated, next: self.ops.len() };
            }
        }
    }

    /// First match starting at `from` or later; `not_empty` forbids an empty one right at `from`.
    fn find_from(&self, text: &[u16], from: usize, not_empty: bool) -> Result<Option<Vec<usize>>, TooComplex> {
        let mut m = Matcher { re: self, text, slots: vec![UNSET; self.slots], undo: vec![], steps: 0, not_empty_at: if not_empty { from } else { UNSET } };
        for start in from..=text.len() {
            m.slots.fill(UNSET);
            m.undo.clear();
            if let Some(end) = m.run(0, start, true)? {
                m.slots.truncate(self.groups * 2);
                (m.slots[0], m.slots[1]) = (start, end);
                return Ok(Some(m.slots));
            }
        }
        Ok(None)
    }

    pub fn is_match(&self, text: &[u16]) -> Result<bool, TooComplex> { Ok(self.find_from(text, 0, false)?.is_some()) }

    /// `regex_replace` of either library.
    pub fn replace(&self, text: &[u16], format: &[u16], first_only: bool) -> Result<Vec<u16>, TooComplex> {
        let (mut out, mut pos, mut not_empty) = (vec![], 0, false);
        while let Some(m) = self.find_from(text, pos, not_empty)? {
            out.extend_from_slice(&text[pos..m[0]]);
            match self.dialect { Dialect::Std => format_std(&mut out, format, text, &m, pos), Dialect::Boost => self.format_boost(&mut out, format, text, &m, pos) }
            pos = m[1];
            not_empty = m[0] == m[1];
            // MSVC does not look for the empty match at the end: `.*` replaces once, with Boost twice
            if first_only || self.dialect == Dialect::Std && pos == text.len() { break; }
        }
        out.extend_from_slice(&text[pos..]);
        Ok(out)
    }

    /// `last` is where the previous match ended: what `$`` starts from.
    fn format_boost(&self, out: &mut Vec<u16>, f: &[u16], text: &[u16], m: &[usize], last: usize) {
        // \l \u change the next character; \L \U the rest until \E
        let (mut once, mut all): (Option<u16>, Option<u16>) = (None, None);
        let mut put = |s: &[u16], once: &mut Option<u16>, all: Option<u16>| for &c in s {
            out.push(match once.take().or(all) { Some(k) if k == u('l') || k == u('L') => lower(c), Some(_) => upper(c), None => c });
        };
        let number = |i: usize| { let n = f[i..].iter().take_while(|&&c| digit(c, 10).is_some()).count(); (n, f[i..i + n].iter().fold(0usize, |v, &c| v.saturating_mul(10).saturating_add(c as usize - 48))) };
        let mut i = 0;
        while i < f.len() {
            let (c, next) = (f[i], f.get(i + 1).and_then(|&c| char::from_u32(c as u32)).unwrap_or('\0'));
            i += 2;
            if c == u('$') {
                match next {
                    '$' => put(&[c], &mut once, all),
                    '&' => put(group(text, m, 0), &mut once, all),
                    '`' => put(&text[last..m[0]], &mut once, all),
                    '\'' => put(&text[m[1]..], &mut once, all),
                    '+' if f.get(i) != Some(&u('{')) => put((1..m.len() / 2).rev().find(|&g| m[g * 2 + 1] != UNSET).map_or(&[], |g| group(text, m, g)), &mut once, all),
                    '0'..='9' => { let (n, g) = number(i - 1); i += n - 1; put(group(text, m, g), &mut once, all) }
                    '{' | '+' => {
                        let start = if next == '+' { i + 1 } else { i };
                        let end = f[start..].iter().position(|&c| c == u('}')).map(|n| start + n);
                        let found = end.and_then(|end| {
                            let (n, g) = number(start);
                            if n > 0 && start + n == end { return Some(g); }
                            Some(self.names.iter().find(|n| n.0 == f[start..end])?.1)
                        });
                        if let (Some(g), Some(end)) = (found, end) { put(group(text, m, g), &mut once, all); i = end + 1; }
                        else { put(&[c], &mut once, all); i -= 1; }
                    }
                    _ => { put(&[c], &mut once, all); i -= 1; }
                }
            } else if c == u('\\') && next != '\0' {
                match next {
                    'l' | 'u' => once = Some(next as u16),
                    'L' | 'U' => all = Some(next as u16),
                    'E' => all = None,
                    '1'..='9' => put(group(text, m, next as usize - 48), &mut once, all),
                    _ => {
                        let mut p = Parser { p: f, i: i - 1, boost: true, fold: false, extended: false, opened: 0, closed: vec![], max_back: 0, names: vec![] };
                        let (c, end) = p.char_escape().map_or((next as u16, i), |c| (c, p.i));
                        i = end;
                        put(&[c], &mut once, all);
                    }
                }
            } else { put(&[c], &mut once, all); i -= 1; }
        }
    }
}

fn group<'a>(text: &'a [u16], m: &[usize], g: usize) -> &'a [u16] {
    match m.get(g.saturating_mul(2)..).and_then(|m| m.get(..2)) { Some(&[a, b]) if a != UNSET && b != UNSET => &text[a..b], _ => &[] }
}

/// ECMAScript format: `$n` and `$nn` are groups (empty if there are not so many), `$0` is text.
fn format_std(out: &mut Vec<u16>, f: &[u16], text: &[u16], m: &[usize], last: usize) {
    let mut i = 0;
    while i < f.len() {
        let (c, next) = (f[i], if f[i] == u('$') { f.get(i + 1).copied().unwrap_or(0) } else { 0 });
        i += 2;
        match char::from_u32(next as u32).unwrap_or('\0') {
            '$' => out.push(c),
            '&' => out.extend_from_slice(group(text, m, 0)),
            '`' => out.extend_from_slice(&text[last..m[0]]),
            '\'' => out.extend_from_slice(&text[m[1]..]),
            '0'..='9' => {
                let mut g = next as usize - 48;
                if let Some(d) = f.get(i).and_then(|&c| digit(c, 10)) { g = g * 10 + d as usize; i += 1; }
                if g == 0 { out.extend_from_slice(&[c, next]); } else { out.extend_from_slice(group(text, m, g)); }
            }
            _ => { out.push(c); i -= 1; }
        }
    }
}

enum Undo { Slot(usize, usize), Branch(usize, usize) }

struct Matcher<'a> { re: &'a Regex, text: &'a [u16], slots: Vec<usize>, undo: Vec<Undo>, steps: usize, not_empty_at: usize }

impl Matcher<'_> {
    fn set(&mut self, slot: usize, value: usize) { self.undo.push(Undo::Slot(slot, self.slots[slot])); self.slots[slot] = value; }

    fn is_word(&self, i: usize) -> bool {
        // MSVC's \b only knows ASCII words, unlike its \w
        self.text.get(i).is_some_and(|&c| if self.re.dialect == Dialect::Std { c < 128 && ((c as u8).is_ascii_alphanumeric() || c == u('_')) } else { in_class(c, ALNUM | UNDERSCORE) })
    }

    /// Undoes everything after `base` up to the last untried branch.
    fn backtrack(&mut self, base: usize) -> Option<(usize, usize)> {
        while self.undo.len() > base {
            match self.undo.pop()? { Undo::Slot(s, v) => self.slots[s] = v, Undo::Branch(pc, pos) => return Some((pc, pos)) }
        }
        None
    }

    fn run(&mut self, mut pc: usize, mut pos: usize, top: bool) -> Result<Option<usize>, TooComplex> {
        let (re, base) = (self.re, self.undo.len());
        loop {
            self.steps += 1;
            if self.steps > MAX_STEPS { return Err(TooComplex); }
            let here = self.text.get(pos).copied();
            let ok = match &re.ops[pc] {
                Op::Match if top && pos == self.not_empty_at => false,
                Op::Match => return Ok(Some(pos)),
                &Op::Char(c, fold) => { let ok = here.is_some_and(|h| h == c || fold && lower(h) == c); pos += 1; ok }
                Op::Any => { pos += 1; here.is_some_and(|c| c != 10 && c != 13) }
                Op::Set(s) => { pos += 1; here.is_some_and(|c| s.has(c)) }
                Op::At(at) => {
                    let (before, after) = (pos > 0 && self.is_word(pos - 1), self.is_word(pos));
                    match at { At::Start => pos == 0, At::End => pos == self.text.len(), At::Word => before != after, At::NotWord => before == after, At::WordStart => !before && after, At::WordEnd => before && !after }
                }
                &Op::Back(g, fold) => {
                    let set = self.slots[g * 2] != UNSET && self.slots[g * 2 + 1] != UNSET;
                    let want = group(self.text, &self.slots, g);
                    let ok = self.text[pos..].len() >= want.len() && want.iter().zip(&self.text[pos..]).all(|(&a, &b)| a == b || fold && lower(a) == lower(b));
                    pos += want.len();
                    // A group that did not take part matches the empty text in ECMAScript and nothing in Perl
                    ok && (set || re.dialect == Dialect::Std)
                }
                &Op::Save(s) => { self.set(s, pos); true }
                &Op::Jump(to) => { pc = to; continue; }
                &Op::Split(other) => { self.undo.push(Undo::Branch(other, pos)); true }
                &Op::RepeatInit(slot) => { self.set(slot, 0); self.set(slot + 1, UNSET); true }
                &Op::Repeat { slot, min, max, greedy, exit } => {
                    let done = self.slots[slot];
                    if done >= min as usize && self.slots[slot + 1] == pos { pc = exit; continue; } // no progress: it would repeat for ever
                    else if done < min as usize { true }
                    else if done >= max as usize { pc = exit; continue; }
                    else if greedy { self.undo.push(Undo::Branch(exit, pos)); true }
                    else { self.undo.push(Undo::Branch(pc + 1, pos)); pc = exit; continue; }
                }
                &Op::RepeatEnter { slot, groups } => {
                    self.set(slot, self.slots[slot] + 1);
                    self.set(slot + 1, pos);
                    if re.dialect == Dialect::Std { for s in groups.0 * 2..groups.1 * 2 { self.set(s, UNSET); } }
                    true
                }
                &Op::Look { kind, negated, next } => {
                    let mark = self.undo.len();
                    let start = match kind { Look::Behind(n) => pos.checked_sub(n), _ => Some(pos) };
                    let end = match start { Some(start) => self.run(pc + 1, start, false)?, None => None };
                    if end.is_some() {
                        if negated { while self.backtrack(mark).is_some() {} }
                        else { let kept: Vec<_> = self.undo.drain(mark..).filter(|u| matches!(u, Undo::Slot(..))).collect(); self.undo.extend(kept); }
                    }
                    if kind == Look::Atomic && let Some(end) = end { pos = end; }
                    if end.is_some() != negated { pc = next; continue; }
                    false
                }
            };
            if ok { pc += 1; } else {
                match self.backtrack(base) { Some(state) => (pc, pos) = state, None => return Ok(None) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Dialect::*;

    fn w(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
    fn replace(p: &str, f: &str, text: &str, d: Dialect) -> Option<String> { Some(String::from_utf16_lossy(&Regex::new(&w(p), d, true)?.replace(&w(text), &w(f), false).unwrap())) }
    #[track_caller]
    fn both(p: &str, f: &str, text: &str, std: Option<&str>, boost: Option<&str>) {
        assert_eq!(replace(p, f, text, Std).as_deref(), std, "{p} std");
        assert_eq!(replace(p, f, text, Boost).as_deref(), boost, "{p} boost");
    }

    #[test]
    fn dialects_differ_where_the_libraries_do() {
        both(".*", "Foo", "AAAAAA", Some("Foo"), Some("FooFoo"));
        both("(?<=E12).+", "Foo", "AAE12BBB", None, Some("AAE12Foo"));
        both("(?<n>a)", "${n}${n}", "ab", None, Some("aab"));
        both("(?<n>a)\\k<n>", "$+{n}", "aab", None, Some("ab"));
        both("(a)(b)", "$12", "ab", Some(""), Some(""));
        both("(a)(b)", "$012", "ab", Some("a2"), Some(""));
        both("(a)", "${1}2", "a", Some("${1}2"), Some("a2"));
        both("a{", "x", "a{", None, Some("x"));
        both("a++b", "x", "aaab", None, Some("x"));
        both("(?i:A)", "x", "a", None, Some("x"));
        both("\\Qa.b\\E", "x", "a.b", None, Some("x"));
        both("(\\w+) (\\w+)", "\\u$1 \\U$2\\E!", "ab cd", Some("\\uab \\Ucd\\E!"), Some("Ab CD!"));
        both("[]a]", "x", "]", Some("]"), Some("x"));
        both("(?>a+)b", "x", "aab", None, Some("x"));
        both("(?>a+)ab", "x", "aab", None, Some("aab"));
    }

    #[test]
    fn letters_are_unicode_but_std_word_boundaries_are_ascii() {
        both("^\\w+$", "x", "año_1", Some("x"), Some("x"));
        both("[[:alpha:]]+", "x", "ñu1", Some("x1"), Some("x1"));
        both("Ñ", "x", "ñ", Some("x"), Some("x"));
        both("\\bo", "x", "ño", Some("ñx"), Some("ño"));
        both("[^[:punct:]\\s]+", "x", "a. b", Some("x. x"), Some("x. x"));
    }

    #[test]
    fn rejects_what_the_original_rejects() {
        for p in ["(", "[", "*", ")", "a**", "a{2,1}", "[z-a]", "\\1", "(\\1)", "^*", "\\y", "\\x1", "[[:nope:]]", "a|*", "(?", "\\"] { assert!(Regex::new(&w(p), Std, false).is_none(), "{p}"); }
        for p in ["(", "[", "*", ")", "a{2,1}", "\\1", "(?<=a+)b", "(?<=a|bc)d", "(?"] { assert!(Regex::new(&w(p), Boost, false).is_none(), "{p}"); }
    }

    #[test]
    fn hopeless_backtracking_gives_up() {
        let re = Regex::new(&w("(a|aa)+$"), Std, false).unwrap();
        assert_eq!(re.is_match(&w(&("a".repeat(60) + "b"))), Err(TooComplex));
    }
}
