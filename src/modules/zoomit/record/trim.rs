//! The trim dialog of a recording: where it starts and ends, seen in a preview. The window is a
//! process of its own (`toysrust --zoomit-trim FILE`), because a process has one window of ours; it
//! prints the two times chosen, and the recording's thread then writes the trimmed video.
use crate::{
    app::{log_err, tr},
    peek::host::Host,
    sys,
    ui::{gfx::*, theme::{Mode, Theme}, widgets::{Kind, Span}, window, *},
};
use std::{cell::RefCell, path::{Path, PathBuf}, rc::Rc};
use windows::{
    Media::{MediaProperties::MediaEncodingProfile, Transcoding::MediaTranscoder},
    Storage::StorageFile,
    Win32::{Foundation::*, Graphics::Gdi::ClientToScreen, UI::WindowsAndMessaging::HICON},
    core::*,
};

pub const FLAG: &str = "--zoomit-trim";
const SIZE: (f32, f32) = (720., 540.);
/// What is left of a video is never shorter.
const SHORTEST: f64 = 0.1;

/// Writes the part of `from` between the two times, in seconds, into `to`.
pub fn cut(from: &Path, to: &Path, (start, end): (f64, f64)) -> Result<()> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    std::fs::write(to, []).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    let target = StorageFile::GetFileFromPathAsync(&HSTRING::from(to))?.join()?;
    // The same size, rate and sound as the recording.
    let profile = MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?;
    let transcoder = MediaTranscoder::new()?;
    let time = |s: f64| windows::Foundation::TimeSpan { duration: (s * 1e7) as i64 };
    transcoder.SetTrimStartTime(time(start))?;
    transcoder.SetTrimStopTime(time(end))?;
    let prepared = transcoder.PrepareFileTranscodeAsync(&source, &target, &profile)?.join()?;
    if !prepared.CanTranscode()? {
        return Err(E_FAIL.into());
    }
    prepared.TranscodeAsync()?.join()
}

/// Asks what to keep of `video`; None if the window is closed without trimming. Runs the window in
/// another process and waits for it.
pub fn ask(video: &Path) -> Option<(f64, f64)> {
    let exe = std::env::current_exe().ok()?;
    let out = std::process::Command::new(exe).arg(FLAG).arg(video).output().ok()?;
    parse(&String::from_utf8_lossy(&out.stdout))
}

fn parse(said: &str) -> Option<(f64, f64)> {
    let mut words = said.split_whitespace().map(str::parse::<f64>);
    let (start, end) = (words.next()?.ok()?, words.next()?.ok()?);
    (start >= 0. && end > start).then_some((start, end))
}

