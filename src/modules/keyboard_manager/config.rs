//! Reads the remappings from the file that PowerToys' editor writes.
use super::{engine::{Config, Remap, Target}, keys::Shortcut, launch::{self, Approval, Launch}};
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

/// Permissions to run as administrator, by entry. They last while the entry does not change.
pub type Approvals = HashMap<String, Arc<Approval>>;

pub(super) fn code(s: &str) -> Option<u32> {
    let s = s.trim_start();
    s[..s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len())].parse().ok()
}
fn shortcut(s: &str) -> Option<Shortcut> {
    let codes: Option<Vec<u32>> = s.split_terminator(';').map(code).collect();
    Some(Shortcut::new(&codes?))
}
fn keys(s: &str) -> Option<Target> {
    Some(if s.contains(';') { Target::Shortcut(shortcut(s)?) } else { Target::Key(code(s)?) })
}

/// Wrong entries are skipped. If a key or shortcut appears twice, the first one counts.
pub fn parse(file: &Value, approvals: &mut Approvals) -> Config {
    let mut config = Config::default();
    let mut current = Approvals::new();
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();

    for entry in list(&file["remapKeys"]["inProcess"]) {
        let parsed = || Some((code(entry["originalKeys"].as_str()?)?, keys(entry["newRemapKeys"].as_str()?)?));
        if let Some((from, to)) = parsed() {
            let table = if entry["condition"] == "alone" { &mut config.alone } else { &mut config.keys };
            table.entry(from).or_insert(to);
        }
    }
    for entry in list(&file["remapKeysToText"]["inProcess"]) {
        if let (Some(from), Some(text)) = (entry["originalKeys"].as_str().and_then(code), entry["unicodeText"].as_str()) {
            config.texts.entry(from).or_insert(text.into());
        }
    }
    for section in ["remapShortcuts", "remapShortcutsToText"] {
        for (kind, entry) in ["global", "appSpecific"].into_iter().flat_map(|kind| list(&file[section][kind]).into_iter().map(move |e| (kind, e))) {
            let new_keys = entry["newRemapKeys"].as_str().unwrap_or("");
            let to = match launch::parse(&entry) {
                Some(mut launch) => {
                    if let Launch::Program(p) = &mut launch && p.elevation == 1 {
                        let key = format!("{section}:{kind}:{entry}");
                        p.approval = current.entry(key.clone()).or_insert_with(|| approvals.get(&key).cloned().unwrap_or_default()).clone();
                    }
                    Some(Target::Launch(Arc::new(launch)))
                }
                None if new_keys.is_empty() => Some(Target::Text(entry["unicodeText"].as_str().unwrap_or("").into())),
                None => keys(new_keys),
            };
            let app = entry["targetApp"].as_str().map(str::to_lowercase);
            let (Some(from), Some(to)) = (entry["originalKeys"].as_str().and_then(shortcut), to) else { continue };
            let table = match (kind, app) {
                ("global", _) => &mut config.global,
                (_, Some(app)) => config.apps.entry(app).or_default(),
                _ => continue,
            };
            if !table.iter().any(|r| r.from == from) {
                table.push(Remap::new(from, to, entry["exactMatch"].as_bool().unwrap_or(false)));
            }
        }
    }
    config.sort();
    approvals.iter().filter(|(key, _)| !current.contains_key(*key)).for_each(|(_, a)| a.remove());
    *approvals = current;
    config
}
