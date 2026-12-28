//! Which windows can be snapped, and moving them.
use super::areas;
use crate::{logic::is_app_excluded, sys, win, zones::{Rect, ZoneSet, from_mask, to_mask}};
use windows::{
    Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, UI::{HiDpi::*, WindowsAndMessaging::*}},
    core::*,
};

/// PowerToys' window properties, so snapped windows survive switching between the two programs.
/// Private mode uses other names to leave the real ones alone.
#[derive(Clone, Copy)]
pub struct Marks {
    pub private: bool,
}

const ZONES: [&str; 2] = ["FancyZones_zones", "FancyZones_zones_max128"];
const ORDER: &str = "FancyZones_TabSortKeyWithinZone";
const SIZE: &str = "FancyZones_RestoreSize";
const ORIGIN: &str = "FancyZones_RestoreOrigin";
const CORNERS: &str = "FancyZones_CornerPreference";
pub const MOVED: &str = "FancyZones_MovedOnOpening";

impl Marks {
    fn name(&self, name: &str) -> HSTRING {
        if self.private { HSTRING::from(format!("{name}-private")) } else { HSTRING::from(name) }
    }
    pub fn get(&self, w: HWND, name: &str) -> u64 {
        unsafe { GetPropW(w, &self.name(name)) }.0 as u64
    }
    pub fn set(&self, w: HWND, name: &str, v: u64) {
        let name = self.name(name);
        let _ = unsafe { if v == 0 { RemovePropW(w, &name).map(|_| ()) } else { SetPropW(w, &name, Some(HANDLE(v as _))) } };
    }
    pub fn zones(&self, w: HWND) -> ZoneSet {
        from_mask(ZONES.map(|n| self.get(w, n)))
    }
    pub fn set_zones(&self, w: HWND, zones: &[usize]) {
        ZONES.iter().zip(to_mask(zones)).for_each(|(n, v)| self.set(w, n, v));
    }
    /// Position among the windows of the same zone. Stored plus one, as zero means "none".
    pub fn order(&self, w: HWND) -> Option<u64> {
        self.get(w, ORDER).checked_sub(1)
    }
    pub fn set_order(&self, w: HWND, order: Option<u64>) {
        self.set(w, ORDER, order.map_or(0, |o| o + 1));
    }

    pub fn square_corners(&self, w: HWND) {
        if self.get(w, CORNERS) == 0 {
            // Zero is a valid preference, so a higher bit tells that it was saved.
            self.set(w, CORNERS, win::dwm::<i32>(w, DWMWA_WINDOW_CORNER_PREFERENCE).unwrap_or(0) as u32 as u64 | 1 << 32);
        }
        set_corners(w, DWMWCP_DONOTROUND.0);
    }
    pub fn restore_corners(&self, w: HWND) {
        let saved = self.get(w, CORNERS);
        if saved != 0 {
            set_corners(w, saved as u32 as i32);
            self.set(w, CORNERS, 0);
        }
    }

    /// Remembers size and position before the first snap, in 96-dpi units.
    pub fn save_size(&self, w: HWND) {
        if self.get(w, SIZE) == 0
            && let Some(r) = win::rect(w)
        {
            let dpi = dpi(w);
            self.set(w, SIZE, pack(r.right - r.left, r.bottom - r.top, 96, dpi));
            self.set(w, ORIGIN, pack(r.left, r.top, 96, dpi));
        }
    }
    pub fn forget_size(&self, w: HWND) {
        self.set(w, SIZE, 0);
    }
    pub fn restore_size(&self, w: HWND) {
        let saved = self.get(w, SIZE);
        if saved != 0
            && let Some(r) = win::rect(w)
        {
            let (width, height) = unpack(saved, dpi(w));
            move_to(w, Rect::new(r.left, r.top, r.left + width, r.top + height), true);
            self.forget_size(w);
        }
    }
}

