//! The page PowerToys' settings have for Command Not Found, as a window of its own.
use super::{not_found::{self, State}, *};
use std::{fs, os::windows::process::CommandExt, sync::mpsc};
use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Job { Check, Install, GetShell, GetClient }

/// Runs a job outside: what it printed, or why it could not.
pub(super) type Runner = fn(Job) -> std::result::Result<String, String>;

type Done = (Job, std::result::Result<String, String>);

fn pwsh() -> PathBuf {
    let usual = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default()).join("PowerShell").join("7").join("pwsh.exe");
    // Just installed, it is not yet in our PATH.
    if usual.exists() { usual } else { "pwsh.exe".into() }
}

fn run_job(job: Job) -> std::result::Result<String, String> {
    const HIDDEN: u32 = 0x0800_0000;
    const CONSOLE: u32 = 0x0000_0010;
    let mut command;
    match job {
        Job::Check | Job::Install => {
            command = std::process::Command::new(pwsh());
            command.args(["-NoProfile", "-NonInteractive", "-Command", if job == Job::Check { not_found::CHECK } else { not_found::ENABLE }]).creation_flags(HIDDEN);
        }
        // In a console of their own, where they can ask for what they need.
        Job::GetShell => {
            command = std::process::Command::new("cmd.exe");
            command.args(["/c", "winget install Microsoft.PowerShell --source winget & pause"]).creation_flags(CONSOLE);
        }
        Job::GetClient => {
            command = std::process::Command::new(pwsh());
            command.args(["-NoProfile", "-Command", not_found::CLIENT]).creation_flags(CONSOLE);
        }
    }
    command.env("NO_COLOR", "1");
    if matches!(job, Job::GetShell | Job::GetClient) {
        return command.status().map(|_| String::new()).map_err(|e| e.to_string());
    }
    let out = command.output().map_err(|e| e.to_string())?;
    Ok([out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned()).concat())
}

/// `$PROFILE` of PowerShell 7.
fn profile_path() -> Option<PathBuf> {
    let text = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let text = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        text?
    };
    Some(PathBuf::from(text).join("PowerShell").join("Microsoft.PowerShell_profile.ps1"))
}

