//! FancyZones: snapping windows to zones with the mouse or the keyboard.
mod areas;
mod place;
mod view;

use super::*;
use crate::{
    app::{log_err, tr},
    settings::Argb,
    sys::{self, Event, WinEventHook},
    win::{self, Opacity},
    zone_store::{AreaId, ZoneStore},
    zones::{Arrow, Guid, Kind, Layout, LayoutData, Overlap, Rect, ZoneSet, next_by_position, order_monitors, wrap_around},
};
use place::Marks;
use view::{LabelLook, Look, View};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}},
    core::*,
};

// Hotkey ids. The first one is also PowerToys' "toggle editor" event.
const EDITOR: u8 = 0;
const NEXT: u8 = 1;
const PREVIOUS: u8 = 2;
/// Plus the arrow (as in `ARROWS`), plus 4 with Alt.
const ARROW: u8 = 16;
/// Plus the digit, plus 10 for the numeric keypad, plus 20 with Shift.
const DIGIT: u8 = 32;
const ARROWS: [(u8, Arrow); 4] = [(0x25, Arrow::Left), (0x26, Arrow::Up), (0x27, Arrow::Right), (0x28, Arrow::Down)];

// Timers.
const T_DISPLAY: usize = 0;
const T_FLASH: usize = 1;
const T_LABEL: usize = 2;
const FLASH_MS: u32 = 700;

struct Area {
    monitor: HMONITOR,
    id: AreaId,
    rect: Rect,
    dpi: u32,
    layout: Layout,
    /// Snapped windows in the order used to cycle through them.
    snapped: Vec<(HWND, ZoneSet)>,
    view: Option<View>,
}

impl Area {
    fn zones_of(&self, w: HWND) -> ZoneSet {
        self.snapped.iter().find(|s| s.0 == w).map_or(vec![], |s| s.1.clone())
    }
    /// Zones in screen coordinates.
    fn on_screen(&self) -> impl Iterator<Item = (usize, Rect)> {
        self.layout.zones.iter().map(|(i, r)| (*i, r.offset(self.rect.left, self.rect.top)))
    }
}

/// A window being moved with the mouse.
struct Drag {
    w: HWND,
    area: Option<usize>,
    /// Zones are shown and the window will snap when released.
    on: bool,
    shift: bool,
    ctrl: bool,
    /// Toggled by the secondary and middle buttons.
    second: bool,
    middle: bool,
    /// Where selecting several zones began.
    first: ZoneSet,
    zones: ZoneSet,
    wheel: i32,
    opacity: Option<Opacity>,
    _gone: Option<WinEventHook>,
}

/// Growing a window over several zones with the keyboard.
struct Extend {
    w: HWND,
    from: ZoneSet,
    last: usize,
}

#[derive(Default)]
struct Options {
    shift_drag: bool,
    mouse_switch: bool,
    middle_spans: bool,
    wheel_switch: bool,
    arrows: bool,
    across_monitors: bool,
    by_position: bool,
    move_on_display_change: bool,
    move_on_layout_change: bool,
    reopen_in_zone: bool,
    open_on_active: bool,
    restore_size: bool,
    quick_switch: bool,
    flash: bool,
    editor_at_cursor: bool,
    show_everywhere: bool,
    span: bool,
    transparent: bool,
    allow_child: bool,
    square_corners: bool,
    cycle: bool,
    label: bool,
}

pub struct FancyZones {
    cx: Cx,
    store: ZoneStore,
    marks: Marks,
    o: Options,
    overlap: Overlap,
    /// None: colors of the Windows theme.
    look: Option<Look>,
    opacity: u8,
    numbers: bool,
    label: LabelLook,
    /// The name of a layout is being shown.
    labelled: bool,
    editor: Hotkey,
    next: Hotkey,
    previous: Hotkey,
    excluded: Vec<String>,
    areas: Vec<Area>,
    desktop: Guid,
    drag: Option<Drag>,
    extend: Option<Extend>,
    retries: u32,
    started: bool,
    _moves: Vec<WinEventHook>,
    opens: Vec<WinEventHook>,
}

fn is_window(w: isize) -> bool {
    unsafe { IsWindow(Some(HWND(w as _))) }.as_bool()
}
fn who(w: HWND) -> (u32, isize) {
    (win::thread_and_process(w).1, w.0 as isize)
}
fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}

