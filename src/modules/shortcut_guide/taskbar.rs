//! Where the taskbar is, the buttons that Win + number reach, and the numbers over them.
use super::Found;
use crate::{comp::*, settings::Argb, shortcuts::{Edge, beside_taskbar, number_size}, sys::{self, Monitor}, zones::Rect};
use std::thread;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::Com::*,
        UI::{Accessibility::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::Vector3;

/// The monitor the guide is on.
#[derive(Clone, Copy)]
pub struct Screen {
    pub monitor: Monitor,
    pub edge: Edge,
    pub autohide: bool,
    /// Whether the taskbar is on screen.
    pub visible: bool,
    /// What the guide may cover.
    pub usable: Rect,
}
impl PartialEq for Screen {
    fn eq(&self, o: &Self) -> bool {
        (self.edge, self.visible, self.usable) == (o.edge, o.visible, o.usable)
    }
}

fn zone(r: RECT) -> Rect {
    Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

/// The taskbar window of a monitor.
fn taskbar_of(monitor: HMONITOR) -> Option<HWND> {
    let here = |w: HWND| unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) } == monitor;
    if let Ok(main) = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }
        && here(main)
    {
        return Some(main);
    }
    let mut last = None;
    while let Ok(w) = unsafe { FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) } {
        if here(w) {
            return Some(w);
        }
        last = Some(w);
    }
    None
}

impl Screen {
    pub fn new(monitor: Monitor) -> Self {
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        let autohide = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) } as u32 & ABS_AUTOHIDE != 0;
        let edge = match (unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } != 0).then_some(data.uEdge) {
            Some(ABE_LEFT) => Edge::Left,
            Some(ABE_TOP) => Edge::Top,
            Some(ABE_RIGHT) => Edge::Right,
            _ => Edge::Bottom,
        };
        let mut bar = RECT::default();
        let found = autohide && taskbar_of(monitor.handle).is_some_and(|w| unsafe { GetWindowRect(w, &mut bar) }.is_ok());
        let (visible, usable) = if found {
            let a = monitor.area;
            let covered = ((bar.right.min(a.right) - bar.left.max(a.left)).max(0), (bar.bottom.min(a.bottom) - bar.top.max(a.top)).max(0));
            beside_taskbar(zone(a), edge, monitor.scale, covered)
        } else {
            (!autohide, zone(monitor.work))
        };
        Self { monitor, edge, autohide, visible, usable }
    }
}

/// Asks Explorer, which may take a while, so it happens in its own thread.
pub fn find_buttons(monitor: Monitor, request: u32, found: Found, timer: usize) {
    let (handle, host) = (monitor.handle.0 as isize, sys::host().0 as isize);
    thread::spawn(move || {
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            let buttons = taskbar_of(HMONITOR(handle as *mut _)).and_then(|w| buttons(w).ok()).unwrap_or_default();
            *found.lock().unwrap() = (request, buttons);
            let _ = PostMessageW(Some(HWND(host as *mut _)), WM_TIMER, WPARAM(timer), LPARAM(0));
            CoUninitialize();
        }
    });
}

/// Application and place of each button of a taskbar.
unsafe fn buttons(taskbar: HWND) -> Result<Vec<(String, Rect)>> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let any = ui.CreateTrueCondition()?;
        let child = |of: HWND, class: PCWSTR| FindWindowExW(Some(of), None, class, None);
        let list = |from: &IUIAutomationElement| -> Result<Vec<(String, Rect)>> {
            let all = from.FindAll(TreeScope_Children, &any)?;
            let mut found = vec![];
            for i in 0..all.Length()? {
                let e = all.GetElement(i)?;
                let id = String::from_utf16_lossy(&e.CurrentAutomationId()?);
                if id.starts_with("Appid:") {
                    found.push((id, zone(e.CurrentBoundingRectangle()?)));
                }
            }
            Ok(found)
        };
        // Windows 10, and Windows 11 with the classic taskbar.
        let old = child(taskbar, w!("ReBarWindow32"))
            .and_then(|w| child(w, w!("MSTaskSwWClass")))
            .or_else(|_| child(taskbar, w!("WorkerW")))
            .and_then(|w| child(w, w!("MSTaskListWClass")));
        if let Ok(w) = old {
            let found = list(&ui.ElementFromHandle(w)?)?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        let site = child(child(taskbar, w!("Windows.UI.Composition.DesktopWindowContentBridge"))?, w!("Windows.UI.Input.InputSite.WindowClass"))?;
        list(&ui.ElementFromHandle(site)?.FindFirst(TreeScope_Children, &any)?)
    }
}

