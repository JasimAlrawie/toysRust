//! Reading a SQLite database with the library Windows ships (`winsqlite3.dll`).
use windows::{Win32::System::LibraryLoader::*, core::*};
use std::{ffi::{CStr, c_char, c_void}, path::Path};

type Open = unsafe extern "system" fn(*const c_char, *mut *mut c_void, i32, *const c_char) -> i32;
type Prepare = unsafe extern "system" fn(*mut c_void, *const c_char, i32, *mut *mut c_void, *mut *const c_char) -> i32;
type Call = unsafe extern "system" fn(*mut c_void) -> i32;
type Text = unsafe extern "system" fn(*mut c_void, i32) -> *const c_char;

/// The first column of the first row, read only.
pub fn first_text(file: &Path, sql: &CStr) -> Option<String> {
    const READONLY: i32 = 1;
    const ROW: i32 = 100;
    let path = std::ffi::CString::new(file.to_str()?).ok()?;
    unsafe {
        // Loaded once and kept; only from System32.
        let library = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! function {
            ($name:literal, $kind:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(GetProcAddress(library, s!($name))?)
            };
        }
        let (open, prepare) = (function!("sqlite3_open_v2", Open), function!("sqlite3_prepare_v2", Prepare));
        let (step, finalize, close) = (function!("sqlite3_step", Call), function!("sqlite3_finalize", Call), function!("sqlite3_close", Call));
        let column = function!("sqlite3_column_text", Text);
        let (mut db, mut statement) = (std::ptr::null_mut(), std::ptr::null_mut());
        let mut out = None;
        if open(path.as_ptr(), &mut db, READONLY, std::ptr::null()) == 0 && prepare(db, sql.as_ptr(), -1, &mut statement, std::ptr::null_mut()) == 0 && step(statement) == ROW {
            let text = column(statement, 0);
            if !text.is_null() {
                out = Some(CStr::from_ptr(text).to_string_lossy().into_owned());
            }
        }
        if !statement.is_null() {
            finalize(statement);
        }
        close(db);
        out
    }
}
