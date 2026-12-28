//! What PowerToys' settings do not have: ToysRust's own options, the pages visited last and going
//! back to the defaults of a utility.
use super::{cards::{Art, Card, Col}, catalog::MOUSE, *};
use crate::{lang::res, modules::zoomit, prefs, ui::widgets::Kind as Button};

const RECENT: usize = 5;

/// What `reset` replaced, to put it back.
pub enum Undo {
    Files(Vec<(PathBuf, Value)>),
    ZoomIt(zoomit::config::Config),
}

/// The properties a setting writes.
fn keys(f: &Field) -> Vec<&'static str> {
    let key = f.key.split('#').next().unwrap_or(f.key);
    match f.kind {
        Kind::Group | Kind::None | Kind::Info(..) | Kind::Legend(_) | Kind::Faq(_) | Kind::Link(_) | Kind::Open(..) | Kind::Signal(..) | Kind::JumpPreview | Kind::Timeline | Kind::LocationWarning => vec![],
        Kind::Pair(two) => two.iter().flat_map(keys).collect(),
        Kind::Action(shown) => vec![key, shown],
        Kind::Highlight => vec!["spotlight_mode", "ripple_mode"],
        Kind::Background(_) => vec!["BreakShowBackgroundFile", "BreakShowDesktop"],
        Kind::Location => vec!["latitude", "longitude"],
        _ => vec![key],
    }
}

fn page_keys(page: &ModulePage) -> Vec<&'static str> {
    page.fields.iter().flat_map(keys).collect()
}

/// Takes `a/b` out of an object.
fn remove(at: &mut Value, key: &str) {
    let (path, last) = key.rsplit_once('/').map_or((None, key), |(a, b)| (Some(a), b));
    let mut slot = Some(at);
    for k in path.into_iter().flat_map(|p| p.split('/')) {
        slot = slot.and_then(|s| s.get_mut(k));
    }
    if let Some(o) = slot.and_then(Value::as_object_mut) {
        o.shift_remove(last);
    }
}

impl Data {
    /// Takes the properties of its page out of a utility's files, so its defaults count again. The
    /// switch that turns it on, and what the page does not show, stay.
    pub fn reset(&mut self, i: usize) -> Option<Undo> {
        let page = pages::of(ALL[i].key)?;
        let keys = page_keys(page);
        if matches!(page.shape, Shape::Registry) {
            let registry = zoomit::config::key_path(self.private, &self.store.root);
            let before = zoomit::config::Config::load(&registry);
            let mut now = before.clone();
            keys.iter().for_each(|k| now.reset(k));
            let r = now.save(&registry);
            zoomit::settings_changed(self.private);
            self.done(r);
            return Some(Undo::ZoomIt(before));
        }
        // (file, whether its values are under "properties", which of them are in it)
        let own = |file: &str| self.store.root.join(page.key).join(file);
        let files: Vec<(PathBuf, bool, Vec<&str>)> = match page.shape {
            Shape::Flat(file) => vec![(own(file), false, keys)],
            Shape::Split(file, second) => {
                let (there, here): (Vec<_>, Vec<_>) = keys.into_iter().partition(|k| second.contains(k));
                vec![(self.store.module_path(page.key), true, here), (own(file), false, there)]
            }
            _ => vec![(self.store.module_path(page.key), true, keys)],
        };
        let mut before = vec![];
        let mut result = Ok(());
        for (path, nested, keys) in files {
            let Ok(old) = Store::read(&path) else { continue };
            if !old.is_object() {
                continue;
            }
            let mut new = old.clone();
            if let Some(at) = if nested { new.get_mut("properties") } else { Some(&mut new) } {
                keys.iter().for_each(|k| remove(at, k));
            }
            if new != old {
                result = result.and(Store::write(&path, &new));
                before.push((path, old));
            }
        }
        self.done(result);
        Some(Undo::Files(before))
    }

    pub fn undo(&mut self, undo: Undo) {
        let r = match undo {
            Undo::Files(files) => {
                let mut r = Ok(());
                files.into_iter().for_each(|(path, v)| r = std::mem::replace(&mut r, Ok(())).and(Store::write(&path, &v)));
                r
            }
            Undo::ZoomIt(config) => {
                let r = config.save(&zoomit::config::key_path(self.private, &self.store.root));
                zoomit::settings_changed(self.private);
                r
            }
        };
        self.done(r);
    }

    pub(super) fn save_own(&mut self, key: &str, v: Value) {
        let r = Store::update(&prefs::path(&self.store.root), |d| d[key] = v);
        self.done(r);
        prefs::apply(&self.own);
    }
}

/// The word a page is saved as, which `Page::named` reads back.
fn word(page: Page) -> Option<&'static str> {
    match page {
        Page::Home => Some("Home"),
        Page::General => Some("General"),
        Page::Performance => Some("Performance"),
        Page::Mouse => Some(MOUSE[0].0),
        Page::Module(i) => Some(ALL[i].key),
        Page::Search => None,
    }
}

