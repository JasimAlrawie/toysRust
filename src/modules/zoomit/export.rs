//! What is copied or saved: the picture as it is shown, drawn again in memory.
use super::{config::Config, paint::{FontName, Painter, Capture, View}, session::{Region, Session}};
use crate::{app::{log_err, tr}, modules::advanced_paste::clip, ocr, sys};
use std::{path::{Path, PathBuf}, rc::Rc};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, DataExchange::*, Memory::*},
        UI::{Shell::{Common::COMDLG_FILTERSPEC, *}},
    },
    core::*,
};

/// A picture, as 0xAARRGGBB rows from the top, all opaque.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    pub pixels: Vec<u32>,
    pub size: (u32, u32),
}

impl Picture {
    /// The part inside `(left, top, width, height)`.
    pub fn crop(&self, (x, y, w, h): (u32, u32, u32, u32)) -> Picture {
        let (x, y) = (x.min(self.size.0 - 1), y.min(self.size.1 - 1));
        let (w, h) = (w.clamp(1, self.size.0 - x), h.clamp(1, self.size.1 - y));
        let row = |r: u32| &self.pixels[(r * self.size.0 + x) as usize..][..w as usize];
        Picture { pixels: (y..y + h).flat_map(|r| row(r).iter().copied()).collect(), size: (w, h) }
    }

    /// The `CF_DIB` block: a header and the rows from the bottom.
    pub fn dib(&self) -> Vec<u8> {
        let (w, h) = self.size;
        let mut data = Vec::with_capacity(40 + self.pixels.len() * 4);
        for v in [40, w, h] {
            data.extend(v.to_le_bytes());
        }
        data.extend(1u16.to_le_bytes());
        data.extend(32u16.to_le_bytes());
        data.resize(40, 0);
        for row in self.pixels.chunks_exact(w as usize).rev() {
            data.extend(row.iter().flat_map(|p| p.to_le_bytes()));
        }
        data
    }
}

/// Draws what the session shows, without the pen or the selection. `actual` leaves out the magnification.
pub fn render(session: &Session, capture: Option<Rc<Capture>>, font: FontName, region: Option<Region>, actual: bool) -> Result<Picture> {
    let (level, source) = (session.level, session.source());
    let (width, height) = (session.size.0 as u32, session.size.1 as u32);
    let (size, scale) = if actual && level > 1. {
        (((session.size.0 / level).round() as u32, (session.size.1 / level).round() as u32), 1.)
    } else {
        ((width, height), level)
    };
    let mut painter = Painter::new(capture, font);
    let mut renderer = crate::ui::gfx::Renderer::offscreen(size)?;
    let mut view = View::plain(scale, source, &session.doc.ops);
    view.current = session.current.as_ref();
    renderer.paint(|ctx| painter.draw(ctx, &view))?;
    let pixels = renderer.pixels()?.as_chunks::<4>().0.iter().map(|p| 0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect();
    let picture = Picture { pixels, size };
    Ok(match region {
        Some((x, y, w, h)) => {
            let k = scale / level;
            picture.crop(((x * k).round() as u32, (y * k).round() as u32, (w * k).round() as u32, (h * k).round() as u32))
        }
        None => picture,
    })
}

/// Puts the picture in the clipboard.
pub fn copy(owner: HWND, picture: &Picture) -> bool {
    const CF_DIB: u32 = 8;
    if !sys::open_clipboard(owner) {
        return false;
    }
    let data = picture.dib();
    unsafe {
        let ok = EmptyClipboard().is_ok()
            && GlobalAlloc(GMEM_MOVEABLE, data.len()).is_ok_and(|mem| {
                std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(mem) as *mut u8, data.len());
                let _ = GlobalUnlock(mem);
                SetClipboardData(CF_DIB, Some(HANDLE(mem.0))).is_ok()
            });
        let _ = CloseClipboard();
        ok
    }
}

/// Reads the text in the picture and copies it, on a thread of its own.
pub fn copy_text(picture: Picture) {
    let host = sys::host().0 as isize;
    std::thread::spawn(move || {
        ocr::start();
        let read = || -> Result<String> {
            let languages = ocr::languages()?;
            let chosen = ocr::choose(&languages, "", ocr::input_language().ok().as_ref());
            let Some(language) = languages.get(chosen) else { return Ok(String::new()) };
            ocr::read(&ocr::Image { pixels: picture.pixels, size: (picture.size.0 as i32, picture.size.1 as i32) }, &language.tag, ocr::Mode::Document)
        };
        match read() {
            Ok(text) if text.is_empty() => {}
            Ok(text) => {
                if !sys::set_clipboard_from(HWND(host as _), &text) {
                    log_err("zoomit", Err("the clipboard is in use by another program"));
                }
            }
            Err(e) => log_err("zoomit read text", Err(e)),
        }
    });
}

/// A name that is not taken, in the folder of the last file saved: "ZoomIt.png", "ZoomIt (1).png"…
pub fn unique_name(folder: &Path) -> String {
    let mut name = "ZoomIt.png".to_string();
    for i in 1.. {
        if !folder.join(&name).exists() {
            break;
        }
        name = format!("ZoomIt ({i}).png");
    }
    name
}

