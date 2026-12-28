//! The Windows Terminal plugin: its profiles.
use super::{Action, Icon, Item, Verb, matcher, plugins::extra};
use crate::app::tr;
use serde_json::Value;

/// An installed Windows Terminal.
#[derive(Clone, Default)]
pub struct Terminal {
    pub name: String,
    pub aumid: String,
    /// Its `settings.json`.
    pub settings: String,
}

/// Windows Terminal keeps comments in its settings.
pub fn strip_comments(text: &str) -> String {
    let (mut out, mut chars, mut quoted) = (String::with_capacity(text.len()), text.chars().peekable(), false);
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            quoted = c != '"';
        } else if c == '/' && chars.peek() == Some(&'/') {
            while chars.peek().is_some_and(|&c| c != '\n') {
                chars.next();
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for c in chars.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
        } else {
            out.push(c);
            quoted = c == '"';
        }
    }
    out
}

/// (name, hidden) of each profile of a `settings.json`.
pub fn profiles(text: &str) -> Vec<(String, bool)> {
    let doc: Value = serde_json::from_str(&strip_comments(text.trim_start_matches('\u{FEFF}'))).unwrap_or_default();
    let list = if doc["profiles"].is_array() { &doc["profiles"] } else { &doc["profiles"]["list"] };
    list.as_array().into_iter().flatten().filter_map(|p| Some((p["name"].as_str()?.to_string(), p["hidden"] == true))).collect()
}

/// The command line that opens a profile.
pub fn arguments(profile: &str, new_tab: bool, quake: bool) -> String {
    let prefix = if quake { "--window _quake " } else if new_tab { "--window 0 nt " } else { "" };
    // Terminal takes a bare `;` as the start of another command.
    format!("{prefix}--profile \"{}\"", profile.replace('"', "\\\"").replace(';', "\\;"))
}

pub fn query(search: &str, terminals: &[Terminal], new_tab: bool, quake: bool, hidden: bool) -> Vec<Item> {
    let mut out = vec![];
    for t in terminals {
        for (name, is_hidden) in profiles(&t.settings) {
            let score = matcher::score(search, &name);
            if (is_hidden && !hidden) || (score == 0 && !search.is_empty()) {
                continue;
            }
            let args = arguments(&name, new_tab, quake);
            let mut item = Item::new(name, t.name.clone(), "WindowsTerminal", score, Action::Activate { aumid: t.aumid.clone(), args: args.clone() });
            let package = format!("shell:AppsFolder\\{}", t.aumid);
            item.icon = Icon::Shell(package.clone());
            item.menu = vec![extra('\u{E7EF}', tr("Run as administrator (Ctrl+Shift+Enter)", "Ejecutar como administrador (Ctrl+Mayús+Intro)"), (13, true, true), Action::run(package, args, Verb::Admin))];
            out.push(item);
        }
    }
    out.sort_by(|a, b| a.title.cmp(&b.title));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_profiles_and_opens_them() {
        let settings = "\u{FEFF}{ // c\n \"profiles\": {\"list\": [{\"name\": \"PowerShell\"}, {\"name\": \"a;b\", \"hidden\": true}]} }";
        assert_eq!(profiles(settings), [("PowerShell".to_string(), false), ("a;b".to_string(), true)]);
        let all = [Terminal { name: "Windows Terminal".into(), aumid: "x!App".into(), settings: settings.into() }];
        assert_eq!(query("", &all, false, false, false).len(), 1);
        assert_eq!(query("", &all, false, false, true).len(), 2);
        assert_eq!(arguments("a;b", true, false), "--window 0 nt --profile \"a\\;b\"");
        assert_eq!(arguments("x", true, true), "--window _quake --profile \"x\"");
    }
}
