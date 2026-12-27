//! Thin Win32 layer. Every callback (hooks, WinEvents, window procedures) only queues an `Event`;
//! the main loop hands them to modules one at a time, so module code is never re-entered.
use crate::settings::Hotkey;
use std::{cell::{Cell, RefCell}, collections::VecDeque, ffi::c_void};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, SystemInformation::GetTickCount64, Threading::*},
        UI::{Accessibility::*, Controls::WM_MOUSELEAVE, HiDpi::*, Input::{KeyboardAndMouse::*, *}, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const CLASS_HOST: PCWSTR = w!("ToysRust.Host");
pub const CLASS_OVERLAY: PCWSTR = w!("ToysRust.Overlay");
pub const CLASS_PANEL: PCWSTR = w!("ToysRust.Panel");
/// Marks input we inject, so our own hook ignores it (same value PowerToys uses).
const INJECTED_TAG: usize = 0x110;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Hotkey { module: usize, id: u8 },
    Key { vk: u32, down: bool },
    Mouse { msg: u32, pt: POINT, time: u32, wheel: i16 },
    RawMouse { dx: i32, dy: i32, button: bool },
    Win { event: u32, hwnd: HWND, object: i32, child: i32 },
    Timer(usize),
    Repaint(HWND),
    /// Mouse, keyboard, focus and close messages of a window made with `create_panel`.
    Panel { hwnd: HWND, msg: u32, wp: usize, lp: isize },
    SessionLock(bool),
    PowerResume,
    /// Resolution, monitors or taskbar changed.
    DisplayChange,
    Tray(u32),
    TaskbarCreated,
    Quit,
}

#[derive(Clone, Copy)]
pub struct Bind {
    pub key: Hotkey,
    pub module: usize,
    pub id: u8,
    /// Whether holding the keys fires repeatedly.
    pub repeat: bool,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static BINDS: RefCell<Vec<Bind>> = const { RefCell::new(Vec::new()) };
    static WATCH_KEYS: Cell<bool> = const { Cell::new(false) };
    /// Module that currently owns clicks and Esc/Enter/Space (the color picker), if any.
    static CAPTURE: Cell<bool> = const { Cell::new(false) };
    /// A window is being dragged: Shift and Ctrl are reported, and Shift is kept from the window.
    static DRAG_KEYS: Cell<bool> = const { Cell::new(false) };
    /// The wheel is being used by a module, so it must not scroll anything.
    static TAKE_WHEEL: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<u32> = const { Cell::new(0) };
    static HOST: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static MOUSE: RefCell<(u32, Option<HHOOK>)> = const { RefCell::new((0, None)) };
    static RAW: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub fn push(ev: Event) {
    QUEUE.with_borrow_mut(|q| {
        // Only the latest position matters, so a slow frame never builds a backlog.
        if let (Event::Mouse { msg: WM_MOUSEMOVE, .. }, Some(last @ Event::Mouse { msg: WM_MOUSEMOVE, .. })) = (ev, q.back_mut()) {
            *last = ev;
        } else {
            q.push_back(ev);
        }
    })
}
pub fn pop() -> Option<Event> {
    QUEUE.with_borrow_mut(|q| q.pop_front())
}
pub fn set_binds(b: Vec<Bind>) {
    BINDS.set(b);
}
pub fn binds() -> Vec<Bind> {
    BINDS.with_borrow(Clone::clone)
}
pub fn watch_keys(on: bool) {
    WATCH_KEYS.set(on);
}
pub fn capture_input(on: bool) {
    CAPTURE.set(on);
}
pub fn drag_keys(on: bool) {
    DRAG_KEYS.set(on);
}
pub fn take_wheel(on: bool) {
    TAKE_WHEEL.set(on);
}
pub fn host() -> HWND {
    HOST.get()
}
pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}
pub fn cursor() -> POINT {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}
pub fn set_timer(id: usize, ms: u32) {
    unsafe { SetTimer(Some(host()), id, ms, None) };
}
pub fn kill_timer(id: usize) {
    let _ = unsafe { KillTimer(Some(host()), id) };
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.unwrap_or_default().into()
}

// ---- keyboard hook -------------------------------------------------------

