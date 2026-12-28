//! ZoomIt keeps its settings in the registry, under Sysinternals' key, and PowerToys' settings read and write
//! them there (`ZoomItSettingsInterop`). This is the same table and the same conversions, so all of them share
//! the values. The key path is a parameter: tests and private instances never touch the user's.
use crate::{settings::Hotkey, sys};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, path::Path};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::{FW_NORMAL, GetDC, GetDeviceCaps, GetObjectW, GetStockObject, DEFAULT_GUI_FONT, LOGFONTW, LOGPIXELSY, ReleaseDC},
        System::Registry::*,
    },
    core::*,
};

pub const USER_KEY: &str = r"Software\Sysinternals\ZoomIt";
/// Set by PowerToys' settings after writing the registry.
pub const REFRESH_EVENT: &str = "PowerToysZoomIt-RefreshSettingsEvent-f053a563-d519-4b0d-8152-a54489c13324";

/// The key of this instance. One with a settings folder of its own gets a test key of its own.
pub fn key_path(private: bool, root: &Path) -> String {
    if !private {
        return USER_KEY.to_string();
    }
    // Stable between runs, unlike the standard hasher.
    let hash = root.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!(r"Software\ToysRustTest\zoomit-{hash:016x}")
}

#[derive(Clone, Copy)]
pub enum Kind {
    Dword(u32),
    Bool(bool),
    Text,
    Font,
    /// A shortcut: the key and the `HOTKEYF_*` flags above it.
    Keys(u32),
}

const SHIFT: u32 = 1 << 8;
const CONTROL: u32 = 2 << 8;
const ALT: u32 = 4 << 8;
const WIN: u32 = 8 << 8;

const fn ctrl(key: u8) -> Kind {
    Kind::Keys(CONTROL | key as u32)
}

/// `RegSettings` of ZoomItSettings.h, with its defaults.
pub const SETTINGS: &[(&str, Kind)] = {
    use Kind::*;
    &[
        ("ToggleKey", ctrl(b'1')),
        ("LiveZoomToggleKey", ctrl(b'4')),
        ("DrawToggleKey", ctrl(b'2')),
        ("RecordToggleKey", ctrl(b'5')),
        ("SnipToggleKey", ctrl(b'6')),
        ("SnipSaveToggleKey", Keys(CONTROL | SHIFT | b'6' as u32)),
        ("SnipPanoramaToggleKey", ctrl(b'8')),
        ("SnipPanoramaSaveToggleKey", Keys(CONTROL | SHIFT | b'8' as u32)),
        ("SnipOcrToggleKey", Keys(CONTROL | ALT | b'6' as u32)),
        ("SnipDictateToggleKey", Keys(0)),
        ("MirrorToggleKey", ctrl(b'9')),
        ("MirrorTrackWindow", Bool(true)),
        ("PenColor", Dword(0x0000_00FF)),
        ("PenWidth", Dword(5)),
        ("OptionsShown", Bool(false)),
        ("BreakPenColor", Dword(0x0000_00FF)),
        ("BreakBackgroundColor", Dword(0)),
        ("BreakTimerKey", ctrl(b'3')),
        ("DemoTypeToggleKey", ctrl(b'7')),
        ("DemoTypeFile", Text),
        ("DemoTypeSpeedSlider", Dword(55)),
        ("DemoTypeUserDrivenMode", Bool(false)),
        ("BreakTimeout", Dword(10)),
        ("BreakOpacity", Dword(100)),
        ("BreakPlaySoundFile", Bool(false)),
        ("BreakSoundFile", Text),
        ("BreakShowBackgroundFile", Bool(false)),
        ("BreakBackgroundStretch", Bool(false)),
        ("BreakBackgroundFile", Text),
        ("BreakTimerPosition", Dword(4)),
        ("BreakShowDesktop", Bool(true)),
        ("BreakOnSecondary", Bool(false)),
        ("BreakLockWorkstation", Bool(false)),
        ("FontScale", Dword(10)),
        ("ShowExpiredTime", Bool(true)),
        ("ShowTrayIcon", Bool(true)),
        // Misspelled by ZoomIt, and it has to stay so.
        ("AnimnateZoom", Bool(true)),
        ("SmoothImage", Bool(true)),
        ("TelescopeZoomOut", Bool(true)),
        ("SnapToGrid", Bool(true)),
        ("ZoominSliderLevel", Dword(3)),
        ("Font", Font),
        ("RecordingFormat", Dword(1)),
        ("RecordScalingGIF", Dword(50)),
        ("RecordScalingMP4", Dword(100)),
        ("CaptureAudio", Bool(false)),
        ("CaptureSystemAudio", Bool(true)),
        ("MicMonoMix", Bool(false)),
        ("MicrophoneDeviceId", Text),
        ("NoiseCancellation", Bool(true)),
        ("WebcamOverlay", Bool(false)),
        ("WebcamPosition", Dword(3)),
        ("WebcamSize", Dword(1)),
        ("WebcamShape", Dword(0)),
        ("WebcamDeviceSymLink", Text),
        ("WebcamBackgroundMode", Dword(0)),
        ("WebcamBackgroundImage", Text),
        ("WebcamBrightness", Dword(50)),
        ("RecordAspectRatio", Bool(false)),
        ("RecordingSaveLocation", Text),
        ("ScreenshotSaveLocation", Text),
        ("SnipCopyToClipboard", Bool(false)),
        ("SnipDictateEnabled", Bool(false)),
        ("SnipDictateOnSnip", Bool(false)),
        ("SnipDictateGrace", Dword(800)),
        ("SnipDictateClipboardFormats", Dword(0x1F)),
        ("SnipDictatePrefix", Text),
        ("Theme", Dword(2)),
        ("TrimDialogWidth", Dword(0)),
        ("TrimDialogHeight", Dword(0)),
        ("TrimDialogVolume", Dword(70)),
    ]
};

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Dword(u32),
    Text(String),
    Binary(Vec<u8>),
}

