//! The host: one thread, one message loop, one tray icon, one keyboard hook.
use crate::{file_windows::{self, Tool}, modules::{self, ALL, Cx, Module}, settings::{Props, Store, is_enabled}, settings_ui::{self, Window}, shell_menu::{self, Menu}, sys::{self, Bind, Event}};
use serde_json::Value;
use std::{fmt::Display, io::Write, path::PathBuf, rc::Rc, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::*,
        Globalization::GetUserDefaultUILanguage,
        Graphics::Gdi::*,
        Storage::FileSystem::*,
        System::{Com::*, RemoteDesktop::*, Threading::*},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

const T_RELOAD: usize = 0xFF00;
const MENU_EXIT: usize = 1;
const MENU_FOLDER: usize = 2;
const MENU_DISPLAY: usize = 3;
const MENU_SETTINGS: usize = 4;
const MENU_AWAKE: usize = 100;
const MENU_MODULE: usize = 200;

pub fn tr(en: &'static str, es: &'static str) -> &'static str {
    static SPANISH: OnceLock<bool> = OnceLock::new();
    if *SPANISH.get_or_init(|| unsafe { GetUserDefaultUILanguage() } & 0x3FF == 0x0A) { es } else { en }
}

static LOG: OnceLock<PathBuf> = OnceLock::new();

/// Errors go to a small log file; nothing is ever sent anywhere.
pub fn log_err<E: Display>(what: &str, r: std::result::Result<(), E>) {
    if let (Err(e), Some(path)) = (r, LOG.get())
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(f, "{} {what}: {e}", crate::logic::format_iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)));
    }
}

fn message(text: &str) {
    let text = sys::wide(text);
    unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("ToysRust"), MB_ICONINFORMATION) };
}

struct App {
    store: Rc<Store>,
    private: bool,
    modules: Vec<Option<Box<dyn Module>>>,
    /// Last settings given to each module, to skip files that did not really change.
    given: Vec<Value>,
    general: Value,
    icon: HICON,
}

impl App {
    /// Brings modules in line with the settings on disk.
    fn reload(&mut self) {
        match Store::read(&self.store.general_path()) {
            Ok(v) => self.general = v,
            // Being written right now: try again shortly.
            Err(_) => return sys::set_timer(T_RELOAD, 500),
        }
        for (index, info) in ALL.iter().enumerate() {
            if !is_enabled(&self.general, info.key, info.default_on) {
                self.modules[index] = None;
                self.given[index] = Value::Null;
                continue;
            }
            let Ok(cfg) = Store::read(&self.store.module_path(info.key)) else {
                sys::set_timer(T_RELOAD, 500);
                continue;
            };
            let fresh = self.modules[index].is_none();
            let module = self.modules[index].get_or_insert_with(|| (info.create)(Cx { index, store: self.store.clone(), private: self.private }));
            if fresh || self.given[index] != cfg {
                module.configure(&Props(&cfg));
                self.given[index] = cfg;
            }
        }
        self.modules.iter_mut().flatten().for_each(|m| m.files_changed());
        let mut binds = vec![];
        for (module, m) in self.modules.iter().enumerate() {
            let keys = m.iter().flat_map(|m| m.hotkeys()).filter(|(_, k, _)| k.key != 0);
            binds.extend(keys.map(|(id, key, repeat)| Bind { key, module, id, repeat }));
        }
        sys::set_binds(binds);
        sys::watch_keys(self.modules.iter().flatten().any(|m| m.watches_keys()));
    }

