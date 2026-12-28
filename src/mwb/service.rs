//! Mouse Without Borders' service mode: controlling this PC from another one while it shows the lock
//! or login screen. Only installed if the user asks for it.
//!
//! The service runs as SYSTEM, so nothing it uses can be written without being an administrator: it
//! runs a copy of the program in Program Files, with a copy of the settings taken when installing.
//! It starts an agent on the console's secure desktop, which only takes mouse and keyboard: no
//! clipboard and no files.
//!
//! shortcut: UAC prompts keep the ports with the user's process, and Ctrl+Alt+Del is not sent
//! (`SendSAS`). Pairing and layout changes need the option turned off and on again.
use super::{
    engine::{Content, Desk, ENCRYPTED, Engine, MouseInput, Setup},
    machines::Screens,
    net::Post,
    options::Options,
    wire,
};
use crate::{
    modules::mouse_without_borders::{KEY, Pc, machine_name},
    settings::{Props, Store},
    sys,
};
use serde_json::Value;
use std::{fs, io, net::{IpAddr, Ipv4Addr, Ipv6Addr}, path::{Path, PathBuf}, process::Command, sync::atomic::{AtomicUsize, Ordering}};
use windows::{
    Win32::{
        Foundation::*,
        Security::*,
        System::{RemoteDesktop::WTSGetActiveConsoleSessionId, Services::*, StationsAndDesktops::*, SystemInformation::GetSystemDirectoryW, Threading::*},
        UI::{HiDpi::*, Shell::*},
    },
    core::*,
};

/// Run elevated, with the settings folder as argument.
pub const INSTALL: &str = "--mwb-service-install";
/// Run elevated.
pub const REMOVE: &str = "--mwb-service-remove";
const SERVICE: &str = "--mwb-service";
const AGENT: &str = "--mwb-secure";
const NAME: PCWSTR = w!("ToysRust.MWB.Service");
const RULE: &str = "ToysRust Mouse Without Borders";
const CONFIG: &str = "mwb.json";

/// Signalled to stop the service.
static STOP: AtomicUsize = AtomicUsize::new(0);
static STATUS: AtomicUsize = AtomicUsize::new(0);

/// True if `args` was one of the service's, which has then run.
pub fn dispatch(args: &[std::ffi::OsString]) -> Option<io::Result<()>> {
    match args.first()?.to_str()? {
        INSTALL => Some(args.get(1).ok_or_else(|| io::ErrorKind::InvalidInput.into()).and_then(|root| install(Path::new(root)))),
        REMOVE => Some(remove()),
        SERVICE => Some(serve()),
        AGENT => Some(agent()),
        _ => None,
    }
}

fn known(id: &GUID) -> io::Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let s = p.to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        Ok(PathBuf::from(s.map_err(io::Error::other)?))
    }
}

/// Where the service's copy lives: only administrators write there.
fn home() -> io::Result<PathBuf> {
    Ok(known(&FOLDERID_ProgramFiles)?.join("ToysRust").join("Service"))
}

/// A program of Windows' own, by full path.
fn system(exe: &str, args: &[&str]) -> io::Result<()> {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..n])).join(exe);
    let status = std::os::windows::process::CommandExt::creation_flags(Command::new(path).args(args), CREATE_NO_WINDOW.0).status()?;
    status.success().then_some(()).ok_or_else(|| io::Error::other(format!("{exe}: {status}")))
}

/// What the agent does with the user's settings.
fn secure(v: &Value) -> Option<Options> {
    let mut o = Options::read(&Props(v));
    (wire::key_is_valid(&o.key) && !o.key.starts_with(ENCRYPTED)).then(|| {
        o.share_clipboard = false;
        o.transfer_file = false;
        o
    })
}

// ---- installing ------------------------------------------------------------

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn manager(access: u32) -> Result<Handle> {
    unsafe { OpenSCManagerW(None, None, access).map(Handle) }
}

/// Whether the service is registered. Needs no rights.
pub fn installed() -> bool {
    manager(SC_MANAGER_CONNECT).is_ok_and(|m| unsafe { OpenServiceW(m.0, NAME, SERVICE_QUERY_STATUS).map(Handle) }.is_ok())
}

