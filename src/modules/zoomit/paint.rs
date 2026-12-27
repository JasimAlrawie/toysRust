//! A zoomed or drawn on screen with Direct2D: the capture, the drawings in its pixels, and on top what belongs
//! to the screen. The same code draws the window, the pictures that are copied or saved and the tests.
use super::{draw::*, session::Region};
use crate::ui::gfx::import;
use std::rc::Rc;
use windows::{
    Win32::{
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM},
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

/// A picture of a screen, as 0x??RRGGBB rows from the top.
pub struct Capture {
    pub pixels: Vec<u32>,
    pub size: (u32, u32),
}

/// What to draw.
pub struct View<'a> {
    pub level: f32,
    /// Top left corner of the part of the capture that is shown.
    pub source: Pt,
    pub ops: &'a [Op],
    pub current: Option<&'a Op>,
    /// The pen, where it is.
    pub pen: Option<(Pt, Ink, f32)>,
    /// A cursor at the end of the text being typed.
    pub typing: bool,
    /// Dim the screen and outline the selection, if it has started.
    pub selecting: Option<Option<Region>>,
    pub smooth: bool,
}

impl<'a> View<'a> {
    pub fn plain(level: f32, source: Pt, ops: &'a [Op]) -> Self {
        Self { level, source, ops, current: None, pen: None, typing: false, selecting: None, smooth: true }
    }
}

fn color(rgb: (u8, u8, u8), a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: rgb.0 as f32 / 255., g: rgb.1 as f32 / 255., b: rgb.2 as f32 / 255., a }
}
fn v((x, y): Pt) -> Vector2 {
    Vector2 { x, y }
}
fn rectangle((x, y, w, h): Region) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

fn bitmap_properties(options: D2D1_BITMAP_OPTIONS, alpha: D2D1_ALPHA_MODE) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha }, dpiX: 96., dpiY: 96., bitmapOptions: options, ..Default::default() }
}

pub fn dwrite() -> Result<IDWriteFactory> {
    type Create = unsafe extern "system" fn(DWRITE_FACTORY_TYPE, *const GUID, *mut *mut std::ffi::c_void) -> HRESULT;
    unsafe {
        let mut p = std::ptr::null_mut();
        import::<Create>(w!("dwrite.dll"), s!("DWriteCreateFactory"))?(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut p).ok()?;
        Ok(IDWriteFactory::from_raw(p))
    }
}

/// Face, weight and italic.
pub type FontName = (String, i32, bool);

/// What a graphics device needs to draw a session. Made again for another device.
pub struct Painter {
    pub capture: Option<Rc<Capture>>,
    bitmap: Option<ID2D1Bitmap1>,
    /// Weak and strong blur of the capture, made when first used.
    blurred: [Option<ID2D1Bitmap1>; 2],
    dwrite: Option<IDWriteFactory>,
    font: FontName,
}

impl Painter {
    pub fn new(capture: Option<Rc<Capture>>, font: FontName) -> Self {
        Self { capture, bitmap: None, blurred: [None, None], dwrite: None, font }
    }

    /// An opaque or premultiplied picture as a bitmap of this device.
    pub(super) fn bitmap(&self, ctx: &ID2D1DeviceContext, c: &Capture) -> Result<ID2D1Bitmap1> {
        let size = D2D_SIZE_U { width: c.size.0, height: c.size.1 };
        unsafe { ctx.CreateBitmap(size, Some(c.pixels.as_ptr() as *const _), c.size.0 * 4, &bitmap_properties(D2D1_BITMAP_OPTIONS_NONE, D2D1_ALPHA_MODE_PREMULTIPLIED)) }
    }

    fn screen(&mut self, ctx: &ID2D1DeviceContext) -> Result<Option<ID2D1Bitmap1>> {
        if self.bitmap.is_none()
            && let Some(c) = &self.capture
        {
            let size = D2D_SIZE_U { width: c.size.0, height: c.size.1 };
            self.bitmap = Some(unsafe { ctx.CreateBitmap(size, Some(c.pixels.as_ptr() as *const _), c.size.0 * 4, &bitmap_properties(D2D1_BITMAP_OPTIONS_NONE, D2D1_ALPHA_MODE_IGNORE)) }?);
        }
        Ok(self.bitmap.clone())
    }

