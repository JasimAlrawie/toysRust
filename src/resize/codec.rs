//! Reading, scaling and writing with Windows.Graphics.Imaging, as PowerToys does.
use super::{Settings, file_name, plan};
use crate::app::tr;
use std::path::{Path, PathBuf};
use windows::Foundation::{PropertyType, PropertyValue};
use windows::Graphics::Imaging::*;
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::CreateRandomAccessStreamOnFile;
use windows::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
use windows::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result};
use windows::Foundation::Collections::{IIterable, IKeyValuePair};

const KNOWN: [&str; 8] = ["System.Author", "System.Title", "System.Photo.DateTaken", "System.Photo.CameraModel", "System.Photo.CameraManufacturer", "System.Photo.Orientation", "System.Image.ColorSpace", "System.Comment"];
const RENDERING: [&str; 2] = ["System.Photo.Orientation", "System.Image.ColorSpace"];

#[derive(Clone, Copy, PartialEq)]
enum Format { Jpeg, Png, Bmp, Tiff, Gif, Wmp }

impl Format {
    const ALL: [Format; 6] = [Format::Jpeg, Format::Png, Format::Bmp, Format::Tiff, Format::Gif, Format::Wmp];
    fn encoder(self) -> Result<GUID> {
        match self { Format::Jpeg => BitmapEncoder::JpegEncoderId(), Format::Png => BitmapEncoder::PngEncoderId(), Format::Bmp => BitmapEncoder::BmpEncoderId(), Format::Tiff => BitmapEncoder::TiffEncoderId(), Format::Gif => BitmapEncoder::GifEncoderId(), Format::Wmp => BitmapEncoder::JpegXREncoderId() }
    }
    fn of_decoder(id: GUID) -> Option<Format> {
        let ids = [BitmapDecoder::JpegDecoderId(), BitmapDecoder::PngDecoderId(), BitmapDecoder::BmpDecoderId(), BitmapDecoder::TiffDecoderId(), BitmapDecoder::GifDecoderId(), BitmapDecoder::JpegXRDecoderId()];
        Format::ALL.into_iter().zip(ids).find(|(_, d)| d.as_ref().is_ok_and(|d| *d == id)).map(|f| f.0)
    }
    /// The settings name formats by their old container GUIDs.
    fn of_container(guid: &str) -> Format {
        match guid.get(..8) { Some("19e4a5aa") => Format::Jpeg, Some("0af1d87e") => Format::Bmp, Some("163bcc30") => Format::Tiff, Some("57a37caa") => Format::Wmp, Some("1f8a5601") => Format::Gif, _ => Format::Png }
    }
    /// The first one is the default.
    fn extensions(self) -> &'static [&'static str] {
        match self { Format::Jpeg => &["jpg", "jpeg", "jpe", "jfif"], Format::Png => &["png"], Format::Bmp => &["bmp", "dib", "rle"], Format::Tiff => &["tiff", "tif"], Format::Gif => &["gif"], Format::Wmp => &["jxr", "wdp"] }
    }
}

fn bounds((x, y, width, height): (u32, u32, u32, u32)) -> BitmapBounds { BitmapBounds { X: x, Y: y, Width: width, Height: height } }
fn failure(message: &'static str) -> windows::core::Error { windows::core::Error::new(windows::Win32::Foundation::E_FAIL, message) }
fn io_failure(e: std::io::Error) -> windows::core::Error { windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()) }

fn open(path: &Path, write: bool) -> Result<IRandomAccessStream> {
    // FileAccessMode: 0 reads, 1 also writes
    unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(path), write.into()) }
}

