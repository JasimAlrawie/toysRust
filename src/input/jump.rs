//! Mouse Jump: where everything goes in the preview of the screens, and where a click in it leads.
//! Port of PowerToys' LayoutHelper and preview input, for one computer.
use crate::{settings::{parse_color, Argb}, zones::Rect};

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

/// `#RRGGBB`, `SystemColors.Highlight` or one of the few `Color.Name` that make sense here.
pub fn color(s: Option<&str>, highlight: Argb) -> Argb {
    match s {
        Some("SystemColors.Highlight") => highlight,
        Some("Color.Black") => rgb(0, 0, 0),
        Some("Color.White") => rgb(255, 255, 255),
        Some("Color.Red") => rgb(255, 0, 0),
        Some("Color.Green") => rgb(0, 128, 0),
        Some("Color.Blue") => rgb(0, 0, 255),
        Some("Color.MidnightBlue") => MIDNIGHT,
        Some(s) if s.len() == 7 && s.starts_with('#') => parse_color(s).unwrap_or(NONE),
        _ => NONE,
    }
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
        let h = rgb(1, 2, 3);
        assert_eq!(color(Some("#0D57D2"), h), rgb(0x0D, 0x57, 0xD2));
        assert_eq!(color(Some("SystemColors.Highlight"), h), h);
        assert_eq!((color(Some("nonsense"), h), color(None, h)), (NONE, NONE));
    }
}