/// The values of the key; a missing one reads as its default.
#[derive(Clone, Default)]
pub struct Config {
    values: HashMap<&'static str, Val>,
}

fn kind(name: &str) -> Option<Kind> {
    SETTINGS.iter().find(|s| s.0 == name).map(|s| s.1)
}

impl Config {
    pub fn load(key: &str) -> Self {
        let mut values = HashMap::new();
        let key = sys::wide(key);
        for &(name, kind) in SETTINGS {
            let wide = sys::wide(name);
            let mut buffer = [0u8; 1040];
            let (mut what, mut size) = (REG_VALUE_TYPE::default(), buffer.len() as u32);
            let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(wide.as_ptr()), RRF_RT_ANY, Some(&mut what), Some(buffer.as_mut_ptr() as *mut _), Some(&mut size)) };
            if found != ERROR_SUCCESS {
                continue;
            }
            let data = &buffer[..size as usize];
            let value = match kind {
                Kind::Text if what == REG_SZ => {
                    let wide: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
                    Val::Text(String::from_utf16_lossy(&wide))
                }
                Kind::Font if data.len() == size_of::<LOGFONTW>() => Val::Binary(data.to_vec()),
                Kind::Dword(_) | Kind::Bool(_) | Kind::Keys(_) if data.len() == 4 => Val::Dword(u32::from_le_bytes(data.try_into().unwrap())),
                _ => continue,
            };
            values.insert(name, value);
        }
        Self { values }
    }

    /// Writes every value, as ZoomIt does.
    pub fn save(&self, key: &str) -> std::io::Result<()> {
        let fail = |e: WIN32_ERROR| std::io::Error::from_raw_os_error(e.0 as i32);
        let key = sys::wide(key);
        let mut h = HKEY::default();
        let made = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut h, None) };
        if made != ERROR_SUCCESS {
            return Err(fail(made));
        }
        let mut result = ERROR_SUCCESS;
        for &(name, kind) in SETTINGS {
            let (what, data) = match kind {
                Kind::Text => (REG_SZ, self.text(name).encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()),
                Kind::Font => (REG_BINARY, self.font_bytes()),
                Kind::Bool(_) => (REG_DWORD, u32::from(self.bool(name)).to_le_bytes().to_vec()),
                Kind::Dword(_) | Kind::Keys(_) => (REG_DWORD, self.dword(name).to_le_bytes().to_vec()),
            };
            let wide = sys::wide(name);
            let set = unsafe { RegSetValueExW(h, PCWSTR(wide.as_ptr()), None, what, Some(&data)) };
            if set != ERROR_SUCCESS {
                result = set;
            }
        }
        let _ = unsafe { RegCloseKey(h) };
        if result == ERROR_SUCCESS { Ok(()) } else { Err(fail(result)) }
    }

    pub fn dword(&self, name: &str) -> u32 {
        match (self.values.get(name), kind(name)) {
            (Some(Val::Dword(v)), _) => *v,
            (_, Some(Kind::Dword(d) | Kind::Keys(d))) => d,
            (_, Some(Kind::Bool(d))) => d.into(),
            _ => 0,
        }
    }
    pub fn bool(&self, name: &str) -> bool {
        // ZoomIt keeps a BOOLEAN, one byte.
        self.dword(name) as u8 != 0
    }
    pub fn text(&self, name: &str) -> &str {
        match self.values.get(name) {
            Some(Val::Text(t)) => t,
            _ => "",
        }
    }
    pub fn set_dword(&mut self, name: &'static str, v: u32) {
        self.values.insert(name, Val::Dword(v));
    }
    /// Back to its default: one of the names `apply` takes.
    pub fn reset(&mut self, name: &str) {
        self.values.remove(if name == "RecordFormat" { "RecordingFormat" } else { name });
    }
    pub fn set_text(&mut self, name: &'static str, v: String) {
        self.values.insert(name, Val::Text(v));
    }

    pub fn hotkey(&self, name: &str) -> Hotkey {
        hotkey_of(self.dword(name))
    }

    pub fn font_bytes(&self) -> Vec<u8> {
        let stored = match self.values.get("Font") {
            // ZoomIt fills an empty face with the default when it shows its settings.
            Some(Val::Binary(b)) if b.len() == size_of::<LOGFONTW>() && b[28..30] != [0, 0] => Some(b.clone()),
            _ => None,
        };
        stored.unwrap_or_else(|| {
            let f = default_font();
            unsafe { std::slice::from_raw_parts(&f as *const _ as *const u8, size_of::<LOGFONTW>()) }.to_vec()
        })
    }
    /// The font of typed text and of the break timer: face, weight and whether it is italic.
    pub fn font(&self) -> (String, i32, bool) {
        let b = self.font_bytes();
        let weight = i32::from_le_bytes(b[16..20].try_into().unwrap());
        let face: Vec<u16> = b[28..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
        (String::from_utf16_lossy(&face), if weight == 0 { 400 } else { weight }, b[20] != 0)
    }

    /// `LoadSettingsJson`: what PowerToys' settings page reads.
    pub fn to_json(&self) -> Value {
        let mut properties = Map::new();
        for &(name, kind) in SETTINGS {
            let v = match kind {
                Kind::Keys(_) => hotkey_json(self.dword(name)),
                Kind::Bool(_) => json!(self.bool(name)),
                Kind::Text => json!(self.text(name)),
                // Colors are not sent, and the font only as bytes.
                Kind::Font => continue,
                Kind::Dword(_) if matches!(name, "PenColor" | "BreakPenColor") => continue,
                Kind::Dword(_) if name == "RecordingFormat" => {
                    properties.insert("RecordFormat".into(), json!({ "value": if self.dword(name) == 0 { "GIF" } else { "MP4" } }));
                    continue;
                }
                Kind::Dword(_) => json!(self.dword(name)),
            };
            properties.insert(name.into(), json!({ "value": v }));
        }
        json!({ "name": "ZoomIt", "version": "1.0", "properties": properties })
    }

    /// `SaveSettingsJson` for one property: what PowerToys' settings page changed.
    pub fn apply(&mut self, name: &str, v: &Value) {
        // PowerToys' name and words for it.
        if name == "RecordFormat" {
            if let Some(word) = v.as_str() {
                self.set_dword("RecordingFormat", u32::from(word != "GIF"));
            }
            return;
        }
        let Some(&(name, kind)) = SETTINGS.iter().find(|s| s.0 == name) else { return };
        match kind {
            Kind::Keys(_) if v.is_object() => {
                let flag = |k: &str, bit: u32| if v[k].as_bool().unwrap_or(false) { bit } else { 0 };
                let code = v["code"].as_u64().unwrap_or(0) as u32 & 0xFF;
                self.set_dword(name, code | flag("ctrl", CONTROL) | flag("alt", ALT) | flag("shift", SHIFT) | flag("win", WIN));
            }
            Kind::Bool(_) => {
                if let Some(b) = v.as_bool() {
                    self.set_dword(name, b.into());
                }
            }
            Kind::Dword(_) => {
                if let Some(n) = v.as_f64() {
                    self.set_dword(name, n.clamp(0., u32::MAX as f64) as u32);
                }
            }
            Kind::Text => {
                if let Some(t) = v.as_str() {
                    // The buffers hold MAX_PATH characters.
                    self.set_text(name, t.chars().take(259).collect());
                }
            }
            Kind::Font => {
                if let Some(b) = serde_json::from_value::<Vec<u8>>(v.clone()).ok().filter(|b| b.len() == size_of::<LOGFONTW>()) {
                    self.values.insert(name, Val::Binary(b));
                }
            }
            _ => {}
        }
    }
}

