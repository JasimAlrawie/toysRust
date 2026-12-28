//! A zoomed (or drawn on) screen: what each key, button and movement does, as in ZoomIt. Without Win32:
//! what has to happen outside is queued in `actions`.
use super::{draw::*, zoom};

const VK_BACK: u8 = 0x08;
const VK_RETURN: u8 = 0x0D;
const VK_ESCAPE: u8 = 0x1B;
const VK_SPACE: u8 = 0x20;
const VK_UP: u8 = 0x26;
const VK_DOWN: u8 = 0x28;
/// The smallest text, in pixels of the screen capture.
const MIN_TEXT: f32 = 12.;

#[derive(Clone, Copy, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub tab: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Purpose {
    Copy,
    Save,
    /// Copy the text read in it.
    Text,
    /// Record it.
    Record,
    /// Take a scrolling screenshot of it, to save it or to copy it.
    Panorama { save: bool },
    /// Show it on the second monitor.
    Mirror,
}

/// Left, top, width and height, in pixels of the screen as it is shown.
pub type Region = (f32, f32, f32, f32);

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Close,
    /// Keep the pointer in this part of the screen, or let it go.
    Clip(Option<Region>),
    /// Move the pointer.
    Warp(Pt),
    /// Copy or save what is shown, or a part of it.
    Take(Purpose, Option<Region>),
    /// The pen changed: keep it in the settings.
    Pen,
    /// Live draw: let the pointer reach the programs below.
    PassThrough,
}

#[derive(Clone, Copy)]
pub struct Options {
    pub animate: bool,
    /// Interpolate the enlarged picture.
    pub smooth: bool,
    pub snap: bool,
    pub ink: Ink,
    pub width: u32,
    pub font_scale: i32,
    /// Drawing on the screen as it is, without a capture of it: no zoom, blur or highlighter.
    pub live: bool,
    /// A region to record keeps the shape of 16:9.
    pub wide: bool,
}

/// How a session begins.
#[derive(Clone, Copy, PartialEq)]
pub enum Start {
    /// Zoomed to this level.
    Zoom(f32),
    /// Not zoomed, with the pen.
    Draw,
    /// Drawing on what live zoom was showing: this level, from this corner.
    Frozen(f32, Pt),
    /// Selecting a part of the screen; it ends once taken.
    Snip(Purpose),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// The view follows the pointer.
    Zoom,
    Draw,
    Type,
    Select { purpose: Purpose, anchor: Option<Pt>, end: bool, back: bool },
}

pub struct Session {
    /// Of the monitor, in pixels.
    pub size: (f32, f32),
    pub options: Options,
    pub doc: Document,
    pub mode: Mode,
    animation: zoom::Animation,
    pub level: f32,
    target: f32,
    /// Where the pointer is while the view follows it.
    pub cursor: Pt,
    /// Where the pen is, in the capture.
    pub pen: Pt,
    /// The pointer as it is shown, while selecting.
    pub pointer: Pt,
    /// What is being drawn, not yet in the document.
    pub current: Option<Op>,
    pub closing: bool,
    /// The next letter is the T that began typing.
    skip_t: bool,
    pub actions: Vec<Action>,
}

impl Session {
    pub fn new(size: (f32, f32), cursor: Pt, options: Options, start: Start, now: u64) -> Self {
        let mut me = Self {
            size,
            options,
            doc: Document::default(),
            mode: Mode::Zoom,
            animation: zoom::Animation::still(1.),
            level: 1.,
            target: 1.,
            cursor,
            pen: cursor,
            pointer: cursor,
            current: None,
            closing: false,
            skip_t: false,
            actions: vec![],
        };
        match start {
            Start::Zoom(level) => {
                me.target = level;
                if options.animate {
                    me.animation.start(1., level, now, zoom::duration(1., level, true));
                } else {
                    me.level = level;
                    me.animation = zoom::Animation::still(level);
                }
            }
            Start::Draw => me.draw_mode(cursor),
            Start::Frozen(level, at) => {
                (me.level, me.target, me.animation) = (level, level, zoom::Animation::still(level));
                // The pointer that leaves the view there, so zoom mode goes on from it.
                let back = |at: f32| if level > 1. { at / (1. - 1. / level) } else { at };
                me.cursor = (back(at.0), back(at.1));
                let shown = me.source();
                me.draw_mode((shown.0 + cursor.0 / level, shown.1 + cursor.1 / level));
                me.actions.push(Action::Warp(me.pen));
            }
            Start::Snip(purpose) => me.mode = Mode::Select { purpose, anchor: None, end: true, back: false },
        }
        me
    }

