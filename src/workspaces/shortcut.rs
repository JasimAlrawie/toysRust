//! The desktop shortcut of a workspace.
use super::data::{Workspace, same_id};
use crate::sys;
use std::{
    io,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ},
        UI::Shell::*,
    },
    core::*,
};

pub const FLAG: &str = "--launch-workspace";
/// PowerToys' `InvokePoint::Shortcut`.
const FROM_SHORTCUT: &str = "1";

/// Where shortcuts go. A private instance keeps them in its own folder.
pub fn folder(root: &Path, private: bool) -> PathBuf {
    if private {
        return root.join("Desktop");
    }
    unsafe {
        SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    }
    .map_or_else(|| root.join("Desktop"), PathBuf::from)
}

/// The name of the workspace without what a file name cannot have.
pub fn file_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    format!("{}.lnk", clean.trim_end_matches(['.', ' ']))
}

fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(file_name(name))
}

/// Whether the file is a shortcut that launches this workspace, made by us or by PowerToys.
pub fn launches(file: &Path, id: &str) -> bool {
    let read: Option<(String, String)> = (|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = sys::wide(&file.to_string_lossy());
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(name.as_ptr()), STGM_READ).ok()?;
        let (mut target, mut args) = ([0u16; 1024], [0u16; 2048]);
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        link.GetArguments(&mut args).ok()?;
        let text = |s: &[u16]| String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]);
        Some((text(&target), text(&args)))
    })();
    let Some((target, args)) = read else { return false };
    let program = Path::new(&target).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ours = args.split_whitespace().any(|a| same_id(a, id));
    ours && (program == "powertoys.workspaceslauncher.exe" || args.contains(FLAG))
}

pub fn exists(dir: &Path, w: &Workspace) -> bool {
    launches(&path(dir, &w.name), &w.id)
}

/// Removes the shortcut called `name` if it is this workspace's.
pub fn remove(dir: &Path, name: &str, id: &str) -> io::Result<()> {
    let file = path(dir, name);
    if launches(&file, id) { std::fs::remove_file(file) } else { Ok(()) }
}

/// Makes or renews the shortcut. Fails rather than replace a file that is not this workspace's.
pub fn create(dir: &Path, w: &Workspace, exe: &Path, root: Option<&Path>) -> io::Result<()> {
    let file = path(dir, &w.name);
    if file.exists() && !launches(&file, &w.id) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the desktop has something else with that name"));
    }
    std::fs::create_dir_all(dir)?;
    let mut args = format!("{FLAG} {{{}}} {FROM_SHORTCUT}", w.id.trim_matches(['{', '}']));
    if let Some(root) = root {
        args += &format!(" --settings-dir {}", sys::quoted(&root.to_string_lossy()));
    }
    let wide = |p: &Path| sys::wide(&p.to_string_lossy());
    (|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(PCWSTR(wide(exe).as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(wide(exe.parent().unwrap_or(Path::new(""))).as_ptr()))?;
        link.SetArguments(PCWSTR(sys::wide(&args).as_ptr()))?;
        link.SetDescription(PCWSTR(sys::wide(&format!("Project Launcher {{{}}}", w.id.trim_matches(['{', '}']))).as_ptr()))?;
        link.SetIconLocation(PCWSTR(wide(exe).as_ptr()), 0)?;
        link.cast::<IPersistFile>()?.Save(PCWSTR(wide(&file).as_ptr()), true)
    })()
    .map_err(io::Error::other)
}
