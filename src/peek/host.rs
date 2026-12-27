//! What Windows draws by itself: video, through Media Foundation, and the preview handlers that
//! programs such as Office install. They need an ordinary window, which ours is not (child windows
//! are hidden behind what we draw), so each gets a borderless one that our window owns.
use crate::{app::log_err, sys, ui::gfx::import};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Media::MediaFoundation::*,
        System::Com::{StructuredStorage::PROPVARIANT, *},
        UI::{Shell::{PropertiesSystem::*, *}, WindowsAndMessaging::*},
    },
    core::*,
};

const CLASS: PCWSTR = w!("ToysRust.PeekHost");

/// Audio, or video when `window` is given. It starts playing by itself.
pub struct Player {
    media: IMFPMediaPlayer,
}

impl Player {
    pub fn new(path: &Path, window: Option<HWND>) -> Result<Player> {
        type Create = unsafe extern "system" fn(PCWSTR, BOOL, u32, *mut std::ffi::c_void, HWND, *mut *mut std::ffi::c_void) -> HRESULT;
        let url = sys::wide(&path.to_string_lossy());
        unsafe {
            let mut p = std::ptr::null_mut();
            import::<Create>(w!("mfplay.dll"), s!("MFPCreateMediaPlayer"))?(PCWSTR(url.as_ptr()), true.into(), 0, std::ptr::null_mut(), window.unwrap_or_default(), &mut p).ok()?;
            Ok(Player { media: IMFPMediaPlayer::from_raw(p) })
        }
    }
    pub fn playing(&self) -> bool {
        unsafe { self.media.GetState() }.is_ok_and(|s| s == MFP_MEDIAPLAYER_STATE_PLAYING)
    }
    pub fn toggle(&self) {
        log_err("play", unsafe { if self.playing() { self.media.Pause() } else { self.media.Play() } });
    }
    /// Position and length in seconds, once known.
    pub fn times(&self) -> (f64, f64) {
        let read = |v: Result<PROPVARIANT>| v.ok().and_then(|v| u64::try_from(&v).ok()).map_or(0., |v| v as f64 / 1e7);
        unsafe { (read(self.media.GetPosition(&MFP_POSITIONTYPE_100NS)), read(self.media.GetDuration(&MFP_POSITIONTYPE_100NS))) }
    }
    pub fn seek(&self, seconds: f64) {
        log_err("seek", unsafe { self.media.SetPosition(&MFP_POSITIONTYPE_100NS, &PROPVARIANT::from((seconds * 1e7) as i64)) });
    }
    pub fn muted(&self) -> bool {
        unsafe { self.media.GetMute() }.is_ok_and(|m| m.as_bool())
    }
    pub fn mute(&self) {
        log_err("mute", unsafe { self.media.SetMute(!self.muted()) });
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = unsafe { self.media.Shutdown() };
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn create(owner: HWND, black: bool) -> Result<HWND> {
    unsafe {
        let brush = HBRUSH(GetStockObject(if black { BLACK_BRUSH } else { WHITE_BRUSH }).0);
        // The first registration wins; the colour is then repainted by whoever fills it.
        let name = if black { CLASS } else { w!("ToysRust.PeekHandler") };
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: sys::instance(), lpszClassName: name, hbrBackground: brush, ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, name, w!(""), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 1, 1, Some(owner), None, Some(sys::instance()), None)
    }
}

fn handler(clsid: &GUID, path: &Path, window: HWND, area: RECT) -> Result<IPreviewHandler> {
    let item = super::shell::item(path)?;
    let wide = sys::wide(&path.to_string_lossy());
    unsafe {
        let preview: IPreviewHandler = CoCreateInstance(clsid, None, CLSCTX_LOCAL_SERVER)?;
        let started = preview.cast::<IInitializeWithStream>().and_then(|i| i.Initialize(&item.BindToHandler::<_, IStream>(None::<&IBindCtx>, &BHID_Stream)?, STGM_READ.0))
            .or_else(|_| preview.cast::<IInitializeWithItem>()?.Initialize(&item, STGM_READ.0))
            .or_else(|_| preview.cast::<IInitializeWithFile>()?.Initialize(PCWSTR(wide.as_ptr()), STGM_READ.0));
        started?;
        preview.SetWindow(window, &area)?;
        preview.DoPreview()?;
        Ok(preview)
    }
}

/// The borrowed window, with the video or preview in it.
pub struct Host {
    window: HWND,
    pub video: Option<Player>,
    preview: Option<IPreviewHandler>,
    area: RECT,
}

impl Host {
    pub fn video(owner: HWND, path: &Path) -> Result<Host> {
        let window = create(owner, true)?;
        let mut host = Host { window, video: None, preview: None, area: RECT::default() };
        host.video = Some(Player::new(path, Some(window))?);
        Ok(host)
    }

    /// `area` is where it goes on the screen.
    pub fn handler(owner: HWND, path: &Path, clsid: &GUID, area: RECT) -> Result<Host> {
        let mut host = Host { window: create(owner, false)?, video: None, preview: None, area: RECT::default() };
        host.place(area);
        host.preview = Some(handler(clsid, path, host.window, RECT { left: 0, top: 0, right: area.right - area.left, bottom: area.bottom - area.top })?);
        Ok(host)
    }

    /// Moves it over this part of the screen; an empty one hides it.
    pub fn place(&mut self, area: RECT) {
        if area == self.area {
            return;
        }
        self.area = area;
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        unsafe {
            if w <= 0 || h <= 0 {
                let _ = ShowWindow(self.window, SW_HIDE);
                return;
            }
            let _ = SetWindowPos(self.window, None, area.left, area.top, w, h, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
            if let Some(p) = &self.preview {
                log_err("resize preview", p.SetRect(&RECT { left: 0, top: 0, right: w, bottom: h }));
            }
            if let Some(v) = &self.video {
                let _ = v.media.UpdateVideo();
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            self.video = None;
            if let Some(p) = self.preview.take() {
                let _ = p.Unload();
            }
            let _ = DestroyWindow(self.window);
        }
    }
}
