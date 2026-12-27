//! The parts of PowerToys' General page about the program itself: administrator rights and the
//! backup of the settings.
use super::*;
use crate::{backup::{self, Done}, ui::widgets::Kind as Button};
use std::sync::mpsc::{Receiver, channel};
use windows::Win32::{System::{Com::*, Registry::*}, UI::Shell::*};

/// Where PowerToys remembers the folder of its backups.
const KEY: PCWSTR = w!("Software\\Microsoft\\PowerToys");
const VALUE: PCWSTR = w!("SettingsBackupAndRestoreDir");

#[derive(Default)]
pub struct Page {
    /// Read when first shown.
    pub folder: Option<PathBuf>,
    status: Option<(Tone, String)>,
    /// The folder dialog runs on a thread of its own.
    picking: Option<Receiver<PathBuf>>,
}

impl Page {
    pub fn picked(&mut self) {
        let Some(Ok(dir)) = self.picking.as_ref().map(Receiver::try_recv) else { return };
        self.picking = None;
        let data = sys::wide(&dir.to_string_lossy());
        let saved = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, VALUE, REG_SZ.0, Some(data.as_ptr() as *const _), (data.len() * 2) as u32) };
        self.status = saved.ok().err().map(|e| (Tone::Bad, e.to_string()));
        self.folder = Some(dir);
    }
}

fn known_folder() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut size = 2048;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, VALUE, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)) }.is_ok();
    found.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)])))
}

fn default_folder() -> PathBuf {
    let documents = unsafe {
        SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok().map(|p| {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        })
    };
    PathBuf::from(documents.unwrap_or_default()).join("PowerToys").join("Backup")
}