    fn tray(&self, action: NOTIFY_ICON_MESSAGE) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: sys::host(),
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: sys::WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        for (d, s) in data.szTip.iter_mut().zip("ToysRust".encode_utf16()) {
            *d = s;
        }
        let _ = unsafe { Shell_NotifyIconW(action, &data) };
    }

    fn panel(&self) {
        let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: sys::host(), uID: 1, ..Default::default() };
        let at = unsafe { Shell_NotifyIconGetRect(&id) }.unwrap_or_else(|_| {
            let p = sys::cursor();
            RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }
        });
        settings_ui::open_panel(&self.store.root, self.private, sys::host(), at);
    }

    /// Returns false if the user chose to exit.
    fn menu(&mut self) -> bool {
        let awake = Store::read(&self.store.module_path("Awake")).unwrap_or(Value::Null);
        let p = Props(&awake);
        let awake_items = modules::awake_menu(&p);
        let (mode, minutes) = (p.int("mode", 0, 0..=3), p.int("intervalHours", 0, 0..=9999) * 60 + p.int("intervalMinutes", 1, 0..=9999));
        let chosen = unsafe {
            let (Ok(menu), Ok(sub)) = (CreatePopupMenu(), CreatePopupMenu()) else { return true };
            let item = |m: HMENU, id: usize, text: &str, checked: bool| {
                let text = sys::wide(text);
                let _ = AppendMenuW(m, MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED }, id, PCWSTR(text.as_ptr()));
            };
            for (i, info) in ALL.iter().enumerate() {
                item(menu, MENU_MODULE + i, info.title, self.modules[i].is_some());
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            if self.modules[modules::index_of("Awake")].is_some() {
                for (i, (m, mins, text)) in awake_items.iter().enumerate() {
                    item(sub, MENU_AWAKE + i, text, *m == mode && (*mins == 0 || *mins == minutes));
                }
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
                item(sub, MENU_DISPLAY, tr("Keep the screen on", "Mantener la pantalla encendida"), p.bool("keepDisplayOn", false));
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, w!("Awake"));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            item(menu, MENU_SETTINGS, tr("Settings", "Ajustes"), false);
            item(menu, MENU_FOLDER, tr("Open settings folder", "Abrir carpeta de ajustes"), false);
            item(menu, MENU_EXIT, tr("Exit", "Salir"), false);
            let at = sys::cursor();
            // Required for the menu to close when clicking elsewhere.
            let _ = SetForegroundWindow(sys::host());
            let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, sys::host(), None);
            let _ = DestroyMenu(menu);
            id.0 as usize
        };
        match chosen {
            MENU_EXIT => return false,
            MENU_SETTINGS => settings_ui::open(&self.store.root, self.private, sys::host()),
            MENU_FOLDER => {
                let path = sys::wide(&self.store.root.to_string_lossy());
                unsafe { ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL) };
            }
            MENU_DISPLAY => log_err("save settings", modules::awake_toggle_display(&self.store)),
            i if (MENU_AWAKE..MENU_AWAKE + awake_items.len()).contains(&i) => {
                let (mode, minutes, _) = awake_items[i - MENU_AWAKE];
                log_err("save settings", modules::awake_set_mode(&self.store, mode, minutes));
            }
            i if (MENU_MODULE..MENU_MODULE + ALL.len()).contains(&i) => {
                let i = i - MENU_MODULE;
                let on = self.modules[i].is_none();
                log_err("save settings", self.store.set_enabled(ALL[i].key, on));
            }
            _ => return true,
        }
        self.reload();
        true
    }

    /// Returns false when it is time to exit.
    fn handle(&mut self, ev: Event) -> bool {
        match ev {
            Event::Quit => return false,
            Event::Tray(WM_LBUTTONUP) => self.panel(),
            Event::Tray(WM_RBUTTONUP | WM_CONTEXTMENU) => return self.menu(),
            Event::Tray(_) => {}
            Event::TaskbarCreated => self.tray(NIM_ADD),
            Event::Timer(T_RELOAD) => {
                sys::kill_timer(T_RELOAD);
                self.reload();
            }
            // Addressed to one module.
            Event::Hotkey { module, .. } => self.modules[module].iter_mut().for_each(|m| m.event(&ev)),
            Event::Timer(id) => self.modules.get_mut(id >> 8).and_then(|m| m.as_mut()).into_iter().for_each(|m| m.event(&ev)),
            _ => self.modules.iter_mut().flatten().for_each(|m| m.event(&ev)),
        }
        true
    }
}

/// Orange gear, drawn in code so the binary needs no image files.
fn make_icon(size: i32) -> Result<HICON> {
    let mut px = vec![0u32; (size * size) as usize];
    let (c, scale) = (size as f32 / 2., 32. / size as f32);
    for (i, p) in px.iter_mut().enumerate() {
        let mut hits = 0;
        for k in 0..16 {
            let x = ((i as i32 % size) as f32 + (k % 4) as f32 / 4. + 0.125 - c) * scale;
            let y = ((i as i32 / size) as f32 + (k / 4) as f32 / 4. + 0.125 - c) * scale;
            let (r, a) = (x.hypot(y), y.atan2(x));
            let rim = if (a * 8.).cos() > 0. { 15. } else { 12. };
            hits += (r < rim && r > 5.) as u32;
        }
        let a = hits * 255 / 16;
        let ch = |v: u32| v * a / 255;
        *p = a << 24 | ch(0xE8) << 16 | ch(0x6A) << 8 | ch(0x2C);
    }
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(px.as_ptr() as *const _));
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmColor: color, hbmMask: mask, ..Default::default() });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn prepare() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()
    }
}

fn icon_size() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16)
}

