//! The VS Code Workspaces plugin: the folders, workspaces and SSH machines VS Code remembers.
use super::{Action, Icon, Item, Verb, plugins::{console, extra, file_name}, terminal::strip_comments};
use crate::app::tr;
use serde_json::Value;
use std::collections::HashSet;

/// What one installed VS Code has on disk.
#[derive(Clone, Default)]
pub struct Source {
    pub exe: String,
    /// `storage.json` and the recently-opened values of its databases.
    pub lists: Vec<String>,
    /// The file named by `remote.SSH.configFile`.
    pub ssh: String,
}

/// (folder of `%APPDATA%`, executable) of the launcher script in a `bin` folder of the path.
pub fn edition(script: &str) -> Option<(&'static str, &'static str)> {
    let name = match script.to_ascii_lowercase().as_str() {
        "code" => "Code",
        "code-insiders" => "Code - Insiders",
        "code-exploration" => "Code - Exploration",
        "codium" => "VSCodium",
        "codium-insiders" => "VSCodium - Insiders",
        _ => return None,
    };
    Some((name, name))
}

/// The shared storage folder of newer versions, under the user's profile.
pub fn shared_folder(edition: &str) -> &'static str {
    match edition {
        "Code" => ".vscode-shared",
        "Code - Insiders" => ".vscode-insiders-shared",
        "Code - Exploration" => ".vscode-exploration-shared",
        "VSCodium" => ".vscodium-shared",
        _ => ".vscodium-insiders-shared",
    }
}

/// VS Code's settings allow comments and commas before a closing bracket.
fn jsonc(text: &str) -> Value {
    let text = strip_comments(text.trim_start_matches('\u{FEFF}'));
    let (mut out, mut quoted, mut escaped) = (String::with_capacity(text.len()), false, false);
    for c in text.chars() {
        if !quoted && (c == '}' || c == ']') {
            let end = out.trim_end().len();
            if out[..end].ends_with(',') {
                out.remove(end - 1);
            }
        }
        quoted ^= c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        out.push(c);
    }
    serde_json::from_str(&out).unwrap_or_default()
}

/// The `remote.SSH.configFile` of a `settings.json`.
pub fn ssh_config_path(settings: &str) -> Option<String> {
    jsonc(settings)["remote.SSH.configFile"].as_str().filter(|p| !p.is_empty()).map(str::to_string)
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(PartialEq, Debug)]
pub struct Workspace {
    /// The address as VS Code saved it, which is what it is given back.
    pub uri: String,
    /// Path on the computer or machine where it is.
    pub path: String,
    pub file: bool,
    /// None for this computer.
    pub remote: Option<&'static str>,
    pub machine: Option<String>,
}

pub fn parse(uri: &str, authority: Option<&str>, file: bool) -> Option<Workspace> {
    // It goes between quotes on a command line.
    if uri.contains('"') || uri.ends_with('\\') {
        return None;
    }
    let plain = unescape(uri);
    let (scheme, rest) = plain.split_once(':')?;
    let (host, path) = match rest.strip_prefix("//") {
        Some(rest) => rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len())),
        None => ("", rest),
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    let local_file = scheme.eq_ignore_ascii_case("file") && authority.is_none_or(str::is_empty);
    let unc = local_file && !host.is_empty() && !host.eq_ignore_ascii_case("localhost");
    let authority = if local_file { "" } else { authority.unwrap_or(host) };
    let (name, machine) = authority.split_once('+').map_or((authority, None), |(n, m)| (n, Some(m.to_string())));
    let remote = match name {
        "" => None,
        "ssh-remote" => Some("SSH"),
        "wsl" => Some("WSL"),
        "vsonline" => Some("Codespaces"),
        "dev-container" => Some(tr("Dev Container", "Contenedor de desarrollo")),
        "tunnel" => Some("Tunnel"),
        _ => return None,
    };
    let mut path = if unc {
        format!(r"\\{host}{}", path.replace('/', "\\"))
    } else if remote.is_none() {
        path.strip_prefix('/').unwrap_or(path).to_string()
    } else {
        path.to_string()
    };
    // `c:/a` as Windows writes it.
    let bytes = path.as_bytes();
    if bytes.len() > 1 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        path = format!("{}{}", path[..1].to_ascii_uppercase(), path[1..].replace('/', "\\"));
    }
    (!path.is_empty()).then(|| Workspace { uri: uri.into(), path, file, remote, machine })
}

/// The entries of a `storage.json` or of the value in a database.
pub fn entries(text: &str) -> Vec<Workspace> {
    let doc = jsonc(text);
    let list = if doc["openedPathsList"].is_object() { &doc["openedPathsList"] } else { &doc };
    let old = list["workspaces3"].as_array().into_iter().flatten().filter_map(|u| parse(u.as_str()?, None, false));
    let new = list["entries"].as_array().into_iter().flatten().filter_map(|e| {
        let workspace = e["workspace"]["configPath"].as_str();
        parse(workspace.or_else(|| e["folderUri"].as_str())?, e["remoteAuthority"].as_str(), workspace.is_some())
    });
    old.chain(new).collect()
}

/// (host, host name, user) of each `Host` block.
pub fn ssh_hosts(text: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = vec![];
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once([' ', '\t', '=']) else { continue };
        let value = value.trim_start_matches([' ', '\t', '=']).trim_matches('"').to_string();
        if key.eq_ignore_ascii_case("Host") {
            out.push((value, String::new(), String::new()));
        } else if let Some(last) = out.last_mut() {
            if key.eq_ignore_ascii_case("HostName") {
                last.1 = value;
            } else if key.eq_ignore_ascii_case("User") {
                last.2 = value;
            }
        }
    }
    // Patterns are not machines.
    out.retain(|h| !h.0.contains(['*', '?', '"', ' ']));
    out
}

