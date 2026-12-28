//! The Windows Search plugin: files and folders from Windows' own index.
use super::{Action, Icon, Item, plugins::{console, extra, file_name, open_folder, run_as}};
use crate::app::tr;

/// Results asked of the index.
pub const MOST: i32 = 30;

/// What is not searched for: separators alone, or with characters no name can have.
pub fn reserved(search: &str) -> bool {
    search.is_empty() || search.chars().all(|c| "/\\$%".contains(c)) || search.contains(['<', '>'])
}

/// The conditions of the SQL query: files only, not hidden, and none of the excluded patterns.
pub fn restrictions(excluded: &[String]) -> String {
    let mut out = String::from("AND scope='file:' AND System.FileAttributes <> SOME BITWISE 2");
    for pattern in excluded.iter().filter(|p| !p.is_empty()) {
        let pattern = pattern.replace('\\', "/").replace('\'', "''");
        out += &if pattern.contains(['*', '?']) {
            let like = pattern.replace('%', "[%]").replace('_', "[_]").replace('*', "%").replace('?', "_");
            format!(" AND System.ItemUrl NOT LIKE '%{like}%' ")
        } else {
            format!(" AND NOT Contains(System.ItemUrl, '{pattern}') ")
        };
    }
    out
}

/// The path of a `System.ItemUrl` such as `file:C:/a/b` or `file://server/share`.
pub fn path_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file:")?;
    Some(rest.replace('/', "\\"))
}

/// The hint that not everything is indexed.
pub fn warning() -> Item {
    let title = tr("Warning: Not all files are indexed.", "Aviso: no todos los archivos están indexados.");
    let sub = tr("Click to go to Windows Search settings to fix.", "Haga clic para abrir la configuración de búsqueda de Windows y corregirlo.");
    Item::new(title, sub, "Warning", 0, Action::open("ms-settings:cortana-windowssearch"))
}

/// (path, name) pairs as results.
pub fn items(found: &[(String, String)], is_dir: impl Fn(&str) -> bool) -> Vec<Item> {
    found
        .iter()
        .map(|(path, name)| {
            let mut item = Item::new(name.clone(), format!("{}: {path}", tr("Search", "Buscar")), "indexer", 0, Action::open(path.clone()));
            item.icon = Icon::Shell(path.clone());
            if is_dir(path) {
                item.text = path.clone();
            }
            let leaf = file_name(path);
            let extension = leaf.rsplit_once('.').map(|e| e.1.to_ascii_lowercase());
            if extension.is_some() {
                item.menu.push(open_folder(path));
            }
            if extension.as_deref().is_some_and(|e| ["exe", "bat", "appref-ms", "lnk"].contains(&e)) {
                item.menu.extend(run_as(&|v| Action::run(path.clone(), "", v)));
            }
            item.menu.push(extra('\u{E8C8}', tr("Copy path (Ctrl+C)", "Copiar la ruta (Ctrl+C)"), (b'C' as u16, true, false), Action::Copy(path.clone())));
            let dir = if extension.is_some() { path.rsplit_once('\\').map_or("", |p| p.0) } else { path };
            item.menu.push(console(dir));
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Verb;

    #[test]
    fn builds_the_query_and_the_results() {
        assert!(reserved("\\\\") && reserved("a<b") && reserved("") && !reserved("a%"));
        let r = restrictions(&["node_modules".into(), r"C:\it's\*".into(), String::new()]);
        assert!(r.ends_with(" AND NOT Contains(System.ItemUrl, 'node_modules')  AND System.ItemUrl NOT LIKE '%C:/it''s/%%' "), "{r}");
        assert_eq!(path_of("file:C:/a/b.txt").as_deref(), Some(r"C:\a\b.txt"));
        assert_eq!(path_of("file://server/share/x").as_deref(), Some(r"\\server\share\x"));
        assert_eq!(path_of("mapi://x"), None);
        let found = [(r"C:\a\run.exe".to_string(), "run.exe".to_string()), (r"C:\a".into(), "a".into())];
        let out = items(&found, |p| p == r"C:\a");
        assert_eq!((out[0].menu.len(), out[1].menu.len(), out[1].text.as_str()), (5, 2, r"C:\a"));
        assert_eq!(out[0].menu[1].action, Action::run(r"C:\a\run.exe", "", Verb::Admin));
    }
}