fn pack(a: i32, b: i32, to: u32, from: u32) -> u64 {
    let s = |v: i32| (v as f32 * to as f32 / from as f32) as i32 as u32 as u64;
    s(a) | s(b) << 32
}
fn unpack(v: u64, dpi: u32) -> (i32, i32) {
    let s = |v: u32| (v as i32 as f32 * dpi as f32 / 96.) as i32;
    (s(v as u32), s((v >> 32) as u32))
}
fn dpi(w: HWND) -> u32 {
    areas::dpi_of(unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY) })
}
fn set_corners(w: HWND, preference: i32) {
    let _ = unsafe { DwmSetWindowAttribute(w, DWMWA_WINDOW_CORNER_PREFERENCE, &preference as *const _ as *const _, 4) };
}

pub fn is_maximized(w: HWND) -> bool {
    unsafe { IsZoomed(w) }.as_bool()
}

/// The pointer is resizing a window, not moving it.
pub fn is_sizing() -> bool {
    let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut ci) }.is_ok() && [IDC_SIZENS, IDC_SIZEWE, IDC_SIZENESW, IDC_SIZENWSE].iter().any(|c| unsafe { LoadCursorW(None, *c) }.is_ok_and(|c| c == ci.hCursor))
}

/// Normal windows only: no menus, tool windows, dialogs, desktop, taskbar or excluded programs.
pub fn can_snap(w: HWND, allow_child: bool, excluded: &[String]) -> bool {
    let (style, ex) = (win::style(w), win::ex_style(w));
    if w.is_invalid() || unsafe { IsIconic(w) }.as_bool() || !style.contains(WS_VISIBLE) || ex.contains(WS_EX_TOOLWINDOW) || unsafe { GetAncestor(w, GA_ROOT) } != w {
        return false;
    }
    let buttons = style.contains(WS_CAPTION) || style.contains(WS_MINIMIZEBOX) || style.contains(WS_MAXIMIZEBOX);
    if style.contains(WS_POPUP) && !(style.contains(WS_THICKFRAME) && buttons) {
        return false;
    }
    (allow_child || !has_visible_owner(w)) && !is_excluded(w, excluded) && win::on_current_desktop(w)
}

fn has_visible_owner(w: HWND) -> bool {
    match unsafe { GetWindow(w, GW_OWNER) } {
        Ok(o) if !o.is_invalid() && unsafe { IsWindowVisible(o) }.as_bool() => win::rect(o).is_none_or(|r| r.top != r.bottom && r.left != r.right),
        _ => false,
    }
}

fn is_excluded(w: HWND, by_user: &[String]) -> bool {
    let (path, title, class) = (sys::process_path(w).to_uppercase(), sys::window_text(w).to_uppercase(), win::class(w));
    let system = ["SysListView32", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "MsoSplash"];
    let apps = ["POWERTOYS.FANCYZONESEDITOR.EXE", "WINDOWS.UI.CORE.COREWINDOW", "SEARCHUI.EXE"].map(String::from);
    is_app_excluded(&path, &title, by_user)
        || path.contains("SYSTEMAPPS")
        || system.contains(&class.as_str())
        || unsafe { [GetDesktopWindow(), GetShellWindow()] }.contains(&w)
        || is_app_excluded(&path, &title, &apps)
}

/// Window rectangle that makes its visible frame fill `r`.
pub fn fit(w: HWND, mut r: Rect) -> Rect {
    let Some(outer) = win::rect(w) else { return r };
    if let Some(frame) = win::dwm::<RECT>(w, DWMWA_EXTENDED_FRAME_BOUNDS) {
        r.left -= frame.left - outer.left;
        r.right -= frame.right - outer.right;
        r.bottom -= frame.bottom - outer.bottom;
    }
    if !win::style(w).contains(WS_SIZEBOX) {
        r.right = r.left + outer.right - outer.left;
        r.bottom = r.top + outer.bottom - outer.top;
    }
    r
}