/// The folder of `ScreenshotSaveLocation`, which holds a folder or the last file saved.
pub fn last_folder(last: &str) -> Option<PathBuf> {
    let path = Path::new(last);
    if last.is_empty() {
        None
    } else if path.is_dir() {
        Some(path.to_path_buf())
    } else {
        path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf)
    }
}

/// Lossless, as ZoomIt writes it.
pub fn webp(picture: &Picture) -> Result<Vec<u8>> {
    let rgb: Vec<u8> = picture.pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    let mut out = vec![];
    image_webp::WebPEncoder::new(&mut out).encode(&rgb, picture.size.0, picture.size.1, image_webp::ColorType::Rgb8).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    Ok(out)
}

/// Asks where to save and saves, on a thread of its own, then remembers the place in the settings.
/// `zoomed` is the screen as shown, `actual` without the magnification.
pub fn save(zoomed: Picture, actual: Picture, key: String, done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let run = || -> Result<()> {
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT)?;
                let types = [
                    (tr("Zoomed PNG", "PNG ampliado"), "*.png"),
                    (tr("Actual size PNG", "PNG a tamaño real"), "*.png"),
                    (tr("Zoomed JPG", "JPG ampliado"), "*.jpg"),
                    (tr("Actual size JPG", "JPG a tamaño real"), "*.jpg"),
                    (tr("Zoomed WebP", "WebP ampliado"), "*.webp"),
                    (tr("Actual size WebP", "WebP a tamaño real"), "*.webp"),
                ];
                let wide: Vec<_> = types.iter().map(|(a, b)| (sys::wide(a), sys::wide(b))).collect();
                let specs: Vec<_> = wide.iter().map(|(a, b)| COMDLG_FILTERSPEC { pszName: PCWSTR(a.as_ptr()), pszSpec: PCWSTR(b.as_ptr()) }).collect();
                dialog.SetFileTypes(&specs)?;
                dialog.SetDefaultExtension(w!("png"))?;
                let folder = last_folder(Config::load(&key).text("ScreenshotSaveLocation")).or_else(|| {
                    let pictures = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
                    let path = pictures.to_string().ok();
                    CoTaskMemFree(Some(pictures.0 as _));
                    path.map(PathBuf::from)
                });
                if let Some(folder) = &folder {
                    let name = sys::wide(&unique_name(folder));
                    dialog.SetFileName(PCWSTR(name.as_ptr()))?;
                    let folder = sys::wide(&folder.to_string_lossy());
                    if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(folder.as_ptr()), None) {
                        dialog.SetFolder(&item)?;
                    }
                }
                // Cancelled.
                if dialog.Show(None).is_err() {
                    return Ok(());
                }
                let chosen = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let mut path = PathBuf::from(chosen.to_string().unwrap_or_default());
                CoTaskMemFree(Some(chosen.0 as _));
                let filter = dialog.GetFileTypeIndex()?.clamp(1, 6) - 1;
                let (actual_size, kind) = (filter % 2 == 1, ["png", "jpg", "webp"][filter as usize / 2]);
                let ours = path.extension().is_none_or(|e| ["png", "jpg", "jpeg", "webp"].iter().any(|k| e.eq_ignore_ascii_case(k)));
                if ours {
                    path.set_extension(kind);
                }
                let picture = if actual_size { actual } else { zoomed };
                if kind == "webp" {
                    std::fs::write(&path, webp(&picture)?).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
                } else {
                    clip::encode(&(picture.pixels, picture.size), &path, (kind == "jpg").then_some(95))?;
                }
                // Read again: the settings may have changed while the dialog was open.
                let mut config = Config::load(&key);
                config.set_text("ScreenshotSaveLocation", path.to_string_lossy().into_owned());
                log_err("zoomit settings", config.save(&key));
                Ok(())
            }
        };
        log_err("zoomit save", run());
        done();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Picture {
        Picture { pixels: (0..w * h).map(|i| 0xFF00_0000 | i).collect(), size: (w, h) }
    }

    /// Draws every kind of drawing over a made up screen and checks it in memory. With TOYSRUST_PICTURES set to a
    /// folder, it leaves the pictures there to look at them.
    #[test]
    fn draws_the_screen_and_the_drawings() {
        use super::super::{draw::*, session::{Options, Start}};
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (w, h) = (640u32, 360u32);
        // Black and white squares over a light background, to see the zoom, the blur and the highlighter.
        let pixels = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            if (200..440).contains(&x) && (120..240).contains(&y) && (x / 8 + y / 8) % 2 == 0 { 0x0020_2020 } else { 0x00E0_E0E0 }
        }).collect();
        let capture = Rc::new(Capture { pixels, size: (w, h) });
        let options = Options { animate: false, smooth: false, snap: false, ink: Ink::Solid(0xFF), width: 6, font_scale: 10, live: false, wide: false };
        let mut session = Session::new((w as f32, h as f32), (320., 180.), options, Start::Zoom(2.), 0);
        let font: FontName = ("Segoe UI".into(), 400, false);
        let at = |p: &Picture, x: u32, y: u32| p.pixels[(y * p.size.0 + x) as usize] & 0x00FF_FFFF;
        let plain = render(&session, Some(capture.clone()), font.clone(), None, false).unwrap();
        // Zoomed 2x around the middle: the pixel at (320, 180) stays in place, a square is 16 wide.
        assert_eq!((plain.size, at(&plain, 0, 0)), ((w, h), 0x00E0_E0E0));
        assert_ne!(at(&plain, 323, 183), at(&plain, 339, 183));
        assert_eq!(render(&session, Some(capture.clone()), font.clone(), None, true).unwrap().size, (320, 180));
        session.doc.push(Op::Stroke { points: vec![(170., 100.), (200., 115.), (260., 100.), (300., 120.)], ink: Ink::Solid(0x0000_00FF), width: 6. });
        session.doc.push(Op::Shape { kind: Shape::Arrow, a: (180., 190.), b: (240., 140.), ink: Ink::Solid(0x0000_FF00), width: 5. });
        session.doc.push(Op::Shape { kind: Shape::Rectangle, a: (330., 100.), b: (470., 140.), ink: Ink::Highlight(0x0000_FFFF), width: 6. });
        session.doc.push(Op::Stroke { points: vec![(200., 170.), (460., 170.)], ink: Ink::Highlight(0x00FF_FF00), width: 12. });
        session.doc.push(Op::Shape { kind: Shape::Ellipse, a: (330., 185.), b: (420., 260.), ink: Ink::Blur { strong: true }, width: 6. });
        session.doc.push(Op::Stroke { points: vec![(210., 215.), (300., 215.)], ink: Ink::Blur { strong: false }, width: 16. });
        session.doc.push(Op::Text(Text { at: (170., 230.), text: "ZoomIt ñ 漢\nsecond line".into(), size: 18., ink: Ink::Solid(0x00FF_0000), right: false }));
        let drawn = render(&session, Some(capture.clone()), font.clone(), None, false).unwrap();
        assert_ne!(drawn.pixels, plain.pixels);
        // The middle of the blurred ellipse: neither black, white nor the plain squares.
        assert!((0x60..0xA0).contains(&(at(&drawn, 430, 264) & 0xFF)));
        if let Some(folder) = std::env::var_os("TOYSRUST_PICTURES") {
            for (name, p) in [("zoomit-plain", &plain), ("zoomit-drawn", &drawn)] {
                clip::encode(&(p.pixels.clone(), p.size), &Path::new(&folder).join(format!("{name}.png")), None).unwrap();
            }
        }
    }

    /// Windows reads back what is written.
    #[test]
    fn writes_webp_without_loss() {
        let p = picture(40, 30);
        let file = std::env::temp_dir().join(format!("toysrust-zoomit-{}.webp", std::process::id()));
        std::fs::write(&file, webp(&p).unwrap()).unwrap();
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let wide = sys::wide(&file.to_string_lossy());
        unsafe {
            use windows::Win32::Graphics::Imaging::*;
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            // The decoder is a Windows component that some editions lack.
            if let Ok(decoder) = factory.CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand) {
                let converter = factory.CreateFormatConverter().unwrap();
                converter.Initialize(&decoder.GetFrame(0).unwrap(), &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom).unwrap();
                let mut bytes = vec![0u8; 40 * 30 * 4];
                converter.CopyPixels(std::ptr::null(), 160, &mut bytes).unwrap();
                assert_eq!(bytes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect::<Vec<_>>(), p.pixels);
            }
        }
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn crops_inside_the_picture() {
        let p = picture(4, 3);
        assert_eq!(p.crop((1, 1, 2, 2)).pixels, [5, 6, 9, 10].map(|i| 0xFF00_0000 | i));
        assert_eq!(p.crop((3, 2, 10, 10)).size, (1, 1));
        assert_eq!(p.crop((9, 9, 0, 0)).size, (1, 1));
    }

    #[test]
    fn the_clipboard_block_is_a_bottom_up_dib() {
        let d = picture(2, 2).dib();
        assert_eq!(d.len(), 40 + 16);
        assert_eq!(&d[..16], [40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]);
        // The first row of the block is the last of the picture.
        assert_eq!(&d[40..44], 0xFF00_0002u32.to_le_bytes());
    }

    #[test]
    fn suggests_a_name_that_is_free() {
        let dir = std::env::temp_dir().join(format!("toysrust-zoomit-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_name(&dir), "ZoomIt.png");
        for name in ["ZoomIt.png", "ZoomIt (1).png"] {
            std::fs::write(dir.join(name), []).unwrap();
        }
        assert_eq!(unique_name(&dir), "ZoomIt (2).png");
        assert_eq!(last_folder(&dir.join("ZoomIt.png").to_string_lossy()), Some(dir.clone()));
        assert_eq!(last_folder(""), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
