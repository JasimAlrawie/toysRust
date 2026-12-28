//! Live zoom: the Magnification API's lens over the monitor under the pointer, moving as ZoomIt moves it. It is
//! click through, so the programs below go on being used.
use super::zoom::{self, Animation};
use crate::{sys, ui::gfx::import};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::InvalidateRect,
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

/// How often the view moves, in ms.
const FRAME: u32 = 10;
const MS_SHOWMAGNIFIEDCURSOR: u32 = 1;
const MW_FILTERMODE_EXCLUDE: u32 = 0;

#[repr(C)]
struct Transform([[f32; 3]; 3]);

/// The functions of magnification.dll, loaded only if live zoom is used.
#[derive(Clone, Copy)]
struct Mag {
    init: unsafe extern "system" fn() -> BOOL,
    uninit: unsafe extern "system" fn() -> BOOL,
    transform: unsafe extern "system" fn(HWND, *const Transform) -> BOOL,
    filter: unsafe extern "system" fn(HWND, u32, i32, *const HWND) -> BOOL,
    cursor: unsafe extern "system" fn(BOOL) -> BOOL,
    smoothing: unsafe extern "system" fn(HWND, BOOL) -> BOOL,
}

impl Mag {
    fn load() -> Result<Self> {
        let dll = w!("magnification.dll");
        Ok(Self {
            init: import(dll, s!("MagInitialize"))?,
            uninit: import(dll, s!("MagUninitialize"))?,
            transform: import(dll, s!("MagSetWindowTransform"))?,
            filter: import(dll, s!("MagSetWindowFilterList"))?,
            cursor: import(dll, s!("MagShowSystemCursor"))?,
            smoothing: import(dll, s!("MagSetLensUseBitmapSmoothing"))?,
        })
    }
}

/// The pointer comes back, after a crash too.
pub fn show_cursor() {
    if let Ok(mag) = Mag::load() {
        let _ = unsafe { (mag.cursor)(true.into()) };
    }
}

/// The top left corner of what is shown, in the monitor: it keeps under the pointer while the zoom changes,
/// and after that only moves when the pointer comes near its border.
pub fn view(level: f32, cursor: (f32, f32), size: (f32, f32), before: (f32, f32, f32), moving: bool) -> (f32, f32) {
    let (width, height) = ((size.0 / level).ceil(), (size.1 / level).ceil());
    let (x, y) = if moving {
        zoom::source(level, cursor, size)
    } else {
        let (left, top, was) = before;
        (zoom::follow(left, (size.0 / was).ceil(), cursor.0), zoom::follow(top, (size.1 / was).ceil(), cursor.1))
    };
    (x.floor().clamp(0., (size.0 - width).max(0.)), y.floor().clamp(0., (size.1 - height).max(0.)))
}

/// The hidden windows of the lens.
pub struct Lens {
    mag: Mag,
    pub host: HWND,
    lens: HWND,
}

impl Lens {
    pub fn new(area: RECT) -> Result<Self> {
        let mag = Mag::load()?;
        unsafe { (mag.init)() }.ok()?;
        let windows = || -> Result<(HWND, HWND)> {
            let host = sys::create_overlay(WS_EX_TOPMOST | WS_EX_LAYERED, area)?;
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(MS_SHOWMAGNIFIEDCURSOR);
            let lens = unsafe {
                SetLayeredWindowAttributes(host, COLORREF(0), 255, LWA_ALPHA)?;
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("Magnifier"), w!(""), style, 0, 0, area.right - area.left, area.bottom - area.top, Some(host), None, None, None)
            };
            let lens = lens.inspect_err(|_| {
                let _ = unsafe { DestroyWindow(host) };
            })?;
            Ok((host, lens))
        };
        match windows() {
            Ok((host, lens)) => {
                let me = Self { mag, host, lens };
                me.exclude(None);
                Ok(me)
            }
            Err(e) => {
                let _ = unsafe { (mag.uninit)() };
                Err(e)
            }
        }
    }

    /// Shows the desktop from `(x, y)` enlarged `level` times.
    pub fn set(&self, level: f32, (x, y): (f32, f32)) -> Result<()> {
        let matrix = Transform([[level, 0., -x * level], [0., level, -y * level], [0., 0., 1.]]);
        unsafe {
            (self.mag.transform)(self.lens, &matrix).ok()?;
            let _ = InvalidateRect(Some(self.lens), None, false);
        }
        Ok(())
    }

    /// Leaves our windows out of what is magnified: the lens, and `other` on top of it.
    fn exclude(&self, other: Option<HWND>) {
        let windows = [self.host, other.unwrap_or_default()];
        let _ = unsafe { (self.mag.filter)(self.lens, MW_FILTERMODE_EXCLUDE, 1 + other.is_some() as i32, windows.as_ptr()) };
    }
}

