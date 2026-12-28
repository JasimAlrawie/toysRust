//! Joins the processes that Explorer starts for a selection of several files, with a mailslot:
//! only one can create it, and the others post their paths to it.
use crate::sys;
use std::{ffi::OsString, io::Write, os::windows::ffi::{OsStrExt, OsStringExt}, path::PathBuf};
use windows::{
    Win32::{Foundation::*, Storage::FileSystem::ReadFile, System::Mailslots::*},
    core::PCWSTR,
};

/// All the paths, once none has arrived for `quiet` milliseconds; `None` if another process took them.
pub fn gather(name: &str, mut paths: Vec<PathBuf>, quiet: u32) -> Option<Vec<PathBuf>> {
    let slot = format!(r"\\.\mailslot\{name}");
    let wide = sys::wide(&slot);
    for _ in 0..3 {
        if let Ok(mailslot) = unsafe { CreateMailslotW(PCWSTR(wide.as_ptr()), 0, quiet, None) } {
            let mut buffer = vec![0u8; 1 << 16];
            let mut read = 0;
            // Fails when the time runs out.
            while unsafe { ReadFile(mailslot, Some(&mut buffer), Some(&mut read), None) }.is_ok() {
                let units: Vec<u16> = buffer[..read as usize].as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
                paths.push(OsString::from_wide(&units).into());
            }
            let _ = unsafe { CloseHandle(mailslot) };
            paths.sort();
            paths.dedup();
            return Some(paths);
        }
        let post = |mut to: std::fs::File| {
            paths.iter().try_for_each(|p| {
                let message: Vec<u8> = p.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
                to.write_all(&message)
            })
        };
        // It may have just closed: then we try to take its place.
        if std::fs::OpenOptions::new().write(true).open(&slot).and_then(post).is_ok() {
            return None;
        }
    }
    Some(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_takes_the_files_of_the_others() {
        let name = format!("ToysRust.test-{}", std::process::id());
        let first = { let name = name.clone(); std::thread::spawn(move || gather(&name, vec!["b ñ".into()], 1000)) };
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(gather(&name, vec!["c".into()], 1000), None);
        assert_eq!(gather(&name, vec!["a".into()], 1000), None);
        assert_eq!(first.join().unwrap(), Some(vec!["a".into(), "b ñ".into(), "c".into()]));
    }
}