fn pick_folder(owner: isize) -> Receiver<PathBuf> {
    let (send, receive) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let chosen = || -> Result<PathBuf> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.Show(Some(HWND(owner as _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as _));
            Ok(path.into())
        };
        if let Ok(path) = chosen() {
            let _ = send.send(path);
        }
    });
    receive
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Settings {
    pub(super) fn administrator(&mut self, ui: &mut Ui, c: &mut Col) {
        Self::section(ui, c, tr("Administrator", "Administrador"));
        let (x, w) = (c.x, c.w);
        let elevated = sys::elevated();
        let title = if elevated { tr("Running as administrator", "Ejecutándose como administrador") } else { tr("Running without administrator rights", "Ejecutándose sin permisos de administrador") };
        let desc = tr("Needed to manage windows of programs that run as administrator.", "Necesario para manejar las ventanas de programas que se ejecutan como administrador.");
        let button = tr("Restart as administrator", "Reiniciar como administrador");
        let control = if elevated { 0. } else { ui.button_width(button, None) };
        let row = Row { icon: Some('\u{E7EF}'), title, desc, control, enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        // Only the real instance can be replaced.
        let possible = !self.data.private && !self.host.is_invalid();
        if !elevated && ui.button(id_of(2, "elevate"), at, button, None, Button::Standard, possible) {
            ui.close |= sys::run_as_administrator(&["--replace".into(), (self.host.0 as usize).to_string()]);
        }
        c.y += r.h + 4.;
        let title = tr("Always run as administrator", "Ejecutar siempre como administrador");
        let desc = tr("Windows asks for permission each time ToysRust starts.", "Windows pide permiso cada vez que se inicia ToysRust.");
        let on = self.data.general["run_elevated"].as_bool().unwrap_or(false);
        if Self::switch_card(ui, id_of(2, "run_elevated"), c, Some('\u{E83D}'), title, desc, (on, false)) {
            let saved = Store::update(&self.data.store.general_path(), |g| g["run_elevated"] = json!(!on));
            self.data.done(saved);
        }
    }

    pub(super) fn backup(&mut self, ui: &mut Ui, c: &mut Col) {
        Self::section(ui, c, tr("Backup and restore", "Copia de seguridad y restauración"));
        let (x, w) = (c.x, c.w);
        let folder = self.host_page.folder.get_or_insert_with(|| known_folder().unwrap_or_else(default_folder)).clone();
        let shown = folder.to_string_lossy();
        let change = tr("Change folder", "Cambiar carpeta");
        let row = Row { icon: Some('\u{E838}'), title: tr("Backup folder", "Carpeta de las copias"), desc: &shown, control: ui.button_width(change, None), enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        // Writing the registry is left to the real instance.
        if ui.button(id_of(2, "backup-folder"), at, change, None, Button::Standard, !self.data.private) {
            self.host_page.picking = Some(pick_folder(sys::host().0 as isize));
        }
        c.y += r.h + 4.;
        let labels = [tr("Back up", "Hacer copia"), tr("Restore", "Restaurar")];
        let widths = labels.map(|l| ui.button_width(l, None));
        let row = Row { icon: Some('\u{E777}'), title: tr("Settings", "Ajustes"), desc: tr("Restoring applies the latest backup of the folder.", "Restaurar aplica la última copia de la carpeta."), control: widths[0] + widths[1] + 8., enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        c.y += r.h + 4.;
        let root = self.data.store.root.clone();
        if ui.button(id_of(2, "backup"), rect(at.x, at.y, widths[0], at.h), labels[0], None, Button::Standard, true) {
            let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
            self.host_page.status = Some(match backup::back_up(&root, &folder, now(), &computer) {
                Ok(Done::Yes) => (Tone::Good, tr("Backup done.", "Copia hecha.").into()),
                Ok(Done::Nothing) => (Tone::Info, tr("Nothing has changed since the last backup.", "Nada ha cambiado desde la última copia.").into()),
                Ok(Done::Missing) => (Tone::Warn, tr("There are no settings to back up.", "No hay ajustes que copiar.").into()),
                Err(e) => (Tone::Bad, e),
            });
        }
        if ui.button(id_of(2, "restore"), rect(at.x + widths[0] + 8., at.y, widths[1], at.h), labels[1], None, Button::Standard, true) {
            self.host_page.status = Some(match backup::restore(&root, &folder) {
                Ok(Done::Yes) => (Tone::Good, tr("Settings restored.", "Ajustes restaurados.").into()),
                Ok(Done::Nothing) => (Tone::Info, tr("The settings are already those of the backup.", "Los ajustes ya son los de la copia.").into()),
                Ok(Done::Missing) => (Tone::Warn, tr("There are no backups in that folder.", "No hay copias en esa carpeta.").into()),
                Err(e) => (Tone::Bad, e),
            });
            self.data.reload();
        }
        if let Some((tone, text)) = &self.host_page.status {
            c.y += ui.info(x, c.y, w, *tone, text) + 4.;
        }
    }
}

impl Settings {
    /// The language of every window, shared with PowerToys through its `language.json`.
    pub(super) fn language(&mut self, ui: &mut Ui, c: &mut Col) {
        use crate::lang::{self, LANGS};
        let (x, w) = (c.x, c.w);
        let root = self.data.store.root.clone();
        let mut names = vec![tr("Windows language", "Idioma de Windows")];
        names.extend(LANGS.iter().map(|l| l.2));
        let chosen = match lang::saved(&root) {
            None => 1,
            Some(t) if t.is_empty() => 0,
            Some(t) => 1 + lang::of_tag(&t) as usize,
        };
        let row = Row { icon: Some('\u{F2B7}'), title: tr("Language", "Idioma"), desc: tr("Of all the windows of ToysRust. PowerToys uses the same choice.", "De todas las ventanas de ToysRust. PowerToys usa la misma elección."), control: ui.dropdown_width(&names), enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        c.y += r.h + 4.;
        if let Some(n) = ui.dropdown(id_of(2, "language"), at, &names, Some(chosen), true) {
            let tag = if n == 0 { "" } else { LANGS[n - 1].1 };
            let saved = lang::save(&root, tag);
            if saved.is_ok() {
                lang::set(lang::of_tag(tag));
            }
            self.data.done(saved);
        }
    }
}