fn start(root: PathBuf, private: bool) -> Result<()> {
    prepare()?;
    std::fs::create_dir_all(&root)?;
    let host = sys::create_host()?;
    let mut app = App {
        store: Rc::new(Store { root }),
        private,
        modules: ALL.iter().map(|_| None).collect(),
        given: vec![Value::Null; ALL.len()],
        general: Value::Null,
        icon: make_icon(icon_size())?,
    };
    let _ = unsafe { WTSRegisterSessionNotification(host, NOTIFY_FOR_THIS_SESSION) };

    // PowerToys' named events let other programs trigger our modules.
    let mut handles = vec![unsafe {
        let dir = sys::wide(&app.store.root.to_string_lossy());
        FindFirstChangeNotificationW(PCWSTR(dir.as_ptr()), true, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME)?
    }];
    let mut signals = vec![];
    for (module, info) in ALL.iter().enumerate() {
        for (id, name) in info.signals.iter().enumerate() {
            let name = sys::wide(&format!("Local\\{name}{}", if private { "-private" } else { "" }));
            handles.push(unsafe { CreateEventW(None, false, false, PCWSTR(name.as_ptr())) }?);
            signals.push(Event::Hotkey { module, id: id as u8 });
        }
    }

    // Menus left by a run that did not end well; the enabled ones come back.
    if !private {
        Menu::ALL.into_iter().for_each(|m| log_err("context menu", shell_menu::remove(m)));
    }
    app.reload();
    let hook = sys::install_keyboard_hook()?;
    app.tray(NIM_ADD);

    let mut msg = MSG::default();
    'run: loop {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if let Some(ev) = sys::pop() {
            if !app.handle(ev) {
                break 'run;
            }
            continue;
        }
        let watched = sys::watched();
        let all: Vec<HANDLE> = handles.iter().copied().chain(watched.iter().map(|w| w.0)).collect();
        let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&all), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) }.0 as usize;
        match woke {
            0 => {
                let _ = unsafe { FindNextChangeNotification(handles[0]) };
                // Editors write in several steps; wait for the dust to settle.
                sys::set_timer(T_RELOAD, 150);
            }
            n if n < handles.len() => sys::push(signals[n - 1]),
            n if n < all.len() => sys::push(Event::Timer(watched[n - handles.len()].1)),
            _ => {}
        }
    }
    app.modules.clear();
    app.tray(NIM_DELETE);
    let _ = unsafe { UnhookWindowsHookEx(hook) };
    Ok(())
}

fn parse_rect(s: &str) -> Option<RECT> {
    let v: Vec<i32> = s.split(',').map(str::parse).collect::<std::result::Result<_, _>>().ok()?;
    let [left, top, right, bottom] = v[..] else { return None };
    Some(RECT { left, top, right, bottom })
}

/// `toysrust [--settings-dir DIR]`. With a private directory it also uses private event
/// names, so it can run next to PowerToys without the two reacting to each other's triggers.
/// The resident process starts itself again with `--settings` or `--panel RECT` to show a window, so
/// that all a window needs is gone when it is closed; `--host` then says which window is the resident one.
pub fn run() {
    let mut args = std::env::args_os().skip(1);
    let (mut private, mut window, mut host) = (None, None, HWND::default());
    let (mut tool, mut paths) = (None, vec![]);
    let usage = "toysrust [--settings] [--settings-dir DIR]";
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--settings") => window = Some(Window::Settings),
            Some("--panel") if let Some(r) = args.next().and_then(|a| parse_rect(a.to_str()?)) => window = Some(Window::Panel(r)),
            Some("--host") if let Some(h) = args.next().and_then(|a| a.to_str()?.parse::<usize>().ok()) => host = HWND(h as *mut _),
            Some("--settings-dir") if let Some(dir) = args.next() => private = Some(PathBuf::from(dir)),
            Some(flag) if let Some(t) = Tool::from_flag(flag) => tool = Some(t),
            _ if tool.is_some() => paths.push(file_windows::fix_path(a)),
            _ => return message(usage),
        }
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
    let log_dir = private.clone().map_or_else(|| local.join("ToysRust"), |d| d.with_extension("log.d"));
    let _ = std::fs::create_dir_all(&log_dir);
    let log = log_dir.join("toysrust.log");
    // A window adds to the log of the resident process.
    if window.is_none() && tool.is_none() {
        let _ = std::fs::remove_file(&log);
    }
    let _ = LOG.set(log);

    let is_private = private.is_some();
    let root = private.unwrap_or_else(|| local.join("Microsoft").join("PowerToys"));
    let result = if let Some(tool) = tool {
        prepare().and_then(|_| file_windows::run(tool, paths, root, is_private, make_icon(icon_size())?))
    } else if let Some(which) = window {
        prepare().and_then(|_| settings_ui::run(which, root, is_private, make_icon(icon_size())?, host))
    } else {
        if !is_private {
            // PowerToys' own mutex: neither program starts while the other one runs.
            let mutex = unsafe { CreateMutexW(None, true, w!("Local\\PowerToys_Runner_MSI_InstanceMutex")) };
            if mutex.is_err() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                return message(tr(
                    "PowerToys or ToysRust is already running. Exit it from its tray icon first.",
                    "PowerToys o ToysRust ya se está ejecutando. Ciérralo antes desde su icono de la bandeja.",
                ));
            }
            // Held until the process ends.
            std::mem::forget(mutex);
        }
        start(root, is_private)
    };
    if let Err(e) = result {
        log_err("startup", Err::<(), _>(&e));
        message(&format!("ToysRust: {e}"));
    }
}
