//! ZoomIt's recording of the screen, a region or a window to MP4, with or without sound, or to GIF. It runs on a
//! thread of its own until it is told to stop; then the file is asked for and moved there.
use super::{config::Config, export};
use crate::{app::{log_err, tr}, comp::{Overlay, color}, settings::Argb, sys};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::*, Memory::*, SystemInformation::GetLocalTime, Threading::{CreateEventW, SetEvent}},
        UI::{Shell::{Common::COMDLG_FILTERSPEC, *}, WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE}},
    },
    core::*,
};

mod audio;
mod capture;
mod encode;

pub use capture::Source;

/// Frames per second, those of ZoomIt.
const MP4_RATE: u32 = 30;
const GIF_RATE: u32 = 15;
/// Smallest side of a video.
const MIN_SIDE: u32 = 34;
/// Thickness of the frame around what is recorded.
const BORDER: i32 = 3;

/// Left, top, width and height, in pixels of what is captured.
pub type Area = (u32, u32, u32, u32);

#[derive(Clone, Default)]
pub struct Settings {
    pub gif: bool,
    /// Percentage of the size captured.
    pub scaling: u32,
    pub audio: audio::Options,
}

impl Settings {
    pub fn of(c: &Config) -> Self {
        let gif = c.dword("RecordingFormat") == 0;
        Self {
            gif,
            scaling: c.dword(if gif { "RecordScalingGIF" } else { "RecordScalingMP4" }).clamp(10, 100),
            audio: audio::Options {
                system: c.bool("CaptureSystemAudio"),
                microphone: c.bool("CaptureAudio"),
                mono: c.bool("MicMonoMix"),
                device: c.text("MicrophoneDeviceId").to_string(),
            },
        }
    }
}

/// The size of the video of a part that wide and high of something that big: scaled, not too small, not larger
/// than it and even, as the encoder needs.
pub fn output_size((w, h): (u32, u32), whole: (u32, u32), scaling: u32) -> (u32, u32) {
    let (mut ow, mut oh) = ((w * scaling + 50) / 100, (h * scaling + 50) / 100);
    let grow = (MIN_SIDE as f32 / ow.max(1) as f32).max(MIN_SIDE as f32 / oh.max(1) as f32);
    if grow > 1. {
        (ow, oh) = ((ow as f32 * grow).round() as u32, (oh as f32 * grow).round() as u32);
    }
    let even = |v: u32, most: u32| (v.min(most) & !1).max(2);
    (even(ow, whole.0), even(oh, whole.1))
}

/// Resizes a picture, each pixel being the average of those it covers.
pub fn scale(from: &[u32], (w, h): (u32, u32), (nw, nh): (u32, u32), to: &mut Vec<u32>) {
    to.clear();
    let span = |i: u32, new: u32, old: u32| {
        let a = (i as u64 * old as u64 / new as u64) as u32;
        a..(((i as u64 + 1) * old as u64 / new as u64) as u32).max(a + 1).min(old)
    };
    let columns: Vec<_> = (0..nw).map(|x| span(x, nw, w)).collect();
    for y in 0..nh {
        let rows = span(y, nh, h);
        for xs in &columns {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for row in rows.clone() {
                for &p in &from[(row * w + xs.start) as usize..(row * w + xs.end) as usize] {
                    sum = [sum[0] + (p >> 16 & 0xFF), sum[1] + (p >> 8 & 0xFF), sum[2] + (p & 0xFF)];
                    n += 1;
                }
            }
            to.push((sum[0] / n) << 16 | (sum[1] / n) << 8 | (sum[2] / n));
        }
    }
}

enum Writer {
    Mp4(encode::Mp4, Option<audio::Mixer>),
    Gif(encode::Gif),
}