fn install(root: &Path) -> io::Result<()> {
    let settings = Store::read(&Store { root: root.to_path_buf() }.module_path(KEY))?;
    let options = secure(&settings).ok_or_else(|| io::Error::other("Mouse Without Borders: no usable security key"))?;
    remove()?;
    let dir = home()?;
    fs::create_dir_all(&dir)?;
    let exe = dir.join("toysrust.exe");
    fs::copy(std::env::current_exe()?, &exe)?;
    // The key is for SYSTEM and administrators only, before it is written.
    let config = dir.join(CONFIG);
    fs::write(&config, "")?;
    system("icacls.exe", &[&config.to_string_lossy(), "/inheritance:r", "/grant:r", "*S-1-5-18:F", "*S-1-5-32-544:F"])?;
    fs::write(&config, settings.to_string())?;
    let program = format!("program={}", exe.display());
    let ports = format!("localport={},{}", options.port, options.port + 1);
    system("netsh.exe", &["advfirewall", "firewall", "add", "rule", &format!("name={RULE}"), "dir=in", "action=allow", "protocol=tcp", &program, &ports])?;
    let command = HSTRING::from(format!("\"{}\" {SERVICE}", exe.display()));
    unsafe {
        let m = manager(SC_MANAGER_CREATE_SERVICE)?;
        let s = Handle(CreateServiceW(m.0, NAME, NAME, SERVICE_START, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START, SERVICE_ERROR_NORMAL, &command, None, None, None, None, None)?);
        StartServiceW(s.0, None)?;
    }
    Ok(())
}

fn remove() -> io::Result<()> {
    if installed() {
        unsafe {
            let m = manager(SC_MANAGER_CONNECT)?;
            // DELETE, from the standard rights.
            let s = Handle(OpenServiceW(m.0, NAME, SERVICE_STOP | SERVICE_QUERY_STATUS | 0x0001_0000)?);
            let mut status = SERVICE_STATUS::default();
            let _ = ControlService(s.0, SERVICE_CONTROL_STOP, &mut status);
            for _ in 0..50 {
                if QueryServiceStatus(s.0, &mut status).is_err() || status.dwCurrentState == SERVICE_STOPPED {
                    break;
                }
                Sleep(100);
            }
            DeleteService(s.0)?;
        }
    }
    // There is none the first time.
    let _ = system("netsh.exe", &["advfirewall", "firewall", "delete", "rule", &format!("name={RULE}")]);
    let dir = home()?;
    for _ in 0..50 {
        match fs::remove_dir_all(&dir) {
            Ok(()) => break,
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            // The program may take a moment to leave.
            Err(_) => unsafe { Sleep(100) },
        }
    }
    Ok(())
}

// ---- the service -----------------------------------------------------------

fn report(state: SERVICE_STATUS_CURRENT_STATE) {
    let status = SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwControlsAccepted: SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN, ..Default::default() };
    let handle = SERVICE_STATUS_HANDLE(STATUS.load(Ordering::SeqCst) as *mut _);
    let _ = unsafe { SetServiceStatus(handle, &status) };
}

unsafe extern "system" fn control(code: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    if code == SERVICE_CONTROL_STOP || code == SERVICE_CONTROL_SHUTDOWN {
        report(SERVICE_STOP_PENDING);
        let _ = unsafe { SetEvent(HANDLE(STOP.load(Ordering::SeqCst) as *mut _)) };
    }
    0
}

unsafe extern "system" fn service_main(_: u32, _: *mut PWSTR) {
    let Ok(stop) = (unsafe { CreateEventW(None, true, false, None) }) else { return };
    STOP.store(stop.0 as usize, Ordering::SeqCst);
    let Ok(status) = (unsafe { RegisterServiceCtrlHandlerExW(NAME, Some(control), None) }) else { return };
    STATUS.store(status.0 as usize, Ordering::SeqCst);
    report(SERVICE_RUNNING);
    // The agent and its session.
    let mut agent: Option<(HANDLE, u32)> = None;
    let end = |a: &mut Option<(HANDLE, u32)>| {
        if let Some((process, _)) = a.take() {
            unsafe {
                let _ = TerminateProcess(process, 0);
                let _ = CloseHandle(process);
            }
        }
    };
    while unsafe { WaitForSingleObject(stop, 1000) } == WAIT_TIMEOUT {
        let session = unsafe { WTSGetActiveConsoleSessionId() };
        if agent.is_some_and(|(p, s)| s != session || unsafe { WaitForSingleObject(p, 0) } != WAIT_TIMEOUT) {
            end(&mut agent);
        }
        // No console session while it is being switched.
        if agent.is_none() && session != u32::MAX {
            agent = launch(session).ok().map(|p| (p, session));
        }
    }
    end(&mut agent);
    report(SERVICE_STOPPED);
}

