//! The options PowerToys does not have, in `ToysRust\settings.json` inside its settings folder, so
//! that none of its own files changes and its backup still takes them along.
use crate::settings::Store;
use serde_json::Value;
use std::{path::{Path, PathBuf}, sync::{OnceLock, RwLock, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}}};

/// Accent colors to choose instead of Windows': (word saved, on a light theme, on a dark one).
pub const ACCENTS: [(&str, u32, u32); 7] = [
    ("blue", 0x005FB8, 0x4CC2FF),
    ("teal", 0x00666D, 0x4DD8DA),
    ("green", 0x0F6B0F, 0x6CCB5F),
    ("orange", 0x9D4700, 0xFF9F4A),
    ("red", 0xB4231A, 0xFF8A80),
    ("pink", 0xA80069, 0xFF80C8),
    ("purple", 0x6B3FA0, 0xC4A7FF),
];

/// Its place in `ACCENTS` plus one; 0 is Windows' own.
static ACCENT: AtomicUsize = AtomicUsize::new(0);
static STILL: AtomicBool = AtomicBool::new(false);
static COMPACT: AtomicBool = AtomicBool::new(false);
static QUIET: AtomicBool = AtomicBool::new(false);

/// The materials chosen; None until something is read, which means the defaults.
#[cfg(windows)]
static MATERIAL: RwLock<Option<crate::material::Choice>> = RwLock::new(None);
/// The settings folder, to read the file again.
static ROOT: OnceLock<PathBuf> = OnceLock::new();

#[cfg(windows)]
pub fn material() -> crate::material::Choice {
    MATERIAL.read().ok().and_then(|m| *m).unwrap_or_default()
}

/// Reads again what `load` read, for a window that stays alive between uses.
pub fn refresh() {
    if let Some(root) = ROOT.get() {
        load(root);
    }
}

pub fn path(root: &Path) -> PathBuf {
    root.join("ToysRust").join("settings.json")
}

/// Reads the file and makes it count. One that is being written keeps what was there.
pub fn load(root: &Path) {
    let _ = ROOT.set(root.to_path_buf());
    if let Ok(v) = Store::read(&path(root)) {
        apply(&v);
    }
}

pub fn apply(v: &Value) {
    #[cfg(windows)]
    if let Ok(mut m) = MATERIAL.write() {
        *m = Some(crate::material::Choice::read(v));
    }
    ACCENT.store(accent_of(v), Relaxed);
    STILL.store(!v["animations"].as_bool().unwrap_or(true), Relaxed);
    COMPACT.store(v["compact"].as_bool().unwrap_or(false), Relaxed);
    QUIET.store(!v["notifications"].as_bool().unwrap_or(true), Relaxed);
}

pub fn accent_of(v: &Value) -> usize {
    ACCENTS.iter().position(|a| v["accent"].as_str() == Some(a.0)).map_or(0, |i| i + 1)
}

/// The chosen accent, if it is not Windows'.
pub fn accent(dark: bool) -> Option<u32> {
    let a = ACCENTS.get(ACCENT.load(Relaxed).checked_sub(1)?)?;
    Some(if dark { a.2 } else { a.1 })
}

/// Animations are turned off for ToysRust, whatever Windows says.
pub fn still() -> bool {
    STILL.load(Relaxed)
}

pub fn compact() -> bool {
    COMPACT.load(Relaxed)
}

/// No balloons from the tray icon.
pub fn quiet() -> bool {
    QUIET.load(Relaxed)
}
