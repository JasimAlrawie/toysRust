//! The window of a zoomed or drawn on screen: the input goes to the `Session`, which is drawn back.
use super::{paint::{Capture, FontName, Painter, View}, session::{Action, Mode, Mods, Session}};
use crate::{gdi::Canvas, sys, ui::gfx::Renderer, win};
use std::rc::Rc;
use windows::{
    Win32::{
        Foundation::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// How often the picture is drawn again while something changes, in ms.
const FRAME: u32 = 10;

/// A picture of that part of the desktop.
pub fn grab(area: RECT) -> Result<Capture> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let canvas = Canvas::new(w, h)?;
    if !canvas.grab(area.left, area.top) {
        return Err(Error::from_thread());
    }
    Ok(Capture { pixels: canvas.pixels().to_vec(), size: (w as u32, h as u32) })
}

pub struct Screen {
    pub hwnd: HWND,
    pub session: Session,
    pub area: RECT,
    painter: Painter,
    renderer: Renderer,
    timer: usize,
    armed: bool,
    dragging: bool,
    wheel: crate::logic::Notches,
    /// Live draw, with the pointer reaching the programs below.
    pub passing: bool,
    /// The first half of a character outside the basic plane.
    surrogate: u16,
    shape: Mode,
}

pub fn release_pointer() {
    let _ = unsafe { ClipCursor(None) };
}

impl Screen {
    pub fn new(area: RECT, capture: Option<Rc<Capture>>, font: FontName, session: Session, module: usize, timer: usize) -> Result<Self> {
        let size = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
        let hwnd = sys::create_panel(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST, area)?;
        let renderer = Renderer::for_screen(hwnd, size).inspect_err(|_| {
            let _ = unsafe { DestroyWindow(hwnd) };
        })?;
        sys::on_crash(module, Some(super::crash));
        let shape = session.mode;
        let mut me = Self { hwnd, session, area, painter: Painter::new(capture, font), renderer, timer, armed: false, dragging: false, wheel: Default::default(), passing: false, surrogate: 0, shape };
        me.cursor();
        // Drawn before it is shown, so nothing flashes.
        me.draw()?;
        let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
        win::activate(hwnd);
        me.later();
        Ok(me)
    }

    fn cursor(&self) {
        sys::panel_cursor(self.hwnd, matches!(self.session.mode, Mode::Select { .. }).then_some(IDC_CROSS));
    }

    /// Draws again soon. Several changes make one picture.
    pub fn later(&mut self) {
        if !self.armed {
            self.armed = true;
            sys::set_timer(self.timer, FRAME);
        }
    }

    pub fn capture(&self) -> Option<Rc<Capture>> {
        self.painter.capture.clone()
    }

    fn draw(&mut self) -> Result<()> {
        let s = &self.session;
        let selecting = matches!(s.mode, Mode::Select { .. }).then(|| s.selection());
        let view = View {
            level: s.level,
            source: s.source(),
            ops: &s.doc.ops,
            current: s.current.as_ref(),
            pen: s.pen_shown().filter(|_| !self.passing).map(|at| (at, s.options.ink, s.options.width as f32)),
            typing: s.mode == Mode::Type,
            selecting,
            smooth: s.options.smooth || s.animating(),
        };
        let painter = &mut self.painter;
        self.renderer.paint(|ctx| painter.draw(ctx, &view))
    }

    /// The frame timer.
    pub fn frame(&mut self) -> Result<()> {
        self.session.tick(sys::now());
        if !self.session.animating() {
            self.armed = false;
            sys::kill_timer(self.timer);
        }
        self.draw()
    }

    /// Lets the pointer through to the programs below, or takes it back.
    pub fn pass_through(&mut self, on: bool) {
        self.passing = on;
        let ex = win::ex_style(self.hwnd);
        let flags = WS_EX_TRANSPARENT | WS_EX_LAYERED;
        unsafe {
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, if on { ex | flags } else { ex & !flags }.0 as i32);
            if on {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
        }
        if !on {
            win::activate(self.hwnd);
        }
        self.later();
    }

    /// Does what the session asked for outside itself; returns the rest.
    pub fn actions(&mut self) -> Vec<Action> {
        if self.shape != self.session.mode {
            self.shape = self.session.mode;
            self.cursor();
            // The message that follows the pointer will not come until it moves.
            unsafe { SetCursor(matches!(self.shape, Mode::Select { .. }).then(|| LoadCursorW(None, IDC_CROSS).ok()).flatten()) };
        }
        std::mem::take(&mut self.session.actions)
            .into_iter()
            .filter(|a| match a {
                Action::Clip(region) => {
                    let r = region.map(|(x, y, w, h)| {
                        let (left, top) = (self.area.left + x.floor() as i32, self.area.top + y.floor() as i32);
                        RECT { left, top, right: left + w.ceil() as i32, bottom: top + h.ceil() as i32 }
                    });
                    let _ = unsafe { ClipCursor(r.as_ref().map(|r| r as *const _)) };
                    false
                }
                Action::Warp(p) => {
                    let _ = unsafe { SetCursorPos(self.area.left + p.0.round() as i32, self.area.top + p.1.round() as i32) };
                    false
                }
                _ => true,
            })
            .collect()
    }

    /// A message of the window.
    pub fn message(&mut self, msg: u32, wp: usize, lp: isize) {
        let at = || ((lp & 0xFFFF) as i16 as f32, (lp >> 16 & 0xFFFF) as i16 as f32);
        // MK_SHIFT and MK_CONTROL of mouse messages.
        let held = |tab| Mods { shift: wp & 4 != 0, ctrl: wp & 8 != 0, tab };
        let s = &mut self.session;
        match msg {
            WM_MOUSEMOVE => s.mouse_move(at()),
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(self.hwnd) };
                self.dragging = true;
                s.left_down(at(), held(sys::is_down(VK_TAB)));
            }
            WM_LBUTTONUP => {
                if std::mem::take(&mut self.dragging) {
                    let _ = unsafe { ReleaseCapture() };
                    s.left_up(at());
                }
            }
            WM_RBUTTONDOWN => s.right_down(sys::now()),
            WM_MOUSEWHEEL => {
                // ZoomIt counts part of a notch as one, which makes a touchpad jump.
                let steps = self.wheel.turn((wp >> 16) as i16 as i32);
                if steps != 0 {
                    s.wheel(steps, wp & 8 != 0, sys::now());
                }
            }
            WM_KEYDOWN => {
                let mods = Mods { ctrl: sys::is_down(VK_CONTROL), shift: sys::is_down(VK_SHIFT), tab: sys::is_down(VK_TAB) };
                s.key(wp as u8, mods, sys::now());
            }
            WM_CHAR => {
                let unit = wp as u16;
                if (0xD800..0xDC00).contains(&unit) {
                    self.surrogate = unit;
                } else {
                    let units = [std::mem::take(&mut self.surrogate), unit];
                    let units = if units[0] == 0 { &units[1..] } else { &units[..] };
                    char::decode_utf16(units.iter().copied()).flatten().for_each(|c| s.type_char(c));
                }
            }
            WM_CLOSE => s.close(sys::now()),
            _ => return,
        }
        self.later();
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        sys::kill_timer(self.timer);
        release_pointer();
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}