    /// The capture blurred, with GDI+'s radius of 20 or 40.
    fn blur(&mut self, ctx: &ID2D1DeviceContext, strong: bool) -> Result<Option<ID2D1Bitmap1>> {
        let slot = strong as usize;
        if self.blurred[slot].is_none() {
            let (Some(source), Some(capture)) = (self.screen(ctx)?, &self.capture) else { return Ok(None) };
            let size = D2D_SIZE_U { width: capture.size.0, height: capture.size.1 };
            unsafe {
                let target = ctx.CreateBitmap(size, None, 0, &bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_IGNORE))?;
                let effect = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                effect.SetInput(0, &source, true);
                let deviation: f32 = if strong { 40. } else { 20. } / 3.;
                effect.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &deviation.to_le_bytes())?;
                effect.SetValue(D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_PROPERTY_TYPE_ENUM, &(D2D1_BORDER_MODE_HARD.0 as u32).to_le_bytes())?;
                let before = ctx.GetTarget()?;
                let mut transform = Matrix3x2::default();
                ctx.GetTransform(&mut transform);
                ctx.SetTarget(&target);
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.Clear(None);
                ctx.DrawImage(&effect.GetOutput()?, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_COPY);
                ctx.SetTarget(&before);
                ctx.SetTransform(&transform);
                self.blurred[slot] = Some(target);
            }
        }
        Ok(self.blurred[slot].clone())
    }

    pub fn draw(&mut self, ctx: &ID2D1DeviceContext, view: &View) -> Result<()> {
        let bitmap = self.screen(ctx)?;
        let (level, at) = (view.level, view.source);
        unsafe {
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            // Without a capture the screen below shows through.
            ctx.Clear(Some(&color((0, 0, 0), if bitmap.is_some() { 1. } else { 1. / 255. })));
            ctx.SetTransform(&Matrix3x2 { m11: level, m12: 0., m21: 0., m22: level, m31: -at.0 * level, m32: -at.1 * level });
            if let (Some(bitmap), Some(c)) = (&bitmap, &self.capture) {
                let all = rectangle((0., 0., c.size.0 as f32, c.size.1 as f32));
                let how = if view.smooth { D2D1_INTERPOLATION_MODE_LINEAR } else { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR };
                ctx.DrawBitmap(bitmap, Some(&all), 1., how, None, None);
            }
        }
        let mut blank = None;
        for op in view.ops.iter().chain(view.current) {
            self.op(ctx, op, &mut blank)?;
        }
        if view.typing
            && let Some(Op::Text(t)) = view.current
        {
            self.text(ctx, t, true)?;
        }
        if let Some((at, ink, width)) = view.pen {
            self.pen(ctx, view, at, ink, width)?;
        }
        unsafe { ctx.SetTransform(&Matrix3x2::identity()) };
        if let Some(selection) = view.selecting {
            self.selection(ctx, selection)?;
        }
        Ok(())
    }

    fn brush(&self, ctx: &ID2D1DeviceContext, c: D2D1_COLOR_F) -> Result<ID2D1Brush> {
        unsafe { ctx.CreateSolidColorBrush(&c, None)?.cast() }
    }

    fn op(&mut self, ctx: &ID2D1DeviceContext, op: &Op, blank: &mut Option<bool>) -> Result<()> {
        let (ink, width) = match op {
            Op::Stroke { ink, width, .. } | Op::Shape { ink, width, .. } => (*ink, *width),
            Op::Text(t) => return self.text(ctx, t, false),
            Op::Blank { white } => {
                *blank = Some(*white);
                let paper = self.brush(ctx, color(if *white { (255, 255, 255) } else { (0, 0, 0) }, 1.))?;
                let mut transform = Matrix3x2::default();
                unsafe {
                    // The whole screen, whatever the zoom.
                    ctx.GetTransform(&mut transform);
                    ctx.SetTransform(&Matrix3x2::identity());
                    ctx.FillRectangle(&rectangle((0., 0., 100_000., 100_000.)), &paper);
                    ctx.SetTransform(&transform);
                }
                return Ok(());
            }
        };
        let brush = match ink {
            Ink::Blur { strong } => match *blank {
                // There is nothing but paper to blur.
                Some(white) => self.brush(ctx, color(if white { (255, 255, 255) } else { (0, 0, 0) }, 1.))?,
                None => match self.blur(ctx, strong)? {
                    Some(b) => unsafe { ctx.CreateBitmapBrush(&b, None, None)?.cast()? },
                    None => return Ok(()),
                },
            },
            _ => self.brush(ctx, color(ink.rgb(), 1.))?,
        };
        // A highlighter keeps the darker of the two colors, so what is below stays readable.
        let marker = matches!(ink, Ink::Highlight(_));
        let filled = !matches!(ink, Ink::Solid(_));
        unsafe {
            if marker {
                ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_MIN);
            }
            let factory: ID2D1Factory = ctx.GetFactory()?;
            let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() }, None)?;
            match op {
                Op::Stroke { points, .. } => match points[..] {
                    [p] => ctx.FillEllipse(&D2D1_ELLIPSE { point: v(p), radiusX: width / 2., radiusY: width / 2. }, &brush),
                    _ => ctx.DrawGeometry(&self.path(&factory, points, false)?, &brush, width, &round),
                },
                Op::Shape { kind, a, b, .. } => {
                    let (a, b) = (*a, *b);
                    let (x, y, w, h) = bounds(a, b);
                    // A highlighter or a blur fills the shape, out to where the outline would end.
                    let grow = width / 2.;
                    match kind {
                        Shape::Line => ctx.DrawLine(v(a), v(b), &brush, width, &round),
                        Shape::Arrow => {
                            ctx.DrawLine(v(a), v(b), &brush, width, &round);
                            let head = self.path(&factory, &arrow_head(b, a, width), true)?;
                            ctx.FillGeometry(&head, &brush, None);
                            ctx.DrawGeometry(&head, &brush, width, &round);
                        }
                        Shape::Rectangle if filled => ctx.FillRectangle(&rectangle((x - grow, y - grow, w + width, h + width)), &brush),
                        Shape::Rectangle => ctx.DrawRectangle(&rectangle((x, y, w, h)), &brush, width, &round),
                        Shape::Ellipse => {
                            let e = D2D1_ELLIPSE { point: v((x + w / 2., y + h / 2.)), radiusX: w / 2., radiusY: h / 2. };
                            if filled {
                                ctx.FillEllipse(&D2D1_ELLIPSE { radiusX: e.radiusX + grow, radiusY: e.radiusY + grow, ..e }, &brush);
                            } else {
                                ctx.DrawEllipse(&e, &brush, width, &round);
                            }
                        }
                    }
                }
                _ => {}
            }
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
        Ok(())
    }

    fn path(&self, factory: &ID2D1Factory, points: &[Pt], closed: bool) -> Result<ID2D1PathGeometry> {
        unsafe {
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(v(points[0]), if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            for p in &points[1..] {
                sink.AddLine(v(*p));
            }
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            Ok(path)
        }
    }

    pub(super) fn layout(&mut self, text: &str, size: f32) -> Result<IDWriteTextLayout> {
        if self.dwrite.is_none() {
            self.dwrite = Some(dwrite()?);
        }
        let factory = self.dwrite.as_ref().expect("just made");
        let (face, weight, italic) = &self.font;
        let style = if *italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        unsafe {
            // A line of `size`; the letters are somewhat smaller than it.
            let format = factory.CreateTextFormat(&HSTRING::from(face.as_str()), None, DWRITE_FONT_WEIGHT(*weight), style, DWRITE_FONT_STRETCH_NORMAL, size * 0.8, w!(""))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size, size * 0.8)?;
            let text: Vec<u16> = text.encode_utf16().collect();
            factory.CreateTextLayout(&text, &format, 0., 0.)
        }
    }

    /// Draws a text, or only the cursor at its end.
    fn text(&mut self, ctx: &ID2D1DeviceContext, t: &Text, cursor: bool) -> Result<()> {
        // A line that is only spaces still has a place.
        let layout = self.layout(&t.text, t.size)?;
        let rgb = t.ink.rgb();
        let brush = self.brush(ctx, color(rgb, if matches!(t.ink, Ink::Highlight(_)) { 0.5 } else { 1. }))?;
        let top = t.at.1 - t.size / 2.;
        unsafe {
            if t.right {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            if cursor {
                let (mut x, mut y, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                layout.HitTestTextPosition(t.text.encode_utf16().count() as u32, false, &mut x, &mut y, &mut hit)?;
                let width = (t.size / 16.).max(1.);
                ctx.FillRectangle(&rectangle((t.at.0 + x, top + y + t.size * 0.1, width, t.size * 0.85)), &brush);
            } else {
                ctx.DrawTextLayout(v((t.at.0, top)), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            }
        }
        Ok(())
    }

    fn pen(&self, ctx: &ID2D1DeviceContext, view: &View, at: Pt, ink: Ink, width: f32) -> Result<()> {
        let brush = self.brush(ctx, color(ink.rgb(), if matches!(ink, Ink::Highlight(_)) { 0.5 } else { 1. }))?;
        let Some(c) = &self.capture else {
            unsafe { ctx.FillEllipse(&D2D1_ELLIPSE { point: v(at), radiusX: width / 2., radiusY: width / 2. }, &brush) };
            return Ok(());
        };
        // `DrawHighlightedCursor`: a thin pen on a wide view would hardly be seen, so it gets a cross.
        let (w, h) = (c.size.0 as f32 / view.level, c.size.1 as f32 / view.level);
        unsafe {
            if width < 5. && w > width * 100. && h > width * 100. {
                ctx.DrawLine(v((at.0 - 4., at.1)), v((at.0 + 4., at.1)), &brush, width, None);
                ctx.DrawLine(v((at.0, at.1 - 4.)), v((at.0, at.1 + 4.)), &brush, width, None);
            } else {
                ctx.FillEllipse(&D2D1_ELLIPSE { point: v(at), radiusX: width / 2., radiusY: width / 2. }, &brush);
            }
        }
        Ok(())
    }

    fn selection(&self, ctx: &ID2D1DeviceContext, selection: Option<Region>) -> Result<()> {
        let shade = self.brush(ctx, color((0, 0, 0), 0.4))?;
        let white = self.brush(ctx, color((255, 255, 255), 1.))?;
        let far = 100_000.;
        unsafe {
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            match selection {
                None => ctx.FillRectangle(&rectangle((0., 0., far, far)), &shade),
                Some((x, y, w, h)) => {
                    for r in [(0., 0., far, y), (0., y + h, far, far), (0., y, x, h), (x + w, y, far, h)] {
                        ctx.FillRectangle(&rectangle(r), &shade);
                    }
                    ctx.DrawRectangle(&rectangle((x - 0.5, y - 0.5, w + 1., h + 1.)), &white, 1., None);
                }
            }
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        Ok(())
    }
}
