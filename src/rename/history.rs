//! What PowerRename keeps between runs, in the files of PowerToys.
use super::regex::Dialect;
use crate::settings::{Props, Store};
use serde_json::{Value, json};
use std::io;
use std::path::Path;

/// `folder` is the `PowerRename` folder of the PowerToys data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options { pub persist: bool, pub mru: bool, pub max_mru: usize, pub dialect: Dialect }

pub fn options(folder: &Path) -> Options {
    // Unlike the other modules, the values are not under "properties"
    let file = json!({ "properties": Store::read(&folder.join("power-rename-settings.json")).unwrap_or_default() });
    let p = Props(&file);
    Options {
        persist: p.bool("PersistState", true),
        mru: p.bool("MRUEnabled", true),
        max_mru: p.int("MaxMRUSize", 10, 0..=1000) as usize,
        dialect: if p.bool("UseBoostLib", false) { Dialect::Boost } else { Dialect::Std },
    }
}

/// The check boxes of the last run, a bare number in its own file.
pub fn flags(folder: &Path) -> u32 {
    std::fs::read_to_string(folder.join("power-rename-ui-flags")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

pub fn set_flags(folder: &Path, flags: u32) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join("power-rename-ui-flags"), flags.to_string())
}

/// Search and replacement texts of the last run.
pub fn last_texts(folder: &Path) -> (String, String) {
    let file = Store::read(&folder.join("power-rename-last-run-data.json")).unwrap_or_default();
    let text = |key| file.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    (text("SearchText"), text("ReplaceText"))
}

pub fn set_last_texts(folder: &Path, search: &str, replace: &str) -> io::Result<()> {
    Store::update(&folder.join("power-rename-last-run-data.json"), |v| { v["SearchText"] = search.into(); v["ReplaceText"] = replace.into(); })
}

#[derive(Clone, Copy, Debug)]
pub enum List { Search, Replace }

impl List {
    fn file(self) -> &'static str { match self { List::Search => "search-mru.json", List::Replace => "replace-mru.json" } }
}

/// A ring as PowerToys stores it: `size` slots and the one to write next. A stored ring of another
/// size is reordered into the new one, keeping the latest.
fn ring(file: &Value, size: usize) -> (Vec<String>, usize) {
    let stored: Vec<String> = file["MRUList"].as_array().map(|a| a.iter().map(|v| v.as_str().unwrap_or_default().to_string()).collect()).unwrap_or_default();
    let old_size = file["MaxMRUSize"].as_u64().map_or(size, |n| n as usize);
    let next = file["InsertionIdx"].as_u64().map(|n| n as usize).filter(|&n| n < old_size).unwrap_or(0);
    let (mut items, next) = if old_size == size { (stored, next) } else {
        let mut latest: Vec<String> = (1..=size.min(stored.len())).filter_map(|i| stored.get((next + old_size).checked_sub(i)? % old_size.max(1)).cloned()).filter(|s| !s.is_empty()).collect();
        latest.reverse();
        let next = latest.len() % size.max(1);
        (latest, next)
    };
    items.resize(size, String::new());
    (items, next)
}

/// Latest first.
pub fn recent(folder: &Path, list: List, size: usize) -> Vec<String> {
    let (items, next) = ring(&Store::read(&folder.join(list.file())).unwrap_or_default(), size);
    (1..=size).map(|i| items[(next + size - i) % size].clone()).take_while(|s| !s.is_empty()).collect()
}

/// Adds a text; one that is already there stays where it is, as in the original.
pub fn remember(folder: &Path, list: List, size: usize, text: &str) -> io::Result<()> {
    if size == 0 || text.is_empty() { return Ok(()); }
    Store::update(&folder.join(list.file()), |v| {
        let (mut items, mut next) = ring(v, size);
        if !items.iter().any(|i| i == text) { items[next] = text.into(); next = (next + 1) % size; }
        *v = json!({ "MaxMRUSize": size, "InsertionIdx": next, "MRUList": items });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest() {
        let folder = std::env::temp_dir().join(format!("toysrust-history-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(options(&folder), Options { persist: true, mru: true, max_mru: 10, dialect: Dialect::Std });
        assert_eq!((flags(&folder), last_texts(&folder)), (0, Default::default()));
        set_flags(&folder, 0x805).unwrap();
        set_last_texts(&folder, "a", "b").unwrap();
        assert_eq!((flags(&folder), last_texts(&folder)), (0x805, ("a".into(), "b".into())));
        for text in ["a", "b", "c", "b", "d"] { remember(&folder, List::Search, 3, text).unwrap(); }
        assert_eq!(recent(&folder, List::Search, 3), ["d", "c", "b"]);
        assert_eq!(recent(&folder, List::Search, 5), ["d", "c", "b"]);
        assert_eq!(recent(&folder, List::Search, 2), ["d", "c"]);
        assert!(recent(&folder, List::Replace, 3).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
