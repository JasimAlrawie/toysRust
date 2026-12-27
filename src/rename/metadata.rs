//! `$CAMERA_MAKE`, `$TITLE`... in a new name: what the image says about itself, read with WIC.
use super::names::MAX_PATH;
use std::path::Path;
use windows::Win32::Foundation::{FILETIME, GENERIC_READ, SYSTEMTIME};
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, GUID_ContainerFormatHeif, GUID_ContainerFormatTiff, IWICImagingFactory, IWICMetadataQueryReader, WICDecodeMetadataCacheOnLoad};
use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
use windows::Win32::System::Variant::*;
use windows::core::{HSTRING, Result};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source { #[default] Exif, Xmp }

/// Token (without the dollar) and its text, already fit for a file name.
pub type Patterns = Vec<(&'static str, String)>;

#[derive(Clone, Copy)]
enum Kind { Text, Number, Iso, Aperture, Shutter, Focal, Flash, Bias, Altitude }

/// Below `/app1/ifd` in a JPEG and `/ifd` in TIFF and HEIF.
const EXIF: [(&str, &str, Kind); 17] = [
    ("CAMERA_MAKE", "{ushort=271}", Kind::Text), ("CAMERA_MODEL", "{ushort=272}", Kind::Text), ("LENS", "exif/{ushort=42036}", Kind::Text),
    ("ISO", "exif/{ushort=34855}", Kind::Iso), ("APERTURE", "exif/{ushort=33437}", Kind::Aperture), ("SHUTTER", "exif/{ushort=33434}", Kind::Shutter),
    ("FOCAL", "exif/{ushort=37386}", Kind::Focal), ("FLASH", "exif/{ushort=37385}", Kind::Flash), ("WIDTH", "exif/{ushort=40962}", Kind::Number),
    ("HEIGHT", "exif/{ushort=40963}", Kind::Number), ("AUTHOR", "{ushort=315}", Kind::Text), ("COPYRIGHT", "{ushort=33432}", Kind::Text),
    ("EXPOSURE_BIAS", "exif/{ushort=37380}", Kind::Bias), ("ORIENTATION", "{ushort=274}", Kind::Number), ("COLOR_SPACE", "exif/{ushort=40961}", Kind::Number),
    ("ALTITUDE", "gps/{ushort=6}", Kind::Altitude), ("DATE_TAKEN", "exif/{ushort=36867}", Kind::Text),
];
const COORDINATES: [&str; 2] = ["LATITUDE", "LONGITUDE"];
const XMP: [(&str, &str); 13] = [
    ("AUTHOR", "dc:creator"), ("CREATOR", "dc:creator"), ("RIGHTS", "xmpRights:WebStatement"), ("COPYRIGHT", "xmpRights:WebStatement"),
    ("TITLE", "dc:title/x-default"), ("DESCRIPTION", "dc:description/x-default"), ("SUBJECT", "dc:subject"), ("CREATOR_TOOL", "xmp:CreatorTool"),
    ("DOCUMENT_ID", "xmpMM:DocumentID"), ("INSTANCE_ID", "xmpMM:InstanceID"), ("ORIGINAL_DOCUMENT_ID", "xmpMM:OriginalDocumentID"),
    ("VERSION_ID", "xmpMM:VersionID"), ("CREATE_DATE", "xmp:CreateDate"),
];
const DATE_TAKEN: [&str; 7] = ["DATE_TAKEN_YYYY", "DATE_TAKEN_YY", "DATE_TAKEN_MM", "DATE_TAKEN_DD", "DATE_TAKEN_HH", "DATE_TAKEN_mm", "DATE_TAKEN_SS"];
const CREATE_DATE: [&str; 7] = ["CREATE_DATE_YYYY", "CREATE_DATE_YY", "CREATE_DATE_MM", "CREATE_DATE_DD", "CREATE_DATE_HH", "CREATE_DATE_mm", "CREATE_DATE_SS"];

/// The tokens a source knows.
pub fn tokens(source: Source) -> Vec<&'static str> {
    let (plain, dates): (Vec<_>, _) = match source {
        Source::Exif => (EXIF.iter().map(|f| f.0).chain(COORDINATES).collect(), DATE_TAKEN),
        Source::Xmp => (XMP.iter().map(|f| f.0).collect(), CREATE_DATE),
    };
    plain.into_iter().filter(|t| *t != "DATE_TAKEN" && *t != "CREATE_DATE").chain(dates).collect()
}

/// Whether a file can have metadata at all. By its extension, to leave the rest closed.
pub fn supports(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jpg", "jpeg", "png", "tif", "tiff", "heic", "heif", "avif"].iter().any(|s| e.eq_ignore_ascii_case(s)))
}

pub fn uses_tokens(template: &[u16], source: Source) -> bool {
    let template = String::from_utf16_lossy(template);
    template.contains('$') && tokens(source).iter().any(|t| template.contains(&format!("${t}")))
}

/// Replaces the tokens of both sources: one without a value stays, so the user sees it is missing.
/// `None` if the result does not fit a path.
pub fn expand(template: &[u16], values: &Patterns) -> Option<Vec<u16>> {
    let known = [tokens(Source::Exif), tokens(Source::Xmp)].concat();
    let (mut out, mut i) = (Vec::with_capacity(template.len()), 0);
    let dollar = b'$' as u16;
    while i < template.len() {
        if template[i] != dollar { out.push(template[i]); i += 1; continue; }
        let run = template[i..].iter().take_while(|&&c| c == dollar).count();
        i += run;
        let is_next = |t: &&&str| template[i..].iter().copied().take(t.len()).eq(t.bytes().map(u16::from));
        let token = if run % 2 == 1 { known.iter().filter(is_next).max_by_key(|t| t.len()) } else { None };
        out.extend(std::iter::repeat_n(dollar, if token.is_some() || run % 2 == 0 { run / 2 } else { run }));
        if let Some(token) = token {
            match values.iter().find(|(t, v)| t == token && !v.is_empty()) { Some((_, v)) => out.extend(v.encode_utf16()), None => { out.push(dollar); out.extend(token.encode_utf16()); } }
            i += token.len();
        }
    }
    (out.len() < MAX_PATH).then_some(out)
}

#[derive(Debug, PartialEq)]
enum Value { Text(String), Int(i64), Real(f64), Rational(u64), Bytes(Vec<u8>), Rationals(Vec<u64>), Other }

fn ratio(v: u64) -> Option<f64> { let (n, d) = (v as u32, (v >> 32) as u32); (d != 0).then_some(n as f64 / d as f64) }
fn signed_ratio(v: u64) -> Option<f64> { let (n, d) = (v as i32, (v >> 32) as i32); (d != 0).then_some(n as f64 / d as f64) }
fn rational_at(bytes: &[u8], i: usize) -> Option<u64> { Some(u64::from_le_bytes(bytes.get(i * 8..i * 8 + 8)?.try_into().ok()?)) }

impl Value {
    fn from(v: &PROPVARIANT) -> Value {
        unsafe {
            let v = &v.Anonymous.Anonymous;
            let u = &v.Anonymous;
            const VECTOR_UI1: u16 = VT_VECTOR.0 | VT_UI1.0;
            const VECTOR_UI8: u16 = VT_VECTOR.0 | VT_UI8.0;
            match v.vt {
                VT_LPWSTR if !u.pwszVal.is_null() => Value::Text(String::from_utf16_lossy(u.pwszVal.as_wide())),
                VT_LPSTR if !u.pszVal.is_null() => Value::Text(String::from_utf8_lossy(u.pszVal.as_bytes()).into()),
                VT_BSTR => Value::Text(String::from_utf16_lossy(&u.bstrVal)),
                VT_I1 => Value::Int(u.cVal.into()),
                VT_I2 => Value::Int(u.iVal.into()),
                VT_I4 => Value::Int(u.lVal.into()),
                VT_UI1 => Value::Int(u.bVal.into()),
                VT_UI2 => Value::Int(u.uiVal.into()),
                VT_UI4 => Value::Int(u.ulVal.into()),
                VT_R4 => Value::Real(u.fltVal.into()),
                VT_R8 => Value::Real(u.dblVal),
                VT_I8 | VT_UI8 => Value::Rational(u.uhVal),
                VARENUM(VECTOR_UI1) if !u.caub.pElems.is_null() => Value::Bytes(std::slice::from_raw_parts(u.caub.pElems, u.caub.cElems as usize).to_vec()),
                VARENUM(VECTOR_UI8) if !u.cauh.pElems.is_null() => Value::Rationals(std::slice::from_raw_parts(u.cauh.pElems, u.cauh.cElems as usize).to_vec()),
                _ => Value::Other,
            }
        }
    }

    fn text(self) -> Option<String> {
        let Value::Text(s) = self else { return None };
        let s = s.trim_matches([' ', '\t', '\r', '\n']);
        (!s.is_empty()).then(|| s.to_string())
    }
    fn int(&self) -> Option<i64> { match *self { Value::Int(n) => Some(n), Value::Rational(n) => Some(n as i64), _ => None } }
    /// Some codecs swap the two halves of a fraction.
    fn real(&self) -> Option<f64> {
        match self {
            Value::Real(n) => Some(*n),
            Value::Int(n) => Some(*n as f64),
            &Value::Rational(n) => Some(ratio(n).or_else(|| ratio(n.rotate_left(32))).unwrap_or(n as f64)),
            Value::Bytes(b) => ratio(rational_at(b, 0)?),
            _ => None,
        }
    }
    fn signed(&self) -> Option<f64> {
        match self {
            &Value::Rational(n) => Some(signed_ratio(n).or_else(|| signed_ratio(n.rotate_left(32))).unwrap_or(0.0)),
            Value::Bytes(b) => Some(signed_ratio(rational_at(b, 0)?).unwrap_or(0.0)),
            _ => self.real(),
        }
    }
    fn altitude(&self) -> f64 {
        match self { &Value::Rational(n) => ratio(n), Value::Bytes(b) => rational_at(b, 0).and_then(ratio), _ => None }.unwrap_or(0.0)
    }
    /// Degrees, minutes and seconds.
    fn angle(&self) -> f64 {
        let part = |i| match self { Value::Rationals(v) => v.get(i).copied(), Value::Bytes(b) => rational_at(b, i), _ => None };
        let (Some(d), Some(m), Some(s)) = (part(0), part(1), part(2)) else { return 0.0 };
        [d, m, s].iter().zip([1.0, 60.0, 3600.0]).map(|(&v, by)| ratio(v).unwrap_or(0.0) / by).sum()
    }
}

fn format_value(kind: Kind, v: Value) -> Option<String> {
    Some(match kind {
        Kind::Text => v.text()?,
        Kind::Number => v.int()?.to_string(),
        Kind::Iso => match v.int()? { n if n > 0 => format!("ISO {n}"), _ => "ISO".into() },
        Kind::Aperture => format!("f/{:.1}", v.real()?),
        Kind::Shutter => shutter(v.real()?),
        Kind::Focal => format!("{}mm", v.real()? as i32),
        Kind::Flash => if v.int()? & 1 == 0 { "Flash Off" } else { "Flash On" }.into(),
        Kind::Bias => format!("{:.2}", v.signed()?),
        Kind::Altitude => format!("{:.2} m", v.altitude()),
    })
}

fn shutter(seconds: f64) -> String {
    if seconds <= 0.0 { return "0".into(); }
    if seconds >= 1.0 { return format!("{seconds:.1}s"); }
    match (1.0 / seconds).round() { n if n <= 1.0 => format!("{seconds:.3}s"), n => format!("1/{n:.0}s") }
}

fn coordinate(degrees: f64, [positive, negative]: [char; 2]) -> String {
    let (abs, side) = (degrees.abs(), if degrees >= 0.0 { positive } else { negative });
    format!("{}°{:.2}'{side}", abs as i32, abs.fract() * 60.0)
}

fn sanitize(s: &str) -> String {
    s.replace(|c: char| c < ' ' || r#"<>:"/\|?*"#.contains(c), "_").trim_end_matches(['.', ' ']).to_string()
}

/// EXIF's `2024:03:15 14:30:45.123`, or ISO 8601 whose offset, if any, converts it to local time.
fn parse_date(date: &str) -> Option<SYSTEMTIME> {
    let b = date.as_bytes();
    let number = |at: usize, len: usize| b.get(at..at + len)?.iter().try_fold(0u16, |n, c| c.is_ascii_digit().then(|| n * 10 + (c - b'0') as u16));
    let is = |at: usize, c: &[u8]| b.get(at).is_some_and(|b| c.contains(b));
    let exif = is(4, b":");
    let time = if exif { 11 } else { date.find('T').or_else(|| date.find(' '))? + 1 };
    let separator: &[u8] = if exif { b":" } else { b"-" };
    if b.len() < 19 || !is(4, separator) || !is(7, separator) || !is(time - 1, b" T") || !is(time + 2, b":") || !is(time + 5, b":") { return None; }
    let mut t = SYSTEMTIME { wYear: number(0, 4)?, wMonth: number(5, 2)?, wDay: number(8, 2)?, wHour: number(time, 2)?, wMinute: number(time + 3, 2)?, wSecond: number(time + 6, 2)?, ..Default::default() };
    let mut i = time + 8;
    if is(i, b".,") {
        let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        t.wMilliseconds = (0..3).fold(0, |ms, d| ms * 10 + if d < digits { (b[i + 1 + d] - b'0') as u16 } else { 0 });
        i += 1 + digits;
    }
    let mut utc = FILETIME::default();
    unsafe { SystemTimeToFileTime(&t, &mut utc).ok()?; } // checks the ranges
    if exif { return Some(t); }
    let offset = match b.get(i) {
        Some(b'Z' | b'z') => { i += 1; Some(0) }
        Some(&sign @ (b'+' | b'-')) => {
            let hours = number(i + 1, 2)? as i64;
            i += 3;
            if is(i, b":") { i += 1; }
            let minutes = match number(i, 2) { Some(m) => { i += 2; m as i64 } None => 0 };
            if hours > 23 || minutes > 59 { return None; }
            Some((hours * 60 + minutes) * if sign == b'-' { -1 } else { 1 })
        }
        _ => None,
    };
    if !date.get(i..)?.trim().is_empty() { return None; }
    if let Some(minutes) = offset {
        let ticks = ((utc.dwHighDateTime as i64) << 32 | utc.dwLowDateTime as i64) - minutes * 600_000_000;
        let mut local = FILETIME::default();
        unsafe {
            FileTimeToLocalFileTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut local).ok()?;
            FileTimeToSystemTime(&local, &mut t).ok()?;
        }
    }
    Some(t)
}

fn date_patterns(names: [&'static str; 7], t: SYSTEMTIME) -> impl Iterator<Item = (&'static str, String)> {
    let two = |n: u16| format!("{n:02}");
    names.into_iter().zip([format!("{:04}", t.wYear), two(t.wYear % 100), two(t.wMonth), two(t.wDay), two(t.wHour), two(t.wMinute), two(t.wSecond)])
}

/// Reads every token of `source` that the image has. COM must be initialized in this thread.
pub fn read(path: &Path, source: Source) -> Result<Patterns> {
    let (reader, is_ifd) = unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnLoad)?;
        let format = decoder.GetContainerFormat()?;
        (decoder.GetFrame(0)?.GetMetadataQueryReader()?, format == GUID_ContainerFormatHeif || format == GUID_ContainerFormatTiff)
    };
    let mut out = match source { Source::Exif => exif_patterns(&reader, if is_ifd { "/ifd/" } else { "/app1/ifd/" }), Source::Xmp => xmp_patterns(&reader) };
    for (_, v) in &mut out { *v = sanitize(v); }
    Ok(out)
}

