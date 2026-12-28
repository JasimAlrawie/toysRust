//! The settings of the module (`MouseWithoutBordersProperties`).
use super::machines::MAX_MACHINE;
use crate::settings::{Hotkey, Props};

#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub key: String,
    pub port: u16,
    /// 0 off, 1 on, 2 while Ctrl is held, 3 while Shift is held.
    pub easy_mouse: i32,
    pub wrap: bool,
    pub one_row: bool,
    pub share_clipboard: bool,
    pub transfer_file: bool,
    pub hide_mouse: bool,
    pub same_subnet: bool,
    pub block_screensaver: bool,
    pub relative: bool,
    pub block_corners: bool,
    pub status_messages: bool,
    pub disable_in_fullscreen: bool,
    pub fullscreen_excluded: Vec<String>,
    pub matrix: [String; MAX_MACHINE],
    /// `name:id` of the machines known; read only when starting.
    pub pool: String,
    pub machine_id: u32,
    pub switch_all: Hotkey,
    pub toggle_easy_mouse: Hotkey,
    pub lock_machines: Hotkey,
    pub reconnect: Hotkey,
    /// First of the four Ctrl+Alt keys that choose a machine (F1 or 1), or 0.
    pub switch_key: u32,
    pub name2ip: String,
}

const fn win_ctrl_alt(key: u8) -> Hotkey {
    Hotkey { win: true, ctrl: true, shift: false, alt: true, key }
}
/// PowerToys' defaults: (toggle Easy Mouse, lock all machines, reconnect, switch to all).
pub const DEFAULT_KEYS: [Hotkey; 4] = [win_ctrl_alt(b'E'), win_ctrl_alt(b'L'), win_ctrl_alt(b'R'), Hotkey { win: false, ctrl: false, shift: false, alt: false, key: 0 }];

impl Options {
    pub fn read(p: &Props) -> Self {
        let mut matrix: [String; MAX_MACHINE] = Default::default();
        let saved = p.0["properties"]["MachineMatrixString"].as_array();
        for (to, from) in matrix.iter_mut().zip(saved.into_iter().flatten()) {
            *to = from.as_str().unwrap_or("").trim().to_string();
        }
        let apps = &p.0["properties"]["EasyMouseFullscreenSwitchBlockExcludedApps"]["value"];
        Self {
            key: p.str("SecurityKey").unwrap_or("").to_string(),
            port: p.int("TCPPort", 15100, 1..=65534) as u16,
            easy_mouse: p.int("EasyMouse", 1, 0..=3),
            wrap: p.bool("WrapMouse", true),
            one_row: p.bool("MatrixOneRow", true),
            share_clipboard: p.bool("ShareClipboard", true),
            transfer_file: p.bool("TransferFile", true),
            hide_mouse: p.bool("HideMouseAtScreenEdge", true),
            same_subnet: p.bool("SameSubnetOnly", false),
            block_screensaver: p.bool("BlockScreenSaverOnOtherMachines", true),
            relative: p.bool("MoveMouseRelatively", false),
            block_corners: p.bool("BlockMouseAtScreenCorners", false),
            status_messages: p.bool("ShowClipboardAndNetworkStatusMessages", false),
            disable_in_fullscreen: p.bool("DisableEasyMouseWhenForegroundWindowIsFullscreen", true),
            fullscreen_excluded: apps.as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)).collect(),
            matrix,
            pool: p.str("MachinePool").unwrap_or("").to_string(),
            machine_id: p.0["properties"]["MachineID"]["value"].as_i64().unwrap_or(0) as u32,
            switch_all: p.hotkey("Switch2AllPCShortcut", DEFAULT_KEYS[3]),
            toggle_easy_mouse: p.hotkey("ToggleEasyMouseShortcut", DEFAULT_KEYS[0]),
            lock_machines: p.hotkey("LockMachineShortcut", DEFAULT_KEYS[1]),
            reconnect: p.hotkey("ReconnectShortcut", DEFAULT_KEYS[2]),
            switch_key: p.int("HotKeySwitchMachine", 0x70, 0..=255) as u32,
            name2ip: p.str("Name2IP").unwrap_or("").to_string(),
        }
    }
}
