//! PowerToys Run in the resident process: the shortcut and PowerToys' events show the launcher,
//! which runs on its own.
use super::{Cx, Module, keys};
use crate::{run::window, settings::{Hotkey, Props}, sys::Event};
use windows::Win32::UI::Shell::*;

pub struct Run {
    cx: Cx,
    hotkey: Hotkey,
    ignore_full_screen: bool,
    win_r: bool,
}

const DEFAULT: Hotkey = keys(false, false, false, true, 0x20);
/// Taken from Windows' Run by "Override Win+R shortcut".
const WIN_R: Hotkey = keys(true, false, false, false, 0x52);

impl Run {
    pub fn new(cx: Cx) -> Self {
        Self { cx, hotkey: DEFAULT, ignore_full_screen: false, win_r: false }
    }
}

/// A game or a presentation has the screen.
fn full_screen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE || s == QUNS_BUSY)
}

impl Module for Run {
    fn configure(&mut self, p: &Props) {
        self.hotkey = p.hotkey("open_powerlauncher", DEFAULT);
        self.ignore_full_screen = p.bool("ignore_hotkeys_in_fullscreen", false);
        self.win_r = p.bool("override_win_r_key", false);
    }

    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        // PowerToys' two events come first; 2 is the shortcut.
        let mut keys = vec![(2, self.hotkey, false)];
        keys.extend(self.win_r.then_some((3, WIN_R, false)));
        keys
    }

    fn event(&mut self, ev: &Event) {
        let Event::Hotkey { id, .. } = *ev else { return };
        if id >= 2 && self.ignore_full_screen && full_screen() {
            return;
        }
        window::toggle(&self.cx.store.root, self.cx.private);
    }
}

/// Turning it off ends the launcher.
impl Drop for Run {
    fn drop(&mut self) {
        window::close(self.cx.private);
    }
}
