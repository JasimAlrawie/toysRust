//! MP4 (H.264 and AAC) with Media Foundation, and GIF with the Windows Imaging Component.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Imaging::*,
        Media::MediaFoundation::*,
        System::Com::{StructuredStorage::{IPropertyBag2, PROPVARIANT}, *},
    },
    core::*,
};

pub const RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;

fn wide(path: &Path) -> Vec<u16> {
    crate::sys::wide(&path.to_string_lossy())
}

fn media(major: &GUID, subtype: &GUID, numbers: &[(&GUID, u32)], pairs: &[(&GUID, u32, u32)]) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        for (key, v) in numbers {
            t.SetUINT32(*key, *v)?;
        }
        for (key, high, low) in pairs {
            t.SetUINT64(*key, (*high as u64) << 32 | *low as u64)?;
        }
        Ok(t)
    }
}

fn buffer(bytes: &[u8]) -> Result<IMFMediaBuffer> {
    unsafe {
        let b = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut to = std::ptr::null_mut();
        b.Lock(&mut to, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        b.Unlock()?;
        b.SetCurrentLength(bytes.len() as u32)?;
        Ok(b)
    }
}

/// Times and durations are in units of 100 ns. The calling thread must have COM.
pub struct Mp4 {
    writer: IMFSinkWriter,
    picture: u32,
    sound: Option<u32>,
    /// The last picture, shared by the samples that repeat it.
    last: Option<IMFMediaBuffer>,
}

impl Mp4 {
    /// Width and height must be even.
    pub fn new(path: &Path, (w, h): (u32, u32), fps: u32, sound: bool) -> Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let made = Self::open(path, (w, h), fps, sound);
            if made.is_err() {
                let _ = MFShutdown();
            }
            made
        }
    }

    unsafe fn open(path: &Path, (w, h): (u32, u32), fps: u32, sound: bool) -> Result<Self> {
        unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 2)?;
            let attributes = attributes.ok_or_else(Error::from_thread)?;
            attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            attributes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            let writer = MFCreateSinkWriterFromURL(PCWSTR(wide(path).as_ptr()), None, &attributes)?;
            let interlace = MFVideoInterlace_Progressive.0 as u32;
            // The bit rate of ZoomIt.
            let bits = (w as f64 * h as f64 * fps as f64 * 2. * 0.07) as u32;
            let pairs = [(&MF_MT_FRAME_SIZE, w, h), (&MF_MT_FRAME_RATE, fps, 1), (&MF_MT_PIXEL_ASPECT_RATIO, 1, 1)];
            let out = media(&MFMediaType_Video, &MFVideoFormat_H264, &[(&MF_MT_AVG_BITRATE, bits), (&MF_MT_INTERLACE_MODE, interlace)], &pairs)?;
            let picture = writer.AddStream(&out)?;
            // A positive stride: the first row is the top one.
            let input = media(&MFMediaType_Video, &MFVideoFormat_RGB32, &[(&MF_MT_INTERLACE_MODE, interlace), (&MF_MT_DEFAULT_STRIDE, w * 4)], &pairs)?;
            writer.SetInputMediaType(picture, &input, None)?;
            let sound = if sound {
                let numbers = |bytes| [(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE), (&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS), (&MF_MT_AUDIO_BITS_PER_SAMPLE, 16), (&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)];
                let stream = writer.AddStream(&media(&MFMediaType_Audio, &MFAudioFormat_AAC, &numbers(24_000), &[])?)?;
                let mut pcm = numbers(RATE * CHANNELS * 2).to_vec();
                pcm.push((&MF_MT_AUDIO_BLOCK_ALIGNMENT, CHANNELS * 2));
                writer.SetInputMediaType(stream, &media(&MFMediaType_Audio, &MFAudioFormat_PCM, &pcm, &[])?, None)?;
                Some(stream)
            } else {
                None
            };
            writer.BeginWriting()?;
            Ok(Self { writer, picture, sound, last: None })
        }
    }

    fn write(&self, stream: u32, data: &IMFMediaBuffer, at: i64, long: i64) -> Result<()> {
        unsafe {
            let sample = MFCreateSample()?;
            sample.AddBuffer(data)?;
            sample.SetSampleTime(at)?;
            sample.SetSampleDuration(long)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    /// A picture, or the last one again.
    pub fn video(&mut self, pixels: Option<&[u32]>, at: i64, long: i64) -> Result<()> {
        if let Some(pixels) = pixels {
            let bytes = unsafe { std::slice::from_raw_parts(pixels.as_ptr() as *const u8, pixels.len() * 4) };
            self.last = Some(buffer(bytes)?);
        }
        match &self.last {
            Some(b) => self.write(self.picture, b, at, long),
            None => Ok(()),
        }
    }

    /// Stereo samples at `RATE`, `frame` being the number of the first one.
    pub fn audio(&mut self, samples: &[i16], frame: u64) -> Result<()> {
        let Some(stream) = self.sound.filter(|_| !samples.is_empty()) else { return Ok(()) };
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let time = |frames: u64| (frames * 10_000_000 / RATE as u64) as i64;
        self.write(stream, &buffer(&bytes)?, time(frame), time(samples.len() as u64 / CHANNELS as u64))
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.writer.Finalize() }
    }
}