/// The thread that records into `path`, until `stop`.
fn record(source: Source, area: Option<Area>, o: &Settings, path: &Path, stop: &AtomicBool) -> Result<()> {
    let mut capture = capture::Capture::new(source)?;
    let area = area.unwrap_or((0, 0, capture.size.0, capture.size.1));
    let size = (area.2.max(1), area.3.max(1));
    let area = (area.0, area.1, size.0, size.1);
    let out = output_size(size, (capture.size.0.max(MIN_SIDE), capture.size.1.max(MIN_SIDE)), o.scaling);
    let (mut grabbed, mut picture) = (vec![], vec![]);
    let waiting = Instant::now();
    while !capture.next(area, &mut grabbed)? {
        if stop.load(Ordering::Relaxed) {
            return Err(Error::new(E_ABORT, "stopped before the first picture"));
        }
        if waiting.elapsed() > Duration::from_secs(3) {
            return Err(Error::new(E_FAIL, "the screen gives no pictures"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let fps = if o.gif { GIF_RATE } else { MP4_RATE };
    let mut writer = if o.gif {
        Writer::Gif(encode::Gif::new(path, out)?)
    } else {
        let mixer = audio::Mixer::new(&o.audio);
        Writer::Mp4(encode::Mp4::new(path, out, fps, mixer.is_some())?, mixer)
    };
    let start = Instant::now();
    let (mut fresh, mut next, mut shown_since) = (true, 0u64, 0u64);
    let hundredths = |frame: u64| frame * 100 / fps as u64;
    let long = 10_000_000 / fps as i64;
    loop {
        let stopping = stop.load(Ordering::Relaxed);
        let now = (start.elapsed().as_secs_f64() * fps as f64) as u64;
        if fresh {
            scale(&grabbed, size, out, &mut picture);
        }
        match &mut writer {
            Writer::Mp4(mp4, mixer) => {
                let at = next.max(now);
                mp4.video(fresh.then_some(&picture[..]), at as i64 * long, long)?;
                next = at + 1;
                if let Some(mixer) = mixer {
                    // A tenth of a second behind, so what the devices still hold arrives.
                    let lag = if stopping { 0 } else { encode::RATE as u64 / 10 };
                    let (samples, from) = mixer.until(((start.elapsed().as_secs_f64() * encode::RATE as f64) as u64).saturating_sub(lag));
                    mp4.audio(&samples, from)?;
                }
            }
            // A picture lasts until the next one replaces it.
            Writer::Gif(gif) => {
                if (fresh && now > shown_since) || stopping {
                    let long = hundredths(now.max(shown_since + 1)) - hundredths(shown_since);
                    gif.frame(&picture, long as u32)?;
                    shown_since = now.max(shown_since + 1);
                }
            }
        }
        if stopping {
            break;
        }
        std::thread::sleep(Duration::from_secs_f64((now + 1) as f64 / fps as f64).saturating_sub(start.elapsed()));
        fresh = capture.next(area, &mut grabbed)?;
    }
    match writer {
        Writer::Mp4(mp4, _) => mp4.finish(),
        Writer::Gif(gif) => gif.finish(),
    }
}

/// An orange frame around what is being recorded, which is not recorded itself.
fn frame_around(r: RECT) -> Result<Overlay> {
    let o = Overlay::new(r)?;
    let _ = unsafe { SetWindowDisplayAffinity(o.hwnd, WDA_EXCLUDEFROMCAPTURE) };
    let (w, h, t) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32, BORDER as f32);
    let brush = o.c.CreateColorBrushWithColor(color(Argb::rgb(0xFF7F27)))?;
    for (x, y, w, h) in [(0., 0., w, t), (0., h - t, w, t), (0., 0., t, h), (w - t, 0., t, h)] {
        let side = o.c.CreateSpriteVisual()?;
        side.SetBrush(&brush)?;
        o.fill(&side, x, y, w, h)?;
        o.root.Children()?.InsertAtTop(&side)?;
    }
    o.show(true);
    Ok(o)
}

pub struct Recording {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Option<PathBuf>>>,
    /// Set by the thread when it ends; the module watches it.
    done: HANDLE,
    _border: Option<Overlay>,
    gif: bool,
}

impl Recording {
    /// `border` is the screen rectangle to frame; `timer` fires when the recording ends by itself or is stopped.
    pub fn start(source: Source, area: Option<Area>, border: RECT, settings: Settings, timer: usize) -> Result<Self> {
        let folder = std::env::temp_dir().join("ZoomIt");
        std::fs::create_dir_all(&folder).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
        let path = folder.join(format!("zoomit-{}-{}.{}", std::process::id(), sys::now(), if settings.gif { "gif" } else { "mp4" }));
        let done = unsafe { CreateEventW(None, false, false, None) }?;
        sys::watch_handle(done, timer);
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, signal, gif) = (stop.clone(), done.0 as isize, settings.gif);
        let thread = std::thread::spawn(move || {
            let made = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let result = record(source, area, &settings, &path, &stopped);
            if made.is_ok() {
                unsafe { CoUninitialize() };
            }
            let _ = unsafe { SetEvent(HANDLE(signal as _)) };
            match result {
                Ok(()) => Some(path),
                Err(e) => {
                    log_err("zoomit record", Err(e));
                    let _ = std::fs::remove_file(&path);
                    None
                }
            }
        });
        let frame = frame_around(border).inspect_err(|e| log_err("zoomit record frame", Err(e.clone()))).ok();
        Ok(Self { stop, thread: Some(thread), done, _border: frame, gif })
    }

    /// Asks it to end. The timer fires once the file is complete.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self._border = None;
    }

    /// After the timer fired: the file in the temporary folder, and whether it is a GIF.
    pub fn finish(mut self) -> Option<(PathBuf, bool)> {
        let path = self.thread.take().and_then(|t| t.join().ok()).flatten();
        path.map(|p| (p, self.gif))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // Turned off or quitting while recording: the file is completed and stays in the temporary folder.
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        sys::unwatch_handle(self.done);
        let _ = unsafe { CloseHandle(self.done) };
    }
}

/// The name to suggest: "Recording 2025-11-02 143000.mp4", or the last one chosen, made free.
pub fn suggested_name(folder: &Path, last: &str, gif: bool, now: (u16, u16, u16, u16, u16, u16)) -> String {
    let extension = if gif { "gif" } else { "mp4" };
    let stem = Path::new(last).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if stem.is_empty() || stem == "Recording" || stem.starts_with("Recording ") {
        let (y, mo, d, h, mi, s) = now;
        return format!("Recording {y:04}-{mo:02}-{d:02} {h:02}{mi:02}{s:02}.{extension}");
    }
    let mut name = format!("{stem}.{extension}");
    for i in 1.. {
        if !folder.join(&name).exists() {
            break;
        }
        name = format!("{stem} ({i}).{extension}");
    }
    name
}

/// The `CF_HDROP` block of one file.
pub fn drop_files(path: &str) -> Vec<u8> {
    // DROPFILES: where the names start, a point, a flag and whether they are wide.
    let mut data: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    data.extend(path.encode_utf16().chain([0, 0]).flat_map(u16::to_le_bytes));
    data
}

fn copy_file(owner: HWND, path: &str) {
    const CF_HDROP: u32 = 15;
    if !sys::open_clipboard(owner) {
        return log_err("zoomit", Err("the clipboard is in use by another program"));
    }
    let data = drop_files(path);
    unsafe {
        if EmptyClipboard().is_ok()
            && let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, data.len())
        {
            std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(mem) as *mut u8, data.len());
            let _ = GlobalUnlock(mem);
            let _ = SetClipboardData(CF_HDROP, Some(HANDLE(mem.0)));
        }
        let _ = CloseClipboard();
    }
}

