//! Key names, as PowerToys' `LayoutMap` gives them.
use super::keys::{DISABLED, MODS, NUMPAD, WIN};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

fn special(vk: u32) -> Option<&'static str> {
    Some(match vk {
        0x03 => "Break", 0x08 => "Backspace", 0x09 => "Tab", 0x0C => "Clear (Numpad)", 0x0D => "Enter", 0x10 => "Shift", 0x11 => "Ctrl", 0x12 => "Alt",
        0x13 => "Pause", 0x14 => "Caps Lock", 0x15 => "IME Kana", 0x16 => "IME On", 0x17 => "IME Junja", 0x18 => "IME Final", 0x19 => "IME Kanji", 0x1A => "IME Off",
        0x1B => "Esc", 0x1C => "IME Convert", 0x1D => "IME Non-Convert", 0x1E => "IME Kana", 0x1F => "IME Mode Change", 0x20 => "Space", 0x21 => "PgUp", 0x22 => "PgDn",
        0x23 => "End", 0x24 => "Home", 0x25 => "Left", 0x26 => "Up", 0x27 => "Right", 0x28 => "Down", 0x29 => "Select", 0x2A => "Print", 0x2B => "Execute",
        0x2C => "Print Screen", 0x2D => "Insert", 0x2E => "Delete", 0x2F => "Help", 0x5B => "Win (Left)", 0x5C => "Win (Right)", 0x5D => "Apps/Menu", 0x5F => "Sleep",
        0x6C => "Separator", 0x6D => "- (Subtract)", 0x6E => ". (Numpad)", 0x90 => "Num Lock", 0x91 => "Scroll Lock", 0xA0 => "Shift (Left)", 0xA1 => "Shift (Right)",
        0xA2 => "Ctrl (Left)", 0xA3 => "Ctrl (Right)", 0xA4 => "Alt (Left)", 0xA5 => "Alt (Right)", 0xA6 => "Browser Back", 0xA7 => "Browser Forward",
        0xA8 => "Browser Refresh", 0xA9 => "Browser Stop", 0xAA => "Browser Search", 0xAB => "Browser Favorites", 0xAC => "Browser Home", 0xAD => "Volume Mute",
        0xAE => "Volume Down", 0xAF => "Volume Up", 0xB0 => "Next Track", 0xB1 => "Previous Track", 0xB2 => "Stop Media", 0xB3 => "Play/Pause Media",
        0xB4 => "Start Mail", 0xB5 => "Select Media", 0xB6 => "Start App 1", 0xB7 => "Start App 2", 0xE7 => "Packet", 0xF6 => "Attn", 0xF7 => "CrSel",
        0xF8 => "ExSel", 0xF9 => "Erase EOF", 0xFA => "Play", 0xFB => "Zoom", 0xFD => "PA1", 0xFE => "Clear", 0xFF => "Undefined",
        WIN => "Win",
        DISABLED => "Disable",
        _ => return None,
    })
}

/// The character the key writes with the layout in use, with Caps Lock on.
fn typed(vk: u32) -> Option<String> {
    let mut state = [0u8; 256];
    state[VK_CAPITAL.0 as usize] = 1;
    let mut out = [0u16; 4];
    let n = unsafe {
        let layout = GetKeyboardLayout(0);
        let scan = MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC, Some(layout));
        // Bit 2: leave the keyboard state alone, so dead keys are not disturbed.
        ToUnicodeEx(vk, scan, &state, &mut out, 4, Some(layout))
    };
    let s = String::from_utf16_lossy(&out[..n.unsigned_abs().min(4) as usize]);
    (!s.is_empty() && !s.chars().any(char::is_control)).then_some(s)
}

fn known(vk: u32) -> Option<String> {
    if vk & NUMPAD != 0 {
        let base = if vk & !NUMPAD == 0x6F { "/".into() } else { known(vk & !NUMPAD)? };
        return Some(format!("{base} (Numpad)"));
    }
    match vk {
        0x60..=0x69 => Some(format!("NumPad {}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => special(vk).map(str::to_string).or_else(|| typed(vk)),
    }
}

pub fn name(vk: u32) -> String {
    known(vk).unwrap_or_else(|| format!("VK {vk}"))
}

/// Every key that can be chosen from a list: modifiers, the ones that write, the named ones and the numeric pad's.
pub fn list() -> Vec<(u32, String)> {
    let mods: Vec<u32> = MODS.iter().flatten().copied().collect();
    let mut rest: Vec<(u32, String)> = (1..0xFF)
        .filter(|vk| !mods.contains(vk) && !matches!(vk, 0x01 | 0x02 | 0x04..=0x06 | 0xE7))
        .filter_map(|vk| Some((vk, known(vk)?)))
        .collect();
    rest.sort_by(|a, b| (a.1.chars().count() > 1, &a.1).cmp(&(b.1.chars().count() > 1, &b.1)));
    let numpad = [0x25, 0x27, 0x26, 0x28, 0x2D, 0x2E, 0x21, 0x22, 0x24, 0x23, 0x0D, 0x6F].map(|vk| vk | NUMPAD);
    let named = |vk: u32| (vk, name(vk));
    mods.into_iter().map(named).chain(rest).chain(numpad.map(named)).collect()
}
