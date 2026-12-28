//! The real environment: the two registry keys Windows reads it from. Written only when the user
//! saves something in the window.
use super::env::Env;
use crate::sys;
use std::io;
use windows::{
    Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::*},
    core::*,
};

pub struct Registry;

fn place(system: bool) -> (HKEY, PCWSTR) {
    if system { (HKEY_LOCAL_MACHINE, w!("System\\CurrentControlSet\\Control\\Session Manager\\Environment")) } else { (HKEY_CURRENT_USER, w!("Environment")) }
}

fn done(r: WIN32_ERROR) -> io::Result<()> {
    match r {
        ERROR_SUCCESS => Ok(()),
        e => Err(io::Error::from_raw_os_error(e.0 as i32)),
    }
}

impl Env for Registry {
    fn all(&self, system: bool) -> Vec<(String, String)> {
        let (hive, path) = place(system);
        let mut key = HKEY::default();
        if unsafe { RegOpenKeyExW(hive, path, None, KEY_QUERY_VALUE, &mut key) } != ERROR_SUCCESS {
            return vec![];
        }
        // Longer than any name or value the environment holds.
        let (mut name, mut data) = (vec![0u16; 16384], vec![0u8; 70000]);
        let mut found = vec![];
        for i in 0.. {
            let (mut n, mut size, mut kind) = (name.len() as u32, data.len() as u32, 0);
            let r = unsafe { RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut size)) };
            if r == ERROR_NO_MORE_ITEMS {
                break;
            }
            if r == ERROR_SUCCESS && n > 0 && (kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0) {
                let value: Vec<u16> = data[..size as usize].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
                found.push((String::from_utf16_lossy(&name[..n as usize]), String::from_utf16_lossy(&value)));
            } else if r != ERROR_SUCCESS && r != ERROR_MORE_DATA {
                break;
            }
        }
        let _ = unsafe { RegCloseKey(key) };
        found.sort_by_key(|v| v.0.to_lowercase());
        found
    }

    fn set(&mut self, system: bool, name: &str, value: &str) -> io::Result<()> {
        let (hive, path) = place(system);
        let kind = if value.contains('%') { REG_EXPAND_SZ } else { REG_SZ };
        let (name, data) = (sys::wide(name), sys::wide(value));
        done(unsafe { RegSetKeyValueW(hive, path, PCWSTR(name.as_ptr()), kind.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) })
    }

    fn delete(&mut self, system: bool, name: &str) -> io::Result<()> {
        let (hive, path) = place(system);
        let name = sys::wide(name);
        match unsafe { RegDeleteKeyValueW(hive, path, PCWSTR(name.as_ptr())) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            r => done(r),
        }
    }

    fn notify(&mut self) {
        // PowerToys marks its own message with 0x12345.
        let _ = unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0x12345), LPARAM(w!("Environment").as_ptr() as isize)) };
    }
}