fn ask(last: &str, gif: bool) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
        let (name, spec) = if gif { (tr("GIF animation", "Animación GIF"), "*.gif") } else { (tr("MP4 video", "Vídeo MP4"), "*.mp4") };
        let (name, spec) = (sys::wide(name), sys::wide(spec));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
        dialog.SetDefaultExtension(if gif { w!("gif") } else { w!("mp4") })?;
        let folder = export::last_folder(last).or_else(|| {
            let videos = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).ok()?;
            let path = videos.to_string().ok();
            CoTaskMemFree(Some(videos.0 as _));
            path.map(PathBuf::from)
        });
        if let Some(folder) = &folder {
            let t = GetLocalTime();
            let name = sys::wide(&suggested_name(folder, last, gif, (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)));
            dialog.SetFileName(PCWSTR(name.as_ptr()))?;
            let folder = sys::wide(&folder.to_string_lossy());
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(folder.as_ptr()), None) {
                dialog.SetFolder(&item)?;
            }
        }
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let chosen = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = chosen.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(chosen.0 as _));
        Ok(path)
    }
}

/// Asks where to keep the recording and moves it there, on a thread of its own; `busy` is true meanwhile.
/// Cancelling discards it.
pub fn save(temporary: PathBuf, gif: bool, key: String, busy: Arc<AtomicBool>) {
    busy.store(true, Ordering::Relaxed);
    let host = sys::host().0 as isize;
    std::thread::spawn(move || {
        let run = || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
            let Some(path) = ask(Config::load(&key).text("RecordingSaveLocation"), gif)? else {
                let _ = std::fs::remove_file(&temporary);
                return Ok(());
            };
            // Another drive cannot take a move.
            std::fs::rename(&temporary, &path)
                .or_else(|_| std::fs::copy(&temporary, &path).and_then(|_| std::fs::remove_file(&temporary)))
                .map_err(|e| Error::new(E_FAIL, format!("{e}; the recording is in {}", temporary.display())))?;
            let mut config = Config::load(&key);
            config.set_text("RecordingSaveLocation", path.to_string_lossy().into_owned());
            log_err("zoomit settings", config.save(&key));
            copy_file(HWND(host as _), &path.to_string_lossy());
            Ok(())
        };
        log_err("zoomit save recording", run());
        busy.store(false, Ordering::Relaxed);
    });
}

