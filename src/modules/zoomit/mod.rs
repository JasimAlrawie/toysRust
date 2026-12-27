//! ZoomIt: zooms and draws on the screen for presentations, with a break timer, live zoom and snips. Its
//! settings are in the registry, shared with ZoomIt and PowerToys (`config`).
use super::*;
use crate::{app::{self, log_err}, sys::{self, Event}};
use break_timer::BreakTimer;
use config::Config;
use draw::Ink;
use screen::Screen;
use session::{Action, Options, Purpose, Session, Start};
use std::rc::Rc;
use windows::{
    Win32::{Foundation::*, System::Threading::CreateEventW},
    core::*,
};

mod break_timer;
pub mod config;
mod draw;
mod export;
mod paint;
mod screen;
mod session;
mod zoom;

pub const KEY: &str = "ZoomIt";

/// Hotkeys, in the order of PowerToys' events in `signals`; the last two have none.
const ZOOM: u8 = 0;
const DRAW: u8 = 1;
const BREAK: u8 = 2;
const LIVE: u8 = 3;
const SNIP: u8 = 4;
const SNIP_TEXT: u8 = 5;
const SNIP_SAVE: u8 = 6;
const LIVE_DRAW: u8 = 7;

pub const SIGNALS: &[&str] = &[
    "PowerToysZoomIt-ZoomEvent-1e4190d7-94bc-4ad5-adc0-9a8fd07cb393",
    "PowerToysZoomIt-DrawEvent-56338997-404d-4549-bd9a-d132b6766975",
    "PowerToysZoomIt-BreakEvent-17f2e63c-4c56-41dd-90a0-2d12f9f50c6b",
    "PowerToysZoomIt-LiveZoomEvent-390bf0c7-616f-47dc-bafe-a2d228add20d",
    "PowerToysZoomIt-SnipEvent-2fd9c211-436d-4f17-a902-2528aaae3e30",
    "PowerToysZoomIt-SnipOcrEvent-a7c3b1d2-9e4f-4a6b-8d5c-1f2e3a4b5c6d",
];

/// Timers of the module.
const FRAME: usize = 0;
const REFRESH: usize = 1;
const SECOND: usize = 2;

/// The event PowerToys' settings, or ours, set after changing the registry.
struct Refresh(HANDLE);
impl Refresh {
    fn new(private: bool, timer: usize) -> Result<Self> {
        let h = unsafe { CreateEventW(None, false, false, PCWSTR(refresh_name(private).as_ptr())) }?;
        sys::watch_handle(h, timer);
        Ok(Self(h))
    }
}
impl Drop for Refresh {
    fn drop(&mut self) {
        sys::unwatch_handle(self.0);
        let _ = unsafe { CloseHandle(self.0) };
    }
}
fn refresh_name(private: bool) -> Vec<u16> {
    sys::wide(&format!("Local\\{}{}", config::REFRESH_EVENT, if private { "-private" } else { "" }))
}

/// Tells a running ZoomIt, ToysRust's or PowerToys', that the settings changed.
pub fn settings_changed(private: bool) {
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    unsafe {
        if let Ok(h) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(refresh_name(private).as_ptr())) {
            log_err("zoomit refresh", SetEvent(h));
            let _ = CloseHandle(h);
        }
    }
}

pub struct ZoomIt {
    cx: Cx,
    /// Registry key of the settings.
    key: String,
    config: Config,
    screen: Option<Screen>,
    pause: Option<BreakTimer>,
    _refresh: Option<Refresh>,
}

impl ZoomIt {
    pub fn new(cx: Cx) -> Self {
        let key = config::key_path(cx.private, &cx.store.root);
        let refresh = Refresh::new(cx.private, cx.timer(REFRESH));
        log_err("zoomit", refresh.as_ref().map(|_| ()).map_err(Clone::clone));
        Self { config: Config::load(&key), key, screen: None, pause: None, _refresh: refresh.ok(), cx }
    }

