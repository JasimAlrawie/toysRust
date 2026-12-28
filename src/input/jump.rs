//! Mouse Jump: where everything goes in the preview of the screens, and where a click in it leads.
//! Port of PowerToys' LayoutHelper and preview input, for one computer.
use crate::{settings::{parse_color, Argb, Props}, zones::Rect};
use serde_json::Value;

/// Sizes in pixels. A color with no alpha is not drawn.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Most the window may measure.
    pub canvas: (i32, i32),
    pub border: i32,
    pub border_depth: i32,
    pub border_color: Argb,
    pub padding: i32,
    pub background: (Argb, Argb),
    pub margin: i32,
    pub bezel: i32,
    pub bezel_depth: i32,
    pub bezel_color: Argb,
    /// Shown where there is no picture of the screen.
    pub screen: Argb,
}

const NONE: Argb = Argb { a: 0, r: 0, g: 0, b: 0 };
const fn rgb(r: u8, g: u8, b: u8) -> Argb {
    Argb { a: 255, r, g, b }
}
const MIDNIGHT: Argb = rgb(25, 25, 112);

impl Style {
    /// The "bezelled" preset, which is the default.
    pub fn bezelled(canvas: (i32, i32), highlight: Argb) -> Self {
        Self { canvas, border: 6, border_depth: 0, border_color: highlight, padding: 4, background: (rgb(0x0D, 0x57, 0xD2), rgb(0x03, 0x44, 0xC0)), margin: 4, bezel: 15, bezel_depth: 3, bezel_color: rgb(0x22, 0x22, 0x22), screen: MIDNIGHT }
    }
    pub fn compact(canvas: (i32, i32), highlight: Argb) -> Self {
        Self { padding: 0, margin: 0, bezel: 0, bezel_depth: 0, ..Self::bezelled(canvas, highlight) }
    }
}

/// .NET's `KnownColor` names and their values.
const NAMED: &str = "AliceBlue F0F8FF AntiqueWhite FAEBD7 Aqua 00FFFF Aquamarine 7FFFD4 Azure F0FFFF Beige F5F5DC Bisque FFE4C4 Black 000000 BlanchedAlmond FFEBCD Blue 0000FF BlueViolet 8A2BE2 Brown A52A2A BurlyWood DEB887 CadetBlue 5F9EA0 Chartreuse 7FFF00 Chocolate D2691E Coral FF7F50 CornflowerBlue 6495ED Cornsilk FFF8DC Crimson DC143C Cyan 00FFFF DarkBlue 00008B DarkCyan 008B8B DarkGoldenrod B8860B DarkGray A9A9A9 DarkGreen 006400 DarkKhaki BDB76B DarkMagenta 8B008B DarkOliveGreen 556B2F DarkOrange FF8C00 DarkOrchid 9932CC DarkRed 8B0000 DarkSalmon E9967A DarkSeaGreen 8FBC8F DarkSlateBlue 483D8B DarkSlateGray 2F4F4F DarkTurquoise 00CED1 DarkViolet 9400D3 DeepPink FF1493 DeepSkyBlue 00BFFF DimGray 696969 DodgerBlue 1E90FF Firebrick B22222 FloralWhite FFFAF0 ForestGreen 228B22 Fuchsia FF00FF Gainsboro DCDCDC GhostWhite F8F8FF Gold FFD700 Goldenrod DAA520 Gray 808080 Green 008000 GreenYellow ADFF2F Honeydew F0FFF0 HotPink FF69B4 IndianRed CD5C5C Indigo 4B0082 Ivory FFFFF0 Khaki F0E68C Lavender E6E6FA LavenderBlush FFF0F5 LawnGreen 7CFC00 LemonChiffon FFFACD LightBlue ADD8E6 LightCoral F08080 LightCyan E0FFFF LightGoldenrodYellow FAFAD2 LightGray D3D3D3 LightGreen 90EE90 LightPink FFB6C1 LightSalmon FFA07A LightSeaGreen 20B2AA LightSkyBlue 87CEFA LightSlateGray 778899 LightSteelBlue B0C4DE LightYellow FFFFE0 Lime 00FF00 LimeGreen 32CD32 Linen FAF0E6 Magenta FF00FF Maroon 800000 MediumAquamarine 66CDAA MediumBlue 0000CD MediumOrchid BA55D3 MediumPurple 9370DB MediumSeaGreen 3CB371 MediumSlateBlue 7B68EE MediumSpringGreen 00FA9A MediumTurquoise 48D1CC MediumVioletRed C71585 MidnightBlue 191970 MintCream F5FFFA MistyRose FFE4E1 Moccasin FFE4B5 NavajoWhite FFDEAD Navy 000080 OldLace FDF5E6 Olive 808000 OliveDrab 6B8E23 Orange FFA500 OrangeRed FF4500 Orchid DA70D6 PaleGoldenrod EEE8AA PaleGreen 98FB98 PaleTurquoise AFEEEE PaleVioletRed DB7093 PapayaWhip FFEFD5 PeachPuff FFDAB9 Peru CD853F Pink FFC0CB Plum DDA0DD PowderBlue B0E0E6 Purple 800080 RebeccaPurple 663399 Red FF0000 RosyBrown BC8F8F RoyalBlue 4169E1 SaddleBrown 8B4513 Salmon FA8072 SandyBrown F4A460 SeaGreen 2E8B57 SeaShell FFF5EE Sienna A0522D Silver C0C0C0 SkyBlue 87CEEB SlateBlue 6A5ACD SlateGray 708090 Snow FFFAFA SpringGreen 00FF7F SteelBlue 4682B4 Tan D2B48C Teal 008080 Thistle D8BFD8 Tomato FF6347 Turquoise 40E0D0 Violet EE82EE Wheat F5DEB3 White FFFFFF WhiteSmoke F5F5F5 Yellow FFFF00 YellowGreen 9ACD32";
/// And its `SystemColors`, with the number Windows gives each one.
const SYSTEM: &str = "ScrollBar 0 Desktop 1 ActiveCaption 2 InactiveCaption 3 Menu 4 Window 5 WindowFrame 6 MenuText 7 WindowText 8 ActiveCaptionText 9 ActiveBorder 10 InactiveBorder 11 AppWorkspace 12 Highlight 13 HighlightText 14 Control 15 ButtonFace 15 ControlDark 16 ButtonShadow 16 GrayText 17 ControlText 18 InactiveCaptionText 19 ControlLightLight 20 ButtonHighlight 20 ControlDarkDark 21 ControlLight 22 InfoText 23 Info 24 HotTrack 26 GradientActiveCaption 27 GradientInactiveCaption 28 MenuHighlight 29 MenuBar 30";

