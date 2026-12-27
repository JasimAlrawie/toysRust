//! What is drawn on the zoomed screen: the pen, the shapes and the undo history. Without Win32.
//! Everything is in pixels of the captured screen, so drawings zoom with it.

pub type Pt = (f32, f32);

pub const MIN_WIDTH: u32 = 2;
pub const MAX_WIDTH: u32 = 40;
/// `MAX_UNDO_HISTORY`.
const UNDO: usize = 32;
/// The color that means "blur" in the settings.
const BLUR: u32 = 0x0070_7070;

/// Colors are Windows' `COLORREF`: 0x00BBGGRR.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ink {
    Solid(u32),
    Highlight(u32),
    Blur { strong: bool },
}

impl Ink {
    /// From `PenColor`: the color, with the opacity in the top byte.
    pub fn from_stored(v: u32) -> Self {
        match (v & 0x00FF_FFFF, v >> 24) {
            (BLUR, _) => Ink::Blur { strong: false },
            // ZoomIt adds the opacity to a value that has none.
            (c, 0 | 0xFF) => Ink::Solid(c),
            (c, _) => Ink::Highlight(c),
        }
    }
    pub fn stored(self) -> u32 {
        match self {
            Ink::Solid(c) => c | 0xFF00_0000,
            Ink::Highlight(c) => c | 0x8000_0000,
            Ink::Blur { .. } => BLUR | 0xFF00_0000,
        }
    }
    /// The ink a letter chooses; Shift makes it a highlighter, or a stronger blur.
    pub fn of_key(vk: u8, shift: bool) -> Option<Self> {
        let color = match vk {
            b'R' => 0x0000_00FF,
            b'G' => 0x0000_FF00,
            b'B' => 0x00FF_0000,
            b'Y' => 0x0000_FFFF,
            b'O' => 0x0000_80FF,
            b'P' => 0x00FF_80FF,
            b'W' => 0x00FF_FFFF,
            b'K' => 0,
            b'X' => return Some(Ink::Blur { strong: shift }),
            _ => return None,
        };
        Some(if shift { Ink::Highlight(color) } else { Ink::Solid(color) })
    }
    /// Red, green and blue. A highlighter is lighter, as ZoomIt makes it (`AdjustHighlighterColor`).
    pub fn rgb(self) -> (u8, u8, u8) {
        let split = |c: u32| (c as u8, (c >> 8) as u8, (c >> 16) as u8);
        match self {
            Ink::Solid(c) => split(c),
            Ink::Highlight(c) => {
                let (r, g, b) = split(c);
                let light = |v: u8| v.saturating_add(if v != 0 { 0x40 } else { 0x80 });
                (light(r), light(g), light(b))
            }
            Ink::Blur { .. } => split(BLUR),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Line,
    Rectangle,
    Ellipse,
    Arrow,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Text {
    pub at: Pt,
    /// Lines end in `\n`.
    pub text: String,
    /// Height of a line.
    pub size: f32,
    pub ink: Ink,
    /// Lines end at `at` instead of starting there.
    pub right: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    Stroke { points: Vec<Pt>, ink: Ink, width: f32 },
    /// From where the button was pressed to where it was released.
    Shape { kind: Shape, a: Pt, b: Pt, ink: Ink, width: f32 },
    Text(Text),
    /// The black or white sketch pad.
    Blank { white: bool },
}

#[derive(Default)]
pub struct Document {
    pub ops: Vec<Op>,
    /// How many of the last ones can be taken back.
    undoable: usize,
}

impl Document {
    pub fn push(&mut self, op: Op) {
        self.ops.push(op);
        self.undoable = (self.undoable + 1).min(UNDO);
    }
    pub fn undo(&mut self) -> bool {
        if self.undoable == 0 {
            return false;
        }
        self.undoable -= 1;
        self.ops.pop().is_some()
    }
    /// Back to the captured screen; this cannot be undone.
    pub fn erase(&mut self) {
        self.ops.clear();
        self.undoable = 0;
    }
}

/// "Snap to grid": a line that is almost level or upright becomes so.
pub fn snap(a: Pt, b: Pt) -> Pt {
    let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
    if dy < (dx / 10.).floor() {
        (b.0, a.1)
    } else if dx < (dy / 10.).floor() {
        (a.0, b.1)
    } else {
        b
    }
}

/// The head of an arrow that points at `tip`, coming from `tail`: tip, one wing, the notch and the other wing.
pub fn arrow_head(tail: Pt, tip: Pt, width: f32) -> [Pt; 4] {
    let (mut dx, mut dy) = (tip.0 - tail.0, tip.1 - tail.1);
    let length = dx.hypot(dy);
    (dx, dy) = if length > 0. { (dx / length, dy / length) } else { (1., 0.) };
    let (long, half) = (width * 2.5, width * 1.5);
    let base = (tip.0 - long * dx, tip.1 - long * dy);
    [
        tip,
        (base.0 - dy * half, base.1 + dx * half),
        (tip.0 - long / 2. * dx, tip.1 - long / 2. * dy),
        (base.0 + dy * half, base.1 - dx * half),
    ]
}

/// The rectangle with these two corners, as left, top, width and height.
pub fn bounds(a: Pt, b: Pt) -> (f32, f32, f32, f32) {
    (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_colors_are_stored_as_zoomit_does() {
        assert_eq!(Ink::from_stored(0x0000_00FF), Ink::Solid(0xFF));
        for ink in [Ink::Solid(0x0000_80FF), Ink::Highlight(0x00FF_0000), Ink::Blur { strong: false }] {
            assert_eq!(Ink::from_stored(ink.stored()), ink);
        }
        assert_eq!(Ink::of_key(b'O', false), Some(Ink::Solid(0x0000_80FF)));
        assert_eq!(Ink::of_key(b'O', false).unwrap().rgb(), (255, 128, 0));
        assert_eq!(Ink::of_key(b'R', true).unwrap().rgb(), (255, 128, 128));
        assert_eq!((Ink::of_key(b'X', true), Ink::of_key(b'Q', false)), (Some(Ink::Blur { strong: true }), None));
    }

    #[test]
    fn undo_takes_back_the_last_32() {
        let mut d = Document::default();
        for i in 0..40 {
            d.push(Op::Blank { white: i % 2 == 0 });
        }
        assert_eq!(std::iter::from_fn(|| d.undo().then_some(())).count(), 32);
        assert_eq!(d.ops.len(), 8);
        d.erase();
        assert!(!d.undo() && d.ops.is_empty());
    }

    #[test]
    fn lines_snap_when_almost_straight() {
        assert_eq!(snap((0., 0.), (100., 9.)), (100., 0.));
        assert_eq!(snap((0., 0.), (-5., 80.)), (0., 80.));
        assert_eq!(snap((0., 0.), (100., 30.)), (100., 30.));
    }

    #[test]
    fn arrows_point_at_the_first_corner() {
        let [tip, a, notch, b] = arrow_head((100., 0.), (0., 0.), 4.);
        assert_eq!((tip, a, notch, b), ((0., 0.), (10., -6.), (5., 0.), (10., 6.)));
        // Without a length it still has a head.
        assert_eq!(arrow_head((3., 3.), (3., 3.), 4.)[0], (3., 3.));
    }
}
