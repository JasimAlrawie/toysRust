//! Drives the real program on the current desktop. Takes focus for a few seconds, so it is opt-in:
//! `cargo test --release --test live -- --ignored --nocapture`
//! It uses a private settings directory and private event names: a running PowerToys is unaffected.
#![cfg(windows)]
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, process::{Child, Command}, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::*, Memory::*, Power::*, ProcessStatus::*, Threading::*},
        UI::{Accessibility::NotifyWinEvent, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

const PIN: &str = "AlwaysOnTopPinEvent-892e0aa2-cfa8-4cc4-b196-ddeb32314ce8";
const LESS: &str = "AlwaysOnTopDecreaseOpacityEvent-b2c3d4e5-f6a7-8901-bcde-f12345678901";
const PICK: &str = "ShowColorPickerEvent-8c46be2a-3e05-4186-b56b-4ae986ef2525";
const FIND: &str = "FindMyMouseTriggerEvent-5a9dc5f4-1c74-4f2f-a66f-1b9b6a2f9b23";
const LIGHT: &str = "MouseHighlighterTriggerEvent-1e3c9c3d-3fdf-4f9a-9a52-31c9b3c3a8f4";
const CROSS: &str = "MouseCrosshairsTriggerEvent-0d4c7f92-0a5c-4f5c-b64b-8a2a2f7e0b21";
const PINNED: PCWSTR = w!("AlwaysOnTop_Pinned");
const BACK: u32 = 0x00C08040; // BGR of the test window

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    let mut msg = MSG::default();
    while Instant::now() < end {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(4);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        pump(20);
    }
}
/// Never interrupt someone who is working: wait until the keyboard and mouse are quiet.
fn wait_for_idle() {
    let idle = || unsafe {
        let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut l).unwrap();
        windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(l.dwTime)
    };
    let end = Instant::now() + Duration::from_secs(3600);
    while idle() < 20_000 {
        assert!(Instant::now() < end, "the PC was never idle for 20 s; nothing was tested");
        std::thread::sleep(Duration::from_millis(500));
    }
}
fn focus(w: HWND) {
    unsafe {
        // Windows may refuse the focus, but this always puts it in front.
        if !ex(w, WS_EX_TOPMOST) {
            for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
                let _ = SetWindowPos(w, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        let other = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let attached = other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = SetForegroundWindow(w);
        if attached {
            let _ = AttachThreadInput(me, other, false);
        }
    }
}
unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn window() -> HWND {
    unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: w!("ToysRust.Test"), hbrBackground: CreateSolidBrush(COLORREF(BACK)), ..Default::default() };
        RegisterClassW(&wc);
        CreateWindowExW(WS_EX_LEFT, w!("ToysRust.Test"), w!("ToysRust live test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 300, 250, 640, 460, None, None, None, None).unwrap()
    }
}
fn signal(name: &str) {
    let name: Vec<u16> = format!("Local\\{name}-private\0").encode_utf16().collect();
    unsafe {
        let e = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())).expect("event exists");
        SetEvent(e).unwrap();
        CloseHandle(e).unwrap();
    }
}
/// Visible overlay windows of the program.
fn overlays(pid: u32) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = unsafe { &mut *(l.0 as *mut (u32, Vec<HWND>)) };
        let (mut pid, mut class) = (0, [0u16; 64]);
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let n = unsafe { GetClassNameW(h, &mut class) } as usize;
        if pid == v.0 && unsafe { IsWindowVisible(h) }.as_bool() && String::from_utf16_lossy(&class[..n]) == "ToysRust.Overlay" {
            v.1.push(h);
        }
        BOOL(1)
    }
    let mut v = (pid, vec![]);
    unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)).unwrap() };
    v.1
}
fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).unwrap() };
    r
}
/// Copy of a screen area, also saved as a BMP. Only ever used around our own test window.
fn shot(r: RECT, name: &str) -> impl Fn(i32, i32) -> u32 {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut px = vec![0u32; (w * h) as usize];
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        BitBlt(dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY).unwrap();
        SelectObject(dc, old);
        let header = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bi = BITMAPINFO { bmiHeader: header, ..Default::default() };
        GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
    let mut out = vec![b'B', b'M'];
    for v in [54 + w * h * 4, 0, 54, 40, w, -h, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    px.iter().for_each(|p| out.extend((p | 0xFF00_0000).to_le_bytes()));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("live");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.bmp")), out).unwrap();
    move |x, y| px[(y * w + x) as usize] & 0xFFFFFF
}
/// A real movement: `SetCursorPos` does not reach mouse hooks.
fn move_mouse(x: i32, y: i32) {
    let m = |i| unsafe { GetSystemMetrics(i) };
    let scale = |v: i32, start: i32, size: i32| ((v - start) * 65536 + size / 2) / size;
    let (dx, dy) = (scale(x, m(SM_XVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN)), scale(y, m(SM_YVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)));
    let mi = MOUSEINPUT { dx, dy, dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32) };
}
fn key(vk: VIRTUAL_KEY) {
    let input = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } };
    unsafe { SendInput(&[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}
fn alpha(h: HWND) -> Option<u8> {
    let mut a = 0;
    unsafe { GetLayeredWindowAttributes(h, None, Some(&mut a), None) }.ok().map(|_| a)
}
fn ex(h: HWND, bit: WINDOW_EX_STYLE) -> bool {
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & bit.0 != 0 }
}

struct Program {
    child: Child,
    dir: PathBuf,
}
impl Program {
    fn write(&self, module: &str, v: Value) {
        let p = if module.is_empty() { self.dir.clone() } else { self.dir.join(module) };
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("settings.json"), v.to_string()).unwrap();
    }
    fn report(&self, what: &str) {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, self.child.id()).unwrap();
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, size_of_val(&m) as u32).unwrap();
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            GetProcessTimes(h, a, b, c, d).unwrap();
            let cpu = (t[2].dwLowDateTime as u64 + t[3].dwLowDateTime as u64) / 10_000;
            println!("{what:<34} private {:>5.1} MB  working set {:>5.1} MB  cpu {cpu} ms", m.PrivateUsage as f64 / 1048576., m.WorkingSetSize as f64 / 1048576.);
            CloseHandle(h).unwrap();
        }
    }
}
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Only one test may use the desktop at a time.
static DESKTOP: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
#[ignore = "uses the real desktop"]
fn whole_program() {
    let _desktop = DESKTOP.lock();
    // Fails if another test already set it.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = std::env::temp_dir().join(format!("toysrust-live-{}", std::process::id()));
    let on = |awake: bool, cross: bool| json!({"enabled": {"AlwaysOnTop": true, "Awake": awake, "ColorPicker": true, "FindMyMouse": true, "MouseHighlighter": true, "MousePointerCrosshairs": cross, "FancyZones": false, "Measure Tool": false, "Shortcut Guide": false}, "keep": "me"});
    let child = Command::new(env!("CARGO_BIN_EXE_toysrust"));
    let start = |dir: &PathBuf, mut c: Command| Program { child: c.arg("--settings-dir").arg(dir).spawn().unwrap(), dir: dir.clone() };

    // Settings first: silent, no shortcuts shared with the real PowerToys.
    let none = json!({"win": false, "ctrl": false, "alt": false, "shift": false, "code": 0});
    let files = [
        ("", on(false, true)),
        ("AlwaysOnTop", json!({"properties": {"hotkey": {"value": none}, "increase-opacity-hotkey": {"value": none}, "decrease-opacity-hotkey": {"value": none},
            "sound-enabled": {"value": false}, "frame-accent-color": {"value": false}, "frame-color": {"value": "#FF00FF"}, "frame-thickness": {"value": 8}}})),
        ("ColorPicker", json!({"properties": {"ActivationShortcut": none, "copiedcolorrepresentation": "HEX"}})),
        ("FindMyMouse", json!({"properties": {"activation_method": {"value": 3}, "activation_shortcut": none, "animation_duration_ms": {"value": 200}, "background_color": {"value": "#C0000000"}}})),
        ("MouseHighlighter", json!({"properties": {"activation_shortcut": none, "ripple_mode": {"value": false}, "always_color": {"value": "#FF00FF00"}}})),
        ("MousePointerCrosshairs", json!({"properties": {"activation_shortcut": none, "crosshairs_opacity": {"value": 100}}})),
    ];
    for (m, v) in files {
        std::fs::create_dir_all(dir.join(m)).unwrap();
        std::fs::write(dir.join(m).join("settings.json"), v.to_string()).unwrap();
    }
    wait_for_idle();
    let user_window = unsafe { GetForegroundWindow() };
    // A window pinned by the real PowerToys must be left alone in private mode.
    let foreign = window();
    unsafe { SetPropW(foreign, PINNED, Some(HANDLE(1 as _))).unwrap() };
    let p = start(&dir, child);
    let pid = p.child.id();
    pump(1500);
    assert!(overlays(pid).is_empty(), "adopted a window pinned by PowerToys");
    p.report("idle after start");

    let mut old = POINT::default();
    unsafe { GetCursorPos(&mut old).unwrap() };
    let w = window();
    unsafe { DestroyWindow(foreign).unwrap() };
    pump(400);
    let r = rect(w);
    let area = RECT { left: r.left - 12, top: r.top - 12, right: r.right + 12, bottom: r.bottom + 12 };
    let mid = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    let (mx, my) = (mid.x - area.left, mid.y - area.top);
    unsafe { SetCursorPos(mid.x, mid.y).unwrap() };
    let focused = || {
        focus(w);
        pump(50);
        assert_eq!(unsafe { GetForegroundWindow() }, w, "test window lost focus; do not touch the PC while this runs");
    };

    // Always On Top
    focused();
    signal(PIN);
    until("window pinned", || ex(w, WS_EX_TOPMOST) && overlays(pid).len() == 1);
    pump(300);
    let px = shot(area, "always-on-top");
    // The frame lies behind the window, whose shadow darkens it.
    let magenta = |p: u32| p >> 16 == p & 255 && p >> 16 > 100 && p >> 8 & 255 == 0;
    let edge = (0..24).filter(|x| magenta(px(*x, my))).count();
    println!("frame: {edge} px of 8 visible");
    assert!((4..=9).contains(&edge), "frame not drawn on the left edge");
    assert!((0..24).any(|y| magenta(px(mx, y))), "frame not drawn on the top edge");
    p.report("one window pinned");
    unsafe { SetWindowPos(w, None, r.left + 40, r.top + 30, 0, 0, SWP_NOSIZE | SWP_NOZORDER).unwrap() };
    let follows = || overlays(pid).first().is_some_and(|o| (rect(*o).left - rect(w).left).abs() < 20 && (rect(*o).top - rect(w).top).abs() < 20);
    until("frame follows the window", follows);
    unsafe { SetWindowPos(w, None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER).unwrap() };
    focused();
    signal(LESS);
    until("opacity 90%", || alpha(w) == Some(229));
    signal(LESS);
    until("opacity 80%", || alpha(w) == Some(204));
    signal(PIN);
    until("unpinned and restored", || !ex(w, WS_EX_TOPMOST) && !ex(w, WS_EX_LAYERED) && overlays(pid).is_empty());

    // Find My Mouse
    let before = shot(area, "plain")(20, 60);
    signal(FIND);
    until("spotlight shown", || overlays(pid).len() == 1);
    pump(700);
    let px = shot(area, "find-my-mouse");
    println!("spotlight: centre {:06x}, corner {:06x} (was {before:06x})", px(mx, my + 40), px(30, 60));
    assert_ne!(px(mx, my + 40), px(30, 60), "no contrast between spotlight and surroundings");
    p.report("spotlight on");
    signal(FIND);
    until("spotlight gone", || overlays(pid).is_empty());

    // Crosshairs
    signal(CROSS);
    until("crosshairs shown", || overlays(pid).len() == 1);
    pump(300);
    let px = shot(area, "crosshairs");
    assert_eq!((px(mx - 60, my), px(mx + 60, my), px(mx, my - 60), px(mx, my + 60)), (0xFF0000, 0xFF0000, 0xFF0000, 0xFF0000));
    assert_eq!(px(mx + 10, my + 10), 0x4080C0, "gap around the pointer");
    move_mouse(mid.x + 50, mid.y + 40);
    pump(200);
    assert_eq!(shot(area, "crosshairs-moved")(mx - 60, my + 40), 0xFF0000, "crosshairs follow the pointer");
    move_mouse(mid.x, mid.y);
    signal(CROSS);
    until("crosshairs gone", || overlays(pid).is_empty());

    // Highlighter: the dot that follows the pointer (no clicks are injected)
    signal(LIGHT);
    until("highlighter shown", || overlays(pid).len() == 1);
    pump(300);
    assert_eq!(shot(area, "highlighter")(mx + 22, my - 5), 0x00FF00, "dot around the pointer");
    signal(LIGHT);
    until("highlighter gone", || overlays(pid).is_empty());

    // Color picker
    signal(PICK);
    until("picker shown", || overlays(pid).len() == 1);
    p.report("color picker open");
    key(VK_ESCAPE);
    until("picker closed by Esc", || overlays(pid).is_empty());
    let text = || unsafe {
        OpenClipboard(None).ok()?;
        let s = GetClipboardData(13).ok().map(|h| PCWSTR(GlobalLock(HGLOBAL(h.0)) as *const u16).to_string().unwrap());
        let _ = CloseClipboard();
        s
    };
    // Only when the clipboard can be put back exactly.
    let formats = unsafe { CountClipboardFormats() };
    if formats == 0 {
        signal(PICK);
        until("picker shown", || overlays(pid).len() == 1);
        key(VK_RETURN);
        until("picker closed by Enter", || overlays(pid).is_empty());
        until("color copied", || text().as_deref() == Some("4080c0"));
        assert_eq!(std::fs::read_to_string(dir.join("ColorPicker/colorHistory.json")).unwrap(), r#"["255|64|128|192"]"#);
        unsafe {
            OpenClipboard(None).unwrap();
            EmptyClipboard().unwrap();
            CloseClipboard().unwrap();
        }
    } else {
        println!("SKIPPED: copying a color (clipboard is in use, {formats} formats)");
    }

    // Awake, switched on through the settings files
    let required = || {
        let mut s = 0u32;
        let _ = unsafe { CallNtPowerInformation(SystemExecutionState, None, 0, Some(&mut s as *mut _ as *mut _), 4) };
        s & (ES_SYSTEM_REQUIRED.0 | ES_DISPLAY_REQUIRED.0)
    };
    let base = required();
    p.write("Awake", json!({"properties": {"mode": 1, "keepDisplayOn": true}}));
    p.write("", on(true, false));
    until("system kept awake", || required() == 3);
    p.write("Awake", json!({"properties": {"mode": 0, "keepDisplayOn": true}}));
    until("power plan back in charge", || required() == base);
    println!("awake: state {base} -> 3 -> {base}");

    // Disabled module ignores its trigger
    signal(CROSS);
    pump(400);
    assert!(overlays(pid).is_empty(), "disabled module still reacts");

    // Exiting while a window is pinned restores it
    focused();
    signal(PIN);
    until("pinned again", || ex(w, WS_EX_TOPMOST));
    p.report("before exit");
    // The one of this process: another test may have left one closing.
    let mut host = HWND::default();
    while let Ok(h) = unsafe { FindWindowExW(None, Some(host), w!("ToysRust.Host"), None) } {
        host = h;
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut owner)) };
        if owner == pid {
            break;
        }
    }
    unsafe { PostMessageW(Some(host), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    let mut p = p;
    let mut status = None;
    until("exit", || {
        status = p.child.try_wait().unwrap();
        status.is_some()
    });
    assert!(status.unwrap().success(), "{status:?}");
    assert!(!ex(w, WS_EX_TOPMOST), "window left pinned");
    focus(user_window);
    unsafe {
        let _ = DestroyWindow(w);
        let _ = SetCursorPos(old.x, old.y);
    }
    let log = std::fs::read_to_string(dir.with_extension("log.d").join("toysrust.log")).unwrap_or_default();
    assert_eq!(log, "", "errors were logged");
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(dir.with_extension("log.d")).unwrap();
}

/// Keys held by the test. Always released, even if it fails.
struct Held(VIRTUAL_KEY);
impl Held {
    fn send(&self, flags: KEYBD_EVENT_FLAGS) {
        let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: self.0, dwFlags: flags, ..Default::default() } } };
        unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
    }
    fn new(k: VIRTUAL_KEY) -> Self {
        let h = Self(k);
        h.send(KEYBD_EVENT_FLAGS(0));
        h
    }
}
impl Drop for Held {
    fn drop(&mut self) {
        self.send(KEYEVENTF_KEYUP);
    }
}

