//! The clipboard as it travels (`Clipboard.cs` and `FormHelper.cs`): text as deflated UTF-16 with
//! its formats joined, images as picture files, and a 1024 byte header `size*name` before the data
//! on the clipboard port.
use std::io::{self, Read, Write};

/// Data up to this size is sent at once; bigger data is fetched when the pointer goes there.
pub const INSTANT: usize = 1024 * 1024;
/// Biggest copied file that is offered; dropped files have no limit.
pub const MAX_FILE: u64 = 100 * 1024 * 1024;
pub const MAX_TEXT: usize = 20 * 1024 * 1024;
pub const MAX_IMAGE: usize = 50 * 1024 * 1024;
pub const HEADER: usize = 1024;
/// Bytes of clipboard data in each message package.
pub const CHUNK: usize = 48;
const SEPARATOR: &str = "{4CFF57F7-BEDD-43d5-AE8F-27A61E886F2F}";

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Text {
    pub plain: Option<String>,
    pub rtf: Option<String>,
    pub html: Option<String>,
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn from_utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).collect();
    String::from_utf16_lossy(&units)
}

/// None if there is nothing, or too much.
pub fn pack(t: &Text) -> Option<Vec<u8>> {
    let mut joined = String::new();
    for (tag, value) in [("TXT", &t.plain), ("RTF", &t.rtf), ("HTM", &t.html)] {
        if let Some(v) = value.as_deref().filter(|v| !v.is_empty()) {
            joined += tag;
            joined += v;
            joined += SEPARATOR;
        }
    }
    (!joined.is_empty() && joined.len() <= MAX_TEXT).then(|| miniz_oxide::deflate::compress_to_vec(&utf16(&joined), 6))
}

/// Bytes after the end of the compressed data are ignored, as they come padded.
pub fn unpack(data: &[u8]) -> Text {
    let mut raw = vec![0; data.len().saturating_mul(4).max(4096)];
    let joined = loop {
        let mut state = miniz_oxide::inflate::core::DecompressorOxide::new();
        let flags = miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let (status, _, written) = miniz_oxide::inflate::core::decompress(&mut state, data, &mut raw, 0, flags);
        match status {
            miniz_oxide::inflate::TINFLStatus::HasMoreOutput if raw.len() < 8 * MAX_TEXT => raw.resize(raw.len() * 2, 0),
            _ => break from_utf16(&raw[..written]),
        }
    };
    let mut text = Text::default();
    for (i, part) in joined.split(SEPARATOR).filter(|p| !p.trim_matches('\0').is_empty()).enumerate() {
        let (tag, rest) = part.split_at_checked(3).unwrap_or((part, ""));
        match tag.to_ascii_uppercase().as_str() {
            "TXT" => text.plain = Some(rest.into()),
            "RTF" => text.rtf = Some(rest.into()),
            "HTM" => text.html = Some(rest.into()),
            // Old versions sent the text bare.
            _ if i == 0 => text.plain = Some(part.into()),
            _ => {}
        }
    }
    text
}

pub fn write_header(to: &mut Vec<u8>, size: u64, name: &str) {
    let mut header = utf16(&format!("{size}*{name}"));
    header.resize(HEADER, 0);
    to.extend(header);
}

/// (size, name)
pub fn read_header(from: &mut impl Read) -> io::Result<(u64, String)> {
    let mut header = [0; HEADER];
    from.read_exact(&mut header)?;
    let line = from_utf16(&header).replace('\0', "");
    let (size, name) = line.split_once('*').ok_or(io::ErrorKind::InvalidData)?;
    let size = size.parse().map_err(|_| io::ErrorKind::InvalidData)?;
    Ok((size, name.split('*').next().unwrap_or("").to_string()))
}

/// The last part of a path sent by the other machine, which must not choose where we write.
pub fn file_name(path: &str) -> Option<&str> {
    let name = path.rsplit(['\\', '/', ':']).next()?.trim_end_matches([' ', '.']);
    (!name.is_empty() && !name.contains(['<', '>', '"', '|', '?', '*']) && !name.chars().any(char::is_control)).then_some(name)
}

/// Copies exactly `size` bytes, and then expects the end of the data.
pub fn copy_payload(from: &mut impl Read, to: &mut impl Write, size: u64) -> io::Result<()> {
    if io::copy(&mut from.take(size), to)? != size || from.read(&mut [0])? != 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    to.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trips_even_padded() {
        let t = Text { plain: Some("hola ñ €".into()), rtf: None, html: Some("<b>x</b>".repeat(1000)) };
        let mut data = pack(&t).unwrap();
        data.resize(data.len().next_multiple_of(CHUNK), 0);
        assert_eq!(unpack(&data), t);
        assert_eq!(pack(&Text::default()), None);
    }

    #[test]
    fn header_and_payload() {
        let mut data = vec![];
        write_header(&mut data, 3, "C:\\a\\b.txt");
        data.extend(b"abc");
        assert_eq!(data.len(), HEADER + 3);
        assert_eq!(&data[..4], [b'3', 0, b'*', 0]);
        let mut from = &data[..];
        let (size, name) = read_header(&mut from).unwrap();
        assert_eq!((size, name.as_str(), file_name(&name)), (3, "C:\\a\\b.txt", Some("b.txt")));
        let mut got = vec![];
        copy_payload(&mut from, &mut got, size).unwrap();
        assert_eq!(got, b"abc");
        assert!(copy_payload(&mut &b"ab"[..], &mut vec![], 3).is_err());
        assert_eq!((file_name("..\\.."), file_name("x\\a?b")), (None, None));
    }
}
