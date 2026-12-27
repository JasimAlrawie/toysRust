//! The page of a utility, and the one that gathers the mouse utilities.
use super::{cards::{Art, Card, Col}, catalog::MOUSE, pages::Page as ModulePage, *};
use crate::{lang::res, ui::widgets::Kind as Button};

/// Controls of PowerToys' cards are at least this wide.
const WIDE: f32 = 240.;

impl Settings {
    /// The switch that turns the utility on.
    fn enable_card(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let what = Card { art: Art::Icon(catalog::entry(i).icon), ..Card::new(catalog::name(i)) };
        let on = self.data.enabled(i);
        if cards::switch_card(ui, id_of(3, i), c, what, on, self.data.policies[i].is_some()) {
            self.data.set_enabled(i, !on);
        }
    }

    /// Scrolls to what was searched for, if this is it.
    pub(super) fn reveal(&mut self, ui: &mut Ui, c: &Col, top: f32, i: usize, key: &str) {
        if self.target.is_some_and(|t| t == (i, key)) {
            self.target = None;
            ui.scroll_to(id_of(1, "page"), (c.y - top - 80.).max(0.));
            ui.wake_at(ui.now);
        }
    }

    fn fields(&mut self, ui: &mut Ui, c: &mut Col, top: f32, i: usize, grouped: bool) {
        let Some(page) = pages::of(ALL[i].key) else { return };
        let enabled = self.data.enabled(i);
        for f in page.fields {
            if !self.data.visible(i, f) {
                continue;
            }
            if matches!(f.kind, Kind::Heading) {
                if grouped {
                    // Within the section of a utility, smaller than the sections.
                    ui.label = Default::default();
                    c.y += 10.;
                    ui.heading(t(f.title), CAPTION, c.x + 1., c.y + 8., c.w);
                    c.y += 22.;
                } else {
                    cards::group(ui, c, t(f.title));
                }
                continue;
            }
            self.reveal(ui, c, top, i, f.key);
            ui.scope((i, f.key), |ui| self.field(ui, c, i, page, f, enabled));
        }
        ui.label = Default::default();
    }

    pub(super) fn module(&mut self, ui: &mut Ui, c: &mut Col, top: f32, i: usize) {
        let links: Vec<_> = catalog::learn(i).into_iter().collect();
        cards::intro(ui, c, Some(catalog::entry(i).picture), catalog::about(i), &links);
        self.error(ui, c);
        self.enable_card(ui, c, i);
        if ALL[i].key == crate::modules::mouse_without_borders::KEY {
            self.mouse_without_borders(ui, c, top, i);
        } else {
            self.fields(ui, c, top, i, false);
        }
    }

    pub(super) fn mouse(&mut self, ui: &mut Ui, c: &mut Col, top: f32) {
        let link = (res("LearnMore_MouseUtils.Text").to_string(), "https://aka.ms/PowerToysOverview_MouseUtilities".to_string());
        cards::intro(ui, c, Some("MouseUtils"), res("MouseUtils.ModuleDescription"), &[link]);
        self.error(ui, c);
        for (key, title) in MOUSE {
            let Some(i) = ALL.iter().position(|m| m.key == key) else { continue };
            self.reveal(ui, c, top, i, "");
            cards::group(ui, c, title());
            self.enable_card(ui, c, i);
            self.fields(ui, c, top, i, true);
        }
    }