fn query(reader: &IWICMetadataQueryReader, path: &str) -> Option<Value> {
    let mut v = PROPVARIANT::default();
    unsafe { reader.GetMetadataByName(&HSTRING::from(path), &mut v) }.ok()?;
    Some(Value::from(&v))
}

fn exif_patterns(reader: &IWICMetadataQueryReader, root: &str) -> Patterns {
    let get = |tag: &str| query(reader, &format!("{root}{tag}"));
    let mut out = vec![];
    for (name, tag, kind) in EXIF {
        let Some(text) = get(tag).and_then(|v| format_value(kind, v)) else { continue };
        if name == "DATE_TAKEN" { out.extend(parse_date(&text).into_iter().flat_map(|t| date_patterns(DATE_TAKEN, t))); } else { out.push((name, text)); }
    }
    if let (Some(latitude), Some(longitude)) = (get("gps/{ushort=2}"), get("gps/{ushort=4}")) {
        let sides = [(COORDINATES[0], latitude, "gps/{ushort=1}", ['N', 'S']), (COORDINATES[1], longitude, "gps/{ushort=3}", ['E', 'W'])];
        for (name, angle, side, letters) in sides {
            let negative = matches!(get(side), Some(Value::Text(s)) if s == letters[1].to_string());
            out.push((name, coordinate(if negative { -angle.angle() } else { angle.angle() }, letters)));
        }
    }
    out
}

