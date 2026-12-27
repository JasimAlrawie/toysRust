//! Only "paste as plain text": the clipboard is left with just its text and Ctrl+V is pressed.
use super::*;
use crate::{app::log_err, sys::{self, Event}};
use std::{thread::JoinHandle, time::{Duration, Instant}};
use windows::{
    Win32::{Foundation::*, System::{DataExchange::*, Memory::*}, UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}},
    core::*,
};

/// The window and control with the focus. If it changes, the paste is dropped.
fn focus() -> (isize, isize) {
    let w = unsafe { GetForegroundWindow() };
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(w, None), &mut info) };
    (w.0 as isize, info.hwndFocus.0 as isize)
}

/// With the keys of the shortcut still down, Ctrl+V would be another shortcut.
fn released(target: (isize, isize)) -> bool {
    let end = Instant::now() + Duration::from_secs(1);
    while focus() == target && Instant::now() < end {
        if !sys::win_down() && ![VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().any(sys::is_down) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// Leaves only the text in the clipboard. Returns its sequence number afterwards.
fn keep_text(owner: HWND) -> Option<u32> {
    const CF_UNICODETEXT: u32 = 13;
    if !sys::open_clipboard(owner) {
        return None;
    }
    let done = (|| unsafe {
        let data = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
        let from = GlobalLock(data) as *const u16;
        if from.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(from, GlobalSize(data) / 2);
        let mut text = all[..all.iter().position(|&c| c == 0).unwrap_or(all.len())].to_vec();
        text.push(0);
        let _ = GlobalUnlock(data);
        EmptyClipboard().ok()?;
        let copy = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2).ok()?;
        std::ptr::copy_nonoverlapping(text.as_ptr(), GlobalLock(copy) as *mut u16, text.len());
        let _ = GlobalUnlock(copy);
        SetClipboardData(CF_UNICODETEXT, Some(HANDLE(copy.0))).ok()?;
        // Neither the clipboard history nor other devices get this second copy.
        let _ = SetClipboardData(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")), None);
        Some(())
    })();
    let _ = unsafe { CloseClipboard() };
    // Only now: closing adds the formats Windows derives from the text.
    done.map(|_| unsafe { GetClipboardSequenceNumber() })
}

fn press_ctrl_v() {
    let v = VIRTUAL_KEY(b'V' as u16);
    let up = KEYEVENTF_KEYUP;
    // The last one keeps a Win released in between from opening Start.
    let keys = [(VK_CONTROL, Default::default()), (v, Default::default()), (v, up), (VK_CONTROL, up), (VIRTUAL_KEY(0xFF), up)];
    let inputs = keys.map(|(key, flags)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, dwExtraInfo: sys::INJECTED_TAG, ..Default::default() } },
    });
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    log_err("paste", if sent as usize == inputs.len() { Ok(()) } else { Err(Error::from_thread()) });
}

fn paste(owner: isize, target: (isize, isize)) {
    if !released(target) {
        return;
    }
    let Some(sequence) = keep_text(HWND(owner as _)) else { return };
    if released(target) && unsafe { GetClipboardSequenceNumber() } == sequence {
        press_ctrl_v();
    }
}

#[derive(Default)]
pub struct AdvancedPaste {
    hotkey: Hotkey,
    /// Waiting and the clipboard would hold up the keyboard hook on the main thread.
    job: Option<JoinHandle<()>>,
}

impl Module for AdvancedPaste {
    fn configure(&mut self, p: &Props) {
        self.hotkey = p.hotkey("paste-as-plain-hotkey", keys(true, true, false, true, b'V'));
    }
    fn hotkeys(&self) -> Vec<(u8, Hotkey, bool)> {
        vec![(0, self.hotkey, false)]
    }
    fn event(&mut self, ev: &Event) {
        if matches!(ev, Event::Hotkey { .. }) && self.job.as_ref().is_none_or(JoinHandle::is_finished) {
            let (owner, target) = (sys::host().0 as isize, focus());
            self.job = Some(std::thread::spawn(move || paste(owner, target)));
        }
    }
}