    pub fn animating(&self) -> bool {
        self.animation.active()
    }

    /// The top left corner of the part of the capture that is shown.
    pub fn source(&self) -> Pt {
        zoom::source(self.level, self.cursor, self.size)
    }

    /// The part of the capture that is shown.
    fn view(&self) -> Region {
        let at = self.source();
        (at.0, at.1, self.size.0 / self.level, self.size.1 / self.level)
    }

    pub fn tick(&mut self, now: u64) {
        if self.animation.active() {
            self.level = self.animation.sample(now);
            self.reclip();
        }
        if self.closing && !self.animation.active() {
            self.actions.push(Action::Close);
        }
    }

    fn reclip(&mut self) {
        if matches!(self.mode, Mode::Draw | Mode::Type) && !self.options.live {
            self.actions.push(Action::Clip(Some(self.view())));
        }
    }

    fn draw_mode(&mut self, at: Pt) {
        self.mode = Mode::Draw;
        self.pen = at;
        self.reclip();
    }

    /// Back to moving the view, with the pointer where it was.
    fn zoom_mode(&mut self) {
        self.finish_typing();
        self.current = None;
        if matches!(self.mode, Mode::Draw | Mode::Type) {
            self.mode = Mode::Zoom;
            if !self.options.live {
                self.actions.push(Action::Clip(None));
            }
            if self.level != 1. {
                self.actions.push(Action::Warp(self.cursor));
            }
        }
    }

    /// Ends the session, zooming out first.
    pub fn close(&mut self, now: u64) {
        if self.closing {
            return;
        }
        self.zoom_mode();
        self.closing = true;
        if self.options.animate && self.level > 1. && !self.options.live {
            self.target = 1.;
            self.animation.start(self.level, 1., now, zoom::duration(self.level, 1., false));
        } else {
            self.animation = zoom::Animation::still(self.level);
            self.actions.push(Action::Close);
        }
    }

    /// Starts selecting a part of what is shown.
    pub fn select(&mut self, purpose: Purpose) {
        if self.closing || matches!(self.mode, Mode::Select { .. }) {
            return;
        }
        let back = matches!(self.mode, Mode::Draw | Mode::Type);
        self.zoom_mode();
        self.mode = Mode::Select { purpose, anchor: None, end: false, back };
    }

    fn selected(&self, anchor: Pt, mut to: Pt) -> Region {
        if self.options.wide && matches!(self.mode, Mode::Select { purpose: Purpose::Record, .. }) {
            // As wide as the pointer says.
            to.1 = anchor.1 + ((to.0 - anchor.0).abs() * 9. / 16.).copysign(to.1 - anchor.1);
        }
        let inside = |p: Pt| (p.0.clamp(0., self.size.0), p.1.clamp(0., self.size.1));
        let (x, y, w, h) = bounds(inside(anchor), inside(to));
        (x.floor(), y.floor(), w.ceil(), h.ceil())
    }

    /// The selection being dragged, as shown.
    pub fn selection(&self) -> Option<Region> {
        match self.mode {
            Mode::Select { anchor: Some(a), .. } => Some(self.selected(a, self.pointer)),
            _ => None,
        }
    }

    fn end_selection(&mut self, taken: Option<Region>) {
        let Mode::Select { purpose, end, back, .. } = self.mode else { return };
        self.mode = Mode::Zoom;
        if let Some(r) = taken {
            self.actions.push(Action::Take(purpose, Some(r)));
        }
        if end {
            self.closing = true;
            self.actions.push(Action::Close);
        } else if back {
            self.draw_mode(self.cursor);
        }
    }