    fn options(&self, live: bool) -> Options {
        let c = &self.config;
        let ink = Ink::from_stored(c.dword("PenColor"));
        Options {
            animate: c.bool("AnimnateZoom") && crate::comp::animations(),
            smooth: c.bool("SmoothImage"),
            snap: c.bool("SnapToGrid"),
            // Without a capture there is nothing to blur or to highlight.
            ink: if live && !matches!(ink, Ink::Solid(_)) { Ink::Solid(0x0000_00FF) } else { ink },
            width: c.dword("PenWidth").clamp(draw::MIN_WIDTH, draw::MAX_WIDTH),
            font_scale: c.dword("FontScale") as i32,
            live,
        }
    }

    /// Takes over the monitor under the pointer.
    fn open(&mut self, start: Start, live: bool) {
        let pt = sys::cursor();
        let area = sys::monitor_rect(pt);
        let size = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
        let open = || -> Result<Screen> {
            let capture = if live { None } else { Some(Rc::new(screen::grab(area)?)) };
            let cursor = ((pt.x - area.left) as f32, (pt.y - area.top) as f32);
            let session = Session::new(size, cursor, self.options(live), start, sys::now());
            Screen::new(area, capture, self.config.font(), session, self.cx.index, self.cx.timer(FRAME))
        };
        match open() {
            Ok(screen) => {
                self.screen = Some(screen);
                self.act();
            }
            Err(e) => log_err("zoomit", Err(e)),
        }
    }

    fn take_a_break(&mut self) {
        // The old one goes first, so the new one does not take a picture of it.
        let area = self.pause.take().map(|p| p.area);
        let area = area.unwrap_or_else(|| sys::monitor_rect(sys::cursor()));
        match BreakTimer::new(area, &self.config, self.cx.timer(SECOND)) {
            Ok(timer) => self.pause = Some(timer),
            Err(e) => log_err("zoomit break", Err(e)),
        }
    }

    /// Does what the session asks for.
    fn act(&mut self) {
        let Some(screen) = &mut self.screen else { return };
        for action in screen.actions() {
            match action {
                Action::Close => {
                    self.screen = None;
                    return;
                }
                Action::PassThrough => screen.pass_through(true),
                Action::Pen => {
                    self.config.set_dword("PenColor", screen.session.options.ink.stored());
                    self.config.set_dword("PenWidth", screen.session.options.width);
                    self.config.set_dword("FontScale", screen.session.options.font_scale as u32);
                    log_err("zoomit settings", self.config.save(&self.key));
                }
                Action::Take(purpose, region) => take(screen, &self.config, &self.key, purpose, region),
                // The screen has done these.
                Action::Clip(_) | Action::Warp(_) => {}
            }
        }
    }

    fn hotkey(&mut self, id: u8) {
        let now = sys::now();
        if self.screen.is_none() {
            match id {
                // Again, it starts over with the settings as they are now.
                BREAK => return self.take_a_break(),
                ZOOM if self.pause.is_some() => return self.pause = None,
                _ if self.pause.is_some() => return,
                _ => {}
            }
        }
        match (&mut self.screen, id) {
            // Live draw again after using the programs below.
            (Some(s), LIVE_DRAW) if s.passing => s.pass_through(false),
            (Some(s), ZOOM | DRAW | LIVE_DRAW) if s.session.options.live => s.session.close(now),
            (Some(s), ZOOM) => s.session.close(now),
            (Some(s), SNIP) => s.session.select(Purpose::Copy),
            (Some(s), SNIP_SAVE) => s.session.select(Purpose::Save),
            (Some(s), SNIP_TEXT) => s.session.select(Purpose::Text),
            (Some(_), _) => return,
            (None, ZOOM) => {
                let level = zoom::LEVELS[(self.config.dword("ZoominSliderLevel") as usize).min(zoom::LEVELS.len() - 1)];
                return self.open(Start::Zoom(level), false);
            }
            (None, DRAW) => return self.open(Start::Draw, false),
            (None, LIVE_DRAW) => return self.open(Start::Draw, true),
            (None, SNIP) => return self.open(Start::Snip(Purpose::Copy), false),
            (None, SNIP_SAVE) => return self.open(Start::Snip(Purpose::Save), false),
            (None, SNIP_TEXT) => return self.open(Start::Snip(Purpose::Text), false),
            (None, _) => return,
        }
        if let Some(s) = &mut self.screen {
            s.later();
        }
        self.act();
    }
}

