//! What a preview shows: it is laid out for a width and drawn scrolled on any Direct2D target.
use crate::{
    formats,
    ids::What,
    peek::{highlight::{self, Language, State}, kind, markdown::{self, Block, Rich}, raster::{self, Pixels}},
    settings::Settings,
    thumbnail,
};
use std::{cell::RefCell, fs::File, io::BufReader, path::{Path, PathBuf}};
use windows::{
    Data::Pdf::PdfDocument,
    Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM},
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};

const MARKDOWN_LIMIT: u64 = 5 << 20;
/// As PowerToys, which says so below them.
const PDF_PAGES: u32 = 10;
const MARGIN: f32 = 16.;

struct Code {
    lines: Vec<String>,
    language: Option<&'static Language>,
    /// What is open at the start of each line.
    states: Vec<State>,
    widest: usize,
    wrap: bool,
    font: f32,
    /// Pieces of lines shown on each row, for the width in columns they were broken at.
    rows: (usize, Vec<(usize, usize, usize)>),
    column: f32,
}

enum Content {
    Message(String),
    /// A picture at its own size, shrunk if it does not fit.
    Picture(Image),
    Svg { data: Vec<u8>, size: (f32, f32), made: Option<Image> },
    Markdown { blocks: Vec<Block>, folder: PathBuf, local_images: bool },
    Pdf { document: PdfDocument, more: bool },
    Code(Box<Code>),
}

/// Pixels and, once drawn, their bitmap on the target.
struct Image {
    pixels: Pixels,
    bitmap: RefCell<Option<ID2D1Bitmap>>,
}

impl Image {
    fn new(pixels: Pixels) -> Image {
        Image { pixels, bitmap: RefCell::new(None) }
    }
}

