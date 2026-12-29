//! The pieces PowerToys' pages are made of: settings cards, groups, expanders and links.
use super::{assets, *};
use crate::lang::res;

/// The least height of a card and of a row of an expander, and the margin around their texts.
fn heights() -> (f32, f32, f32) {
    if crate::prefs::compact() { (52., 40., 14.) } else { (68., 52., 28.) }
}
const PAD: f32 = 16.;
/// Where the text starts in a card with an icon, and in the rows of an expander.
const INDENT: f32 = 58.;

/// The column of cards being laid out; `y` is where the next one goes.
pub struct Col {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Inside an expander.
    pub inside: bool,
}

#[derive(Clone, Copy)]
pub enum Art {
    None,
    Glyph(char),
    Icon(&'static str),
}

#[derive(Clone, Copy)]
pub struct Card<'a> {
    pub art: Art,
    pub title: &'a str,
    pub desc: &'a str,
    /// Room for the control at the right.
    pub control: f32,
    pub enabled: bool,
}

impl<'a> Card<'a> {
    pub fn new(title: &'a str) -> Self {
        Self { art: Art::None, title, desc: "", control: 0., enabled: true }
    }
}

struct Place {
    r: Rect,
    control: Rect,
    text_x: f32,
    text_w: f32,
    below: bool,
}

fn measure(ui: &mut Ui, c: &Col, card: &Card, right: f32) -> Place {
    let text_x = c.x + if c.inside || !matches!(card.art, Art::None) { INDENT } else { PAD };
    let right_edge = c.x + c.w - PAD - right;
    let beside = right_edge - text_x - if card.control > 0. { card.control + 24. } else { 0. };
    let below = card.control > 56. && beside < 180.;
    let text_w = if below { right_edge - text_x } else { beside };
    let text = ui.paragraph_height(card.title, BODY, text_w) + ui.paragraph_height(card.desc, CAPTION, text_w);
    let (card_height, row_height, margin) = heights();
    let h = (text + margin + if below { ROW + 8. } else { 0. }).max(if c.inside { row_height } else { card_height });
    let r = rect(c.x, c.y, c.w, h);
    let control = if below {
        rect(text_x, r.bottom() - ROW - 12., card.control.min(right_edge - text_x), ROW)
    } else {
        rect(right_edge - card.control, r.cy() - ROW / 2., card.control, ROW)
    };
    Place { r, control, text_x, text_w, below }
}

fn paint(ui: &mut Ui, c: &mut Col, card: &Card, p: &Place) {
    let r = p.r;
    let radius = if c.inside { 0. } else { 4. };
    ui.fill(r, radius, ui.th.card);
    ui.stroke(r, radius, ui.th.card_line, 1.);
    let dim = if card.enabled || ui.th.contrast { 1. } else { 0.42 };
    let (ink, ink2) = if card.enabled || !ui.th.contrast { (ui.th.ink, ui.th.ink2) } else { (ui.th.ink3, ui.th.ink3) };
    let area = r.h - if p.below { ROW + 8. } else { 0. };
    match card.art {
        Art::Glyph(g) => ui.icon(g, 20., r.x + 28., r.y + area / 2., ink.alpha(dim)),
        Art::Icon(name) => assets::icon(ui, name, 20., r.x + 28., r.y + area / 2.),
        Art::None => {}
    }
    let (h1, h2) = (ui.paragraph_height(card.title, BODY, p.text_w), ui.paragraph_height(card.desc, CAPTION, p.text_w));
    let y = r.y + (area - h1 - h2) / 2.;
    ui.paragraph(card.title, BODY, p.text_x, y, p.text_w, ink.alpha(dim));
    if !card.desc.is_empty() {
        ui.paragraph(card.desc, CAPTION, p.text_x, y + h1, p.text_w, ink2.alpha(dim));
    }
}

/// Draws a card and returns the place for its control, which is named after the card.
pub fn card(ui: &mut Ui, c: &mut Col, card: &Card) -> Rect {
    let p = measure(ui, c, card, 0.);
    paint(ui, c, card, &p);
    c.y += p.r.h + if c.inside { -1. } else { 2. };
    ui.label = (card.title.to_string(), card.desc.to_string());
    p.control
}

/// Width of a switch with its "On" or "Off".
pub fn switch_width(ui: &mut Ui) -> f32 {
    ui.measure(res("ToggleSwitch.OnContent"), BODY).max(ui.measure(res("ToggleSwitch.OffContent"), BODY)) + 52.
}