pub fn hotkey_of(v: u32) -> Hotkey {
    Hotkey { win: v & WIN != 0, ctrl: v & CONTROL != 0, shift: v & SHIFT != 0, alt: v & ALT != 0, key: v as u8 }
}
fn hotkey_json(v: u32) -> Value {
    let h = hotkey_of(v);
    json!({ "win": h.win, "ctrl": h.ctrl, "alt": h.alt, "shift": h.shift, "code": h.key, "key": "" })
}

fn default_font() -> LOGFONTW {
    let mut f = LOGFONTW::default();
    unsafe {
        GetObjectW(GetStockObject(DEFAULT_GUI_FONT), size_of::<LOGFONTW>() as i32, Some(&mut f as *mut _ as *mut _));
        let dc = GetDC(None);
        f.lfHeight = -(8 * GetDeviceCaps(Some(dc), LOGPIXELSY) / 72);
        ReleaseDC(None, dc);
    }
    f.lfWeight = FW_NORMAL.0 as i32;
    f
}

/// Deletes a key made by a test or by a private instance, never the user's.
pub fn delete(key: &str) {
    assert!(key.starts_with(r"Software\ToysRustTest\"), "{key}");
    let wide = sys::wide(key);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()));
        // Only goes if nothing else is in it.
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, w!(r"Software\ToysRustTest"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Key(String);
    impl Drop for Key {
        fn drop(&mut self) {
            delete(&self.0);
        }
    }

    #[test]
    fn a_private_instance_never_uses_the_users_key() {
        assert_eq!(key_path(false, Path::new(r"C:\x")), USER_KEY);
        let a = key_path(true, Path::new(r"C:\x"));
        assert!(a.starts_with(r"Software\ToysRustTest\"), "{a}");
        assert_eq!(a, key_path(true, Path::new(r"C:\x")));
        assert_ne!(a, key_path(true, Path::new(r"C:\y")));
    }

    #[test]
    fn missing_values_read_as_zoomits_defaults() {
        let c = Config::load(r"Software\ToysRustTest\zoomit-none");
        assert_eq!(c.hotkey("ToggleKey"), Hotkey { ctrl: true, key: b'1', ..Default::default() });
        assert_eq!(c.hotkey("SnipOcrToggleKey"), Hotkey { ctrl: true, alt: true, key: b'6', ..Default::default() });
        assert_eq!((c.dword("PenWidth"), c.dword("PenColor"), c.bool("AnimnateZoom"), c.bool("BreakOnSecondary")), (5, 0xFF, true, false));
        assert!(!c.font().0.is_empty());
    }

    #[test]
    fn writes_the_registry_as_zoomit_does() {
        let key = Key(format!(r"Software\ToysRustTest\zoomit-rw-{}", std::process::id()));
        let mut c = Config::load(&key.0);
        // What the settings page sends.
        c.apply("ToggleKey", &json!({ "win": true, "ctrl": false, "alt": true, "shift": true, "code": 90, "key": "Z" }));
        c.apply("AnimnateZoom", &json!(false));
        c.apply("BreakTimeout", &json!(25));
        c.apply("BreakSoundFile", &json!(r"C:\a ñ.wav"));
        c.apply("NotASetting", &json!(1));
        c.apply("RecordFormat", &json!("GIF"));
        assert_eq!(c.dword("RecordingFormat"), 0);
        c.save(&key.0).unwrap();
        let read = |name: &str| {
            let (k, n) = (sys::wide(&key.0), sys::wide(name));
            let (mut v, mut size) = (0u32, 4u32);
            let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut size)) };
            assert_eq!(r, ERROR_SUCCESS, "{name}");
            v
        };
        // HOTKEYF_EXT is Win.
        assert_eq!(read("ToggleKey"), 0x0D00 | 90);
        assert_eq!((read("AnimnateZoom"), read("BreakTimeout"), read("PenWidth")), (0, 25, 5));
        let again = Config::load(&key.0);
        assert_eq!(again.text("BreakSoundFile"), r"C:\a ñ.wav");
        assert_eq!(again.values["Font"], Val::Binary(c.font_bytes()));
        assert_eq!(again.values.len(), SETTINGS.len());
    }

    #[test]
    fn the_json_is_the_one_of_powertoys() {
        let j = Config::default().to_json();
        let p = &j["properties"];
        assert_eq!(p["ToggleKey"]["value"], json!({ "win": false, "ctrl": true, "alt": false, "shift": false, "code": 49, "key": "" }));
        assert_eq!((&p["AnimnateZoom"]["value"], &p["RecordFormat"]["value"], &p["ZoominSliderLevel"]["value"]), (&json!(true), &json!("MP4"), &json!(3)));
        assert!(p.get("PenColor").is_none() && p.get("Font").is_none());
    }
}
