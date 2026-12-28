//! The MCCS capabilities string a monitor answers with, and the names of VCP codes and values.
use std::collections::BTreeMap;

pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;
pub const COLOR_PRESET: u8 = 0x14;
pub const INPUT_SOURCE: u8 = 0x60;
pub const VOLUME: u8 = 0x62;
pub const POWER_MODE: u8 = 0xD6;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Caps {
    pub model: String,
    pub mccs: String,
    /// Each supported code with its allowed values; none for a continuous one.
    pub codes: BTreeMap<u8, Vec<u32>>,
    /// Names the monitor gives to codes (`vcpname`).
    pub names: BTreeMap<u8, String>,
}

impl Caps {
    pub fn has(&self, code: u8) -> bool {
        self.codes.contains_key(&code)
    }
    pub fn values(&self, code: u8) -> &[u32] {
        self.codes.get(&code).map_or(&[], Vec::as_slice)
    }
    pub fn name(&self, code: u8) -> &str {
        self.names.get(&code).map_or_else(|| code_name(code), String::as_str)
    }
}

/// `name(content)` pieces, with parentheses nested inside the content.
fn segments(s: &str) -> Vec<(&str, &str)> {
    let b = s.as_bytes();
    let (mut at, mut found) = (0, vec![]);
    while at < b.len() {
        let start = at;
        while at < b.len() && (b[at].is_ascii_alphanumeric() || b[at] == b'_') {
            at += 1;
        }
        if at == start {
            // The closing parenthesis of the whole string, or noise.
            at += 1;
            continue;
        }
        let name = &s[start..at];
        while at < b.len() && b[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= b.len() || b[at] != b'(' {
            continue;
        }
        let (open, mut depth) = (at + 1, 0);
        while at < b.len() {
            match b[at] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            at += 1;
        }
        found.push((name, &s[open..at.min(b.len())]));
        at += 1;
    }
    found
}

fn hex(b: &[u8], at: usize) -> Option<u8> {
    let pair = b.get(at..at + 2)?;
    if !pair.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()
}

fn space(b: &[u8], at: &mut usize) {
    while b.get(*at).is_some_and(u8::is_ascii_whitespace) {
        *at += 1;
    }
}

/// `10 12 14(01 05)`, with or without spaces between the bytes.
fn entries(s: &str) -> Vec<(u8, Vec<u32>)> {
    let b = s.as_bytes();
    let (mut at, mut found) = (0, vec![]);
    while at < b.len() {
        let Some(code) = hex(b, at) else {
            at += 1;
            continue;
        };
        at += 2;
        space(b, &mut at);
        let mut values = vec![];
        if b.get(at) == Some(&b'(') {
            at += 1;
            while at < b.len() && b[at] != b')' {
                match hex(b, at) {
                    Some(v) => {
                        values.push(v as u32);
                        at += 2;
                    }
                    None => at += 1,
                }
            }
            at += 1;
        }
        found.push((code, values));
    }
    found
}

pub fn parse(text: &str) -> Caps {
    let text = text.trim();
    let inner = text.strip_prefix('(').unwrap_or(text);
    let mut caps = Caps::default();
    for (name, content) in segments(inner) {
        match name.to_ascii_lowercase().as_str() {
            "model" => caps.model = content.trim().into(),
            "mccs_ver" => caps.mccs = content.trim().into(),
            "vcp" => caps.codes = entries(content).into_iter().collect(),
            "vcpname" => {
                for (code, label) in segments(content) {
                    if let Ok(code) = u8::from_str_radix(code, 16) {
                        caps.names.insert(code, label.trim().into());
                        caps.codes.entry(code).or_default();
                    }
                }
            }
            _ => {}
        }
    }
    caps
}

/// PowerToys' `VcpNames`.
pub fn code_name(code: u8) -> &'static str {
    match code {
        0x00 => "Code Page",
        0x01 => "Degauss",
        0x02 => "New Control Value",
        0x03 => "Soft Controls",
        0x04 => "Restore Factory Defaults",
        0x05 => "Restore Brightness and Contrast",
        0x06 => "Restore Factory Geometry",
        0x08 => "Restore Color Defaults",
        0x0A => "Restore Factory TV Defaults",
        0x0B => "Color Temperature Increment",
        0x0C => "Color Temperature Request",
        0x0E => "Clock",
        0x0F | 0x8A => "Color Saturation",
        0x10 => "Brightness",
        0x11 => "Flesh Tone Enhancement",
        0x12 => "Contrast",
        0x13 => "Backlight Control",
        0x14 => "Select Color Preset",
        0x16 => "Video Gain: Red",
        0x17 => "User Color Vision Compensation",
        0x18 => "Video Gain: Green",
        0x1A => "Video Gain: Blue",
        0x1C => "Focus",
        0x1E => "Auto Setup",
        0x1F => "Auto Color Setup",
        0x20 => "Horizontal Position",
        0x22 => "Horizontal Size",
        0x24 => "Horizontal Pincushion",
        0x26 => "Horizontal Pincushion Balance",
        0x28 => "Horizontal Convergence R/B",
        0x29 => "Horizontal Convergence M/G",
        0x2A => "Horizontal Linearity",
        0x2C => "Horizontal Linearity Balance",
        0x2E => "Gray Scale Expansion",
        0x30 => "Vertical Position",
        0x32 => "Vertical Size",
        0x34 => "Vertical Pincushion",
        0x36 => "Vertical Pincushion Balance",
        0x38 => "Vertical Convergence R/B",
        0x39 => "Vertical Convergence M/G",
        0x3A => "Vertical Linearity",
        0x3C => "Vertical Linearity Balance",
        0x3E => "Clock Phase",
        0x40 => "Horizontal Parallelogram",
        0x41 => "Vertical Parallelogram",
        0x42 => "Horizontal Keystone",
        0x43 => "Vertical Keystone",
        0x44 => "Rotation",
        0x46 => "Top Corner Flare",
        0x48 => "Top Corner Hook",
        0x4A => "Bottom Corner Flare",
        0x4C => "Bottom Corner Hook",
        0x52 => "Active Control",
        0x54 => "Performance Preservation",
        0x56 => "Horizontal Moire",
        0x58 => "Vertical Moire",
        0x59 => "6 Axis Saturation: Red",
        0x5A => "6 Axis Saturation: Yellow",
        0x5B => "6 Axis Saturation: Green",
        0x5C => "6 Axis Saturation: Cyan",
        0x5D => "6 Axis Saturation: Blue",
        0x5E => "6 Axis Saturation: Magenta",
        0x60 => "Input Source",
        0x62 => "Audio Speaker Volume",
        0x63 => "Speaker Select",
        0x64 => "Audio: Microphone Volume",
        0x66 => "Ambient Light Sensor",
        0x6B | 0xDB => "Backlight Level: White",
        0x6C => "Video Black Level: Red",
        0x6D => "Backlight Level: Red",
        0x6E => "Video Black Level: Green",
        0x6F => "Backlight Level: Green",
        0x70 => "Video Black Level: Blue",
        0x71 => "Backlight Level: Blue",
        0x72 => "Gamma",
        0x73 => "LUT Size",
        0x74 => "Single Point LUT Operation",
        0x75 => "Block LUT Operation",
        0x76 => "Remote Procedure Call",
        0x78 => "Display Identification Data Operation",
        0x7A => "Adjust Focal Plane",
        0x7C => "Adjust Zoom",
        0x7E => "Trapezoid",
        0x80 => "Keystone",
        0x82 => "Horizontal Mirror (Flip)",
        0x84 => "Vertical Mirror (Flip)",
        0x86 => "Display Scaling",
        0x87 => "Sharpness",
        0x88 => "Velocity Scan Modulation",
        0x8B => "TV Channel Up/Down",
        0x8C => "TV Sharpness",
        0x8D => "Audio Mute/Screen Blank",
        0x8E => "TV Contrast",
        0x8F => "Audio Treble",
        0x90 => "Hue",
        0x91 => "Audio Bass",
        0x92 => "TV Black Level/Luminance",
        0x93 => "Audio Balance L/R",
        0x94 => "Audio Processor Mode",
        0x95 => "Window Position(TL_X)",
        0x96 => "Window Position(TL_Y)",
        0x97 => "Window Position(BR_X)",
        0x98 => "Window Position(BR_Y)",
        0x99 => "Window Background",
        0x9A => "6 Axis Hue Control: Red",
        0x9B => "6 Axis Hue Control: Yellow",
        0x9C => "6 Axis Hue Control: Green",
        0x9D => "6 Axis Hue Control: Cyan",
        0x9E => "6 Axis Hue Control: Blue",
        0x9F => "6 Axis Hue Control: Magenta",
        0xA0 => "Auto Setup On/Off",
        0xA2 => "Auto Color Setup On/Off",
        0xA4 => "Window Mask Control",
        0xA5 => "Window Select",
        0xA6 => "Window Size",
        0xA7 => "Window Transparency",
        0xA8 => "Window Control",
        0xAA => "Screen Orientation",
        0xAC => "Horizontal Frequency",
        0xAE => "Vertical Frequency",
        0xB0 => "Settings",
        0xB2 => "Flat Panel Sub-Pixel Layout",
        0xB4 => "Source Timing Mode",
        0xB6 => "Display Technology Type",
        0xB7 => "Monitor Status",
        0xB8 => "Packet Count",
        0xB9 => "Monitor X Origin",
        0xBA => "Monitor Y Origin",
        0xBB => "Header Error Count",
        0xBC => "Body CRC Error Count",
        0xBD => "Client ID",
        0xBE => "Link Control",
        0xC0 => "Display Usage Time",
        0xC2 | 0xC9 => "Display Firmware Level",
        0xC4 => "Display Descriptor Length",
        0xC5 => "Transmit Display Descriptor",
        0xC6 => "Enable Display of 'Display Descriptor'",
        0xC8 => "Display Controller Type",
        0xCA => "OSD",
        0xCC => "OSD Language",
        0xCD => "Status Indicators",
        0xCE => "Auxiliary Display Size",
        0xCF => "Auxiliary Display Data",
        0xD0 => "Output Select",
        0xD2 => "Asset Tag",
        0xD4 => "Stereo Video Mode",
        0xD6 => "Power Mode",
        0xD7 => "Auxiliary Power Output",
        0xD8 => "Scan Mode",
        0xD9 => "Image Mode",
        0xDA => "On Screen Display",
        0xDC => "Display Application",
        0xDD => "Application Enable Key",
        0xDE => "Scratch Pad",
        0xDF => "VCP Version",
        0xE0.. => "Manufacturer Specific",
        _ => "Unknown",
    }
}

