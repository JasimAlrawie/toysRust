//! Alt Window Cycle: geometry of the switcher and which keys keep it open.
//! Port of PowerToys' AltWindowCycleLogic.h and its tests.
use crate::{settings::Hotkey, zones::Rect};

const MAX_COLUMNS: i32 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub scale: f64,
    pub pad: i32,
    pub gap: i32,
    pub tile: (i32, i32),
    pub header: i32,
    pub cols: i32,
    pub rows: i32,
    /// Windows that fit at once.
    pub page: i32,
    pub panel: Rect,
}

pub fn scaled(scale: f64, v: i32) -> i32 {
    (v as f64 * scale + 0.5) as i32
}

impl Layout {
    pub fn new(work: Rect, windows: i32, scale: f64) -> Self {
        let s = |v| scaled(scale, v);
        let (pad, gap, header) = (s(32), s(26), s(44));
        let tile = (s(300), header + s(8) + s(158) + s(8));
        let fits = |space: i32, size: i32| ((space - 2 * pad + gap) / (size + gap)).max(1);
        let cols = windows.min(MAX_COLUMNS).min(fits(work.width(), tile.0)).max(1);
        let rows = ((windows + cols - 1) / cols).min(fits(work.height(), tile.1));
        let (w, h) = (2 * pad + cols * tile.0 + (cols - 1) * gap, 2 * pad + rows * tile.1 + (rows - 1).max(0) * gap);
        let (x, y) = ((work.left + (work.width() - w) / 2).max(work.left), (work.top + (work.height() - h) / 2).max(work.top));
        Self { scale, pad, gap, tile, header, cols, rows, page: windows.min(cols * rows), panel: Rect::new(x, y, x + w, y + h) }
    }
    /// Relative to the panel. `slot` counts from the start of the page.
    pub fn tile(&self, slot: i32) -> Rect {
        let (x, y) = (self.pad + slot % self.cols * (self.tile.0 + self.gap), self.pad + slot / self.cols * (self.tile.1 + self.gap));
        Rect::new(x, y, x + self.tile.0, y + self.tile.1)
    }
    /// First window of the page that shows this one.
    pub fn page_start(&self, selected: i32) -> i32 {
        selected / self.page.max(1) * self.page
    }
}

/// The part of `from` that fills `to` without distorting it.
pub fn cover(to: Rect, from: Rect) -> Rect {
    let (tw, th, fw, fh) = (to.width(), to.height(), from.width(), from.height());
    if tw <= 0 || th <= 0 || fw <= 0 || fh <= 0 {
        return from;
    }
    let shape = tw as f64 / th as f64;
    if fw as f64 / fh as f64 > shape {
        let w = ((fh as f64 * shape + 0.5) as i32).max(1);
        let x = from.left + (fw - w) / 2;
        Rect::new(x, from.top, x + w, from.bottom)
    } else {
        let h = ((fw as f64 / shape + 0.5) as i32).max(1);
        let y = from.top + (fh - h) / 2;
        Rect::new(from.left, y, from.right, y + h)
    }
}

/// The modifiers that keep the switcher open. Shift only changes direction, so it does not count
/// unless there is nothing else.
pub fn hold(k: Hotkey) -> Hotkey {
    Hotkey { shift: k.shift && !(k.win || k.ctrl || k.alt), key: 0, ..k }
}
pub fn still_held(hold: Hotkey, down: Hotkey) -> bool {
    let pairs = [(hold.win, down.win), (hold.ctrl, down.ctrl), (hold.shift, down.shift), (hold.alt, down.alt)];
    pairs.iter().any(|p| p.0) && pairs.iter().all(|(need, have)| !need || *have)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FULL_HD: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn layout_matches_the_original() {
        let l = Layout::new(FULL_HD, 4, 1.);
        assert_eq!((l.pad, l.gap, l.tile, l.header, l.cols, l.rows, l.page), (32, 26, (300, 218), 44, 4, 1, 4));
        assert_eq!(l.panel, Rect::new(289, 399, 289 + 1342, 399 + 282));
        assert_eq!(l.tile(0), Rect::new(32, 32, 332, 250));
        let l = Layout::new(FULL_HD, 6, 1.5);
        assert_eq!((l.pad, l.gap, l.tile, l.header, l.cols, l.rows, l.page), (48, 39, (450, 327), 66, 3, 2, 6));
        assert_eq!(l.panel, Rect::new(198, 145, 198 + 1524, 145 + 789));
        let l = Layout::new(Rect::new(10, 20, 810, 620), 0, 1.);
        assert_eq!((l.cols, l.rows, l.page), (1, 0, 0));
        let l = Layout::new(FULL_HD, 1, 1.);
        assert_eq!((l.cols, l.rows), (1, 1));
        let l = Layout::new(Rect::new(0, 0, 640, 480), 8, 1.);
        assert_eq!((l.cols, l.rows, l.page), (1, 1, 1));
        assert_eq!([1., 1.25, 1.5, 2.].map(|s| Layout::new(FULL_HD, 4, s).pad), [32, 40, 48, 64]);
        let l = Layout::new(FULL_HD, 13, 1.5);
        assert_eq!((l.cols, l.rows, l.page), (3, 2, 6));
        assert_eq!([0, 5, 6, 12].map(|i| l.page_start(i)), [0, 0, 6, 12]);
        let l = Layout::new(FULL_HD, 8, 1.);
        assert_eq!((l.cols, l.tile(1), l.tile(5)), (5, Rect::new(358, 32, 658, 250), Rect::new(32, 276, 332, 494)));
    }

    #[test]
    fn cover_crops_the_long_side() {
        let square = Rect::new(0, 0, 100, 100);
        assert_eq!(cover(square, Rect::new(0, 0, 400, 200)), Rect::new(100, 0, 300, 200));
        assert_eq!(cover(square, Rect::new(0, 0, 200, 400)), Rect::new(0, 100, 200, 300));
        assert_eq!(cover(Rect::new(0, 0, 0, 100), Rect::new(1, 2, 3, 4)), Rect::new(1, 2, 3, 4));
    }

    #[test]
    fn modifiers_that_keep_it_open() {
        let k = |win, ctrl, shift, alt| Hotkey { win, ctrl, shift, alt, key: 0 };
        let (alt, shift, ctrl) = (k(false, false, false, true), k(false, false, true, false), k(false, true, false, false));
        assert_eq!(hold(Hotkey { key: 0xC0, ..k(false, false, true, true) }), alt);
        assert_eq!(hold(k(false, true, true, false)), ctrl);
        assert_eq!(hold(shift), shift);
        assert!(!still_held(k(false, false, false, false), alt) && !still_held(alt, shift));
        assert!(still_held(alt, k(false, false, true, true)) && !still_held(k(false, true, false, true), ctrl));
    }
}