    pub fn mouse_move(&mut self, p: Pt) {
        if self.closing {
            return;
        }
        self.pointer = p;
        match self.mode {
            Mode::Zoom => {
                self.cursor = p;
                self.pen = p;
            }
            Mode::Draw => {
                self.pen = p;
                match &mut self.current {
                    Some(Op::Stroke { points, .. }) if points.last() != Some(&p) => points.push(p),
                    Some(Op::Shape { b, .. }) => *b = p,
                    _ => {}
                }
            }
            Mode::Type => {
                // The text follows the pointer until it has a letter or a click fixes it.
                if let Some(Op::Text(t)) = &mut self.current
                    && t.text.is_empty()
                {
                    t.at = p;
                    self.pen = p;
                }
            }
            Mode::Select { .. } => {}
        }
    }

    pub fn left_down(&mut self, p: Pt, mods: Mods) {
        if self.closing {
            return;
        }
        self.mouse_move(p);
        match self.mode {
            // As ZoomIt, the first click only takes the pen, once the zoom has settled.
            Mode::Zoom if !self.animation.active() => self.draw_mode(p),
            Mode::Zoom => {}
            Mode::Draw => {
                let (ink, width) = (self.options.ink, self.options.width as f32);
                let kind = match mods {
                    Mods { ctrl: true, shift: true, .. } => Some(Shape::Arrow),
                    Mods { ctrl: true, .. } => Some(Shape::Rectangle),
                    Mods { shift: true, .. } => Some(Shape::Line),
                    Mods { tab: true, .. } => Some(Shape::Ellipse),
                    _ => None,
                };
                self.current = Some(match kind {
                    Some(kind) => Op::Shape { kind, a: p, b: p, ink, width },
                    None => Op::Stroke { points: vec![p], ink, width },
                });
            }
            Mode::Type => self.finish_typing(),
            Mode::Select { ref mut anchor, .. } => *anchor = Some(p),
        }
    }

    pub fn left_up(&mut self, p: Pt) {
        if self.closing {
            return;
        }
        self.mouse_move(p);
        match self.mode {
            Mode::Draw => match self.current.take() {
                Some(Op::Shape { kind, a, mut b, ink, width }) => {
                    if self.options.snap && matches!(kind, Shape::Line | Shape::Arrow) {
                        b = snap(a, b);
                    }
                    if a != b {
                        self.doc.push(Op::Shape { kind, a, b, ink, width });
                    }
                }
                Some(op) => self.doc.push(op),
                None => {}
            },
            Mode::Select { anchor: Some(a), .. } => {
                let r = self.selected(a, p);
                self.end_selection((r.2 >= 1. && r.3 >= 1.).then_some(r));
            }
            _ => {}
        }
    }

    /// The right button goes one step back: typing, pen, zoom.
    pub fn right_down(&mut self, now: u64) {
        if self.closing {
            return;
        }
        match self.mode {
            Mode::Type => self.finish_typing(),
            Mode::Draw if self.options.live => self.actions.push(Action::PassThrough),
            Mode::Draw => self.zoom_mode(),
            Mode::Zoom => self.close(now),
            Mode::Select { .. } => self.end_selection(None),
        }
    }

    fn finish_typing(&mut self) {
        if self.mode != Mode::Type {
            return;
        }
        self.mode = Mode::Draw;
        if let Some(Op::Text(t)) = self.current.take()
            && !t.text.is_empty()
        {
            self.doc.push(Op::Text(t));
        }
    }

    fn text_size(&self) -> f32 {
        (self.size.1 / self.level / self.options.font_scale.max(1) as f32).max(MIN_TEXT).floor()
    }

    /// Steps of the wheel, or of the arrows: the zoom, the pen width with Ctrl, or the size of the text.
    pub fn wheel(&mut self, steps: i32, ctrl: bool, now: u64) {
        if self.closing {
            return;
        }
        if self.mode == Mode::Type {
            self.options.font_scale = (self.options.font_scale - steps).clamp(1, 50);
            let size = self.text_size();
            if let Some(Op::Text(t)) = &mut self.current {
                t.size = size;
            }
        } else if ctrl && self.mode == Mode::Draw {
            self.options.width = (self.options.width as i32 + steps).clamp(MIN_WIDTH as i32, MAX_WIDTH as i32) as u32;
            self.actions.push(Action::Pen);
        } else if !self.options.live && matches!(self.mode, Mode::Zoom | Mode::Draw) {
            for _ in 0..steps.abs() {
                let target = zoom::step(self.target, steps > 0);
                if target == self.target {
                    continue;
                }
                self.target = target;
                if self.options.animate {
                    self.level = self.animation.retarget(target, now, zoom::duration(self.level, target, true));
                } else {
                    self.level = target;
                    self.animation = zoom::Animation::still(target);
                }
            }
            self.reclip();
        }
    }

