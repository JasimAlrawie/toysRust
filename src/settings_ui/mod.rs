//! The settings window. It runs in a process of its own (`toysrust --settings`), so it costs nothing
//! while closed. It only edits PowerToys' files; the resident process picks the changes up.
pub(crate) mod autostart;
mod host;
mod model;
mod pages;
mod panel;
mod perf;
#[cfg(test)]
pub(crate) mod tests;

use crate::{
    app::{self, log_err, tr},
    editors::{self, Editor},
    gdi::Canvas,
    modules::{ALL, ColorEditor, KeyboardEditor},
    settings::{Argb, Hotkey, Props, Store, is_enabled},
    sys,
    ui::{gfx::*, theme::{Mode, Theme}, widgets::*, window, *},
};
use pages::{Field, Kind, Page, Shape};
use serde_json::{Value, json};
use std::path::PathBuf;
use windows::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::*,
};

const SIDE: f32 = 224.;
/// Below this width the navigation shows only icons.
const NARROW: f32 = 780.;

fn t((en, es): pages::Text) -> &'static str {
    tr(en, es)
}

/// The settings files and what has been read from them.
pub struct Data {
    pub store: Store,
    general: Value,
    docs: Vec<Value>,
    /// What group policies force on or off, by module.
    pub policies: Vec<Option<bool>>,
    pub error: Option<String>,
    /// A settings folder of its own, given in the command line.
    pub private: bool,
}

impl Data {
    pub fn new(root: PathBuf, private: bool) -> Self {
        let mut d = Self { store: Store { root }, general: Value::Null, docs: vec![Value::Null; ALL.len()], policies: crate::gpo::modules(), error: None, private };
        d.reload();
        d
    }
    /// A file that is being written keeps what was read before.
    pub fn reload(&mut self) {
        if let Ok(v) = Store::read(&self.store.general_path()) {
            self.general = v;
        }
        for (doc, info) in self.docs.iter_mut().zip(ALL) {
            // Flat files are read as if their values were properties, like the others.
            let flat = match pages::of(info.key).map(|p| p.shape) {
                Some(Shape::Flat(file)) => Some(self.store.root.join(info.key).join(file)),
                _ => None,
            };
            if let Ok(v) = Store::read(&flat.clone().unwrap_or_else(|| self.store.module_path(info.key))) {
                *doc = if flat.is_some() { json!({ "properties": v }) } else { v };
            }
            if let Some(Shape::Split(file, _)) = pages::of(info.key).map(|p| p.shape)
                && let Ok(Value::Object(other)) = Store::read(&self.store.root.join(info.key).join(file))
            {
                if !doc["properties"].is_object() {
                    doc["properties"] = json!({});
                }
                doc["properties"].as_object_mut().unwrap().extend(other);
            }
        }
    }
    pub fn enabled(&self, i: usize) -> bool {
        self.policies[i].unwrap_or_else(|| is_enabled(&self.general, ALL[i].key, ALL[i].default_on))
    }
    fn done(&mut self, r: std::io::Result<()>) {
        self.error = r.as_ref().err().map(ToString::to_string);
        log_err("save settings", r);
        self.reload();
    }
    pub fn set_enabled(&mut self, i: usize, on: bool) {
        let r = self.store.set_enabled(ALL[i].key, on);
        self.done(r);
    }
    fn save(&mut self, page: &Page, key: &str, v: Value) {
        let wrap = match page.shape {
            Shape::Bare => false,
            Shape::Wrapped => !v.is_object() && !key.contains('/'),
            Shape::AllWrapped => true,
            Shape::Split(file, keys) if keys.contains(&key) => {
                let r = Store::update(&self.store.root.join(page.key).join(file), |d| d[key] = json!({ "value": v }));
                return self.done(r);
            }
            Shape::Split(..) => !v.is_object(),
            Shape::Except(bare) => !bare.contains(&key),
            Shape::Flat(file) => {
                let r = Store::update(&self.store.root.join(page.key).join(file), |d| d[key] = v);
                return self.done(r);
            }
        };
        let r = Store::update(&self.store.module_path(page.key), |d| {
            if d.as_object().is_some_and(|o| o.is_empty()) {
                *d = json!({"properties": {}, "name": page.key, "version": page.version});
            }
            model::set(d, key, v, wrap);
        });
        self.done(r);
    }
    fn keys_of(&self, i: usize, f: &Field) -> Option<Hotkey> {
        match f.kind {
            Kind::Keys(default) => Some(Props(&self.docs[i]).hotkey(f.key, default)),
            _ => None,
        }
    }
    fn visible(&self, i: usize, f: &Field) -> bool {
        let p = Props(&self.docs[i]);
        if f.word.is_some_and(|(key, default, want)| !p.str(key).unwrap_or(default).eq_ignore_ascii_case(want)) {
            return false;
        }
        f.when.is_none_or(|(key, default, want)| {
            let v = key.split('/').fold(&p.0["properties"], |v, k| &v[k]);
            let v = v.get("value").unwrap_or(v);
            v.as_i64().or_else(|| v.as_bool().map(i64::from)).unwrap_or(default) == want
        })
    }
    /// Another enabled module that already uses these keys.
    fn clash(&self, h: Hotkey, module: usize, key: &str) -> Option<String> {
        if h.key == 0 {
            return None;
        }
        (0..ALL.len()).filter(|i| self.enabled(*i) || *i == module).find_map(|i| {
            let fields = pages::of(ALL[i].key)?.fields;
            let hit = fields.iter().any(|f| (i, f.key) != (module, key) && self.visible(i, f) && self.keys_of(i, f) == Some(h));
            hit.then(|| ALL[i].title.to_string())
        })
    }
}

