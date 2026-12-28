//! Environment variables and the profiles of PowerToys' editor. A profile's variables are written
//! over the user's; what they displace is kept as `NAME_PowerToys_Profile` until it is turned off.
//! The registry is reached only through `Env`, so that everything here is tested on a fake one.
use serde_json::{Value, json};
use std::{io, path::Path};

const MAX_NAME: usize = 259;
const MAX_TOTAL: usize = 32766;

/// The variables of the user and of the computer, as stored: not expanded.
pub trait Env {
    fn all(&self, system: bool) -> Vec<(String, String)>;
    fn set(&mut self, system: bool, name: &str, value: &str) -> io::Result<()>;
    fn delete(&mut self, system: bool, name: &str) -> io::Result<()>;
    /// Tells running programs that the environment changed.
    fn notify(&mut self);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Var {
    pub name: String,
    pub value: String,
}

impl Var {
    pub fn new(name: &str, value: &str) -> Var {
        Var { name: name.into(), value: value.into() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// The second value is PowerToys' `ApplyToSystem`, only carried along.
    pub variables: Vec<(Var, bool)>,
}

pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Variables whose value is a list separated by semicolons.
pub fn is_list(name: &str) -> bool {
    ["_NT_ALT_SYMBOL_PATH", "_NT_SYMBOL_PATH", "_NT_SYMCACHE_PATH", "PATH", "PATHEXT", "PSMODULEPATH"].iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Also the rule for the names of profiles. `limit` is for names typed by the user.
pub fn valid_name(name: &str, limit: bool) -> bool {
    !name.trim().is_empty() && name == name.trim() && !name.contains('=') && !name.chars().any(char::is_control) && !(limit && name.encode_utf16().count() > MAX_NAME)
}

fn valid(name: &str, value: &str, limit: bool) -> bool {
    valid_name(name, limit) && !value.contains('\0') && name.encode_utf16().count() + 1 + value.encode_utf16().count() <= MAX_TOTAL
}

pub fn valid_variable(v: &Var) -> bool {
    valid(&v.name, &v.value, true)
}

pub fn backup_name(name: &str, profile: &str) -> String {
    format!("{name}_PowerToys_{profile}")
}

/// Where a variable is now: the user's wins. (in the computer's set, value)
pub fn existing(env: &dyn Env, name: &str) -> Option<(bool, String)> {
    [false, true].into_iter().find_map(|system| env.all(system).into_iter().find(|v| same(&v.0, name)).map(|v| (system, v.1)))
}

fn user_value(env: &dyn Env, name: &str) -> Option<String> {
    existing(env, name).filter(|e| !e.0).map(|e| e.1)
}

impl Profile {
    pub fn applicable(&self, env: &dyn Env) -> bool {
        valid_name(&self.name, true) && self.variables.iter().all(|(v, _)| {
            valid_variable(v) && user_value(env, &v.name).is_none_or(|old| valid(&backup_name(&v.name, &self.name), &old, false))
        })
    }

    pub fn applied(&self, env: &dyn Env) -> bool {
        self.enabled && self.applicable(env) && self.variables.iter().all(|(v, _)| user_value(env, &v.name).as_deref() == Some(v.value.as_str()))
    }

    pub fn apply(&self, env: &mut dyn Env) -> io::Result<()> {
        for (v, _) in &self.variables {
            if let Some(old) = user_value(env, &v.name) {
                env.set(false, &backup_name(&v.name, &self.name), &old)?;
            }
            env.set(false, &v.name, &v.value)?;
        }
        env.notify();
        Ok(())
    }

    /// Removes one of its variables, bringing back what it displaced.
    pub fn unapply_variable(&self, env: &mut dyn Env, name: &str) -> io::Result<()> {
        env.delete(false, name)?;
        let backup = backup_name(name, &self.name);
        if let Some((system, old)) = existing(env, &backup) {
            env.delete(system, &backup)?;
            env.set(false, name, &old)?;
        }
        Ok(())
    }

    pub fn unapply(&self, env: &mut dyn Env) -> io::Result<()> {
        self.variables.iter().try_for_each(|(v, _)| self.unapply_variable(env, &v.name))?;
        env.notify();
        Ok(())
    }
}

/// Writes an edited variable. `original` is what it was, None for a new one; `profile` is the
/// applied profile it belongs to.
pub fn write_variable(env: &mut dyn Env, system: bool, original: Option<&str>, edited: &Var, profile: Option<&Profile>) -> io::Result<()> {
    if let Some(old) = original.filter(|old| *old != edited.name) {
        match profile {
            Some(p) => p.unapply_variable(env, old)?,
            None => env.delete(system, old)?,
        }
    }
    if let Some(p) = profile
        && let Some(old) = user_value(env, &edited.name)
    {
        let backup = backup_name(&edited.name, &p.name);
        // The first backup holds what was there before the profile.
        if existing(env, &backup).is_none() && original.is_none_or(|o| !same(o, &edited.name)) {
            env.set(false, &backup, &old)?;
        }
    }
    env.set(system, &edited.name, &edited.value)?;
    env.notify();
    Ok(())
}

/// What new programs see, listed as PowerToys does: PATH joined, the user's value over the
/// computer's, the applied profile first.
pub fn applied(profile: Option<&Profile>, user: &[(String, String)], system: &[(String, String)], expand: impl Fn(&str) -> String) -> Vec<(Kind, Var)> {
    let set = |kind, list: Vec<(&String, &String)>| {
        let mut out: Vec<(Kind, Var)> = list.into_iter().map(|(n, v)| (kind, Var::new(n, &expand(v)))).collect();
        out.sort_by_key(|v| v.1.name.to_lowercase());
        out
    };
    let mut all = set(Kind::Profile, profile.map_or(vec![], |p| p.variables.iter().map(|(v, _)| (&v.name, &v.value)).collect()));
    all.extend(set(Kind::User, user.iter().map(|v| (&v.0, &v.1)).collect()));
    all.extend(set(Kind::System, system.iter().map(|v| (&v.0, &v.1)).collect()));
    let path = |all: &[(Kind, Var)], kind| all.iter().position(|v| v.0 == kind && same(&v.1.name, "PATH"));
    if let Some(s) = path(&all, Kind::System) {
        let mut joined = all[s].1.clone();
        if let Some(u) = path(&all, Kind::User) {
            joined.value = format!("{};{}", joined.value, all[u].1.value);
        }
        all.retain(|v| !same(&v.1.name, "PATH"));
        all.push((Kind::Path, joined));
    }
    let mut i = 0;
    while i < all.len() {
        let name = all[i].1.name.clone();
        let other = (!same(&name, "PATH")).then(|| all[i + 1..].iter().position(|v| same(&v.1.name, &name))).flatten();
        if let Some(j) = other {
            let second = all.remove(i + 1 + j);
            all[i] = (Kind::Duplicate, Var::new(&second.1.name, &all[i].1.value));
        }
        i += 1;
    }
    all.sort_by_key(|v| v.0);
    all
}

/// Where a line of the applied list comes from, in the order it is listed.
#[derive(Clone, Copy, PartialEq, PartialOrd, Eq, Ord, Debug)]
pub enum Kind { Path, Duplicate, Profile, User, System }

/// Drops the entries of a PATH that name a folder already listed; the first is kept as written.
pub fn without_duplicates(value: &str, expand: impl Fn(&str) -> String) -> String {
    let mut seen = std::collections::HashSet::new();
    value.split(';').filter(|entry| {
        let e = expand(entry.trim()).replace('/', "\\");
        // A drive's root keeps its backslash.
        let e = if e.len() > 3 { e.strip_suffix('\\').unwrap_or(&e) } else { &e };
        seen.insert(e.to_lowercase())
    }).collect::<Vec<_>>().join(";")
}

pub fn read_profiles(path: &Path) -> io::Result<Vec<Profile>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let doc: Vec<Value> = serde_json::from_str(text.trim_start_matches('\u{FEFF}'))?;
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    Ok(doc.iter().filter(|p| p.is_object()).map(|p| Profile {
        id: text(p, "Id"),
        name: text(p, "Name"),
        enabled: p["IsEnabled"].as_bool().unwrap_or(false),
        variables: p["Variables"].as_array().into_iter().flatten()
            .map(|v| (Var::new(&text(v, "Name"), &text(v, "Values")), v["ApplyToSystem"].as_bool().unwrap_or(false))).collect(),
    }).collect())
}

pub fn profiles_json(profiles: &[Profile]) -> String {
    let doc: Vec<Value> = profiles.iter().map(|p| json!({
        "IsEnabled": p.enabled,
        "Id": p.id,
        "Name": p.name,
        "Variables": p.variables.iter().map(|(v, s)| json!({"Name": v.name, "Values": v.value, "ApplyToSystem": s})).collect::<Vec<_>>(),
        "Valid": valid_name(&p.name, true),
    })).collect();
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

pub fn write_profiles(path: &Path, profiles: &[Profile]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, profiles_json(profiles))
}

#[cfg(test)]
pub mod fake {
    use super::Env;
    use std::{io, collections::BTreeMap};

    #[derive(Default)]
    pub struct Memory {
        pub user: BTreeMap<String, String>,
        pub system: BTreeMap<String, String>,
        pub notified: usize,
        /// The computer's variables cannot be written, as without elevation.
        pub locked: bool,
    }

    impl Memory {
        pub fn of(user: &[(&str, &str)], system: &[(&str, &str)]) -> Memory {
            let map = |l: &[(&str, &str)]| l.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
            Memory { user: map(user), system: map(system), ..Default::default() }
        }
        fn set_of(&mut self, system: bool) -> io::Result<&mut BTreeMap<String, String>> {
            if system && self.locked {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(if system { &mut self.system } else { &mut self.user })
        }
    }

    impl Env for Memory {
        fn all(&self, system: bool) -> Vec<(String, String)> {
            let set = if system { &self.system } else { &self.user };
            set.iter().map(|(n, v)| (n.clone(), v.clone())).collect()
        }
        fn set(&mut self, system: bool, name: &str, value: &str) -> io::Result<()> {
            let set = self.set_of(system)?;
            set.retain(|n, _| !super::same(n, name));
            set.insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&mut self, system: bool, name: &str) -> io::Result<()> {
            self.set_of(system)?.retain(|n, _| !super::same(n, name));
            Ok(())
        }
        fn notify(&mut self) {
            self.notified += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::Memory, *};

    fn profile(vars: &[(&str, &str)]) -> Profile {
        Profile { id: "1".into(), name: "Work".into(), enabled: true, variables: vars.iter().map(|(n, v)| (Var::new(n, v), false)).collect() }
    }

    fn user(env: &Memory) -> Vec<(&str, &str)> {
        env.user.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect()
    }

    #[test]
    fn a_profile_backs_up_what_it_replaces_and_brings_it_back() {
        let mut env = Memory::of(&[("JAVA_HOME", "old"), ("KEEP", "k")], &[("OS", "Windows_NT")]);
        let p = profile(&[("java_home", "new"), ("EXTRA", "%x%")]);
        assert!(p.applicable(&env) && !p.applied(&env));
        p.apply(&mut env).unwrap();
        assert_eq!(user(&env), [("EXTRA", "%x%"), ("KEEP", "k"), ("java_home", "new"), ("java_home_PowerToys_Work", "old")]);
        assert!(p.applied(&env) && env.notified == 1);
        p.unapply(&mut env).unwrap();
        assert_eq!(user(&env), [("KEEP", "k"), ("java_home", "old")]);
        // The computer's own are never touched.
        assert_eq!(env.system.len(), 1);
    }

    #[test]
    fn editing_an_applied_profile_keeps_the_original_backup() {
        let mut env = Memory::of(&[("A", "mine"), ("B", "other")], &[]);
        let mut p = profile(&[("A", "theirs")]);
        p.apply(&mut env).unwrap();
        write_variable(&mut env, false, Some("A"), &Var::new("A", "again"), Some(&p)).unwrap();
        assert_eq!((env.user["A"].as_str(), env.user["A_PowerToys_Work"].as_str()), ("again", "mine"));
        // Renamed: the old name gets its value back and the new one is backed up.
        write_variable(&mut env, false, Some("A"), &Var::new("B", "third"), Some(&p)).unwrap();
        p.variables = vec![(Var::new("B", "third"), false)];
        assert_eq!(user(&env), [("A", "mine"), ("B", "third"), ("B_PowerToys_Work", "other")]);
        p.unapply(&mut env).unwrap();
        assert_eq!(user(&env), [("A", "mine"), ("B", "other")]);
    }

    #[test]
    fn plain_variables_are_renamed_in_their_own_set() {
        let mut env = Memory::of(&[], &[("OLD", "v")]);
        write_variable(&mut env, true, Some("OLD"), &Var::new("NEW", "w"), None).unwrap();
        assert_eq!(env.all(true), [("NEW".to_string(), "w".to_string())]);
        env.locked = true;
        assert!(write_variable(&mut env, true, None, &Var::new("X", "1"), None).is_err());
    }

    #[test]
    fn names_and_lengths_are_checked() {
        for bad in ["", "  ", " a", "a ", "a=b", "a\tb"] {
            assert!(!valid_name(bad, true), "{bad:?}");
        }
        assert!(valid_name(&"n".repeat(259), true) && !valid_name(&"n".repeat(260), true) && valid_name(&"n".repeat(260), false));
        assert!(valid_variable(&Var::new("A", &"v".repeat(32764))) && !valid_variable(&Var::new("A", &"v".repeat(32765))));
        assert!(!valid_variable(&Var::new("A", "a\0b")));
        assert!(is_list("Path") && is_list("PSModulePath") && !is_list("TEMP"));
        // The backup of a value at the limit would not fit.
        let env = Memory::of(&[("A", &"v".repeat(32764))], &[]);
        assert!(!profile(&[("A", "x")]).applicable(&env));
    }

    #[test]
    fn repeated_folders_are_dropped_keeping_the_first() {
        let plain = |s: &str| s.to_string();
        for (value, expected) in [
            ("", ""),
            (";C:\\Tools;;c:\\tools;", ";C:\\Tools"),
            (" C:\\Tools ;C:\\Tools;C:\\Other ", " C:\\Tools ;C:\\Other "),
            (r"C:\Tools;C:\Windows;c:\tools;C:\Program Files;C:\WINDOWS", r"C:\Tools;C:\Windows;C:\Program Files"),
            (r"C:\Tools\;C:/Tools;C:\Other", r"C:\Tools\;C:\Other"),
        ] {
            assert_eq!(without_duplicates(value, plain), expected);
        }
        let expand = |s: &str| match s { "%ROOT%" => r"C:\Tools\".into(), "%SECOND%" => r"c:\tools".into(), s => s.to_string() };
        assert_eq!(without_duplicates(r" %ROOT% ;c:/TOOLS/; C:\Other\ ;%SECOND%;;;", expand), r" %ROOT% ; C:\Other\ ;");
    }

    #[test]
    fn the_applied_list_joins_path_and_lets_the_user_win() {
        let pairs = |l: &[(&str, &str)]| l.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect::<Vec<_>>();
        let p = profile(&[("Z", "%r%"), ("TEMP", "p")]);
        let list = applied(Some(&p), &pairs(&[("TEMP", "u"), ("Path", "u1"), ("A", "1")]), &pairs(&[("PATH", "s1"), ("temp", "s"), ("OS", "nt")]), |s| s.replace("%r%", "R"));
        let got: Vec<(Kind, &str, &str)> = list.iter().map(|(k, v)| (*k, v.name.as_str(), v.value.as_str())).collect();
        assert_eq!(got, [(Kind::Path, "PATH", "s1;u1"), (Kind::Duplicate, "TEMP", "p"), (Kind::Profile, "Z", "R"), (Kind::User, "A", "1"), (Kind::System, "OS", "nt"), (Kind::System, "temp", "s")]);
    }

    #[test]
    fn profiles_keep_powertoys_format() {
        let dir = std::env::temp_dir().join(format!("toysrust-env-{}", std::process::id()));
        let path = dir.join("EnvironmentVariables").join("profiles.json");
        assert_eq!(read_profiles(&path).unwrap(), []);
        let mut p = profile(&[("PATH", r"%ROOT%\bin;;C:\Tools;"), ("SECOND", "raw")]);
        p.variables[0].1 = true;
        write_profiles(&path, &[p.clone()]).unwrap();
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys(&doc[0]), ["IsEnabled", "Id", "Name", "Variables", "Valid"]);
        assert_eq!(keys(&doc[0]["Variables"][0]), ["Name", "Values", "ApplyToSystem"]);
        assert_eq!(read_profiles(&path).unwrap(), [p]);
        std::fs::write(&path, r#"[{"Name":"Missing","Future":1},null]"#).unwrap();
        assert_eq!(read_profiles(&path).unwrap(), [Profile { name: "Missing".into(), ..Default::default() }]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