    fn set_ink(&mut self, ink: Ink) {
        // Neither the blur nor the highlighter works without the capture.
        if self.options.live && !matches!(ink, Ink::Solid(_)) {
            return;
        }
        self.options.ink = ink;
        if let Some(Op::Text(t)) = &mut self.current {
            t.ink = ink;
        }
        self.actions.push(Action::Pen);
    }

    /// A key, by its virtual code.
    pub fn key(&mut self, vk: u8, mods: Mods, now: u64) {
        if self.closing {
            return;
        }
        if self.mode == Mode::Type {
            match vk {
                VK_ESCAPE => self.finish_typing(),
                VK_UP => self.wheel(1, false, now),
                VK_DOWN => self.wheel(-1, false, now),
                VK_RETURN => self.type_char('\n'),
                VK_BACK => {
                    if let Some(Op::Text(t)) = &mut self.current {
                        t.text.pop();
                    }
                }
                _ => {}
            }
            return;
        }
        if let Mode::Select { .. } = self.mode {
            if vk == VK_ESCAPE {
                self.end_selection(None);
            }
            return;
        }
        match vk {
            VK_ESCAPE => self.close(now),
            VK_UP => self.wheel(1, mods.ctrl, now),
            VK_DOWN => self.wheel(-1, mods.ctrl, now),
            VK_SPACE if self.mode == Mode::Draw && self.current.is_none() => {
                let (x, y, w, h) = self.view();
                self.pen = (x + w / 2., y + h / 2.);
                self.actions.push(Action::Warp(self.pen));
            }
            b'C' | b'S' if mods.ctrl && !self.options.live => {
                let purpose = if vk == b'C' { Purpose::Copy } else { Purpose::Save };
                if mods.shift {
                    self.select(purpose);
                } else {
                    self.actions.push(Action::Take(purpose, None));
                }
            }
            b'Z' if mods.ctrl && self.current.is_none() => {
                self.doc.undo();
            }
            b'E' => self.doc.erase(),
            b'T' => {
                if self.mode == Mode::Zoom {
                    if self.animation.active() {
                        return;
                    }
                    self.draw_mode(self.cursor);
                }
                self.current = Some(Op::Text(Text { at: self.pen, text: String::new(), size: self.text_size(), ink: self.options.ink, right: mods.shift }));
                self.mode = Mode::Type;
                self.skip_t = true;
            }
            b'K' | b'W' if mods.ctrl => {
                if !self.options.live && self.current.is_none() {
                    if self.mode == Mode::Zoom && !self.animation.active() {
                        self.draw_mode(self.cursor);
                    }
                    self.doc.push(Op::Blank { white: vk == b'W' });
                }
            }
            _ => {
                if !mods.ctrl
                    && let Some(ink) = Ink::of_key(vk, mods.shift)
                {
                    self.set_ink(ink);
                }
            }
        }
    }

    pub fn type_char(&mut self, c: char) {
        // The key that began typing arrives as a letter too.
        if std::mem::take(&mut self.skip_t) && c.eq_ignore_ascii_case(&'t') {
            return;
        }
        if self.mode == Mode::Type
            && let Some(Op::Text(t)) = &mut self.current
            && (!c.is_control() || c == '\n')
        {
            t.text.push(c);
        }
    }

