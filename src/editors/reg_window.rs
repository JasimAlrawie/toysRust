//! The window of Registry Preview: the text of a .reg file on the left, what it would do on the
//! right. Writing it to the registry is left to `reg import`, after asking.
use super::{reg::{self, Mark, Tree}, *};
use std::{collections::HashSet, fs, os::windows::process::CommandExt};
use windows::Win32::{
    System::{Com::*, Registry::*},
    UI::Shell::{Common::COMDLG_FILTERSPEC, *},
};

const NEW: &str = "Windows Registry Editor Version 5.00\n\n";
/// The text box lays out all of the text at each change.
const LIMIT: u64 = 1 << 20;

/// What was asked for while there were unsaved changes.
#[derive(Clone, Copy, PartialEq)]
enum Next { New, Open, Reload, Close }

pub(super) struct RegWindow {
    private: bool,
    file: Option<PathBuf>,
    text: String,
    dirty: bool,
    tree: Option<Tree>,
    selected: Option<usize>,
    folded: HashSet<usize>,
    error: Option<String>,
    note: Option<String>,
    leaving: Option<Next>,
    writing: bool,
    /// Writing failed: maybe for lack of rights.
    refused: bool,
    /// Runs `reg import`; replaced in tests.
    pub(super) import: fn(&Path) -> std::result::Result<(), String>,
}

fn system32(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join(name)
}

fn reg_import(file: &Path) -> std::result::Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(system32("reg.exe")).arg("import").arg(file).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// The system's dialog to choose a .reg file, over our window.
fn pick(save: bool, private: bool) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileDialog = if save {
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?
        } else {
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?
        };
        let name = sys::wide(tr("Registry files", "Archivos del Registro"));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.reg") }]).ok()?;
        dialog.SetDefaultExtension(w!("reg")).ok()?;
        dialog.Show(FindWindowW(Editor::Registry.class(private), None).ok()).ok()?;
        let chosen = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = chosen.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(chosen.0 as *const _));
        path
    }
}

/// Makes the Registry Editor start at `key` and opens it.
fn open_in_regedit(key: Option<&str>) {
    if let Some(key) = key {
        let data = sys::wide(key);
        let _ = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Applets\\Regedit"), w!("LastKey"), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32)
        };
    }
    unsafe { ShellExecuteW(None, w!("open"), w!("regedit.exe"), None, None, SW_SHOWNORMAL) };
}

impl RegWindow {
    pub(super) fn new(file: Option<PathBuf>, private: bool) -> Self {
        let mut w = Self {
            private, file: None, text: NEW.into(), dirty: false, tree: None, selected: None, folded: HashSet::new(),
            error: None, note: None, leaving: None, writing: false, refused: false, import: reg_import,
        };
        match file {
            Some(f) => w.load(f),
            None => w.parse(),
        }
        w
    }

    fn parse(&mut self) {
        let path = self.selected.and_then(|i| Some(self.tree.as_ref()?.keys.get(i)?.path.clone()));
        self.tree = reg::parse(&self.text);
        self.folded.clear();
        // The same key stays selected while typing.
        self.selected = self.tree.as_ref().and_then(|t| path.and_then(|p| t.keys.iter().position(|k| k.path.eq_ignore_ascii_case(&p))).or(t.roots.first().copied()));
    }

    fn load(&mut self, file: PathBuf) {
        let read = fs::metadata(&file).and_then(|m| if m.len() > LIMIT { Err(std::io::Error::other(tr("The file is larger than 1 MB.", "El archivo ocupa más de 1 MB."))) } else { fs::read(&file) });
        match read {
            Ok(bytes) => {
                self.text = reg::decode(&bytes).replace("\r\n", "\n").replace('\r', "\n");
                (self.file, self.dirty, self.error, self.note, self.refused) = (Some(file), false, None, None, false);
                self.parse();
            }
            Err(e) => self.error = Some(format!("{}: {e}", tr("The file could not be opened", "No se pudo abrir el archivo"))),
        }
    }

