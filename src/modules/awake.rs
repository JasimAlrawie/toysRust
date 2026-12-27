use super::*;
use crate::{logic, sys};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::Power::*;

const PASSIVE: i32 = 0;
const INDEFINITE: i32 = 1;
const TIMED: i32 = 2;
const EXPIRABLE: i32 = 3;

pub struct Awake {
    cx: Cx,
    mode: i32,
    display: bool,
    display_off_when_locked: bool,
    locked: bool,
    /// Unix time at which a timed or expirable session ends.
    until: i64,
    /// Settings that started the current session, to ignore unrelated file changes.
    applied: Option<(i32, bool, i64)>,
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Awake {
    pub fn new(cx: Cx) -> Self {
        Self { cx, mode: PASSIVE, display: false, display_off_when_locked: true, locked: false, until: 0, applied: None }
    }
    fn apply(&self) {
        let mut state = ES_CONTINUOUS;
        if self.mode != PASSIVE {
            state |= ES_SYSTEM_REQUIRED;
            if self.display && !(self.locked && self.display_off_when_locked) {
                state |= ES_DISPLAY_REQUIRED;
            }
        }
        unsafe { SetThreadExecutionState(state) };
    }
    fn arm(&self) {
        let left = self.until - unix_now();
        // Long waits are split: SetTimer takes 32-bit milliseconds and does not count sleep time.
        sys::set_timer(self.cx.timer(0), (left.clamp(0, 60) * 1000).max(10) as u32);
    }
    fn finish(&mut self) {
        self.mode = PASSIVE;
        self.apply();
        sys::kill_timer(self.cx.timer(0));
        self.save("mode", json!(PASSIVE));
    }
    fn save(&self, key: &str, v: serde_json::Value) {
        let path = self.cx.store.module_path("Awake");
        crate::app::log_err("save Awake settings", Store::update(&path, |s| s["properties"][key] = v));
    }
}

impl Module for Awake {
    fn configure(&mut self, p: &Props) {
        self.display_off_when_locked = p.bool("allowDisplayOffWhileLocked", true);
        let (mode, display) = (p.int("mode", PASSIVE, 0..=3), p.bool("keepDisplayOn", false));
        let span = match mode {
            TIMED => p.int("intervalHours", 0, 0..=100_000) as i64 * 3600 + p.int("intervalMinutes", 1, 0..=100_000) as i64 * 60,
            EXPIRABLE => p.str("expirationDateTime").and_then(logic::parse_iso).unwrap_or(0),
            _ => 0,
        };
        if self.applied.replace((mode, display, span)) == Some((mode, display, span)) && mode == self.mode {
            return self.apply();
        }
        (self.mode, self.display) = (mode, display);
        sys::kill_timer(self.cx.timer(0));
        match mode {
            TIMED => self.until = unix_now() + span,
            EXPIRABLE if span <= unix_now() => {
                // Same as PowerToys: a date in the past becomes "five minutes from now".
                self.until = unix_now() + 300;
                self.applied = Some((mode, display, self.until));
                self.save("expirationDateTime", json!(logic::format_iso(self.until)));
            }
            EXPIRABLE => self.until = span,
            _ => {}
        }
        if matches!(mode, TIMED | EXPIRABLE) {
            self.arm();
        }
        self.apply();
    }
    fn event(&mut self, ev: &Event) {
        match *ev {
            Event::Timer(t) if t == self.cx.timer(0) => {
                if unix_now() >= self.until { self.finish() } else { self.arm() }
            }
            Event::SessionLock(locked) => {
                self.locked = locked;
                self.apply();
            }
            Event::PowerResume if self.mode != PASSIVE => {
                if matches!(self.mode, TIMED | EXPIRABLE) {
                    self.arm();
                }
                self.apply();
            }
            _ => {}
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        sys::kill_timer(self.cx.timer(0));
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// Tray menu entry: writes the settings file, which then takes effect like any other change.
pub fn set_mode(store: &Store, mode: i32, minutes: i32) -> std::io::Result<()> {
    Store::update(&store.module_path("Awake"), |s| {
        s["properties"]["mode"] = json!(mode);
        if mode == TIMED {
            s["properties"]["intervalHours"] = json!(minutes / 60);
            s["properties"]["intervalMinutes"] = json!(minutes % 60);
        }
    })
}
pub fn toggle_display(store: &Store) -> std::io::Result<()> {
    Store::update(&store.module_path("Awake"), |s| {
        let on = s["properties"]["keepDisplayOn"].as_bool().unwrap_or(false);
        s["properties"]["keepDisplayOn"] = json!(!on);
    })
}
pub const MENU: [(i32, i32, &str, &str); 5] = [
    (PASSIVE, 0, "Off (use the power plan)", "Desactivado (según el plan de energía)"),
    (INDEFINITE, 0, "Keep awake indefinitely", "Mantener activo indefinidamente"),
    (TIMED, 30, "Keep awake for 30 minutes", "Mantener activo 30 minutos"),
    (TIMED, 60, "Keep awake for 1 hour", "Mantener activo 1 hora"),
    (TIMED, 120, "Keep awake for 2 hours", "Mantener activo 2 horas"),
];
