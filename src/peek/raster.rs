//! Pictures as pixels: WIC, PDF pages and SVG drawings. It depends on nothing else of the program,
//! so that the File Explorer add-ons (`explorer/`) are built from this same file.
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Win32::Graphics::DirectWrite::*,
    Storage::Streams::{DataReader, InMemoryRandomAccessStream},
    Win32::{
        Graphics::{Direct2D::{Common::*, *}, Imaging::*},
        System::Com::*,
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};
use super::markdown::Span;
use windows_numerics::Matrix3x2;

/// Premultiplied BGRA rows, top down.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

pub fn pixels(factory: &IWICImagingFactory, source: &IWICBitmapSource) -> Result<Pixels> {
    unsafe {
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let (mut width, mut height) = (0, 0);
        converter.GetSize(&mut width, &mut height)?;
        let mut data = vec![0; (width * height * 4) as usize];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut data)?;
        Ok(Pixels { width, height, data })
    }
}

/// Draws one page of a PDF `width` pixels wide.
pub fn page(document: &PdfDocument, index: usize, width: u32) -> Result<Pixels> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let stream = InMemoryRandomAccessStream::new()?;
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(width.clamp(1, 4096))?;
    document.GetPage(index as u32)?.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    let factory = wic()?;
    unsafe {
        let memory = factory.CreateStream()?;
        memory.InitializeFromMemory(&bytes)?;
        let decoder = factory.CreateDecoderFromStream(&memory, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        pixels(&factory, &decoder.GetFrame(0)?.cast()?)
    }
}

/// Draws an SVG of natural size `size` into `at`. Direct2D leaves out text elements and scripts.
/// A drawing that cannot be read draws nothing and returns false.
pub unsafe fn draw_svg(ctx: &ID2D1DeviceContext, data: &[u8], size: (f32, f32), at: D2D_RECT_F) -> Result<bool> {
    unsafe {
        let Some(stream) = SHCreateMemStream(Some(data)) else { return Ok(false) };
        let ctx: ID2D1DeviceContext5 = ctx.cast()?;
        let Ok(document) = ctx.CreateSvgDocument(&stream, D2D_SIZE_F { width: size.0, height: size.1 }) else { return Ok(false) };
        let mut before = Matrix3x2::default();
        ctx.GetTransform(&mut before);
        ctx.SetTransform(&(Matrix3x2 { m11: (at.right - at.left) / size.0, m12: 0., m21: 0., m22: (at.bottom - at.top) / size.1, m31: at.left, m32: at.top } * before));
        ctx.DrawSvgDocument(&document);
        ctx.SetTransform(&before);
        Ok(true)
    }
}

/// The layout of text with emphasis, code and links, wrapped at `width`, and its measures.
pub fn rich(factory: &IDWriteFactory, text: &str, spans: &[Span], size: f32, weight: i32, width: f32) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let format = factory.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
        let layout = factory.CreateTextLayout(&text, &format, width.max(1.), 1e6)?;
        for s in spans {
            let range = DWRITE_TEXT_RANGE { startPosition: s.start as u32, length: (s.end - s.start) as u32 };
            if s.bold {
                layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
            }
            if s.italic {
                layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
            }
            if s.code {
                layout.SetFontFamilyName(w!("Consolas"), range)?;
            }
            layout.SetStrikethrough(s.strike, range)?;
            layout.SetUnderline(s.link.is_some(), range)?;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        Ok((layout, m))
    }
}