/// PowerToys' order: titles close to what is typed first.
fn score(title: &str, search: &str, machine: bool) -> i32 {
    let title = title.to_lowercase();
    let typed: HashSet<char> = search.to_lowercase().chars().collect();
    let common: HashSet<char> = title.chars().filter(|c| typed.contains(c)).collect();
    let (length, common) = (search.chars().count() as i32, common.len() as i32);
    let shared = common * length;
    let apart = ((title.chars().count() as i32 - shared) as f64 * length as f64 * 0.7).round() as i32;
    100 - apart + shared + if machine { shared * 2 } else { 0 }
}

pub fn query(search: &str, sources: &[Source], exists: &dyn Fn(&str) -> bool) -> Vec<Item> {
    let wanted = search.to_lowercase();
    let mut seen = HashSet::new();
    let mut out = vec![];
    let start = |exe: &str, args: String| Action::run(exe, args, Verb::Open);
    for source in sources {
        for w in source.lists.iter().flat_map(|l| entries(l)) {
            if !seen.insert((source.exe.clone(), w.file, w.uri.clone())) || (w.remote.is_none() && !exists(&w.path)) {
                continue;
            }
            let leaf = file_name(&w.path.replace('/', "\\")).trim_end_matches(':').to_string();
            let mut title = leaf.replace(".code-workspace", &format!(" ({})", tr("Workspace", "Espacio de trabajo")));
            let sub = match (w.file, w.remote) {
                (true, None) => tr("Workspace", "Espacio de trabajo").to_string(),
                (false, None) => tr("Project folder", "Carpeta de proyecto").to_string(),
                (true, Some(remote)) => format!("{} {remote}", tr("Workspace in", "Espacio de trabajo en")),
                (false, Some(remote)) => format!("{} {remote}", tr("Project folder in", "Carpeta de proyecto en")),
            };
            if let Some(remote) = w.remote {
                if let Some(machine) = &w.machine {
                    title = format!("{title} - {machine}");
                }
                title = format!("{title} ({remote})");
            }
            if !title.to_lowercase().contains(&wanted) {
                continue;
            }
            let flag = if w.file { "--file-uri" } else { "--folder-uri" };
            let mut item = Item::new(title.clone(), format!("{sub}: {}", w.path), "code", score(&title, search, false), start(&source.exe, format!("{flag} \"{}\"", w.uri)));
            item.icon = Icon::Shell(source.exe.clone());
            item.menu = vec![
                extra('\u{E8C8}', tr("Copy path (Ctrl+C)", "Copiar la ruta (Ctrl+C)"), (b'C' as u16, true, false), Action::Copy(w.path.clone())),
                extra('\u{EC50}', tr("Open in Explorer (Ctrl+Shift+F)", "Abrir en el Explorador (Ctrl+Mayús+F)"), (b'F' as u16, true, true), Action::run("explorer.exe", format!("\"{}\"", w.path), Verb::Open)),
                console(&w.path),
            ];
            out.push(item);
        }
        for (host, name, user) in ssh_hosts(&source.ssh) {
            let title = if name.is_empty() || user.is_empty() { host.clone() } else { format!("{host} [{user}@{name}]") };
            if !seen.insert((source.exe.clone(), false, format!("ssh\0{title}"))) || !title.to_lowercase().contains(&wanted) {
                continue;
            }
            let args = format!("--new-window --enable-proposed-api ms-vscode-remote.remote-ssh --remote ssh-remote+\"{host}\"");
            let mut item = Item::new(title.clone(), tr("SSH remote machine", "Equipo remoto SSH"), "code", score(&title, search, true), start(&source.exe, args));
            item.icon = Icon::Shell(source.exe.clone());
            out.push(item);
        }
    }
    if search.trim().is_empty() {
        out.sort_by(|a, b| a.title.cmp(&b.title));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_vs_code_remembers() {
        let w = parse("file:///c%3A/src/my%20app", None, false).unwrap();
        assert_eq!((w.path.as_str(), w.remote), (r"C:\src\my app", None));
        assert_eq!(parse("file://server/share/a", None, false).unwrap().path, r"\\server\share\a");
        let w = parse("vscode-remote://ssh-remote%2Bbox/home/me/x", None, false).unwrap();
        assert_eq!((w.path.as_str(), w.remote, w.machine.as_deref()), ("/home/me/x", Some("SSH"), Some("box")));
        assert!(parse("file:///c:/a\" --evil", None, false).is_none() && parse("vscode-remote://other+x/a", None, false).is_none());
        let list = r#"{"entries":[{"folderUri":"file:///c%3A/src/app"},{"workspace":{"configPath":"file:///c%3A/src/w.code-workspace"}},{"fileUri":"file:///c%3A/a.txt"}],}"#;
        let source = Source { exe: r"C:\Code.exe".into(), lists: vec![list.into(), format!("{{\"openedPathsList\":{list}}}")], ssh: "Host *\n  User x\nHost box\n  HostName 10.0.0.2\n  User me\n".into() };
        let out = query("", std::slice::from_ref(&source), &|_| true);
        assert_eq!(out.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["app", "box [me@10.0.0.2]", "w (Workspace)"]);
        assert_eq!(out[0].action, Action::run(r"C:\Code.exe", "--folder-uri \"file:///c%3A/src/app\"", Verb::Open));
        assert_eq!((out[0].menu.len(), out[1].menu.len()), (3, 0));
        assert_eq!(query("app", &[source], &|_| true).len(), 1);
        assert_eq!(ssh_config_path("// c\n{\"remote.SSH.configFile\": \"C:\\\\ssh\",}").as_deref(), Some(r"C:\ssh"));
    }
}