/// Zones without gaps and fully opaque, so screenshots of the monitor show nothing else.
/// Dragging is announced with the same events Windows sends, without moving the window.
#[test]
#[ignore = "uses the real desktop"]
fn fancy_zones() {
    let _desktop = DESKTOP.lock();
    // Fails if another test already set it.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = std::env::temp_dir().join(format!("toysrust-live-zones-{}", std::process::id()));
    let write = |path: &str, v: Value| {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v.to_string()).unwrap();
    };
    let off = ["Measure Tool", "Shortcut Guide", "AlwaysOnTop", "Awake", "ColorPicker", "FindMyMouse", "MouseHighlighter", "MousePointerCrosshairs"];
    let mut enabled: serde_json::Map<String, Value> = off.iter().map(|m| (m.to_string(), json!(false))).collect();
    enabled.insert("FancyZones".into(), json!(true));
    write("settings.json", json!({"enabled": enabled}));
    let none = json!({"win": false, "ctrl": false, "alt": false, "shift": false, "code": 0});
    // Zones without Shift: the real FancyZones, which wants it, stays out of the way.
    let settings = [("shiftDrag", json!(false)), ("overrideSnapHotkeys", json!(true)), ("mouseWheelLayoutSwitch", json!(true)), ("windowSwitching", json!(false)), ("quickLayoutSwitch", json!(false)),
        ("makeDraggedWindowTransparent", json!(false)), ("systemTheme", json!(false)), ("highlight_opacity", json!(100)), ("zoneColor", json!("#102030")), ("zoneHighlightColor", json!("#FF8000")),
        ("zoneBorderColor", json!("#FFFFFF")), ("zoneNumberColor", json!("#FFFF00")), ("editor_hotkey", none)];
    write("FancyZones/settings.json", json!({"properties": settings.into_iter().map(|(k, v)| (format!("fancyzones_{k}"), json!({"value": v}))).collect::<serde_json::Map<_, _>>()}));
    let columns = json!({"type": "columns", "zone-count": 3, "show-spacing": false, "spacing": 0});
    write("FancyZones/default-layouts.json", json!({"default-layouts": [{"monitor-configuration": "horizontal", "layout": columns}, {"monitor-configuration": "vertical", "layout": columns}]}));
    let two = |id: &str, name: &str, a: i32| json!({"uuid": id, "name": name, "type": "grid", "info": {"rows": 1, "columns": 2, "rows-percentage": [10000], "columns-percentage": [a, 10000 - a], "cell-child-map": [[0, 1]], "show-spacing": false, "spacing": 0, "sensitivity-radius": 20}});
    write("FancyZones/custom-layouts.json", json!({"custom-layouts": [two("{00000000-0000-0000-0000-00000000000A}", "Áncora & Co", 3000), two("{00000000-0000-0000-0000-00000000000B}", "Halves", 5000)]}));

    wait_for_idle();
    let user_window = unsafe { GetForegroundWindow() };
    let mut old = POINT::default();
    unsafe { GetCursorPos(&mut old).unwrap() };
    let child = Command::new(env!("CARGO_BIN_EXE_toysrust")).arg("--settings-dir").arg(&dir).spawn().unwrap();
    let p = Program { child, dir: dir.clone() };
    let pid = p.child.id();
    pump(1500);
    p.report("fancy zones idle");
    let w = window();
    pump(300);
    let work = unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi).unwrap();
        mi.rcWork
    };
    let (width, height) = (work.right - work.left, work.bottom - work.top);
    let to = |x: i32, y: i32| move_mouse(work.left + width * x / 100, work.top + height * y / 100);
    let event = |e: u32| unsafe { NotifyWinEvent(e, w, OBJID_WINDOW.0, 0) };
    let frame = || {
        let mut r = RECT::default();
        unsafe { windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(w, windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, 16).unwrap() };
        r
    };
    // Left and right edges of the visible frame, in percent of the work area; it must also be full height.
    let fills = |a: i32, b: i32| {
        let r = frame();
        let near = |v: i32, want: i32| (v - want).abs() <= 1;
        near(r.left, work.left + width * a / 300) && near(r.right, work.left + width * b / 300) && near(r.top, work.top) && near(r.bottom, work.bottom)
    };
    let marks = || unsafe { GetPropW(w, w!("FancyZones_zones-private")) }.0 as usize;
    let shown = || overlays(pid).len() == 1;

    // A dragged window is always in front; the zones go right behind it.
    focus(w);
    // Drag to the third column.
    to(50, 90);
    pump(100);
    event(EVENT_SYSTEM_MOVESIZESTART);
    until("zones shown", shown);
    pump(400);
    let px = shot(work, "zones");
    let at = |px: &dyn Fn(i32, i32) -> u32, x: i32| px(width * x / 100, height * 95 / 100);
    assert_eq!((at(&px, 10), at(&px, 45), at(&px, 90)), (0x102030, 0xFF8000, 0x102030), "middle zone highlighted");
    let number = (width * 5 / 6 - 40..width * 5 / 6 + 40).flat_map(|x| (height / 2 - 50..height / 2 + 50).map(move |y| (x, y))).filter(|(x, y)| px(*x, *y) == 0xFFFF00).count();
    println!("zone number: {number} pixels");
    assert!(number > 200, "number of the third zone not drawn");
    p.report("zones shown");
    to(90, 90);
    pump(200);
    let px = shot(work, "zones-moved");
    assert_eq!((at(&px, 45), at(&px, 90)), (0x102030, 0xFF8000), "highlight follows the pointer");
    event(EVENT_SYSTEM_MOVESIZEEND);
    until("window fills the third zone", || fills(200, 300));
    assert_eq!(marks(), 0b100);
    until("zones hidden", || overlays(pid).is_empty());
    p.report("window snapped");

    // Several zones with Ctrl.
    to(10, 90);
    event(EVENT_SYSTEM_MOVESIZESTART);
    until("zones shown again", shown);
    assert_eq!(marks(), 0, "released when the drag starts");
    {
        let _ctrl = Held::new(VK_CONTROL);
        pump(150);
        to(50, 90);
        pump(200);
        event(EVENT_SYSTEM_MOVESIZEEND);
        until("window fills two zones", || fills(0, 200));
    }
    assert_eq!(marks(), 0b011);

    // Win+arrow goes to the next zone.
    focus(w);
    pump(100);
    assert_eq!(unsafe { GetForegroundWindow() }, w, "test window lost focus; do not touch the PC while this runs");
    {
        let _win = Held::new(VK_LWIN);
        key(VK_RIGHT);
        pump(50);
    }
    until("arrow moves to the second zone", || fills(100, 200));

    // The wheel changes the layout while dragging and shows its name.
    to(10, 90);
    event(EVENT_SYSTEM_MOVESIZESTART);
    until("zones shown for the wheel", shown);
    pump(200);
    let mi = MOUSEINPUT { mouseData: -120i32 as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32) };
    pump(600);
    let px = shot(work, "zones-wheel");
    // The window is in the middle third, in front of the zones.
    assert_eq!((at(&px, 25), at(&px, 80)), (0xFF8000, 0x102030), "first custom layout: 30 % and 70 %");
    event(EVENT_SYSTEM_MOVESIZEEND);
    until("window fills 30 %", || fills(0, 90));

    // Layouts edited by another program are applied; ours keeps the file valid.
    let file = dir.join("FancyZones/applied-layouts.json");
    let mut applied: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for l in applied["applied-layouts"].as_array_mut().unwrap() {
        l["applied-layout"]["uuid"] = json!("{00000000-0000-0000-0000-00000000000B}");
        l["applied-layout"]["type"] = json!("custom");
    }
    std::fs::write(&file, applied.to_string()).unwrap();
    pump(600);
    to(90, 90);
    event(EVENT_SYSTEM_MOVESIZESTART);
    until("zones shown after the change", shown);
    pump(200);
    event(EVENT_SYSTEM_MOVESIZEEND);
    until("window fills the right half", || fills(150, 300));

    // A window closed in the middle of a drag.
    event(EVENT_SYSTEM_MOVESIZESTART);
    until("zones shown before closing", shown);
    unsafe { DestroyWindow(w).unwrap() };
    until("zones hidden when the window closes", || overlays(pid).is_empty());
    p.report("fancy zones at the end");
    unsafe { SetCursorPos(old.x, old.y).unwrap() };
    focus(user_window);
    drop(p);
    let log = std::fs::read_to_string(dir.with_extension("log.d").join("toysrust.log")).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(dir.with_extension("log.d")).unwrap();
    assert!(log.is_empty(), "errors in the log:\n{log}");
}