    fn field(&mut self, ui: &mut Ui, c: &mut Col, i: usize, page: &'static ModulePage, f: &'static Field, enabled: bool) {
        let id = ui.id("control");
        let doc = self.data.docs[i].clone();
        let p = Props(&doc);
        let (title, desc) = (t(f.title), t(f.desc));
        if let Kind::Apps = f.kind {
            let value = match &self.pending {
                Some((m, g, text)) if *m == i && g.key == f.key => text.clone(),
                _ => p.str(f.key).unwrap_or("").replace("\r\n", "\n").replace('\r', "\n"),
            };
            let head = 40. + ui.paragraph_height(desc, CAPTION, c.w - 32.);
            let r = rect(c.x, c.y, c.w, head + 108.);
            ui.card(r);
            ui.say(title, BODY, r.x + PAD, r.y + 22., c.w - 32., if enabled { ui.th.ink } else { ui.th.ink3 });
            ui.paragraph(desc, CAPTION, r.x + PAD, r.y + 36., c.w - 32., ui.th.ink2);
            ui.label = (title.to_string(), desc.to_string());
            let at = rect(r.x + PAD, r.y + head + 4., c.w - 2. * PAD, 92.);
            let typed = ui.text_box(id, at, &value, BoxOpts { lines: true, enabled, ..Default::default() });
            self.typed(typed, i, f);
            c.y += r.h + 2.;
            return;
        }
        if let Kind::Set(options) = f.kind {
            if let Some(v) = Self::set(ui, c, title, p.str(f.key).unwrap_or("ALL"), options, enabled) {
                self.data.save(page, f.key, json!(v));
            }
            return;
        }
        let control = match &f.kind {
            Kind::Switch(_) => cards::switch_width(ui),
            Kind::Number { .. } | Kind::Slider { .. } | Kind::Text | Kind::Size { .. } => WIDE,
            Kind::Choice { options, .. } => ui.dropdown_width(&options.iter().map(|o| t(*o)).collect::<Vec<_>>()).max(WIDE),
            Kind::Names { options, .. } => ui.dropdown_width(options).max(WIDE),
            Kind::Words { options, .. } => ui.dropdown_width(&options.iter().map(|o| t(o.1)).collect::<Vec<_>>()).max(WIDE),
            Kind::Color { alpha, .. } => Ui::color_width(*alpha),
            Kind::Keys(default) => {
                let h = p.hotkey(f.key, *default);
                ui.hotkey_width(h).max(150.)
            }
            Kind::Open(_) => 120.,
            Kind::Heading | Kind::Apps | Kind::Set(_) => 0.,
        };
        let at = cards::card(ui, c, &Card { desc, control, enabled, ..Card::new(title) });
        let new = match &f.kind {
            Kind::Switch(default) => {
                let v = p.bool(f.key, *default);
                cards::switch(ui, id, at, v, enabled).then(|| json!(!v))
            }
            Kind::Number { default, min, max } => {
                let v = p.int(f.key, *default, *min..=*max);
                let step = if *max >= 5000 { 100. } else if *max >= 1000 { 10. } else { 1. };
                ui.number(id, at, v as f64, Span { min: *min as f64, max: *max as f64, step }, enabled).map(|v| json!(v.round() as i64))
            }
            Kind::Slider { default, min, max, step } => {
                let v = (p.float(f.key, *default as f32) as f64).clamp(*min, *max);
                let v = (v * 100.).round() / 100.;
                ui.say(&v.to_string(), CAPTION, at.x, at.cy(), 36., ui.th.ink2);
                let rail = rect(at.x + 40., at.y, at.w - 40., at.h);
                ui.slider(id, rail, v, Span { min: *min, max: *max, step: *step }, enabled).map(|v| if step.fract() == 0. { json!(v.round() as i64) } else { json!((v * 100.).round() / 100.) })
            }
            Kind::Choice { default, options } => {
                let names: Vec<&str> = options.iter().map(|o| t(*o)).collect();
                let v = p.int(f.key, *default, 0..=names.len() as i32 - 1);
                ui.dropdown(id, at, &names, Some(v as usize), enabled).map(|n| json!(n))
            }
            Kind::Names { default, options } => {
                let v = p.str(f.key).unwrap_or(default);
                ui.dropdown(id, at, options, options.iter().position(|o| *o == v), enabled).map(|n| json!(options[n]))
            }
            Kind::Words { default, options } => {
                let names: Vec<&str> = options.iter().map(|o| t(o.1)).collect();
                let v = p.str(f.key).unwrap_or(default);
                ui.dropdown(id, at, &names, options.iter().position(|o| o.0.eq_ignore_ascii_case(v)), enabled).map(|n| json!(options[n].0))
            }
            Kind::Size { width, height } => {
                let side = |k: &str, d: i32| doc["properties"][f.key][k].as_i64().map_or(d, |v| v as i32);
                let mut size = [side("width", *width), side("height", *height)];
                let mut changed = false;
                for (n, (v, name)) in size.iter_mut().zip([tr("Width", "Ancho"), tr("Height", "Alto")]).enumerate() {
                    let r = rect(at.x + n as f32 * (at.w / 2. + 2.), at.y, at.w / 2. - 2., at.h);
                    ui.label = (name.to_string(), title.to_string());
                    if let Some(new) = ui.number(ui.id(name), r, *v as f64, Span { min: 160., max: 16384., step: 10. }, enabled) {
                        (*v, changed) = (new.round() as i32, true);
                    }
                }
                changed.then(|| json!({"width": size[0], "height": size[1]}))
            }
            Kind::Color { default, alpha } => {
                let v = p.color(f.key, default);
                ui.color(id, at, v, *alpha, enabled).map(|c| json!(hex(c, *alpha)))
            }
            Kind::Keys(default) => {
                let v = p.hotkey(f.key, *default);
                let data = &self.data;
                ui.hotkey(id, at, v, *default, enabled, &|h| data.clash(h, i, f.key)).map(model::hotkey)
            }
            Kind::Text => {
                let value = p.str(f.key).unwrap_or("").to_string();
                let typed = ui.text_box(id, at, &value, BoxOpts { mono: true, enabled, ..Default::default() });
                self.typed(typed, i, f);
                None
            }
            Kind::Open(which) => {
                if ui.button(id, at, tr("Open", "Abrir"), None, Button::Standard, enabled) {
                    open_window(*which, &self.data.store.root, self.data.private, self.host);
                }
                None
            }
            Kind::Heading | Kind::Apps | Kind::Set(_) => None,
        };
        if let Some(v) = new {
            self.data.save(page, f.key, v);
        }
    }