pub fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}
pub fn win_down() -> bool {
    is_down(VK_LWIN) || is_down(VK_RWIN)
}

unsafe extern "system" fn keyboard_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(None, code, wp, lp) };
    if code < 0 {
        return pass();
    }
    let info = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
    if info.dwExtraInfo == INJECTED_TAG {
        return pass();
    }
    let (vk, down) = (info.vkCode, matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN));
    let repeated = down && HELD.replace(if down { vk } else { 0 }) == vk;

    if CAPTURE.get() && [VK_ESCAPE, VK_RETURN, VK_SPACE].iter().any(|k| k.0 as u32 == vk) {
        push(Event::Key { vk, down });
        return LRESULT(1);
    }
    if down {
        let key = Hotkey { win: win_down(), ctrl: is_down(VK_CONTROL), shift: is_down(VK_SHIFT), alt: is_down(VK_MENU), key: vk as u8 };
        if let Some(b) = BINDS.with_borrow(|b| b.iter().find(|b| b.key == key).copied()) {
            if !repeated || b.repeat {
                push(Event::Hotkey { module: b.module, id: b.id });
            }
            if WATCH_KEYS.get() {
                // A shortcut was typed: whoever waits for a lone key must know.
                push(Event::Key { vk, down });
            }
            mask_win_key();
            return LRESULT(1);
        }
    }
    let is = |k: &[VIRTUAL_KEY]| k.iter().any(|k| k.0 as u32 == vk);
    let shift = is(&[VK_SHIFT, VK_LSHIFT, VK_RSHIFT]);
    let dragging = DRAG_KEYS.get() && (shift || is(&[VK_CONTROL, VK_LCONTROL, VK_RCONTROL]));
    if WATCH_KEYS.get() || dragging {
        push(Event::Key { vk, down });
    }
    if dragging && shift && down { LRESULT(1) } else { pass() }
}

/// Without another key between Win down and Win up, Windows would open Start.
pub fn mask_win_key() {
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(0xFF), dwFlags: KEYEVENTF_KEYUP, dwExtraInfo: INJECTED_TAG, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], size_of::<INPUT>() as i32) };
}

/// Hands a swallowed arrow or digit back to Windows. The modifiers are still held by the user.
pub fn replay_key(vk: u8) {
    let extended = (VK_LEFT.0..=VK_DOWN.0).contains(&(vk as u16));
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk as u16), dwFlags: if extended { KEYEVENTF_EXTENDEDKEY } else { Default::default() }, dwExtraInfo: INJECTED_TAG, ..Default::default() };
    unsafe { SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], size_of::<INPUT>() as i32) };
}

/// Does nothing, but counts as input: that allows us to change the foreground window.
pub fn empty_input() {
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32) };
}

pub fn install_keyboard_hook() -> Result<HHOOK> {
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(instance()), 0) }
}

// ---- mouse ---------------------------------------------------------------

unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
        let msg = wp.0 as u32;
        push(Event::Mouse { msg, pt: info.pt, time: info.time, wheel: (info.mouseData >> 16) as i16 });
        if (CAPTURE.get() && msg != WM_MOUSEMOVE) || (TAKE_WHEEL.get() && msg == WM_MOUSEWHEEL) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// The low-level mouse hook exists only while some module (one bit each) needs it.
pub fn use_mouse_hook(module: usize, on: bool) {
    MOUSE.with_borrow_mut(|(users, hook)| {
        *users = if on { *users | 1 << module } else { *users & !(1 << module) };
        if *users != 0 && hook.is_none() {
            *hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(instance()), 0) }.ok();
        } else if *users == 0
            && let Some(h) = hook.take()
        {
            let _ = unsafe { UnhookWindowsHookEx(h) };
        }
    })
}

/// Raw input is cheaper than a hook when we only need to observe movement.
pub fn use_raw_mouse(on: bool) {
    if RAW.replace(on) != on {
        let dev = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { host() } else { HWND::default() },
        };
        let _ = unsafe { RegisterRawInputDevices(&[dev], size_of::<RAWINPUTDEVICE>() as u32) };
    }
}