/// Creates the file of the result, with a number if the name is taken.
fn create_new(folder: &Path, name: &str, extension: &str) -> std::io::Result<PathBuf> {
    for n in 0u32.. {
        let number = if n == 0 { String::new() } else { format!(" ({n})") };
        let path = folder.join(format!("{name}{number}.{extension}"));
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        match std::fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    unreachable!("there are more numbers than files")
}

fn options(settings: &Settings, format: Format) -> Result<Option<BitmapPropertySet>> {
    let (name, value, kind) = match format {
        Format::Jpeg => ("ImageQuality", PropertyValue::CreateSingle(settings.jpeg_quality as f32 / 100.0)?, PropertyType::Single),
        Format::Png if settings.png_interlace != 0 => ("InterlaceOption", PropertyValue::CreateBoolean(settings.png_interlace == 1)?, PropertyType::Boolean),
        Format::Tiff if settings.tiff_compress != 0 => ("TiffCompressionMethod", PropertyValue::CreateUInt8(settings.tiff_compress as u8)?, PropertyType::UInt8),
        _ => return Ok(None),
    };
    let set = BitmapPropertySet::new()?;
    set.Insert(&name.into(), &BitmapTypedValue::Create(&value, kind)?)?;
    Ok(Some(set))
}

fn names(list: &[&str]) -> IIterable<HSTRING> { list.iter().map(|&n| HSTRING::from(n)).collect::<Vec<_>>().into() }

fn set_one(to: &BitmapPropertiesView, name: &HSTRING, value: &BitmapTypedValue) {
    let write = || -> Result<()> {
        let set = BitmapPropertySet::new()?;
        set.Insert(name, value)?;
        to.cast::<BitmapProperties>()?.SetPropertiesAsync(&set)?.join()
    };
    _ = write(); // what a format cannot hold is left out
}

fn pairs(from: &BitmapPropertiesView, which: &[&str]) -> Vec<(HSTRING, BitmapTypedValue)> {
    let read = |which: &[&str]| -> Result<Vec<_>> {
        let found = from.GetPropertiesAsync(&names(which))?.join()?;
        found.into_iter().map(|p: IKeyValuePair<HSTRING, BitmapTypedValue>| Ok((p.Key()?, p.Value()?))).collect()
    };
    let all = read(which).unwrap_or_default();
    if !all.is_empty() || which.len() < 2 { return all; }
    which.iter().filter_map(|n| read(std::slice::from_ref(n)).ok()).flatten().collect()
}

/// Properties Windows knows by name. A bad one does not lose the rest.
fn copy_known(from: &BitmapPropertiesView, to: &BitmapProperties, which: &[&str], srgb: bool) {
    let write = || -> Result<()> {
        let mut values = pairs(from, which);
        if srgb {
            values.retain(|(name, _)| name != "System.Image.ColorSpace");
            values.push(("System.Image.ColorSpace".into(), BitmapTypedValue::Create(&PropertyValue::CreateUInt16(1)?, PropertyType::UInt16)?));
        }
        if values.is_empty() { return Ok(()); }
        let set = BitmapPropertySet::new()?;
        for (name, value) in &values { set.Insert(name, value)?; }
        if to.SetPropertiesAsync(&set).and_then(|a| a.join()).is_err() {
            let view = to.cast()?;
            for (name, value) in &values { set_one(&view, name, value); }
        }
        Ok(())
    };
    _ = write();
}

/// The metadata blocks of the same format, whole and in their order.
fn copy_native(from: &BitmapPropertiesView, to: &BitmapProperties, format: Format) {
    let Ok(to) = to.cast() else { return };
    let mut blocks = pairs(from, &[]);
    // "/[1]app1" and "/app1"
    let split = |key: &HSTRING| {
        let key = key.to_string_lossy();
        let name = key.trim_start_matches('/');
        match name.strip_prefix('[').and_then(|n| n.split_once(']')) { Some((i, name)) => (i.parse().unwrap_or(0), name.to_lowercase()), None => (0u32, name.to_lowercase()) }
    };
    blocks.sort_by_key(|b| split(&b.0).0);
    for (key, value) in blocks {
        let name = split(&key).1;
        let keep: &[&str] = match format { Format::Jpeg => &["app1", "app13", "xmp", "com", "iptc", "irb"], Format::Tiff => &["ifd"], Format::Png => &["text", "ztxt", "itxt", "xmp", "exif", "iccp", "gama", "chrm", "srgb", "time", "phys"], _ => &[] };
        if keep.contains(&&*name) { set_one(&to, &key, &value); }
    }
}

/// Writes `source` resized into `output`, which it creates, and answers its path.
fn encode(source: &Path, folder: &Path, settings: &Settings) -> Result<PathBuf> {
    let input = open(source, false)?;
    let decoder = BitmapDecoder::CreateAsync(&input)?.join()?;
    let same = Format::of_decoder(decoder.DecoderInformation()?.CodecId()?);
    let format = same.unwrap_or_else(|| Format::of_container(&settings.fallback));
    let invalid = |_| failure(tr("The size is out of range", "El tamaño está fuera de rango"));
    let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    let first = plan(settings, width, height, (decoder.DpiX()?, decoder.DpiY()?)).map_err(invalid)?;
    let pixels = first.map_or((width, height), |p| p.output());

    let extension = source.extension().and_then(|e| e.to_str()).filter(|e| format.extensions().iter().any(|x| x.eq_ignore_ascii_case(e))).unwrap_or(format.extensions()[0]);
    let stem = source.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
    let path = create_new(folder, &file_name(settings, &stem, pixels), extension).map_err(io_failure)?;

    let write = || -> Result<()> {
        let output = open(&path, true)?;
        let fresh = format == Format::Jpeg && first.is_some() || format == Format::Png && settings.png_interlace != 0 || format == Format::Tiff && (settings.tiff_compress != 0 || decoder.FrameCount()? > 1);
        if !fresh && !settings.remove_metadata && same == Some(format) {
            input.Seek(0)?;
            let encoder = BitmapEncoder::CreateForTranscodingAsync(&output, &decoder)?.join()?;
            if let Some(p) = first {
                let transform = encoder.BitmapTransform()?;
                transform.SetScaledWidth(p.scaled.0)?;
                transform.SetScaledHeight(p.scaled.1)?;
                transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
                if let Some(crop) = p.crop { transform.SetBounds(bounds(crop))?; }
            }
            if let (Ok(from), Ok(to)) = (decoder.BitmapProperties(), encoder.BitmapProperties()) { copy_known(&from.cast()?, &to, &KNOWN, false); }
            encoder.FlushAsync()?.join()?;
        } else {
            let id = format.encoder()?;
            let options = options(settings, format)?;
            let encoder = match &options { Some(o) => BitmapEncoder::CreateWithEncodingOptionsAsync(id, &output, o)?, None => BitmapEncoder::CreateAsync(id, &output)? }.join()?;
            for i in 0..decoder.FrameCount()? {
                if i > 0 {
                    match &options { Some(o) => encoder.GoToNextFrameWithEncodingOptionsAsync(o)?, None => encoder.GoToNextFrameAsync()? }.join()?;
                }
                let frame = decoder.GetFrameAsync(i)?.join()?;
                let (w, h) = (frame.PixelWidth()?, frame.PixelHeight()?);
                let (dpi_x, dpi_y) = (frame.DpiX()?, frame.DpiY()?);
                // Each page of a TIFF has its own size; the frames of an animation share one
                let p = if format == Format::Tiff { plan(settings, w, h, (dpi_x, dpi_y)).map_err(invalid)? } else { first };
                let (scaled, crop) = p.map_or(((w, h), None), |p| (p.scaled, p.crop));
                let transform = BitmapTransform::new()?;
                transform.SetScaledWidth(scaled.0)?;
                transform.SetScaledHeight(scaled.1)?;
                transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
                if let Some(crop) = crop { transform.SetBounds(bounds(crop))?; }
                let deep = matches!(format, Format::Png | Format::Tiff) && matches!(frame.BitmapPixelFormat()?, BitmapPixelFormat::Rgba16 | BitmapPixelFormat::Gray16);
                let (pixel, alpha) = if deep { (BitmapPixelFormat::Rgba16, frame.BitmapAlphaMode()?) } else { (BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied) };
                let color = if format == Format::Tiff { ColorManagementMode::ColorManageToSRgb } else { ColorManagementMode::DoNotColorManage };
                let data = frame.GetPixelDataTransformedAsync(pixel, alpha, &transform, ExifOrientationMode::IgnoreExifOrientation, color)?.join()?.DetachPixelData()?;
                let (out_w, out_h) = crop.map_or(scaled, |c| (c.2, c.3));
                encoder.SetPixelData(pixel, alpha, out_w, out_h, dpi_x, dpi_y, &data)?;
                if let (Ok(from), Ok(to)) = (frame.BitmapProperties(), encoder.BitmapProperties()) {
                    if !settings.remove_metadata && same == Some(format) { copy_native(&from, &to, format); }
                    copy_known(&from, &to, if settings.remove_metadata { &RENDERING } else { &KNOWN }, format == Format::Tiff);
                }
            }
            encoder.FlushAsync()?.join()?;
        }
        output.cast::<windows::Foundation::IClosable>()?.Close()
    };
    let written = write();
    if written.is_err() { _ = std::fs::remove_file(&path); }
    _ = input.cast::<windows::Foundation::IClosable>()?.Close();
    written.map(|()| path)
}

fn recycle(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT).0 as u16, ..Default::default() };
    unsafe { SHFileOperationW(&mut operation) };
}

