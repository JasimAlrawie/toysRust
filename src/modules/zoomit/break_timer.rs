//! ZoomIt's break timer: a countdown over a plain background, the faded desktop or a picture.
use super::{config::Config, draw::Ink, paint::{Capture, Painter}, screen};
use crate::{app::log_err, modules::advanced_paste::clip, sys, ui::gfx::Renderer, win};
use std::rc::Rc;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*},
        Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME},
        System::{Power::*, Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0}},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

/// Distance of the time from the edges of the screen.
const MARGIN: f32 = 50.;

/// The time left, in seconds; it goes on below zero.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Countdown(pub i32);

impl Countdown {
    pub fn new(minutes: u32) -> Self {
        Self(minutes.min(99 * 60) as i32 * 60)
    }

    /// A second passed. True when the time is up just now.
    pub fn tick(&mut self) -> bool {
        self.0 -= 1;
        self.0 == 0
    }

    /// Steps of a minute, as ZoomIt: a part of a minute is first completed, which counts as one step up.
    pub fn minutes(&mut self, mut steps: i32) {
        self.0 = self.0.max(0);
        if self.0 % 60 != 0 {
            self.0 += 60 - self.0 % 60;
            steps -= 1;
        }
        self.0 = (self.0 + steps * 60).max(0);
    }

    /// Ten seconds more or less, to a round number.
    pub fn seconds(&mut self, delta: i32) {
        if self.0 <= 0 && delta <= 0 {
            return;
        }
        self.0 = (self.0.max(0) + delta).max(0);
        self.0 -= self.0 % 10;
    }

    /// The time, and under it how long ago it ran out.
    pub fn text(&self, show_expired: bool) -> (String, Option<String>) {
        let time = if self.0 > 0 { format!(" {}:{:02}", self.0 / 60, self.0 % 60) } else { "0:00".into() };
        let late = (show_expired && self.0 < 0).then(|| format!("(- {}:{:02})", -self.0 / 60, -self.0 % 60));
        (time, late)
    }
}

/// Top left corners of the time and of what goes under it, at one of the nine places of the screen.
fn place(position: u32, screen: (f32, f32), time: (f32, f32), late: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let position = position.min(8);
    let x = match position % 3 {
        0 => MARGIN,
        1 => (screen.0 - time.0) / 2.,
        _ => screen.0 - time.0 - MARGIN,
    };
    let y = match position / 3 {
        0 => MARGIN,
        1 => (screen.1 - time.1) / 2.,
        _ => screen.1 - time.1 - MARGIN - late.1,
    };
    ((x, y), (x + (time.0 - late.0) / 2., y + time.1 + 10.))
}

struct Style {
    paper: (u8, u8, u8),
    ink: (u8, u8, u8),
    opacity: f32,
    position: u32,
    stretch: bool,
    show_expired: bool,
}

impl Style {
    fn of(c: &Config) -> Self {
        Self {
            paper: if c.dword("BreakBackgroundColor") == 0 { (255, 255, 255) } else { (0, 0, 0) },
            ink: Ink::from_stored(c.dword("BreakPenColor")).rgb(),
            opacity: c.dword("BreakOpacity").min(100) as f32 / 100.,
            position: c.dword("BreakTimerPosition"),
            stretch: c.bool("BreakBackgroundStretch"),
            show_expired: c.bool("ShowExpiredTime"),
        }
    }
}

/// The picture behind the time, if the settings ask for one.
fn background(config: &Config, area: RECT) -> Option<Capture> {
    if !config.bool("BreakShowBackgroundFile") {
        return None;
    }
    let taken = if config.bool("BreakShowDesktop") {
        screen::grab(area).map(|mut c| {
            // Blended over black with an alpha of 0x4F.
            for p in &mut c.pixels {
                let faded = |shift: u32| ((*p >> shift & 0xFF) * 0x4F / 255) << shift;
                *p = 0xFF00_0000 | faded(16) | faded(8) | faded(0);
            }
            c
        })
    } else {
        let file = std::fs::read(config.text("BreakBackgroundFile"));
        file.map_err(|e| Error::new(E_FAIL, e.to_string())).and_then(|f| clip::decode(&f)).map(|(pixels, size)| Capture { pixels, size })
    };
    // A picture that cannot be read leaves the plain background.
    taken.inspect_err(|e| log_err("zoomit break background", Err(e.clone()))).ok()
}

fn color((r, g, b): (u8, u8, u8), a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255., g: g as f32 / 255., b: b as f32 / 255., a }
}