/// A switch with its "On" or "Off" at the right edge of `at`. Returns true when flipped.
pub fn switch(ui: &mut Ui, id: Id, at: Rect, on: bool, enabled: bool) -> bool {
    let word = res(if on { "ToggleSwitch.OnContent" } else { "ToggleSwitch.OffContent" });
    let w = ui.measure(word, BODY);
    let ink = if enabled { ui.th.ink } else { ui.th.ink3 };
    ui.say(word, BODY, at.right() - 52. - w, at.cy(), w + 1., ink);
    ui.toggle(id, at.right(), at.cy(), on, enabled)
}

/// A card with a switch. Returns true when flipped.
pub fn switch_card(ui: &mut Ui, id: Id, c: &mut Col, mut what: Card, on: bool, locked: bool) -> bool {
    what.control = switch_width(ui);
    if locked {
        what.desc = res("GPO_SettingIsManaged.Title");
        what.enabled = false;
    }
    let at = card(ui, c, &what);
    let flipped = switch(ui, id, at, on, what.enabled);
    ui.label = Default::default();
    flipped
}

/// A card that opens to show more rows. Returns the place for the control in its header, and
/// whether it is open; then the rows are laid out with `c.inside` until `close`.
pub fn expander(ui: &mut Ui, id: Id, c: &mut Col, mut what: Card, open: bool) -> (Rect, bool) {
    let chevron = 40.;
    what.control = what.control.max(0.);
    let p = measure(ui, c, &what, chevron);
    paint(ui, c, &what, &p);
    ui.label = Default::default();
    let st = ui.node(id, p.r, Role::Expander(open), what.title, true, 0);
    if st.hover {
        ui.fill(rect(p.r.right() - 44., p.r.cy() - 16., 32., 32.), 4., ui.th.hover);
    }
    ui.icon(if open { '\u{E70E}' } else { '\u{E70D}' }, 12., p.r.right() - 28., p.r.cy(), ui.th.ink);
    ui.ring(st, p.r, 4.);
    let now = open != ui.clicked(id);
    c.y += p.r.h - 1.;
    c.inside = now;
    if !now {
        c.y += 3.;
    }
    ui.label = (what.title.to_string(), what.desc.to_string());
    (p.control, now)
}

pub fn close(c: &mut Col) {
    if c.inside {
        c.inside = false;
        c.y += 3.;
    }
}

const PILL: Style = Style { size: 11., ..STRONG };

/// What the mark of our own utilities says to a screen reader.
pub fn only_here() -> &'static str {
    tr("Only in ToysRust", "Solo en ToysRust")
}

pub fn pill_width(ui: &mut Ui) -> f32 {
    ui.measure(tr("NEW", "NUEVO"), PILL).ceil() + 12.
}

/// The mark of our own utilities, from `x`, centered at `cy`.
pub fn pill(ui: &mut Ui, x: f32, cy: f32) {
    let w = pill_width(ui);
    ui.fill(rect(x, cy - 8., w, 16.), 8., ui.th.accent);
    ui.say(tr("NEW", "NUEVO"), PILL, x + 6., cy, w - 11., ui.th.on_accent);
}

/// The title of a page, with the mark beside it if the utility is ours.
pub fn title(ui: &mut Ui, text: &str, st: Style, x: f32, cy: f32, max_w: f32, new: bool) {
    let room = if new { pill_width(ui) + 12. } else { 0. };
    ui.label = (String::new(), if new { only_here().to_string() } else { String::new() });
    ui.heading(text, st, x, cy, max_w - room);
    ui.label = Default::default();
    if new {
        let w = ui.measure(text, st).min(max_w - room);
        pill(ui, x + w + 12., cy + 2.);
    }
}

/// Title of a group of cards.
pub fn group(ui: &mut Ui, c: &mut Col, title: &str) {
    ui.label = Default::default();
    c.y += 28.;
    ui.heading(title, HEADING, c.x + 1., c.y + 10., c.w);
    c.y += 28.;
}

pub fn open_url(url: &str) {
    let url = sys::wide(url);
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), None, None, SW_SHOWNORMAL) };
}

/// A link that opens in the browser.
pub fn web_link(ui: &mut Ui, x: f32, cy: f32, text: &str, url: &str) {
    ui.label = Default::default();
    if ui.link(ui.id(("link", url)), x, cy, text) {
        open_url(url);
    }
}