    /// A card of options that can be on or off each. Returns the new value.
    fn set(ui: &mut Ui, c: &mut Col, title: &str, value: &str, options: &[(&str, pages::Text)], enabled: bool) -> Option<String> {
        let words: Vec<&str> = value.split(',').map(str::trim).collect();
        let all = words.iter().any(|w| w.eq_ignore_ascii_case("ALL"));
        let mut chosen: Vec<bool> = options.iter().map(|o| all || words.iter().any(|w| w.eq_ignore_ascii_case(o.0))).collect();
        let (x, w) = (c.x, c.w);
        let columns = ((w - 2. * PAD) / 190.).floor().max(1.) as usize;
        let cell = (w - 2. * PAD - (columns - 1) as f32 * 6.) / columns as f32;
        let r = rect(x, c.y, w, 52. + options.len().div_ceil(columns) as f32 * (ROW + 6.) + 6.);
        ui.card(r);
        ui.say(title, BODY, r.x + PAD, r.y + 24., w - 280., if enabled { ui.th.ink } else { ui.th.ink3 });
        ui.label = Default::default();
        let mut changed = false;
        for (n, (label, on)) in [(tr("All", "Todos"), true), (tr("None", "Ninguno"), false)].into_iter().enumerate() {
            if ui.button(ui.id(label), rect(r.right() - PAD - 196. + n as f32 * 100., r.y + 8., 96., ROW), label, None, Button::Standard, enabled) {
                chosen.iter_mut().for_each(|c| *c = on);
                changed = true;
            }
        }
        for (i, o) in options.iter().enumerate() {
            let at = rect(r.x + PAD + (i % columns) as f32 * (cell + 6.), r.y + 46. + (i / columns) as f32 * (ROW + 6.), cell, ROW);
            let kind = if chosen[i] { Button::Accent } else { Button::Standard };
            if ui.button(ui.id(o.0), at, t(o.1), chosen[i].then_some('\u{E73E}'), kind, enabled) {
                chosen[i] = !chosen[i];
                changed = true;
            }
        }
        c.y += r.h + 2.;
        changed.then(|| {
            if chosen.iter().all(|c| *c) {
                return "ALL".into();
            }
            options.iter().zip(&chosen).filter(|(_, on)| **on).map(|(o, _)| o.0).collect::<Vec<_>>().join(",")
        })
    }

    /// Saved when the box is left, so half-typed text never takes effect.
    fn typed(&mut self, typed: Typed, i: usize, f: &'static Field) {
        match typed {
            Typed::No => {}
            Typed::Changed(s) => self.pending = Some((i, f, s)),
            Typed::Done(s) => {
                self.pending = Some((i, f, s));
                self.flush();
            }
        }
    }
}

fn hex(c: Argb, alpha: bool) -> String {
    if alpha { format!("#{:02X}{:02X}{:02X}{:02X}", c.a, c.r, c.g, c.b) } else { format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b) }
}
