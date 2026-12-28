//! Command Palette's dock: a bar along an edge of the screen, which Windows keeps other windows off,
//! with the bands of `DockSettings`. A process of its own that ends when the dock is turned off.
use super::{os, pages::{Art, Ctx, Item, Page, Sys}, settings::{self, Band, Config}, window::{self, spawn}, DOCK_FLAG};
use crate::{
    app::{log_err, tr},
    run::{self, Icon, plugins::Host},
    sys,
    ui::{gfx::*, theme::{Mode, Theme}, window as frame, *},
    workspaces::desktop,
};
use serde_json::Value;
use std::{path::{Path, PathBuf}, rc::Rc};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        NetworkManagement::IpHelper::*,
        System::{SystemInformation::*, Threading::GetSystemTimes},
        UI::{HiDpi::GetDpiForWindow, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Thickness in device-independent pixels, for a horizontal and a vertical dock.
const HIGH: f32 = 40.;
const WIDE: f32 = 120.;
const APPBAR_MESSAGE: u32 = WM_APP + 40;

fn class(private: bool) -> PCWSTR {
    if private { w!("ToysRust.CmdPalDock-private") } else { w!("ToysRust.CmdPalDock") }
}

pub fn start(root: &Path, private: bool) {
    spawn(&[DOCK_FLAG], root, private);
}

pub fn close(private: bool) {
    if let Ok(w) = unsafe { FindWindowW(class(private), None) } {
        let _ = unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Tile {
    /// Opens the palette.
    Home,
    Clock,
    /// Processor and memory in use.
    Performance,
    Network,
    /// A top-level command: (id, title, picture).
    Command(String, String, Art),
}

/// The tiles of one part of the dock. Bands of things we do not have are left out.
pub fn tiles(bands: &[Band], commands: &[Item]) -> Vec<Tile> {
    bands
        .iter()
        .filter_map(|(_, id)| match id.as_str() {
            "com.microsoft.cmdpal.home" => Some(Tile::Home),
            "com.microsoft.cmdpal.timedate.dockBand" => Some(Tile::Clock),
            "com.microsoft.cmdpal.performanceWidget" => Some(Tile::Performance),
            "com.microsoft.cmdpal.performanceWidget.networkSpeed" => Some(Tile::Network),
            id => commands.iter().find(|c| c.id == id).map(|c| Tile::Command(c.id.clone(), c.title.clone(), c.art.clone())),
        })
        .collect()
}

#[derive(Default)]
struct Readings {
    /// Idle and total processor time.
    times: (u64, u64),
    cpu: u32,
    memory: u32,
    /// Bytes received and sent, and when.
    bytes: (u64, u64, f64),
    down: u64,
    up: u64,
}

fn number(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

impl Readings {
    fn take(&mut self, now: f64) {
        let (mut idle, mut kernel, mut user) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            // The kernel's time includes the idle one.
            let (idle, total) = (number(idle), number(kernel) + number(user));
            let (was_idle, was_total) = self.times;
            if total > was_total {
                self.cpu = 100 - ((idle - was_idle) * 100 / (total - was_total)).min(100) as u32;
            }
            self.times = (idle, total);
        }
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
            self.memory = memory.dwMemoryLoad;
        }
        let mut table = std::ptr::null_mut();
        if unsafe { GetIfTable2(&mut table) }.is_ok() {
            let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
            // Only real adapters that are up: filters and tunnels would count the same bytes again.
            let (received, sent) = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus.0 == 1).fold((0u64, 0u64), |(a, b), r| (a + r.InOctets, b + r.OutOctets));
            unsafe { FreeMibTable(table.cast()) };
            let (was_received, was_sent, when) = self.bytes;
            let seconds = ((now - when) / 1000.).max(0.5);
            if when > 0. {
                self.down = (received.saturating_sub(was_received) as f64 / seconds) as u64;
                self.up = (sent.saturating_sub(was_sent) as f64 / seconds) as u64;
            }
            self.bytes = (received, sent, now);
        }
    }
}

struct DockView {
    root: PathBuf,
    private: bool,
    cfg: Config,
    host: Rc<os::Windows>,
    start: Vec<Tile>,
    center: Vec<Tile>,
    end: Vec<Tile>,
    readings: Readings,
    next: f64,
    placed: bool,
}

impl DockView {
    fn new(root: PathBuf, private: bool) -> Self {
        let system = Rc::new(run::os::System { root: root.clone(), apps: Default::default(), later: Default::default() });
        let host = Rc::new(os::Windows::new(system));
        let dir = settings::folder(&root, private);
        let cfg = Config::load(&dir);
        let ctx = Ctx { sys: &*host as &dyn Sys, cfg: &cfg, state: &Value::Null, dir: &dir, root: root.clone(), extra: &[] };
        let mut commands = ctx.top_level();
        commands.extend(ctx.items(Page::System, "", 0));
        let [start, center, end] = [&cfg.dock.start, &cfg.dock.center, &cfg.dock.end].map(|b| tiles(b, &commands));
        Self { root, private, cfg, host, start, center, end, readings: Default::default(), next: 0., placed: false }
    }

    fn vertical(&self) -> bool {
        matches!(self.cfg.dock.side, 0 | 2)
    }

    /// The lines a tile shows.
    fn text(&self, tile: &Tile) -> Vec<String> {
        let r = &self.readings;
        match tile {
            Tile::Home => vec![],
            Tile::Clock => {
                let now = self.host.now();
                vec![self.host.time_text(&now, false), self.host.date_text(&now, false)]
            }
            Tile::Performance => vec![format!("CPU {}%", r.cpu), format!("RAM {}%", r.memory)],
            Tile::Network => vec![format!("\u{2193} {}/s", crate::peek::kind::size_text(r.down)), format!("\u{2191} {}/s", crate::peek::kind::size_text(r.up))],
            Tile::Command(_, title, _) => {
                if self.cfg.dock.labels { vec![title.clone()] } else { vec![] }
            }
        }
    }

    /// The tile's room along the dock.
    fn length(&self, ui: &mut Ui, tile: &Tile) -> f32 {
        if self.vertical() {
            return HIGH;
        }
        let text = self.text(tile).iter().map(|l| ui.measure(l, CAPTION).min(180.)).fold(0., f32::max);
        let art = if matches!(tile, Tile::Home | Tile::Command(..)) { 24. } else { 0. };
        if text > 0. { art + text + 20. } else { 36. }
    }

    fn tile(&mut self, ui: &mut Ui, id: Id, tile: &Tile, r: Rect) {
        let lines = self.text(tile);
        let name = match tile {
            Tile::Home => "Command Palette".to_string(),
            Tile::Command(_, title, _) => title.clone(),
            _ => lines.join(", "),
        };
        let st = ui.node(id, r, Role::Button, &name, true, 0);
        if st.hover {
            ui.fill(r, 4., ui.th.hover);
        }
        ui.tip(id, &name);
        let mut x = r.x + 10.;
        let glyph = match tile {
            Tile::Home => Some('\u{E721}'),
            Tile::Command(_, _, Art::Glyph(g)) => Some(*g),
            _ => None,
        };
        // Alone, a picture goes in the middle.
        let centre = |x: f32| if lines.is_empty() { r.x + r.w / 2. } else { x + 8. };
        if let Some(glyph) = glyph {
            ui.icon(glyph, 16., centre(x), r.cy(), ui.th.ink);
            x += 24.;
        } else if let Tile::Command(_, _, Art::Image(icon)) = tile {
            let image = match icon {
                Icon::Picture(name) => run::window::picture(name, ui.th.dark),
                Icon::Shell(path) => desktop::icon(path, "", (16. * ui.scale) as i32),
            };
            if let Some(image) = image {
                ui.image(rect(centre(x) - 8., r.cy() - 8., 16., 16.), &image);
            }
            x += 24.;
        }
        let step = 15.;
        let top = r.cy() - step * (lines.len().saturating_sub(1)) as f32 / 2.;
        for (n, line) in lines.iter().enumerate() {
            ui.say(line, CAPTION, x, top + n as f32 * step, r.right() - x - 4., if n == 0 { ui.th.ink } else { ui.th.ink2 });
        }
        if ui.clicked(id) {
            self.act(tile);
        }
    }

    fn act(&self, tile: &Tile) {
        match tile {
            Tile::Home => window::toggle(&self.root, self.private),
            Tile::Clock => window::command(&self.root, self.private, "com.microsoft.cmdpal.timedate"),
            Tile::Command(id, ..) => window::command(&self.root, self.private, id),
            Tile::Performance | Tile::Network => log_err("open Task Manager", std::process::Command::new("taskmgr").spawn().map(drop)),
        }
    }
}

/// Makes the window a bar of the screen's edge and asks Windows to keep others off it.
fn dock(hwnd: HWND, side: i64, on_top: bool) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: APPBAR_MESSAGE, ..Default::default() };
        SHAppBarMessage(ABM_NEW, &mut data);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
        data.rc = mi.rcMonitor;
        data.uEdge = [ABE_LEFT, ABE_TOP, ABE_RIGHT, ABE_BOTTOM][side as usize];
        let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
        let thick = (if matches!(side, 0 | 2) { WIDE } else { HIGH } * scale) as i32;
        let clip = |data: &mut APPBARDATA| match side {
            0 => data.rc.right = data.rc.left + thick,
            1 => data.rc.bottom = data.rc.top + thick,
            2 => data.rc.left = data.rc.right - thick,
            _ => data.rc.top = data.rc.bottom - thick,
        };
        clip(&mut data);
        // Windows moves it off the taskbar and other bars; then it takes its thickness again.
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
        clip(&mut data);
        SHAppBarMessage(ABM_SETPOS, &mut data);
        let r = data.rc;
        let above = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(hwnd, Some(above), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
    }
}