struct Box_ {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Box_ {
    Box_ { x, y, w, h }
}

impl Box_ {
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// One thing to draw, placed from the top left corner of the document.
enum Piece {
    Text { at: Box_, layout: IDWriteTextLayout, ink: u32, links: Vec<(u32, u32, String)>, colours: Vec<(u32, u32, u32)> },
    Fill { at: Box_, color: u32 },
    Image { at: Box_, image: Image },
    /// A page of the PDF, made when it first comes into view.
    Page { at: Box_, index: usize, made: RefCell<Option<Image>> },
}

impl Piece {
    fn at(&self) -> &Box_ {
        match self {
            Piece::Text { at, .. } | Piece::Fill { at, .. } | Piece::Image { at, .. } | Piece::Page { at, .. } => at,
        }
    }
}

struct Theme {
    paper: u32,
    ink: u32,
    quiet: u32,
    line: u32,
    block: u32,
    link: u32,
}

fn theme(dark: bool) -> Theme {
    if dark {
        Theme { paper: 0x1E1E1E, ink: 0xD4D4D4, quiet: 0x9A9A9A, line: 0x444444, block: 0x2B2B2B, link: 0x4CA6FF }
    } else {
        Theme { paper: 0xFFFFFF, ink: 0x1E1E1E, quiet: 0x646464, line: 0xD0D0D0, block: 0xF3F3F3, link: 0x0067C0 }
    }
}

fn colour(rgb: u32) -> D2D1_COLOR_F {
    let f = |shift: u32| (rgb >> shift & 255) as f32 / 255.;
    D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a: 1. }
}

fn write_factory() -> Result<IDWriteFactory> {
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

/// Text in one style, wrapped at `width`, and its height and width.
fn plain(text: &str, font: PCWSTR, size: f32, width: f32, wrap: bool) -> Result<(IDWriteTextLayout, f32, f32)> {
    let factory = write_factory()?;
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let format = factory.CreateTextFormat(font, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
        format.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
        let layout = factory.CreateTextLayout(&text, &format, width.max(1.), 1e6)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        Ok((layout, m.height, m.widthIncludingTrailingWhitespace))
    }
}

/// One element per line, indented; an element with only text stays on its line. None if the tags do
/// not close, so that what is not XML is shown as it is.
fn format_xml(text: &str) -> Option<String> {
    let mut pieces = vec![];
    let mut rest = text.trim();
    while !rest.is_empty() {
        let end = if rest.starts_with("<!--") {
            rest.find("-->")? + 3
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>")? + 3
        } else if rest.starts_with('<') {
            // A > inside quotes does not end the tag.
            let mut quote = None;
            rest.char_indices().find(|&(_, c)| {
                match quote {
                    Some(q) if q == c => quote = None,
                    None if c == '"' || c == '\'' => quote = Some(c),
                    None => return c == '>',
                    _ => {}
                }
                false
            })?.0 + 1
        } else {
            rest.find('<').unwrap_or(rest.len())
        };
        pieces.push(rest[..end].trim());
        rest = rest[end..].trim_start();
    }
    let opens = |p: &str| p.starts_with('<') && !p.starts_with("</") && !p.starts_with("<!") && !p.starts_with("<?") && !p.ends_with("/>");
    let (mut out, mut depth, mut i) = (String::new(), 0usize, 0);
    while i < pieces.len() {
        let piece = pieces[i];
        if piece.starts_with("</") {
            depth = depth.checked_sub(1)?;
        }
        out += &"  ".repeat(depth.min(64));
        out += piece;
        if opens(piece) {
            match (pieces.get(i + 1), pieces.get(i + 2)) {
                (Some(end), _) if end.starts_with("</") => {
                    out += end;
                    i += 1;
                }
                (Some(inside), Some(end)) if !inside.starts_with('<') && end.starts_with("</") => {
                    out += inside;
                    out += end;
                    i += 2;
                }
                _ => depth += 1,
            }
        }
        out.push('\n');
        i += 1;
    }
    (depth == 0).then_some(out)
}

/// A picture named in a Markdown file may only come from its folder or below: anything else could
/// tell a server that the file was looked at.
fn local(folder: &Path, source: &str) -> Option<PathBuf> {
    let source = source.replace("%20", " ");
    let inside = !source.contains(':') && !source.starts_with(['/', '\\']) && source.split(['/', '\\']).all(|part| part != "..");
    inside.then(|| folder.join(source)).filter(|p| p.is_file())
}

pub struct View {
    content: Content,
    /// Said in a strip above the content.
    notice: Option<String>,
    pieces: Vec<Piece>,
    /// Width, height of the view it was laid out for.
    room: (f32, f32),
    /// Width and height of everything, which scrolls if it is larger than the view.
    pub size: (f32, f32),
    scale: f32,
    dark: bool,
    background: (u32, u32),
}

impl View {
    /// Reads the file. What goes wrong is told in the view.
    pub fn open(what: What, path: &Path, settings: &Settings) -> View {
        let paper = theme(settings.dark).paper;
        let mut view = View { content: Content::Message(String::new()), notice: None, pieces: vec![], room: (0., 0.), size: (0., 0.), scale: 1., dark: settings.dark, background: (paper, paper) };
        view.content = view.read(what, path, settings).unwrap_or_else(|_| Content::Message(settings.tr("This file cannot be previewed.", "No se puede mostrar la vista previa de este archivo.").into()));
        view
    }

    fn read(&mut self, what: What, path: &Path, settings: &Settings) -> Result<Content> {
        let failed = || Error::from(windows::Win32::Foundation::E_FAIL);
        let file = || File::open(path).map_err(|_| failed());
        let whole = |most| thumbnail::all(file()?, most);
        let no_picture = |settings: &Settings| Content::Message(settings.tr("This file has no embedded thumbnail to show.", "Este archivo no lleva ninguna miniatura que mostrar.").into());
        Ok(match what {
            What::Qoi => Content::Picture(Image::new(formats::qoi(&whole(thumbnail::FILE_LIMIT)?).ok_or_else(failed)?)),
            What::Gcode => match formats::gcode(BufReader::new(file()?)) {
                Some(found) => Content::Picture(Image::new(thumbnail::embedded(found)?)),
                None => no_picture(settings),
            },
            What::Bgcode => match formats::bgcode(BufReader::new(file()?)) {
                Some(found) => Content::Picture(Image::new(thumbnail::embedded(found)?)),
                None => no_picture(settings),
            },
            What::Svg => {
                let data = whole(thumbnail::SVG_LIMIT)?;
                let lower = String::from_utf8_lossy(&data).to_ascii_lowercase();
                if ["<script", "<image", "<feimage"].iter().any(|e| lower.contains(e)) {
                    self.notice = Some(settings.tr("Some elements have been blocked to help prevent the sender from identifying your computer. Open this item to view all elements.", "Se han bloqueado algunos elementos para que quien lo envió no pueda identificar tu equipo. Abre el archivo para verlos todos.").into());
                }
                self.background = settings.svg_background();
                Content::Svg { size: thumbnail::svg_size(&data), data, made: None }
            }
            What::Markdown => {
                let text = kind::decode_text(&whole(MARKDOWN_LIMIT)?).ok_or_else(failed)?;
                let blocks = markdown::parse(&text);
                let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
                let local_images = settings.bool("md-previewer-local-images-setting", false);
                let riches = blocks.iter().flat_map(|b| match b {
                    Block::Heading(_, r) | Block::Paragraph(r) | Block::Item(_, _, r) | Block::Quote(r) => vec![r],
                    Block::Table(rows) => rows.iter().flatten().collect(),
                    _ => vec![],
                });
                let blocked = riches.flat_map(|r| &r.spans).filter_map(|s| s.image.as_deref()).any(|source| !(local_images && local(&folder, source).is_some()));
                if blocked {
                    self.notice = Some(settings.tr("Some pictures have been blocked to help prevent the sender from identifying your computer. Open this item to view all pictures.", "Se han bloqueado algunas imágenes para que quien lo envió no pueda identificar tu equipo. Abre el archivo para verlas todas.").into());
                }
                Content::Markdown { blocks, folder, local_images }
            }
            What::Pdf => {
                let document = thumbnail::pdf(whole(thumbnail::FILE_LIMIT)?)?;
                let more = document.PageCount()? > PDF_PAGES;
                Content::Pdf { document, more }
            }
            What::Code => {
                // The setting is in kilobytes.
                let most = settings.int("monaco-previewer-max-file-size", 50, 1..=100_000) as u64;
                if std::fs::metadata(path).map_err(|_| failed())?.len() > most * 1000 {
                    let message = settings.tr("This file is too large to preview. The maximum size is %1 KB; it can be changed in the settings.", "Este archivo es demasiado grande para mostrarlo. El tamaño máximo es %1 KB; se puede cambiar en los ajustes.");
                    return Ok(Content::Message(message.replace("%1", &most.to_string())));
                }
                let Some(mut text) = kind::decode_text(&whole(most * 1000)?) else {
                    return Ok(Content::Message(settings.tr("This file is not text.", "Este archivo no es de texto.").into()));
                };
                let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                if settings.bool("monaco-previewer-toggle-try-format", false) && ["json", "jsonc"].contains(&kind::extension(&name).as_str()) && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    text = format!("{v:#}");
                }
                let xml = ["xml", "xaml", "csproj", "vcxproj", "props", "targets", "config", "resx", "xsd", "xsl", "xslt", "wsdl", "wxs"];
                if settings.bool("monaco-previewer-toggle-try-format", false) && xml.contains(&kind::extension(&name).as_str()) && let Some(formatted) = format_xml(&text) {
                    text = formatted;
                }
                let lines: Vec<String> = text.lines().map(|l| l.replace('\t', "    ")).collect();
                let language = highlight::language(&name);
                let mut state = State::Code;
                let states = lines.iter().map(|l| {
                    let at_start = state;
                    if let Some(language) = language {
                        language.line(l, &mut state);
                    }
                    at_start
                }).collect();
                let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
                let wrap = settings.bool("monaco-previewer-toggle-setting-word-wrap", true);
                let font = settings.int("monaco-previewer-font-size", 14, 2..=100) as f32;
                Content::Code(Box::new(Code { lines, language, states, widest, wrap, font, rows: (0, vec![]), column: font * 0.55 }))
            }
            What::Stl => return Err(failed()),
        })
    }

    /// Height of the strip with the notice.
    fn top(&self) -> f32 {
        self.pieces.first().filter(|_| self.notice.is_some()).map_or(0., |p| p.at().h)
    }

    /// Places everything for a view of `width` × `height` device-independent pixels, `scale` device
    /// pixels each.
    pub fn lay(&mut self, width: f32, height: f32, scale: f32) -> Result<()> {
        if self.room == (width, height) && self.scale == scale {
            return Ok(());
        }
        let width_changed = self.room.0 != width || self.scale != scale;
        (self.room, self.scale) = ((width, height), scale);
        // Pages and wrapped text only depend on the width.
        if !width_changed && matches!(self.content, Content::Markdown { .. } | Content::Pdf { .. } | Content::Code(_)) {
            return Ok(());
        }
        let theme = theme(self.dark);
        let mut pieces = vec![];
        let mut y = 0.;
        if let Some(notice) = &self.notice {
            let (layout, h, _) = plain(notice, w!("Segoe UI"), 13., width - 24., true)?;
            pieces.push(Piece::Fill { at: rect(0., 0., width, h + 16.), color: 0xFFFFE0 });
            pieces.push(Piece::Text { at: rect(12., 8., width - 24., h), layout, ink: 0x1E1E1E, links: vec![], colours: vec![] });
            y = h + 16.;
        }
        let below = (height - y).max(1.);
        let mut wide: f32 = width;
        match &mut self.content {
            Content::Message(text) => {
                let (layout, h, _) = plain(text, w!("Segoe UI"), 14., width - 2. * MARGIN, true)?;
                pieces.push(Piece::Text { at: rect(MARGIN, y + MARGIN, width - 2. * MARGIN, h), layout, ink: theme.ink, links: vec![], colours: vec![] });
                y += h + 2. * MARGIN;
            }
            // Placed when drawn.
            Content::Picture(_) => y = height,
            Content::Svg { data, size, made } => {
                let (w, h) = kind::fit(*size, (width, below));
                let (pw, ph) = (((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1));
                if made.as_ref().is_none_or(|m| (m.pixels.width, m.pixels.height) != (pw, ph)) {
                    *made = Some(Image::new(thumbnail::svg(data, *size, pw, ph)?));
                }
                y = height;
            }
            Content::Markdown { blocks, folder, local_images } => {
                y = lay_markdown(&mut pieces, blocks, local_images.then_some(folder.as_path()), y, width, &theme)?;
            }
            Content::Pdf { document, more } => {
                y += 8.;
                for index in 0..document.PageCount()?.min(PDF_PAGES) {
                    let size = document.GetPage(index)?.Size()?;
                    let w = (width - 16.).max(32.);
                    let h = w * size.Height / size.Width.max(1.);
                    pieces.push(Piece::Page { at: rect(8., y, w, h), index: index as usize, made: RefCell::new(None) });
                    y += h + 8.;
                }
                if *more {
                    let (layout, h, _) = plain("…", w!("Segoe UI"), 20., width, false)?;
                    pieces.push(Piece::Text { at: rect(MARGIN, y, width, h), layout, ink: theme.quiet, links: vec![], colours: vec![] });
                    y += h + 8.;
                }
            }
            Content::Code(code) => {
                let (_, line, ten) = plain("0000000000", w!("Consolas"), code.font, 1e6, false)?;
                code.column = ten / 10.;
                let gutter = code.lines.len().max(1).to_string().len() as f32 * code.column + 20.;
                let columns = if code.wrap { ((width - gutter - 8.) / code.column) as usize } else { usize::MAX };
                if code.rows.0 != columns {
                    code.rows = (columns, kind::rows(&code.lines, columns));
                }
                if !code.wrap {
                    wide = wide.max(gutter + code.widest as f32 * code.column + 8.);
                }
                y += code.rows.1.len() as f32 * line + 16.;
            }
        }
        self.pieces = pieces;
        self.size = (wide, y);
        Ok(())
    }

    /// Draws what shows with the document moved `scroll` up and left.
    ///
    /// # Safety
    /// `target` must be drawing, with the DPI of `scale`.
    pub unsafe fn draw(&mut self, target: &ID2D1RenderTarget, scroll: (f32, f32)) -> Result<()> {
        let theme = theme(self.dark);
        let (width, height) = self.room;
        let scale = self.scale;
        unsafe {
            target.Clear(Some(&colour(self.background.0)));
            if self.background.0 != self.background.1 {
                let brush = target.CreateSolidColorBrush(&colour(self.background.1), None)?;
                for row in 0..(height / 8.) as usize + 1 {
                    for column in (row % 2..(width / 8.) as usize + 1).step_by(2) {
                        target.FillRectangle(&rect(column as f32 * 8., row as f32 * 8., 8., 8.).d2d(), &brush);
                    }
                }
            }
            target.SetTransform(&Matrix3x2::translation(-scroll.0, -scroll.1));
            let bitmap = |image: &Image, at: &Box_| -> Result<()> {
                let mut kept = image.bitmap.borrow_mut();
                if kept.is_none() {
                    let p = &image.pixels;
                    let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
                    *kept = Some(target.CreateBitmap(D2D_SIZE_U { width: p.width, height: p.height }, Some(p.data.as_ptr() as *const _), p.width * 4, &props)?);
                }
                target.DrawBitmap(kept.as_ref().unwrap(), Some(&at.d2d()), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                Ok(())
            };
            let top = self.top();
            let centred = |w: f32, h: f32| rect((width - w) / 2., top + (height - top - h) / 2., w, h);
            match &self.content {
                Content::Picture(image) => {
                    let (w, h) = kind::fit((image.pixels.width as f32 / scale, image.pixels.height as f32 / scale), (width, (height - top).max(1.)));
                    bitmap(image, &centred(w, h))?;
                }
                Content::Svg { made: Some(image), .. } => bitmap(image, &centred(image.pixels.width as f32 / scale, image.pixels.height as f32 / scale))?,
                _ => {}
            }
            for piece in &self.pieces {
                let at = piece.at();
                if at.y + at.h < scroll.1 || at.y > scroll.1 + height {
                    continue;
                }
                match piece {
                    Piece::Text { layout, ink, links, colours, .. } => {
                        let brush = target.CreateSolidColorBrush(&colour(*ink), None)?;
                        let accent = target.CreateSolidColorBrush(&colour(theme.link), None)?;
                        for link in links {
                            layout.SetDrawingEffect(&accent, DWRITE_TEXT_RANGE { startPosition: link.0, length: link.1 })?;
                        }
                        for &(start, length, rgb) in colours {
                            let paint = target.CreateSolidColorBrush(&colour(rgb), None)?;
                            layout.SetDrawingEffect(&paint, DWRITE_TEXT_RANGE { startPosition: start, length })?;
                        }
                        target.DrawTextLayout(Vector2 { x: at.x, y: at.y }, layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                    }
                    Piece::Fill { color, .. } => target.FillRectangle(&at.d2d(), &target.CreateSolidColorBrush(&colour(*color), None)?),
                    Piece::Image { image, .. } => bitmap(image, at)?,
                    Piece::Page { index, made, .. } => {
                        target.FillRectangle(&at.d2d(), &target.CreateSolidColorBrush(&colour(0xFFFFFF), None)?);
                        let Content::Pdf { document, .. } = &self.content else { continue };
                        let pixels = ((at.w * scale).round() as u32).max(1);
                        let mut made = made.borrow_mut();
                        if made.as_ref().is_none_or(|m| m.pixels.width != pixels.min(4096)) {
                            *made = thumbnail::pdf_page(document, *index, pixels).ok().map(Image::new);
                        }
                        if let Some(image) = made.as_ref() {
                            bitmap(image, at)?;
                        }
                    }
                }
            }
            if let Content::Code(code) = &self.content {
                draw_code(target, code, &theme, self.dark, top, scroll, (width, height))?;
            }
            target.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }

    /// The address of the link at a point of the document.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&str> {
        self.pieces.iter().find_map(|p| {
            let Piece::Text { at, layout, links, .. } = p else { return None };
            if links.is_empty() || x < at.x || y < at.y || x > at.x + at.w || y > at.y + at.h {
                return None;
            }
            let (mut trailing, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            unsafe { layout.HitTestPoint(x - at.x, y - at.y, &mut trailing, &mut inside, &mut m) }.ok()?;
            let link = links.iter().find(|l| inside.as_bool() && (l.0..l.0 + l.1).contains(&m.textPosition))?;
            Some(link.2.as_str())
        })
    }

    /// Forgets what belongs to a target that was lost.
    pub fn forget(&self) {
        let forget = |i: &Image| *i.bitmap.borrow_mut() = None;
        match &self.content {
            Content::Picture(image) | Content::Svg { made: Some(image), .. } => forget(image),
            _ => {}
        }
        for piece in &self.pieces {
            match piece {
                Piece::Image { image, .. } => forget(image),
                Piece::Page { made, .. } => *made.borrow_mut() = None,
                _ => {}
            }
        }
    }
}

/// Places the blocks of a Markdown file from `y` down and returns where they end.
fn lay_markdown(pieces: &mut Vec<Piece>, blocks: &[Block], folder: Option<&Path>, mut y: f32, width: f32, theme: &Theme) -> Result<f32> {
    let factory = write_factory()?;
    let column = (width - 2. * MARGIN).clamp(100., 900.);
    let left = ((width - column) / 2.).max(MARGIN);
    let text = |pieces: &mut Vec<Piece>, rich: &Rich, x: f32, y: f32, w: f32, size: f32, weight: i32, ink: u32| -> Result<f32> {
        let (layout, m) = raster::rich(&factory, &rich.text, &rich.spans, size, weight, w)?;
        let links = rich.spans.iter().filter_map(|s| Some((s.start as u32, (s.end - s.start) as u32, s.link.clone()?))).collect();
        pieces.push(Piece::Text { at: rect(left + x, y, w, m.height), layout, ink, links, colours: vec![] });
        Ok(m.height)
    };
    let line = |x: f32, y: f32, w: f32, h: f32, color: u32| Piece::Fill { at: rect(left + x, y, w, h), color };
    // The pictures of a block go after it.
    let pictures = |pieces: &mut Vec<Piece>, rich: &Rich, mut y: f32| -> f32 {
        let Some(folder) = folder else { return y };
        for path in rich.spans.iter().filter_map(|s| local(folder, s.image.as_deref()?)) {
            let Ok(picture) = std::fs::File::open(path).ok().and_then(|f| thumbnail::all(f, thumbnail::SVG_LIMIT).ok()).ok_or(()).and_then(|b| thumbnail::decode(&b).map_err(drop)) else { continue };
            let (w, h) = kind::fit((picture.width as f32, picture.height as f32), (column, 1e6));
            pieces.push(Piece::Image { at: rect(left, y, w, h), image: Image::new(picture) });
            y += h + 10.;
        }
        y
    };
    y += MARGIN;
    for block in blocks {
        match block {
            Block::Heading(level, rich) => {
                let size = [26., 21., 18., 16., 14., 13.][*level as usize - 1];
                y += 8.;
                y += text(pieces, rich, 0., y, column, size, 600, theme.ink)?;
                if *level <= 2 {
                    pieces.push(line(0., y + 4., column, 1., theme.line));
                    y += 5.;
                }
                y += 8.;
            }
            Block::Paragraph(rich) => {
                y += text(pieces, rich, 0., y, column, 14., 400, theme.ink)? + 10.;
                y = pictures(pieces, rich, y);
            }
            Block::Item(depth, marker, rich) => {
                let x = 8. + *depth as f32 * 24.;
                text(pieces, &Rich { text: marker.clone(), spans: vec![] }, x, y, 24., 14., 400, theme.ink)?;
                y += text(pieces, rich, x + 24., y, column - x - 24., 14., 400, theme.ink)? + 4.;
                y = pictures(pieces, rich, y);
            }
            Block::Quote(rich) => {
                let h = text(pieces, rich, 16., y, column - 16., 14., 400, theme.quiet)?;
                pieces.push(line(0., y, 4., h, theme.line));
                y = pictures(pieces, rich, y + h + 10.);
            }
            Block::Code(language, lines) => {
                let name = format!("x.{}", match language.as_str() { "rust" => "rs", "python" => "py", "javascript" => "js", "typescript" => "ts", "shell" => "sh", "powershell" => "ps1", "csharp" | "c#" => "cs", "c++" => "cpp", l => l });
                let (layout, h, _) = plain(&lines.join("\n"), w!("Consolas"), 13., column - 24., true)?;
                pieces.push(line(0., y, column, h + 16., theme.block));
                let mut colours = vec![];
                if let Some(language) = highlight::language(&name) {
                    let dark = theme.paper < 0x80_80_80;
                    let (mut state, mut at) = (State::Code, 0);
                    for source in lines {
                        for (a, b, token) in language.line(source, &mut state) {
                            let units = |s: &str| s.encode_utf16().count() as u32;
                            colours.push((at + units(&source[..a]), units(&source[a..b]), token.colour(dark)));
                        }
                        at += source.encode_utf16().count() as u32 + 1;
                    }
                }
                pieces.push(Piece::Text { at: rect(left + 12., y + 8., column - 24., h), layout, ink: theme.ink, links: vec![], colours });
                y += h + 28.;
            }
            Block::Table(rows) => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let cell = column / columns as f32;
                for (r, row) in rows.iter().enumerate() {
                    let mut h: f32 = 18.;
                    for (c, rich) in row.iter().enumerate() {
                        h = h.max(text(pieces, rich, c as f32 * cell + 6., y + 4., cell - 12., 13., if r == 0 { 600 } else { 400 }, theme.ink)?);
                    }
                    y += h + 8.;
                    pieces.push(line(0., y, column, 1., theme.line));
                    y += 1.;
                }
                y += 12.;
            }
            Block::Rule => {
                pieces.push(line(0., y + 4., column, 2., theme.line));
                y += 18.;
            }
        }
    }
    Ok(y + MARGIN)
}

unsafe fn draw_code(target: &ID2D1RenderTarget, code: &Code, theme: &Theme, dark: bool, top: f32, scroll: (f32, f32), room: (f32, f32)) -> Result<()> {
    let (_, line, _) = plain("0", w!("Consolas"), code.font, 1e6, false)?;
    let column = code.column;
    let gutter = code.lines.len().max(1).to_string().len() as f32 * column + 20.;
    let first = ((scroll.1 - top - 8.) / line).max(0.) as usize;
    let last = (first + (room.1 / line) as usize + 2).min(code.rows.1.len());
    let skip = (scroll.0 / column) as usize;
    unsafe {
        let ink = target.CreateSolidColorBrush(&colour(theme.ink), None)?;
        let quiet = target.CreateSolidColorBrush(&colour(theme.quiet), None)?;
        for i in first..last {
            let (number, start, end) = code.rows.1[i];
            let y = top + 8. + i as f32 * line;
            if start == 0 {
                let label = (number + 1).to_string();
                let (layout, _, w) = plain(&label, w!("Consolas"), code.font, 1e6, false)?;
                target.DrawTextLayout(Vector2 { x: scroll.0 + gutter - 12. - w, y }, &layout, &quiet, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            // A row may be a whole file long: only what can be seen is laid out.
            let text = &code.lines[number][start..end];
            let from = text.char_indices().nth(skip).map_or(text.len(), |c| c.0);
            let to = text[from..].char_indices().nth((room.0 / column) as usize + 2).map_or(text.len(), |c| from + c.0);
            if from >= to {
                continue;
            }
            let (layout, _, _) = plain(&text[from..to], w!("Consolas"), code.font, 1e6, false)?;
            if let Some(language) = code.language {
                let source = &code.lines[number];
                let mut state = code.states[number];
                let units = |s: &str| s.encode_utf16().count() as u32;
                for (a, b, token) in language.line(source, &mut state) {
                    let (a, b) = (a.max(start + from), b.min(start + to));
                    if a < b {
                        let brush = target.CreateSolidColorBrush(&colour(token.colour(dark)), None)?;
                        layout.SetDrawingEffect(&brush, DWRITE_TEXT_RANGE { startPosition: units(&source[start + from..a]), length: units(&source[a..b]) })?;
                    }
                }
            }
            let x = gutter + skip as f32 * column;
            target.PushAxisAlignedClip(&rect(scroll.0 + gutter, y, room.0, line + 1.).d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            target.DrawTextLayout(Vector2 { x, y }, &layout, &ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            target.PopAxisAlignedClip();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_xml() {
        let got = format_xml("<?xml version=\"1.0\"?><a x=\">\"><!-- c --><b>t</b><c/><d></d>  <e><f/></e></a>").unwrap();
        assert_eq!(got, "<?xml version=\"1.0\"?>\n<a x=\">\">\n  <!-- c -->\n  <b>t</b>\n  <c/>\n  <d></d>\n  <e>\n    <f/>\n  </e>\n</a>\n");
        for broken in ["<a>", "</a>", "<a", "<!-- "] {
            assert_eq!(format_xml(broken), None, "{broken}");
        }
    }

    #[test]
    fn markdown_pictures_stay_in_their_folder() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(local(folder, "Cargo.toml"), Some(folder.join("Cargo.toml")));
        for source in ["../Cargo.toml", r"a\..\..\Cargo.toml", "http://x/a.png", r"\\server\share\a.png", "//server/a.png", r"C:\Windows\win.ini", "/Cargo.toml", "missing.png"] {
            assert_eq!(local(folder, source), None, "{source}");
        }
    }
}
