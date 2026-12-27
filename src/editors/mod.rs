//! Hosts File Editor, Environment Variables, Registry Preview and Command Not Found. Each window runs
//! in a process of its own (`toysrust --hosts`), so the resident process never loads what they need.
pub mod env;
mod env_registry;
mod env_window;
pub mod hosts;
mod hosts_window;
mod not_found;
mod not_found_window;
pub mod reg;
mod reg_window;
#[cfg(test)]
mod tests;

use crate::{
    app::tr,
    settings::{Props, Store},
    sys,
    ui::{gfx::*, theme::{Mode, Theme}, widgets::*, window, *},
};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        Security::*,
        System::Threading::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Editor { Hosts, Environment, Registry, CommandNotFound }

impl Editor {
    pub const ALL: [Editor; 4] = [Editor::Hosts, Editor::Environment, Editor::Registry, Editor::CommandNotFound];

    /// Name PowerToys uses for the settings folder.
    pub fn key(self) -> &'static str {
        match self { Editor::Hosts => "Hosts", Editor::Environment => "EnvironmentVariables", Editor::Registry => "RegistryPreview", Editor::CommandNotFound => "CmdNotFound" }
    }
    pub fn flag(self) -> &'static str {
        match self { Editor::Hosts => "--hosts", Editor::Environment => "--environment", Editor::Registry => "--registry", Editor::CommandNotFound => "--cmd-not-found" }
    }
    pub fn from_flag(flag: &str) -> Option<Editor> {
        Self::ALL.into_iter().find(|e| e.flag() == flag)
    }
    pub fn title(self) -> &'static str {
        match self {
            Editor::Hosts => tr("Hosts File Editor", "Editor del archivo hosts"),
            Editor::Environment => tr("Environment Variables", "Variables de entorno"),
            Editor::Registry => tr("Registry Preview", "Vista previa del Registro"),
            Editor::CommandNotFound => "Command Not Found",
        }
    }
    pub fn class(self, private: bool) -> PCWSTR {
        match (self, private) {
            (Editor::Hosts, false) => w!("ToysRust.Hosts"),
            (Editor::Hosts, true) => w!("ToysRust.Hosts-private"),
            (Editor::Environment, false) => w!("ToysRust.Environment"),
            (Editor::Environment, true) => w!("ToysRust.Environment-private"),
            (Editor::Registry, false) => w!("ToysRust.Registry"),
            (Editor::Registry, true) => w!("ToysRust.Registry-private"),
            (Editor::CommandNotFound, false) => w!("ToysRust.CommandNotFound"),
            (Editor::CommandNotFound, true) => w!("ToysRust.CommandNotFound-private"),
        }
    }
}

/// One argument of a command line: a backslash before the closing quote has to be doubled.
fn quoted(path: &Path) -> String {
    let s = path.display().to_string();
    let extra = s.len() - s.trim_end_matches('\\').len();
    format!("\"{s}{}\"", "\\".repeat(extra))
}

fn arguments(editor: Editor, root: &Path, private: bool, file: Option<&Path>) -> String {
    let mut args = editor.flag().to_string();
    if private {
        args += &format!(" --settings-dir {}", quoted(root));
    }
    if let Some(f) = file {
        args = format!("{args} {}", quoted(f));
    }
    args
}

/// Starts the window process, elevated if `admin`. Returns false if it did not start.
fn start(editor: Editor, root: &Path, private: bool, admin: bool, file: Option<&Path>) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = sys::wide(&exe.to_string_lossy());
    let args = sys::wide(&arguments(editor, root, private, file));
    let verb = if admin { w!("runas") } else { w!("open") };
    let started = unsafe { ShellExecuteW(None, verb, PCWSTR(exe.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL) };
    // Above 32 it started; otherwise the question was refused.
    started.0 as usize > 32
}