impl FancyZones {
    pub fn new(cx: Cx) -> Self {
        let black = Argb { a: 255, r: 0, g: 0, b: 0 };
        let k = Hotkey::default();
        Self {
            store: ZoneStore::new(cx.store.root.join("FancyZones")),
            marks: Marks { private: cx.private },
            o: Options::default(),
            overlap: Overlap::Smallest,
            look: None,
            opacity: 128,
            numbers: true,
            label: LabelLook { text: black, background: black, size: 36, padding: 12, duration: 1500, place: 1 },
            labelled: false,
            editor: k,
            next: k,
            previous: k,
            excluded: vec![],
            areas: vec![],
            desktop: Guid::default(),
            drag: None,
            extend: None,
            retries: 0,
            started: false,
            _moves: [EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND].iter().filter_map(|e| WinEventHook::new(*e, 0)).collect(),
            opens: vec![],
            cx,
        }
    }
    fn look(&self) -> Look {
        self.look.unwrap_or_else(|| Look::system(self.opacity, self.numbers))
    }
    fn can_snap(&self, w: HWND) -> bool {
        place::can_snap(w, self.o.allow_child, &self.excluded)
    }

    // ---- work areas ------------------------------------------------------

    /// Notices a change of virtual desktop. Checked when needed instead of watched.
    fn sync(&mut self) {
        if areas::desktops().0 != self.desktop {
            self.rebuild(false);
        }
    }
    fn rebuild(&mut self, reposition: bool) {
        self.stop_drag();
        let (desktop, all) = areas::desktops();
        log_err("fancy zones data", self.store.sync_desktops(desktop, all.as_deref()));
        let (places, complete) = areas::places(self.o.span, desktop);
        if !complete && self.retries < 10 {
            self.retries += 1;
            sys::set_timer(self.cx.timer(T_DISPLAY), 300);
            return;
        }
        self.retries = 0;
        self.desktop = desktop;
        let same = places.len() == self.areas.len() && places.iter().zip(&self.areas).all(|(p, a)| (p.monitor, p.rect, p.dpi, &p.id) == (a.monitor, a.rect, a.dpi, &a.id));
        if !same {
            let empty = Layout::new(LayoutData::default(), None, 0, 0, 96);
            self.areas = places.into_iter().map(|p| Area { monitor: p.monitor, id: p.id, rect: p.rect, dpi: p.dpi, layout: empty.clone(), snapped: vec![], view: None }).collect();
            self.compute_layouts();
        }
        self.adopt();
        if reposition {
            self.reposition();
        }
    }
    fn compute_layouts(&mut self) {
        for a in &mut self.areas {
            let (w, h) = (a.rect.width(), a.rect.height());
            match self.store.layout_or_default(&a.id, w < h) {
                Ok(data) => a.layout = Layout::new(data, self.store.custom(data.uuid).map(|c| &c.shape), w, h, a.dpi),
                Err(e) => log_err("fancy zones data", Err(e)),
            }
        }
    }
    /// Takes charge of windows that carry PowerToys' mark: from before starting, or from another desktop.
    fn adopt(&mut self) {
        let mut found: Vec<(HWND, ZoneSet)> = win::visible_windows().into_iter().map(|w| (w, self.marks.zones(w))).filter(|(w, z)| !z.is_empty() && win::on_current_desktop(*w)).collect();
        found.sort_by_key(|(w, _)| self.marks.order(*w));
        for (w, zones) in found {
            if self.areas.iter().any(|a| a.zones_of(w) == zones) {
                continue;
            }
            let app = sys::process_path(w);
            let here = self.area_of(w);
            let was_in = |i: &usize| self.o.span || self.store.last_zones(&app, &self.areas[*i].id, self.areas[*i].layout.data.uuid) == zones;
            let area = here.into_iter().chain(0..self.areas.len()).find(was_in);
            if let Some(i) = area {
                self.snap(i, w, &zones, false);
            }
        }
    }
    fn reposition(&mut self) {
        for i in 0..self.areas.len() {
            for (w, zones) in self.areas[i].snapped.clone() {
                if is_window(w.0 as isize) {
                    self.snap(i, w, &zones, true);
                }
            }
        }
    }
    fn area_at(&self, pt: POINT) -> Option<usize> {
        let m = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        self.areas.iter().position(|a| self.o.span || a.monitor == m)
    }
    fn area_of(&self, w: HWND) -> Option<usize> {
        let m = unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONULL) };
        self.areas.iter().position(|a| self.o.span || a.monitor == m)
    }

    // ---- snapping --------------------------------------------------------

    /// Assigns zones to a window and, if `place`, moves it there.
    fn snap(&mut self, i: usize, w: HWND, zones: &[usize], place: bool) -> bool {
        let a = &self.areas[i];
        if zones.is_empty() || zones.iter().any(|z| !a.layout.zones.contains_key(z)) {
            return false;
        }
        let (id, uuid) = (a.id.clone(), a.layout.data.uuid);
        let target = a.layout.bounds(zones).offset(a.rect.left, a.rect.top);
        for other in (0..self.areas.len()).filter(|o| *o != i) {
            if self.areas[other].snapped.iter().any(|s| s.0 == w) {
                self.release(other, w);
            }
        }
        let snapped = &mut self.areas[i].snapped;
        let kept = snapped.iter().any(|s| s.0 == w && s.1 == zones);
        if !kept {
            snapped.retain(|s| s.0 != w);
            let last = snapped.iter().rev().find(|s| s.1 == zones).and_then(|s| self.marks.order(s.0));
            snapped.push((w, zones.to_vec()));
            self.marks.set_order(w, Some(last.map_or(0, |o| o + 1)));
        }
        if self.o.square_corners {
            self.marks.square_corners(w);
        }
        log_err("fancy zones history", self.store.remember(&sys::process_path(w), &id, uuid, zones, who(w), &is_window));
        if place {
            let r = place::fit(w, target);
            self.marks.save_size(w);
            place::move_to(w, r, true);
        }
        self.marks.set_zones(w, zones);
        true
    }
    /// Forgets a window in one work area, without touching the window.
    fn release(&mut self, i: usize, w: HWND) {
        let a = &mut self.areas[i];
        a.snapped.retain(|s| s.0 != w);
        let marks = self.marks;
        let zones = marks.zones(w);
        let same = |o: isize| is_window(o) && marks.zones(HWND(o as _)) == zones && o != w.0 as isize;
        log_err("fancy zones history", self.store.forget(&sys::process_path(w), &a.id, a.layout.data.uuid, who(w), &is_window, &same));
    }
    fn unsnap(&mut self, w: HWND, area: Option<usize>) {
        for i in 0..self.areas.len() {
            if Some(i) == area || self.areas[i].snapped.iter().any(|s| s.0 == w) {
                self.release(i, w);
            }
        }
        self.marks.set_zones(w, &[]);
        self.marks.set_order(w, None);
    }

    // ---- dragging --------------------------------------------------------

    fn start_drag(&mut self, w: HWND) {
        self.stop_drag();
        if place::is_sizing() || !self.can_snap(w) || win::out_of_reach(w) {
            return;
        }
        self.sync();
        let pt = sys::cursor();
        let area = self.area_at(pt);
        self.unsnap(w, area);
        self.extend = None;
        sys::use_mouse_hook(self.cx.index, true);
        sys::drag_keys(true);
        self.drag = Some(Drag {
            w,
            area,
            on: false,
            shift: sys::is_down(VK_SHIFT),
            ctrl: sys::is_down(VK_CONTROL),
            second: false,
            middle: false,
            first: vec![],
            zones: vec![],
            wheel: 0,
            opacity: None,
            _gone: WinEventHook::new(EVENT_OBJECT_DESTROY, win::thread_and_process(w).0),
        });
        self.drag_to(pt);
    }
    fn drag_to(&mut self, pt: POINT) {
        let Some(mut d) = self.drag.take() else { return };
        let on = (d.shift != d.second) == self.o.shift_drag;
        self.set_snapping(&mut d, on);
        if d.on
            && let Some(i) = self.area_at(pt)
        {
            if d.area != Some(i) {
                if let Some(old) = d.area.replace(i) {
                    self.areas[old].view = None;
                    if self.o.show_everywhere {
                        self.show(old, Some(d.w), &[]);
                    }
                }
                (d.first, d.zones) = (vec![], vec![]);
            }
            let a = &self.areas[i];
            let mut zones = a.layout.at(pt.x - a.rect.left, pt.y - a.rect.top, self.overlap);
            if !(d.ctrl || d.middle) {
                d.first.clear();
            } else if d.first.is_empty() {
                d.first = zones.clone();
            } else {
                zones = a.layout.range(&d.first, &zones);
            }
            if zones != d.zones || a.view.is_none() {
                self.show(i, Some(d.w), &zones);
                d.zones = zones;
            }
        }
        self.drag = Some(d);
    }
    fn set_snapping(&mut self, d: &mut Drag, on: bool) {
        if std::mem::replace(&mut d.on, on) == on {
            return;
        }
        (d.first, d.zones) = (vec![], vec![]);
        self.hide_all();
        sys::take_wheel(on && self.o.wheel_switch && self.store.cycle(None, false).is_some());
        if !on {
            d.opacity = None;
            return;
        }
        if self.o.transparent {
            d.opacity = Opacity::take(d.w);
            d.opacity.iter().for_each(|o| o.set(127));
        }
        for i in 0..self.areas.len() {
            if self.o.show_everywhere || d.area == Some(i) {
                self.show(i, Some(d.w), &[]);
            }
        }
        self.unsnap(d.w, d.area);
    }
    fn end_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        let (w, on, area, zones) = (d.w, d.on, d.area, d.zones.clone());
        if on {
            // Maximized: dropped on the top edge, or a browser tab that joined another window.
            if let Some(i) = area
                && !place::is_maximized(w)
            {
                self.snap(i, w, &zones, true);
            }
        } else {
            self.marks.restore_corners(w);
            if self.o.restore_size {
                if place::is_sizing() {
                    self.marks.forget_size(w);
                } else if !place::is_maximized(w) {
                    self.marks.restore_size(w);
                }
            }
        }
        self.drag = Some(d);
        self.stop_drag();
    }
    /// Ends the drag without snapping.
    fn stop_drag(&mut self) {
        if self.drag.take().is_some() {
            sys::use_mouse_hook(self.cx.index, false);
            sys::drag_keys(false);
            sys::take_wheel(false);
            self.hide_all();
        }
    }
    fn drag_input(&mut self, ev: &Event) {
        let Some(d) = &mut self.drag else { return };
        let mut at = None;
        match *ev {
            Event::Mouse { msg: WM_MOUSEMOVE, pt, .. } => at = Some(pt),
            Event::Mouse { msg: WM_RBUTTONDOWN | WM_XBUTTONDOWN, .. } if self.o.mouse_switch => d.second = !d.second,
            Event::Mouse { msg: WM_MBUTTONDOWN, .. } if self.o.mouse_switch => {
                let state = if self.o.middle_spans { &mut d.middle } else { &mut d.second };
                *state = !*state;
            }
            Event::Mouse { msg: WM_MOUSEWHEEL, wheel, pt, .. } if d.on && self.o.wheel_switch => {
                // Half a notch in the other direction does not count.
                d.wheel = if (d.wheel < 0) != (wheel < 0) { 0 } else { d.wheel } + wheel as i32;
                let notches = d.wheel / 120;
                d.wheel %= 120;
                for _ in 0..notches.abs() {
                    self.cycle_layout(pt, notches > 0);
                }
                return;
            }
            Event::Key { vk, down } => {
                let shift = [VK_SHIFT, VK_LSHIFT, VK_RSHIFT].iter().any(|k| k.0 as u32 == vk);
                let state = if shift { &mut d.shift } else { &mut d.ctrl };
                if std::mem::replace(state, down) == down {
                    return;
                }
            }
            _ => return,
        }
        self.drag_to(at.unwrap_or_else(sys::cursor));
    }

    // ---- drawing ---------------------------------------------------------

    fn show(&mut self, i: usize, behind: Option<HWND>, highlight: &[usize]) {
        let look = self.look();
        let a = &mut self.areas[i];
        let mut draw = || -> Result<()> {
            let fresh = a.view.is_none();
            if fresh {
                a.view = Some(View::new(a.rect, &a.layout, look, true)?);
            }
            let v = a.view.as_mut().unwrap();
            v.highlight(highlight)?;
            if fresh {
                v.show(behind);
            }
            Ok(())
        };
        log_err("fancy zones", draw());
    }
    fn hide_all(&mut self) {
        sys::kill_timer(self.cx.timer(T_FLASH));
        sys::kill_timer(self.cx.timer(T_LABEL));
        self.labelled = false;
        self.areas.iter_mut().for_each(|a| a.view = None);
    }
    /// Shows the zones for a moment.
    fn flash(&mut self) {
        self.hide_all();
        for i in 0..self.areas.len() {
            self.show(i, None, &[]);
        }
        sys::set_timer(self.cx.timer(T_FLASH), FLASH_MS);
    }

    // ---- layouts ---------------------------------------------------------

    /// Applies layouts that changed on disk or in memory.
    fn refresh_layouts(&mut self) {
        self.compute_layouts();
        if self.o.move_on_layout_change {
            self.reposition();
        }
        if let Some(d) = &mut self.drag {
            (d.first, d.zones) = (vec![], vec![]);
            let (on, w) = (d.on, d.w);
            for i in 0..self.areas.len() {
                if self.areas[i].view.take().is_some() && on {
                    self.show(i, Some(w), &[]);
                }
            }
            self.drag_to(sys::cursor());
        }
    }
    fn apply(&mut self, i: usize, data: LayoutData, flash: bool) {
        self.store.set_layout(&self.areas[i].id, data);
        self.refresh_layouts();
        log_err("fancy zones data", self.store.save_applied());
        let dragging = self.drag.as_ref().is_some_and(|d| d.on);
        if !dragging && flash {
            self.flash();
        }
        let a = &self.areas[i];
        if self.o.label
            && let (Some(v), Some(c)) = (&a.view, self.store.custom(data.uuid))
        {
            log_err("fancy zones label", v.label(&c.name, a.rect, &self.label));
            sys::set_timer(self.cx.timer(T_LABEL), self.label.duration);
            self.labelled = true;
        }
    }
    fn cycle_layout(&mut self, pt: POINT, back: bool) {
        if let Some(i) = self.area_at(pt)
            && let Some(next) = self.store.cycle(Some(self.areas[i].layout.data.uuid), back)
        {
            self.apply(i, next, self.o.flash);
        }
    }
    fn quick_layout(&mut self, digit: i32) {
        self.sync();
        let layout = self.store.hotkeys.get(&digit).and_then(|id| self.store.custom(*id)).map(|c| c.data);
        if let (Some(i), Some(l)) = (self.area_at(sys::cursor()), layout) {
            self.apply(i, l, self.o.flash);
        }
    }
    /// Menu to choose the layout of the current monitor.
    fn choose_layout(&mut self) {
        self.sync();
        let area = if self.o.editor_at_cursor { self.area_at(sys::cursor()) } else { self.area_of(foreground()) };
        let Some(i) = area.or(if self.areas.is_empty() { None } else { Some(0) }) else { return };
        let now = self.areas[i].layout.data;
        let template = |kind| LayoutData { kind, uuid: Guid::default(), ..now };
        let kinds = [
            (Kind::Blank, tr("No layout", "Sin diseño")),
            (Kind::Focus, tr("Focus", "Foco")),
            (Kind::Columns, tr("Columns", "Columnas")),
            (Kind::Rows, tr("Rows", "Filas")),
            (Kind::Grid, tr("Grid", "Cuadrícula")),
            (Kind::PriorityGrid, tr("Priority grid", "Cuadrícula con prioridad")),
        ];
        let mut choices: Vec<LayoutData> = vec![];
        let chosen = unsafe {
            let (Ok(menu), Ok(count), Ok(gap)) = (CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu()) else { return };
            let mut add = |m: HMENU, text: &str, l: LayoutData| {
                choices.push(l);
                let text = sys::wide(text);
                let _ = AppendMenuW(m, if l == now { MF_CHECKED } else { MF_STRING }, choices.len(), PCWSTR(text.as_ptr()));
            };
            for (kind, name) in kinds {
                add(menu, name, template(kind));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            for c in &self.store.custom {
                add(menu, &c.name.replace('&', "&&"), c.data);
            }
            // The shape of a custom layout is fixed.
            if now.kind != Kind::Custom && now.kind != Kind::Blank {
                if !self.store.custom.is_empty() {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                }
                (1..=12).for_each(|n| add(count, &n.to_string(), LayoutData { zone_count: n, ..now }));
                add(gap, tr("None", "Ninguno"), LayoutData { show_spacing: false, ..now });
                [4, 8, 16, 24, 32].iter().for_each(|n| add(gap, &format!("{n} px"), LayoutData { show_spacing: true, spacing: *n, ..now }));
                for (m, text) in [(count, tr("Number of zones", "Número de zonas")), (gap, tr("Space between zones", "Espacio entre zonas"))] {
                    let text = sys::wide(text);
                    let _ = AppendMenuW(menu, MF_POPUP, m.0 as usize, PCWSTR(text.as_ptr()));
                }
            }
            let at = sys::cursor();
            // Required for the menu to close when clicking elsewhere.
            sys::empty_input();
            let _ = SetForegroundWindow(sys::host());
            let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, sys::host(), None);
            let _ = DestroyMenu(menu);
            id.0 as usize
        };
        if let Some(l) = chosen.checked_sub(1).and_then(|c| choices.get(c)) {
            self.apply(i, *l, true);
        }
    }

    // ---- keyboard --------------------------------------------------------

    /// Moves the foreground window with an arrow. False if the key is not for us.
    fn arrow(&mut self, arrow: Arrow, extend: bool) -> bool {
        let w = foreground();
        if !self.can_snap(w) {
            return false;
        }
        self.sync();
        let Some(i) = self.area_of(w) else { return false };
        if self.areas[i].layout.zones.is_empty() {
            return false;
        }
        if !self.o.by_position {
            self.extend = None;
            self.step_by_number(i, w, arrow == Arrow::Right);
        } else if let Some(r) = win::rect(w) {
            let r = Rect::new(r.left, r.top, r.right, r.bottom);
            if extend {
                self.grow(i, w, r, arrow);
            } else {
                self.extend = None;
                self.step_by_position(i, w, r, arrow);
            }
        }
        true
    }
    fn step_by_number(&mut self, i: usize, w: HWND, forward: bool) -> bool {
        let across = self.o.across_monitors && self.areas.len() > 1;
        let step = |s: &mut Self, i: usize| {
            let a = &s.areas[i];
            let n = a.layout.zones.len();
            let next = match a.zones_of(w).first() {
                _ if n == 0 => return false,
                None => if forward { 0 } else { n - 1 },
                Some(z) if forward && z + 1 >= n => if across { return false } else { 0 },
                Some(0) if !forward => if across { return false } else { n - 1 },
                Some(z) => if forward { z + 1 } else { z - 1 },
            };
            s.snap(i, w, &[next], true)
        };
        if !across {
            return step(self, i);
        }
        let mut order = order_monitors(&self.areas.iter().map(|a| a.rect).collect::<Vec<_>>());
        if !forward {
            order.reverse();
        }
        let start = order.iter().position(|o| *o == i).unwrap_or(0);
        order.rotate_left(start);
        order.into_iter().any(|i| step(self, i))
    }
    fn step_by_position(&mut self, i: usize, w: HWND, r: Rect, arrow: Arrow) -> bool {
        let current = self.areas[i].zones_of(w);
        let find = |r: &Rect, from: Vec<(usize, usize, Rect)>| {
            let rects: Vec<Rect> = from.iter().map(|z| z.2).collect();
            next_by_position(arrow, r, &rects).map(|n| (from[n].0, from[n].1))
        };
        let zones = |s: &Self, a: usize| s.areas[a].on_screen().map(|(z, r)| (a, z, r)).collect::<Vec<_>>();
        let free = zones(self, i).into_iter().filter(|z| !current.contains(&z.1)).collect();
        let across = self.o.across_monitors && self.areas.len() > 1;
        let target = find(&r, free).or_else(|| {
            if !across {
                return find(&wrap_around(arrow, &r, &self.areas[i].rect), zones(self, i));
            }
            let mut others: Vec<_> = (0..self.areas.len()).filter(|a| *a != i).flat_map(|a| zones(self, a)).collect();
            find(&r, others.clone()).or_else(|| {
                others.extend(zones(self, i));
                let all = self.areas.iter().map(|a| a.rect).reduce(|a, b| a.union(&b))?;
                find(&wrap_around(arrow, &r, &all), others)
            })
        });
        target.is_some_and(|(a, z)| self.snap(a, w, &[z], true))
    }
    fn grow(&mut self, i: usize, w: HWND, r: Rect, arrow: Arrow) -> bool {
        let a = &self.areas[i];
        let applied = a.zones_of(w);
        let before = self.extend.take().filter(|e| e.w == w && a.layout.zones.contains_key(&e.last));
        let (used, from) = match &before {
            Some(e) => (vec![e.last], a.layout.zones[&e.last]),
            None => (applied.clone(), r.offset(-a.rect.left, -a.rect.top)),
        };
        let free: Vec<(usize, Rect)> = a.layout.zones.iter().filter(|(z, _)| !used.contains(z)).map(|(z, r)| (*z, *r)).collect();
        let next = next_by_position(arrow, &from, &free.iter().map(|z| z.1).collect::<Vec<_>>());
        let Some(last) = next.map(|n| free[n].0) else {
            self.extend = before;
            return false;
        };
        let start = before.map(|e| e.from).unwrap_or(if applied.is_empty() { vec![last] } else { applied });
        let zones = a.layout.range(&start, &[last]);
        self.extend = Some(Extend { w, from: start, last });
        self.snap(i, w, &zones, true)
    }
    /// Activates the next window snapped to the same zones.
    fn cycle_windows(&mut self, back: bool) {
        self.sync();
        let w = foreground();
        let Some(i) = self.area_of(w) else { return };
        let marks = self.marks;
        // Closed windows leave no other trace; the mark tells a reused handle apart.
        self.areas[i].snapped.retain(|s| is_window(s.0.0 as isize) && marks.zones(s.0) == s.1);
        let zones = self.areas[i].zones_of(w);
        let same: Vec<HWND> = self.areas[i].snapped.iter().filter(|s| s.1 == zones).map(|s| s.0).collect();
        let Some(at) = same.iter().position(|s| *s == w) else { return };
        let next = same[(at + if back { same.len() - 1 } else { 1 }) % same.len()];
        if next != w && win::on_current_desktop(next) {
            win::activate(next);
        }
    }

    // ---- new windows -----------------------------------------------------

    fn window_opened(&mut self, w: HWND) {
        if !self.can_snap(w) || !unsafe { GetPropW(w, w!("PowerToys_LaunchedByWorkspaces")) }.is_invalid() || !self.marks.zones(w).is_empty() {
            return;
        }
        self.sync();
        let active = unsafe { MonitorFromPoint(sys::cursor(), MONITOR_DEFAULTTOPRIMARY) };
        if self.o.reopen_in_zone {
            let app = sys::process_path(w);
            let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
            let mut order: Vec<usize> = (0..self.areas.len()).collect();
            order.sort_by_key(|i| (self.areas[*i].monitor != active, self.areas[*i].monitor != primary));
            for i in order {
                let a = &self.areas[i];
                let zones = self.store.last_zones(&app, &a.id, a.layout.data.uuid);
                if self.snap(i, w, &zones, true) {
                    return;
                }
            }
        }
        // Windows are shown again when switching desktops: move each one only once.
        if self.o.open_on_active && self.marks.get(w, place::MOVED) == 0 {
            self.marks.set(w, place::MOVED, 1);
            place::open_on(w, active);
        }
    }
}