fn entry<'a>(table: &'a str, name: &str) -> Option<&'a str> {
    let mut words = table.split(' ');
    while let (Some(k), Some(v)) = (words.next(), words.next()) {
        if k == name {
            return Some(v);
        }
    }
    None
}

/// `#RRGGBB`, `SystemColors.Name` or `Color.Name`, as PowerToys reads them. `system` is `GetSysColor`.
pub fn color(s: Option<&str>, system: &dyn Fn(i32) -> Argb) -> Argb {
    let found = s.and_then(|s| {
        if let Some(name) = s.strip_prefix("SystemColors.") {
            return entry(SYSTEM, name).and_then(|n| n.parse().ok()).map(system);
        }
        if let Some(name) = s.strip_prefix("Color.") {
            return entry(NAMED, name).and_then(|hex| parse_color(&format!("#{hex}")));
        }
        (s.len() == 7 && s.starts_with('#')).then(|| parse_color(s)).flatten()
    });
    found.unwrap_or(NONE)
}

/// The window's style, from the module's settings file.
pub fn style(settings: &Value, system: &dyn Fn(i32) -> Argb) -> Style {
    let p = Props(settings);
    let size = &settings["properties"]["thumbnail_size"];
    let side = |k: &str, d: i32| size[k].as_i64().map_or(d, |v| v.clamp(160, 16384) as i32);
    let canvas = (side("width", 1600), side("height", 1200));
    let kind = p.str("preview_type").unwrap_or_default();
    // COLOR_HIGHLIGHT
    let highlight = system(13);
    if kind.eq_ignore_ascii_case("compact") {
        return Style::compact(canvas, highlight);
    }
    if !kind.eq_ignore_ascii_case("custom") {
        return Style::bezelled(canvas, highlight);
    }
    // What is not in the file is as in the bezelled style, which is what PowerToys writes there.
    let [bg1, bg2, border_color, bezel_color, screen, screen2] = [("background_color_1", "#0D57D2"), ("background_color_2", "#0344C0"), ("border_color", "SystemColors.Highlight"), ("bezel_color", "#222222"), ("screen_color_1", "Color.MidnightBlue"), ("screen_color_2", "Color.MidnightBlue")]
        .map(|(k, d)| color(Some(p.str(k).unwrap_or(d)), system));
    let [border, border_depth, padding, bezel, bezel_depth, margin] =
        [("border_thickness", 6), ("border_3d_depth", 0), ("border_padding", 4), ("bezel_thickness", 15), ("bezel_3d_depth", 3), ("screen_margin", 4)].map(|(k, d)| p.int(k, d, 0..=99));
    // One color alone paints flat.
    let background = (if bg1.a == 0 { bg2 } else { bg1 }, if bg2.a == 0 { bg1 } else { bg2 });
    Style { canvas, border, border_depth, border_color, padding, background, margin, bezel, bezel_depth, bezel_color, screen: if screen.a == 0 { screen2 } else { screen } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Screen {
    /// What a click has to hit.
    pub outer: Rect,
    pub bezel: Rect,
    /// Where the picture goes.
    pub content: Rect,
}

/// `size` is the whole window; `pane`, inside its border, and `screens`, inside the pane.
#[derive(Debug)]
pub struct Layout {
    pub size: (i32, i32),
    pub pane: (i32, i32),
    pub screens: Vec<Screen>,
}

fn round(v: f64) -> i32 {
    v.round_ties_even() as i32
}
fn inset(r: Rect, by: i32) -> Rect {
    Rect::new(r.left + by, r.top + by, (r.right - by).max(r.left + by), (r.bottom - by).max(r.top + by))
}

pub fn layout(style: &Style, displays: &[Rect], activated: Rect) -> Layout {
    let union = displays.iter().copied().reduce(|a, b| Rect::new(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom))).unwrap_or(activated);
    let (w, h) = (union.width().max(1) as f64, union.height().max(1) as f64);
    let around = 2 * (style.border + style.padding);
    let max = |canvas: i32, screen: i32| (canvas.min(screen) - around).max(1) as f64;
    let (cw, ch) = (max(style.canvas.0, activated.width()), max(style.canvas.1, activated.height()));
    let (dw, dh) = if cw * h <= ch * w { (round(cw), round(h * cw / w)) } else { (round(w * ch / h), round(ch)) };
    // As a fraction, so that halves stay exact.
    let (num, den) = if dw as f64 * h <= dh as f64 * w { (dw as f64, w) } else { (dh as f64, h) };
    let p = style.padding;
    let device = Rect::new(p, p, p + dw, p + dh);
    let screens = displays.iter().map(|d| {
        let at = |v: i32| round(v as f64 * num / den + p as f64);
        let (x, y) = (at(d.left - union.left), at(d.top - union.top));
        let (width, height) = (round(d.width() as f64 * num / den), round(d.height() as f64 * num / den));
        let outer = Rect::new(x.max(device.left), y.max(device.top), (x + width).min(device.right), (y + height).min(device.bottom));
        let bezel = inset(outer, style.margin);
        Screen { outer, bezel, content: inset(bezel, style.bezel) }
    }).collect();
    let b = 2 * style.border;
    Layout { size: (dw + 2 * p + b, dh + 2 * p + b), pane: (dw + 2 * p, dh + 2 * p), screens }
}

/// Centered on the pointer, but inside its screen.
pub fn position((w, h): (i32, i32), at: (i32, i32), screen: Rect) -> (i32, i32) {
    let along = |p: i32, size: i32, from: i32, to: i32| (p as f64 - size as f64 / 2.).min((to - size) as f64).max(from as f64) as i32;
    (along(at.0, w, screen.left, screen.right), along(at.1, h, screen.top, screen.bottom))
}

/// The screen under a point of the pane, and where on the real one it is.
pub fn click(layout: &Layout, displays: &[Rect], (x, y): (i32, i32)) -> Option<(i32, i32)> {
    let i = layout.screens.iter().position(|s| (s.outer.left..s.outer.right).contains(&x) && (s.outer.top..s.outer.bottom).contains(&y))?;
    let (c, d) = (layout.screens[i].content, *displays.get(i)?);
    let along = |p: i32, from: i32, len: i32, to: i32, size: i32| (((p - from) as f64 / len.max(1) as f64 * size as f64 + to as f64).max((to + 1) as f64).min((to + size) as f64)) as i32;
    Some((along(x, c.left, c.width(), d.left, d.width()), along(y, c.top, c.height(), d.top, d.height())))
}

/// Keys that mean something while the preview is open: Esc, 1-9 (also on the pad), P, arrows, Home, End.
pub fn is_ours(vk: u32) -> bool {
    matches!(vk, 0x1B | 0x23 | 0x24 | 0x25 | 0x27 | 0x31..=0x39 | 0x50 | 0x61..=0x69)
}

/// The screen a key chooses. Arrows go from the one the preview was opened on.
pub fn chosen(vk: u32, count: usize, primary: usize, current: usize) -> Option<usize> {
    let i = match vk {
        0x31..=0x39 => (vk - 0x31) as usize,
        0x61..=0x69 => (vk - 0x61) as usize,
        0x50 => primary,
        0x25 => (current + count.max(1) - 1) % count.max(1),
        0x27 => (current + 1) % count.max(1),
        0x24 => 0,
        0x23 => count.checked_sub(1)?,
        _ => return None,
    };
    (i < count).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK: Style = Style { canvas: (0, 0), border: 0, border_depth: 0, border_color: NONE, padding: 0, background: (NONE, NONE), margin: 0, bezel: 0, bezel_depth: 0, bezel_color: NONE, screen: NONE };

    type Case<'a> = (Style, &'a [Rect], &'a [Rect], (i32, i32), (i32, i32));

    /// The cases of PowerToys' LayoutHelperTests, except the one with two computers.
    #[test]
    fn layouts_like_powertoys() {
        let one = [Rect::new(0, 0, 1024, 768)];
        let two = [Rect::new(-1920, -480, 0, 600), Rect::new(0, 0, 5120, 1440)];
        let framed = Style { border: 5, padding: 1, ..BLANK };
        let cases: [Case; 4] = [
            (Style { canvas: (524, 396), ..framed }, &one, &[Rect::new(1, 1, 513, 385)], (514, 386), (250, 186)),
            (Style { canvas: (512, 384), margin: 1, bezel: 5, ..BLANK }, &one, &[Rect::new(0, 0, 512, 384)], (512, 384), (256, 192)),
            (Style { canvas: (300, 200), ..BLANK }, &[Rect::new(0, 0, 900, 200)], &[Rect::new(0, 0, 300, 67)], (300, 67), (300, 66)),
            (Style { canvas: (716, 204), margin: 1, bezel: 5, ..framed }, &two, &[Rect::new(1, 1, 193, 109), Rect::new(193, 49, 705, 193)], (706, 194), (-1318, -42)),
        ];
        for (style, displays, outer, pane, window) in cases {
            let active = displays[0];
            let l = layout(&style, displays, active);
            assert_eq!(l.screens.iter().map(|s| s.outer).collect::<Vec<_>>(), outer);
            assert_eq!((l.pane, l.size), (pane, (pane.0 + 2 * style.border, pane.1 + 2 * style.border)));
            let middle = ((active.left + active.right) / 2, (active.top + active.bottom) / 2);
            assert_eq!(position(l.size, middle, active), window);
        }
    }

    #[test]
    fn nudged_inside_the_screen() {
        let screen = Rect::new(-1920, 0, 0, 1080);
        assert_eq!(position((400, 300), (-1915, 1070), screen), (-1920, 780));
        assert_eq!(position((400, 300), (-5, 5), screen), (-400, 0));
    }

    #[test]
    fn clicks_land_on_the_real_screen() {
        let displays = [Rect::new(-1000, 0, 0, 500), Rect::new(0, 0, 1000, 500)];
        let l = layout(&Style { canvas: (140, 70), margin: 1, bezel: 4, ..BLANK }, &displays, displays[0]);
        assert_eq!(l.screens[1], Screen { outer: Rect::new(70, 0, 140, 35), bezel: Rect::new(71, 1, 139, 34), content: Rect::new(75, 5, 135, 30) });
        assert_eq!(click(&l, &displays, (105, 17)), Some((500, 240)));
        // On the bezel: the nearest point of the screen, never its first row or column.
        assert_eq!(click(&l, &displays, (70, 0)), Some((1, 1)));
        assert_eq!(click(&l, &displays, (139, 34)), Some((1000, 500)));
        assert_eq!(click(&l, &displays, (140, 0)), None);
    }

    #[test]
    fn keys_choose_screens() {
        assert_eq!([0x31, 0x62, 0x33, 0x34].map(|k| chosen(k, 3, 2, 0)), [Some(0), Some(1), Some(2), None]);
        assert_eq!([0x50, 0x25, 0x27, 0x24, 0x23, 0x1B].map(|k| chosen(k, 3, 2, 0)), [Some(2), Some(2), Some(1), Some(0), Some(2), None]);
        assert!((0..256).filter(|k| is_ours(*k)).all(|k| k == 0x1B || chosen(k, 9, 0, 0).is_some()));
    }

    #[test]
    fn colors() {
        let system = |n: i32| rgb(n as u8, 2, 3);
        assert_eq!(color(Some("#0D57D2"), &system), rgb(0x0D, 0x57, 0xD2));
        assert_eq!(color(Some("SystemColors.Highlight"), &system), rgb(13, 2, 3));
        assert_eq!(color(Some("Color.RebeccaPurple"), &system), rgb(0x66, 0x33, 0x99));
        assert_eq!((color(Some("nonsense"), &system), color(Some("Color.Nope"), &system), color(None, &system)), (NONE, NONE, NONE));
    }
}