/// Shows an editor, or brings it to the front if it is already open. `admin` None follows the
/// module's "launch as administrator" setting.
pub fn open(editor: Editor, root: &Path, private: bool, admin: Option<bool>) {
    if let Ok(w) = unsafe { FindWindowW(editor.class(private), None) } {
        unsafe {
            if IsIconic(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            let _ = SetForegroundWindow(w);
        }
        return;
    }
    let admin = admin.unwrap_or_else(|| {
        let doc = Store::read(&Store { root: root.to_path_buf() }.module_path(editor.key())).unwrap_or_default();
        matches!(editor, Editor::Hosts | Editor::Environment) && Props(&doc).bool("LaunchAdministrator", true)
    });
    start(editor, root, private, admin && !elevated(), None);
}

pub fn elevated() -> bool {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0;
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let asked = GetTokenInformation(token, TokenElevation, Some(&mut elevation as *mut _ as *mut _), size_of::<TOKEN_ELEVATION>() as u32, &mut size);
        let _ = CloseHandle(token);
        asked.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// The title bar of these windows.
fn caption(ui: &mut Ui, glyph: char, title: &str) {
    ui.icon(glyph, 16., 24., window::CAPTION / 2., ui.th.accent);
    ui.say(title, STRONG, 42., window::CAPTION / 2., ui.size.0 - 200., ui.th.ink);
    ui.caption_buttons();
}

/// A question with two answers, shown while `owner` is open. Some once it was answered.
fn ask(ui: &mut Ui, owner: Id, title: &str, text: &str, yes: &str, no: &str) -> Option<bool> {
    let buttons = [(yes, Kind::Accent, true), (no, Kind::Standard, true)];
    let height = ui.paragraph_height(text, BODY, 372.);
    let hit = ui.dialog(owner, title, 420., height + 8., &buttons, |ui, r| {
        ui.paragraph(text, BODY, r.x, r.y, r.w, ui.th.ink);
    });
    let open = ui.is_open(owner);
    if hit.is_some() || !open {
        if open {
            ui.close_popup();
        }
        return Some(hit == Some(0));
    }
    None
}

/// A button as wide as its text, placed from `x`, which moves past it.
fn tool(ui: &mut Ui, id: Id, x: &mut f32, y: f32, label: &str, glyph: char, enabled: bool) -> bool {
    let w = ui.button_width(label, Some(glyph)) + 8.;
    let hit = ui.button(id, rect(*x, y, w, ROW), label, Some(glyph), Kind::Standard, enabled);
    *x += w + 6.;
    hit
}

/// Draws a control that has no text of its own; `name` is what assistive programs read.
fn named<R>(ui: &mut Ui, name: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.label = (name.to_string(), String::new());
    let r = f(ui);
    ui.label = Default::default();
    r
}

/// A button with only an icon.
fn small(ui: &mut Ui, id: Id, (x, y): (f32, f32), name: &str, glyph: char, kind: Kind, enabled: bool) -> bool {
    ui.tip(id, name);
    named(ui, name, |ui| ui.button(id, rect(x, y, ROW, ROW), "", Some(glyph), kind, enabled))
}

fn show(editor: Editor, private: bool, size: (f32, f32), min: (f32, f32), icon: HICON, watch: Option<HANDLE>, view: Box<dyn View>) -> Result<()> {
    fn again(h: HANDLE) {
        let _ = unsafe { windows::Win32::Storage::FileSystem::FindNextChangeNotification(h) };
    }
    let options = window::Options { class: editor.class(private), title: editor.title().into(), size, min, icon, flyout: None, hidden: false, signal: watch, on_signal: again };
    window::run(options, Theme::load(Mode::System), view)
}

/// Entry point of an editor process. `root` is the folder of PowerToys' settings.
/// `file` is the one Explorer asked to preview.
pub fn run(editor: Editor, file: Option<PathBuf>, root: PathBuf, private: bool, icon: HICON) -> Result<()> {
    match editor {
        Editor::Hosts => hosts_window::run(root, private, icon),
        Editor::Environment => env_window::run(root, private, icon),
        Editor::Registry => reg_window::run(file, private, icon),
        Editor::CommandNotFound => not_found_window::run(private, icon),
    }
}