impl Drop for Lens {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.host);
            let _ = (self.mag.uninit)();
        }
    }
}

pub struct LiveZoom {
    lens: Lens,
    pub area: RECT,
    animation: Animation,
    level: f32,
    at: (f32, f32),
    animate: bool,
    smooth: bool,
    leaving: bool,
    timer: usize,
}

impl LiveZoom {
    pub fn new(level: f32, animate: bool, smooth: bool, timer: usize) -> Result<Self> {
        let pt = sys::cursor();
        let area = sys::monitor_rect(pt);
        let mut animation = Animation::still(1.);
        if animate {
            animation.start(1., level, sys::now(), zoom::duration(1., level, true));
        } else {
            animation = Animation::still(level);
        }
        let mut me = Self { lens: Lens::new(area)?, area, animation, level: 1., at: (0., 0.), animate, smooth, leaving: false, timer };
        // Where it starts, as if the zoom had just changed.
        me.level = if animate { 1. } else { level };
        me.place(me.level, true)?;
        me.show(true);
        Ok(me)
    }

    fn place(&mut self, level: f32, moving: bool) -> Result<()> {
        let pt = sys::cursor();
        let size = ((self.area.right - self.area.left) as f32, (self.area.bottom - self.area.top) as f32);
        let cursor = ((pt.x - self.area.left) as f32, (pt.y - self.area.top) as f32);
        self.at = view(level, cursor, size, (self.at.0, self.at.1, self.level), moving);
        self.level = level;
        self.lens.set(level, (self.area.left as f32 + self.at.0, self.area.top as f32 + self.at.1))
    }

    /// The frame timer. `false` once it has zoomed out. `cover` keeps it above the other topmost windows.
    pub fn frame(&mut self, cover: bool) -> Result<bool> {
        let moving = self.animation.active();
        let level = if moving { self.animation.sample(sys::now()) } else { self.level };
        if self.leaving && !self.animation.active() {
            return Ok(false);
        }
        // Smoothed while it changes, whatever the setting.
        let _ = unsafe { (self.lens.mag.smoothing)(self.lens.lens, (self.smooth || moving).into()) };
        self.place(level, moving)?;
        if cover {
            unsafe { SetWindowPos(self.lens.host, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }?;
        }
        Ok(true)
    }

    fn go(&mut self, target: f32) {
        let now = sys::now();
        if self.animate {
            self.animation.retarget(target, now, zoom::duration(self.level, target, !self.leaving));
        } else {
            self.animation = Animation::still(target);
            let _ = self.place(target, true);
        }
    }

    /// Ctrl+Up and Ctrl+Down.
    pub fn step(&mut self, into: bool) {
        if !self.leaving {
            self.go(zoom::step(self.animation.target(), into));
        }
    }

    /// Zooms out; the frame timer then says it is over.
    pub fn leave(&mut self) {
        self.leaving = true;
        self.go(1.);
    }

    /// The level and the corner of what is shown, in the monitor.
    pub fn shown(&self) -> (f32, (f32, f32)) {
        (self.level, self.at)
    }

    /// Hidden while a still zoom is over it.
    pub fn show(&mut self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.lens.host, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            let _ = (self.lens.mag.cursor)((!on).into());
        }
        if on {
            sys::set_timer(self.timer, FRAME);
        } else {
            sys::kill_timer(self.timer);
        }
    }

    pub fn exclude(&self, window: Option<HWND>) {
        self.lens.exclude(window);
    }
}

impl Drop for LiveZoom {
    fn drop(&mut self) {
        sys::kill_timer(self.timer);
        let _ = unsafe { (self.lens.mag.cursor)(true.into()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_follows_the_pointer() {
        let size = (1000., 600.);
        // While zooming it stays around the pointer.
        assert_eq!(view(2., (500., 300.), size, (0., 0., 1.), true), (250., 150.));
        // Then it stays put while the pointer is away from the border.
        assert_eq!(view(2., (500., 300.), size, (250., 150., 2.), false), (250., 150.));
        let (x, y) = view(2., (700., 300.), size, (250., 150., 2.), false);
        assert!(x > 250. && y == 150.);
        // And never leaves the monitor.
        assert_eq!(view(2., (1000., 600.), size, (500., 300., 2.), false), (500., 300.));
    }

    /// The lens, never shown and off every screen, takes the transform.
    #[test]
    #[ignore = "needs a desktop: opens windows off screen"]
    fn the_lens_takes_a_transform() {
        sys::create_host().unwrap();
        let lens = Lens::new(RECT { left: -30_000, top: 0, right: -29_000, bottom: 600 }).unwrap();
        lens.set(2., (100., 100.)).unwrap();
        lens.exclude(Some(sys::host()));
    }
}
