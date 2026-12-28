//! PowerToys' files of Power Display: `settings.json`, `profiles.json` and `monitor_state.json`.
//! Documents are kept as JSON so that unknown fields survive.
use super::caps::{self, Caps};
use crate::{logic::format_iso, settings::{Hotkey, Props, Store}};
use serde_json::{Value, json};
use std::{io, path::{Path, PathBuf}};

pub const KEY: &str = "PowerDisplay";
/// How long a monitor that is not connected stays in the settings.
const RETENTION: i64 = 30 * 86400;
pub const DEFAULT_HOTKEY: Hotkey = Hotkey { win: true, ctrl: true, shift: true, alt: false, key: b'P' };

pub fn now() -> String {
    format_iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(KEY)
}
pub fn profiles_path(root: &Path) -> PathBuf {
    dir(root).join("profiles.json")
}
pub fn state_path(root: &Path) -> PathBuf {
    dir(root).join("monitor_state.json")
}
pub fn lock_path(root: &Path) -> PathBuf {
    dir(root).join("discovery.lock")
}
pub fn crash_flag(root: &Path) -> PathBuf {
    dir(root).join("crash_detected.flag")
}

/// Monitor ids differ only by case between Windows' APIs.
pub fn same_id(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum WheelMode {
    #[default]
    Off,
    Primary,
    All,
}

#[derive(Clone, Default, PartialEq)]
pub struct Settings {
    pub hotkey: Hotkey,
    pub refresh_delay: u32,
    pub wheel_step: i32,
    pub wheel_mode: WheelMode,
    pub restore: bool,
    pub max_compat: bool,
    pub tray_icon: bool,
    pub profile_switcher: bool,
    pub identify_button: bool,
    pub linked: bool,
    pub excluded: Vec<String>,
    pub mappings: Vec<Value>,
    pub monitors: Vec<Value>,
}

impl Settings {
    pub fn read(doc: &Value) -> Self {
        let p = Props(doc);
        let list = |key: &str| doc["properties"][key].as_array().cloned().unwrap_or_default();
        Self {
            hotkey: p.hotkey("activation_shortcut", DEFAULT_HOTKEY),
            refresh_delay: p.int("monitor_refresh_delay", 5, 1..=30) as u32,
            wheel_step: p.int("mouse_wheel_increment", 5, 1..=100),
            wheel_mode: match p.int("mouse_wheel_control_mode", 0, 0..=2) {
                1 => WheelMode::Primary,
                2 => WheelMode::All,
                _ => WheelMode::Off,
            },
            restore: p.bool("restore_settings_on_startup", false),
            max_compat: p.bool("max_compatibility_mode", false),
            tray_icon: p.bool("show_system_tray_icon", true),
            profile_switcher: p.bool("show_profile_switcher", true),
            identify_button: p.bool("show_identify_monitors_button", true),
            linked: p.bool("linked_levels_active", false),
            excluded: list("excluded_from_sync_monitor_ids").iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            mappings: list("custom_vcp_mappings"),
            monitors: list("monitors"),
        }
    }
    pub fn load(root: &Path) -> io::Result<Self> {
        Ok(Self::read(&Store::read(&Store { root: root.into() }.module_path(KEY))?))
    }
    pub fn entry(&self, id: &str) -> Option<&Value> {
        self.monitors.iter().find(|m| m["id"].as_str().is_some_and(|i| same_id(i, id)))
    }
    pub fn excluded(&self, id: &str) -> bool {
        self.excluded.iter().any(|e| same_id(e, id))
    }
}

/// Sets `properties.key` of the module's settings, creating them as PowerToys does.
pub fn save_property(root: &Path, key: &str, v: Value) -> io::Result<()> {
    Store::update(&Store { root: root.into() }.module_path(KEY), |d| {
        if d.as_object().is_some_and(|o| o.is_empty()) {
            *d = json!({"properties": {}, "name": KEY, "version": "1"});
        }
        d["properties"][key] = v;
    })
}

/// A mapping of the user names a value; otherwise the standard name, if it has one.
pub fn value_name(mappings: &[Value], monitor: &str, code: u8, value: u32) -> Option<String> {
    let mine = mappings.iter().find(|m| {
        m["vcpCode"].as_u64() == Some(code as u64)
            && m["value"].as_u64() == Some(value as u64)
            && (m["applyToAll"].as_bool().unwrap_or(true) || m["targetMonitorId"].as_str().is_some_and(|t| same_id(t, monitor)))
    });
    mine.and_then(|m| m["customName"].as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| caps::value_name(code, value).map(String::from))
}

/// The name, or the number when there is none.
pub fn value_label(mappings: &[Value], monitor: &str, code: u8, value: u32) -> String {
    value_name(mappings, monitor, code, value).map_or_else(|| format!("0x{value:02X}"), |n| format!("{n} (0x{value:02X})"))
}

/// PowerToys' `vcpCodesFormatted`, which its settings window shows and copies.
pub fn formatted_codes(caps: &Caps) -> Vec<Value> {
    caps.codes
        .iter()
        .map(|(&code, values)| {
            let names: Vec<String> = values.iter().map(|&v| caps::value_name(code, v).map_or_else(|| format!("0x{v:02X}"), |n| format!("{n} (0x{v:02X})"))).collect();
            let list: Vec<Value> = values.iter().map(|&v| json!({"value": format!("0x{v:02X}"), "name": caps::value_name(code, v)})).collect();
            json!({
                "code": format!("0x{code:02X}"),
                "title": format!("{} (0x{code:02X})", caps.name(code)),
                "values": if values.is_empty() { "Continuous range".to_string() } else { format!("Values: {}", names.join(", ")) },
                "hasValues": true,
                "valueList": list,
            })
        })
        .collect()
}

/// The `monitors` to save after a discovery: what was found, with the choices the user had made,
/// plus the ones seen lately or hidden.
pub fn rebuild_monitors(found: Vec<Value>, existing: &[Value], now_s: i64) -> Vec<Value> {
    const FLAGS: [&str; 8] = ["isHidden", "enableContrast", "enableVolume", "enableInputSource", "enableRotation", "enableColorTemperature", "enablePowerState", "enableRefreshRate"];
    let id = |m: &Value| m["id"].as_str().unwrap_or("").to_string();
    let mut all: Vec<Value> = found
        .into_iter()
        .map(|mut m| {
            if let Some(old) = existing.iter().find(|o| same_id(&id(o), &id(&m))) {
                // What we do not know about stays too.
                let mut merged = old.clone();
                for (k, v) in m.as_object().cloned().unwrap_or_default() {
                    if !(FLAGS.contains(&k.as_str()) && old.get(&k).is_some()) {
                        merged[k] = v;
                    }
                }
                m = merged;
            }
            m
        })
        .collect();
    for old in existing {
        let seen = old["lastSeenUtc"].as_str().and_then(crate::logic::parse_iso);
        let keep = old["isHidden"].as_bool() == Some(true) || seen.is_some_and(|t| now_s - t <= RETENTION);
        if keep && !id(old).is_empty() && !all.iter().any(|m| same_id(&id(m), &id(old))) {
            all.push(old.clone());
        }
    }
    all
}

/// A profile as the lists show it.
#[derive(Clone, PartialEq, Debug)]
pub struct Profile {
    pub id: u64,
    pub name: String,
    pub monitors: Vec<ProfileMonitor>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ProfileMonitor {
    pub id: String,
    pub brightness: Option<i32>,
    pub contrast: Option<i32>,
    pub volume: Option<i32>,
    pub color_temperature: Option<u32>,
}

impl ProfileMonitor {
    fn read(v: &Value) -> Self {
        let n = |k: &str| v[k].as_i64().map(|x| x as i32);
        Self { id: v["monitorId"].as_str().unwrap_or("").into(), brightness: n("brightness"), contrast: n("contrast"), volume: n("volume"), color_temperature: n("colorTemperature").map(|x| x as u32) }
    }
    fn json(&self) -> Value {
        json!({"monitorId": self.id, "brightness": self.brightness, "contrast": self.contrast, "volume": self.volume, "colorTemperature": self.color_temperature})
    }
}

/// Those with an id, in the order of the file.
pub fn profiles(doc: &Value) -> Vec<Profile> {
    doc["profiles"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            let id = p["id"].as_u64().filter(|&i| i >= 1)?;
            let monitors = p["monitorSettings"].as_array().map(|a| a.iter().map(ProfileMonitor::read).collect()).unwrap_or_default();
            Some(Profile { id, name: p["name"].as_str().unwrap_or("").into(), monitors })
        })
        .collect()
}

pub fn load_profiles(root: &Path) -> Vec<Profile> {
    profiles(&Store::read(&profiles_path(root)).unwrap_or_default())
}

/// Gives ids to the profiles that have none, as PowerToys does with old files. Returns the next id.
fn ensure_ids(list: &mut [Value], next: u64) -> u64 {
    let mut next = next.max(1).max(list.iter().filter_map(|p| p["id"].as_u64()).max().unwrap_or(0) + 1);
    for p in list {
        if p["id"].as_u64().unwrap_or(0) == 0 {
            p["id"] = json!(next);
            next += 1;
        }
    }
    next
}

/// Read, change and write `profiles.json`, under the mutex PowerToys uses for it.
fn edit_profiles(root: &Path, f: impl FnOnce(&mut Vec<Value>, &mut u64)) -> io::Result<()> {
    let _lock = super::hw::Mutex::lock(windows::core::w!("Local\\PowerToys_PowerDisplay_Profiles"));
    Store::update(&profiles_path(root), |doc| {
        let mut list = doc["profiles"].as_array().cloned().unwrap_or_default();
        let mut next = ensure_ids(&mut list, doc["nextId"].as_u64().unwrap_or(0));
        f(&mut list, &mut next);
        doc["profiles"] = list.into();
        doc["nextId"] = json!(next);
        doc["lastUpdated"] = json!(now());
    })
}

/// Saves a new profile (id 0) or replaces the one with that id, keeping what it does not know of it.
pub fn save_profile(root: &Path, profile: &Profile) -> io::Result<()> {
    edit_profiles(root, |list, next| {
        let settings: Vec<Value> = profile.monitors.iter().map(ProfileMonitor::json).collect();
        match list.iter_mut().find(|p| profile.id != 0 && p["id"].as_u64() == Some(profile.id)) {
            Some(p) => {
                p["name"] = json!(profile.name);
                p["monitorSettings"] = settings.into();
                p["lastModified"] = json!(now());
            }
            None => {
                list.push(json!({"name": profile.name, "id": *next, "monitorSettings": settings, "createdDate": now(), "lastModified": now()}));
                *next += 1;
            }
        }
    })
}

pub fn remove_profile(root: &Path, id: u64) -> io::Result<()> {
    edit_profiles(root, |list, _| list.retain(|p| p["id"].as_u64() != Some(id)))
}

/// One place up (-1) or down (1).
pub fn move_profile(root: &Path, id: u64, by: i32) -> io::Result<()> {
    edit_profiles(root, |list, _| {
        if let Some(i) = list.iter().position(|p| p["id"].as_u64() == Some(id)) {
            let to = (i as i64 + by as i64).clamp(0, list.len() as i64 - 1) as usize;
            let p = list.remove(i);
            list.insert(to, p);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("toysrust-pd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn reads_powertoys_settings() {
        let s = Settings::read(&json!({"properties": {"mouse_wheel_control_mode": 2, "show_system_tray_icon": false, "excluded_from_sync_monitor_ids": ["A"],
            "activation_shortcut": {"win": true, "ctrl": false, "alt": true, "shift": false, "code": 65}}}));
        assert_eq!((s.wheel_mode, s.tray_icon, s.profile_switcher, s.refresh_delay), (WheelMode::All, false, true, 5));
        assert!(s.excluded("a") && s.hotkey.alt && s.hotkey.key == 65);
        assert_eq!(Settings::read(&Value::Null).hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn custom_names_come_before_standard_ones() {
        let m = [json!({"vcpCode": 96, "value": 17, "customName": "Console", "applyToAll": false, "targetMonitorId": "M1"})];
        assert_eq!(value_label(&m, "m1", 0x60, 17), "Console (0x11)");
        assert_eq!(value_label(&m, "M2", 0x60, 17), "HDMI-1 (0x11)");
        assert_eq!(value_label(&m, "M2", 0x60, 0x70), "0x70");
    }

    #[test]
    fn rebuilding_keeps_choices_and_recent_monitors() {
        let found = vec![json!({"id": "a", "name": "New", "enableContrast": true, "isHidden": false, "lastSeenUtc": format_iso(100 * 86400)})];
        let old = [
            json!({"id": "A", "enableContrast": false, "isHidden": true, "note": 1}),
            json!({"id": "gone", "lastSeenUtc": format_iso(10 * 86400)}),
            json!({"id": "recent", "lastSeenUtc": format_iso(90 * 86400)}),
            json!({"id": "hidden", "isHidden": true}),
        ];
        let all = rebuild_monitors(found, &old, 100 * 86400);
        assert_eq!(all.iter().map(|m| m["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "recent", "hidden"]);
        assert_eq!((&all[0]["name"], &all[0]["enableContrast"], &all[0]["isHidden"], &all[0]["note"]), (&json!("New"), &json!(false), &json!(true), &json!(1)));
    }

    #[test]
    fn profiles_keep_ids_and_unknown_fields() {
        let root = temp("profiles");
        Store::write(&profiles_path(&root), &json!({"extra": 1, "profiles": [{"name": "Old", "monitorSettings": [{"monitorId": "M", "brightness": 10}], "mine": 2}]})).unwrap();
        let mut p = Profile { id: 0, name: "Night".into(), monitors: vec![ProfileMonitor { id: "M".into(), brightness: Some(20), ..Default::default() }] };
        save_profile(&root, &p).unwrap();
        let all = load_profiles(&root);
        assert_eq!(all.iter().map(|p| (p.id, p.name.as_str())).collect::<Vec<_>>(), [(1, "Old"), (2, "Night")]);
        assert_eq!(all[1].monitors, p.monitors);
        (p.id, p.name) = (1, "Day".into());
        save_profile(&root, &p).unwrap();
        move_profile(&root, 2, -1).unwrap();
        let doc = Store::read(&profiles_path(&root)).unwrap();
        assert_eq!((&doc["extra"], &doc["nextId"], &doc["profiles"][1]["mine"], &doc["profiles"][1]["name"]), (&json!(1), &json!(3), &json!(2), &json!("Day")));
        remove_profile(&root, 2).unwrap();
        // A removed id is not given again.
        p.id = 0;
        save_profile(&root, &p).unwrap();
        assert_eq!(load_profiles(&root).iter().map(|p| p.id).collect::<Vec<_>>(), [1, 3]);
        let _ = std::fs::remove_dir_all(root);
    }
}
