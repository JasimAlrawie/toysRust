//! The COM objects, made through the DLL's exports and used as Explorer does, on sample files.
//! Nothing is registered. With `TOYSRUST_SHOTS` set to a folder, the pictures are saved there.
use super::*;
use crate::{ids::What, peek::raster::Pixels};
use std::path::{Path, PathBuf};
use windows::Win32::{
    Graphics::Imaging::*,
    System::{Com::StructuredStorage::CreateStreamOnHGlobal, Ole::{IObjectWithSite, IOleWindow}},
    UI::{Shell::{IPreviewHandler, SHCreateMemStream}, WindowsAndMessaging::*},
};

fn create<T: Interface>(what: What, thumbnail: bool) -> T {
    let handler = HANDLERS.iter().find(|h| h.what == what && h.thumbnail == thumbnail).unwrap();
    let mut factory = std::ptr::null_mut();
    unsafe {
        DllGetClassObject(&GUID::from_u128(handler.clsid), &IClassFactory::IID, &mut factory).ok().unwrap();
        IClassFactory::from_raw(factory).CreateInstance::<_, T>(None).unwrap()
    }
}

fn save(name: &str, picture: &Pixels) {
    let Some(folder) = std::env::var_os("TOYSRUST_SHOTS") else { return };
    std::fs::write(Path::new(&folder).join(format!("{name}.png")), png(picture)).unwrap();
}

fn png(picture: &Pixels) -> Vec<u8> {
    let factory = peek::raster::wic().unwrap();
    unsafe {
        let stream = CreateStreamOnHGlobal(Default::default(), true).unwrap();
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).unwrap();
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).unwrap();
        let frame = frame.unwrap();
        frame.Initialize(None).unwrap();
        frame.SetSize(picture.width, picture.height).unwrap();
        frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone()).unwrap();
        let bitmap = factory.CreateBitmapFromMemory(picture.width, picture.height, &GUID_WICPixelFormat32bppPBGRA, picture.width * 4, &picture.data).unwrap();
        frame.WriteSource(&bitmap, std::ptr::null()).unwrap();
        frame.Commit().unwrap();
        encoder.Commit().unwrap();
        stream.Seek(0, STREAM_SEEK_SET, None).unwrap();
        let mut bytes = vec![];
        Stream(stream).read_to_end(&mut bytes).unwrap();
        bytes
    }
}

/// The pixels of a top-down 32-bit bitmap.
unsafe fn read(bitmap: HBITMAP) -> Pixels {
    unsafe {
        let mut b = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
        let data = std::slice::from_raw_parts(b.bmBits as *const u8, (b.bmWidth * b.bmHeight * 4) as usize).to_vec();
        let _ = DeleteObject(bitmap.into());
        Pixels { width: b.bmWidth as u32, height: b.bmHeight as u32, data }
    }
}

fn thumbnail_of(what: What, file: &[u8], cx: u32) -> Result<Pixels> {
    let provider: IThumbnailProvider = create(what, true);
    unsafe {
        let stream = SHCreateMemStream(Some(file)).unwrap();
        provider.cast::<IInitializeWithStream>()?.Initialize(&stream, 0)?;
        let (mut bitmap, mut alpha) = (HBITMAP::default(), Default::default());
        provider.GetThumbnail(cx, &mut bitmap, &mut alpha)?;
        assert_eq!(alpha, WTSAT_ARGB);
        Ok(read(bitmap))
    }
}

/// Previews the file in a window that is never shown and takes the picture of what it paints.
fn preview_of(what: What, path: &Path, width: i32, height: i32) -> Pixels {
    let handler: IPreviewHandler = create(what, false);
    unsafe {
        let parent = CreateWindowExW(Default::default(), w!("STATIC"), w!(""), WS_POPUP, 0, 0, width, height, None, None, None, None).unwrap();
        let wide: Vec<u16> = path.to_str().unwrap().encode_utf16().chain([0]).collect();
        handler.cast::<IInitializeWithFile>().unwrap().Initialize(PCWSTR(wide.as_ptr()), 0).unwrap();
        handler.SetWindow(parent, &RECT { left: 0, top: 0, right: width / 2, bottom: height / 2 }).unwrap();
        handler.DoPreview().unwrap();
        handler.SetRect(&RECT { left: 0, top: 0, right: width, bottom: height }).unwrap();
        assert_eq!(handler.cast::<IOleWindow>().unwrap().GetWindow().unwrap(), parent);
        handler.cast::<IObjectWithSite>().unwrap().SetSite(None).unwrap();
        let child = GetWindow(parent, GW_CHILD).unwrap();
        let mut client = RECT::default();
        GetClientRect(child, &mut client).unwrap();
        // The window without its scroll bars.
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: client.right, biHeight: -client.bottom, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let dc = CreateCompatibleDC(None);
        let before = SelectObject(dc, bitmap.into());
        SendMessageW(child, WM_PRINTCLIENT, Some(WPARAM(dc.0 as usize)), Some(LPARAM(0)));
        // Scrolling down and back must not break anything.
        SendMessageW(child, WM_KEYDOWN, Some(WPARAM(0x22)), None);
        SendMessageW(child, WM_KEYDOWN, Some(WPARAM(0x24)), None);
        SelectObject(dc, before);
        let _ = DeleteDC(dc);
        let mut picture = read(bitmap);
        picture.data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        handler.Unload().unwrap();
        assert!(GetWindow(parent, GW_CHILD).is_err());
        DestroyWindow(parent).unwrap();
        picture
    }
}

