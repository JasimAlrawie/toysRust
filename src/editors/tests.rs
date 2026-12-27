//! The windows worked through without a screen, on temporary files only.
//! `cargo test editors -- --ignored` draws them off screen and saves pictures under the target folder.
use super::*;
use crate::settings::Argb;
use std::fs;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("toysrust-editors-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_ui(view: &mut impl View, size: (f32, f32)) -> Ui {
    let mut ui = Ui::new(Theme::plain(true, Argb::rgb(0x4CC2FF))).unwrap();
    (ui.size, ui.motion, ui.now, ui.clipboard) = (size, false, 1000., Clipboard::Local(String::new()));
    ui.pass(view);
    ui
}

fn node(ui: &Ui, name: &str) -> Id {
    let found = ui.nodes.iter().rev().find(|n| n.name == name);
    found.unwrap_or_else(|| panic!("{name}: {:?}", ui.nodes.iter().map(|n| &n.name).collect::<Vec<_>>())).id
}

fn click(ui: &mut Ui, view: &mut impl View, name: &str) {
    let id = node(ui, name);
    ui.click(view, id);
    ui.pass(view);
}

fn write(ui: &mut Ui, view: &mut impl View, name: &str, text: &str) {
    let id = node(ui, name);
    ui.focus_to(view, id, false);
    ui.set_value(view, Ev::SetText(id, text.into()));
    ui.pass(view);
}

fn fits(ui: &Ui, what: &str) {
    // Paths and file contents may be trimmed anywhere.
    let cut: Vec<_> = ui.cut.iter().filter(|t| !t.contains('\\')).collect();
    assert!(cut.is_empty(), "{what}: {cut:?}");
}

fn sample_hosts(dir: &Path) -> (hosts_window::HostsWindow, PathBuf) {
    fs::create_dir_all(dir.join("etc")).unwrap();
    let path = dir.join("etc").join("hosts");
    fs::write(&path, "# Sample\r\n10.0.0.1 alpha.example # first\r\n# 10.0.0.2 beta.example\r\n10.0.0.3 alpha.example\r\n::1 localhost\r\n").unwrap();
    fs::create_dir_all(dir.join("Hosts")).unwrap();
    let settings = serde_json::json!({"properties": {"BackupPath": dir.join("backups")}});
    Store::write(&dir.join("Hosts").join("settings.json"), &settings).unwrap();
    (hosts_window::HostsWindow::new(path.clone(), dir.to_path_buf(), true), path)
}

#[test]
fn hosts_are_edited_and_saved() {
    let dir = temp("hosts");
    let (mut view, path) = sample_hosts(&dir);
    let mut ui = start_ui(&mut view, (960., 680.));
    fits(&ui, "warning");
    click(&mut ui, &mut view, tr("Accept", "Aceptar"));
    fits(&ui, "list");
    click(&mut ui, &mut view, &format!("{} beta.example", tr("Active", "Activa")));
    assert!(fs::read_to_string(&path).unwrap().contains("\r\n10.0.0.2 beta.example\r\n"));
    assert_eq!(fs::read_dir(dir.join("backups")).unwrap().count(), 1);
    click(&mut ui, &mut view, tr("New entry", "Nueva entrada"));
    write(&mut ui, &mut view, tr("IP address", "Dirección IP"), "10.0.0.4");
    write(&mut ui, &mut view, tr("Host names, separated by spaces (9 at most)", "Nombres de host, separados por espacios (9 como mucho)"), "gamma.example");
    fits(&ui, "new entry");
    click(&mut ui, &mut view, tr("Save", "Guardar"));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.ends_with("10.0.0.4 gamma.example\r\n"), "{text:?}");
    click(&mut ui, &mut view, tr("Delete", "Eliminar"));
    click(&mut ui, &mut view, tr("Yes", "Sí"));
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("gamma") && text.starts_with("# Sample\r\n10.0.0.1"), "{text}");
    click(&mut ui, &mut view, tr("Additional lines", "Líneas adicionales"));
    write(&mut ui, &mut view, tr("Additional lines", "Líneas adicionales"), "# one\n# two");
    fits(&ui, "additional lines");
    click(&mut ui, &mut view, tr("Save", "Guardar"));
    assert!(fs::read_to_string(&path).unwrap().starts_with("# one\r\n# two\r\n10.0.0.1"));
    // A narrow window with the filters in use.
    write(&mut ui, &mut view, &format!("{} {}", tr("Filter by", "Filtrar por"), tr("Host names", "Nombres de host")), "alpha");
    ui.size = (640., 420.);
    ui.pass(&mut view);
    fits(&ui, "narrow");
    assert!(ui.nodes.iter().any(|n| n.name.ends_with("alpha.example")) && !ui.nodes.iter().any(|n| n.name.ends_with("beta.example")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "needs a desktop: opens windows off screen"]
fn capture() {
    use crate::settings_ui::tests::capture::shot;
    let dir = temp("capture");
    let d = dir.clone();
    shot("hosts", (960., 600.), false, move || Box::new(sample_hosts(&d).0));
    fs::remove_dir_all(dir).unwrap();
}