/// Titled or not, every visible window of the program.
fn visible(pid: u32) -> Vec<(HWND, String)> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let v = unsafe { &mut *(l.0 as *mut (u32, Vec<(HWND, String)>)) };
        let (mut pid, mut class) = (0, [0u16; 64]);
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let n = unsafe { GetClassNameW(h, &mut class) } as usize;
        let r = rect(h);
        if pid == v.0 && unsafe { IsWindowVisible(h) }.as_bool() && r.right > r.left {
            v.1.push((h, String::from_utf16_lossy(&class[..n])));
        }
        BOOL(1)
    }
    let mut v = (pid, vec![]);
    unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)).unwrap() };
    v.1
}
fn soon(mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        if f() {
            return true;
        }
        pump(20);
    }
    false
}
fn button(flags: MOUSE_EVENT_FLAGS) {
    let mi = MOUSEINPUT { dwFlags: flags, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32) };
}
fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).unwrap() };
    p
}
fn text(h: HWND) -> String {
    let mut buf = [0u16; 200];
    let n = unsafe { SendMessageW(h, WM_GETTEXT, Some(WPARAM(200)), Some(LPARAM(buf.as_mut_ptr() as isize))) }.0 as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// One pass over each of the other utilities, with one of them enabled at a time. Reports every failure at the end.
/// Left out: Light Switch (changes the theme), Advanced Paste (empties the clipboard) and Grab And Move (ignores
/// simulated input, as in PowerToys).
#[test]
#[ignore = "uses the real desktop"]
fn other_modules() {
    let _desktop = DESKTOP.lock();
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let dir = std::env::temp_dir().join(format!("toysrust-live-others-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let all = ["AlwaysOnTop", "Awake", "ColorPicker", "FancyZones", "FindMyMouse", "MouseHighlighter", "MousePointerCrosshairs", "CursorWrap", "MouseButtonLock", "AutoHideCursor", "AltWindowCycle",
        "MouseJump", "TextExtractor", "CropAndLock", "QuickAccent", "Measure Tool", "Shortcut Guide"];
    let enable = |m: &str| {
        let on: serde_json::Map<String, Value> = all.iter().map(|k| (k.to_string(), json!(*k == m))).collect();
        std::fs::write(dir.join("settings.json"), json!({"enabled": on}).to_string()).unwrap();
        pump(600);
    };
    wait_for_idle();
    let user_window = unsafe { GetForegroundWindow() };
    let old = cursor();
    enable("");
    let p = Program { child: Command::new(env!("CARGO_BIN_EXE_toysrust")).arg("--settings-dir").arg(&dir).spawn().unwrap(), dir: dir.clone() };
    let pid = p.child.id();
    pump(1000);
    let mut failed = vec![];
    let mut check = |what: &str, ok: bool| {
        println!("{} {what}", if ok { "ok    " } else { "FAILED" });
        if !ok {
            failed.push(what.to_string());
        }
    };
    let w = window();
    let (mx, my) = {
        let r = rect(w);
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    };
    let shown = || visible(pid).iter().filter(|(_, c)| c.starts_with("ToysRust.") && c != "ToysRust.Host").count();
    let photo = |name: &str| {
        if let Some((h, _)) = visible(pid).first() {
            let r = rect(*h);
            let _ = shot(r, name);
        }
    };

    enable("CursorWrap");
    signal("CursorWrapTriggerEvent-1f8452b5-4e6e-45b3-8b09-13f14a5900c9");
    pump(100);
    let m = |i| unsafe { GetSystemMetrics(i) };
    let (left, width) = (m(SM_XVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN));
    let row = cursor().y;
    move_mouse(left + 40, row);
    pump(50);
    let was_on = cursor().x;
    for _ in 0..12 {
        let mi = MOUSEINPUT { dx: -40, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() };
        unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }], size_of::<INPUT>() as i32) };
        pump(20);
    }
    println!("       cursor wrap: {was_on} -> {} of {width}", cursor().x);
    check("Cursor Wrap jumps to the other side", cursor().x > left + width / 2);

    enable("MouseButtonLock");
    focus(w);
    move_mouse(mx, my);
    pump(100);
    button(MOUSEEVENTF_RIGHTDOWN);
    pump(1500);
    button(MOUSEEVENTF_RIGHTUP);
    pump(100);
    let held = unsafe { GetAsyncKeyState(VK_RBUTTON.0 as i32) } < 0;
    button(MOUSEEVENTF_RIGHTDOWN);
    pump(50);
    button(MOUSEEVENTF_RIGHTUP);
    pump(200);
    check("Mouse Button Lock keeps the button down", held);
    check("Mouse Button Lock lets it go", unsafe { GetAsyncKeyState(VK_RBUTTON.0 as i32) } >= 0);
    key(VK_ESCAPE);

    enable("AutoHideCursor");
    focus(w);
    move_mouse(mx, my);
    pump(100);
    let hidden = || {
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        unsafe { GetCursorInfo(&mut c).unwrap() };
        // The program swaps the system cursors for empty ones, or the system hides it.
        let mut i = ICONINFO::default();
        c.flags != CURSOR_SHOWING || unsafe { GetIconInfo(c.hCursor.into(), &mut i) }.is_ok_and(|_| i.hbmColor.is_invalid() && {
            let mut b = BITMAP::default();
            unsafe { GetObjectW(i.hbmMask.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut _)) };
            let mut bits = vec![0u8; (b.bmWidthBytes * b.bmHeight) as usize];
            unsafe { GetBitmapBits(i.hbmMask, bits.len() as i32, bits.as_mut_ptr() as *mut _) };
            let (and, xor) = bits.split_at(bits.len() / 2);
            and.iter().all(|b| *b == 0xFF) && xor.iter().all(|b| *b == 0)
        })
    };
    check("Auto Hide Cursor: visible before", !hidden());
    key(VK_A);
    check("Auto Hide Cursor hides it while typing", soon(hidden));
    for i in 1..=6 {
        move_mouse(mx + 10 * i, my + 10 * i);
        pump(20);
    }
    check("Auto Hide Cursor shows it again", soon(|| !hidden()));

    enable("AltWindowCycle");
    let second = window();
    focus(second);
    pump(200);
    {
        let _alt = Held::new(VK_MENU);
        pump(50);
        key(VK_OEM_3);
        pump(400);
        photo("alt-window-cycle");
    }
    check("Alt Window Cycle goes to the other window", soon(|| unsafe { GetForegroundWindow() } == w));
    unsafe { DestroyWindow(second).unwrap() };

    enable("QuickAccent");
    let edit = unsafe { CreateWindowExW(WS_EX_LEFT, w!("EDIT"), w!(""), WS_CHILD | WS_VISIBLE, 20, 20, 300, 30, Some(w), None, None, None).unwrap() };
    focus(w);
    unsafe { SetFocus(Some(edit)).unwrap() };
    pump(200);
    {
        let _e = Held::new(VK_E);
        pump(60);
        key(VK_SPACE);
        check("Quick Accent shows its bar", soon(|| shown() > 0));
        pump(300);
        photo("quick-accent");
    }
    pump(400);
    println!("       quick accent wrote {:?}", text(edit));
    check("Quick Accent writes one accented letter", text(edit).chars().count() == 1 && text(edit) != "e");
    unsafe { DestroyWindow(edit).unwrap() };

    let mut opens = |module: &str, event: &str, name: &str| {
        enable(module);
        focus(w);
        pump(100);
        signal(event);
        let open = soon(|| shown() > 0);
        check(&format!("{module} opens"), open);
        pump(700);
        // These show the whole desktop of the user.
        if !["TextExtractor", "MouseJump"].contains(&module) {
            photo(name);
        }
        key(VK_ESCAPE);
        pump(200);
        if shown() > 0 {
            key(VK_ESCAPE);
        }
        check(&format!("{module} closes with Esc"), soon(|| shown() == 0));
    };
    move_mouse(mx, my);
    opens("MouseJump", "MouseJumpEvent-aa0be051-3396-4976-b7ba-1a9cc7d236a5", "mouse-jump");
    opens("TextExtractor", "PowerOCREvent-dc864e06-e1af-4ecc-9078-f98bee745e3a", "text-extractor");
    opens("Shortcut Guide", "ShortcutGuide-TriggerEvent-d4275ad3-2531-4d19-9252-c0becbd9b496", "shortcut-guide");
    opens("Measure Tool", "MeasureToolEvent-3d46745f-09b3-4671-a577-236be7abd199", "screen-ruler");
    opens("CropAndLock", "PowerToysCropAndLockThumbnailEvent-1637be50-da72-46b2-9220-b32b206b2434", "crop-and-lock");

    p.report("after all");
    // The settings window, in its own process.
    enable("");
    let mut ui = Command::new(env!("CARGO_BIN_EXE_toysrust")).arg("--settings").arg("--settings-dir").arg(&dir).spawn().unwrap();
    let find = || visible(ui.id()).into_iter().find(|(_, c)| c == "ToysRust.Settings-private");
    check("settings window opens", soon(|| find().is_some()));
    pump(800);
    if let Some((h, _)) = find() {
        let _ = shot(rect(h), "settings-window");
        unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    }
    check("settings window closes", soon(|| ui.try_wait().unwrap().is_some_and(|s| s.success())));
    let _ = ui.kill();
    // The editors and the file tools, each in its own process too.
    let sample = dir.join("sample.txt");
    std::fs::write(&sample, "x").unwrap();
    let keys = dir.join("sample.reg");
    std::fs::write(&keys, "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Sample]\r\n\"Name\"=\"value\"\r\n").unwrap();
    for flag in ["--zones", "--keyboard-editor", "--color-editor", "--rename", "--locksmith", "--registry", "--cmd-not-found", "--hosts", "--environment", "--advanced-paste", "--peek"] {
        let mut c = Command::new(env!("CARGO_BIN_EXE_toysrust"));
        c.arg("--settings-dir").arg(&dir).arg(flag);
        if ["--rename", "--locksmith", "--peek"].contains(&flag) {
            c.arg(&sample);
        } else if flag == "--registry" {
            c.arg(&keys);
        }
        let mut ui = c.spawn().unwrap();
        // Peek's preview hosts are owned pop-ups of the same process: close the Peek window itself.
        let find = || visible(ui.id()).into_iter().find(|(_, c)| c.starts_with("ToysRust.") && !c.starts_with("ToysRust.PeekH"));
        check(&format!("{flag} opens"), soon(|| find().is_some()));
        pump(800);
        if let Some((h, _)) = find() {
            // These show what the user has: they are not photographed.
            if !["--hosts", "--environment", "--advanced-paste"].contains(&flag) {
                let _ = shot(rect(h), flag.trim_start_matches('-'));
            }
            unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
        }
        check(&format!("{flag} closes"), soon(|| ui.try_wait().unwrap().is_some_and(|s| s.success())));
        let _ = ui.kill();
    }

    focus(user_window);
    unsafe {
        let _ = DestroyWindow(w);
        let _ = SetCursorPos(old.x, old.y);
    }
    drop(p);
    let log = std::fs::read_to_string(dir.with_extension("log.d").join("toysrust.log")).unwrap_or_default();
    check(&format!("no errors logged {log}"), log.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(dir.with_extension("log.d"));
    assert!(failed.is_empty(), "{failed:#?}");
}