/// A switch that is on, and how to flip it.
type Startup = (bool, fn(bool) -> std::io::Result<()>);

/// The column of cards being laid out; `y` is where the next one goes.
struct Col {
    x: f32,
    y: f32,
    w: f32,
}

pub struct Settings {
    pub data: Data,
    /// Window of the resident process.
    host: HWND,
    monitor: perf::Monitor,
    /// Whether Windows starts us, and how to change it. None for a private instance, and in tests.
    pub startup: Option<Startup>,
    pub host_page: host::Page,
    /// 0 is the general page; then one per module, then performance.
    pub page: usize,
    /// Text typed in a box and not saved yet: (module, field, text).
    pending: Option<(usize, &'static Field, String)>,
}

impl Settings {
    pub fn new(data: Data, host: HWND) -> Self {
        Self { data, host, monitor: Default::default(), startup: None, host_page: Default::default(), page: 0, pending: None }
    }
    fn flush(&mut self) {
        if let Some((i, f, text)) = self.pending.take()
            && let Some(page) = pages::of(ALL[i].key)
        {
            let text = if matches!(f.kind, Kind::Apps) { text.replace('\n', "\r") } else { text };
            self.data.save(page, f.key, json!(text));
        }
    }
    fn go(&mut self, ui: &mut Ui, page: usize) {
        self.flush();
        self.page = page;
        ui.scroll_to(id_of(1, "page"), 0.);
    }

    fn navigation(&mut self, ui: &mut Ui, width: f32) {
        let group = id_of(1, "nav");
        let height = ui.size.1;
        let entries = [('\u{E713}', tr("General", "General"), None)].into_iter();
        let modules = ALL.iter().enumerate().map(|(i, m)| (pages::of(m.key).map_or('\u{ECAA}', |p| p.icon), m.title, Some(i)));
        let entries: Vec<_> = entries.chain(modules).chain([('\u{E9D9}', tr("Performance", "Rendimiento"), None)]).collect();
        ui.scroll_area(id_of(1, "side"), rect(0., window::CAPTION, width, height - window::CAPTION - 8.), |ui, top| {
            for (n, (icon, title, module)) in entries.iter().enumerate() {
                let r = rect(8., top + n as f32 * 40., width - 16., 36.);
                if ui.nav(id_of(group, n), r, *icon, title, self.page == n, group) {
                    self.go(ui, n);
                }
                // A dot on the modules that are running.
                if module.is_some_and(|i| self.data.enabled(i)) {
                    let x = if width > 60. { r.right() - 14. } else { r.right() - 9. };
                    let y = if width > 60. { r.cy() } else { r.y + 8. };
                    ui.fill(rect(x - 3., y - 3., 6., 6.), 3., ui.th.accent);
                }
            }
            top + entries.len() as f32 * 40.
        });
    }