    /// False if nothing was saved.
    fn save(&mut self, ask: bool) -> bool {
        let Some(file) = self.file.clone().filter(|_| !ask).or_else(|| pick(true, self.private)) else { return false };
        match fs::write(&file, reg::encode(&self.text)) {
            Ok(()) => {
                (self.file, self.dirty, self.error) = (Some(file), false, None);
                true
            }
            Err(e) => {
                self.error = Some(format!("{}: {e}", tr("The file could not be saved", "No se pudo guardar el archivo")));
                false
            }
        }
    }

    /// Does what was asked, now that nothing would be lost.
    fn go(&mut self, ui: &mut Ui, next: Next) {
        match next {
            Next::New => {
                (self.file, self.text, self.dirty, self.error, self.note) = (None, NEW.into(), false, None, None);
                self.parse();
            }
            Next::Open => {
                if let Some(f) = pick(false, self.private) {
                    self.load(f);
                }
            }
            Next::Reload => {
                if let Some(f) = self.file.clone() {
                    self.load(f);
                }
            }
            Next::Close => {
                self.dirty = false;
                ui.close = true;
            }
        }
        ui.reset_text(id_of(5, "text"));
        ui.wake_at(ui.now);
    }

    fn ask_for(&mut self, ui: &mut Ui, next: Next) {
        if self.dirty {
            self.leaving = Some(next);
            ui.open(id_of(5, "leave"), false);
        } else {
            self.go(ui, next);
        }
    }

    fn write_registry(&mut self) {
        let Some(file) = self.file.clone() else { return };
        match (self.import)(&file) {
            Ok(()) => (self.error, self.note, self.refused) = (None, Some(tr("The file was written to the registry.", "El archivo se escribió en el Registro.").into()), false),
            Err(e) => (self.error, self.note, self.refused) = (Some(format!("{}: {e}", tr("It could not be written to the registry", "No se pudo escribir en el Registro"))), None, true),
        }
    }