    /// Where the pen is, if it has to be shown.
    pub fn pen_shown(&self) -> Option<Pt> {
        (self.mode == Mode::Draw && !self.closing && self.current.is_none()).then_some(self.pen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn options() -> Options {
        Options { animate: false, smooth: true, snap: true, ink: Ink::Solid(0xFF), width: 5, font_scale: 10, live: false, wide: false }
    }
    fn zoomed() -> Session {
        Session::new((1000., 500.), (500., 250.), options(), Start::Zoom(2.), 0)
    }
    const NONE: Mods = Mods { ctrl: false, shift: false, tab: false };
    const CTRL: Mods = Mods { ctrl: true, shift: false, tab: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true, tab: false };

    fn drag(s: &mut Session, a: Pt, b: Pt, mods: Mods) {
        s.left_down(a, mods);
        s.mouse_move(b);
        s.left_up(b);
    }

    #[test]
    fn a_click_takes_the_pen_and_the_right_button_goes_back() {
        let mut s = zoomed();
        s.mouse_move((400., 200.));
        assert_eq!((s.mode, s.source()), (Mode::Zoom, (200., 100.)));
        s.left_down((400., 200.), NONE);
        s.left_up((400., 200.));
        assert_eq!((s.mode, s.doc.ops.len()), (Mode::Draw, 0));
        assert_eq!(std::mem::take(&mut s.actions), [Action::Clip(Some((200., 100., 500., 250.)))]);
        // The view stays put while drawing.
        s.mouse_move((600., 300.));
        assert_eq!((s.source(), s.pen_shown()), ((200., 100.), Some((600., 300.))));
        s.right_down(0);
        assert_eq!(std::mem::take(&mut s.actions), [Action::Clip(None), Action::Warp((400., 200.))]);
        s.right_down(0);
        assert!(s.closing);
        assert_eq!(s.actions, [Action::Close]);
    }

    #[test]
    fn modifiers_draw_shapes() {
        let mut s = zoomed();
        s.left_down((500., 250.), NONE);
        drag(&mut s, (500., 250.), (600., 300.), NONE);
        drag(&mut s, (300., 200.), (600., 201.), SHIFT);
        drag(&mut s, (300., 200.), (350., 250.), CTRL);
        drag(&mut s, (300., 200.), (350., 250.), Mods { tab: true, ..NONE });
        drag(&mut s, (300., 200.), (350., 250.), Mods { ctrl: true, shift: true, tab: false });
        // A shape without size is nothing.
        drag(&mut s, (300., 200.), (300., 200.), CTRL);
        let kinds: Vec<_> = s.doc.ops.iter().map(|o| match o { Op::Shape { kind, .. } => Some(*kind), _ => None }).collect();
        assert_eq!(kinds, [None, Some(Shape::Line), Some(Shape::Rectangle), Some(Shape::Ellipse), Some(Shape::Arrow)]);
        assert!(matches!(&s.doc.ops[1], Op::Shape { b: (600., 200.), .. }), "snapped");
        s.key(b'Z', CTRL, 0);
        assert_eq!(s.doc.ops.len(), 4);
        s.key(b'E', NONE, 0);
        assert!(s.doc.ops.is_empty());
    }

    #[test]
    fn keys_change_the_pen() {
        let mut s = zoomed();
        s.left_down((500., 250.), NONE);
        s.actions.clear();
        s.key(b'G', SHIFT, 0);
        assert_eq!(s.options.ink, Ink::Highlight(0x00FF00));
        s.wheel(100, true, 0);
        assert_eq!(s.options.width, 40);
        s.key(VK_DOWN, CTRL, 0);
        assert_eq!((s.options.width, s.level), (39, 2.));
        assert_eq!(s.actions, [Action::Pen, Action::Pen, Action::Pen]);
        s.key(b'K', CTRL, 0);
        assert_eq!(s.doc.ops, [Op::Blank { white: false }]);
        assert_eq!(s.options.ink, Ink::Highlight(0x00FF00), "Ctrl+K is not black");
    }

    #[test]
    fn typing() {
        let mut s = zoomed();
        s.key(b'T', NONE, 0);
        assert_eq!(s.mode, Mode::Type);
        s.mouse_move((450., 220.));
        for c in "tHi\u{8}".chars() {
            s.type_char(c);
        }
        s.key(VK_RETURN, NONE, 0);
        s.type_char('a');
        s.key(VK_BACK, NONE, 0);
        s.type_char('b');
        // Letters that are also commands only write.
        s.key(b'E', NONE, 0);
        s.mouse_move((10., 10.));
        let Some(Op::Text(t)) = &s.current else { panic!() };
        // 500 px / 2x / 10.
        assert_eq!((t.text.as_str(), t.at, t.size), ("Hi\nb", (450., 220.), 25.));
        s.wheel(5, false, 0);
        assert!(matches!(&s.current, Some(Op::Text(t)) if t.size == 50.));
        s.key(VK_ESCAPE, NONE, 0);
        assert_eq!((s.mode, s.doc.ops.len(), s.closing), (Mode::Draw, 1, false));
        // Nothing typed, nothing kept.
        s.key(b'T', NONE, 0);
        s.right_down(0);
        assert_eq!(s.doc.ops.len(), 1);
    }

    #[test]
    fn zooming_in_and_out_animates() {
        let mut s = Session::new((1000., 500.), (500., 250.), Options { animate: true, ..options() }, Start::Zoom(2.), 1000);
        assert_eq!(s.level, 1.);
        s.left_down((500., 250.), NONE);
        assert_eq!(s.mode, Mode::Zoom, "not while zooming");
        s.tick(1200);
        assert!(s.level > 1. && s.level < 2.);
        s.tick(2000);
        assert_eq!((s.level, s.animating()), (2., false));
        s.wheel(1, false, 2000);
        s.tick(3000);
        assert_eq!(s.level, 4.);
        s.key(VK_ESCAPE, NONE, 3000);
        assert!(s.closing && s.actions.is_empty());
        s.tick(3100);
        assert!(s.level > 1. && s.actions.is_empty());
        s.tick(9000);
        assert_eq!((s.level, &s.actions[..]), (1., &[Action::Close][..]));
    }

    #[test]
    fn copying_takes_the_view_or_a_part_of_it() {
        let mut s = zoomed();
        s.key(b'C', CTRL, 0);
        assert_eq!(std::mem::take(&mut s.actions), [Action::Take(Purpose::Copy, None)]);
        s.key(b'S', Mods { ctrl: true, shift: true, tab: false }, 0);
        drag(&mut s, (300., 200.), (100., 100.), NONE);
        assert_eq!(std::mem::take(&mut s.actions), [Action::Take(Purpose::Save, Some((100., 100., 200., 100.)))]);
        assert_eq!(s.mode, Mode::Zoom);
    }

    #[test]
    fn a_snip_ends_the_session() {
        let start = |p| Session::new((1000., 500.), (5., 5.), options(), Start::Snip(p), 0);
        let mut s = start(Purpose::Text);
        drag(&mut s, (10., 10.), (50., 40.), NONE);
        assert_eq!(s.actions, [Action::Take(Purpose::Text, Some((10., 10., 40., 30.))), Action::Close]);
        for cancel in [|s: &mut Session| s.key(VK_ESCAPE, NONE, 0), |s: &mut Session| s.right_down(0), |s: &mut Session| drag(s, (7., 7.), (7., 9.), NONE)] {
            let mut s = start(Purpose::Copy);
            cancel(&mut s);
            assert_eq!(s.actions, [Action::Close]);
        }
    }

    #[test]
    fn a_region_to_record_can_be_16_by_9() {
        let mut s = Session::new((1000., 500.), (5., 5.), Options { wide: true, ..options() }, Start::Snip(Purpose::Record), 0);
        drag(&mut s, (100., 100.), (420., 400.), NONE);
        assert_eq!(s.actions, [Action::Take(Purpose::Record, Some((100., 100., 320., 180.))), Action::Close]);
    }

    #[test]
    fn live_draw_has_no_zoom_blur_or_highlighter() {
        let live = Options { live: true, ..options() };
        let mut s = Session::new((1000., 500.), (5., 5.), live, Start::Draw, 0);
        assert!(s.actions.is_empty(), "the pointer is not held");
        s.wheel(3, false, 0);
        s.key(b'X', NONE, 0);
        s.key(b'R', SHIFT, 0);
        s.key(b'K', CTRL, 0);
        s.key(b'C', CTRL, 0);
        assert_eq!((s.level, s.options.ink, s.doc.ops.len()), (1., Ink::Solid(0xFF), 0));
        assert!(s.actions.is_empty());
        s.right_down(0);
        assert_eq!(s.actions, [Action::PassThrough]);
        s.actions.clear();
        s.key(VK_ESCAPE, NONE, 0);
        assert_eq!(s.actions, [Action::Close]);
    }
}