const LANGUAGES: [&str; 37] = [
    "Chinese (traditional, Hantai)", "English", "French", "German", "Italian", "Japanese", "Korean", "Portuguese (Portugal)", "Russian", "Spanish", "Swedish", "Turkish",
    "Chinese (simplified, Kantai)", "Portuguese (Brazil)", "Arabic", "Bulgarian", "Croatian", "Czech", "Danish", "Dutch", "Estonian", "Finnish", "Greek", "Hebrew", "Hindi",
    "Hungarian", "Latvian", "Lithuanian", "Norwegian", "Polish", "Romanian", "Serbian", "Slovak", "Slovenian", "Thai", "Ukrainian", "Vietnamese",
];

pub fn value_name(code: u8, value: u32) -> Option<&'static str> {
    // (first value, names of consecutive values)
    let (first, names): (u32, &[&str]) = match code {
        0x14 => (1, &["sRGB", "Display Native", "4000K", "5000K", "6500K", "7500K", "8200K", "9300K", "10000K", "11500K", "User 1", "User 2", "User 3"]),
        0x60 if value == 0x1B => return Some("USB-C"),
        0x60 => (1, &["VGA-1", "VGA-2", "DVI-1", "DVI-2", "Composite Video 1", "Composite Video 2", "S-Video-1", "S-Video-2", "Tuner-1", "Tuner-2", "Tuner-3", "Component Video 1", "Component Video 2", "Component Video 3", "DisplayPort-1", "DisplayPort-2", "HDMI-1", "HDMI-2"]),
        0x62 => (0, &["Mute"]),
        0x8D => (1, &["Muted", "Unmuted"]),
        0xCC => (1, &LANGUAGES),
        0xD6 => (1, &["On", "Standby", "Suspend", "Off (DPM)", "Off (Hard)"]),
        0xDB => (0, &["Standard", "Multimedia", "Movie", "Game", "Sports", "Color Temperature", "Custom Color", "ComfortView"]),
        0xDC if value == 0xF0 => return Some("Dynamic Contrast"),
        0xDC => (0, &["Standard/Default", "Productivity", "Mixed", "Movie", "User Defined", "Games", "Sports", "Professional (calibration)", "Standard/Default with intermediate power consumption", "Standard/Default with low power consumption", "Demonstration"]),
        _ => return None,
    };
    names.get(value.checked_sub(first)? as usize).copied()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // Real strings, from PowerToys' tests.
    pub const P2416D: &str = "(prot(monitor)type(LCD)model(P2416D)cmds(01 02 03 07 0C E3 F3) vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(01 11 0F) AA(01 02) AC AE B2 B6 C6 C8 C9 D6(01 04 05) DC(00 02 03 05) DF E0 E1 E2(00 01 02 04 0E 12 14 19) F0(00 08) F1(01 02) F2 FD) mswhql(1)asset_eep(40)mccs_ver(2.1))";
    pub const U3011: &str = "(prot(monitor)type(lcd)model(U3011)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 06 08 10 12 14(01 05 08 0B 0C) 16 18 1A 52 60(01 03 04 0C 0F 11 12) AC AE B2 B6 C6 C8 C9 D6(01 04 05) DC(00 02 03 04 05) DF FD)mccs_ver(2.1)mswhql(1))";

    #[test]
    fn parses_real_strings() {
        let c = parse(U3011);
        assert_eq!((c.model.as_str(), c.mccs.as_str()), ("U3011", "2.1"));
        assert_eq!(c.values(INPUT_SOURCE), [1, 3, 4, 12, 15, 17, 18]);
        assert_eq!(c.values(COLOR_PRESET), [1, 5, 8, 11, 12]);
        assert!(c.has(BRIGHTNESS) && c.has(CONTRAST) && !c.has(VOLUME));
        assert!(c.values(BRIGHTNESS).is_empty());
        let c = parse(P2416D);
        assert_eq!((c.model.as_str(), c.codes.len()), ("P2416D", 30));
        assert_eq!(c.values(0xE2), [0, 1, 2, 4, 14, 18, 20, 25]);
        assert_eq!(c.values(POWER_MODE), [1, 4, 5]);
    }

    #[test]
    fn forgives_odd_shapes() {
        let codes = |s: &str| parse(s).codes.keys().copied().collect::<Vec<_>>();
        // No outer parentheses, no spaces, mixed case, junk, unclosed.
        assert_eq!(codes("prot(monitor)vcp(10 12)mccs_ver(2.0)"), [0x10, 0x12]);
        assert_eq!(codes("(prot(monitor)cmds(01020307)vcp(101214)mccs_ver(2.1))"), [0x10, 0x12, 0x14]);
        assert_eq!(codes("(vcp(Aa bB))"), [0xAA, 0xBB]);
        assert_eq!(codes("(vcp(10 GG 12 A 14))"), [0x10, 0x12, 0x14]);
        assert_eq!(codes("(prot(monitor)vcp(10 12"), [0x10, 0x12]);
        assert_eq!(codes("(  prot( monitor )  vcp( 10   14( 01  05 ) ) )"), [0x10, 0x14]);
        assert_eq!(codes("(vcp(10)window1(type(PIP) area(25 25 1895 1175) max(640 480)))"), [0x10]);
        assert_eq!(parse("(vcp(10 E0)vcpname(E0(Blue light)))").name(0xE0), "Blue light");
        assert_eq!(parse("  "), Caps::default());
    }

    #[test]
    fn names_values() {
        assert_eq!(value_name(INPUT_SOURCE, 0x11), Some("HDMI-1"));
        assert_eq!(value_name(INPUT_SOURCE, 0x1B), Some("USB-C"));
        assert_eq!(value_name(COLOR_PRESET, 5), Some("6500K"));
        assert_eq!(value_name(COLOR_PRESET, 0), None);
        assert_eq!(value_name(0xCC, 0x25), Some("Vietnamese"));
        assert_eq!(value_name(POWER_MODE, 5), Some("Off (Hard)"));
    }
}