impl Settings {
    /// Remembers the page that was just opened.
    pub(super) fn visited(&mut self, page: Page) {
        let Some(word) = word(page) else { return };
        if self.data.own["last_page"] == word {
            return;
        }
        let mut recent: Vec<Value> = self.data.own["recent_pages"].as_array().cloned().unwrap_or_default();
        recent.retain(|w| w != word);
        recent.insert(0, json!(word));
        // One more, as the current one is not offered.
        recent.truncate(RECENT + 1);
        let r = Store::update(&prefs::path(&self.data.store.root), |d| (d["last_page"], d["recent_pages"]) = (json!(word), Value::Array(recent)));
        self.data.done(r);
    }

    /// The pages visited before this one, newest first.
    pub(super) fn recent(&self) -> Vec<Page> {
        let words = self.data.own["recent_pages"].as_array();
        let pages = words.into_iter().flatten().filter_map(|w| Page::named(w.as_str()?));
        pages.filter(|p| *p != self.page && *p != Page::Home).take(RECENT).collect()
    }

    /// The options of ToysRust, on the General page.
    pub(super) fn own_settings(&mut self, ui: &mut Ui, c: &mut Col) {
        cards::group(ui, c, "ToysRust");
        let own = self.data.own.clone();
        let names = [
            tr("Windows color", "Color de Windows"),
            tr("Blue", "Azul"),
            tr("Teal", "Verde azulado"),
            tr("Green", "Verde"),
            tr("Orange", "Naranja"),
            tr("Red", "Rojo"),
            tr("Pink", "Rosa"),
            tr("Purple", "Morado"),
        ];
        let desc = tr("Of ToysRust's windows. High contrast always wins.", "De las ventanas de ToysRust. El alto contraste siempre manda.");
        let control = ui.dropdown_width(&names).max(240.);
        let at = cards::card(ui, c, &Card { art: Art::Glyph('\u{E771}'), desc, control, ..Card::new(tr("Accent color", "Color de énfasis")) });
        if let Some(n) = ui.dropdown(id_of(4, "accent"), at, &names, Some(prefs::accent_of(&own)), true) {
            self.data.save_own("accent", json!(n.checked_sub(1).map_or("windows", |i| prefs::ACCENTS[i].0)));
        }
        let switches = [
            ("animations", true, '\u{E7F4}', tr("Animations", "Animaciones"), tr("Off stops them in ToysRust. On, Windows' own setting still counts.", "Desactivadas, ToysRust no anima nada. Activadas, sigue contando el ajuste de Windows.")),
            ("compact", false, '\u{E73F}', tr("Compact view", "Vista compacta"), tr("Shorter rows in this window.", "Filas más bajas en esta ventana.")),
            ("notifications", true, '\u{EA8F}', tr("Notifications", "Notificaciones"), tr("Warnings that the utilities show next to the tray icon.", "Avisos que las utilidades muestran junto al icono de la bandeja.")),
            ("reopen_last_page", false, '\u{E81C}', tr("Open on the last page", "Abrir por la última página"), tr("This window starts where you left it instead of on Home.", "Esta ventana empieza donde la dejaste y no en Inicio.")),
        ];
        for (key, default, glyph, title, desc) in switches {
            let on = own[key].as_bool().unwrap_or(default);
            if cards::switch_card(ui, id_of(4, key), c, Card { art: Art::Glyph(glyph), desc, ..Card::new(title) }, on, false) {
                self.data.save_own(key, json!(!on));
            }
        }
    }

    /// The card at the end of a utility's page: back to its defaults, or back from that.
    pub(super) fn reset_card(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        if pages::of(ALL[i].key).is_none_or(|p| page_keys(p).is_empty()) {
            return;
        }
        let done = self.undo.as_ref().is_some_and(|u| u.0 == i);
        let title = format!("{} – {}", tr("Default settings", "Ajustes predeterminados"), catalog::name(i));
        let desc = if done {
            tr("Restored. You can still undo it while this page is open.", "Restablecidos. Puedes deshacerlo mientras sigas en esta página.")
        } else {
            tr("Puts the options of this page back as they came. It stays on or off.", "Devuelve las opciones de esta página a como venían. Sigue activada o desactivada.")
        };
        let button = if done { tr("Undo", "Deshacer") } else { tr("Restore defaults", "Restablecer") };
        let control = ui.button_width(button, None);
        c.y += 8.;
        let at = cards::card(ui, c, &Card { art: Art::Glyph('\u{E7A7}'), desc, control, ..Card::new(&title) });
        if ui.button(id_of(4, ("reset", i)), at, button, None, Button::Standard, true) {
            match self.undo.take() {
                Some((m, undo)) if m == i => self.data.undo(undo),
                _ => {
                    self.flush();
                    self.undo = self.data.reset(i).map(|u| (i, u));
                }
            }
        }
        ui.label = Default::default();
    }

    /// The name of a page in the list of recent ones, and its icon.
    pub(super) fn page_entry(page: Page) -> (&'static str, &'static str) {
        match page {
            Page::Module(i) => (catalog::name(i), catalog::entry(i).icon),
            Page::Mouse => (res("MouseUtils.ModuleTitle"), "MouseUtils"),
            Page::General => (res("Shell_General.Content"), "PowerToys"),
            Page::Performance => (tr("Performance", "Rendimiento"), "PowerToys"),
            _ => (res("DashboardTitle.Text"), "PowerToys"),
        }
    }
}