/// A box with its number next to each button, with a tip that points at it.
pub fn indicators(screen: &Screen, buttons: &[Rect], dark: bool) -> Result<Overlay> {
    let (s, edge) = (screen.monitor.scale, screen.edge);
    let side = |r: &Rect| if edge.horizontal() { r.right - r.left } else { r.bottom - r.top };
    let body = number_size(buttons.iter().map(side).min().unwrap_or(0), s) * s;
    let (tip, gap) = (6. * s, 8. * s);
    let (body, depth) = (body.round(), (body + tip).round() as i32);
    let gap = gap.round() as i32;
    // The strip next to the buttons, as wide as they are.
    let first = |f: fn(&Rect) -> i32| buttons.iter().map(f).min().unwrap_or(0);
    let last = |f: fn(&Rect) -> i32| buttons.iter().map(f).max().unwrap_or(0);
    let mut area = Rect { left: first(|r| r.left), top: first(|r| r.top), right: last(|r| r.right), bottom: last(|r| r.bottom) };
    match edge {
        Edge::Bottom => (area.top, area.bottom) = (area.top - gap - depth, area.top - gap),
        Edge::Top => (area.top, area.bottom) = (area.bottom + gap, area.bottom + gap + depth),
        Edge::Left => (area.left, area.right) = (area.right + gap, area.right + gap + depth),
        Edge::Right => (area.left, area.right) = (area.left - gap - depth, area.left - gap),
    }
    let view = Overlay::new(RECT { left: area.left, top: area.top, right: area.right, bottom: area.bottom })?;
    let c = view.c.clone();
    let grey = |a, v| Argb { a, r: v, g: v, b: v };
    let (fill, border, ink) = if dark { (grey(250, 44), grey(255, 75), grey(255, 255)) } else { (grey(250, 249), grey(255, 200), grey(255, 27)) };
    for (i, button) in buttons.iter().enumerate() {
        let center = if edge.horizontal() { (button.left + button.right) / 2 - area.left } else { (button.top + button.bottom) / 2 - area.top };
        let near = (center as f32 - body / 2.).round();
        let (x, y) = match edge {
            Edge::Bottom => (near, 0.),
            Edge::Top => (near, tip),
            Edge::Left => (tip, near),
            Edge::Right => (0., near),
        };
        // A square on its corner, half hidden behind the box.
        let point = 8.5 * s;
        let diamond = Panel::new(&c, (point, point), 0., fill, Some((border, 1.)))?;
        let (tx, ty) = match edge {
            Edge::Bottom => (x + body / 2., y + body - 0.5),
            Edge::Top => (x + body / 2., y + 0.5),
            Edge::Left => (x + 0.5, y + body / 2.),
            Edge::Right => (x + body - 0.5, y + body / 2.),
        };
        diamond.visual.SetCenterPoint(Vector3 { x: point / 2., y: point / 2., z: 0. })?;
        diamond.visual.SetRotationAngleInDegrees(45.)?;
        diamond.visual.SetOffset(Vector3 { x: tx - point / 2., y: ty - point / 2., z: 0. })?;
        view.root.Children()?.InsertAtTop(&diamond.visual)?;
        let panel = Panel::new(&c, (body, body), 8. * s, fill, Some((border, 1.)))?;
        panel.visual.SetOffset(Vector3 { x, y, z: 0. })?;
        view.root.Children()?.InsertAtTop(&panel.visual)?;
        let size = (body / s * 0.4).round().max(11.) * s;
        let text = Text::new(&c, &((i + 1) % 10).to_string(), size, 600, ink, body)?;
        text.visual.SetOffset(Vector3 { x: (x + (body - text.width) / 2.).round(), y: (y + (body - text.height) / 2.).round(), z: 0. })?;
        view.root.Children()?.InsertAtTop(&text.visual)?;
    }
    view.show(true);
    if animations() {
        let away = 12. * s;
        let from = match edge {
            Edge::Bottom => v2(0., away),
            Edge::Top => v2(0., -away),
            Edge::Left => v2(-away, 0.),
            Edge::Right => v2(away, 0.),
        };
        let ease = view.ease((0.2, 0.6), (0.2, 1.))?;
        view.animate_v2(&view.root.cast()?, h!("Offset.XY"), from, v2(0., 0.), 0, 367, &ease)?;
    }
    Ok(view)
}