    fn import_as_administrator(&mut self) {
        let Some(file) = &self.file else { return };
        let exe = sys::wide(&system32("reg.exe").to_string_lossy());
        let args = sys::wide(&format!("import {}", quoted(file)));
        let started = unsafe { ShellExecuteW(None, w!("runas"), PCWSTR(exe.as_ptr()), PCWSTR(args.as_ptr()), None, SW_HIDE) };
        if started.0 as usize > 32 {
            (self.error, self.refused) = (None, false);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, y: f32) {
        let mut x = 12.;
        let has_key = self.selected.is_some_and(|i| self.tree.as_ref().is_some_and(|t| t.keys[i].mark != Mark::Error));
        for (name, glyph, enabled, key) in [
            (tr("New", "Nuevo"), '\u{E7C3}', true, 0),
            (tr("Open", "Abrir"), '\u{E8E5}', true, 1),
            (tr("Save", "Guardar"), '\u{E74E}', self.dirty, 2),
            (tr("Save as", "Guardar como"), '\u{E792}', true, 3),
            (tr("Reload from disk", "Volver a leer del disco"), '\u{E72C}', self.file.is_some(), 4),
        ] {
            if small(ui, id_of(5, key), (x, y), name, glyph, Kind::Subtle, enabled) {
                match key {
                    0 => self.ask_for(ui, Next::New),
                    1 => self.ask_for(ui, Next::Open),
                    2 | 3 => _ = self.save(key == 3),
                    _ => self.ask_for(ui, Next::Reload),
                }
            }
            x += ROW + 4.;
        }
        x += 8.;
        if tool(ui, id_of(5, "write"), &mut x, y, tr("Write to registry", "Escribir en el Registro"), '\u{E898}', self.tree.is_some()) {
            self.writing = true;
            ui.open(id_of(5, "confirm"), false);
        }
        if tool(ui, id_of(5, "regedit"), &mut x, y, tr("Registry Editor", "Editor del Registro"), '\u{E74C}', true) {
            open_in_regedit(None);
        }
        if tool(ui, id_of(5, "key"), &mut x, y, tr("Open key", "Abrir clave"), '\u{E8A7}', has_key)
            && let Some(k) = self.selected.and_then(|i| self.tree.as_ref()?.keys.get(i))
        {
            open_in_regedit(Some(&reg::full_path(&k.path)));
        }
    }

    fn keys(&mut self, ui: &mut Ui, area: Rect) {
        let Some(tree) = &self.tree else {
            ui.centered(tr("This is not a valid registry file.", "No es un archivo del Registro válido."), BODY, area, ui.th.ink2);
            return;
        };
        let mut rows = vec![];
        let mut pending: Vec<(usize, usize)> = tree.roots.iter().rev().map(|&i| (i, 0)).collect();
        while let Some((i, depth)) = pending.pop() {
            rows.push((i, depth));
            if !self.folded.contains(&i) {
                pending.extend(tree.keys[i].children.iter().rev().map(|&c| (c, depth + 1)));
            }
        }
        let (mut chosen, mut fold) = (None, None);
        ui.scroll_area(id_of(5, "keys"), area, |ui, top| {
            for (n, &(i, depth)) in rows.iter().enumerate() {
                let y = top + n as f32 * 26.;
                if y + 26. <= area.y || y >= area.bottom() {
                    continue;
                }
                let k = &tree.keys[i];
                let x = area.x + 4. + depth as f32 * 16.;
                if !k.children.is_empty() {
                    let shut = self.folded.contains(&i);
                    let name = format!("{} {}", if shut { tr("Unfold", "Desplegar") } else { tr("Fold", "Plegar") }, k.name);
                    if named(ui, &name, |ui| ui.button(id_of(5, ("fold", i)), rect(x, y + 2., 20., 22.), "", Some(if shut { '\u{E76C}' } else { '\u{E70D}' }), Kind::Subtle, true)) {
                        fold = Some(i);
                    }
                }
                let glyph = match k.mark { Mark::Key => '\u{E8B7}', Mark::Deleted => '\u{E74D}', Mark::Error => '\u{E7BA}' };
                if ui.list_item(id_of(5, ("key", i)), rect(x + 22., y, (area.right() - x - 30.).max(60.), 26.), Some(glyph), &k.name, self.selected == Some(i), id_of(5, "keys")) {
                    chosen = Some(i);
                }
            }
            top + rows.len() as f32 * 26.
        });
        if let Some(i) = fold
            && !self.folded.remove(&i)
        {
            self.folded.insert(i);
        }
        self.selected = chosen.or(self.selected);
    }

    fn values(&mut self, ui: &mut Ui, area: Rect) {
        let values = self.selected.and_then(|i| self.tree.as_ref()?.keys.get(i)).map_or(&[][..], |k| &k.values);
        let (name, kind) = ((area.w * 0.32).max(90.), 110.);
        let heads = [(tr("Name", "Nombre"), 8.), (tr("Type", "Tipo"), 8. + name), (tr("Data", "Datos"), 8. + name + kind)];
        for (title, x) in heads {
            ui.say(title, STRONG, area.x + x, area.y + 13., 100., ui.th.ink2);
        }
        ui.fill(rect(area.x, area.y + 26., area.w, 1.), 0., ui.th.line);
        let body = rect(area.x, area.y + 28., area.w, area.h - 28.);
        ui.scroll_area(id_of(5, "values"), body, |ui, top| {
            for (n, v) in values.iter().enumerate() {
                let y = top + n as f32 * 26.;
                if y + 26. <= body.y || y >= body.bottom() {
                    continue;
                }
                let ink = if v.kind == "ERROR" { ui.tone(Tone::Bad) } else { ui.th.ink };
                ui.say(&v.name, BODY, area.x + 8., y + 13., name - 8., ink);
                ui.say(v.kind, CAPTION, area.x + 8. + name, y + 13., kind - 8., ui.th.ink2);
                let data = v.data.replace('\n', " ⏎ ");
                ui.say(&data, BODY, area.x + 8. + name + kind, y + 13., area.w - name - kind - 16., ink);
            }
            top + values.len() as f32 * 26.
        });
    }
}

impl View for RegWindow {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        let name = self.file.as_ref().and_then(|f| f.file_name()).map_or_else(|| tr("Untitled", "Sin título").into(), |n| n.to_string_lossy().into_owned());
        caption(ui, '\u{E8A5}', &format!("{name}{} - {}", if self.dirty { " *" } else { "" }, Editor::Registry.title()));
        if ui.shortcut(windows::Win32::UI::Input::KeyboardAndMouse::VK_S, true) {
            self.save(false);
        }
        if ui.shortcut(windows::Win32::UI::Input::KeyboardAndMouse::VK_O, true) {
            self.ask_for(ui, Next::Open);
        }
        let mut y = window::CAPTION;
        self.toolbar(ui, y);
        y += ROW + 8.;
        if let Some(e) = self.error.clone() {
            y += ui.info(12., y, w - 24., Tone::Bad, &e) + 6.;
        }
        if let Some(n) = self.note.clone() {
            y += ui.info(12., y, w - 24., Tone::Good, &n) + 6.;
        }
        if self.refused {
            let mut x = 12.;
            if tool(ui, id_of(5, "admin"), &mut x, y, tr("Write as administrator", "Escribir como administrador"), '\u{E7EF}', true) {
                self.import_as_administrator();
            }
            y += ROW + 6.;
        }
        let half = ((w - 32.) / 2.).floor();
        let height = h - y - 10.;
        let text = named(ui, tr("File contents", "Contenido del archivo"), |ui| ui.text_box(id_of(5, "text"), rect(12., y, half, height), &self.text, BoxOpts { lines: true, mono: true, ..Default::default() }));
        if let Typed::Changed(s) | Typed::Done(s) = text {
            let s = s.replace("\r\n", "\n");
            if s != self.text {
                (self.text, self.dirty, self.note) = (s, true, None);
                self.parse();
                ui.wake_at(ui.now);
            }
        }
        let right = 20. + half;
        let top = (height * 0.5).floor();
        ui.card(rect(right, y, w - right - 12., top - 4.));
        self.keys(ui, rect(right, y + 4., w - right - 12., top - 12.));
        ui.card(rect(right, y + top + 4., w - right - 12., height - top - 4.));
        self.values(ui, rect(right + 1., y + top + 5., w - right - 14., height - top - 8.));