/// `1:05.2`
fn clock(s: f64) -> String {
    let tenths = (s.max(0.) * 10.).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

struct Trim {
    path: PathBuf,
    /// The video, once the window is there.
    host: Rc<RefCell<Option<Host>>>,
    asked: bool,
    start: f64,
    end: Option<f64>,
}

impl View for Trim {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        let area = rect(16., window::CAPTION, w - 32., h - window::CAPTION - 176.);
        ui.fill(area, 0., crate::settings::Argb::rgb(0));
        ui.say(tr("Trim video", "Recortar vídeo"), STRONG, 16., window::CAPTION / 2., w - 200., ui.th.ink);
        ui.caption_buttons();
        let screen = {
            let mut at = POINT { x: (area.x * ui.scale) as i32, y: (area.y * ui.scale) as i32 };
            let _ = unsafe { ClientToScreen(sys::host(), &mut at) };
            RECT { left: at.x, top: at.y, right: at.x + (area.w * ui.scale) as i32, bottom: at.y + (area.h * ui.scale) as i32 }
        };
        let (host, path, first) = (self.host.clone(), self.path.clone(), !std::mem::replace(&mut self.asked, true));
        // Making and moving it sends messages that paint again, so it waits for the paint to end.
        ui.after.push(Box::new(move || {
            if first {
                match Host::video(sys::host(), &path) {
                    Ok(mut h) => {
                        h.place(screen);
                        *host.borrow_mut() = Some(h);
                    }
                    Err(e) => log_err("show the recording", Err(e)),
                }
            } else if let Ok(mut h) = host.try_borrow_mut()
                && let Some(h) = h.as_mut()
            {
                h.place(screen);
            }
        }));
        let host = self.host.clone();
        let host = host.try_borrow().ok();
        let player = host.as_ref().and_then(|h| h.as_ref()?.video.as_ref());
        let (at, length) = player.map_or((0., 0.), |p| p.times());
        if length > 0. && self.end.is_none() {
            self.end = Some(length);
        }
        let end = self.end.unwrap_or(0.);
        // Playing stays inside what is kept.
        if let Some(p) = player
            && p.playing()
        {
            if at >= end {
                p.toggle();
                p.seek(self.start);
            }
            ui.wake_at(ui.now + 100.);
        } else if self.end.is_none() {
            ui.wake_at(ui.now + 100.);
        }
        let span = Span { min: 0., max: length.max(SHORTEST), step: 0.1 };
        let mut y = area.y + area.h + 12.;
        for (n, label) in [tr("Start", "Inicio"), tr("End", "Fin")].into_iter().enumerate() {
            let value = if n == 0 { self.start } else { end };
            ui.say(label, BODY, 16., y + 16., 90., ui.th.ink);
            ui.label = (label.into(), String::new());
            let moved = ui.slider(id_of(1, ("end", n)), rect(110., y, w - 220., 32.), value, Span { ..span }, length > 0.);
            ui.label = Default::default();
            ui.say(&clock(value), BODY, w - 96., y + 16., 80., ui.th.ink2);
            if let Some(v) = moved {
                if n == 0 {
                    self.start = v.min(end - SHORTEST).max(0.);
                } else {
                    self.end = Some(v.max(self.start + SHORTEST));
                }
                if let Some(p) = player {
                    p.seek(if n == 0 { self.start } else { v });
                }
            }
            y += 36.;
        }
        let playing = player.is_some_and(|p| p.playing());
        let label = if playing { tr("Pause", "Pausar") } else { tr("Play", "Reproducir") };
        y += 16.;
        if ui.button(id_of(1, "play"), rect(16., y, 120., 32.), label, None, Kind::Standard, player.is_some())
            && let Some(p) = player
        {
            if !playing && (at < self.start || at >= end - SHORTEST) {
                p.seek(self.start);
            }
            p.toggle();
            ui.wake_at(ui.now + 100.);
        }
        ui.say(&format!("{} / {}", clock(at), clock(length)), BODY, 148., y + 16., 200., ui.th.ink2);
        if ui.button(id_of(1, "trim"), rect(w - 264., y, 120., 32.), tr("Trim", "Recortar"), None, Kind::Accent, length > 0.) {
            println!("{} {}", self.start, end);
            ui.close = true;
        }
        if ui.button(id_of(1, "cancel"), rect(w - 136., y, 120., 32.), tr("Cancel", "Cancelar"), None, Kind::Standard, true) {
            ui.close = true;
        }
    }

    fn notice(&mut self, _: &mut Ui, n: Notice) {
        if let Notice::Closing = n {
            drop(self.host.try_borrow_mut().map(|mut h| h.take()));
        }
    }
}

/// The dialog's process.
pub fn run(video: PathBuf, icon: HICON) -> Result<()> {
    let options = window::Options { class: w!("ToysRust.ZoomItTrim"), title: tr("Trim video", "Recortar vídeo").into(), size: SIZE, min: (560., 420.), icon, flyout: None, hidden: false, signal: None, on_signal: |_| {} };
    let view = Trim { path: video, host: Default::default(), asked: false, start: 0., end: None };
    window::run(options, Theme::load(Mode::System), Box::new(view))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_and_writes_times() {
        assert_eq!(parse("1.5 4\r\n"), Some((1.5, 4.)));
        assert_eq!((parse(""), parse("4 1"), parse("x 2")), (None, None, None));
        assert_eq!((clock(0.), clock(65.24)), ("0:00.0".to_string(), "1:05.2".to_string()));
    }
}