fn read_profile(path: &Path) -> std::io::Result<(String, Vec<u8>)> {
    match fs::read(path) {
        Ok(b) => Ok((super::reg::decode(&b), b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e),
    }
}

/// Writes the profile in the encoding it had.
fn write_profile(path: &Path, text: &str, before: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let bytes = match before {
        [0xFF, 0xFE, ..] => [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        [0xEF, 0xBB, 0xBF, ..] => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
        _ => text.as_bytes().to_vec(),
    };
    // One that was not valid UTF-8 would be damaged.
    if !before.starts_with(&[0xFF, 0xFE]) && !before.starts_with(&[0xFE, 0xFF]) && std::str::from_utf8(before).is_err() {
        return Err(std::io::Error::other(tr("The profile is not saved as UTF-8: edit it by hand.", "El perfil no está guardado en UTF-8: edítalo a mano.")));
    }
    fs::write(path, bytes)
}

pub(super) struct NotFoundWindow {
    profile: PathBuf,
    state: State,
    /// From the last check: PowerShell, WinGet client. None while unknown.
    found: Option<(bool, bool)>,
    busy: bool,
    log: String,
    error: Option<String>,
    runner: Runner,
    done: (mpsc::Sender<Done>, mpsc::Receiver<Done>),
    /// Signaled when a job ends.
    wake: isize,
}

impl NotFoundWindow {
    pub(super) fn new(profile: PathBuf, runner: Runner, wake: isize) -> Self {
        let mut w = Self { profile, state: State::Absent, found: None, busy: false, log: String::new(), error: None, runner, done: mpsc::channel(), wake };
        w.look();
        w.start(Job::Check);
        w
    }

    fn look(&mut self) {
        match read_profile(&self.profile) {
            Ok((text, _)) => self.state = not_found::state(&text),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn start(&mut self, job: Job) {
        if self.busy {
            return;
        }
        self.busy = true;
        let (tx, runner, wake) = (self.done.0.clone(), self.runner, self.wake);
        std::thread::spawn(move || {
            if tx.send((job, runner(job))).is_ok() && wake != 0 {
                let _ = unsafe { SetEvent(HANDLE(wake as *mut _)) };
            }
        });
    }

    fn change(&mut self, edit: fn(&str) -> Option<String>) {
        let r = read_profile(&self.profile).and_then(|(text, bytes)| edit(&text).map_or(Ok(()), |new| write_profile(&self.profile, &new, &bytes)));
        self.error = r.err().map(|e| format!("{}: {e}", tr("The profile could not be changed", "No se pudo cambiar el perfil")));
        self.look();
    }

    /// Takes in what finished jobs found.
    pub(super) fn collect(&mut self) {
        while let Ok((job, result)) = self.done.1.try_recv() {
            self.busy = false;
            let text = match result {
                Ok(t) => t,
                Err(e) => {
                    if job == Job::Check {
                        self.found = Some((false, false));
                    }
                    self.log = e;
                    continue;
                }
            };
            match job {
                Job::Check => {
                    let (shell, client, _) = not_found::checks(&text);
                    self.found = Some((shell, client));
                }
                Job::Install if not_found::checks(&text).2 => self.change(not_found::install),
                Job::Install => self.error = Some(tr("The module could not be installed, so the profile was left as it was.", "No se pudo instalar el módulo, así que el perfil se ha dejado como estaba.").into()),
                Job::GetShell | Job::GetClient => self.start(Job::Check),
            }
            // The check only prints marks for us to read.
            if job != Job::Check {
                self.log = text.lines().filter(|l| !l.ends_with(":ok")).map(|l| format!("{l}\n")).collect();
            }
        }
    }

    /// A card with a state and at most one button. Returns true when pressed.
    fn card(ui: &mut Ui, id: Id, y: &mut f32, title: &str, state: &str, button: Option<&str>, enabled: bool) -> bool {
        let w = ui.size.0 - 32.;
        let width = button.map_or(0., |b| ui.button_width(b, None) + 8.);
        let row = Row { icon: None, title, desc: state, control: width, enabled: true };
        let r = rect(16., *y, w, ui.row_height(w, &row, 56.));
        ui.card(r);
        let at = ui.row(r, &row);
        *y += r.h + 4.;
        button.is_some_and(|b| named(ui, title, |ui| ui.button(id, at, b, None, Kind::Standard, enabled)))
    }
}

impl View for NotFoundWindow {
    fn view(&mut self, ui: &mut Ui) {
        self.collect();
        let (w, h) = ui.size;
        caption(ui, '\u{E756}', Editor::CommandNotFound.title());
        let mut y = window::CAPTION;
        y += ui.paragraph(tr("Suggests the WinGet package to install when PowerShell does not find a command.", "Sugiere el paquete de WinGet que instalar cuando PowerShell no encuentra un comando."), BODY, 16., y, w - 32., ui.th.ink2) + 8.;
        if let Some(e) = self.error.clone() {
            y += ui.info(16., y, w - 32., Tone::Bad, &e) + 6.;
        }
        let looking = tr("Checking…", "Comprobando…");
        let free = !self.busy;
        let yes = tr("Detected", "Detectado");
        let no = tr("Not detected", "No detectado");
        let shell = self.found.map(|f| f.0);
        if Self::card(ui, id_of(1, "shell"), &mut y, "PowerShell 7.4", shell.map_or(looking, |v| if v { yes } else { no }), (shell == Some(false)).then(|| tr("Install", "Instalar")), free) {
            self.start(Job::GetShell);
        }
        let client = self.found.map(|f| f.1);
        if Self::card(ui, id_of(1, "client"), &mut y, tr("WinGet Client module 1.29.380 or newer", "Módulo WinGet Client 1.29.380 o posterior"), client.map_or(looking, |v| if v { yes } else { no }), (client == Some(false) && shell == Some(true)).then(|| tr("Install", "Instalar")), free) {
            self.start(Job::GetClient);
        }
        let (text, button) = match self.state {
            State::Installed => (tr("Imported by your PowerShell profile", "Tu perfil de PowerShell lo importa"), tr("Uninstall", "Desinstalar")),
            State::Outdated => (tr("Your profile imports an old version", "Tu perfil importa una versión antigua"), tr("Upgrade", "Actualizar")),
            State::Absent => (tr("Not in your PowerShell profile", "No está en tu perfil de PowerShell"), tr("Install", "Instalar")),
        };
        // Removing it needs nothing; adding it needs PowerShell.
        let usable = free && (self.state == State::Installed || shell == Some(true));
        if Self::card(ui, id_of(1, "module"), &mut y, "Command Not Found", text, Some(button), usable) {
            if self.state == State::Installed {
                self.change(not_found::uninstall);
            } else {
                self.start(Job::Install);
            }
            ui.wake_at(ui.now);
        }
        let mut x = 16.;
        if tool(ui, id_of(1, "check"), &mut x, y + 4., tr("Check again", "Comprobar de nuevo"), '\u{E72C}', free) {
            self.found = None;
            self.start(Job::Check);
        }
        y += ROW + 12.;
        let path = self.profile.display().to_string();
        ui.say(&path, CAPTION, 16., y + 8., w - 32., ui.th.ink2);
        y += 22.;
        if !self.log.is_empty() {
            let area = rect(16., y, w - 32., h - y - 10.);
            ui.scroll_area(id_of(1, "log"), area, |ui, top| top + ui.paragraph(&self.log, MONO, area.x, top, area.w - 14., ui.th.ink2));
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            Notice::Active(true) => self.look(),
            // A job ended; the next pass takes it in.
            Notice::Signal => self.collect(),
            _ => {}
        }
    }
}

pub(super) fn run(private: bool, icon: HICON) -> Result<()> {
    let wake = unsafe { CreateEventW(None, false, false, None) }?;
    let view = NotFoundWindow::new(profile_path().unwrap_or_default(), run_job, wake.0 as isize);
    show(Editor::CommandNotFound, private, (640., 600.), (480., 420.), icon, Some(wake), Box::new(view))
}
