//! Power Display in the resident process: the shortcut and PowerToys' events tell the flyout's
//! process (`crate::power_display::process`), which runs while the module is on.
use super::{Cx, Module};
use crate::{power_display::{data, process}, settings::{Hotkey, Props}, sys::Event};

/// PowerToys' events; their place is the id they arrive with.
pub const SIGNALS: &[&str] = &[
    "PowerToysPowerDisplay-ToggleEvent-5f1a9c3e-7d2b-4e8f-9a6c-3b5d7e9f1a2c",
    "PowerToysLightSwitch-LightThemeEvent-50077121-2ffc-4841-9c86-ab1bd3f9baca",
    "PowerToysLightSwitch-DarkThemeEvent-b3a835c0-eaa2-49b0-b8eb-f793e3df3368",
    "PowerToysPowerDisplay-SettingsUpdatedEvent-2e4d6f8a-1c3b-5e7f-9a1d-4c6e8f0b2d3e",
    "PowerToysPowerDisplay-RescanMonitorsEvent-7f3e8c5a-1d4b-4a9e-bc6f-5d8a2b9e3c4f",
];
const SHORTCUT: u8 = 5;

pub struct PowerDisplay {
    cx: Cx,
    hotkey: Hotkey,
    started: bool,
}

impl PowerDisplay {
    pub fn new(cx: Cx) -> Self {
        Self { cx, hotkey: data::DEFAULT_HOTKEY, started: false }
    }
    fn toggle(&self) {
        if !process::send(self.cx.private, "toggle") {
            process::spawn(&self.cx.store.root, self.cx.private, true);
        }
    }
}

impl Module for PowerDisplay {
    fn configure(&mut self, p: &Props) {
        self.hotkey = p.hotkey("activation_shortcut", data::DEFAULT_HOTKEY);
        if std::mem::replace(&mut self.started, true) {
            process::send(self.cx.private, "settings");
        } else {
            process::spawn(&self.cx.store.root, self.cx.private, false);
        }
    }

    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        vec![(SHORTCUT, self.hotkey, false)]
    }

    fn event(&mut self, ev: &Event) {
        let message = match ev {
            Event::Hotkey { id: SHORTCUT | 0, .. } => return self.toggle(),
            Event::Hotkey { id: 1, .. } => "light",
            Event::Hotkey { id: 2, .. } => "dark",
            Event::Hotkey { id: 3, .. } => "settings",
            // A monitor was plugged in or out, or the machine woke up.
            Event::Hotkey { id: 4, .. } | Event::DisplayChange | Event::PowerResume => "rescan",
            _ => return,
        };
        process::send(self.cx.private, message);
    }
}

impl Drop for PowerDisplay {
    fn drop(&mut self) {
        process::send(self.cx.private, "exit");
    }
}
