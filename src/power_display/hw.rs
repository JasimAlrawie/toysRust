//! The real monitors: DisplayConfig for the list, dxva2 for DDC/CI, WMI for built-in panels.
use super::engine::{Hardware, Mode, Target};
use crate::app::log_err;
use std::{collections::HashMap, mem::size_of, thread::sleep, time::Duration};
use windows::Win32::{
    Devices::Display::*,
    Foundation::{CloseHandle, HANDLE, LPARAM, RECT},
    Graphics::Gdi::*,
    System::{Com::*, Threading::*, Variant::VARIANT, Wmi::*},
};
use windows::core::{BOOL, BSTR, PCWSTR, w};

/// A named mutex held while the guard lives, as PowerToys guards the profiles file.
pub struct Mutex(HANDLE);

impl Mutex {
    /// Waits at most two seconds; a holder stuck for longer is written over rather than blocking.
    pub fn lock(name: PCWSTR) -> Option<Self> {
        let handle = unsafe { CreateMutexW(None, false, name) }.ok()?;
        unsafe { WaitForSingleObject(handle, 2000) };
        Some(Self(handle))
    }
}

impl Drop for Mutex {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

fn text(wide: &[u16]) -> String {
    let n = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..n])
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// `\\?\DISPLAY#MODEL#INSTANCE#{class}` without the class.
fn device_id(path: &str) -> String {
    path.split("#{").next().unwrap_or(path).to_string()
}

/// The id of the display a `WmiMonitorBrightness` instance (`DISPLAY\MODEL\INSTANCE_0`) is about.
fn wmi_id(instance: &str) -> String {
    let base = match instance.rsplit_once('_') {
        Some((base, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => base,
        _ => instance,
    };
    format!(r"\\?\{}", base.replace('\\', "#"))
}

/// The active displays, numbered in the order Windows' settings number them.
pub fn targets() -> Vec<Target> {
    let flags = QDC_ONLY_ACTIVE_PATHS;
    let mut paths = Vec::new();
    // The topology can change between sizing and querying, so try again.
    for _ in 0..3 {
        let (mut np, mut nm) = (0, 0);
        if unsafe { GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) }.0 != 0 {
            return Vec::new();
        }
        paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let done = unsafe { QueryDisplayConfig(flags, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) };
        if done.0 == 0 {
            paths.truncate(np as usize);
            break;
        }
        paths.clear();
    }
    paths.iter().enumerate().filter_map(|(i, path)| {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
            },
            ..Default::default()
        };
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 || unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
            return None;
        }
        let id = device_id(&text(&target.monitorDevicePath));
        let internal = [
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
            DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
        ]
        .contains(&target.outputTechnology);
        (!id.is_empty()).then(|| Target {
            id,
            name: text(&target.monitorFriendlyDeviceName),
            gdi: text(&source.viewGdiDeviceName),
            number: i as u32 + 1,
            internal,
        })
    })
    .collect()
}

/// The DDC/CI handle of each external display.
fn physical(targets: &[Target]) -> HashMap<String, HANDLE> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut screens: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut screens as *mut _ as isize)) };
    let mut out = HashMap::new();
    for screen in screens {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(screen, &mut info.monitorInfo) }.as_bool() {
            continue;
        }
        let gdi = text(&info.szDevice);
        let mut count = 0;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) }.is_err() || count == 0 {
            continue;
        }
        let mut handles = vec![PHYSICAL_MONITOR::default(); count as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(screen, &mut handles) }.is_err() {
            continue;
        }
        // Mirrored displays share a screen: their handles come in the order of the targets.
        let mut same = targets.iter().filter(|t| t.gdi == gdi);
        for monitor in handles {
            let handle = monitor.hPhysicalMonitor;
            match same.next() {
                Some(t) if !t.internal => _ = out.insert(t.id.clone(), handle),
                _ => _ = unsafe { DestroyPhysicalMonitor(handle) },
            }
        }
    }
    out
}

struct Wmi(IWbemServices);

