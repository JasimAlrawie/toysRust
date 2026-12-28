//! Reads and writes the same JSON files as PowerToys. Unknown fields are always preserved.
use serde_json::{Value, json};
use std::{fs, io, path::{Path, PathBuf}};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Hotkey {
    pub win: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Argb {
    pub a: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// `#RRGGBB` or `#AARRGGBB`.
pub fn parse_color(s: &str) -> Option<Argb> {
    let hex = s.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    let a = match hex.len() {
        6 => 255,
        8 => (v >> 24) as u8,
        _ => return None,
    };
    Some(Argb { a, r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 })
}

/// Accessors over a module's `properties` object; values may be bare or wrapped in `{"value": x}`.
pub struct Props<'a>(pub &'a Value);

impl Props<'_> {
    fn get(&self, key: &str) -> &Value {
        // A slash goes into an object, as in the additional actions of Advanced Paste.
        let v = key.split('/').fold(&self.0["properties"], |v, k| &v[k]);
        v.get("value").unwrap_or(v)
    }
    pub fn bool(&self, key: &str, default: bool) -> bool {
        self.get(key).as_bool().unwrap_or(default)
    }
    /// Clamped to `range`, so a hand-edited file cannot produce absurd sizes or durations.
    pub fn int(&self, key: &str, default: i32, range: std::ops::RangeInclusive<i32>) -> i32 {
        let v = self.get(key).as_f64().map_or(default, |v| v as i32);
        v.clamp(*range.start(), *range.end())
    }
    pub fn float(&self, key: &str, default: f32) -> f32 {
        self.get(key).as_f64().map_or(default, |v| v as f32)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).as_str()
    }
    pub fn color(&self, key: &str, default: &str) -> Argb {
        self.str(key).and_then(parse_color).or_else(|| parse_color(default)).expect("valid default color")
    }
    pub fn hotkey(&self, key: &str, default: Hotkey) -> Hotkey {
        let v = self.get(key);
        if !v.is_object() {
            return default;
        }
        let flag = |k: &str| v[k].as_bool().unwrap_or(false);
        Hotkey { win: flag("win"), ctrl: flag("ctrl"), shift: flag("shift"), alt: flag("alt"), key: v["code"].as_u64().unwrap_or(0) as u8 }
    }
    /// One application per line, upper-cased as the matcher expects.
    pub fn excluded_apps(&self) -> Vec<String> {
        self.apps(&["excluded_apps", "excluded-apps", "fancyzones_excluded_apps", "disabled_apps"])
    }
    pub fn apps(&self, keys: &[&str]) -> Vec<String> {
        let raw = keys.iter().find_map(|k| self.str(k)).unwrap_or("");
        raw.split(['\r', '\n']).map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).collect()
    }
}

pub struct Store {
    pub root: PathBuf,
}

impl Store {
    pub fn general_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn module_path(&self, module: &str) -> PathBuf {
        self.root.join(module).join("settings.json")
    }
    /// Ok(Null) if the file does not exist; Err if it exists but cannot be used right now.
    pub fn read(path: &Path) -> io::Result<Value> {
        match fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Value::Null),
            Err(e) => Err(e),
        }
    }
    /// Write-then-rename, so a crash never leaves a truncated settings file.
    pub fn write(path: &Path, v: &Value) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.toysrust-tmp");
        fs::write(&tmp, v.to_string())?;
        fs::rename(&tmp, path)
    }
    /// Read-modify-write of a file. Refuses to touch a file it could not parse.
    pub fn update(path: &Path, f: impl FnOnce(&mut Value)) -> io::Result<()> {
        let mut v = Self::read(path)?;
        if v.is_null() {
            v = json!({});
        }
        if !v.is_object() {
            return Err(io::Error::other("settings file is not a JSON object"));
        }
        f(&mut v);
        Self::write(path, &v)
    }
}

impl Store {
    pub fn set_enabled(&self, module: &str, on: bool) -> io::Result<()> {
        Self::update(&self.general_path(), |g| {
            if !g["enabled"].is_object() {
                g["enabled"] = json!({});
            }
            g["enabled"][module] = json!(on);
        })
    }
}

pub fn is_enabled(general: &Value, module: &str, default: bool) -> bool {
    general["enabled"][module].as_bool().unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_property_shapes() {
        let v = json!({"properties": {"a": {"value": 7}, "b": 9, "c": {"value": "#80FFFFFF"},
            "hk": {"value": {"win": true, "ctrl": true, "alt": false, "shift": false, "code": 84, "key": ""}},
            "bare": {"win": false, "ctrl": false, "alt": true, "shift": true, "code": 67, "key": ""},
            "excluded_apps": {"value": "notepad.exe\r\n\r\n  Foo "}}});
        let p = Props(&v);
        assert_eq!((p.int("a", 0, 0..=100), p.int("b", 0, 0..=8), p.int("zz", 3, 0..=9)), (7, 8, 3));
        assert_eq!(p.color("c", "#000000"), Argb { a: 0x80, r: 255, g: 255, b: 255 });
        assert_eq!(p.hotkey("hk", Hotkey::default()), Hotkey { win: true, ctrl: true, key: 84, ..Default::default() });
        assert_eq!(p.hotkey("bare", Hotkey::default()), Hotkey { alt: true, shift: true, key: 67, ..Default::default() });
        assert_eq!(p.excluded_apps(), ["NOTEPAD.EXE", "FOO"]);
    }

    #[test]
    fn rejects_bad_colors() {
        for s in ["", "#", "#12345", "#GGGGGG", "123456", "#ñññ"] {
            assert_eq!(parse_color(s), None, "{s}");
        }
    }

    #[test]
    fn update_keeps_unknown_fields_and_never_clobbers_corrupt_files() {
        let dir = std::env::temp_dir().join(format!("toysrust-test-{}", std::process::id()));
        let path = dir.join("M").join("settings.json");
        Store::write(&path, &json!({"z": 1, "enabled": {"FancyZones": true, "Awake": false}})).unwrap();
        Store::update(&path, |v| v["enabled"]["Awake"] = json!(true)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"z":1,"enabled":{"FancyZones":true,"Awake":true}}"#);
        fs::write(&path, "{\"half").unwrap();
        assert!(Store::update(&path, |v| v["x"] = json!(1)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{\"half");
        fs::remove_dir_all(dir).unwrap();
    }
}