fn draw(ctx: &ID2D1DeviceContext, painter: &mut Painter, picture: Option<&Capture>, style: &Style, time: Countdown, size: (f32, f32)) -> Result<()> {
    let (w, h) = size;
    let all = D2D_RECT_F { left: 0., top: 0., right: w, bottom: h };
    let bitmap = picture.map(|p| painter.bitmap(ctx, p)).transpose()?;
    let (text, late) = time.text(style.show_expired);
    let measure = |painter: &mut Painter, text: &str, size: f32| -> Result<(IDWriteTextLayout, (f32, f32))> {
        let layout = painter.layout(text, size)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { layout.GetMetrics(&mut m) }?;
        Ok((layout, (m.widthIncludingTrailingWhitespace, m.height)))
    };
    let (big, big_size) = measure(painter, &text, (h / 5.).floor())?;
    let small = late.map(|t| measure(painter, &t, (h / 8.).floor())).transpose()?;
    let (at, under) = place(style.position, size, big_size, small.as_ref().map_or((0., 0.), |s| s.1));
    unsafe {
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.Clear(Some(&color((0, 0, 0), 0.)));
        // The whole window is as see through as the settings say.
        let params = D2D1_LAYER_PARAMETERS1 { contentBounds: all, maskTransform: Matrix3x2::identity(), opacity: style.opacity, ..Default::default() };
        ctx.PushLayer(&params, None);
        let paper = ctx.CreateSolidColorBrush(&color(style.paper, 1.), None)?;
        ctx.FillRectangle(&all, &paper);
        if let (Some(bitmap), Some(p)) = (&bitmap, picture) {
            let (pw, ph) = (p.size.0 as f32, p.size.1 as f32);
            let to = if style.stretch { all } else {
                let (x, y) = (((w - pw) / 2.).floor(), ((h - ph) / 2.).floor());
                D2D_RECT_F { left: x, top: y, right: x + pw, bottom: y + ph }
            };
            ctx.DrawBitmap(bitmap, Some(&to), 1., D2D1_INTERPOLATION_MODE_LINEAR, None, None);
        }
        let ink = ctx.CreateSolidColorBrush(&color(style.ink, 1.), None)?;
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.DrawTextLayout(Vector2 { x: at.0, y: at.1 }, &big, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE);
        if let Some((small, _)) = &small {
            ctx.DrawTextLayout(Vector2 { x: under.0, y: under.1 }, small, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        ctx.PopLayer();
    }
    Ok(())
}

/// Keeps the display on while it lasts, without touching what Awake asks of the system.
struct DisplayOn(HANDLE);
impl DisplayOn {
    fn new() -> Result<Self> {
        let mut reason = sys::wide("ZoomIt break timer");
        let context = REASON_CONTEXT { Version: 0, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_mut_ptr()) } };
        unsafe {
            let me = Self(PowerCreateRequest(&context)?);
            PowerSetRequest(me.0, PowerRequestDisplayRequired)?;
            Ok(me)
        }
    }
}
impl Drop for DisplayOn {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct BreakTimer {
    pub hwnd: HWND,
    pub area: RECT,
    renderer: Renderer,
    painter: Painter,
    picture: Option<Rc<Capture>>,
    time: Countdown,
    wheel: crate::logic::Notches,
    /// The module's timer for the seconds.
    timer: usize,
    _display: Option<DisplayOn>,
}

impl BreakTimer {
    pub fn new(area: RECT, config: &Config, timer: usize) -> Result<Self> {
        let size = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
        // Taken before the window covers the desktop.
        let picture = background(config, area).map(Rc::new);
        let hwnd = sys::create_panel(WS_EX_NOREDIRECTIONBITMAP, area)?;
        let renderer = Renderer::for_screen(hwnd, size).inspect_err(|_| {
            let _ = unsafe { DestroyWindow(hwnd) };
        })?;
        let display = DisplayOn::new();
        log_err("zoomit display", display.as_ref().map(|_| ()).map_err(Clone::clone));
        let time = Countdown::new(config.dword("BreakTimeout"));
        let mut me = Self { hwnd, area, renderer, painter: Painter::new(None, config.font()), picture, time, wheel: Default::default(), timer, _display: display.ok() };
        me.draw(config)?;
        sys::panel_cursor(hwnd, Some(IDC_ARROW));
        let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
        win::activate(hwnd);
        sys::set_timer(timer, 1000);
        Ok(me)
    }

    pub fn draw(&mut self, config: &Config) -> Result<()> {
        let size = ((self.area.right - self.area.left) as f32, (self.area.bottom - self.area.top) as f32);
        let (painter, picture, time) = (&mut self.painter, self.picture.clone(), self.time);
        let style = Style::of(config);
        self.renderer.paint(|ctx| draw(ctx, painter, picture.as_deref(), &style, time, size))
    }

    /// The seconds timer.
    pub fn tick(&mut self, config: &Config) -> Result<()> {
        if self.time.tick() && config.bool("BreakPlaySoundFile") {
            let file = sys::wide(config.text("BreakSoundFile"));
            let _ = unsafe { PlaySoundW(PCWSTR(file.as_ptr()), None, SND_FILENAME | SND_ASYNC) };
        }
        self.draw(config)
    }