#[cfg(test)]
mod tests {
    use super::{*, audio::*, encode::*};

    #[test]
    fn sizes_the_video_as_zoomit() {
        let screen = (1920, 1080);
        assert_eq!(output_size(screen, screen, 100), (1920, 1080));
        assert_eq!(output_size(screen, screen, 50), (960, 540));
        assert_eq!(output_size((301, 201), screen, 100), (300, 200));
        // Too small: grown, keeping its shape.
        assert_eq!(output_size((200, 100), screen, 10), (68, 34));
        assert_eq!(output_size((5000, 10), screen, 100), (1920, 34));
    }

    #[test]
    fn scales_by_averaging() {
        let from = [0x000000, 0x0000FF, 0x00FF00, 0xFF0000, 0x000000, 0x0000FF, 0x00FF00, 0xFF0000];
        let mut to = vec![];
        scale(&from, (4, 2), (2, 1), &mut to);
        assert_eq!(to, [0x00007F, 0x7F7F00]);
        scale(&from, (4, 2), (4, 2), &mut to);
        assert_eq!(to, from);
    }

    #[test]
    fn mixes_the_sources_and_fills_the_silences() {
        let track = |s: &[i16]| Track { queue: s.iter().copied().collect() };
        let mut tracks = [track(&[100, 200, 30000, -30000, 7, 7]), track(&[1, 2, 30000, -30000])];
        assert_eq!(mix(tracks.iter_mut(), 3), [101, 202, i16::MAX, i16::MIN, 7, 7]);
        assert_eq!(mix(tracks.iter_mut(), 1), [0, 0]);
        let mut stereo = [10, 20, -10, -30];
        mono(&mut stereo);
        assert_eq!(stereo, [15, 15, -20, -20]);
        assert_eq!(endpoint_id(r"\\?\SWD#MMDEVAPI#{0.0.1.00000000}.{ab}#{2eef81be-33fa-4800-9670-1cd474972c3f}"), "{0.0.1.00000000}.{ab}");
        assert_eq!(endpoint_id("{0.0.1.00000000}.{ab}"), "{0.0.1.00000000}.{ab}");
    }