fn on_raw_input(lp: LPARAM) {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let got = unsafe {
        GetRawInputData(HRAWINPUT(lp.0 as *mut c_void), RID_INPUT, Some(&mut raw as *mut _ as *mut c_void), &mut size, size_of::<RAWINPUTHEADER>() as u32)
    };
    if got == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE.0 {
        return;
    }
    thread_local!(static LAST_ABS: Cell<Option<(i32, i32)>> = const { Cell::new(None) });
    let m = unsafe { raw.data.mouse };
    let (mut dx, mut dy) = (m.lLastX, m.lLastY);
    // VMs and remote sessions report absolute positions.
    if m.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 {
        let last = LAST_ABS.replace(Some((dx, dy))).unwrap_or((dx, dy));
        (dx, dy) = (dx - last.0, dy - last.1);
    }
    let button = unsafe { m.Anonymous.Anonymous.usButtonFlags } != 0;
    push(Event::RawMouse { dx, dy, button });
}

// ---- WinEvents -----------------------------------------------------------

pub struct WinEventHook(HWINEVENTHOOK);
impl WinEventHook {
    /// `thread` 0 means every thread in the session; scope it whenever possible.
    pub fn new(event: u32, thread: u32) -> Option<Self> {
        let h = unsafe { SetWinEventHook(event, event, None, Some(win_event_proc), 0, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
        (!h.is_invalid()).then_some(Self(h))
    }
}
impl Drop for WinEventHook {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}
unsafe extern "system" fn win_event_proc(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    push(Event::Win { event, hwnd, object, child });
}

// ---- windows -------------------------------------------------------------

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => push(Event::Timer(wp.0)),
        WM_INPUT => {
            on_raw_input(lp);
            // DefWindowProc must still run to release the input buffer.
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_TRAY => push(Event::Tray(lp.0 as u32)),
        WM_WTSSESSION_CHANGE => match wp.0 as u32 {
            WTS_SESSION_LOCK => push(Event::SessionLock(true)),
            WTS_SESSION_UNLOCK => push(Event::SessionLock(false)),
            _ => {}
        },
        WM_POWERBROADCAST => {
            push(Event::PowerResume);
            return LRESULT(1);
        }
        WM_DISPLAYCHANGE => push(Event::DisplayChange),
        WM_SETTINGCHANGE if wp.0 == SPI_SETWORKAREA.0 as usize => push(Event::DisplayChange),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if wp.0 != 0 => push(Event::Quit),
        WM_CLOSE => push(Event::Quit),
        m if m != 0 && m == TASKBAR_CREATED.get() => push(Event::TaskbarCreated),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            push(Event::Repaint(hwnd));
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            push(Event::Repaint(hwnd));
        }
        WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT => {
            unsafe { SetCursor(Some(HCURSOR(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut c_void))) };
            return LRESULT(1);
        }
        WM_MOUSEFIRST..=WM_MOUSELAST | WM_MOUSELEAVE | WM_KEYDOWN | WM_CHAR | WM_ACTIVATE | WM_CAPTURECHANGED | WM_CLOSE => {
            if msg == WM_MOUSEMOVE {
                let mut ask = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut ask) };
            }
            push(Event::Panel { hwnd, msg, wp: wp.0, lp: lp.0 });
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Registers the classes and creates the hidden host window. It is a normal top-level window, not a
/// message-only one, because those do not get the taskbar and power broadcasts.
pub fn create_host() -> Result<HWND> {
    unsafe {
        for (name, proc) in [(CLASS_HOST, host_proc as unsafe extern "system" fn(_, _, _, _) -> _), (CLASS_OVERLAY, overlay_proc), (CLASS_PANEL, panel_proc)] {
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS_HOST, w!("ToysRust"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance()), None)?;
        HOST.set(hwnd);
        Ok(hwnd)
    }
}

/// Click-through, never-activated popup used for all on-screen visuals.
pub fn create_overlay(ex: WINDOW_EX_STYLE, r: RECT) -> Result<HWND> {
    let ex = ex | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    unsafe { CreateWindowExW(ex, CLASS_OVERLAY, w!(""), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(instance()), None) }
}

/// Popup that takes mouse and keyboard and reports them as `Event::Panel`. The pointer is hidden over it
/// until `panel_cursor` chooses one.
pub fn create_panel(ex: WINDOW_EX_STYLE, r: RECT) -> Result<HWND> {
    unsafe { CreateWindowExW(ex | WS_EX_TOOLWINDOW, CLASS_PANEL, w!(""), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(instance()), None) }
}
/// Such as `IDC_ARROW`, or None to hide the pointer.
pub fn panel_cursor(hwnd: HWND, name: Option<PCWSTR>) {
    unsafe {
        let cursor = name.and_then(|n| LoadCursorW(None, n).ok());
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cursor.map_or(0, |c| c.0 as isize));
        SetCursor(cursor);
    }
}