fn undock(hwnd: HWND) {
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) };
}

impl View for DockView {
    fn view(&mut self, ui: &mut Ui) {
        if !self.placed {
            self.placed = true;
            let (side, top) = (self.cfg.dock.side, self.cfg.dock.always_on_top);
            ui.after.push(Box::new(move || dock(sys::host(), side, top)));
        }
        if ui.now >= self.next {
            self.readings.take(ui.now);
            self.next = ui.now + 1000.;
        }
        ui.wake_at(self.next);
        let (w, h) = ui.size;
        ui.fill(rect(0., 0., w, h), 0., ui.th.card);
        let vertical = self.vertical();
        let parts = [self.start.clone(), self.center.clone(), self.end.clone()];
        let lengths: Vec<Vec<f32>> = parts.iter().map(|p| p.iter().map(|t| self.length(ui, t)).collect()).collect();
        let along = if vertical { h } else { w };
        for (part, tiles) in parts.iter().enumerate() {
            let total: f32 = lengths[part].iter().map(|l| l + 4.).sum();
            let mut at = match part {
                0 => 4.,
                1 => (along - total) / 2.,
                _ => along - total,
            };
            for (n, tile) in tiles.iter().enumerate() {
                let l = lengths[part][n];
                let r = if vertical { rect(4., at, w - 8., l) } else { rect(at, 4., l, h - 8.) };
                self.tile(ui, id_of(1, (part, n)), tile, r);
                at += l + 4.;
            }
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        if let Notice::Closing = n {
            undock(sys::host());
            ui.close = true;
        }
    }
}

/// The dock's process. Private mode shows no dock: it would move the windows of the real desktop.
pub fn run(root: PathBuf, private: bool, icon: HICON) -> Result<()> {
    if private {
        return Ok(());
    }
    // One just told to close may still be there; its own process can wait for it.
    for _ in 0..50 {
        if unsafe { FindWindowW(class(private), None) }.is_err() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if unsafe { FindWindowW(class(private), None) }.is_ok() {
        return Ok(());
    }
    let size = (640., HIGH);
    let options = frame::Options { class: class(private), title: tr("Command Palette dock", "Dock de Command Palette").into(), size, min: (0., 0.), icon, flyout: None, hidden: true, signal: None, on_signal: |_| {} };
    frame::run(options, Theme::load(Mode::System), Box::new(DockView::new(root, private)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_pins_the_bands_as_command_palette_does() {
        let cfg = Config::read(&Value::Null);
        assert!(!cfg.enable_dock);
        assert_eq!(tiles(&cfg.dock.start, &[]), [Tile::Home]);
        assert_eq!(tiles(&cfg.dock.end, &[]), [Tile::Performance, Tile::Network, Tile::Clock]);
        let mut doc = serde_json::json!({"EnableDock": true, "DockSettings": {"Side": "Bottom"}});
        settings::pin_to_dock(&mut doc, "Bookmarks", "b1", true);
        let cfg = Config::read(&doc);
        assert_eq!((cfg.enable_dock, cfg.dock.side, cfg.dock.start.len()), (true, 3, 2));
        assert!(cfg.dock.has("b1") && cfg.dock.has("com.microsoft.cmdpal.timedate.dockBand"));
        settings::pin_to_dock(&mut doc, "Bookmarks", "b1", false);
        assert!(!Config::read(&doc).dock.has("b1"));
    }
}
