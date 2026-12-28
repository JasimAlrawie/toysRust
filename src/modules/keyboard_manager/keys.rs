//! Keys and shortcuts as Keyboard Manager stores and sends them.

/// Codes that PowerToys invented: "do nothing" and "either Win key".
pub const DISABLED: u32 = 0x100;
pub const WIN: u32 = 0x104;
pub const CAPS: u32 = 0x14;
pub const NUM_LOCK: u32 = 0x90;
const RETURN: u32 = 0x0D;
const DIVIDE: u32 = 0x6F;
/// Tells the numeric pad's arrows, Enter... from the ones with the same code elsewhere.
pub const NUMPAD: u32 = 1 << 31;

/// `dwExtraInfo` of what we send. The low bit means "do not remap this again".
pub const SINGLE_TAG: usize = 0x11;
pub const SHORTCUT_TAG: usize = 0x101;
/// Only for programs that read the keyboard below the hooks; we swallow it ourselves.
pub const SUPPRESS_TAG: usize = 0x111;

/// Win, Ctrl, Alt, Shift: the code for either side, the left one and the right one.
pub const MODS: [[u32; 3]; 4] = [[WIN, 0x5B, 0x5C], [0x11, 0xA2, 0xA3], [0x12, 0xA4, 0xA5], [0x10, 0xA0, 0xA1]];

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Side {
    #[default]
    None,
    Left,
    Right,
    Both,
}
pub type Mods = [Side; 4];

pub fn modifier(vk: u32) -> Option<(usize, Side)> {
    MODS.iter().enumerate().find_map(|(i, m)| Some((i, [Side::Both, Side::Left, Side::Right][m.iter().position(|&k| k == vk)?])))
}
/// Ctrl, Alt or Shift.
pub fn is_plain_modifier(vk: u32) -> bool {
    modifier(vk).is_some_and(|(i, _)| i != 0)
}
/// A key that really exists for `vk`.
pub fn real(vk: u32) -> u32 {
    if vk == WIN { MODS[0][1] } else { vk }
}
/// The hook's code plus where the key is.
pub fn with_origin(vk: u32, extended: bool) -> u32 {
    let numpad = if (0x21..=0x28).contains(&vk) || vk == 0x2D || vk == 0x2E { !extended } else { (vk == RETURN || vk == DIVIDE) && extended };
    if numpad { vk | NUMPAD } else { vk }
}
/// The digit (or decimal point) that shares a physical key with `code` when Shift inverts Num Lock.
pub fn numpad_digit(code: u32) -> Option<u32> {
    const NAVIGATION: [u32; 11] = [0x2D, 0x23, 0x28, 0x22, 0x25, 0x0C, 0x27, 0x24, 0x26, 0x21, 0x2E];
    let vk = code & !NUMPAD;
    let i = NAVIGATION.iter().position(|&k| k == vk).filter(|_| code != vk || vk == 0x0C)?;
    Some(if i == 10 { 0x6E } else { 0x60 + i as u32 })
}

fn is_extended(vk: u32) -> bool {
    matches!(vk,
        0xA3 | 0xA5 | NUM_LOCK | 0x2C | 0x03 // right Ctrl and Alt, Num Lock, Print Screen, Break
        | 0x21..=0x28 | 0x2D | 0x2E // without the flag these are the numeric pad's
        | 0x5F | 0xA6..=0xB7) // Sleep, browser, volume, media and launch keys
}

/// Keys whose state says nothing: mouse buttons, unassigned codes and those that input methods use.
fn is_ignored(vk: u32) -> bool {
    matches!(vk,
        0x01 | 0x02 | 0x04..=0x07 | 0x0A | 0x0B | 0x0E | 0x0F | 0x15..=0x1A | 0x1C..=0x1F | 0x3A..=0x40 | 0x5E | 0x88..=0x8F | 0x92..=0x9F
        | 0xB8 | 0xB9 | 0xC1..=0xDA | 0xE0 | 0xE1 | 0xE3..=0xE6 | 0xE8..=0xF5 | 0xFC)
}

/// A key event to send.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Key {
    pub vk: u16,
    /// A character instead of a key.
    pub unicode: u16,
    pub up: bool,
    pub extended: bool,
    pub tag: usize,
}

