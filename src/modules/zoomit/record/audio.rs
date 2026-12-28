//! What is heard while recording: what the computer plays, the microphone or both, mixed into one track.
//! Only used on the recording thread.
use super::encode::{CHANNELS, RATE};
use std::collections::VecDeque;
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::*,
    },
    core::*,
};

/// The samples of one source that are not in the file yet.
#[derive(Default)]
pub struct Track {
    pub queue: VecDeque<i16>,
}

/// `frames` stereo frames with every source added; what a source has not delivered is silence.
pub fn mix<'a>(tracks: impl Iterator<Item = &'a mut Track>, frames: usize) -> Vec<i16> {
    let mut out = vec![0i16; frames * CHANNELS as usize];
    for track in tracks {
        let have = out.len().min(track.queue.len());
        for (to, from) in out.iter_mut().zip(track.queue.drain(..have)) {
            *to = to.saturating_add(from);
        }
        // A device that runs faster than the clock must not get further and further behind.
        let most = (RATE * CHANNELS) as usize;
        if track.queue.len() > most {
            track.queue.drain(..track.queue.len() - most);
        }
    }
    out
}

/// Both channels become their average.
pub fn mono(samples: &mut [i16]) {
    for [l, r] in samples.as_chunks_mut::<2>().0 {
        *l = ((*l as i32 + *r as i32) / 2) as i16;
        *r = *l;
    }
}

/// The id of the audio device in what ZoomIt's settings keep, which is the id of the WinRT device:
/// `\\?\SWD#MMDEVAPI#{0.0.1…}.{guid}#{class}`.
pub fn endpoint_id(stored: &str) -> &str {
    match stored.split_once("MMDEVAPI#") {
        Some((_, rest)) => rest.split('#').next().unwrap_or(rest),
        None => stored,
    }
}

struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    track: Track,
    mono: bool,
}

impl Source {
    /// `loopback`: what an output device plays. Otherwise what an input device hears.
    fn new(devices: &IMMDeviceEnumerator, loopback: bool, id: &str, mono: bool) -> Result<Self> {
        unsafe {
            let flow = if loopback { eRender } else { eCapture };
            let chosen = (!id.is_empty()).then(|| devices.GetDevice(PCWSTR(crate::sys::wide(endpoint_id(id)).as_ptr())));
            // A chosen microphone that is gone leaves the default one.
            let device = match chosen {
                Some(Ok(d)) => d,
                _ => devices.GetDefaultAudioEndpoint(flow, eConsole)?,
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: CHANNELS as u16,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * CHANNELS * 2,
                nBlockAlign: CHANNELS as u16 * 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let convert = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            let flags = if loopback { convert | AUDCLNT_STREAMFLAGS_LOOPBACK } else { convert };
            // A second of buffer.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &format, None)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, track: Track::default(), mono })
        }
    }

    fn read(&mut self) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let count = (frames * CHANNELS) as usize;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    self.track.queue.extend(std::iter::repeat_n(0, count));
                } else {
                    let mut samples = std::slice::from_raw_parts(data as *const i16, count).to_vec();
                    if self.mono {
                        mono(&mut samples);
                    }
                    self.track.queue.extend(samples);
                }
                self.capture.ReleaseBuffer(frames)?;
            }
            Ok(())
        }
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

#[derive(Clone, Default)]
pub struct Options {
    pub system: bool,
    pub microphone: bool,
    pub mono: bool,
    pub device: String,
}

pub struct Mixer {
    sources: Vec<Source>,
    /// Frames already given.
    pub written: u64,
}

impl Mixer {
    /// None if nothing is to be heard, or no device can be opened.
    pub fn new(o: &Options) -> Option<Self> {
        if !o.system && !o.microphone {
            return None;
        }
        let devices: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
        let mut sources = vec![];
        let mut add = |wanted: bool, loopback: bool, id: &str, mono: bool| {
            if wanted {
                match Source::new(&devices, loopback, id, mono) {
                    Ok(s) => sources.push(s),
                    Err(e) => crate::app::log_err("zoomit record sound", Err(e)),
                }
            }
        };
        add(o.system, true, "", false);
        add(o.microphone, false, &o.device, o.mono);
        (!sources.is_empty()).then_some(Self { sources, written: 0 })
    }

    /// The samples up to `frame`, and the number of the first one.
    pub fn until(&mut self, frame: u64) -> (Vec<i16>, u64) {
        for s in &mut self.sources {
            if let Err(e) = s.read() {
                crate::app::log_err("zoomit record sound", Err(e));
            }
        }
        let (from, n) = (self.written, frame.saturating_sub(self.written));
        self.written += n;
        (mix(self.sources.iter_mut().map(|s| &mut s.track), n as usize), from)
    }
}