    #[test]
    fn suggests_a_name() {
        let dir = std::env::temp_dir().join(format!("toysrust-zoomit-record-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = (2025, 11, 2, 14, 30, 0);
        assert_eq!(suggested_name(&dir, "", false, now), "Recording 2025-11-02 143000.mp4");
        assert_eq!(suggested_name(&dir, r"C:\v\Recording 2025-01-01 000000.mp4", true, now), "Recording 2025-11-02 143000.gif");
        std::fs::write(dir.join("Demo.mp4"), []).unwrap();
        assert_eq!(suggested_name(&dir, r"C:\v\Demo.mp4", false, now), "Demo (1).mp4");
        std::fs::remove_dir_all(dir).unwrap();
        let d = drop_files("a");
        assert_eq!((d.len(), d[0], d[16], &d[20..]), (26, 20, 1, &[b'a', 0, 0, 0, 0, 0][..]));
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("toysrust-zoomit-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Frames made up here, never the screen.
    #[test]
    fn encodes_a_video_with_sound() {
        let folder = Folder::new("mp4");
        let path = folder.0.join("v.mp4");
        let mut mp4 = Mp4::new(&path, (128, 96), 30, true).unwrap();
        let tone: Vec<i16> = (0..RATE / 30 * CHANNELS).map(|i| (i % 100) as i16 * 100).collect();
        for i in 0..30u64 {
            let picture = vec![(i as u32 * 8) << 16 | 0x40; 128 * 96];
            // Half of them repeat the one before.
            mp4.video((i % 2 == 0).then_some(&picture[..]), i as i64 * 333_333, 333_333).unwrap();
            mp4.audio(&tone, i * (RATE / 30) as u64).unwrap();
        }
        mp4.finish().unwrap();
        let file = std::fs::read(&path).unwrap();
        assert_eq!(&file[4..8], b"ftyp");
        assert!(file.windows(4).any(|w| w == b"avc1") && file.windows(4).any(|w| w == b"mp4a"), "both tracks");
        unsafe {
            use windows::Win32::{Media::MediaFoundation::*, System::Variant::VT_UI8};
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let reader = MFCreateSourceReaderFromURL(PCWSTR(sys::wide(&path.to_string_lossy()).as_ptr()), None).unwrap();
            let long = reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).unwrap();
            assert_eq!(long.Anonymous.Anonymous.vt, VT_UI8);
            let long = long.Anonymous.Anonymous.Anonymous.uhVal;
            assert!((9_000_000..12_000_000).contains(&long), "{long}");
            let kind = reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0).unwrap();
            assert_eq!(kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), 128 << 32 | 96);
            drop(reader);
            MFShutdown().unwrap();
        }
    }

    /// A second of the real screen and of what the computer plays, in a temporary folder that goes away.
    #[test]
    #[ignore = "needs a desktop: records the screen"]
    fn records_the_screen_for_a_second() {
        use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
        let folder = Folder::new("live");
        let monitor = Source::Monitor(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }.0 as isize);
        for (name, gif, area) in [("v.mp4", false, None), ("v.gif", true, Some((10, 10, 320, 200)))] {
            let path = folder.0.join(name);
            let stop = Arc::new(AtomicBool::new(false));
            let flag = stop.clone();
            let timer = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                flag.store(true, Ordering::Relaxed);
            });
            let audio = Options { system: true, ..Default::default() };
            record(monitor, area, &Settings { gif, scaling: 50, audio }, &path, &stop).unwrap();
            timer.join().unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() > 500);
        }
    }

    #[test]
    fn encodes_a_gif_that_repeats() {
        let folder = Folder::new("gif");
        let path = folder.0.join("v.gif");
        let mut gif = Gif::new(&path, (64, 48)).unwrap();
        let red = vec![0xFF0000; 64 * 48];
        gif.frame(&red, 7).unwrap();
        gif.frame(&red, 6).unwrap();
        gif.frame(&vec![0x0000FF; 64 * 48], 7).unwrap();
        gif.finish().unwrap();
        let file = std::fs::read(&path).unwrap();
        assert_eq!(&file[..6], b"GIF89a");
        assert!(file.windows(11).any(|w| w == b"NETSCAPE2.0"));
        // The two red ones are one picture of 13 hundredths.
        let delays: Vec<u16> = file.windows(8).filter(|w| w.starts_with(&[0x21, 0xF9, 4])).map(|w| u16::from_le_bytes([w[4], w[5]])).collect();
        assert_eq!(delays, [13, 7]);
        unsafe {
            use windows::Win32::Graphics::Imaging::*;
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let decoder = factory.CreateDecoderFromFilename(PCWSTR(sys::wide(&path.to_string_lossy()).as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            assert_eq!(decoder.GetFrameCount().unwrap(), 2);
        }
    }
}