/// Our own SYSTEM token, moved to `session`, on its secure desktop.
fn launch(session: u32) -> Result<HANDLE> {
    let exe = std::env::current_exe().map_err(|_| E_FAIL)?;
    let mut command: Vec<u16> = format!("\"{}\" {AGENT}", exe.display()).encode_utf16().chain([0]).collect();
    let mut desktop: Vec<u16> = "winsta0\\winlogon\0".encode_utf16().collect();
    unsafe {
        let (mut own, mut token) = (HANDLE::default(), HANDLE::default());
        OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE | TOKEN_QUERY, &mut own)?;
        let copied = DuplicateTokenEx(own, TOKEN_ALL_ACCESS, None, SecurityImpersonation, TokenPrimary, &mut token);
        let _ = CloseHandle(own);
        copied?;
        let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desktop.as_mut_ptr()), ..Default::default() };
        let mut process = PROCESS_INFORMATION::default();
        let started = SetTokenInformation(token, TokenSessionId, (&raw const session).cast(), 4)
            .and_then(|_| CreateProcessAsUserW(Some(token), None, Some(PWSTR(command.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, None, &startup, &mut process));
        let _ = CloseHandle(token);
        started?;
        let _ = CloseHandle(process.hThread);
        Ok(process.hProcess)
    }
}

fn serve() -> io::Result<()> {
    let mut name: Vec<u16> = "ToysRust.MWB.Service\0".encode_utf16().collect();
    let table = [SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(name.as_mut_ptr()), lpServiceProc: Some(service_main) }, SERVICE_TABLE_ENTRYW::default()];
    Ok(unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }?)
}

// ---- the agent -------------------------------------------------------------

/// This PC on its secure desktop: the pointer and the keys, nothing else.
struct Secure(Pc);

impl Desk for Secure {
    fn now(&self) -> u64 {
        self.0.now()
    }
    fn screens(&self) -> Screens {
        self.0.screens()
    }
    fn cursor(&self) -> (i32, i32) {
        self.0.cursor()
    }
    fn set_cursor(&mut self, at: (i32, i32)) {
        self.0.set_cursor(at);
    }
    fn mouse(&mut self, input: MouseInput) {
        self.0.mouse(input);
    }
    fn key(&mut self, vk: u16, up: bool, extended: bool) {
        self.0.key(vk, up, extended);
    }
    fn release_modifiers(&mut self) {
        self.0.release_modifiers();
    }
    fn hide_cursor(&mut self, _: bool) {}
    fn lock(&mut self) {}
    fn fullscreen(&self, _: &[String]) -> bool {
        false
    }
    fn notify(&mut self, _: &str) {}
    fn set_clipboard(&mut self, _: Content) {}
    fn open(&mut self, _: PathBuf, _: Post) {}
    fn probe_drag(&mut self) {}
}

/// Whether the screen in front is the lock, login or UAC one.
fn on_secure_desktop() -> bool {
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) else { return false };
        let mut name = [0u16; 64];
        let got = GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32, None);
        let _ = CloseDesktop(desktop);
        got.is_ok() && String::from_utf16_lossy(&name).trim_end_matches('\0').eq_ignore_ascii_case("Winlogon")
    }
}

fn agent() -> io::Result<()> {
    let dir = home()?;
    // Only the installed copy: it reads and writes beside itself.
    if std::env::current_exe()?.parent() != Some(dir.as_path()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let options = secure(&Store::read(&dir.join(CONFIG))?).ok_or(io::ErrorKind::InvalidData)?;
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let wake = unsafe { CreateEventW(None, false, false, None) }?;
    let mut engine: Option<Engine<Secure>> = None;
    let mut ticked = sys::now();
    loop {
        let _ = unsafe { WaitForSingleObject(wake, 500) };
        if !on_secure_desktop() {
            // Frees the ports for the user's process.
            engine = None;
            continue;
        }
        let e = engine.get_or_insert_with(|| {
            let bind = vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED), IpAddr::V6(Ipv6Addr::UNSPECIFIED)];
            let setup = Setup { name: machine_name(), bind, inbox: dir.join("inbox"), drops: dir.join("inbox") };
            let wake = wake.0 as usize;
            Engine::new(options.clone(), setup, Secure(Pc::headless()), move || {
                let _ = unsafe { SetEvent(HANDLE(wake as *mut _)) };
            })
        });
        // The user's process may still have the ports.
        if !e.listening() {
            e.start();
        }
        e.pump();
        if sys::now() - ticked >= 60_000 {
            ticked = sys::now();
            e.tick();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_agent_takes_no_clipboard_or_files_and_needs_a_key() {
        let v = |key: &str| json!({ "properties": { "SecurityKey": { "value": key }, "ShareClipboard": { "value": true }, "TransferFile": { "value": true } } });
        let o = secure(&v("abcdEFGH12345678")).unwrap();
        assert!(!o.share_clipboard && !o.transfer_file);
        assert!(secure(&v("")).is_none() && secure(&v("short")).is_none() && secure(&v("mwb-dpapi:abcdEFGH12345678")).is_none());
        assert!(dispatch(&["--settings".into()]).is_none() && dispatch(&[INSTALL.into()]).unwrap().is_err());
    }
}
