//! The windows of the file utilities. Each runs in a process of its own (`toysrust --rename FILES`),
//! started from the Explorer menu, so the resident process never loads what they need.
mod gather;
mod locksmith;
mod rename;
mod resize;
#[cfg(test)]
mod tests;

use crate::{
    app::{log_err, tr},
    sys,
    ui::{gfx::*, theme::{Mode, Theme}, widgets::*, window, *},
};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use windows::{
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::HICON},
    core::*,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Rename, Resize, Locksmith, NewPlus }

impl Tool {
    pub fn from_flag(flag: &str) -> Option<Tool> {
        match flag {
            "--rename" => Some(Tool::Rename),
            "--resize" => Some(Tool::Resize),
            "--locksmith" => Some(Tool::Locksmith),
            "--newplus" => Some(Tool::NewPlus),
            _ => None,
        }
    }
    pub fn flag(self) -> &'static str {
        match self { Tool::Rename => "--rename", Tool::Resize => "--resize", Tool::Locksmith => "--locksmith", Tool::NewPlus => "--newplus" }
    }
}

/// Explorer writes a drive as `"C:\"`, whose last backslash escapes the quote for the program.
pub fn fix_path(arg: std::ffi::OsString) -> PathBuf {
    match arg.to_str().and_then(|s| s.strip_suffix('"')) {
        Some(s) => format!("{s}\\").into(),
        None => arg.into(),
    }
}

/// What a worker thread sends back, waking the window.
pub struct Mail<T> { tx: mpsc::Sender<T>, event: isize }

impl<T> Clone for Mail<T> {
    fn clone(&self) -> Self { Mail { tx: self.tx.clone(), event: self.event } }
}

impl<T> Mail<T> {
    pub fn send(&self, message: T) {
        if self.tx.send(message).is_ok() && self.event != 0 {
            let _ = unsafe { SetEvent(HANDLE(self.event as *mut _)) };
        }
    }
}

pub(crate) fn mailbox<T>() -> (Mail<T>, mpsc::Receiver<T>, Option<HANDLE>) {
    let (tx, rx) = mpsc::channel();
    let event = unsafe { CreateEventW(None, false, false, None) }.ok();
    (Mail { tx, event: event.map_or(0, |e| e.0 as isize) }, rx, event)
}

pub(crate) fn check(ui: &mut Ui, id: Id, x: f32, cy: f32, label: &str, on: bool, enabled: bool) -> bool {
    let tw = if label.is_empty() { 0. } else { ui.measure(label, BODY) + 8. };
    let r = rect(x, cy - 12., 20. + tw, 24.);
    let st = ui.node(id, r, Role::Toggle(on), label, enabled, 0);
    let square = rect(x + 1., cy - 9., 18., 18.);
    let dim = if enabled { 1. } else { 0.42 };
    if on {
        ui.fill(square, 4., ui.th.accent.alpha(dim));
        ui.icon('\u{E73E}', 12., square.cx(), square.cy(), ui.th.on_accent);
    } else {
        ui.fill(square, 4., if st.hover { ui.th.control_hover } else { ui.th.control }.alpha(dim));
        ui.stroke(square, 4., ui.th.strong_line.alpha(dim), 1.);
    }
    ui.say(label, BODY, x + 28., cy, tw, ui.th.ink.alpha(dim));
    ui.ring(st, r, 4.);
    ui.clicked(id)
}

/// The title bar of these windows.
fn caption(ui: &mut Ui, glyph: char, title: &str) {
    ui.icon(glyph, 16., 24., window::CAPTION / 2., ui.th.accent);
    ui.say(title, STRONG, 42., window::CAPTION / 2., ui.size.0 - 200., ui.th.ink);
    ui.caption_buttons();
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn show(class: PCWSTR, title: &str, size: (f32, f32), min: (f32, f32), icon: HICON, signal: Option<HANDLE>, view: Box<dyn View>) -> Result<()> {
    let options = window::Options { class, title: title.into(), size, min, icon, flyout: None, hidden: false, signal, on_signal: |_| {} };
    window::run(options, Theme::load(Mode::System), view)
}

fn new_item(template: &Path, folder: &Path, root: &Path) {
    match crate::newplus::create(template, folder, &crate::newplus::Settings::load(root)) {
        Ok(made) => crate::newplus::edit_name(&made),
        Err(e) => log_err("new from template", Err(e)),
    }
}

/// Entry point of a tool process. `root` is the folder of PowerToys' settings.
pub fn run(tool: Tool, paths: Vec<PathBuf>, root: PathBuf, private: bool, icon: HICON) -> Result<()> {
    if tool == Tool::NewPlus {
        if let [template, folder] = &paths[..] {
            new_item(&crate::newplus::unescape(template), folder, &root);
        }
        return Ok(());
    }
    // Explorer starts one process per selected file: the first one takes the others' files.
    let name = format!("ToysRust.{}{}", &tool.flag()[2..], if private { "-private" } else { "" });
    let Some(paths) = gather::gather(&name, paths, 600) else { return Ok(()) };
    match tool {
        Tool::Rename => rename::run(paths, root.join("PowerRename"), icon),
        Tool::Resize => resize::run(paths, root, private, icon),
        Tool::Locksmith => locksmith::run(paths, root, private, icon),
        Tool::NewPlus => Ok(()),
    }
}