fn xmp_patterns(reader: &IWICMetadataQueryReader) -> Patterns {
    let get = |name: &str| query(reader, &format!("/xmp/{name}"));
    let mut out = vec![];
    for (name, path) in XMP {
        // Lists; the original also stops at 50. A blank author is skipped, a blank subject ends them
        let list: Vec<String> = if path == "dc:creator" { (0..50).map_while(|i| get(&format!("{path}/{{ulong={i}}}"))).filter_map(Value::text).collect() }
            else if path == "dc:subject" { (0..50).map_while(|i| get(&format!("{path}/{{ulong={i}}}"))?.text()).collect() } else { vec![] };
        let text = if !list.is_empty() { Some(list.join("; ")) } else if path == "dc:subject" { None } else { get(path).and_then(Value::text) };
        let Some(text) = text else { continue };
        if name == "CREATE_DATE" { out.extend(parse_date(&text).into_iter().flat_map(|t| date_patterns(CREATE_DATE, t))); } else { out.push((name, text)); }
    }
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// The test images of PowerToys (CC BY-SA, so not copied here): `None` without its source next to this repository.
    pub fn sample(name: &str) -> Option<PathBuf> {
        _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let found = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().map(|d| d.join("PowerToys/src/modules/powerrename/unittests/testdata").join(name)).find(|p| p.exists());
        if found.is_none() { eprintln!("skipped: {name} is not here"); }
        found
    }
    fn expanded(template: &str, values: &[(&'static str, &str)]) -> String {
        let values = values.iter().map(|&(t, v)| (t, v.to_string())).collect();
        String::from_utf16(&expand(&template.encode_utf16().collect::<Vec<_>>(), &values).unwrap()).unwrap()
    }
    fn get<'a>(p: &'a Patterns, token: &str) -> Option<&'a str> { p.iter().find(|x| x.0 == token).map(|x| x.1.as_str()) }
    const fn rational(n: u32, d: u32) -> u64 { (d as u64) << 32 | n as u64 }

    #[test]
    fn tokens_in_names() {
        let make = ("CAMERA_MAKE", "Canon");
        let iso = ("ISO", "ISO 400");
        for (template, values, expected) in [
            ("photo_$CAMERA_MAKE_$ISO", &[make, iso][..], "photo_Canon_ISO 400"),
            ("photo_$CAMERA_MAKE_$ISO", &[make], "photo_Canon_$ISO"),
            ("photo_$CAMERA_MAKE_$ISO", &[make, ("ISO", "")], "photo_Canon_$ISO"),
            ("photo_$$_$ISO", &[iso], "photo_$_ISO 400"),
            ("photo_$$$$price", &[iso], "photo_$$price"),
            ("photo_$$$ISO", &[iso], "photo_$ISO 400"),
            ("photo_$DATE_TAKEN_YYYY", &[("DATE_TAKEN_YYYY", "2024"), ("DATE_TAKEN_YY", "24")], "photo_2024"),
            ("$DATE_TAKEN_YY", &[("DATE_TAKEN_YYYY", "2024"), ("DATE_TAKEN_YY", "24")], "24"),
            ("$DATE_TAKEN_YYYY-$CAMERA_MAKE-$CAMERA_MODEL-$ISO", &[make, iso, ("CAMERA_MODEL", "EOS R5"), ("DATE_TAKEN_YYYY", "2024")], "2024-Canon-EOS R5-ISO 400"),
            ("photo_$CAMERA_MAKE_$INVALID_PATTERN", &[make], "photo_Canon_$INVALID_PATTERN"),
            ("photo_name_without_patterns", &[make], "photo_name_without_patterns"),
            ("photo_$ISO$", &[iso], "photo_ISO 400$"),
            ("photo$$$", &[], "photo$$$"),
            ("$$price_$CAMERA_MAKE_$$$ISO_$APERTURE_$LENS_$$end", &[make, iso, ("APERTURE", "f/2.8"), ("LENS", "")], "$price_Canon_$ISO 400_f/2.8_$LENS_$end"),
            ("photo_$WIDTH x $HEIGHT_$FOCAL_$SHUTTER_$FLASH", &[("WIDTH", "4000"), ("HEIGHT", "3000"), ("FOCAL", "50mm"), ("SHUTTER", "1/100s"), ("FLASH", "Flash Off")], "photo_4000 x 3000_50mm_1/100s_Flash Off"),
            ("$CREATE_DATE_YYYY-$TITLE-by-$CREATOR", &[("TITLE", "Sunset"), ("CREATOR", "John Doe"), ("CREATE_DATE_YYYY", "2024")], "2024-Sunset-by-John Doe"),
            ("$DATE_TAKEN_HH-$DATE_TAKEN_mm-$DATE_TAKEN_MM", &[("DATE_TAKEN_HH", "14"), ("DATE_TAKEN_mm", "30"), ("DATE_TAKEN_MM", "03")], "14-30-03"),
            ("$TITLE - $DESCRIPTION", &[("TITLE", "Photo (with) [brackets] & symbols!"), ("DESCRIPTION", "Test: value; with, punctuation.")], "Photo (with) [brackets] & symbols! - Test: value; with, punctuation."),
            ("$CAMERA_MAKE$CAMERA_MODEL", &[make, ("CAMERA_MODEL", "R5")], "CanonR5"),
            ("$CAMERA_MAKE_photo", &[make], "Canon_photo"),
            ("$camera_make", &[make], "$camera_make"),
            ("photo_$ISO_$CAMERA_MAKE", &[], "photo_$ISO_$CAMERA_MAKE"),
            ("photo$$$$$$$$name", &[], "photo$$$$name"),
            ("$$$$", &[], "$$"),
            ("$TITLE-$CREATOR", &[("TITLE", "照片_фото_φωτογραφία"), ("CREATOR", "张三_Иван")], "照片_фото_φωτογραφία-张三_Иван"),
            ("price$100", &[], "price$100"),
            ("cost_$123.45", &[], "cost_$123.45"),
        ] {
            assert_eq!(expanded(template, values), expected, "{template}");
        }
        assert!(uses_tokens(&"a$ISO".encode_utf16().collect::<Vec<_>>(), Source::Exif) && !uses_tokens(&"a$ISO".encode_utf16().collect::<Vec<_>>(), Source::Xmp));
    }

    #[test]
    fn formats() {
        let real = |kind, v| format_value(kind, Value::Real(v)).unwrap();
        for (v, expected) in [(2.8, "f/2.8"), (1.4, "f/1.4"), (22.0, "f/22.0"), (5.66666, "f/5.7"), (0.0, "f/0.0")] { assert_eq!(real(Kind::Aperture, v), expected); }
        for (v, expected) in [(0.002, "1/500s"), (0.0001, "1/10000s"), (2.5, "2.5s"), (1.0, "1.0s"), (0.5, "1/2s"), (0.0, "0"), (-1.0, "0")] { assert_eq!(real(Kind::Shutter, v), expected); }
        for (v, expected) in [(400, "ISO 400"), (100, "ISO 100"), (12800, "ISO 12800"), (0, "ISO"), (-100, "ISO")] { assert_eq!(format_value(Kind::Iso, Value::Int(v)).unwrap(), expected); }
        for (v, expected) in [(0, "Flash Off"), (1, "Flash On"), (5, "Flash On"), (16, "Flash Off")] { assert_eq!(format_value(Kind::Flash, Value::Int(v)).unwrap(), expected); }
        for (v, sides, expected) in [(40.7128, ['N', 'S'], "40°42.77'N"), (-33.8688, ['N', 'S'], "33°52.13'S"), (151.2093, ['E', 'W'], "151°12.56'E"), (-74.0060, ['E', 'W'], "74°0.36'W"), (0.0, ['N', 'S'], "0°0.00'N")] {
            assert_eq!(coordinate(v, sides), expected);
        }
        for (s, expected) in [("Canon EOS 5D", "Canon EOS 5D"), ("Photo:001", "Photo_001"), ("Photos/2024\\January", "Photos_2024_January"), ("<Test>:File|Name*?.txt", "_Test__File_Name__.txt"), ("Photo \"Best Shot\"", "Photo _Best Shot_"), ("filename.", "filename"), ("name . .", "name"), ("a\tb", "a_b"), ("", "")] {
            assert_eq!(sanitize(s), expected);
        }
    }

    #[test]
    fn rationals() {
        assert!((Value::Rationals(vec![rational(26, 1), rational(349510, 10000), rational(0, 1)]).angle() - 26.5825166667).abs() < 1e-7);
        assert_eq!(Value::Bytes([26, 1, 30, 1, 0, 1].iter().flat_map(|n: &u32| n.to_le_bytes()).collect()).angle(), 26.5);
        assert_eq!(Value::Rationals(vec![rational(26, 1), rational(30, 1)]).angle(), 0.0);
        assert_eq!(Value::Other.angle(), 0.0);
        assert_eq!(Value::Rational(rational(12345, 100)).altitude(), 123.45);
        assert_eq!(Value::Rational(rational(1, 0)).altitude(), 0.0);
        let bytes = |n: i32, d: i32| Value::Bytes([n.to_le_bytes(), d.to_le_bytes()].concat());
        assert_eq!([bytes(5, 2).real(), bytes(10, 5).real(), bytes(1000, 100).real(), bytes(5, 0).real(), bytes(0, 5).real()], [Some(2.5), Some(2.0), Some(10.0), None, Some(0.0)]);
        assert_eq!([bytes(5, 2).signed(), bytes(-5, 2).signed(), bytes(5, -2).signed(), bytes(-5, -2).signed(), bytes(5, 0).signed()], [Some(2.5), Some(-2.5), Some(-2.5), Some(2.5), Some(0.0)]);
        assert_eq!(format_value(Kind::Bias, bytes(-1, 3)).unwrap(), "-0.33");
    }

    #[test]
    fn dates() {
        let fields = |s| parse_date(s).map(|t| (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds));
        assert_eq!(fields("2024:03:15 14:30:45"), Some((2024, 3, 15, 14, 30, 45, 0)));
        assert_eq!(fields("2024:03:15 14:30:45.5"), Some((2024, 3, 15, 14, 30, 45, 500)));
        assert_eq!(fields("2024-03-15T14:30:45"), Some((2024, 3, 15, 14, 30, 45, 0)));
        for bad in ["", "2024:13:15 14:30:45", "2024:02:30 14:30:45", "2024-03-15T14:30:45junk", "2024-03-15", "0000:00:00 00:00:00", "2024-03-15T14:30:45+99:00", "áéíóúáéíóúáéíóú"] { assert_eq!(fields(bad), None, "{bad}"); }
        assert_eq!(fields("2024-03-15T14:30:45Z"), fields("2024-03-15T16:30:45+02:00"));
        assert_eq!(fields("2024-03-15T14:30:45Z"), fields("2024-03-15T09:00:45-0530"));
    }

    #[test]
    fn exif_of_images() {
        assert!(read(Path::new("nonexistent.jpg"), Source::Exif).is_err());
        let (Some(first), Some(second)) = (sample("exif_test.jpg"), sample("exif_test_2.jpg")) else { return };
        let p = read(&first, Source::Exif).unwrap();
        for (token, expected) in [
            ("CAMERA_MAKE", "samsung"), ("CAMERA_MODEL", "SM-G930P"), ("LENS", "Samsung Galaxy S7 Rear Camera"), ("ISO", "ISO 40"), ("APERTURE", "f_1.7"), ("SHUTTER", "1_1600s"),
            ("FOCAL", "4mm"), ("FLASH", "Flash Off"), ("EXPOSURE_BIAS", "0.00"), ("AUTHOR", "Carl Seibert (Exif)"), ("LATITUDE", "26°34.95'N"), ("LONGITUDE", "80°12.01'W"),
        ] {
            assert_eq!(get(&p, token), Some(expected), "{token}");
        }
        assert!(get(&p, "COPYRIGHT").unwrap().contains("Carl Seibert"));
        let p = read(&second, Source::Exif).unwrap();
        assert_eq!([get(&p, "WIDTH"), get(&p, "HEIGHT"), get(&p, "CAMERA_MAKE"), get(&p, "ISO")], [Some("1080"), Some("810"), None, None]);
    }

    #[test]
    fn xmp_of_images() {
        assert!(read(Path::new("nonexistent.jpg"), Source::Xmp).is_err());
        let (Some(first), Some(second)) = (sample("xmp_test.jpg"), sample("xmp_test_2.jpg")) else { return };
        let p = read(&first, Source::Xmp).unwrap();
        for (token, expected) in [
            ("TITLE", "object name here"), ("CREATOR", "Carl Seibert (XMP)"), ("AUTHOR", "Carl Seibert (XMP)"), ("RIGHTS", "metadatamatters.blog"), ("COPYRIGHT", "metadatamatters.blog"),
            ("SUBJECT", "keywords go here; keywords_ test image metadata; Users; carl; Documents; Websites; aa; carlsite; content; blog; sample; templates; metadata; all; fields; w; ps; hist.jpg"),
        ] {
            assert_eq!(get(&p, token), Some(expected), "{token}");
        }
        for (token, part) in [("DESCRIPTION", "This is a metadata test file"), ("CREATOR_TOOL", "Adobe Photoshop Lightroom"), ("DOCUMENT_ID", "xmp.did_"), ("INSTANCE_ID", "xmp.iid_")] { assert!(get(&p, token).unwrap().contains(part), "{token}"); }
        let date = |p: &Patterns| CREATE_DATE.map(|t| get(p, t).unwrap().to_string());
        let expected = |utc: &str| date_patterns(CREATE_DATE, parse_date(utc).unwrap()).map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(date(&p).to_vec(), expected("2017-05-29T21:19:21Z"));
        let p = read(&second, Source::Xmp).unwrap();
        assert_eq!(date(&p).to_vec(), expected("2017-12-20T02:27:28Z"));
        assert!(get(&p, "CREATOR_TOOL").unwrap().contains("Adobe Photoshop CS6"));
        for token in ["TITLE", "DESCRIPTION", "RIGHTS", "COPYRIGHT", "CREATOR", "AUTHOR", "SUBJECT"] { assert_eq!(get(&p, token), None, "{token}"); }
    }

    /// These need codecs that not every Windows has.
    #[test]
    fn exif_of_heif_and_avif() {
        if let Some(Ok(p)) = sample("heif_test.heic").map(|f| read(&f, Source::Exif)) {
            assert_eq!(get(&p, "CAMERA_MAKE"), Some("Apple"));
            assert!(get(&p, "CAMERA_MODEL").unwrap().contains("iPhone"));
            for token in ["ISO", "APERTURE", "SHUTTER", "FOCAL", "WIDTH", "HEIGHT", "DATE_TAKEN_YYYY"] { assert!(get(&p, token).is_some(), "{token}"); }
        } else { eprintln!("skipped: no HEIF codec"); }
        if let Some(r) = sample("avif_test.avif").map(|f| read(&f, Source::Exif)) { eprintln!("avif: {r:?}"); }
    }
}