impl Wmi {
    fn connect() -> windows::core::Result<Self> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let services = locator.ConnectServer(&BSTR::from(r"root\WMI"), &none, &none, &none, 0, &none, None)?;
            // RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE
            CoSetProxyBlanket(&services, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            Ok(Self(services))
        }
    }
    fn all(&self, class: &str) -> Vec<IWbemClassObject> {
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let query = BSTR::from(format!("SELECT * FROM {class}"));
        let Ok(rows) = (unsafe { self.0.ExecQuery(&BSTR::from("WQL"), &query, flags, None) }) else { return Vec::new() };
        let mut out = Vec::new();
        loop {
            let mut row = [None];
            let mut got = 0;
            let _ = unsafe { rows.Next(5000, &mut row, &mut got) };
            match (got, row[0].take()) {
                (1, Some(row)) => out.push(row),
                _ => return out,
            }
        }
    }
    /// The row of `class` about the display `id`.
    fn of(&self, class: &str, id: &str) -> Option<IWbemClassObject> {
        self.all(class).into_iter().find(|row| get(row, w!("InstanceName")).and_then(|v| BSTR::try_from(&v).ok()).is_some_and(|n| super::data::same_id(&wmi_id(&String::from_utf16_lossy(&n)), id)))
    }
    fn brightness(&self, id: &str) -> Option<u32> {
        let row = self.of("WmiMonitorBrightness", id)?;
        u32::try_from(&get(&row, w!("CurrentBrightness"))?).ok()
    }
    fn set_brightness(&self, id: &str, percent: u32) -> windows::core::Result<bool> {
        let Some(row) = self.of("WmiMonitorBrightnessMethods", id) else { return Ok(false) };
        let Some(path) = get(&row, w!("__PATH")).and_then(|v| BSTR::try_from(&v).ok()) else { return Ok(false) };
        unsafe {
            let mut class = None;
            self.0.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut class), None)?;
            let (mut input, mut output) = (None, None);
            let Some(class) = class else { return Ok(false) };
            class.GetMethod(w!("WmiSetBrightness"), 0, &mut input, &mut output)?;
            let Some(input) = input else { return Ok(false) };
            let args = input.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            args.Put(w!("Brightness"), 0, &VARIANT::from(percent.min(100) as u8), 0)?;
            self.0.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, &args, None, None)?;
        }
        Ok(true)
    }
}

fn get(row: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    unsafe { row.Get(name, 0, &mut value, None, None) }.ok().map(|_| value)
}

/// The machine's monitors. Holds COM objects: make it on the thread that uses it.
pub struct Real {
    handles: HashMap<String, HANDLE>,
    wmi: Option<Wmi>,
}

impl Real {
    pub fn new() -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { handles: HashMap::new(), wmi: Wmi::connect().map_err(|e| log_err("Power Display: WMI", Err::<(), _>(e))).ok() }
    }
    fn release(&mut self) {
        for (_, handle) in self.handles.drain() {
            let _ = unsafe { DestroyPhysicalMonitor(handle) };
        }
    }
}

impl Default for Real {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        self.release();
    }
}

