//! File Locksmith's window: who is using the files, ending those processes, and starting again as
//! administrator to see everyone's.
use super::*;
use crate::locksmith::{self, Process};
use crate::settings::{Props, Store};
use serde_json::json;
use std::collections::HashSet;
use windows::Win32::{Security::*, UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL};

struct Locksmith {
    root: PathBuf,
    private: bool,
    paths: Vec<PathBuf>,
    processes: Vec<Process>,
    loading: bool,
    open: HashSet<u32>,
    /// Waiting for "are you sure?".
    ending: Option<u32>,
    failed: Option<String>,
    elevated: bool,
    /// Ended while the list was being drawn.
    gone: Option<u32>,
    me: String,
    mail: Mail<Vec<Process>>,
    inbox: mpsc::Receiver<Vec<Process>>,
}

fn elevated() -> bool {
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

/// One argument of a command line: a backslash before the closing quote has to be doubled.
fn quoted(path: &Path) -> String {
    let s = path.display().to_string();
    let extra = s.len() - s.trim_end_matches('\\').len();
    format!("\"{s}{}\"", "\\".repeat(extra))
}

/// The "confirm only for others" setting spares the question for processes of this user.
fn must_confirm(root: &Path, owner: &str, me: &str) -> bool {
    let file = json!({ "properties": Store::read(&root.join("File Locksmith").join("file-locksmith-settings.json")).unwrap_or_default() });
    !(Props(&file).bool("confirmOnlyForOthers", false) && !me.is_empty() && owner == me)
}

impl Locksmith {
    fn new(paths: Vec<PathBuf>, root: PathBuf, private: bool, mail: Mail<Vec<Process>>, inbox: mpsc::Receiver<Vec<Process>>) -> Locksmith {
        let me = locksmith::user(std::process::id()).unwrap_or_default();
        Locksmith { root, private, paths, processes: vec![], loading: false, open: Default::default(), ending: None, failed: None, elevated: elevated(), gone: None, me, mail, inbox }
    }

    fn refresh(&mut self) {
        if self.loading {
            return;
        }
        (self.loading, self.failed) = (true, None);
        let (paths, mail) = (self.paths.clone(), self.mail.clone());
        std::thread::spawn(move || mail.send(locksmith::find(&paths)));
    }

    fn end(&mut self, pid: u32) {
        match locksmith::end(pid) {
            Ok(()) => {
                self.gone = Some(pid);
                self.processes.retain(|p| p.pid != pid);
            }
            Err(e) => self.failed = Some(format!("{}: {e}", tr("Could not end the process", "No se pudo finalizar el proceso"))),
        }
    }

    fn elevate(&self, ui: &mut Ui) {
        let Ok(exe) = std::env::current_exe() else { return };
        let mut args = "--locksmith".to_string();
        if self.private {
            args += &format!(" --settings-dir {}", quoted(&self.root));
        }
        self.paths.iter().for_each(|p| args = format!("{args} {}", quoted(p)));
        let (exe, args) = (sys::wide(&exe.to_string_lossy()), sys::wide(&args));
        let started = unsafe { ShellExecuteW(None, w!("runas"), PCWSTR(exe.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL) };
        // Above 32 it started; otherwise the question was refused and we stay.
        ui.close |= started.0 as usize > 32;
    }

    fn row(&mut self, ui: &mut Ui, p: &Process, x: f32, y: f32, w: f32) -> f32 {
        let open = self.open.contains(&p.pid);
        let h = 52. + if open { p.files.len() as f32 * 20. + 8. } else { 0. };
        ui.card(rect(x, y, w, h));
        let more = id_of(31, p.pid);
        ui.label = (format!("{} {}", tr("Files of", "Archivos de"), p.name), String::new());
        if ui.button(more, rect(x + 8., y + 10., 32., 32.), "", Some(if open { '\u{E70E}' } else { '\u{E70D}' }), Kind::Subtle, true) && !self.open.remove(&p.pid) {
            self.open.insert(p.pid);
        }
        ui.say(&p.name, STRONG, x + 48., y + 18., w - 190., ui.th.ink);
        let user = if p.user.is_empty() { tr("unknown user", "usuario desconocido") } else { &p.user };
        let detail = format!("PID {} · {user} · {}: {}", p.pid, tr("files", "archivos"), p.files.len());
        ui.say(&detail, CAPTION, x + 48., y + 36., w - 190., ui.th.ink2);
        ui.label = (format!("{} {}", tr("End task", "Finalizar tarea"), p.name), String::new());
        if ui.button(id_of(32, p.pid), rect(x + w - 132., y + 10., 120., 32.), tr("End task", "Finalizar tarea"), None, Kind::Standard, true) {
            if must_confirm(&self.root, &p.user, &self.me) {
                self.ending = Some(p.pid);
                ui.open(id_of(33, "confirm"), false);
            } else {
                self.end(p.pid);
            }
        }
        if open {
            for (i, file) in p.files.iter().enumerate() {
                ui.say(&file.display().to_string(), CAPTION, x + 48., y + 62. + i as f32 * 20., w - 60., ui.th.ink2);
            }
        }
        h + 4.
    }
}

impl View for Locksmith {
    fn view(&mut self, ui: &mut Ui) {
        while let Ok(found) = self.inbox.try_recv() {
            (self.processes, self.loading) = (found, false);
        }
        let (w, h) = ui.size;
        caption(ui, '\u{E72E}', "File Locksmith");
        let top = window::CAPTION;
        let what = match &self.paths[..] {
            [one] => one.display().to_string(),
            many => format!("{}: {}", tr("Selected items", "Elementos seleccionados"), many.len()),
        };
        ui.say(&what, BODY, 16., top + 16., w - 112., ui.th.ink);
        ui.label = (tr("Refresh", "Actualizar").into(), String::new());
        if ui.button(id_of(30, "refresh"), rect(w - 48., top, 32., 32.), "", Some('\u{E72C}'), Kind::Standard, !self.loading) {
            self.refresh();
        }
        if !self.elevated {
            ui.label = (tr("Restart as administrator", "Reiniciar como administrador").into(), String::new());
            ui.tip(id_of(30, "elevate"), tr("Restart as administrator to also see the processes of others", "Reiniciar como administrador para ver también los procesos de otros"));
            if ui.button(id_of(30, "elevate"), rect(w - 88., top, 32., 32.), "", Some('\u{E7EF}'), Kind::Standard, true) {
                self.elevate(ui);
            }
        }
        let mut y = top + 40.;
        if let Some(error) = &self.failed {
            y += ui.info(16., y, w - 32., Tone::Bad, error) + 4.;
        }
        let area = rect(0., y, w, h - y - 8.);
        if self.loading {
            ui.centered(tr("Looking…", "Buscando…"), BODY, area, ui.th.ink2);
        } else if self.processes.is_empty() {
            ui.centered(tr("No process is using these files.", "Ningún proceso está usando estos archivos."), BODY, area, ui.th.ink2);
        } else {
            ui.scroll_area(id_of(30, "list"), area, |ui, mut y| {
                let processes = std::mem::take(&mut self.processes);
                for p in &processes {
                    y += self.row(ui, p, 16., y, w - 32.);
                }
                // A row may have just ended its process.
                let gone = self.gone.take();
                self.processes = processes.into_iter().filter(|p| Some(p.pid) != gone).collect();
                y
            });
        }
        if let Some(pid) = self.ending {
            let owner = id_of(33, "confirm");
            let name = self.processes.iter().find(|p| p.pid == pid).map(|p| p.name.clone()).unwrap_or_default();
            let text = format!("{name} (PID {pid}). {}", tr("What it has not saved will be lost.", "Se perderá lo que no haya guardado."));
            let buttons = [(tr("End task", "Finalizar tarea"), Kind::Accent, true), (tr("Cancel", "Cancelar"), Kind::Standard, true)];
            let hit = ui.dialog(owner, tr("End this task?", "¿Finalizar esta tarea?"), 420., 48., &buttons, |ui, r| {
                ui.paragraph(&text, BODY, r.x, r.y, r.w, ui.th.ink);
            });
            if hit.is_some() || !ui.is_open(owner) {
                self.ending = None;
                ui.close_popup();
                if hit == Some(0) {
                    self.end(pid);
                }
            }
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        if let Notice::SystemColors = n {
            ui.th = Theme::load(Mode::System);
        }
    }
}

pub(super) fn run(paths: Vec<PathBuf>, root: PathBuf, private: bool, icon: HICON) -> Result<()> {
    let (mail, inbox, signal) = mailbox();
    let mut view = Locksmith::new(paths, root, private, mail, inbox);
    if view.elevated {
        locksmith::enable_debug_privilege();
    }
    view.refresh();
    show(w!("ToysRust.Locksmith"), "File Locksmith", (720., 520.), (460., 320.), icon, signal, Box::new(view))
}

#[cfg(test)]
pub(super) fn sample(root: PathBuf, paths: Vec<PathBuf>) -> Box<dyn View> {
    let (mail, inbox, _) = mailbox();
    let mut view = Locksmith::new(paths.clone(), root, true, mail, inbox);
    view.processes = vec![Process { pid: 4321, name: "editor.exe".into(), user: "someone".into(), files: paths.clone() }, Process { pid: 17, name: "viewer.exe".into(), user: String::new(), files: paths }];
    view.open.insert(4321);
    Box::new(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_paths_for_the_command_line() {
        assert_eq!(quoted(Path::new(r"C:\")), r#""C:\\""#);
        assert_eq!(quoted(Path::new(r"C:\a b")), r#""C:\a b""#);
        assert_eq!(fix_path("C:\"".into()), PathBuf::from(r"C:\"));
    }
}