/// How many different colours a picture has: a blank one has a single one.
fn colours(p: &Pixels) -> usize {
    p.data.as_chunks::<4>().0.iter().collect::<std::collections::HashSet<_>>().len()
}

fn square(side: u32) -> Pixels {
    let data = (0..side * side).flat_map(|i| {
        let (x, y) = (i % side, i / side);
        let ring = (x as i32 - side as i32 / 2).pow(2) + (y as i32 - side as i32 / 2).pow(2) < (side as i32 / 3).pow(2);
        if ring { [30, 140, 250, 255] } else { [(x * 255 / side) as u8, 60, (y * 255 / side) as u8, 255] }
    }).collect();
    Pixels { width: side, height: side, data }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - i * 8));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - i * 6) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn gcode() -> Vec<u8> {
    let data = base64(&png(&square(96)));
    let lines: String = data.as_bytes().chunks(76).map(|c| format!("; {}\n", std::str::from_utf8(c).unwrap())).collect();
    format!("; generated\n\n; thumbnail begin 96x96 {}\n{lines}; thumbnail end\n\nG28\nG1 X10\n", data.len()).into_bytes()
}

fn bgcode() -> Vec<u8> {
    let picture = png(&square(96));
    let mut file = b"GCDE\x01\0\0\0\0\0".to_vec();
    file.extend([5, 0, 0, 0]);
    file.extend((picture.len() as u32).to_le_bytes());
    file.extend([0, 0, 96, 0, 96, 0]);
    file.extend(picture);
    file
}

fn qoi() -> Vec<u8> {
    let p = square(120);
    let mut file = b"qoif".to_vec();
    file.extend(p.width.to_be_bytes());
    file.extend(p.height.to_be_bytes());
    file.extend([4, 0]);
    for c in p.data.as_chunks::<4>().0 {
        file.extend([0xFF, c[2], c[1], c[0], c[3]]);
    }
    file.extend([0, 0, 0, 0, 0, 0, 0, 1]);
    file
}

/// A torus, as a binary STL file.
fn stl() -> Vec<u8> {
    let (around, across) = (48, 24);
    let point = |i: usize, j: usize| {
        let (a, b) = (i as f32 / around as f32 * std::f32::consts::TAU, j as f32 / across as f32 * std::f32::consts::TAU);
        let r = 10. + 4. * b.cos();
        [r * a.cos(), r * a.sin(), 4. * b.sin()]
    };
    let mut file = vec![0; 80];
    file.extend((around as u32 * across as u32 * 2).to_le_bytes());
    for i in 0..around {
        for j in 0..across {
            for t in [[point(i, j), point(i + 1, j), point(i + 1, j + 1)], [point(i, j), point(i + 1, j + 1), point(i, j + 1)]] {
                file.extend([0; 12]);
                file.extend(t.iter().flatten().flat_map(|n| n.to_le_bytes()));
                file.extend([0; 2]);
            }
        }
    }
    file
}

/// Two pages with a line of text and a box each.
fn pdf() -> Vec<u8> {
    let page = |text: &str, color: &str| {
        let stream = format!("{color} rg 40 40 220 120 re f 0 0 0 rg BT /F 28 Tf 40 340 Td ({text}) Tj ET");
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len())
    };
    let leaf = |contents: usize| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents {contents} 0 R /Resources << /Font << /F 7 0 R >> >> >>");
    let objects = ["<< /Type /Catalog /Pages 2 0 R >>".into(), "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(), leaf(5), leaf(6), page("First page", "0.1 0.5 0.9"), page("Second page", "0.9 0.3 0.1"), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string()];
    let mut file = String::from("%PDF-1.4\n");
    let offsets: Vec<usize> = objects.iter().enumerate().map(|(i, o)| {
        let at = file.len();
        file += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
        at
    }).collect();
    let xref = file.len();
    file += &format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    offsets.iter().for_each(|o| file += &format!("{o:010} 00000 n \n"));
    file += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF", offsets.len() + 1);
    file.into_bytes()
}