/// Window placements are relative to the work area, unlike everything else.
fn to_placement(w: HWND, r: Rect) -> Rect {
    let near = |r: Rect| {
        let r = RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        areas::info(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTOPRIMARY) }).map_or(Default::default(), |i| i.monitorInfo)
    };
    let shift = |m: &MONITORINFO| (m.rcMonitor.left - m.rcWork.left, m.rcMonitor.top - m.rcWork.top);
    let first = shift(&near(r));
    // Ask again with the result: the rectangle may be between two monitors.
    let m = near(r.offset(first.0, first.1));
    let (x, y) = shift(&m);
    let mut r = r.offset(x, y);
    let aware = unsafe { GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(w)) } == DPI_AWARENESS_PER_MONITOR_AWARE;
    if !aware && !same_dpi_everywhere() {
        r.left = r.left.max(m.rcMonitor.left);
        r.right = r.right.min(m.rcMonitor.right + x);
        r.top = r.top.max(m.rcMonitor.top);
        r.bottom = r.bottom.min(m.rcMonitor.bottom + y);
    }
    r
}
fn same_dpi_everywhere() -> bool {
    let dpi: Vec<u32> = areas::monitors().into_iter().map(areas::dpi_of).collect();
    dpi.windows(2).all(|d| d[0] == d[1])
}

/// Moves a window without waiting for it. Unless `restore`, a maximized window stays so.
pub fn move_to(w: HWND, r: Rect, restore: bool) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if unsafe { GetWindowPlacement(w, &mut p) }.is_err() {
        return;
    }
    let show = |c: SHOW_WINDOW_CMD| c.0 as u32;
    let mut maximize = false;
    if !unsafe { IsWindowVisible(w) }.as_bool() {
        p.showCmd = show(SW_HIDE);
    } else if p.showCmd != show(SW_SHOWMINIMIZED) && p.showCmd != show(SW_MINIMIZE) {
        // Minimized windows stay so, but will come back in the right place.
        if p.showCmd == show(SW_SHOWMAXIMIZED) {
            maximize = !restore;
            p.flags &= !WPF_RESTORETOMAXIMIZED;
        }
        p.showCmd = show(SW_RESTORE);
    }
    let r = to_placement(w, r);
    p.rcNormalPosition = RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    p.flags |= WPF_ASYNCWINDOWPLACEMENT;
    let _ = unsafe { SetWindowPlacement(w, &p) };
    if maximize {
        p.showCmd = show(SW_SHOWMAXIMIZED);
    }
    // Once more: the first move may have changed the scale of the window.
    let _ = unsafe { SetWindowPlacement(w, &p) };
}

/// Moves a new window to the monitor in use, keeping its place in it if it fits.
pub fn open_on(w: HWND, monitor: HMONITOR) {
    let origin = unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY) };
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if origin == monitor || unsafe { GetWindowPlacement(w, &mut p) }.is_err() {
        return;
    }
    if let (Some(from), Some(to)) = (areas::info(origin), areas::info(monitor)) {
        let rect = |r: RECT| Rect::new(r.left, r.top, r.right, r.bottom);
        move_to(w, fit_on_screen(rect(p.rcNormalPosition), rect(from.monitorInfo.rcWork), rect(to.monitorInfo.rcWork)), false);
    }
}
fn fit_on_screen(w: Rect, from: Rect, to: Rect) -> Rect {
    const MARGIN: i32 = 16;
    let axis = |start: i32, size: i32, from: i32, to: (i32, i32)| {
        let at = to.0 + start - from;
        if at < to.0 || at + size > to.1 { (to.0 + MARGIN, size.min(to.1 - to.0 - MARGIN)) } else { (at, size) }
    };
    let (x, width) = axis(w.left, w.width(), from.left, (to.left, to.right));
    let (y, height) = axis(w.top, w.height(), from.top, (to.top, to.bottom));
    Rect::new(x, y, x + width, y + height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_saved_in_96_dpi_units() {
        assert_eq!(unpack(pack(1200, 900, 96, 144), 96), (800, 600));
        assert_eq!(unpack(pack(-300, 150, 96, 144), 144), (-300, 150));
    }

    #[test]
    fn new_windows_fit_the_other_monitor() {
        let (a, b) = (Rect::new(0, 0, 1920, 1040), Rect::new(1920, 0, 3200, 984));
        assert_eq!(fit_on_screen(Rect::new(100, 50, 900, 650), a, b), Rect::new(2020, 50, 2820, 650));
        assert_eq!(fit_on_screen(Rect::new(800, 100, 1800, 1100), a, b), Rect::new(1936, 16, 2936, 984));
        assert_eq!(fit_on_screen(Rect::new(0, 0, 1920, 500), a, b), Rect::new(1936, 0, 3200, 500));
    }
}