impl Drop for Mp4 {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

/// An animated GIF that repeats for ever. The calling thread must have COM.
pub struct Gif {
    factory: IWICImagingFactory,
    encoder: IWICBitmapEncoder,
    stream: IWICStream,
    path: std::path::PathBuf,
    size: (u32, u32),
    /// The picture not yet written and for how long it has been on screen, in hundredths of a second:
    /// repeated pictures only make it last longer.
    held: Option<(Vec<u32>, u32)>,
}

impl Gif {
    pub fn new(path: &Path, size: (u32, u32)) -> Result<Self> {
        unsafe {
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromFilename(PCWSTR(wide(path).as_ptr()), GENERIC_WRITE.0)?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatGif, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            Ok(Self { factory, encoder, stream, path: path.to_path_buf(), size, held: None })
        }
    }

    pub fn frame(&mut self, pixels: &[u32], delay: u32) -> Result<()> {
        match &mut self.held {
            Some((same, long)) if same == pixels && *long + delay <= u16::MAX as u32 => *long += delay,
            _ => {
                self.flush()?;
                self.held = Some((pixels.to_vec(), delay));
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        let Some((pixels, delay)) = self.held.take() else { return Ok(()) };
        let (w, h) = self.size;
        unsafe {
            let bytes = std::slice::from_raw_parts(pixels.as_ptr() as *const u8, pixels.len() * 4);
            let source = self.factory.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, bytes)?;
            let palette = self.factory.CreatePalette()?;
            palette.InitializeFromBitmap(&source, 256, false)?;
            let indexed = self.factory.CreateFormatConverter()?;
            indexed.Initialize(&source, &GUID_WICPixelFormat8bppIndexed, WICBitmapDitherTypeNone, &palette, 0., WICBitmapPaletteTypeCustom)?;
            let (mut frame, mut options) = (None, None::<IPropertyBag2>);
            self.encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or_else(Error::from_thread)?;
            frame.Initialize(options.as_ref())?;
            frame.SetSize(w, h)?;
            let mut format = GUID_WICPixelFormat8bppIndexed;
            frame.SetPixelFormat(&mut format)?;
            frame.SetPalette(&palette)?;
            frame.GetMetadataQueryWriter()?.SetMetadataByName(w!("/grctlext/Delay"), &PROPVARIANT::from(delay as u16))?;
            frame.WriteSource(&indexed, std::ptr::null())?;
            frame.Commit()
        }
    }

    pub fn finish(mut self) -> Result<()> {
        self.flush()?;
        unsafe { self.encoder.Commit()? };
        let Self { factory, encoder, stream, path, .. } = self;
        // The file is only closed once nothing holds the stream.
        drop((encoder, stream, factory));
        let failed = |e: std::io::Error| Error::new(E_FAIL, e.to_string());
        let written = std::fs::read(&path).map_err(failed)?;
        std::fs::write(&path, repeating(written)).map_err(failed)
    }
}

/// Adds the block that makes a GIF start again, which goes after the header and its palette.
pub fn repeating(mut gif: Vec<u8>) -> Vec<u8> {
    let Some(&flags) = gif.get(10) else { return gif };
    let palette = if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let at = (13 + palette).min(gif.len());
    let block = b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00";
    gif.splice(at..at, block.iter().copied());
    gif
}