const SVG: &str = r##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120" viewBox="0 0 200 120">
  <defs><linearGradient id="g"><stop offset="0" stop-color="#f80"/><stop offset="1" stop-color="#08f"/></linearGradient></defs>
  <rect x="5" y="5" width="190" height="110" rx="14" fill="url(#g)"/>
  <circle cx="60" cy="60" r="34" fill="#fff" fill-opacity="0.8"/>
  <path d="M110 90 L140 30 L170 90 Z" fill="none" stroke="#222" stroke-width="6"/>
  <script>nothing()</script>
</svg>"##;

const MARKDOWN: &str = "# Preview of Markdown\n\nA paragraph with **bold**, *italic*, `code`, ~~struck~~ and a [link](https://example.com).\nIt goes on long enough to be broken into several lines in the narrow window of the preview pane.\n\n## Lists\n\n- [x] done\n- pending\n  1. nested\n\n> A quote.\n\n| Format | Preview |\n|---|---|\n| QOI | yes |\n| STL | thumbnail |\n\n```rust\n/// Comment\nfn main() { println!(\"hello {}\", 42); }\n```\n\n![local](picture.png)\n\n![remote](https://example.com/a.png)\n";

const CODE: &str = "//! A source file.\nuse std::collections::HashMap;\n\n/* A block\n   comment. */\nfn count(words: &str) -> HashMap<&str, u32> {\n\tlet mut out = HashMap::new();\n\tfor word in words.split_whitespace() {\n\t\t*out.entry(word).or_insert(0) += 1; // one more occurrence of the word, which makes this line long\n\t}\n\tout\n}\n\nconst NAME: &str = \"ToysRust\";\n";

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("toysrust-preview-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn makes_thumbnails_and_previews() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().unwrap();
    let dir = folder();
    let samples: [(What, &str, Vec<u8>, bool); 8] = [
        (What::Svg, "a.svg", SVG.into(), true),
        (What::Markdown, "a.md", MARKDOWN.into(), false),
        (What::Code, "a.rs", CODE.into(), false),
        (What::Pdf, "a.pdf", pdf(), true),
        (What::Gcode, "a.gcode", gcode(), true),
        (What::Bgcode, "a.bgcode", bgcode(), true),
        (What::Qoi, "a.qoi", qoi(), true),
        (What::Stl, "a.stl", stl(), true),
    ];
    std::fs::write(dir.join("picture.png"), png(&square(64))).unwrap();
    for (what, name, data, thumbnail) in samples {
        // Without a graphics card, as on GitHub, Windows' own PDF reader fails when the process ends.
        if what == What::Pdf && std::env::var_os("CI").is_some() {
            continue;
        }
        std::fs::write(dir.join(name), &data).unwrap();
        if thumbnail {
            let picture = thumbnail_of(what, &data, 256).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(picture.width.max(picture.height) == 256 && colours(&picture) > 3, "{name}: {}x{}", picture.width, picture.height);
            save(&format!("thumbnail-{what:?}"), &picture);
            assert!(thumbnail_of(what, &data, 0).is_err());
            assert!(thumbnail_of(what, b"not one of them", 256).is_err() || what == What::Svg, "{name}");
        }
        if what != What::Stl {
            let picture = preview_of(what, &dir.join(name), 520, 640);
            assert!(colours(&picture) > 3, "{name}");
            save(&format!("preview-{what:?}"), &picture);
        }
    }
    // What cannot be read says so instead of failing.
    std::fs::write(dir.join("bad.qoi"), b"junk").unwrap();
    std::fs::write(dir.join("big.log"), vec![b'x'; 200_000]).unwrap();
    std::fs::write(dir.join("empty.gcode"), b"G28\n").unwrap();
    for (what, name) in [(What::Qoi, "bad.qoi"), (What::Code, "big.log"), (What::Gcode, "empty.gcode"), (What::Pdf, "missing.pdf")] {
        let picture = preview_of(what, &dir.join(name), 420, 200);
        assert!(colours(&picture) > 1, "{name}");
        save(&format!("message-{what:?}"), &picture);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn hands_out_only_its_own_classes() {
    let mut out = std::ptr::null_mut();
    let other = GUID::from_u128(1);
    assert_eq!(unsafe { DllGetClassObject(&other, &IClassFactory::IID, &mut out) }, CLASS_E_CLASSNOTAVAILABLE);
    assert!(out.is_null());
}
