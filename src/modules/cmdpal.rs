//! Command Palette in the resident process: its shortcuts and PowerToys' events show the palette,
//! which runs on its own.
use super::{Cx, Module};
use crate::{cmdpal::{dock, settings::{self, Config}, window}, settings::{Hotkey, Props}, sys::Event};
use windows::Win32::UI::Shell::*;

/// PowerToys' two events come first, then the shortcut, then those of single commands.
const SHORTCUT: u8 = 2;

pub struct CmdPal {
    cx: Cx,
    cfg: Config,
    /// The settings the dock was started with, if it was.
    dock: Option<settings::Dock>,
}

impl CmdPal {
    pub fn new(cx: Cx) -> Self {
        Self { cx, cfg: Config::default(), dock: None }
    }
}

/// A game or a presentation has the screen.
fn full_screen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE || s == QUNS_BUSY)
}

impl Module for CmdPal {
    /// Its options are in Command Palette's own file; PowerToys' only says that they changed.
    fn configure(&mut self, _: &Props) {
        self.cfg = Config::load(&settings::folder(&self.cx.store.root, self.cx.private));
        // Started again when its settings change.
        let dock = self.cfg.enable_dock.then(|| self.cfg.dock.clone());
        if dock != self.dock {
            dock::close(self.cx.private);
            if dock.is_some() {
                dock::start(&self.cx.store.root, self.cx.private);
            }
            self.dock = dock;
        }
    }

    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        let own = self.cfg.hotkey.map(|h| (SHORTCUT, h, false));
        let commands = self.cfg.command_hotkeys.iter().take(200).enumerate().map(|(i, h)| (SHORTCUT + 1 + i as u8, h.0, false));
        own.into_iter().chain(commands).collect()
    }

    fn event(&mut self, ev: &Event) {
        let Event::Hotkey { id, .. } = *ev else { return };
        match id {
            0 => window::toggle(&self.cx.store.root, self.cx.private),
            1 => window::close(self.cx.private),
            _ if self.cfg.ignore_full_screen && full_screen() => {}
            SHORTCUT => window::toggle(&self.cx.store.root, self.cx.private),
            n => {
                if let Some((_, command)) = self.cfg.command_hotkeys.get((n - SHORTCUT - 1) as usize) {
                    window::command(&self.cx.store.root, self.cx.private, command);
                }
            }
        }
    }
}

/// Turning it off ends the palette.
impl Drop for CmdPal {
    fn drop(&mut self) {
        window::close(self.cx.private);
        dock::close(self.cx.private);
    }
}