fn take(screen: &Screen, config: &Config, key: &str, purpose: Purpose, region: Option<session::Region>) {
    let picture = |actual| export::render(&screen.session, screen.capture(), config.font(), region, actual);
    let copy = |p: &export::Picture| {
        if !export::copy(sys::host(), p) {
            log_err("zoomit", Err("the clipboard is in use by another program"));
        }
    };
    let taken = (|| -> Result<()> {
        let zoomed = picture(false)?;
        match purpose {
            Purpose::Copy => copy(&zoomed),
            Purpose::Text => export::copy_text(zoomed),
            Purpose::Save => {
                if config.bool("SnipCopyToClipboard") {
                    copy(&zoomed);
                }
                // The dialog has to come above our window while it is up, and the pointer has to reach it.
                screen::release_pointer();
                let hwnd = screen.hwnd.0 as isize;
                let place = |order: HWND, hwnd: isize| {
                    use windows::Win32::UI::WindowsAndMessaging::*;
                    let _ = unsafe { SetWindowPos(HWND(hwnd as _), Some(order), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
                };
                use windows::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST};
                place(HWND_NOTOPMOST, hwnd);
                export::save(zoomed, picture(true)?, key.to_string(), move || place(HWND_TOPMOST, hwnd));
            }
        }
        Ok(())
    })();
    log_err("zoomit picture", taken);
}

impl Module for ZoomIt {
    fn configure(&mut self, _: &Props) {
        self.config = Config::load(&self.key);
    }

    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        let key = |name| self.config.hotkey(name);
        let live = key("LiveZoomToggleKey");
        vec![
            (ZOOM, key("ToggleKey"), false),
            (DRAW, key("DrawToggleKey"), false),
            (BREAK, key("BreakTimerKey"), false),
            (LIVE, live, false),
            (SNIP, key("SnipToggleKey"), false),
            (SNIP_TEXT, key("SnipOcrToggleKey"), false),
            (SNIP_SAVE, key("SnipSaveToggleKey"), false),
            // Live draw is the live zoom shortcut with Shift the other way.
            (LIVE_DRAW, Hotkey { shift: !live.shift, ..live }, false),
        ]
    }

    fn event(&mut self, ev: &Event) {
        match *ev {
            Event::Hotkey { module, id } if module == self.cx.index => self.hotkey(id),
            Event::Panel { hwnd, msg, wp, .. } if self.pause.as_ref().is_some_and(|p| p.hwnd == hwnd) => {
                let Some(timer) = &mut self.pause else { return };
                let (on, changed) = timer.message(&mut self.config, msg, wp);
                if changed {
                    log_err("zoomit settings", self.config.save(&self.key));
                }
                if !on {
                    self.pause = None;
                }
            }
            Event::Timer(id) if id == self.cx.timer(SECOND) => {
                if let Some(timer) = &mut self.pause {
                    let drawn = timer.tick(&self.config);
                    if drawn.is_err() {
                        self.pause = None;
                    }
                    log_err("zoomit draw", drawn);
                }
            }
            Event::Panel { hwnd, msg, wp, lp } => {
                if let Some(screen) = self.screen.as_mut().filter(|s| s.hwnd == hwnd) {
                    screen.message(msg, wp, lp);
                    self.act();
                }
            }
            Event::Timer(id) if id == self.cx.timer(FRAME) => {
                if let Some(screen) = &mut self.screen {
                    let drawn = screen.frame();
                    if drawn.is_err() {
                        // A lost graphics device: there is nothing to keep showing.
                        self.screen = None;
                    }
                    log_err("zoomit draw", drawn);
                    self.act();
                }
            }
            Event::Timer(id) if id == self.cx.timer(REFRESH) => {
                self.config = Config::load(&self.key);
                app::reload_soon();
            }
            Event::DisplayChange => (self.screen, self.pause) = (None, None),
            // The break goes on behind the lock screen.
            Event::SessionLock(true) => self.screen = None,
            _ => {}
        }
    }
}
