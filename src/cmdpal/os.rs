//! What Command Palette asks Windows besides what PowerToys Run's plugins already do.
use super::pages::Sys;
use crate::run::{os::System, plugins::{App, Browser, Host, RegKey, Service, Win}, timedate::Moment};
use serde_json::Value;
use std::{rc::Rc, cell::RefCell, path::PathBuf};
use windows::{ApplicationModel::DataTransfer::{Clipboard, ClipboardHistoryItemsResultStatus, StandardDataFormats}, Win32::System::Registry::*, core::*};

pub struct Windows {
    pub base: Rc<System>,
    /// Read once per showing: each answer goes through the system.
    clipboard: RefCell<Option<Vec<String>>>,
}

impl Windows {
    pub fn new(base: Rc<System>) -> Self {
        Self { base, clipboard: Default::default() }
    }
    pub fn forget(&self) {
        self.clipboard.take();
    }
}

/// Windows Terminal keeps comments in its settings.
pub fn strip_comments(text: &str) -> String {
    let (mut out, mut chars, mut quoted) = (String::with_capacity(text.len()), text.chars().peekable(), false);
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            quoted = c != '"';
        } else if c == '/' && chars.peek() == Some(&'/') {
            while chars.peek().is_some_and(|&c| c != '\n') {
                chars.next();
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for c in chars.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
        } else {
            out.push(c);
            quoted = c == '"';
        }
    }
    out
}

/// The visible profiles of a Windows Terminal `settings.json`.
pub fn profiles(text: &str) -> Vec<String> {
    let doc: Value = serde_json::from_str(&strip_comments(text.trim_start_matches('\u{FEFF}'))).unwrap_or_default();
    let list = if doc["profiles"].is_array() { &doc["profiles"] } else { &doc["profiles"]["list"] };
    list.as_array().map(|a| a.iter().filter(|p| p["hidden"] != true).filter_map(|p| p["name"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn history() -> windows::core::Result<Vec<String>> {
    let result = Clipboard::GetHistoryItemsAsync()?.join()?;
    if result.Status()? != ClipboardHistoryItemsResultStatus::Success {
        return Ok(vec![]);
    }
    let format = StandardDataFormats::Text()?;
    Ok(result
        .Items()?
        .into_iter()
        .filter_map(|item| {
            let view = item.Content().ok()?;
            view.Contains(&format).ok().filter(|&yes| yes)?;
            Some(view.GetTextAsync().ok()?.join().ok()?.to_string_lossy())
        })
        .filter(|t| !t.trim().is_empty())
        .collect())
}

fn subkeys(path: PCWSTR) -> Vec<String> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut key) }.is_err() {
        return vec![];
    }
    let mut out = vec![];
    let mut name = [0u16; 512];
    for i in 0..200 {
        let mut len = name.len() as u32;
        if unsafe { RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) }.is_err() {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    let _ = unsafe { RegCloseKey(key) };
    out
}

impl Sys for Windows {
    fn clipboard(&self) -> Vec<String> {
        self.clipboard.borrow_mut().get_or_insert_with(|| history().unwrap_or_default()).clone()
    }
    fn terminal_profiles(&self) -> Vec<(String, String)> {
        let packages = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Packages");
        ["Microsoft.WindowsTerminal", "Microsoft.WindowsTerminalPreview", "Microsoft.WindowsTerminalCanary"]
            .iter()
            .flat_map(|name| {
                let family = format!("{name}_8wekyb3d8bbwe");
                let text = std::fs::read_to_string(packages.join(&family).join(r"LocalState\settings.json")).unwrap_or_default();
                profiles(&text).into_iter().map(move |p| (p, format!("{family}!App")))
            })
            .collect()
    }
    fn rdp_servers(&self) -> Vec<String> {
        subkeys(w!(r"Software\Microsoft\Terminal Server Client\Servers"))
    }
}

/// Run's plugins keep asking Run's host.
impl Host for Windows {
    fn apps(&self) -> Rc<Vec<App>> {
        self.base.apps()
    }
    fn windows(&self) -> Vec<Win> {
        self.base.windows()
    }
    fn services(&self) -> Vec<Service> {
        self.base.services()
    }
    fn registry(&self, root: &str, path: &str) -> Option<RegKey> {
        self.base.registry(root, path)
    }
    fn list(&self, dir: &str) -> Option<Vec<(String, bool)>> {
        self.base.list(dir)
    }
    fn kind(&self, path: &str) -> Option<bool> {
        self.base.kind(path)
    }
    fn env(&self) -> Vec<(String, String)> {
        self.base.env()
    }
    fn shell_history(&self) -> Vec<(String, i64)> {
        self.base.shell_history()
    }
    fn decimal(&self) -> char {
        self.base.decimal()
    }
    fn now(&self) -> Moment {
        self.base.now()
    }
    fn offset_at(&self, unix_ms: i64) -> i32 {
        self.base.offset_at(unix_ms)
    }
    fn time_text(&self, m: &Moment, seconds: bool) -> String {
        self.base.time_text(m, seconds)
    }
    fn date_text(&self, m: &Moment, weekday: bool) -> String {
        self.base.date_text(m, weekday)
    }
    fn day_name(&self, weekday: u32) -> String {
        self.base.day_name(weekday)
    }
    fn month_name(&self, month: u32) -> String {
        self.base.month_name(month)
    }
    fn first_day_of_week(&self) -> u32 {
        self.base.first_day_of_week()
    }
    fn browser(&self) -> Browser {
        self.base.browser()
    }
    fn uefi(&self) -> bool {
        self.base.uefi()
    }
}