    /// A card with a switch. Returns true when flipped.
    fn switch_card(ui: &mut Ui, id: Id, c: &mut Col, icon: Option<char>, title: &str, desc: &str, (on, locked): (bool, bool)) -> bool {
        let (x, w) = (c.x, c.w);
        let managed = tr("Managed by your organization.", "Administrado por tu organización.");
        let row = Row { icon, title, desc: if locked { managed } else { desc }, control: 40., enabled: !locked };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        c.y += r.h + 4.;
        ui.toggle(id, at.right(), at.cy(), on, !locked)
    }

    fn general(&mut self, ui: &mut Ui, c: &mut Col) {
        let (x, w) = (c.x, c.w);
        self.title(ui, c, "ToysRust", tr("Small utilities for Windows, compatible with the settings of PowerToys.", "Pequeñas utilidades para Windows, compatibles con los ajustes de PowerToys."));
        self.language(ui, c);
        if let Some((on, set)) = self.startup {
            let title = tr("Start with Windows", "Iniciar con Windows");
            let desc = tr("Only for your user. PowerToys and ToysRust cannot run together, so turn off its automatic start.", "Solo para tu usuario. PowerToys y ToysRust no pueden funcionar a la vez, así que desactiva su inicio automático.");
            if Self::switch_card(ui, id_of(2, "startup"), c, Some('\u{E7E8}'), title, desc, (on, crate::gpo::run_at_startup().is_some())) {
                let r = set(!on);
                self.startup = Some((if r.is_ok() { !on } else { on }, set));
                self.data.done(r);
            }
        }
        self.administrator(ui, c);
        Self::section(ui, c, tr("Utilities", "Utilidades"));
        for (i, info) in ALL.iter().enumerate() {
            let page = pages::of(info.key);
            let on = self.data.enabled(i);
            if Self::switch_card(ui, id_of(2, i), c, page.map(|p| p.icon), info.title, page.map_or("", |p| t(p.desc)), (on, self.data.policies[i].is_some())) {
                self.data.set_enabled(i, !on);
            }
        }
        Self::section(ui, c, tr("Settings files", "Archivos de ajustes"));
        let folder = self.data.store.root.to_string_lossy().into_owned();
        let button = tr("Open folder", "Abrir carpeta");
        let row = Row { icon: Some('\u{E8B7}'), title: tr("Folder", "Carpeta"), desc: &folder, control: ui.button_width(button, None), enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        if ui.button(id_of(2, "folder"), at, button, None, crate::ui::widgets::Kind::Standard, true) {
            let path = sys::wide(&folder);
            unsafe { ShellExecuteW(None, w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL) };
        }
        c.y += r.h + 4.;
        self.backup(ui, c);
    }

    fn title(&mut self, ui: &mut Ui, c: &mut Col, title: &str, desc: &str) {
        let (x, w) = (c.x, c.w);
        ui.heading(title, TITLE, x, c.y + 16., w);
        c.y += 36.;
        if !desc.is_empty() {
            c.y += ui.paragraph(desc, BODY, x, c.y, w, ui.th.ink2) + 4.;
        }
        c.y += 8.;
        if let Some(e) = &self.data.error {
            let text = format!("{} {e}", tr("The change could not be saved:", "No se pudo guardar el cambio:"));
            c.y += ui.info(x, c.y, w, Tone::Bad, &text) + 8.;
        }
    }
    fn section(ui: &mut Ui, c: &mut Col, title: &str) {
        let (x, w) = (c.x, c.w);
        c.y += 10.;
        ui.heading(title, HEADING, x, c.y + 10., w);
        c.y += 28.;
    }

    fn module(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let info = &ALL[i];
        let page = pages::of(info.key);
        self.title(ui, c, info.title, page.map_or("", |p| t(p.desc)));
        let on = self.data.enabled(i);
        let label = format!("{} {}", tr("Enable", "Activar"), info.title);
        if Self::switch_card(ui, id_of(3, i), c, page.map(|p| p.icon), &label, "", (on, self.data.policies[i].is_some())) {
            self.data.set_enabled(i, !on);
        }
        let Some(page) = page else { return };
        for f in page.fields {
            if !self.data.visible(i, f) {
                continue;
            }
            if matches!(f.kind, Kind::Heading) {
                Self::section(ui, c, t(f.title));
                continue;
            }
            ui.scope((i, f.key), |ui| self.field(ui, c, i, page, f));
        }
    }

    fn field(&mut self, ui: &mut Ui, c: &mut Col, i: usize, page: &'static Page, f: &'static Field) {
        let (x, w) = (c.x, c.w);
        let id = ui.id("control");
        let doc = self.data.docs[i].clone();
        let p = Props(&doc);
        let (title, desc) = (t(f.title), t(f.desc));
        if let Kind::Apps = f.kind {
            let value = match &self.pending {
                Some((m, g, text)) if *m == i && g.key == f.key => text.clone(),
                _ => p.str(f.key).unwrap_or("").replace("\r\n", "\n").replace('\r', "\n"),
            };
            let head = 34. + ui.paragraph_height(desc, CAPTION, w - 32.);
            let r = rect(x, c.y, w, head + 108.);
            ui.card(r);
            ui.say(title, BODY, r.x + PAD, r.y + 20., w - 32., ui.th.ink);
            ui.paragraph(desc, CAPTION, r.x + PAD, r.y + 32., w - 32., ui.th.ink2);
            ui.label = (title.to_string(), desc.to_string());
            let at = rect(r.x + PAD, r.y + head + 4., w - 2. * PAD, 92.);
            self.typed(ui.text_box(id, at, &value, BoxOpts { lines: true, ..Default::default() }), i, f);
            c.y += r.h + 4.;
            return;
        }
        if let Kind::Set(options) = f.kind {
            if let Some(v) = Self::set(ui, c, title, p.str(f.key).unwrap_or("ALL"), options) {
                self.data.save(page, f.key, json!(v));
            }
            return;
        }
        let control = match &f.kind {
            Kind::Switch(_) => 40.,
            Kind::Number { .. } => 110.,
            Kind::Slider { .. } => 240.,
            Kind::Choice { options, .. } => ui.dropdown_width(&options.iter().map(|o| t(*o)).collect::<Vec<_>>()),
            Kind::Names { options, .. } => ui.dropdown_width(options),
            Kind::Words { options, .. } => ui.dropdown_width(&options.iter().map(|o| t(o.1)).collect::<Vec<_>>()),
            Kind::Size { .. } => 240.,
            Kind::Color { alpha, .. } => Ui::color_width(*alpha),
            Kind::Keys(default) => {
                let h = p.hotkey(f.key, *default);
                ui.hotkey_width(h).max(150.)
            }
            Kind::Text => 240.,
            Kind::Open(_) => 120.,
            Kind::Heading | Kind::Apps | Kind::Set(_) => 0.,
        };
        let row = Row { icon: None, title, desc, control, enabled: true };
        let r = rect(x, c.y, w, ui.row_height(w, &row, 52.));
        ui.card(r);
        let at = ui.row(r, &row);
        c.y += r.h + 4.;
        let new = match &f.kind {
            Kind::Switch(default) => {
                let v = p.bool(f.key, *default);
                ui.toggle(id, at.right(), at.cy(), v, true).then(|| json!(!v))
            }
            Kind::Number { default, min, max } => {
                let v = p.int(f.key, *default, *min..=*max);
                let step = if *max >= 5000 { 100. } else if *max >= 1000 { 10. } else { 1. };
                ui.number(id, at, v as f64, Span { min: *min as f64, max: *max as f64, step }, true).map(|v| json!(v.round() as i64))
            }
            Kind::Slider { default, min, max, step } => {
                let v = (p.float(f.key, *default as f32) as f64).clamp(*min, *max);
                let v = (v * 100.).round() / 100.;
                ui.say(&v.to_string(), CAPTION, at.x, at.cy(), 36., ui.th.ink2);
                let rail = rect(at.x + 40., at.y, at.w - 40., at.h);
                ui.slider(id, rail, v, Span { min: *min, max: *max, step: *step }, true).map(|v| if step.fract() == 0. { json!(v.round() as i64) } else { json!((v * 100.).round() / 100.) })
            }
            Kind::Choice { default, options } => {
                let names: Vec<&str> = options.iter().map(|o| t(*o)).collect();
                let v = p.int(f.key, *default, 0..=names.len() as i32 - 1);
                ui.dropdown(id, at, &names, Some(v as usize), true).map(|n| json!(n))
            }
            Kind::Names { default, options } => {
                let v = p.str(f.key).unwrap_or(default);
                ui.dropdown(id, at, options, options.iter().position(|o| *o == v), true).map(|n| json!(options[n]))
            }
            Kind::Words { default, options } => {
                let names: Vec<&str> = options.iter().map(|o| t(o.1)).collect();
                let v = p.str(f.key).unwrap_or(default);
                ui.dropdown(id, at, &names, options.iter().position(|o| o.0.eq_ignore_ascii_case(v)), true).map(|n| json!(options[n].0))
            }
            Kind::Size { width, height } => {
                let side = |k: &str, d: i32| doc["properties"][f.key][k].as_i64().map_or(d, |v| v as i32);
                let mut size = [side("width", *width), side("height", *height)];
                let mut changed = false;
                for (n, (v, name)) in size.iter_mut().zip([tr("Width", "Ancho"), tr("Height", "Alto")]).enumerate() {
                    let r = rect(at.x + n as f32 * 122., at.y, 118., at.h);
                    ui.label = (name.to_string(), title.to_string());
                    if let Some(new) = ui.number(ui.id(name), r, *v as f64, Span { min: 160., max: 16384., step: 10. }, true) {
                        (*v, changed) = (new.round() as i32, true);
                    }
                }
                changed.then(|| json!({"width": size[0], "height": size[1]}))
            }
            Kind::Color { default, alpha } => {
                let v = p.color(f.key, default);
                ui.color(id, at, v, *alpha, true).map(|c| json!(hex(c, *alpha)))
            }
            Kind::Keys(default) => {
                let v = p.hotkey(f.key, *default);
                let data = &self.data;
                ui.hotkey(id, at, v, *default, true, &|h| data.clash(h, i, f.key)).map(model::hotkey)
            }
            Kind::Text => {
                let value = p.str(f.key).unwrap_or("").to_string();
                let typed = ui.text_box(id, at, &value, BoxOpts { mono: true, ..Default::default() });
                self.typed(typed, i, f);
                None
            }
            Kind::Open(which) => {
                if ui.button(id, at, tr("Open", "Abrir"), None, crate::ui::widgets::Kind::Standard, true) {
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
    fn set(ui: &mut Ui, c: &mut Col, title: &str, value: &str, options: &[(&str, pages::Text)]) -> Option<String> {
        let words: Vec<&str> = value.split(',').map(str::trim).collect();
        let all = words.iter().any(|w| w.eq_ignore_ascii_case("ALL"));
        let mut chosen: Vec<bool> = options.iter().map(|o| all || words.iter().any(|w| w.eq_ignore_ascii_case(o.0))).collect();
        let (x, w) = (c.x, c.w);
        let columns = ((w - 2. * PAD) / 190.).floor().max(1.) as usize;
        let cell = (w - 2. * PAD - (columns - 1) as f32 * 6.) / columns as f32;
        let r = rect(x, c.y, w, 52. + options.len().div_ceil(columns) as f32 * (ROW + 6.) + 6.);
        ui.card(r);
        ui.say(title, BODY, r.x + PAD, r.y + 24., w - 280., ui.th.ink);
        ui.label = Default::default();
        let mut changed = false;
        for (n, (label, on)) in [(tr("All", "Todos"), true), (tr("None", "Ninguno"), false)].into_iter().enumerate() {
            if ui.button(ui.id(label), rect(r.right() - PAD - 196. + n as f32 * 100., r.y + 8., 96., ROW), label, None, crate::ui::widgets::Kind::Standard, true) {
                chosen.iter_mut().for_each(|c| *c = on);
                changed = true;
            }
        }
        for (i, o) in options.iter().enumerate() {
            let at = rect(r.x + PAD + (i % columns) as f32 * (cell + 6.), r.y + 46. + (i / columns) as f32 * (ROW + 6.), cell, ROW);
            let kind = if chosen[i] { crate::ui::widgets::Kind::Accent } else { crate::ui::widgets::Kind::Standard };
            if ui.button(ui.id(o.0), at, t(o.1), chosen[i].then_some('\u{E73E}'), kind, true) {
                chosen[i] = !chosen[i];
                changed = true;
            }
        }
        c.y += r.h + 4.;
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

impl View for Settings {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        let side = if w < NARROW { 56. } else { SIDE };
        logo(ui, 20., 24., window::CAPTION / 2.);
        ui.say("ToysRust", STRONG, 42., window::CAPTION / 2., 200., ui.th.ink);
        self.navigation(ui, side);
        let panel = rect(side, window::CAPTION, w - side - 8., h - window::CAPTION - 8.);
        ui.card(panel);
        ui.scroll_area(id_of(1, "page"), panel.inset(1., 1.), |ui, top| {
            let cw = (panel.w - 48.).min(760.);
            let mut c = Col { x: panel.x + 24., y: top + 16., w: cw };
            match self.page {
                0 => self.general(ui, &mut c),
                n if n <= ALL.len() => self.module(ui, &mut c, n - 1),
                _ => {
                    self.title(ui, &mut c, tr("Performance", "Rendimiento"), tr("What the resident part of ToysRust is using right now.", "Lo que está usando ahora mismo la parte residente de ToysRust."));
                    c.y = self.monitor.page(ui, self.host, c.x, c.y, c.w);
                }
            }
            c.y + 24.
        });
        ui.caption_buttons();
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::Closing | Notice::Active(false) => self.flush(),
            Notice::Signal | Notice::Active(true) => {
                self.data.reload();
                self.host_page.picked();
            }
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            Notice::Message(_) | Notice::Moved => {}
        }
    }
}

/// Which window this process shows.
#[derive(Clone, Copy)]
pub enum Window {
    Settings,
    /// The editor of Keyboard Manager.
    Keyboard,
    /// The editor of Color Picker.
    Colors,
    /// Advanced Paste's list of actions.
    Paste,
    /// Next to this rectangle of the tray icon.
    Panel(RECT),
    /// FancyZones' layout editor.
    Zones,
    /// One of the windows in `editors`, which run on their own.
    Editor(Editor),
}

fn class_of(which: Window, private: bool) -> PCWSTR {
    match (which, private) {
        (Window::Keyboard, false) => w!("ToysRust.Keyboard"),
        (Window::Keyboard, true) => w!("ToysRust.Keyboard-private"),
        (Window::Colors, false) => w!("ToysRust.Colors"),
        (Window::Colors, true) => w!("ToysRust.Colors-private"),
        (Window::Paste, false) => w!("ToysRust.AdvancedPaste"),
        (Window::Paste, true) => w!("ToysRust.AdvancedPaste-private"),
        (Window::Settings, false) => w!("ToysRust.Settings"),
        (Window::Settings, true) => w!("ToysRust.Settings-private"),
        (Window::Panel(_), false) => w!("ToysRust.Panel"),
        (Window::Panel(_), true) => w!("ToysRust.Panel-private"),
        (Window::Zones, false) => w!("ToysRust.ZonesEditor"),
        (Window::Zones, true) => w!("ToysRust.ZonesEditor-private"),
        (Window::Editor(e), p) => e.class(p),
    }
}

/// Starts a window process of ours, telling it where the resident one and a private folder are.
fn launch(arg: &[&str], root: &std::path::Path, private: bool, host: HWND) {
    let Ok(exe) = std::env::current_exe() else { return };
    let mut c = std::process::Command::new(exe);
    c.args(arg).args(["--host", &(host.0 as usize).to_string()]);
    if private {
        c.arg("--settings-dir").arg(root);
    }
    match c.spawn() {
        // Lets the new window come to the front.
        Ok(child) => drop(unsafe { AllowSetForegroundWindow(child.id()) }),
        Err(e) => log_err("open a window", Err(e)),
    }
}

/// Shows the settings, or brings them to the front if they are already open.
pub fn open(root: &std::path::Path, private: bool, host: HWND) {
    open_window(Window::Settings, root, private, host);
}

/// Shows one of our windows, or brings it to the front if it is already open.
pub fn open_window(which: Window, root: &std::path::Path, private: bool, host: HWND) {
    if let Window::Editor(e) = which {
        return editors::open(e, root, private, None);
    }
    if let Ok(w) = unsafe { FindWindowW(class_of(which, private), None) } {
        unsafe {
            if IsIconic(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            let _ = SetForegroundWindow(w);
        }
    } else {
        launch(&[argument(which)], root, private, host);
    }
}

/// Command line that opens it; see `app::run`.
fn argument(which: Window) -> &'static str {
    match which {
        Window::Keyboard => "--keyboard-editor",
        Window::Colors => "--color-editor",
        Window::Paste => "--advanced-paste",
        _ => "--settings",
    }
}

/// Opens FancyZones' layout editor, or closes it if it is open, as PowerToys' shortcut does.
pub fn toggle_zones(root: &std::path::Path, private: bool, host: HWND) {
    match unsafe { FindWindowW(class_of(Window::Zones, private), None) } {
        Ok(w) => _ = unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) },
        Err(_) => launch(&["--zones"], root, private, host),
    }
}

/// Shows the panel next to the tray icon. If it was just dismissed by this very click, it stays so.
pub fn open_panel(root: &std::path::Path, private: bool, host: HWND, icon: RECT) {
    if unsafe { FindWindowW(class_of(Window::Panel(icon), private), None) }.is_err() {
        let at = format!("{},{},{},{}", icon.left, icon.top, icon.right, icon.bottom);
        launch(&["--panel", &at], root, private, host);
    }
}

fn changed(h: HANDLE) {
    let _ = unsafe { FindNextChangeNotification(h) };
}

/// Entry point of the settings process. `root` is the folder of PowerToys' settings.
pub fn run(which: Window, root: PathBuf, private: bool, icon: HICON, host: HWND) -> Result<()> {
    if let Window::Paste = which {
        return crate::modules::advanced_paste::show(&root, icon, class_of(which, private));
    }
    let dir = sys::wide(&root.to_string_lossy());
    let watch = unsafe { FindFirstChangeNotificationW(PCWSTR(dir.as_ptr()), true, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) }.ok();
    let options = window::Options {
        class: class_of(which, private),
        title: tr("ToysRust settings", "Ajustes de ToysRust").into(),
        size: (1000., 680.),
        min: (560., 420.),
        icon,
        flyout: None::<RECT>,
        hidden: false,
        signal: watch,
        on_signal: changed,
    };
    let zones = matches!(which, Window::Zones).then(|| crate::modules::fancy_zones::editor::Editor::new(&root));
    let data = Data::new(root, private);
    let (options, view): (_, Box<dyn View>) = match which {
        Window::Settings => {
            let mut view = Settings::new(data, host);
            view.startup = (!private).then(|| (autostart::enabled(), autostart::set as fn(bool) -> _));
            (options, Box::new(view))
        }
        Window::Keyboard => {
            let options = window::Options { title: "Keyboard Manager".into(), size: (900., 680.), min: (600., 420.), ..options };
            (options, Box::new(KeyboardEditor::new(data.store.root, private)))
        }
        Window::Colors => {
            let options = window::Options { title: "Color Picker".into(), size: (720., 700.), min: (480., 420.), ..options };
            (options, Box::new(ColorEditor::new(data.store.root, private, host)))
        }
        Window::Paste => unreachable!("shown above"),
        Window::Panel(at) => (window::Options { size: panel::size(), min: panel::size(), flyout: Some(at), ..options }, Box::new(panel::Panel::new(data, host))),
        Window::Editor(e) => return editors::run(e, None, data.store.root, private, icon),
        Window::Zones => {
            use crate::modules::fancy_zones::editor::{MIN_SIZE, SIZE};
            let title = tr("FancyZones layouts", "Diseños de FancyZones").into();
            (window::Options { title, size: SIZE, min: MIN_SIZE, ..options }, Box::new(zones.unwrap()))
        }
    };
    window::run(options, Theme::load(Mode::System), view)
}

/// Our icon, `size` wide.
pub fn logo(ui: &mut Ui, size: f32, cx: f32, cy: f32) {
    const PIXELS: i32 = 64;
    thread_local!(static LOGO: std::cell::OnceCell<Option<Image>> = const { std::cell::OnceCell::new() });
    let image = LOGO.with(|l| {
        l.get_or_init(|| {
            let icon = app::load_icon(PIXELS).ok()?;
            let canvas = Canvas::new(PIXELS, PIXELS).ok()?;
            let drawn = unsafe { DrawIconEx(canvas.dc, 0, 0, icon, PIXELS, PIXELS, 0, None, DI_NORMAL) };
            let _ = unsafe { DestroyIcon(icon) };
            drawn.ok()?;
            Some(Image { size: PIXELS as u32, pixels: std::rc::Rc::new(canvas.pixels().to_vec()) })
        })
        .clone()
    });
    if let Some(image) = image {
        ui.image(rect(cx - size / 2., cy - size / 2., size, size), &image);
    }
}