/// The top of a page: its picture, description and links, as PowerToys' `SettingsPageControl`.
pub fn intro(ui: &mut Ui, c: &mut Col, picture: Option<&'static str>, desc: &str, links: &[(String, String)]) {
    let (x, y) = (c.x, c.y);
    let beside = picture.is_some() && c.w >= 480.;
    let (pw, ph) = assets::PICTURE;
    if let Some(name) = picture {
        if name.is_empty() {
            super::logo(ui, 96., x + pw / 2., y + ph / 2.);
        } else {
            assets::picture(ui, name, x, y);
        }
    }
    let (tx, tw) = if beside { (x + pw + 16., c.w - pw - 16.) } else { (x, c.w) };
    let mut ty = if beside || picture.is_none() { y } else { y + ph + 16. };
    ty += ui.paragraph(desc, BODY, tx, ty, tw, ui.th.ink2) + 8.;
    let mut lx = tx;
    for (text, url) in links {
        let w = ui.measure(text, BODY);
        if lx > tx && lx + w > tx + tw {
            (lx, ty) = (tx, ty + 24.);
        }
        web_link(ui, lx, ty + 11., text, url);
        lx += w + 24.;
    }
    if !links.is_empty() {
        ty += 22.;
    }
    c.y = if beside { ty.max(y + ph) } else { ty } + 24.;
}

/// The background of a row with contents of its own, inside an expander or not.
pub fn panel(ui: &mut Ui, c: &mut Col, height: f32) -> Rect {
    let r = rect(c.x, c.y, c.w, height);
    let radius = if c.inside { 0. } else { 4. };
    ui.fill(r, radius, ui.th.card);
    ui.stroke(r, radius, ui.th.card_line, 1.);
    c.y += height + if c.inside { -1. } else { 2. };
    r
}

/// A row with a tick box; its texts tick it too. Returns true when flipped.
pub fn check(ui: &mut Ui, id: Id, c: &mut Col, title: &str, desc: &str, on: bool, enabled: bool) -> bool {
    let x = c.x + if c.inside { INDENT } else { PAD };
    let (tx, tw) = (x + 32., c.x + c.w - x - 32. - PAD);
    let (h1, h2) = (ui.paragraph_height(title, BODY, tw), ui.paragraph_height(desc, CAPTION, tw));
    let r = panel(ui, c, (h1 + h2 + 22.).max(44.));
    let y = r.cy() - (h1 + h2) / 2.;
    let dim = if enabled || ui.th.contrast { 1. } else { 0.42 };
    let (ink, ink2) = if enabled || !ui.th.contrast { (ui.th.ink, ui.th.ink2) } else { (ui.th.ink3, ui.th.ink3) };
    let words = id_of(id, "words");
    ui.label = Default::default();
    ui.node(words, rect(tx, y, tw, h1 + h2), Role::Handle, "", enabled, 0);
    ui.paragraph(title, BODY, tx, y, tw, ink.alpha(dim));
    if !desc.is_empty() {
        ui.paragraph(desc, CAPTION, tx, y + h1, tw, ink2.alpha(dim));
    }
    ui.label = (title.to_string(), desc.to_string());
    let flipped = ui.checkbox(id, x, r.cy(), on, enabled) | ui.clicked(words);
    ui.label = Default::default();
    flipped
}

/// The credits at the end of a page.
pub fn attribution(ui: &mut Ui, c: &mut Col, links: &[(&str, &str)]) {
    if links.is_empty() {
        return;
    }
    group(ui, c, res("Awake.SecondaryLinksHeader"));
    c.y -= 4.;
    for (text, url) in links {
        web_link(ui, c.x + 1., c.y + 11., text, url);
        c.y += 24.;
    }
}

/// A card that is a button to somewhere else.
pub fn link_card(ui: &mut Ui, id: Id, c: &mut Col, what: &Card) -> bool {
    action_card(ui, id, c, what, '\u{E76C}')
}

/// A card that is a button, with the sign of what it does at the right.
pub fn action_card(ui: &mut Ui, id: Id, c: &mut Col, what: &Card, sign: char) -> bool {
    let top = c.y;
    let mut what = *what;
    what.control = 20.;
    card(ui, c, &what);
    ui.label = Default::default();
    let r = rect(c.x, top, c.w, c.y - top - 2.);
    let st = ui.node(id, r, Role::Link, what.title, what.enabled, 0);
    if st.hover && what.enabled {
        ui.fill(r, 4., ui.th.hover);
    }
    ui.icon(sign, 12., r.right() - 20., r.cy(), if what.enabled { ui.th.ink2 } else { ui.th.ink3 });
    ui.ring(st, r, 4.);
    ui.clicked(id)
}
