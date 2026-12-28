//! The pictures Explorer shows instead of the icons, and what they and the previews share.
use crate::{
    formats::{self, Embedded},
    ids::What,
    peek::{kind, raster::{self, Pixels}},
    settings::Settings,
};
use std::{io::{BufReader, Read}, sync::OnceLock};
use windows::{
    Data::Pdf::PdfDocument,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{E_FAIL, E_OUTOFMEMORY},
        Graphics::{Direct2D::{Common::*, *}, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Imaging::*},
        System::Com::*,
    },
    core::*,
};

/// Explorer asks for much less; PowerToys refuses more than this.
const LARGEST_ASKED: u32 = 10_000;
const LARGEST_MADE: u32 = 2048;
pub const SVG_LIMIT: u64 = 50 << 20;
pub const FILE_LIMIT: u64 = 256 << 20;

/// The whole of a file, unless it is larger than `most`.
pub fn all(reader: impl Read, most: u64) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    reader.take(most + 1).read_to_end(&mut bytes).map_err(|_| Error::from(E_FAIL))?;
    if bytes.len() as u64 > most {
        return Err(E_OUTOFMEMORY.into());
    }
    Ok(bytes)
}

/// Grows or shrinks to `width` × `height`.
fn scale(picture: &Pixels, width: u32, height: u32) -> Result<Pixels> {
    let factory = raster::wic()?;
    unsafe {
        let source = factory.CreateBitmapFromMemory(picture.width, picture.height, &GUID_WICPixelFormat32bppPBGRA, picture.width * 4, &picture.data)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&source, width, height, WICBitmapInterpolationModeFant)?;
        raster::pixels(&factory, &scaler.cast()?)
    }
}

/// The size of `w` × `h` that fills a square of `side` in its longer dimension.
pub fn fill(w: f32, h: f32, side: u32) -> (u32, u32) {
    let k = side as f32 / w.max(h).max(1e-3);
    (((w * k).round() as u32).clamp(1, side), ((h * k).round() as u32).clamp(1, side))
}

/// A PNG, JPEG or the like held in memory, not larger than 8192 pixels.
pub fn decode(bytes: &[u8]) -> Result<Pixels> {
    let factory = raster::wic()?;
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if width.max(height) > 8192 {
            return Err(E_OUTOFMEMORY.into());
        }
        raster::pixels(&factory, &frame.cast()?)
    }
}

pub fn embedded(picture: Embedded) -> Result<Pixels> {
    match picture {
        Embedded::Image(bytes) => decode(&bytes),
        Embedded::Qoi(bytes) => formats::qoi(&bytes).ok_or_else(|| E_FAIL.into()),
    }
}

pub fn d2d() -> Result<ID2D1Factory1> {
    // Factories are free threaded when asked to be, and costly enough to keep.
    static FACTORY: OnceLock<Option<ID2D1Factory1>> = OnceLock::new();
    FACTORY.get_or_init(|| unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None) }.ok()).clone().ok_or_else(|| E_FAIL.into())
}

/// The natural size of a drawing.
pub fn svg_size(data: &[u8]) -> (f32, f32) {
    kind::decode_text(data).and_then(|t| kind::svg_size(&t)).unwrap_or((512., 512.))
}

/// A drawing of `size` as pixels of `width` × `height`, on nothing.
pub fn svg(data: &[u8], size: (f32, f32), width: u32, height: u32) -> Result<Pixels> {
    let factory = raster::wic()?;
    unsafe {
        let bitmap = factory.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., ..Default::default() };
        let target = d2d()?.CreateWicBitmapRenderTarget(&bitmap, &props)?;
        let context: ID2D1DeviceContext = target.cast()?;
        context.BeginDraw();
        context.Clear(None);
        let drawn = raster::draw_svg(&context, data, size, D2D_RECT_F { left: 0., top: 0., right: width as f32, bottom: height as f32 });
        context.EndDraw(None, None)?;
        if !drawn? {
            return Err(E_FAIL.into());
        }
        raster::pixels(&factory, &bitmap.cast()?)
    }
}

/// Opens a PDF held in memory. Runs on a thread of its own, as waiting for it would block a thread
/// that has a window.
pub fn pdf(data: Vec<u8>) -> Result<PdfDocument> {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(&data)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        PdfDocument::LoadFromStreamAsync(&stream)?.join()
    })
    .join()
    .unwrap_or_else(|_| Err(E_FAIL.into()))
}

pub fn pdf_page(document: &PdfDocument, index: usize, width: u32) -> Result<Pixels> {
    let document = document.clone();
    std::thread::spawn(move || raster::page(&document, index, width)).join().unwrap_or_else(|_| Err(E_FAIL.into()))
}

/// The thumbnail of a file for a square of `cx` pixels.
pub fn make(what: What, file: impl Read, cx: u32, settings: &Settings) -> Result<Pixels> {
    if cx == 0 || cx > LARGEST_ASKED {
        return Err(E_FAIL.into());
    }
    let cx = cx.min(LARGEST_MADE);
    let fitted = |p: Pixels| {
        let (w, h) = fill(p.width as f32, p.height as f32, cx);
        if (w, h) == (p.width, p.height) { Ok(p) } else { scale(&p, w, h) }
    };
    let nothing = || Error::from(E_FAIL);
    match what {
        What::Svg => {
            let data = all(file, SVG_LIMIT)?;
            let size = svg_size(&data);
            let (w, h) = fill(size.0, size.1, cx);
            svg(&data, size, w, h)
        }
        What::Pdf => {
            let document = pdf(all(file, FILE_LIMIT)?)?;
            let size = document.GetPage(0)?.Size()?;
            pdf_page(&document, 0, fill(size.Width, size.Height, cx).0)
        }
        What::Qoi => fitted(formats::qoi(&all(file, FILE_LIMIT)?).ok_or_else(nothing)?),
        What::Gcode => fitted(embedded(formats::gcode(BufReader::new(file)).ok_or_else(nothing)?)?),
        What::Bgcode => fitted(embedded(formats::bgcode(BufReader::new(file)).ok_or_else(nothing)?)?),
        What::Stl => {
            let triangles = formats::stl(&all(file, FILE_LIMIT)?);
            formats::render_stl(&triangles, cx, settings.stl_color()).ok_or_else(nothing)
        }
        What::Markdown | What::Code => Err(nothing()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_a_square() {
        assert_eq!(fill(20., 10., 256), (256, 128));
        assert_eq!(fill(1000., 4000., 100), (25, 100));
        assert_eq!(fill(0., 0., 8), (1, 1));
        assert!(all(&b"abc"[..], 2).is_err() && all(&b"ab"[..], 2).unwrap() == b"ab");
    }
}