pub fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 255];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn path_of_pid(pid: u32) -> String {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        if ok { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
    }
}

pub fn process_path(hwnd: HWND) -> String {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let path = path_of_pid(pid);
    if !path.to_ascii_uppercase().ends_with("\\APPLICATIONFRAMEHOST.EXE") {
        return path;
    }
    // Store apps: the real process owns a child of the frame window.
    unsafe extern "system" fn find(child: HWND, lp: LPARAM) -> BOOL {
        let pids = unsafe { &mut *(lp.0 as *mut (u32, u32)) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(child, Some(&mut pid)) };
        if pid != pids.0 {
            pids.1 = pid;
        }
        BOOL::from(pid == pids.0)
    }
    let mut pids = (pid, 0u32);
    let _ = unsafe { EnumChildWindows(Some(hwnd), Some(find), LPARAM(&mut pids as *mut _ as isize)) };
    if pids.1 != 0 { path_of_pid(pids.1) } else { path }
}

pub fn is_excluded(hwnd: HWND, apps: &[String]) -> bool {
    !apps.is_empty() && crate::logic::is_app_excluded(&process_path(hwnd).to_uppercase(), &window_text(hwnd).to_uppercase(), apps)
}

pub fn game_mode() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Virtual screen, one pixel smaller on each side: a full-size overlay makes the taskbar opaque.
pub fn overlay_rect() -> RECT {
    let m = |i| unsafe { GetSystemMetrics(i) };
    let (x, y) = (m(SM_XVIRTUALSCREEN) + 1, m(SM_YVIRTUALSCREEN) + 1);
    RECT { left: x, top: y, right: x + m(SM_CXVIRTUALSCREEN) - 2, bottom: y + m(SM_CYVIRTUALSCREEN) - 2 }
}

#[derive(Clone, Copy)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub area: RECT,
    /// Without the taskbar.
    pub work: RECT,
    pub primary: bool,
    /// 1.0 at 96 dpi.
    pub scale: f32,
    pub device: [u16; 32],
}
impl Monitor {
    pub fn new(handle: HMONITOR) -> Self {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut same) = (96, 96);
        unsafe {
            let _ = GetMonitorInfoW(handle, &mut mi as *mut _ as *mut MONITORINFO);
            let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        let i = mi.monitorInfo;
        Self { handle, area: i.rcMonitor, work: i.rcWork, primary: i.dwFlags & MONITORINFOF_PRIMARY != 0, scale: dpi as f32 / 96., device: mi.szDevice }
    }
    pub fn at(pt: POINT) -> Self {
        Self::new(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) })
    }
    pub fn all() -> Vec<Self> {
        unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
            unsafe { &mut *(lp.0 as *mut Vec<Monitor>) }.push(Monitor::new(m));
            BOOL(1)
        }
        let mut found: Vec<Self> = vec![];
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut found as *mut _ as isize)) };
        found
    }
}
pub fn inside(r: &RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}

pub fn monitor_rect(pt: POINT) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi) };
    mi.rcMonitor
}

pub fn set_clipboard(text: &str) -> bool {
    let data = wide(text);
    unsafe {
        // Another program may hold the clipboard for a moment.
        if !(0..10).any(|i| {
            if i > 0 {
                Sleep(10);
            }
            OpenClipboard(Some(host())).is_ok()
        }) {
            return false;
        }
        let ok = EmptyClipboard().is_ok()
            && GlobalAlloc(GMEM_MOVEABLE, data.len() * 2).is_ok_and(|mem| {
                std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(mem) as *mut u16, data.len());
                let _ = GlobalUnlock(mem);
                const CF_UNICODETEXT: u32 = 13;
                SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_ok()
            });
        let _ = CloseClipboard();
        ok
    }
}
