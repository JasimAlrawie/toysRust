//! SQLite files, read with the copy of SQLite that Windows ships (`winsqlite3.dll`): each table with
//! its columns and first rows, as Peek shows them.
use super::markdown::{Block, Rich};
use crate::{app::tr, ui::gfx::import};
use std::{ffi::{CStr, c_char, c_void}, path::Path};
use windows::core::{Result, s, w};

pub const HEADER: &[u8] = b"SQLite format 3\0";
const ROWS: usize = 200;
/// Laying out more than this would make the window slow to appear.
const TABLES: usize = 30;
const CELL: usize = 200;

type Open = unsafe extern "system" fn(*const u8, *mut *mut c_void, i32, *const u8) -> i32;
type Close = unsafe extern "system" fn(*mut c_void) -> i32;
type Prepare = unsafe extern "system" fn(*mut c_void, *const u8, i32, *mut *mut c_void, *mut *const u8) -> i32;
type Statement = unsafe extern "system" fn(*mut c_void) -> i32;
type Column = unsafe extern "system" fn(*mut c_void, i32) -> i32;
type ColumnText = unsafe extern "system" fn(*mut c_void, i32) -> *const c_char;

struct Database {
    handle: *mut c_void,
    close: Close,
    prepare: Prepare,
    step: Statement,
    finalize: Statement,
    count: Statement,
    name: ColumnText,
    kind: Column,
    bytes: Column,
    text: ColumnText,
}

impl Drop for Database {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) };
    }
}

fn terminated(s: &str) -> Vec<u8> {
    s.bytes().chain([0]).collect()
}

impl Database {
    fn open(path: &Path) -> Result<Database> {
        let dll = w!("winsqlite3.dll");
        unsafe {
            let open: Open = import(dll, s!("sqlite3_open_v2"))?;
            let mut db = Database {
                handle: std::ptr::null_mut(),
                close: import(dll, s!("sqlite3_close"))?,
                prepare: import(dll, s!("sqlite3_prepare_v2"))?,
                step: import(dll, s!("sqlite3_step"))?,
                finalize: import(dll, s!("sqlite3_finalize"))?,
                count: import(dll, s!("sqlite3_column_count"))?,
                name: import(dll, s!("sqlite3_column_name"))?,
                kind: import(dll, s!("sqlite3_column_type"))?,
                bytes: import(dll, s!("sqlite3_column_bytes"))?,
                text: import(dll, s!("sqlite3_column_text"))?,
            };
            // 1: read only.
            if open(terminated(&path.to_string_lossy()).as_ptr(), &mut db.handle, 1, std::ptr::null()) != 0 {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            Ok(db)
        }
    }

    /// The column names and the rows of a query; None is a null.
    #[allow(clippy::type_complexity)]
    fn query(&self, sql: &str, most: usize) -> Option<(Vec<String>, Vec<Vec<Option<String>>>)> {
        let text = |p: *const c_char| (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().chars().take(CELL).collect::<String>());
        unsafe {
            let mut statement = std::ptr::null_mut();
            if (self.prepare)(self.handle, terminated(sql).as_ptr(), -1, &mut statement, std::ptr::null_mut()) != 0 {
                return None;
            }
            let columns = (self.count)(statement);
            let names = (0..columns).map(|i| text((self.name)(statement, i)).unwrap_or_default()).collect();
            let mut rows = vec![];
            // 100 is a row.
            while rows.len() < most && (self.step)(statement) == 100 {
                rows.push((0..columns).map(|i| match (self.kind)(statement, i) {
                    // Blobs are only measured, and nulls have no text.
                    4 => Some(format!("BLOB, {}", super::kind::size_text((self.bytes)(statement, i) as u64))),
                    5 => None,
                    _ => text((self.text)(statement, i)),
                }).collect());
            }
            (self.finalize)(statement);
            Some((names, rows))
        }
    }
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn cell(s: impl Into<String>) -> Rich {
    Rich { text: s.into(), spans: vec![] }
}

pub fn read(path: &Path) -> std::result::Result<Vec<Block>, String> {
    let db = Database::open(path).map_err(|e| e.message())?;
    let failed = || tr("The file cannot be opened.", "No se puede abrir el archivo.").to_string();
    let (_, tables) = db.query("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name", usize::MAX).ok_or_else(failed)?;
    let mut out = vec![Block::Paragraph(cell(format!("{}: {}", tr("Tables", "Tablas"), tables.len())))];
    for table in tables.iter().filter_map(|t| t[0].as_deref()).take(TABLES) {
        out.push(Block::Heading(3, cell(table)));
        let count = db.query(&format!("SELECT COUNT(*) FROM {}", quote(table)), 1).and_then(|(_, rows)| rows.into_iter().next()?.into_iter().next()?);
        out.push(Block::Paragraph(cell(format!("{}: {}", tr("Rows", "Filas"), count.unwrap_or_default()))));
        let types = db.query(&format!("PRAGMA table_info({})", quote(table)), usize::MAX).map_or(vec![], |(_, rows)| rows);
        let Some((names, rows)) = db.query(&format!("SELECT * FROM {} LIMIT {ROWS}", quote(table)), ROWS) else { continue };
        let header = names.iter().map(|n| {
            let kind = types.iter().find(|t| t[1].as_deref() == Some(n)).and_then(|t| t[2].clone()).unwrap_or_default();
            cell(format!("{n} {kind}").trim_end())
        }).collect();
        let body = rows.into_iter().map(|r| r.into_iter().map(|v| cell(v.unwrap_or_else(|| "NULL".into()))).collect());
        out.push(Block::Table(std::iter::once(header).chain(body).collect()));
    }
    Ok(out)
}
