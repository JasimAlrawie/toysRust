//! Start with Windows: a value under the user's `Run` key. PowerToys' own `startup` setting is left
//! alone, since it would make PowerToys register itself too.
use crate::sys;
use std::{ffi::c_void, io, path::Path};
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::*,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where Task Manager and Windows' settings note that the user switched an entry off.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("ToysRust");

fn command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Whether Windows will start this very executable. `run` is our value and `approved` the note about it.
fn starts(run: &[u8], approved: &[u8], exe: &Path) -> bool {
    let wanted: Vec<u8> = sys::wide(&command(exe)).iter().flat_map(|c| c.to_le_bytes()).collect();
    run == wanted && approved.first().is_none_or(|b| b & 1 == 0)
}

fn value(key: PCWSTR) -> Vec<u8> {
    let mut buf = vec![0u8; 2048];
    let mut size = buf.len() as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, RRF_RT_ANY, None, Some(buf.as_mut_ptr() as *mut c_void), Some(&mut size)) }.is_ok();
    buf.truncate(if found { size as usize } else { 0 });
    buf
}

fn done(r: WIN32_ERROR) -> io::Result<()> {
    match r {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        e => Err(io::Error::from_raw_os_error(e.0 as i32)),
    }
}

pub fn enabled() -> bool {
    std::env::current_exe().is_ok_and(|exe| starts(&value(RUN), &value(APPROVED), &exe))
}

pub fn set(on: bool) -> io::Result<()> {
    if !on {
        return done(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) });
    }
    let data = sys::wide(&command(&std::env::current_exe()?));
    done(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME) })?;
    done(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(data.as_ptr() as *const c_void), (data.len() * 2) as u32) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_its_own_entry() {
        let exe = Path::new("C:\\Some Folder\\toysrust.exe");
        assert_eq!(command(exe), "\"C:\\Some Folder\\toysrust.exe\"");
        let run: Vec<u8> = sys::wide(&command(exe)).iter().flat_map(|c| c.to_le_bytes()).collect();
        assert!(starts(&run, &[], exe) && starts(&run, &[2, 0, 0, 0], exe));
        assert!(!starts(&run, &[3, 0, 0, 0], exe), "switched off in Task Manager");
        assert!(!starts(&run, &[], Path::new("C:\\elsewhere\\toysrust.exe")) && !starts(&[], &[], exe));
    }
}
