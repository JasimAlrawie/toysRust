use super::{Event, *};
use crate::{app::log_err, comp::*, input::grab::*, settings::Argb, sys::{self, WinEventHook}, win::{self, dwm}, zones::Rect};
use std::{cell::RefCell, time::{Duration, Instant}};
use windows::{
    UI::Composition::*,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::Threading::*,
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::Vector3;

const T_WAKE: usize = 0;
const T_STEP: usize = 1;
const WASH: Argb = Argb { a: 0x66, r: 255, g: 255, b: 255 };
const GOLD: Argb = Argb { a: 255, r: 255, g: 185, b: 0 };
const BLACK: Argb = Argb { a: 255, r: 0, g: 0, b: 0 };
const WHITE: Argb = Argb { a: 255, r: 255, g: 255, b: 255 };

fn from(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}
fn rect(w: HWND) -> Option<Rect> {
    win::rect(w).map(from)
}
fn remote() -> bool {
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// What covers the window while it is dragged. Windows draws it, so moving it costs next to nothing.
struct Frame {
    overlay: Overlay,
    shape: ShapeVisual,
    geometry: CompositionRoundedRectangleGeometry,
    info: Option<ContainerVisual>,
    scale: f32,
    /// From the window's rectangle, which has invisible edges, to what is seen of it.
    margins: Rect,
    drawn: Option<Rect>,
}

impl Frame {
    fn new(w: HWND, info: bool) -> Result<Self> {
        let overlay = Overlay::full_screen()?;
        let c = overlay.c.clone();
        let geometry = c.CreateRoundedRectangleGeometry()?;
        let sprite = c.CreateSpriteShapeWithGeometry(&geometry)?;
        sprite.SetFillBrush(&c.CreateColorBrushWithColor(color(WASH))?)?;
        sprite.SetStrokeBrush(&c.CreateColorBrushWithColor(color(GOLD))?)?;
        let shape = c.CreateShapeVisual()?;
        shape.Shapes()?.Append(&sprite)?;
        overlay.root.Children()?.InsertAtTop(&shape)?;
        let info = if info { Some(c.CreateContainerVisual()?) } else { None };
        if let Some(i) = &info {
            overlay.root.Children()?.InsertAtTop(i)?;
        }
        let mut me = Self { overlay, shape, geometry, info, scale: 1., margins: Rect::default(), drawn: None };
        me.measure(w)?;
        sprite.SetStrokeThickness(me.stroke())?;
        Ok(me)
    }
    fn stroke(&self) -> f32 {
        (4. * self.scale).trunc()
    }
    fn measure(&mut self, w: HWND) -> Result<()> {
        self.scale = unsafe { GetDpiForWindow(w) }.max(96) as f32 / 96.;
        self.margins = match (rect(w), dwm::<RECT>(w, DWMWA_EXTENDED_FRAME_BOUNDS)) {
            (Some(r), Some(f)) => Rect::new((f.left - r.left).max(0), (f.top - r.top).max(0), (r.right - f.right).max(0), (r.bottom - f.bottom).max(0)),
            _ => Rect::default(),
        };
        let corner = if remote() { 0. } else { win::corner_radius(w) as f32 * self.scale };
        let radius = (corner - self.stroke() / 2.).max(0.);
        self.drawn = None;
        self.geometry.SetCornerRadius(v2(radius, radius))
    }
    fn place(&mut self, r: Rect) -> Result<()> {
        let Some(old) = self.drawn.replace(r).map_or(Some(None), |old| (old != r).then_some(Some(old))) else { return Ok(()) };
        let m = self.margins;
        let (w, h) = ((r.width() - m.left - m.right).max(0) as f32, (r.height() - m.top - m.bottom).max(0) as f32);
        let (x, y) = self.overlay.to_client(POINT { x: r.left + m.left, y: r.top + m.top });
        self.shape.SetOffset(Vector3 { x, y, z: 0. })?;
        if old.is_none_or(|o| (o.width(), o.height()) != (r.width(), r.height())) {
            let line = self.stroke();
            self.shape.SetSize(v2(w, h))?;
            self.geometry.SetOffset(v2(line / 2., line / 2.))?;
            self.geometry.SetSize(v2((w - line).max(0.), (h - line).max(0.)))?;
        }
        if let Some(info) = &self.info {
            let c = &self.overlay.c;
            let line = |t: String| Text::new(c, &t, (11. * self.scale).round(), 400, WHITE, 1000.);
            let lines = [line(format!("X: {}  Y: {}", r.left, r.top))?, line(format!("W: {}  H: {}", r.width(), r.height()))?];
            let pad = 10. * self.scale;
            let box_w = lines[0].width.max(lines[1].width) + 2. * pad;
            let children = info.Children()?;
            children.RemoveAll()?;
            let back = c.CreateSpriteVisual()?;
            back.SetBrush(&c.CreateColorBrushWithColor(color(BLACK))?)?;
            children.InsertAtTop(&back)?;
            let mut top = pad;
            for l in &lines {
                l.visual.SetOffset(Vector3 { x: ((box_w - l.width) / 2.).round(), y: top, z: 0. })?;
                children.InsertAtTop(&l.visual)?;
                top += l.height.round();
            }
            back.SetSize(v2(box_w, top + pad))?;
            info.SetOffset(Vector3 { x: (x + (w - box_w) / 2.).round(), y: (y + (h - top - pad) / 2.).round(), z: 0. })?;
        }
        Ok(())
    }
}

/// A window being moved or resized. Windows are asked to change without waiting for them, and not
/// asked again until they did.
struct Drag {
    w: HWND,
    press: Press,
    handle: Handle,
    /// At the start when moving, at the last step when resizing.
    from: (i32, i32),
    rect: Rect,
    seen: (i32, i32),
    stepped: Option<Instant>,
    sent: Option<(Rect, Rect, Instant)>,
    want: Option<Rect>,
    frame: Option<Frame>,
    /// It was maximized, so its invisible edges are changing.
    restoring: bool,
}

impl Drag {
    fn new(w: HWND, press: Press, info: bool) -> Option<Self> {
        let rect = rect(w)?;
        let handle = Handle::closest(press.at, rect);
        let handle = if press.opposite { handle.across() } else { handle };
        if press.resizes() {
            // Programs lay out faster when they know that more sizes are coming.
            let _ = unsafe { PostMessageW(Some(w), WM_ENTERSIZEMOVE, WPARAM(0), LPARAM(0)) };
        }
        let mut me = Self { w, press, handle, from: press.at, rect, seen: press.at, stepped: None, sent: None, want: None, frame: None, restoring: false };
        match Frame::new(w, info) {
            Ok(mut f) => {
                log_err("grab and move frame", f.place(rect));
                let _ = unsafe { SetLayeredWindowAttributes(f.overlay.hwnd, COLORREF(0), 255, LWA_ALPHA) };
                f.overlay.show(true);
                me.frame = Some(f);
                me.shape();
            }
            Err(e) => log_err("grab and move frame", Err(e)),
        }
        Some(me)
    }
    /// The frame catches the pointer to give it the right shape.
    fn shape(&self) {
        let shape = match (self.press.resizes(), self.handle) {
            (false, _) => IDC_SIZEALL,
            (_, Handle { x: 0, .. }) => IDC_SIZENS,
            (_, Handle { y: 0, .. }) => IDC_SIZEWE,
            (_, Handle { x, y }) if x == y => IDC_SIZENWSE,
            _ => IDC_SIZENESW,
        };
        if let Some(f) = &self.frame {
            sys::catch_pointer(f.overlay.hwnd, shape);
        }
    }
    fn place(&mut self, r: Rect) {
        if let Some(f) = &mut self.frame {
            log_err("grab and move frame", f.place(r));
        }
    }
    fn moved(&mut self, at: (i32, i32)) {
        self.seen = at;
        if self.stepped.is_none_or(|t| t.elapsed() >= Duration::from_millis(16)) {
            self.step(false);
        }
    }
    /// Brings the window to the last position of the pointer.
    fn step(&mut self, last: bool) {
        self.observe();
        let (at, resizes) = (self.seen, self.press.resizes());
        if at == self.from && self.stepped.is_none() {
            return;
        }
        let first = self.stepped.replace(Instant::now()).is_none();
        if first && unsafe { IsZoomed(self.w) }.as_bool() {
            self.unmaximize(at);
        }
        let (dx, dy) = (at.0 - self.from.0, at.1 - self.from.1);
        if !resizes {
            let to = self.rect.offset(dx, dy);
            self.request(to, last);
            return self.place(to);
        }
        self.from = at;
        if self.press.opposite {
            self.rect = self.handle.drag(self.rect, -dx, -dy);
        } else {
            let handle = Handle::closest(at, self.rect);
            if std::mem::replace(&mut self.handle, handle) != handle {
                self.shape();
            }
            self.rect = handle.drag(self.rect, dx, dy);
        }
        self.request(self.rect, last);
    }
    fn unmaximize(&mut self, at: (i32, i32)) {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if unsafe { GetWindowPlacement(self.w, &mut p) }.is_err() {
            return;
        }
        let normal = from(p.rcNormalPosition);
        let grabbed = if self.press.resizes() { at } else { self.from };
        self.rect = restored(grabbed, self.rect, (normal.width(), normal.height()));
        self.from = at;
        self.restoring = true;
        let _ = unsafe { ShowWindowAsync(self.w, SW_RESTORE) };
        self.submit(self.rect, true);
        if self.press.resizes() && !self.press.opposite {
            self.handle = Handle::closest(at, self.rect);
            self.shape();
        }
    }
    fn request(&mut self, to: Rect, now: bool) {
        self.want = None;
        match self.sent {
            Some((_, sent, _)) if sent == to => {}
            Some(_) if !now => self.want = Some(to),
            None if rect(self.w) == Some(to) => {}
            _ => self.submit(to, self.press.resizes()),
        }
    }
    fn submit(&mut self, to: Rect, size: bool) {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | if size { Default::default() } else { SWP_NOSIZE };
        let before = rect(self.w).unwrap_or(to);
        if unsafe { SetWindowPos(self.w, None, to.left, to.top, to.width(), to.height(), flags) }.is_ok() {
            self.sent = Some((before, to, Instant::now()));
        }
    }
    fn observe(&mut self) {
        let Some(now) = rect(self.w) else { return };
        if let Some((before, to, at)) = self.sent
            && (now == to || now != before || at.elapsed() >= Duration::from_millis(100))
        {
            self.sent = None;
            if self.restoring && !unsafe { IsZoomed(self.w) }.as_bool() {
                self.restoring = false;
                let w = self.w;
                self.frame.iter_mut().for_each(|f| log_err("grab and move frame", f.measure(w)));
            }
            if let Some(want) = self.want.take() {
                self.submit(want, self.press.resizes());
            }
        }
        // The frame goes with the window, not with the pointer: some programs take a while.
        if self.press.resizes() {
            self.place(now);
        }
    }
}

impl Drop for Drag {
    fn drop(&mut self) {
        if self.press.resizes() {
            let _ = unsafe { PostMessageW(Some(self.w), WM_EXITSIZEMOVE, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// The keyboard filter notices the modifier; only then is the mouse hooked.
pub struct GrabAndMove {
    cx: Cx,
    engine: Rc<RefCell<Engine>>,
    skip_games: bool,
    show_info: bool,
    excluded: Vec<String>,
    target: HWND,
    drag: Option<Drag>,
    pointer: (i32, i32),
    hooked: bool,
    foreground: Option<WinEventHook>,
}

fn send(e: &mut Engine) {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let input: Vec<_> = e.send.drain(..).map(|s| {
        let key = |k: Key, up| {
            let mut flags = if up { KEYEVENTF_KEYUP } else { Default::default() };
            if k.extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            sys::Input::Key(VIRTUAL_KEY(k.vk as u16), k.scan as u16, flags)
        };
        // Injected buttons are the physical ones.
        let button = |b, up| sys::Input::Mouse(match ((b == Button::Right) != swapped, up) {
            (false, false) => MOUSEEVENTF_LEFTDOWN,
            (false, true) => MOUSEEVENTF_LEFTUP,
            (true, false) => MOUSEEVENTF_RIGHTDOWN,
            (true, true) => MOUSEEVENTF_RIGHTUP,
        });
        match s {
            Send::KeyDown(k) => key(k, false),
            Send::KeyUp(k) => key(k, true),
            Send::Down(b) => button(b, false),
            Send::Up(b) => button(b, true),
            Send::Nothing => sys::Input::Key(VIRTUAL_KEY(0xFF), 0, KEYEVENTF_KEYUP),
        }
    }).collect();
    sys::send_all(&input);
}

fn in_game(skip: bool) -> bool {
    // Remote sessions may look like full-screen games.
    skip && !remote() && sys::game_mode()
}

/// Something else is pressed, so this is some other shortcut.
fn busy_keys(e: &Engine) -> bool {
    let buttons_and_modifiers = |k: u16| matches!(k, 0..=6 | 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 | 0xFF..);
    let other = if e.win { sys::is_down(VK_MENU) } else { sys::win_down() };
    other || [VK_CONTROL, VK_SHIFT].iter().any(|k| sys::is_down(*k) && !e.is_opposite(k.0 as u32))
        || (0..256).any(|k| !buttons_and_modifiers(k) && sys::is_down(VIRTUAL_KEY(k)))
}

/// Parts of Windows itself, by class and program.
fn is_system(w: HWND) -> bool {
    match win::class(w).as_str() {
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "tooltips_class32" | "#32768"
        | "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow" | "Windows.UI.Composition.DesktopWindowContentBridge" | "Shell_InputSwitchTopLevelWindow" => true,
        class @ ("Windows.UI.Core.CoreWindow" | "ControlCenterWindow" | "WindowsDashboard") => {
            let hosts: &[&str] = match class {
                "ControlCenterWindow" => &["SHELLHOST.EXE"],
                "WindowsDashboard" => &["WIDGETBOARD.EXE"],
                _ => &["STARTMENUEXPERIENCEHOST.EXE", "SHELLEXPERIENCEHOST.EXE", "SEARCHHOST.EXE"],
            };
            let path = sys::process_path(w).to_uppercase();
            hosts.iter().any(|h| path.contains(h))
        }
        _ => false,
    }
}

fn window_at(at: (i32, i32)) -> Option<HWND> {
    let pt = POINT { x: at.0, y: at.1 };
    let usable = |w: HWND| {
        let root = unsafe { GetAncestor(w, GA_ROOT) };
        let w = if root.is_invalid() { w } else { root };
        (!w.is_invalid() && win::thread_and_process(w).1 != unsafe { GetCurrentProcessId() } && !is_system(w)).then_some(w)
    };
    let front = || usable(unsafe { GetForegroundWindow() });
    // Remote sessions do not always tell the right window.
    if remote() && let Some(w) = front() {
        return Some(w);
    }
    let inside = |w: &HWND| rect(*w).is_some_and(|r| (r.left..r.right).contains(&pt.x) && (r.top..r.bottom).contains(&pt.y));
    usable(unsafe { WindowFromPoint(pt) }).or_else(|| front().filter(inside))
}

impl GrabAndMove {
    pub fn new(cx: Cx) -> Self {
        Self { cx, engine: Default::default(), skip_games: true, show_info: false, excluded: vec![], target: HWND::default(), drag: None, pointer: (0, 0), hooked: false, foreground: None }
    }
    fn ask(&mut self, press: Press) -> Answer {
        if in_game(self.skip_games) {
            return Answer::NotNow;
        }
        match window_at(press.at) {
            Some(w) if !sys::is_excluded(w, &self.excluded) && (!press.resizes() || win::style(w).contains(WS_THICKFRAME)) => {
                self.target = w;
                Answer::Yes
            }
            _ => Answer::NotHere,
        }
    }
    /// Does what the engine decided inside the hooks.
    fn settle(&mut self) {
        let asked = self.engine.borrow().phase();
        if let Phase::Asking { press, .. } = asked {
            let answer = self.ask(press);
            let mut e = self.engine.borrow_mut();
            e.decide(answer);
            send(&mut e);
        }
        let e = self.engine.borrow();
        let (phase, mouse, session) = (e.phase(), e.needs_mouse(), e.in_session());
        drop(e);
        self.hook(mouse);
        if session != self.foreground.is_some() {
            self.foreground = session.then(|| WinEventHook::new(EVENT_SYSTEM_FOREGROUND, 0)).flatten();
        }
        let press = if let Phase::Dragging(p) = phase { Some(p) } else { None };
        if self.drag.as_ref().is_some_and(|d| press != Some(d.press)) {
            sys::kill_timer(self.cx.timer(T_STEP));
            if let Some(mut d) = self.drag.take() {
                d.seen = self.pointer;
                d.step(true);
            }
        }
        if self.drag.is_none()
            && let Some(p) = press
        {
            self.drag = Drag::new(self.target, p, self.show_info);
            if self.drag.is_some() {
                sys::set_timer(self.cx.timer(T_STEP), 10);
            }
        }
    }
    fn hook(&mut self, on: bool) {
        if std::mem::replace(&mut self.hooked, on) == on {
            return;
        }
        let engine = self.engine.clone();
        sys::filter_mouse(self.cx.index, on.then(|| Box::new(move |msg: u32, info: &MSLLHOOKSTRUCT| {
            if info.flags & LLMHF_INJECTED != 0 {
                return false;
            }
            let (Ok(mut e), at) = (engine.try_borrow_mut(), (info.pt.x, info.pt.y)) else { return false };
            let taken = match msg {
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    let opposite = [VK_CONTROL, VK_SHIFT].iter().any(|k| e.is_opposite(k.0 as u32) && sys::is_down(*k));
                    e.press(if msg == WM_LBUTTONDOWN { Button::Left } else { Button::Right }, at, opposite)
                }
                WM_LBUTTONUP => e.release(Button::Left),
                WM_RBUTTONUP => e.release(Button::Right),
                _ => {
                    e.moved(at);
                    false
                }
            };
            send(&mut e);
            taken
        }) as sys::MouseFilter));
    }
    fn abandon(&mut self) {
        let mut e = self.engine.borrow_mut();
        e.abandon();
        send(&mut e);
        drop(e);
        self.settle();
    }
}

impl Module for GrabAndMove {
    fn configure(&mut self, p: &Props) {
        self.abandon();
        self.skip_games = p.bool("doNotActivateOnGameMode", true);
        self.show_info = p.bool("showGeometry", false);
        self.excluded = p.apps(&["excluded_apps"]);
        let mut e = self.engine.borrow_mut();
        e.win = p.int("modifierKey", 0, 0..=i32::MAX) == 1;
        e.absorb_alt = p.bool("shouldAbsorbAlt", true);
        e.resize = p.bool("useAltResize", true);
        e.opposite = match p.int("oppositeResizeModifier", 0, 0..=3) {
            1 => Opposite::Shift,
            2 => Opposite::Disabled,
            _ => Opposite::Ctrl,
        };
        e.threshold = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
        drop(e);

        let (engine, wake) = (self.engine.clone(), self.cx.timer(T_WAKE));
        let (skip_games, excluded) = (self.skip_games, p.apps(&["excluded_apps_for_modifier"]));
        sys::filter_keys(self.cx.index, Some(Box::new(move |info, down| {
            if info.flags.contains(LLKHF_INJECTED) {
                return false;
            }
            let Ok(mut e) = engine.try_borrow_mut() else { return false };
            let before = (e.in_session(), e.phase());
            let key = Key { vk: info.vkCode, scan: info.scanCode, extended: info.flags.contains(LLKHF_EXTENDED) };
            let busy = !e.in_session() && down && busy_keys(&e);
            let taken = e.key(key, down, || !busy && !sys::is_excluded(unsafe { GetForegroundWindow() }, &excluded) && !in_game(skip_games));
            send(&mut e);
            if before != (e.in_session(), e.phase()) {
                sys::push(Event::Timer(wake));
            }
            taken
        })));
    }
    fn event(&mut self, ev: &Event) {
        match *ev {
            Event::Timer(t) if t == self.cx.timer(T_WAKE) => self.settle(),
            Event::Timer(t) if t == self.cx.timer(T_STEP) => self.drag.iter_mut().for_each(|d| d.step(false)),
            Event::Mouse { pt, .. } if self.hooked => {
                self.pointer = (pt.x, pt.y);
                self.settle();
                self.drag.iter_mut().for_each(|d| d.moved((pt.x, pt.y)));
            }
            // The release of a key goes unnoticed over an administrator's window or the lock screen.
            Event::Win { event: EVENT_SYSTEM_FOREGROUND, hwnd, .. } if self.foreground.is_some() && self.drag.as_ref().is_none_or(|d| d.w != hwnd) => {
                let held = if self.engine.borrow().win { sys::win_down() } else { sys::is_down(VK_MENU) };
                if !held {
                    self.abandon();
                }
            }
            Event::SessionLock(true) => self.abandon(),
            _ => {}
        }
    }
}

impl Drop for GrabAndMove {
    fn drop(&mut self) {
        sys::filter_keys(self.cx.index, None);
        self.abandon();
        self.hook(false);
    }
}
