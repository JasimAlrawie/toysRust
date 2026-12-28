//! ZoomIt's own icon by the clock, with its menu.
use crate::{app::tr, sys};
use windows::{
    Win32::{
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Our icon among those of the host window.
const ID: u32 = 2;

/// What can be chosen in the menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    Settings,
    Break,
    Draw,
    Zoom,
    Record,
    Exit,
}

pub struct Icon;

impl Icon {
    pub fn new() -> Self {
        add();
        Self
    }

    /// The taskbar was created again.
    pub fn restore(&self) {
        add();
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let data = data();
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }
}

fn data() -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: sys::host(), uID: ID, ..Default::default() }
}

fn add() {
    let mut data = data();
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = sys::WM_ZOOMIT_TRAY;
    data.hIcon = unsafe { LoadIconW(Some(sys::instance()), PCWSTR(1 as _)) }.unwrap_or_default();
    data.szTip.iter_mut().zip("ZoomIt".encode_utf16()).for_each(|(to, from)| *to = from);
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
}

/// The menu at the pointer, in ZoomIt's order.
pub fn menu(recording: bool) -> Option<Choice> {
    let items = [
        Some((Choice::Settings, tr("Settings", "Ajustes"))),
        None,
        Some((Choice::Break, tr("Break Timer", "Cronómetro de descanso"))),
        Some((Choice::Draw, tr("Draw", "Dibujar"))),
        Some((Choice::Zoom, tr("Zoom", "Ampliar"))),
        Some((Choice::Record, tr("Record", "Grabar"))),
        None,
        Some((Choice::Exit, tr("Exit", "Salir"))),
    ];
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, item) in items.iter().enumerate() {
            match item {
                Some((choice, text)) => {
                    let text = sys::wide(text);
                    let checked = if recording && *choice == Choice::Record { MF_CHECKED } else { MF_UNCHECKED };
                    let _ = AppendMenuW(menu, MF_STRING | checked, i + 1, PCWSTR(text.as_ptr()));
                }
                None => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                }
            }
        }
        let at = sys::cursor();
        // Required for the menu to close when clicking elsewhere.
        let _ = SetForegroundWindow(sys::host());
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, sys::host(), None);
        let _ = DestroyMenu(menu);
        items.get((id.0 as usize).checked_sub(1)?)?.map(|i| i.0)
    }
}
