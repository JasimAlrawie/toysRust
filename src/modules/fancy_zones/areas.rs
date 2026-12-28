//! Monitors and virtual desktops, identified the way PowerToys does.
use crate::{sys, zone_store::AreaId, zones::{Guid, Rect}};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, System::{Registry::*, RemoteDesktop::ProcessIdToSessionId, Threading::GetCurrentProcessId}, UI::{HiDpi::*, WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME}},
    core::*,
};

/// Where a layout applies: the work area of a monitor, or all of them together (null monitor).
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub monitor: HMONITOR,
    pub id: AreaId,
    pub rect: Rect,
    pub dpi: u32,
}

fn read_binary(root: HKEY, path: &str, value: PCWSTR) -> Option<Vec<u8>> {
    let path = sys::wide(path);
    let mut size = 0;
    let get = |buf: Option<*mut _>, size: &mut u32| unsafe { RegGetValueW(root, PCWSTR(path.as_ptr()), value, RRF_RT_REG_BINARY, None, buf, Some(size)) }.is_ok();
    if !get(None, &mut size) {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    get(Some(buf.as_mut_ptr() as *mut _), &mut size).then(|| {
        buf.truncate(size as usize);
        buf
    })
}

/// The active virtual desktop and, if known, all that exist.
pub fn desktops() -> (Guid, Option<Vec<Guid>>) {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
    let one = |b: Vec<u8>| Some(Guid::from_bytes(b.get(..16)?.try_into().ok()?));
    let current = |path: &str| read_binary(HKEY_CURRENT_USER, path, w!("CurrentVirtualDesktop")).and_then(one);
    let all: Option<Vec<Guid>> = read_binary(HKEY_CURRENT_USER, &format!(r"{KEY}\VirtualDesktops"), w!("VirtualDesktopIDs")).map(|b| b.as_chunks::<16>().0.iter().map(|c| Guid::from_bytes(*c)).collect());
    // Windows 10 keeps it per session.
    let session = || {
        let mut id = 0;
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut id) }.ok().and_then(|_| current(&format!(r"{KEY}\SessionInfo\{id}\VirtualDesktops")))
    };
    let first = || all.as_ref().and_then(|a| a.first().copied());
    (current(&format!(r"{KEY}\VirtualDesktops")).or_else(session).or_else(first).unwrap_or_default(), all)
}

/// Serial number in a monitor's EDID; "0" without one, as WMI reports it.
fn edid_serial(edid: &[u8]) -> String {
    let text = (0..4).filter_map(|i| edid.get(54 + 18 * i..72 + 18 * i)).find(|d| d[..5] == [0, 0, 0, 0xFF, 0]);
    text.map_or("0".into(), |d| d[5..].iter().take_while(|c| **c != b'\n' && **c != 0).map(|c| *c as char).collect::<String>().trim_end().to_string())
}

/// `\\?\DISPLAY#{device}#{instance}#{class}` -> (device, instance)
fn split_interface(path: &str) -> (String, String) {
    let mut parts = path.split('#').skip(1);
    match (parts.next(), parts.next(), parts.next()) {
        (Some(device), Some(instance), Some(_)) => (device.into(), instance.into()),
        _ => (path.into(), String::new()),
    }
}

/// Digits of `\\.\DISPLAY1\Monitor0` before the last part.
fn display_number(name: &str) -> i32 {
    name.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

pub fn dpi_of(m: HMONITOR) -> u32 {
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x
}

pub fn info(m: HMONITOR) -> Option<MONITORINFOEXW> {
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(m, &mut mi as *mut _ as *mut MONITORINFO) }.as_bool().then_some(mi)
}

fn text(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}

pub fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        unsafe { &mut *(lp.0 as *mut Vec<HMONITOR>) }.push(m);
        BOOL(1)
    }
    let mut monitors: Vec<HMONITOR> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut monitors as *mut _ as isize)) };
    monitors
}

/// Every place for layouts. False while Windows still does not know some monitor's device.
pub fn places(span: bool, desktop: Guid) -> (Vec<Place>, bool) {
    let monitors: Vec<_> = monitors().into_iter().filter_map(|m| info(m).map(|i| (m, i))).collect();
    let work = |i: &MONITORINFOEXW| {
        let r = i.monitorInfo.rcWork;
        Rect::new(r.left, r.top, r.right, r.bottom)
    };
    if span {
        let id = AreaId { device: "FancyZones".into(), instance: "MultiMonitorDevice".into(), desktop, ..Default::default() };
        let rect = monitors.iter().map(|m| work(&m.1)).reduce(|a, b| a.union(&b)).unwrap_or_default();
        return (vec![Place { monitor: HMONITOR::default(), id, rect, dpi: 96 }], true);
    }
    let mut complete = true;
    let mut found: Vec<Place> = vec![];
    for (monitor, i) in monitors {
        let devices = (0..).map_while(|n| {
            let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            unsafe { EnumDisplayDevicesW(PCWSTR(i.szDevice.as_ptr()), n, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool().then_some(d)
        });
        let active = |d: &DISPLAY_DEVICEW| d.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) && !d.StateFlags.contains(DISPLAY_DEVICE_MIRRORING_DRIVER);
        let id = match devices.into_iter().find(active) {
            Some(d) => {
                let (device, instance) = split_interface(&text(&d.DeviceID));
                let name = text(&d.DeviceName);
                let edid = read_binary(HKEY_LOCAL_MACHINE, &format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{device}\{instance}\Device Parameters"), w!("EDID"));
                let serial = edid.map_or(String::new(), |e| edid_serial(&e));
                AreaId { number: display_number(name.rsplit_once('\\').map_or("", |n| n.0)), device, instance, serial, desktop }
            }
            None => {
                complete = false;
                let name = text(&i.szDevice);
                AreaId { number: display_number(&name), device: name, desktop, ..Default::default() }
            }
        };
        found.push(Place { monitor, id, rect: work(&i), dpi: dpi_of(monitor) });
    }
    // PowerToys matches serial numbers by model only, so equal monitors all get the last one.
    // Doing the same keeps the files interchangeable.
    let last = |device: &str| found.iter().filter(|p| p.id.device == device && !p.id.serial.is_empty()).max_by(|a, b| a.id.instance.cmp(&b.id.instance)).map(|p| p.id.serial.clone());
    let serials: Vec<_> = found.iter().map(|p| last(&p.id.device).unwrap_or_default()).collect();
    found.iter_mut().zip(serials).for_each(|(p, s)| p.id.serial = s);
    (found, complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names() {
        assert_eq!(split_interface(r"\\?\DISPLAY#ABC1234#5&1a2b3c4d&0&UID260#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"), ("ABC1234".into(), "5&1a2b3c4d&0&UID260".into()));
        assert_eq!(split_interface(r"\\.\DISPLAY1"), (r"\\.\DISPLAY1".into(), String::new()));
        assert_eq!((display_number(r"\\.\DISPLAY12"), display_number("")), (12, 0));
    }

    #[test]
    fn serial_from_edid() {
        let mut edid = vec![0u8; 128];
        assert_eq!(edid_serial(&edid), "0");
        edid[90..108].copy_from_slice(b"\0\0\0\xFF\0XY12Z345\n    ");
        assert_eq!(edid_serial(&edid), "XY12Z345");
        assert_eq!(edid_serial(&[]), "0");
    }
}