        if self.writing {
            let owner = id_of(5, "confirm");
            let unsaved = self.dirty || self.file.is_none();
            let mut text = tr("Writing it can change how Windows and your programs behave. Only continue if you trust its contents.", "Escribirlo puede cambiar el comportamiento de Windows y de tus programas. Continúa solo si te fías de su contenido.").to_string();
            if unsaved {
                text = format!("{text} {}", tr("The file is saved first.", "Antes se guarda el archivo."));
            }
            if let Some(yes) = ask(ui, owner, tr("Write to the registry?", "¿Escribir en el Registro?"), &text, tr("Write", "Escribir"), tr("Cancel", "Cancelar")) {
                self.writing = false;
                if yes && (!unsaved || self.save(false)) {
                    self.write_registry();
                }
                ui.wake_at(ui.now);
            }
        }
        if let Some(next) = self.leaving {
            let owner = id_of(5, "leave");
            let buttons = [(tr("Save", "Guardar"), Kind::Accent, true), (tr("Don't save", "No guardar"), Kind::Standard, true), (tr("Cancel", "Cancelar"), Kind::Standard, true)];
            let hit = ui.dialog(owner, tr("Unsaved changes", "Cambios sin guardar"), 460., 40., &buttons, |ui, r| {
                ui.paragraph(tr("Do you want to save the changes to this file?", "¿Quieres guardar los cambios de este archivo?"), BODY, r.x, r.y, r.w, ui.th.ink);
            });
            let open = ui.is_open(owner);
            if hit.is_some() || !open {
                if open {
                    ui.close_popup();
                }
                self.leaving = None;
                if hit == Some(1) || hit == Some(0) && self.save(false) {
                    self.go(ui, next);
                }
            }
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            Notice::Closing if self.dirty => {
                (ui.keep, self.leaving) = (true, Some(Next::Close));
                ui.open(id_of(5, "leave"), false);
            }
            _ => {}
        }
    }
}

pub(super) fn run(file: Option<PathBuf>, private: bool, icon: HICON) -> Result<()> {
    let view = RegWindow::new(file, private);
    show(Editor::Registry, private, (1000., 700.), (680., 440.), icon, None, Box::new(view))
}