/// The current mode of a display.
fn current(gdi: &[u16]) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { EnumDisplaySettingsW(PCWSTR(gdi.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool().then_some(mode)
}

fn orientation_of(mode: &DEVMODEW) -> u32 {
    unsafe { mode.Anonymous1.Anonymous2.dmDisplayOrientation.0 }
}

/// Tries a mode before applying it for good, as PowerToys does.
fn apply(gdi: &[u16], mode: &DEVMODEW) -> bool {
    let name = PCWSTR(gdi.as_ptr());
    unsafe {
        ChangeDisplaySettingsExW(name, Some(mode), None, CDS_TEST, None) == DISP_CHANGE_SUCCESSFUL
            && ChangeDisplaySettingsExW(name, Some(mode), None, CDS_UPDATEREGISTRY, None) == DISP_CHANGE_SUCCESSFUL
    }
}

impl Hardware for Real {
    fn targets(&mut self) -> Vec<Target> {
        self.release();
        let found = targets();
        self.handles = physical(&found);
        found
    }

    fn capabilities(&mut self, id: &str) -> Option<String> {
        let handle = *self.handles.get(id)?;
        // Monitors answer this badly often enough for PowerToys to ask three times.
        for attempt in 0..3 {
            if attempt > 0 {
                sleep(Duration::from_secs(1));
            }
            let mut length = 0;
            if unsafe { GetCapabilitiesStringLength(handle, &mut length) } == 0 || length == 0 {
                continue;
            }
            let mut buffer = vec![0u8; length as usize];
            if unsafe { CapabilitiesRequestAndCapabilitiesReply(handle, &mut buffer) } != 0 {
                let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
                return Some(String::from_utf8_lossy(&buffer[..end]).into_owned());
            }
        }
        None
    }

    fn read(&mut self, id: &str, code: u8) -> Option<(u32, u32)> {
        let handle = *self.handles.get(id)?;
        let (mut current, mut maximum) = (0, 0);
        for attempt in 0..3 {
            if attempt > 0 {
                sleep(Duration::from_millis(100));
            }
            if unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut current, Some(&mut maximum)) } != 0 {
                return Some((current, maximum));
            }
        }
        None
    }

    fn write(&mut self, id: &str, code: u8, value: u32) -> bool {
        self.handles.get(id).is_some_and(|h| unsafe { SetVCPFeature(*h, code, value) } != 0)
    }

    fn panel(&mut self, id: &str) -> Option<u32> {
        self.wmi.as_ref()?.brightness(id)
    }

    fn set_panel(&mut self, id: &str, percent: u32) -> bool {
        self.wmi.as_ref().is_some_and(|w| w.set_brightness(id, percent).map_err(|e| log_err("Power Display: brightness", Err::<(), _>(e))).unwrap_or(false))
    }

    fn mode(&mut self, gdi: &str) -> Option<Mode> {
        let name = wide(gdi);
        let now = current(&name)?;
        let mut rates = Vec::new();
        for i in 0.. {
            let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            if !unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut mode) }.as_bool() {
                break;
            }
            // 0 and 1 mean the hardware's default rate.
            if mode.dmPelsWidth == now.dmPelsWidth && mode.dmPelsHeight == now.dmPelsHeight && mode.dmDisplayFrequency > 1 {
                rates.push(mode.dmDisplayFrequency);
            }
        }
        rates.sort_unstable();
        rates.dedup();
        Some(Mode { orientation: orientation_of(&now), rate: now.dmDisplayFrequency, rates })
    }

    fn set_orientation(&mut self, gdi: &str, orientation: u32) -> bool {
        let name = wide(gdi);
        let Some(mut mode) = current(&name) else { return false };
        if (orientation_of(&mode) + orientation) % 2 == 1 {
            std::mem::swap(&mut mode.dmPelsWidth, &mut mode.dmPelsHeight);
        }
        mode.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(orientation);
        mode.dmFields = DM_DISPLAYORIENTATION | DM_PELSWIDTH | DM_PELSHEIGHT;
        apply(&name, &mode)
    }

    fn set_rate(&mut self, gdi: &str, rate: u32) -> bool {
        let name = wide(gdi);
        let Some(mut mode) = current(&name) else { return false };
        mode.dmDisplayFrequency = rate;
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | (mode.dmFields & DM_DISPLAYFIXEDOUTPUT);
        apply(&name, &mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wmi_instances_name_the_display() {
        assert_eq!(wmi_id(r"DISPLAY\BOE0900\4&1a2b&0&UID8388688_0"), r"\\?\DISPLAY#BOE0900#4&1a2b&0&UID8388688");
        assert_eq!(device_id(r"\\?\DISPLAY#DELD0B3#5&1&0&UID4353#{e6f07b5f}"), r"\\?\DISPLAY#DELD0B3#5&1&0&UID4353");
    }

    /// Only reads: never add a write here, the monitors are the user's.
    #[test]
    #[ignore = "asks this machine's monitors what they are"]
    fn reads_this_machine() {
        let mut real = Real::new();
        for t in real.targets() {
            println!("{t:?}");
            if t.internal {
                println!("  panel brightness {:?}", real.panel(&t.id));
            } else if let Some(caps) = real.capabilities(&t.id) {
                println!("  {caps}\n  brightness {:?}", real.read(&t.id, 0x10));
            }
            println!("  {:?}", real.mode(&t.gdi));
        }
    }
}
