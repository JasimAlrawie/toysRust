//! What `CmdPalPage.xaml` has under the switch: the three traits, and the cards that open the
//! palette and its settings.
use super::{cards::{Art, Card, Col}, *};
use crate::cmdpal::{SETTINGS_FLAG, settings::{self, Config}, window};

impl Settings {
    pub(super) fn cmdpal(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let enabled = self.data.enabled(i);
        let cfg = Config::load(&settings::folder(&self.data.store.root, self.data.private));
        let what = Card { art: Art::Glyph('\u{E945}'), control: 240., enabled, ..Card::new(res("CmdPal_Launch.Header")) };
        let top = c.y;
        let at = cards::card(ui, c, &what);
        if let Some(h) = cfg.hotkey {
            let w = ui.caps_width(h, 13.);
            ui.caps(h, at.right() - w, at.cy(), 13., true, 1.);
        }
        ui.label = Default::default();
        let r = rect(c.x, top, c.w, c.y - top - 2.);
        let id = id_of(3, "cmdpal-launch");
        let st = ui.node(id, r, Role::Link, res("CmdPal_Launch.Header"), enabled, 0);
        if st.hover {
            ui.fill(r, 4., ui.th.hover);
        }
        ui.ring(st, r, 4.);
        if ui.clicked(id) {
            let (root, private) = (self.data.store.root.clone(), self.data.private);
            ui.after.push(Box::new(move || window::toggle(&root, private)));
        }
        let what = Card { art: Art::Glyph('\u{E713}'), desc: res("CmdPal_Settings.Description"), enabled, ..Card::new(res("CmdPal_Settings.Header")) };
        if cards::action_card(ui, id_of(3, "cmdpal-settings"), c, &what, '\u{E8A7}') {
            let (root, private, host) = (self.data.store.root.clone(), self.data.private, self.host);
            ui.after.push(Box::new(move || super::launch(&[SETTINGS_FLAG], &root, private, host)));
        }
        c.y += 8.;
        let traits = [
            ('\u{EA86}', res("CmdPal_ExtensibleHeader.Text"), res("CmdPal_ExtensibleDescription.Text")),
            ('\u{E945}', res("CmdPal_FastHeader.Text"), res("CmdPal_FastDescription.Text")),
            ('\u{E790}', res("CmdPal_ModernHeader.Text"), res("CmdPal_ModernDescription.Text")),
        ];
        let (w, y) = (c.w / 3., c.y);
        let mut tallest = 0f32;
        for (n, (glyph, head, about)) in traits.iter().enumerate() {
            let x = c.x + n as f32 * w;
            ui.icon(*glyph, 18., x + w / 2., y + 12., ui.th.ink2);
            ui.centered(head, STRONG, rect(x, y + 28., w, 20.), ui.th.ink);
            tallest = tallest.max(ui.paragraph(about, CAPTION, x + 12., y + 52., w - 24., ui.th.ink2));
        }
        c.y += 60. + tallest;
    }
}