/// `ReplaceFile` may fail halfway, with the original already under the name of the backup: it goes back
/// first. If it cannot, both files stay.
fn undo_replace(file: &Path, backup: &Path, output: &Path) {
    if file.symlink_metadata().is_err() {
        if std::fs::rename(backup, file).is_err() { return; }
    } else {
        _ = std::fs::remove_file(backup);
    }
    _ = std::fs::remove_file(output);
}

/// Resizes one image into `destination` or next to it, and answers where the result is.
pub fn resize(file: &Path, destination: Option<&Path>, settings: &Settings) -> Result<PathBuf> {
    _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let folder = destination.or(file.parent()).ok_or_else(|| failure("no folder"))?;
    let modified = if settings.keep_date { std::fs::metadata(file).and_then(|m| m.modified()).ok() } else { None };
    let mut path = encode(file, folder, settings)?;
    let mut backup = None;
    if settings.replace {
        let stem = file.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
        let extension = file.extension().map(|s| s.to_string_lossy()).unwrap_or_default();
        // Only reserved: ReplaceFile writes over it
        let reserved = create_new(file.parent().unwrap_or(folder), &format!("{stem}.bak"), &extension).map_err(io_failure)?;
        let replaced = unsafe { ReplaceFileW(&HSTRING::from(file), &HSTRING::from(path.as_path()), &HSTRING::from(reserved.as_path()), REPLACEFILE_IGNORE_MERGE_ERRORS, None, None) };
        if let Err(e) = replaced {
            undo_replace(file, &reserved, &path);
            return Err(e);
        }
        path = file.to_path_buf();
        backup = Some(reserved);
    }
    if let Some(time) = modified {
        std::fs::File::options().write(true).open(&path).and_then(|f| f.set_modified(time)).map_err(io_failure)?;
    }
    if let Some(backup) = backup { recycle(&backup); }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resize::{Fit, Size, Unit};

    fn image(path: &Path, format: Format, width: u32, height: u32) {
        std::fs::File::create(path).unwrap();
        let stream = open(path, true).unwrap();
        let encoder = BitmapEncoder::CreateAsync(format.encoder().unwrap(), &stream).unwrap().join().unwrap();
        let data = vec![200u8; (width * height * 4) as usize];
        encoder.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, width, height, 96.0, 96.0, &data).unwrap();
        if format == Format::Jpeg {
            let set = BitmapPropertySet::new().unwrap();
            let title = PropertyValue::CreateString(&"Canon".into()).unwrap();
            set.Insert(&"System.Photo.CameraModel".into(), &BitmapTypedValue::Create(&title, PropertyType::String).unwrap()).unwrap();
            encoder.BitmapProperties().unwrap().SetPropertiesAsync(&set).unwrap().join().unwrap();
        }
        encoder.FlushAsync().unwrap().join().unwrap();
        stream.cast::<windows::Foundation::IClosable>().unwrap().Close().unwrap();
    }

    fn info(path: &Path) -> ((u32, u32), Option<String>) {
        let decoder = BitmapDecoder::CreateAsync(&open(path, false).unwrap()).unwrap().join().unwrap();
        let model = decoder.BitmapProperties().ok().and_then(|p| pairs(&p.cast().unwrap(), &["System.Photo.CameraModel"]).pop());
        ((decoder.PixelWidth().unwrap(), decoder.PixelHeight().unwrap()), model.map(|m| m.1.Value().unwrap().cast::<windows::Foundation::IPropertyValue>().unwrap().GetString().unwrap().to_string_lossy()))
    }

    fn folder(name: &str) -> PathBuf {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let folder = std::env::temp_dir().join(format!("toysrust-resize-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn settings(width: f64, height: f64) -> Settings {
        Settings { custom: Size::new("s", Fit::Fit, width, height, Unit::Pixel), selected: 4, ..Settings::default() }
    }

    #[test]
    fn a_failed_replace_keeps_the_original() {
        let folder = folder("undo");
        let [file, backup, output] = ["a.png", "a.bak.png", "a (1).png"].map(|n| folder.join(n));
        let there = || [&file, &backup, &output].map(|f| std::fs::read_to_string(f).ok());
        let only = [Some("original".to_string()), None, None];
        for (file, backup) in [(Some("original"), ""), (None, "original")] {
            if let Some(text) = file { std::fs::write(folder.join("a.png"), text).unwrap(); }
            std::fs::write(folder.join("a.bak.png"), backup).unwrap();
            std::fs::write(&output, "resized").unwrap();
            undo_replace(&folder.join("a.png"), &folder.join("a.bak.png"), &output);
            assert_eq!(there(), only);
            std::fs::remove_file(folder.join("a.png")).unwrap();
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn writes_images() {
        let folder = folder("write");
        let (jpg, png, other) = (folder.join("a.jpg"), folder.join("b.PNG"), folder.join("c.dat"));
        image(&jpg, Format::Jpeg, 64, 32);
        image(&png, Format::Png, 32, 64);
        std::fs::write(&other, b"not an image").unwrap();

        let out = resize(&jpg, None, &settings(16.0, 16.0)).unwrap();
        assert_eq!((out.clone(), info(&out)), (folder.join("a (s).jpg"), ((16, 8), Some("Canon".into()))));
        assert_eq!(resize(&jpg, None, &settings(16.0, 16.0)).unwrap(), folder.join("a (s) (1).jpg"));
        let stripped = Settings { remove_metadata: true, file_name: "sub\\%1 %5x%6".into(), ..settings(16.0, 16.0) };
        let out = resize(&jpg, None, &stripped).unwrap();
        assert_eq!((out.clone(), info(&out)), (folder.join("sub\\a 16x8.jpg"), ((16, 8), None)));

        // Nothing to do to the pixels: the image is copied as it is, with its date
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&png).unwrap().set_modified(old).unwrap();
        let out = resize(&png, Some(&folder.join("to")), &Settings { shrink_only: true, keep_date: true, ..settings(500.0, 500.0) }).unwrap();
        assert_eq!((out.clone(), info(&out).0, std::fs::metadata(&out).unwrap().modified().unwrap()), (folder.join("to\\b (s).PNG"), (32, 64), old));

        let failed = crate::resize::resize_all(&[png.clone(), other.clone()], None, &settings(8.0, 8.0), &Default::default(), |_| ());
        assert_eq!((failed.len(), &failed[0].0), (1, &other));
        assert_eq!(info(&folder.join("b (s).PNG")).0, (4, 8));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    #[ignore = "sends a file to the recycle bin"]
    fn replaces_the_original() {
        let folder = folder("replace");
        let png = folder.join("a.png");
        image(&png, Format::Png, 64, 32);
        assert_eq!(resize(&png, None, &Settings { replace: true, ..settings(16.0, 16.0) }).unwrap(), png);
        assert_eq!(info(&png).0, (16, 8));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