    /// A message of the window. `false` ends the break; `config` gets the changes to save.
    pub fn message(&mut self, config: &mut Config, msg: u32, wp: usize) -> (bool, bool) {
        let before = self.time;
        let mut changed = false;
        match msg {
            WM_CLOSE | WM_RBUTTONDOWN => return (false, false),
            WM_LBUTTONDBLCLK => win::activate(self.hwnd),
            WM_MOUSEWHEEL => {
                let notches = self.wheel.turn((wp >> 16) as i16 as i32);
                self.time.minutes(notches);
            }
            WM_KEYDOWN => match VIRTUAL_KEY(wp as u16) {
                VK_ESCAPE => return (false, false),
                VK_UP => self.time.minutes(1),
                VK_DOWN => self.time.minutes(-1),
                VK_RIGHT => self.time.seconds(10),
                VK_LEFT => self.time.seconds(-10),
                VIRTUAL_KEY(key) => {
                    let key = key as u8;
                    if sys::is_down(VK_CONTROL) {
                        if matches!(key, b'K' | b'W') {
                            config.set_dword("BreakBackgroundColor", (key == b'K') as u32);
                            changed = true;
                        }
                    } else if let Some(ink @ Ink::Solid(_)) = Ink::of_key(key, false) {
                        config.set_dword("BreakPenColor", ink.stored());
                        changed = true;
                    }
                }
            },
            _ => return (true, false),
        }
        if self.time != before {
            // A whole second from now.
            sys::set_timer(self.timer, 1000);
        }
        if self.time != before || changed {
            log_err("zoomit draw", self.draw(config));
        }
        (true, changed)
    }
}

impl Drop for BreakTimer {
    fn drop(&mut self) {
        sys::kill_timer(self.timer);
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_as_zoomit() {
        let mut t = Countdown::new(10);
        assert_eq!(t.text(true), (" 10:00".into(), None));
        assert!(!t.tick());
        assert_eq!(t.text(true).0, " 9:59");
        t.minutes(1);
        assert_eq!(t.0, 600);
        t.minutes(-1);
        assert_eq!(t.0, 540);
        t.0 = 570;
        t.minutes(-1);
        assert_eq!(t.0, 480);
        t.seconds(10);
        assert_eq!(t.0, 490);
        t.0 = 495;
        t.seconds(-10);
        assert_eq!(t.0, 480);
        t.0 = 1;
        assert!(t.tick());
        assert_eq!(t.text(true), ("0:00".into(), None));
        assert!(!t.tick());
        t.0 = -65;
        assert_eq!(t.text(true).1.as_deref(), Some("(- 1:05)"));
        assert_eq!(t.text(false).1, None);
        t.seconds(-10);
        t.minutes(-1);
        assert_eq!(t.0, 0);
        t.minutes(2);
        assert_eq!(t.0, 120);
    }

    #[test]
    fn places_the_time() {
        let at = |position| place(position, (1000., 800.), (200., 100.), (80., 40.));
        assert_eq!(at(0).0, (50., 50.));
        assert_eq!(at(4), ((400., 350.), (460., 460.)));
        assert_eq!(at(8).0, (750., 610.));
        assert_eq!(at(99), at(8));
    }

    /// With TOYSRUST_PICTURES set to a folder, it leaves the picture there to look at it.
    #[test]
    fn draws_the_time_over_a_picture() {
        let (w, h) = (640u32, 360u32);
        let picture = Capture { pixels: vec![0xFF30_6090; (w / 2 * h / 2) as usize], size: (w / 2, h / 2) };
        let style = Style { paper: (255, 255, 255), ink: (255, 0, 0), opacity: 0.5, position: 4, stretch: false, show_expired: true };
        let mut painter = Painter::new(None, ("Segoe UI".into(), 400, false));
        let mut renderer = Renderer::offscreen((w, h)).unwrap();
        renderer.paint(|ctx| draw(ctx, &mut painter, Some(&picture), &style, Countdown(-75), (w as f32, h as f32))).unwrap();
        let rgba = renderer.pixels().unwrap();
        let at = |x: u32, y: u32| <[u8; 4]>::try_from(&rgba[((y * w + x) * 4) as usize..][..4]).unwrap();
        // Half see through white outside the picture, the picture in the middle.
        assert!(at(5, 5)[3].abs_diff(128) <= 1 && at(5, 5)[0].abs_diff(128) <= 1);
        assert!(at(170, 100)[2].abs_diff(0x48) <= 1);
        if let Some(folder) = std::env::var_os("TOYSRUST_PICTURES") {
            let pixels = rgba.as_chunks::<4>().0.iter().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
            clip::encode(&(pixels, (w, h)), &std::path::Path::new(&folder).join("zoomit-break.png"), None).unwrap();
        }
    }
}