impl Module for FancyZones {
    fn configure(&mut self, p: &Props) {
        let on = |key: &str, default: bool| p.bool(&format!("fancyzones_{key}"), default);
        let span = self.o.span;
        self.o = Options {
            shift_drag: on("shiftDrag", true),
            mouse_switch: on("mouseSwitch", false),
            middle_spans: on("mouseMiddleClickSpanningMultipleZones", false),
            wheel_switch: on("mouseWheelLayoutSwitch", false),
            arrows: on("overrideSnapHotkeys", false),
            across_monitors: on("moveWindowAcrossMonitors", false),
            by_position: on("moveWindowsBasedOnPosition", false),
            move_on_display_change: on("displayOrWorkAreaChange_moveWindows", true),
            move_on_layout_change: on("zoneSetChange_moveWindows", false),
            reopen_in_zone: on("appLastZone_moveWindows", false),
            open_on_active: on("openWindowOnActiveMonitor", false),
            restore_size: on("restoreSize", false),
            quick_switch: on("quickLayoutSwitch", true),
            flash: on("flashZonesOnQuickSwitch", true),
            editor_at_cursor: p.bool("use_cursorpos_editor_startupscreen", true),
            show_everywhere: on("show_on_all_monitors", false),
            span: on("span_zones_across_monitors", false),
            transparent: on("makeDraggedWindowTransparent", true),
            allow_child: on("allowChildWindowSnap", false),
            square_corners: on("disableRoundCornersOnSnap", false),
            cycle: on("windowSwitching", true),
            label: on("layoutNameLabelEnabled", true),
        };
        self.overlap = Overlap::from_index(p.int("fancyzones_overlappingZonesAlgorithm", 0, 0..=3));
        self.opacity = (p.int("fancyzones_highlight_opacity", 50, 0..=100) * 255 / 100) as u8;
        self.numbers = on("showZoneNumber", true);
        self.look = (!on("systemTheme", true)).then(|| Look {
            inactive: Argb { a: self.opacity, ..p.color("fancyzones_zoneColor", "#AACDFF") },
            border: p.color("fancyzones_zoneBorderColor", "#FFFFFF"),
            highlight: Argb { a: self.opacity, ..p.color("fancyzones_zoneHighlightColor", "#008CFF") },
            number: p.color("fancyzones_zoneNumberColor", "#000000"),
            show_numbers: self.numbers,
        });
        self.label = LabelLook {
            text: p.color("fancyzones_layoutNameLabelTextColor", "#FFFFFF"),
            background: p.color("fancyzones_layoutNameLabelBackgroundColor", "#262626"),
            size: p.int("fancyzones_layoutNameLabelFontSize", 36, 8..=1000),
            padding: p.int("fancyzones_layoutNameLabelPadding", 12, 0..=1000),
            duration: p.int("fancyzones_layoutNameLabelDuration", 1500, 300..=60_000) as u32,
            place: p.int("fancyzones_layoutNameLabelPlacement", 1, 0..=6),
        };
        self.editor = p.hotkey("fancyzones_editor_hotkey", keys(true, false, true, false, 0xC0));
        self.next = p.hotkey("fancyzones_nextTab_hotkey", keys(true, false, false, false, 0x22));
        self.previous = p.hotkey("fancyzones_prevTab_hotkey", keys(true, false, false, false, 0x21));
        self.excluded = p.excluded_apps();
        let watch = self.o.reopen_in_zone || self.o.open_on_active;
        if watch == self.opens.is_empty() {
            self.opens = if watch { [EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED].iter().filter_map(|e| WinEventHook::new(*e, 0)).collect() } else { vec![] };
        }
        if !std::mem::replace(&mut self.started, true) || span != self.o.span {
            self.rebuild(self.o.move_on_layout_change);
        }
    }
    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        let mut all = vec![(EDITOR, self.editor, false)];
        if self.o.cycle {
            all.extend([(NEXT, self.next, true), (PREVIOUS, self.previous, true)]);
        }
        if self.o.arrows {
            for (i, (vk, arrow)) in ARROWS.iter().enumerate() {
                if self.o.by_position || matches!(arrow, Arrow::Left | Arrow::Right) {
                    let id = ARROW + i as u8;
                    all.extend([(id, keys(true, false, false, false, *vk), true), (id + 4, keys(true, false, false, true, *vk), true), (id + 4, keys(true, true, false, true, *vk), true)]);
                }
            }
        }
        if self.o.quick_switch {
            for d in self.store.hotkeys.keys().filter(|d| (0..=9).contains(*d)).map(|d| *d as u8) {
                for (offset, key, shift) in [(0, b'0', false), (10, 0x60, false), (20, b'0', true), (30, 0x60, true)] {
                    all.push((DIGIT + offset + d, keys(true, true, shift, true, key + d), false));
                }
            }
        }
        all
    }
    fn files_changed(&mut self) {
        if self.store.refresh() {
            self.refresh_layouts();
        }
    }
    fn event(&mut self, ev: &Event) {
        match *ev {
            Event::Hotkey { id: EDITOR, .. } => self.choose_layout(),
            Event::Hotkey { id: NEXT, .. } => self.cycle_windows(false),
            Event::Hotkey { id: PREVIOUS, .. } => self.cycle_windows(true),
            Event::Hotkey { id, .. } if id >= DIGIT => {
                let id = id - DIGIT;
                // With Shift only while it is held to show the zones.
                if id < 20 || self.drag.as_ref().is_some_and(|d| d.on) {
                    self.quick_layout((id % 10) as i32);
                } else {
                    sys::replay_key(if id < 30 { b'0' } else { 0x60 } + id % 10);
                }
            }
            Event::Hotkey { id, .. } if (ARROW..ARROW + 8).contains(&id) => {
                let (vk, arrow) = ARROWS[(id - ARROW) as usize % 4];
                if !self.arrow(arrow, id >= ARROW + 4) {
                    sys::replay_key(vk);
                }
            }
            Event::Win { event: EVENT_SYSTEM_MOVESIZESTART, hwnd, .. } => self.start_drag(hwnd),
            Event::Win { event: EVENT_SYSTEM_MOVESIZEEND, .. } => self.end_drag(),
            Event::Win { event: EVENT_OBJECT_DESTROY, hwnd, object, .. } if object == OBJID_WINDOW.0 && self.drag.as_ref().is_some_and(|d| d.w == hwnd) => self.stop_drag(),
            Event::Win { event: EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED, hwnd, object, child: 0 } if object == OBJID_WINDOW.0 && !self.opens.is_empty() => self.window_opened(hwnd),
            Event::Mouse { .. } | Event::Key { .. } => self.drag_input(ev),
            // Several arrive together, and monitors need a moment to settle.
            Event::DisplayChange => sys::set_timer(self.cx.timer(T_DISPLAY), 300),
            Event::Timer(t) if t == self.cx.timer(T_DISPLAY) => {
                sys::kill_timer(t);
                self.rebuild(self.o.move_on_display_change);
            }
            Event::Timer(t) if t == self.cx.timer(T_FLASH) => {
                sys::kill_timer(t);
                self.areas.iter_mut().filter_map(|a| a.view.as_mut()).for_each(|v| log_err("fancy zones", v.hide_zones()));
                if !self.labelled {
                    self.hide_all();
                }
            }
            Event::Timer(t) if t == self.cx.timer(T_LABEL) => {
                sys::kill_timer(t);
                self.labelled = false;
                if self.drag.is_none() {
                    self.hide_all();
                }
            }
            _ => {}
        }
    }
}

impl Drop for FancyZones {
    fn drop(&mut self) {
        self.stop_drag();
        self.hide_all();
    }
}
