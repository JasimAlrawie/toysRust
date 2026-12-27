//! The Direct2D drawing that the toolkit does not do: pictures of any size, SVG and text in
//! several colours and styles.
use super::{highlight::Token, markdown::Span, shell::Pixels};
use crate::{settings::Argb, ui::{Ui, gfx::{Layout, Rect}}};
use std::{cell::RefCell, rc::Rc};
use windows::{
    Win32::{
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM},
        UI::Shell::SHCreateMemStream,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

fn colour(c: Argb) -> D2D1_COLOR_F {
    let f = |v: u8| v as f32 / 255.;
    D2D1_COLOR_F { r: f(c.r), g: f(c.g), b: f(c.b), a: f(c.a) }
}

fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() }
}

/// A picture kept on the graphics card between paints.
pub struct Picture {
    pub pixels: Pixels,
    /// With the device it belongs to.
    bitmap: RefCell<Option<(usize, ID2D1Bitmap)>>,
}

impl Picture {
    pub fn new(pixels: Pixels) -> Rc<Picture> {
        Rc::new(Picture { pixels, bitmap: RefCell::new(None) })
    }
}

pub fn picture(ui: &mut Ui, r: Rect, picture: &Rc<Picture>) {
    let picture = picture.clone();
    // Enlarged a lot, the pixels are what one wants to see.
    let sharp = r.w * ui.scale > picture.pixels.width as f32 * 4.;
    ui.custom(r, move |ctx| unsafe {
        let device = ctx.as_raw() as usize;
        let mut kept = picture.bitmap.borrow_mut();
        if kept.as_ref().is_none_or(|k| k.0 != device) {
            let p = &picture.pixels;
            let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
            let target: ID2D1RenderTarget = ctx.cast()?;
            *kept = Some((device, target.CreateBitmap(D2D_SIZE_U { width: p.width, height: p.height }, Some(p.data.as_ptr() as *const _), p.width * 4, &props)?));
        }
        let mode = if sharp { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
        ctx.DrawBitmap(&kept.as_ref().unwrap().1, Some(&d2d(r)), 1., mode, None, None);
        Ok(())
    });
}

/// Draws an SVG of natural size `size` filling `r`. Direct2D leaves out text elements and scripts.
pub fn svg(ui: &mut Ui, r: Rect, data: &Rc<Vec<u8>>, size: (f32, f32)) {
    let data = data.clone();
    ui.custom(r, move |ctx| unsafe {
        let Some(stream) = SHCreateMemStream(Some(&data)) else { return Ok(()) };
        let ctx: ID2D1DeviceContext5 = ctx.cast()?;
        // A drawing that cannot be read leaves its place empty.
        let Ok(document) = ctx.CreateSvgDocument(&stream, D2D_SIZE_F { width: size.0, height: size.1 }) else { return Ok(()) };
        let mut before = Matrix3x2::default();
        ctx.GetTransform(&mut before);
        let k = r.w / size.0;
        ctx.SetTransform(&(Matrix3x2 { m11: k, m12: 0., m21: 0., m22: r.h / size.1, m31: r.x, m32: r.y } * before));
        ctx.DrawSvgDocument(&document);
        ctx.SetTransform(&before);
        Ok(())
    });
}

pub fn token_colour(t: Token, dark: bool) -> Argb {
    Argb::rgb(match (t, dark) {
        (Token::Comment, true) => 0x6A9955,
        (Token::Comment, false) => 0x008000,
        (Token::Text, true) => 0xCE9178,
        (Token::Text, false) => 0xA31515,
        (Token::Number, true) => 0xB5CEA8,
        (Token::Number, false) => 0x098658,
        (Token::Keyword, true) => 0x569CD6,
        (Token::Keyword, false) => 0x0000FF,
        (Token::Name, true) => 0xDCDCAA,
        (Token::Name, false) => 0x795E26,
    })
}

/// A layout drawn with some of its ranges, in UTF-16 units, in other colours.
pub fn coloured(ui: &mut Ui, r: Rect, layout: Rc<Layout>, ink: Argb, ranges: Vec<(u32, u32, Argb)>) {
    ui.custom(r, move |ctx| unsafe {
        let brush = ctx.CreateSolidColorBrush(&colour(ink), None)?;
        // The layout may be remembered from a paint with other colours.
        layout.raw.SetDrawingEffect(None::<&IUnknown>, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
        for &(start, length, c) in &ranges {
            let paint = ctx.CreateSolidColorBrush(&colour(c), None)?;
            layout.raw.SetDrawingEffect(&paint, DWRITE_TEXT_RANGE { startPosition: start, length })?;
        }
        ctx.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &layout.raw, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        Ok(())
    });
}

/// Text with emphasis, code and links, wrapped at `width`.
pub fn rich(ui: &Ui, text: &str, spans: &[Span], size: f32, weight: i32, width: f32) -> Result<Rc<Layout>> {
    let factory = ui.text.factory();
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let format = factory.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
        let raw = factory.CreateTextLayout(&text, &format, width.max(1.), 1e6)?;
        for s in spans {
            let range = DWRITE_TEXT_RANGE { startPosition: s.start as u32, length: (s.end - s.start) as u32 };
            if s.bold {
                raw.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)?;
            }
            if s.italic {
                raw.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
            }
            if s.code {
                raw.SetFontFamilyName(w!("Consolas"), range)?;
            }
            raw.SetStrikethrough(s.strike, range)?;
            raw.SetUnderline(s.link.is_some(), range)?;
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        raw.GetMetrics(&mut m)?;
        Ok(Rc::new(Layout { w: m.widthIncludingTrailingWhitespace.ceil(), h: m.height, raw, cut: false }))
    }
}

/// The position in the text under a point of the layout, if there is text there.
pub fn position_at(layout: &Layout, x: f32, y: f32) -> Option<u32> {
    let (mut trailing, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
    unsafe { layout.raw.HitTestPoint(x, y, &mut trailing, &mut inside, &mut m) }.ok()?;
    inside.as_bool().then_some(m.textPosition)
}
