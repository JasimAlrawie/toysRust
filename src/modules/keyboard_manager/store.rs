//! The mappings as the editor works with them: reading and writing the files of PowerToys'
//! editor (the configuration the engine uses and `editorSettings.json`, which also keeps the
//! disabled ones), and the checks it makes before accepting a mapping.
use super::{config::code, keys::{self, DISABLED, Shortcut, Side, WIN}};
use serde_json::{Map, Value, json};

#[derive(Clone, PartialEq, Debug)]
pub enum To {
    /// One key, a shortcut, or `[DISABLED]`.
    Keys(Vec<u32>),
    Text(String),
    /// The numbers are the ones of the file.
    Program { path: String, args: String, dir: String, elevation: i64, running: i64, window: i64 },
    Uri(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Mapping {
    /// One code for a key, more for a shortcut.
    pub from: Vec<u32>,
    pub to: To,
    /// Program it is limited to, or empty.
    pub app: String,
    pub exact: bool,
    pub alone: bool,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub m: Mapping,
    pub active: bool,
    /// Ids in `editorSettings.json`, one per line it takes in the configuration.
    pub ids: Vec<String>,
}

impl Mapping {
    pub fn single(&self) -> bool {
        self.from.len() == 1
    }
    /// The file has one line per side for a modifier remapped from either side.
    fn expand(&self) -> Vec<Mapping> {
        let sides = match self.from[..] {
            [WIN] => [0x5B, 0x5C],
            [0x11] => [0xA2, 0xA3],
            [0x12] => [0xA4, 0xA5],
            [0x10] => [0xA0, 0xA1],
            _ => return vec![self.clone()],
        };
        sides.map(|k| Mapping { from: vec![k], ..self.clone() }).to_vec()
    }
}

/// Modifiers first, in the order the editor writes them.
pub fn canon(codes: &[u32]) -> Vec<u32> {
    if codes.len() < 2 {
        return codes.to_vec();
    }
    let s = Shortcut::new(codes);
    s.codes().chain([s.second].into_iter().filter(|&k| k != 0)).collect()
}

fn join(codes: &[u32]) -> String {
    codes.iter().map(u32::to_string).collect::<Vec<_>>().join(";")
}
fn split(s: &str) -> Option<Vec<u32>> {
    let codes: Vec<u32> = s.split_terminator(';').map(code).collect::<Option<_>>()?;
    (!codes.is_empty()).then(|| canon(&codes))
}
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}
fn number(v: &Value, key: &str) -> i64 {
    v[key].as_f64().unwrap_or(0.) as i64
}

const SECTIONS: [(&str, &str); 6] = [
    ("remapKeys", "inProcess"),
    ("remapKeysToText", "inProcess"),
    ("remapShortcuts", "global"),
    ("remapShortcuts", "appSpecific"),
    ("remapShortcutsToText", "global"),
    ("remapShortcutsToText", "appSpecific"),
];

fn read_line(section: &str, kind: &str, v: &Value) -> Option<Mapping> {
    let from = split(v["originalKeys"].as_str()?)?;
    let to = match (section, number(v, "operationType")) {
        ("remapKeysToText", _) => To::Text(v["unicodeText"].as_str()?.into()),
        (_, 1) => To::Program {
            path: text(v, "runProgramFilePath"),
            args: text(v, "runProgramArgs"),
            dir: text(v, "runProgramStartInDir"),
            elevation: number(v, "runProgramElevationLevel"),
            running: number(v, "runProgramAlreadyRunningAction"),
            window: number(v, "runProgramStartWindowType"),
        },
        (_, 2) => To::Uri(text(v, "openUri")),
        _ => match v["newRemapKeys"].as_str() {
            Some(keys) if !keys.is_empty() => To::Keys(split(keys)?),
            _ => To::Text(v["unicodeText"].as_str()?.into()),
        },
    };
    let app = if kind == "appSpecific" { v["targetApp"].as_str()?.to_lowercase() } else { String::new() };
    let keys = section.starts_with("remapKeys");
    if keys != (from.len() == 1) {
        return None;
    }
    Some(Mapping { from, to, app, exact: !keys && v["exactMatch"].as_bool().unwrap_or(false), alone: keys && v["condition"] == "alone" })
}

/// The line of the configuration, and the section and list it goes in.
fn write_line(m: &Mapping) -> (&'static str, &'static str, Value) {
    let mut v = json!({"originalKeys": join(&m.from)});
    if !m.single() {
        v["exactMatch"] = json!(m.exact);
    }
    match &m.to {
        To::Keys(k) => v["newRemapKeys"] = json!(join(k)),
        To::Text(t) => v["unicodeText"] = json!(t),
        To::Program { path, args, dir, elevation, running, window } => {
            let fields = json!({"runProgramElevationLevel": elevation, "operationType": 1, "runProgramAlreadyRunningAction": running, "runProgramStartWindowType": window,
                "runProgramFilePath": path, "runProgramArgs": args, "runProgramStartInDir": dir, "unicodeText": "*Unsupported*"});
            v.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        }
        To::Uri(uri) => {
            let fields = json!({"runProgramElevationLevel": 0, "operationType": 2, "openUri": uri, "unicodeText": "*Unsupported*"});
            v.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        }
    }
    if m.alone {
        v["condition"] = json!("alone");
    }
    let text = matches!(m.to, To::Text(_));
    if m.single() {
        return (if text { "remapKeysToText" } else { "remapKeys" }, "inProcess", v);
    }
    let kind = if m.app.is_empty() { "global" } else { "appSpecific" };
    if !m.app.is_empty() {
        v["targetApp"] = json!(m.app.to_lowercase());
    }
    (if text { "remapShortcutsToText" } else { "remapShortcuts" }, kind, v)
}

fn kind_of(to: &To) -> (i64, &'static str) {
    match to {
        To::Keys(_) => (0, "RemapShortcut"),
        To::Program { .. } => (1, "RunProgram"),
        To::Uri(_) => (2, "OpenUri"),
        To::Text(_) => (3, "RemapText"),
    }
}

/// `ShortcutKeyMapping` of the editor, over what it already had.
fn write_editor(m: &Mapping, old: &Value) -> Value {
    let mut v = if old.is_object() { old.clone() } else { json!({}) };
    let (mut keys, mut txt, mut path, mut args, mut dir, mut elevation, mut running, mut window, mut uri) = (String::new(), "", "", "", "", 0, 0, 0, "");
    match &m.to {
        To::Keys(k) => keys = join(k),
        To::Text(t) => txt = t,
        To::Uri(u) => uri = u,
        To::Program { path: p, args: a, dir: d, elevation: e, running: r, window: w } => (path, args, dir, elevation, running, window) = (p, a, d, *e, *r, *w),
    }
    let fields = json!({"OriginalKeys": join(&m.from), "TargetKeys": keys, "TargetApp": m.app, "OperationType": kind_of(&m.to).0, "ExactMatch": m.exact, "TargetText": txt,
        "ProgramPath": path, "ProgramArgs": args, "StartInDirectory": dir, "Elevation": elevation, "IfRunningAction": running, "Visibility": window, "UriToOpen": uri,
        "Condition": m.alone as i64});
    v.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    v
}

fn read_editor(v: &Value) -> Option<Mapping> {
    let from = split(v["OriginalKeys"].as_str()?)?;
    let to = match number(v, "OperationType") {
        1 => To::Program { path: text(v, "ProgramPath"), args: text(v, "ProgramArgs"), dir: text(v, "StartInDirectory"), elevation: number(v, "Elevation"), running: number(v, "IfRunningAction"), window: number(v, "Visibility") },
        2 => To::Uri(text(v, "UriToOpen")),
        3 => To::Text(text(v, "TargetText")),
        _ => To::Keys(split(v["TargetKeys"].as_str()?)?),
    };
    let single = from.len() == 1;
    Some(Mapping { to, app: if single { String::new() } else { text(v, "TargetApp").to_lowercase() }, exact: !single && v["ExactMatch"] == true, alone: single && number(v, "Condition") == 1, from })
}

fn profiles(setting: &Value) -> Vec<String> {
    setting["Profiles"].as_array().into_iter().flatten().filter_map(|p| Some(p.as_str()?.to_string())).collect()
}
fn mine(setting: &Value, profile: &str) -> bool {
    let p = profiles(setting);
    p.is_empty() || p.iter().any(|p| p.eq_ignore_ascii_case(profile))
}

fn same_trigger(a: &Mapping, b: &Mapping) -> bool {
    a.from == b.from && a.app == b.app && a.alone == b.alone
}

/// Everything there is: what the configuration applies, plus what the editor keeps disabled.
pub fn load(file: &Value, editor: &Value, profile: &str, mut new_id: impl FnMut() -> String) -> Vec<Entry> {
    let mut lines: Vec<Mapping> = vec![];
    for (section, kind) in SECTIONS {
        for v in file[section][kind].as_array().into_iter().flatten() {
            // Only the first of a repeated trigger is applied.
            if let Some(m) = read_line(section, kind, v).filter(|m| !lines.iter().any(|o| same_trigger(o, m))) {
                lines.push(m);
            }
        }
    }
    let empty = Map::new();
    let known: Vec<(&String, Mapping)> = editor["ShortcutSettingsDictionary"].as_object().unwrap_or(&empty).iter()
        .filter(|(_, s)| mine(s, profile))
        .filter_map(|(id, s)| Some((id, read_editor(&s["Shortcut"])?)))
        .collect();
    let mut used = vec![false; known.len()];
    let mut all: Vec<Entry> = lines.into_iter().map(|m| {
        let find = |exact: bool| (0..known.len()).find(|&i| !used[i] && if exact { known[i].1 == m } else { same_trigger(&known[i].1, &m) });
        let id = match find(true).or_else(|| find(false)) {
            Some(i) => {
                used[i] = true;
                known[i].0.clone()
            }
            None => new_id(),
        };
        Entry { m, active: true, ids: vec![id] }
    }).collect();
    all.extend(known.iter().zip(&used).filter(|(_, used)| !**used).map(|((id, m), _)| Entry { m: m.clone(), active: false, ids: vec![(*id).clone()] }));
    combine(all)
}

/// Both sides of a modifier doing the same are shown as one.
fn combine(mut all: Vec<Entry>) -> Vec<Entry> {
    for (left, right, both) in [(0x5B, 0x5C, WIN), (0xA2, 0xA3, 0x11), (0xA4, 0xA5, 0x12), (0xA0, 0xA1, 0x10)] {
        let pairs: Vec<usize> = (0..all.len()).filter(|&i| all[i].m.from == [left]).collect();
        for i in pairs.into_iter().rev() {
            let (m, active) = (&all[i].m, all[i].active);
            if m.to == To::Keys(vec![both]) {
                continue;
            }
            let twin = Mapping { from: vec![right], ..m.clone() };
            let Some(j) = all.iter().position(|e| e.active == active && e.m == twin) else { continue };
            let other = all[j].ids.clone();
            all[i].m.from = vec![both];
            all[i].ids.extend(other);
            all.remove(j);
        }
    }
    all
}

/// Writes the active ones into the configuration. Lines it cannot understand are kept.
pub fn save_config(entries: &[Entry], file: &mut Value) {
    if !file.is_object() {
        *file = json!({});
    }
    let lines: Vec<_> = entries.iter().filter(|e| e.active).flat_map(|e| e.m.expand()).map(|m| write_line(&m)).collect();
    for (section, kind) in SECTIONS {
        let old = file[section][kind].as_array().cloned().unwrap_or_default();
        let mut list: Vec<Value> = lines.iter().filter(|(s, k, _)| (*s, *k) == (section, kind)).map(|l| l.2.clone()).collect();
        list.extend(old.into_iter().filter(|v| read_line(section, kind, v).is_none()));
        if !file[section].is_object() {
            file[section] = json!({});
        }
        file[section][kind] = Value::Array(list);
    }
}

/// Writes `editorSettings.json`. `entries` get the ids they were missing.
pub fn save_editor(entries: &mut [Entry], editor: &mut Value, profile: &str, mut new_id: impl FnMut() -> String) {
    if !editor.is_object() {
        *editor = json!({});
    }
    let mut dict = editor["ShortcutSettingsDictionary"].as_object().cloned().unwrap_or_default();
    // What was shown and is gone has been deleted. What could not be read was never shown.
    let shown: Vec<String> = dict.iter().filter(|(_, s)| mine(s, profile) && read_editor(&s["Shortcut"]).is_some()).map(|(id, _)| id.clone()).collect();
    for id in shown.iter().filter(|id| !entries.iter().any(|e| e.ids.contains(id))) {
        let others: Vec<String> = profiles(&dict[id]).into_iter().filter(|p| !p.eq_ignore_ascii_case(profile)).collect();
        if others.is_empty() {
            dict.shift_remove(id);
        } else {
            dict[id]["Profiles"] = json!(others);
        }
    }
    for e in entries {
        let lines = e.m.expand();
        e.ids.truncate(lines.len());
        e.ids.resize_with(lines.len(), &mut new_id);
        for (m, id) in lines.iter().zip(&e.ids) {
            let old = dict.get(id).cloned().unwrap_or(Value::Null);
            let mut of = profiles(&old);
            if !of.iter().any(|p| p.eq_ignore_ascii_case(profile)) {
                of.push(profile.into());
            }
            let mut setting = if old.is_object() { old.clone() } else { json!({}) };
            setting["Id"] = json!(id);
            setting["Shortcut"] = write_editor(m, &old["Shortcut"]);
            setting["Profiles"] = json!(of);
            setting["IsActive"] = json!(e.active);
            dict.insert(id.clone(), setting);
        }
    }
    let (mut by_type, mut by_profile) = (Map::new(), Map::new());
    let push = |map: &mut Map<String, Value>, key: &str, id: &str| {
        map.entry(key).or_insert_with(|| json!([])).as_array_mut().unwrap().push(json!(id));
    };
    for (id, s) in &dict {
        let kind = ["RemapShortcut", "RunProgram", "OpenUri", "RemapText"].get(number(&s["Shortcut"], "OperationType") as usize);
        if let Some(kind) = kind {
            push(&mut by_type, kind, id);
        }
        for p in profiles(s) {
            push(&mut by_profile, &p, id);
        }
    }
    editor["ShortcutSettingsDictionary"] = Value::Object(dict);
    editor["ProfileDictionary"] = Value::Object(by_profile);
    editor["ShortcutsByOperationType"] = Value::Object(by_type);
    editor["ActiveProfile"] = json!(profile);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    NoKeys,
    NoTarget,
    ModifiersOnly,
    NoModifier,
    RepeatedModifier,
    TooLong,
    DisableInShortcut,
    WinL,
    CtrlAltDel,
    Duplicate,
    ConflictingModifier,
    Itself,
    NoText,
    NoUri,
    NoProgram,
    NeedsShortcut,
}

fn check_keys(keys: &[u32]) -> Result<(), Problem> {
    use Problem::*;
    if keys.len() < 2 {
        return Ok(());
    }
    if keys.contains(&DISABLED) {
        return Err(DisableInShortcut);
    }
    let mods: Vec<usize> = keys.iter().filter_map(|&k| Some(keys::modifier(k)?.0)).collect();
    let actions = keys.len() - mods.len();
    if (0..4).any(|i| mods.iter().filter(|&&m| m == i).count() > 1) {
        return Err(RepeatedModifier);
    }
    if actions == 0 {
        return Err(ModifiersOnly);
    }
    if mods.is_empty() {
        return Err(NoModifier);
    }
    // Two keys after the modifiers are a chord.
    if actions > 2 {
        return Err(TooLong);
    }
    let s = Shortcut::new(keys);
    let has = |i: usize| s.mods[i] != Side::None;
    if has(0) && [s.action, s.second].contains(&0x4C) {
        return Err(WinL);
    }
    if !has(0) && has(1) && has(2) && !has(3) && s.action & !keys::NUMPAD == 0x2E {
        return Err(CtrlAltDel);
    }
    Ok(())
}

/// How two triggers of the same program collide.
fn overlap(a: &[u32], b: &[u32]) -> Option<Problem> {
    let (conflict, duplicate) = (Some(Problem::ConflictingModifier), Some(Problem::Duplicate));
    if a == b {
        return duplicate;
    }
    match (a, b) {
        ([x], [y]) => {
            let ((i, s), (j, t)) = (keys::modifier(*x)?, keys::modifier(*y)?);
            (i == j && (s == Side::Both || t == Side::Both)).then_some(Problem::ConflictingModifier)
        }
        _ if a.len() > 1 && b.len() > 1 => {
            let (x, y) = (Shortcut::new(a), Shortcut::new(b));
            let compatible = (0..4).all(|i| x.mods[i] == y.mods[i] || (x.mods[i] == Side::Both && y.mods[i] != Side::None) || (y.mods[i] == Side::Both && x.mods[i] != Side::None));
            if (x.action, x.second) == (y.action, y.second) && compatible { conflict } else { None }
        }
        _ => None,
    }
}

/// Whether `m` can be added to `entries`, where `skip` is the one it replaces.
pub fn validate(m: &Mapping, entries: &[Entry], skip: Option<usize>) -> Result<(), Problem> {
    use Problem::*;
    if m.from.is_empty() || m.from == [DISABLED] {
        return Err(NoKeys);
    }
    check_keys(&m.from)?;
    match &m.to {
        To::Keys(k) if k.is_empty() => return Err(NoTarget),
        To::Keys(k) => {
            check_keys(k)?;
            let generic = |a: u32, b: u32| keys::modifier(a).zip(keys::modifier(b)).is_some_and(|((i, s), (j, t))| i == j && (s == Side::Both || t == Side::Both));
            if canon(k) == canon(&m.from) || matches!((&m.from[..], &k[..]), ([a], [b]) if generic(*a, *b)) {
                return Err(Itself);
            }
        }
        To::Text(t) if t.is_empty() => return Err(NoText),
        To::Uri(u) if u.trim().is_empty() => return Err(NoUri),
        To::Program { path, .. } if path.trim().is_empty() => return Err(NoProgram),
        To::Uri(_) | To::Program { .. } if m.single() => return Err(NeedsShortcut),
        _ => {}
    }
    let from = canon(&m.from);
    let others = entries.iter().enumerate().filter(|(i, e)| Some(*i) != skip && e.active && e.m.app.eq_ignore_ascii_case(&m.app) && e.m.alone == m.alone);
    others.filter_map(|(_, e)| overlap(&from, &e.m.from)).next().map_or(Ok(()), Err)
}

/// Keys that were remapped and that no other key or shortcut produces any more.
pub fn orphans(entries: &[Entry]) -> Vec<u32> {
    let active = || entries.iter().filter(|e| e.active);
    let produced: Vec<u32> = active().filter_map(|e| match &e.m.to { To::Keys(k) if k.len() == 1 => Some(k[0]), _ => None }).collect();
    let mut out: Vec<u32> = active().filter(|e| e.m.single() && !e.m.alone).map(|e| e.m.from[0]).filter(|k| !produced.contains(k)).collect();
    out.sort_unstable();
    out.dedup();
    out
}
