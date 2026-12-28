//! What needs late-bound COM: Windows Search's database.
use super::{onenote, search};
use crate::{app::log_err, win};
use windows::{
    Win32::{
        System::{Com::*, Ole::DISPID_PROPERTYPUT, Search::*, Variant::*},
    },
    core::*,
};

/// A call of an automation object by name.
pub fn call(object: &IDispatch, name: &str, flags: DISPATCH_FLAGS, args: &mut [VARIANT]) -> Result<VARIANT> {
    let name = crate::sys::wide(name);
    let mut id = 0;
    let mut out = VARIANT::default();
    // Automation takes the arguments last first.
    args.reverse();
    let mut put = DISPID_PROPERTYPUT;
    let is_put = flags == DISPATCH_PROPERTYPUT;
    let params = DISPPARAMS { rgvarg: args.as_mut_ptr(), rgdispidNamedArgs: if is_put { &mut put } else { std::ptr::null_mut() }, cArgs: args.len() as u32, cNamedArgs: is_put as u32 };
    unsafe {
        object.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)?;
        object.Invoke(id, &GUID::zeroed(), 0, flags, &params, Some(&mut out), None, None)?;
    }
    Ok(out)
}

pub fn get(object: &IDispatch, name: &str) -> Result<VARIANT> {
    call(object, name, DISPATCH_PROPERTYGET, &mut [])
}

fn object(v: VARIANT) -> Result<IDispatch> {
    IDispatch::try_from(&v)
}

fn one_note() -> Result<IDispatch> {
    unsafe { CoCreateInstance(&CLSIDFromProgID(w!("OneNote.Application"))?, None, CLSCTX_LOCAL_SERVER) }
}

/// The pages OneNote finds, as its XML; empty without the desktop OneNote.
fn find_pages(text: &str) -> Result<String> {
    let app = one_note()?;
    let mut xml = BSTR::new();
    let mut out = VARIANT::default();
    unsafe {
        let value = &mut *out.Anonymous.Anonymous;
        value.vt = VARENUM(VT_BSTR.0 | VT_BYREF.0);
        value.Anonymous.pbstrVal = &mut xml;
    }
    // Every notebook; unindexed pages left out, nothing shown, the 2013 schema.
    let mut args = [VARIANT::from(BSTR::new()), VARIANT::from(BSTR::from(text)), out, VARIANT::from(false), VARIANT::from(false), VARIANT::from(2)];
    call(&app, "FindPages", DISPATCH_METHOD, &mut args)?;
    Ok(String::from_utf16_lossy(&xml))
}

pub fn pages(text: &str) -> Vec<onenote::Page> {
    with_com(|| {
        find_pages(text).map(|xml| onenote::pages(&xml)).unwrap_or_else(|e| {
            log_err("search OneNote", Err::<(), _>(e));
            vec![]
        })
    })
}

/// Shows a page and brings OneNote to the front.
pub fn open_page(id: &str) -> Result<()> {
    with_com(|| call(&one_note()?, "NavigateTo", DISPATCH_METHOD, &mut [VARIANT::from(BSTR::from(id))]).map(|_| ()))?;
    let window = win::visible_windows().into_iter().find(|&w| crate::sys::process_path(w).to_ascii_lowercase().ends_with(r"\onenote.exe"));
    if let Some(w) = window {
        win::activate(w);
    }
    Ok(())
}

/// A string the callee allocated.
fn take(text: PWSTR) -> Vec<u16> {
    let mut out = unsafe { text.as_wide() }.to_vec();
    out.push(0);
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    out
}

/// (path, name) of the newest files matching `text`, through the SQL that Windows Search writes.
fn query_index(text: &str, excluded: &[String]) -> Result<Vec<(String, String)>> {
    let wide = |s: &str| crate::sys::wide(s);
    let (sql, connection) = unsafe {
        let manager: ISearchManager = CoCreateInstance(&CSearchManager, None, CLSCTX_ALL)?;
        let helper = manager.GetCatalog(w!("SystemIndex"))?.GetQueryHelper()?;
        helper.SetQueryMaxResults(search::MOST)?;
        helper.SetQuerySelectColumns(w!("System.ItemUrl, System.FileName, System.FileAttributes"))?;
        let restrictions = wide(&search::restrictions(excluded));
        helper.SetQueryWhereRestrictions(PCWSTR(restrictions.as_ptr()))?;
        helper.SetQueryContentProperties(w!("System.FileName"))?;
        helper.SetQuerySorting(w!("System.DateModified DESC"))?;
        let text = wide(text);
        (take(helper.GenerateSQLFromUserQuery(PCWSTR(text.as_ptr()))?), take(helper.ConnectionString()?))
    };
    let bstr = |w: &[u16]| VARIANT::from(BSTR::from(String::from_utf16_lossy(&w[..w.len() - 1]).as_str()));
    let ado: IDispatch = unsafe { CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Connection"))?, None, CLSCTX_INPROC_SERVER)? };
    call(&ado, "Open", DISPATCH_METHOD, &mut [bstr(&connection)])?;
    let rows = object(call(&ado, "Execute", DISPATCH_METHOD, &mut [bstr(&sql)])?)?;
    let mut out = vec![];
    while out.len() < search::MOST as usize && !bool::try_from(&get(&rows, "EOF")?)? {
        let fields = object(get(&rows, "Fields")?)?;
        let field = |i: i32| -> Result<String> {
            let field = object(call(&fields, "Item", DISPATCH_PROPERTYGET, &mut [VARIANT::from(i)])?)?;
            Ok(String::from_utf16_lossy(&BSTR::try_from(&get(&field, "Value")?)?))
        };
        // A row with no name or address is left out.
        if let (Ok(url), Ok(name)) = (field(0), field(1))
            && let Some(path) = search::path_of(&url)
        {
            out.push((path, name));
        }
        call(&rows, "MoveNext", DISPATCH_METHOD, &mut [])?;
    }
    let _ = call(&ado, "Close", DISPATCH_METHOD, &mut []);
    Ok(out)
}

/// Runs `job` with COM ready on the thread.
pub fn with_com<T>(job: impl FnOnce() -> T) -> T {
    let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let out = job();
    if ready.is_ok() {
        unsafe { CoUninitialize() };
    }
    out
}

pub fn files(text: &str, excluded: &[String]) -> Vec<(String, String)> {
    with_com(|| {
        query_index(text, excluded).unwrap_or_else(|e| {
            log_err("search the index", Err::<(), _>(e));
            vec![]
        })
    })
}
