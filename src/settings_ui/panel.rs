//! The small panel next to the tray icon: the switch of every module and the way to the settings.
use super::*;
use crate::ui::widgets::Kind as Button;

const WIDTH: f32 = 320.;
const HEAD: f32 = 48.;
const ITEM: f32 = 40.;
const FOOT: f32 = 56.;

pub fn size() -> (f32, f32) {
    (WIDTH, (HEAD + ALL.len() as f32 * ITEM + 8. + FOOT).min(640.))
}

pub struct Panel {
    pub data: Data,
    host: HWND,
}

impl Panel {
    pub fn new(data: Data, host: HWND) -> Self {
        Self { data, host }
    }
}

impl View for Panel {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        super::logo(ui, 20., 24., HEAD / 2.);
        ui.heading("ToysRust", HEADING, 42., HEAD / 2., w - 60.);
        ui.fill(rect(0., HEAD - 1., w, 1.), 0., ui.th.line);
        ui.scroll_area(id_of(4, "modules"), rect(0., HEAD, w, h - HEAD - FOOT), |ui, top| {
            let mut y = top + 4.;
            for (i, info) in ALL.iter().enumerate() {
                let on = self.data.enabled(i);
                ui.icon(pages::of(info.key).map_or('\u{ECAA}', |p| p.icon), 16., 24., y + ITEM / 2., if on { ui.th.ink } else { ui.th.ink3 });
                ui.say(info.title, BODY, 42., y + ITEM / 2., w - 110., ui.th.ink);
                ui.label = (info.title.to_string(), String::new());
                if ui.toggle(id_of(4, i), w - 16., y + ITEM / 2., on, self.data.policies[i].is_none()) {
                    self.data.set_enabled(i, !on);
                }
                y += ITEM;
            }
            y + 4.
        });
        ui.label = Default::default();
        let y = h - FOOT;
        ui.fill(rect(0., y, w, 1.), 0., ui.th.line);
        if self.data.error.is_some() {
            ui.say(tr("The change could not be saved", "No se pudo guardar el cambio"), CAPTION, 16., y - 8., w - 32., ui.th.danger);
        }
        let half = (w - 40.) / 2.;
        if ui.button(id_of(4, "settings"), rect(16., y + 12., half, ROW), tr("Settings", "Ajustes"), Some('\u{E713}'), Button::Standard, true) {
            open(&self.data.store.root, self.data.private, self.host);
            ui.close = true;
        }
        if ui.button(id_of(4, "exit"), rect(24. + half, y + 12., half, ROW), tr("Exit", "Salir"), Some('\u{E7E8}'), Button::Standard, !self.host.is_invalid()) {
            let _ = unsafe { PostMessageW(Some(self.host), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            ui.close = true;
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::Signal => self.data.reload(),
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            _ => {}
        }
    }
}