impl Key {
    pub fn new(code: u32, up: bool, tag: usize) -> Self {
        let vk = code & !NUMPAD;
        let extended = if vk != code { vk == RETURN || vk == DIVIDE } else { is_extended(vk) };
        Self { vk: vk as u16, unicode: 0, up, extended, tag }
    }
    pub fn unicode(unicode: u16, up: bool) -> Self {
        Self { vk: 0, unicode, up, extended: false, tag: SHORTCUT_TAG }
    }
}

/// Sent around modifiers so that Windows does not see one pressed and released alone, which opens Start or a menu.
pub fn dummy(tag: usize) -> [Key; 2] {
    [Key::new(0xFF, false, tag), Key::new(0xFF, true, tag)]
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Shortcut {
    pub mods: Mods,
    pub action: u32,
    /// Second key of a chord, or 0.
    pub second: u32,
}

impl Shortcut {
    pub fn new(codes: &[u32]) -> Self {
        let mut s = Self::default();
        for &code in codes {
            match modifier(code) {
                Some((i, side)) => s.mods[i] = side,
                None if code == 0 => {}
                None if s.action == 0 => s.action = code,
                None => s.second = code,
            }
        }
        s
    }
    /// Without the chord's second key.
    pub fn size(&self) -> usize {
        self.mods.iter().filter(|&&m| m != Side::None).count() + (self.action != 0) as usize
    }
    /// The key that completes it.
    pub fn last(&self) -> u32 {
        if self.second != 0 { self.second } else { self.action }
    }
    /// Code of its modifier `i`, or 0. If either side is good, the one in `held`.
    pub fn key(&self, i: usize, held: Side) -> u32 {
        match (self.mods[i], held) {
            (Side::None, _) => 0,
            (Side::Left, _) | (Side::Both, Side::Left) => MODS[i][1],
            (Side::Right, _) | (Side::Both, Side::Right) => MODS[i][2],
            (Side::Both, Side::None) if i == 0 || i == 2 => MODS[i][1],
            (Side::Both, _) => MODS[i][0],
        }
    }
    pub fn has(&self, i: usize, vk: u32) -> bool {
        self.mods[i] != Side::None && modifier(vk).is_some_and(|(j, side)| i == j && (self.mods[i] == Side::Both || self.mods[i] == side))
    }
    pub fn has_modifier(&self, vk: u32) -> bool {
        (0..4).any(|i| self.has(i, vk))
    }
    /// Uses at most the Win key.
    pub fn only_win(&self) -> bool {
        self.mods[1..] == [Side::None; 3]
    }
    pub fn codes(&self) -> impl Iterator<Item = u32> + use<> {
        let s = *self;
        (0..4).map(move |i| s.key(i, Side::Both)).chain([s.action]).filter(|&k| k != 0)
    }
    pub fn common_modifiers(&self, other: &Self) -> usize {
        (0..4).filter(|&i| self.mods[i] != Side::None && self.mods[i] == other.mods[i]).count()
    }
    pub fn modifiers_down(&self, down: impl Fn(u32) -> bool) -> bool {
        self.mods.iter().enumerate().all(|(i, side)| match side {
            Side::None => true,
            Side::Left => down(MODS[i][1]),
            Side::Right => down(MODS[i][2]),
            Side::Both if i == 0 => down(MODS[0][1]) || down(MODS[0][2]),
            Side::Both => down(MODS[i][0]),
        })
    }
    /// Whether nothing outside the shortcut is pressed.
    pub fn nothing_else_down(&self, down: impl Fn(u32) -> bool) -> bool {
        (1..0xFF).filter(|&vk| !is_ignored(vk) && down(vk)).all(|vk| match modifier(vk) {
            Some((i, Side::Both)) => self.mods[i] != Side::None,
            Some((i, side)) => self.mods[i] == side || self.mods[i] == Side::Both,
            None => vk == self.action & !NUMPAD,
        })
    }
    /// Presses its modifiers, or releases them in the opposite order. Those that `except` also has are left
    /// alone, unless `released` (which the user has just let go) is one of them.
    pub fn push_modifiers(&self, out: &mut Vec<Key>, held: &Mods, up: bool, tag: usize, except: &Shortcut, released: u32) {
        for n in 0..4 {
            let i = if up { 3 - n } else { n };
            let (key, theirs) = (self.key(i, held[i]), except.key(i, held[i]));
            if key != 0 && if up { key != theirs || self.has(i, released) } else { key != theirs && !self.has(i, released) } {
                out.push(Key::new(key, up, tag));
            }
        }
    }
}
