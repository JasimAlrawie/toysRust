//! The window of Environment Variables: profiles, the user's and the computer's variables, and what
//! new programs will see.
use super::{env::{self, Env, Kind as Source, Profile, Var}, env_registry::Registry, *};
use std::collections::HashSet;
use windows::Win32::System::{Com::CoCreateGuid, Environment::ExpandEnvironmentStringsW};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Set { User, System, Profile(usize) }

struct Draft {
    set: Set,
    /// Name of the variable being edited; None adds one.
    original: Option<String>,
    name: String,
    value: String,
}

enum Doomed {
    Profile(usize),
    Variable(Set, String),
}

pub(super) struct EnvWindow {
    env: Box<dyn Env>,
    file: PathBuf,
    root: PathBuf,
    private: bool,
    elevated: bool,
    user: Vec<(String, String)>,
    system: Vec<(String, String)>,
    profiles: Vec<Profile>,
    error: Option<String>,
    /// 0 the variables, 1 the applied list.
    page: usize,
    /// Sections and profiles shown folded out.
    open: HashSet<Set>,
    draft: Option<Draft>,
    /// (profile being renamed or None for a new one, name, apply it)
    profile: Option<(Option<usize>, String, bool)>,
    doomed: Option<Doomed>,
}

fn expand(text: &str) -> String {
    let from = sys::wide(text);
    let mut to = vec![0u16; 32768];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(from.as_ptr()), Some(&mut to)) } as usize;
    if n == 0 || n > to.len() { text.into() } else { String::from_utf16_lossy(&to[..n - 1]) }
}

fn not_applicable() -> &'static str {
    tr("The profile cannot be applied: a name or a value is not valid.", "No se puede aplicar el perfil: un nombre o un valor no es válido.")
}

impl EnvWindow {
    pub(super) fn new(env: Box<dyn Env>, root: PathBuf, private: bool, elevated: bool) -> Self {
        let file = root.join("EnvironmentVariables").join("profiles.json");
        let mut w = Self {
            env, file, root, private, elevated, user: vec![], system: vec![], profiles: vec![], error: None, page: 0,
            open: [Set::User].into(), draft: None, profile: None, doomed: None,
        };
        w.load();
        w
    }

    #[cfg(test)]
    pub(super) fn user_variables(&self) -> &[(String, String)] {
        &self.user
    }

    fn refresh(&mut self) {
        (self.user, self.system) = (self.env.all(false), self.env.all(true));
    }

    /// Reads everything again. A profile marked as applied that no longer is gets unmarked.
    fn load(&mut self) {
        self.refresh();
        self.profiles = match env::read_profiles(&self.file) {
            Ok(p) => p,
            Err(e) => return self.error = Some(format!("{}: {e}", tr("The profiles could not be read", "No se pudieron leer los perfiles"))),
        };
        let mut changed = false;
        let mut applied = false;
        for p in self.profiles.iter_mut().filter(|p| p.enabled) {
            let why = if applied {
                None
            } else if !p.applicable(&*self.env) {
                Some(not_applicable())
            } else if !p.applied(&*self.env) {
                Some(tr("The variables of the applied profile changed outside this window, so it is shown as off.", "Las variables del perfil aplicado cambiaron fuera de esta ventana, así que se muestra desactivado."))
            } else {
                applied = true;
                continue;
            };
            (p.enabled, changed) = (false, true);
            if why.is_some() {
                self.error = why.map(Into::into);
            }
        }
        if changed {
            self.save();
        }
    }

    fn save(&mut self) {
        // Profiles that cannot be read are not overwritten.
        if let Err(e) = env::read_profiles(&self.file).and_then(|_| env::write_profiles(&self.file, &self.profiles)) {
            self.error = Some(format!("{}: {e}", tr("The profiles could not be saved", "No se pudieron guardar los perfiles")));
        }
    }

    fn done(&mut self, r: std::io::Result<()>) {
        self.error = r.err().map(|e| format!("{}: {e}", tr("The variable could not be written", "No se pudo escribir la variable")));
        self.refresh();
    }

    fn applied(&self) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.enabled)
    }

    fn turn_off(&mut self) -> std::io::Result<()> {
        let Some(p) = self.profiles.iter_mut().find(|p| p.enabled) else { return Ok(()) };
        p.unapply(&mut *self.env)?;
        p.enabled = false;
        Ok(())
    }

    fn turn_on(&mut self, i: usize) {
        if !self.profiles[i].applicable(&*self.env) {
            return self.error = Some(not_applicable().into());
        }
        let r = self.turn_off().and_then(|()| self.profiles[i].apply(&mut *self.env));
        self.profiles[i].enabled = r.is_ok();
        self.done(r);
        self.save();
    }

    fn variables(&self, set: Set) -> Vec<Var> {
        let of = |l: &[(String, String)]| l.iter().map(|(n, v)| Var::new(n, v)).collect();
        match set {
            Set::User => of(&self.user),
            Set::System => of(&self.system),
            Set::Profile(i) => self.profiles[i].variables.iter().map(|v| v.0.clone()).collect(),
        }
    }

    fn write(&mut self, set: Set, original: Option<&str>, edited: Var) {
        match set {
            Set::User | Set::System => {
                let r = env::write_variable(&mut *self.env, set == Set::System, original, &edited, None);
                self.done(r);
            }
            Set::Profile(i) => {
                let before = self.profiles[i].clone();
                let list = &mut self.profiles[i].variables;
                // A variable renamed onto another one replaces it.
                if original.is_some_and(|o| !env::same(o, &edited.name)) {
                    list.retain(|v| !env::same(&v.0.name, &edited.name));
                }
                match list.iter().position(|v| env::same(&v.0.name, original.unwrap_or(&edited.name))) {
                    Some(at) => list[at].0 = edited.clone(),
                    None => list.push((edited.clone(), false)),
                }
                if before.enabled {
                    let r = env::write_variable(&mut *self.env, false, original, &edited, Some(&before));
                    self.done(r);
                }
                self.save();
            }
        }
    }

    fn remove(&mut self, doomed: Doomed) {
        match doomed {
            Doomed::Profile(i) => {
                if self.profiles[i].enabled {
                    let r = self.turn_off();
                    self.done(r);
                }
                self.profiles.remove(i);
                self.open.retain(|s| !matches!(s, Set::Profile(_)));
                self.save();
            }
            Doomed::Variable(Set::Profile(i), name) => {
                let before = self.profiles[i].clone();
                self.profiles[i].variables.retain(|v| !env::same(&v.0.name, &name));
                if before.enabled {
                    let r = before.unapply_variable(&mut *self.env, &name).map(|()| self.env.notify());
                    self.done(r);
                }
                self.save();
            }
            Doomed::Variable(set, name) => {
                let r = self.env.delete(set == Set::System, &name).map(|()| self.env.notify());
                self.done(r);
            }
        }
    }

    fn edit(&mut self, ui: &mut Ui, set: Set, v: Option<&Var>) {
        let (name, value) = v.map_or_else(Default::default, |v| (v.name.clone(), v.value.clone()));
        self.draft = Some(Draft { set, original: v.map(|v| v.name.clone()), name, value });
        ui.open(id_of(2, "variable"), false);
    }

    /// A heading that folds its contents, with a button to add to them. Returns the height used.
    fn section(&mut self, ui: &mut Ui, set: Set, y: f32, w: f32, title: &str, editable: bool) -> f32 {
        let open = self.open.contains(&set);
        ui.card(rect(16., y, w, 44.));
        let mut right = 16. + w - 8.;
        ui.scope(("section", set), |ui| {
            let fold = if open { tr("Fold", "Plegar") } else { tr("Unfold", "Desplegar") };
            if small(ui, ui.id("fold"), (22., y + 6.), &format!("{fold} {title}"), if open { '\u{E70E}' } else { '\u{E70D}' }, Kind::Subtle, true) && !self.open.remove(&set) {
                self.open.insert(set);
            }
            if let Set::Profile(i) = set {
                let on = self.profiles[i].enabled;
                right -= ROW;
                if small(ui, ui.id("delete"), (right, y + 6.), &format!("{} {title}", tr("Delete", "Eliminar")), '\u{E74D}', Kind::Subtle, true) {
                    self.doomed = Some(Doomed::Profile(i));
                    ui.open(id_of(2, "delete"), false);
                }
                right -= ROW;
                if small(ui, ui.id("rename"), (right, y + 6.), &format!("{} {title}", tr("Edit", "Editar")), '\u{E70F}', Kind::Subtle, true) {
                    self.profile = Some((Some(i), self.profiles[i].name.clone(), on));
                    ui.open(id_of(2, "profile"), false);
                }
                if named(ui, &format!("{} {title}", tr("Apply", "Aplicar")), |ui| ui.toggle(ui.id("apply"), right - 8., y + 22., on, true)) {
                    if on {
                        let r = self.turn_off();
                        self.done(r);
                        self.save();
                    } else {
                        self.turn_on(i);
                    }
                }
                right -= 56.;
            }
            if editable {
                right -= ROW;
                if small(ui, ui.id("add"), (right, y + 6.), &format!("{} {title}", tr("Add to", "Añadir a")), '\u{E710}', Kind::Subtle, true) {
                    self.open.insert(set);
                    self.edit(ui, set, None);
                }
            }
        });
        ui.say(title, STRONG, 62., y + 22., right - 66., ui.th.ink);
        48.
    }

    fn rows(&mut self, ui: &mut Ui, set: Set, mut y: f32, w: f32, editable: bool, area: Rect) -> f32 {
        if !self.open.contains(&set) {
            return y;
        }
        for v in self.variables(set) {
            if y + 36. > area.y && y < area.bottom() {
                let buttons = 16. + w - 8. - 2. * ROW;
                let name = 240f32.min(w * 0.35);
                ui.say(&v.name, BODY, 32., y + 18., name - 8., ui.th.ink);
                ui.say(&v.value, CAPTION, 32. + name, y + 18., buttons - name - 40., ui.th.ink2);
                if editable {
                    ui.scope(("row", set, &v.name), |ui| {
                        if small(ui, ui.id("edit"), (buttons, y + 2.), &format!("{} {}", tr("Edit", "Editar"), v.name), '\u{E70F}', Kind::Subtle, true) {
                            self.edit(ui, set, Some(&v));
                        }
                        if small(ui, ui.id("delete"), (buttons + ROW, y + 2.), &format!("{} {}", tr("Delete", "Eliminar"), v.name), '\u{E74D}', Kind::Subtle, true) {
                            self.doomed = Some(Doomed::Variable(set, v.name.clone()));
                            ui.open(id_of(2, "delete"), false);
                        }
                    });
                }
                ui.fill(rect(32., y + 35., w - 32., 1.), 0., ui.th.line);
            }
            y += 36.;
        }
        y + 8.
    }

    fn lists(&mut self, ui: &mut Ui, mut y: f32, w: f32, area: Rect) -> f32 {
        ui.heading(tr("Profiles", "Perfiles"), HEADING, 16., y + 14., w);
        y += 30.;
        let mut i = 0;
        // A profile can be deleted while the list is drawn.
        while i < self.profiles.len() {
            let name = self.profiles[i].name.clone();
            y += self.section(ui, Set::Profile(i), y, w, &name, true);
            if i < self.profiles.len() {
                y = self.rows(ui, Set::Profile(i), y, w, true, area);
            }
            i += 1;
        }
        if self.profiles.is_empty() {
            ui.say(tr("No profiles yet.", "Aún no hay perfiles."), CAPTION, 16., y + 10., w, ui.th.ink2);
            y += 24.;
        }
        ui.heading(tr("Default variables", "Variables predeterminadas"), HEADING, 16., y + 18., w);
        y += 36.;
        y += self.section(ui, Set::User, y, w, tr("User", "Usuario"), true);
        y = self.rows(ui, Set::User, y, w, true, area);
        let admin = self.elevated;
        y += self.section(ui, Set::System, y, w, tr("System", "Sistema"), admin);
        self.rows(ui, Set::System, y, w, admin, area)
    }

    fn applied_list(&mut self, ui: &mut Ui, mut y: f32, w: f32, area: Rect) -> f32 {
        let list = env::applied(self.applied(), &self.user, &self.system, expand);
        for (source, v) in list {
            if y + 40. > area.y && y < area.bottom() {
                let tag = match source {
                    Source::Path => tr("System and user", "Sistema y usuario"),
                    Source::Duplicate => tr("Both, the user's wins", "Ambos, gana el usuario"),
                    Source::Profile => tr("Profile", "Perfil"),
                    Source::User => tr("User", "Usuario"),
                    Source::System => tr("System", "Sistema"),
                };
                let name = 220f32.min(w * 0.3);
                ui.say(&v.name, BODY, 20., y + 20., name - 8., ui.th.ink);
                let right = ui.pill(16. + w - 4., y + 20., tag, None, true);
                ui.say(&v.value, CAPTION, 20. + name, y + 20., right.x - name - 28., ui.th.ink2);
                ui.fill(rect(20., y + 39., w - 8., 1.), 0., ui.th.line);
            }
            y += 40.;
        }
        y
    }

    fn variable_dialog(&mut self, ui: &mut Ui) {
        let Some(mut d) = self.draft.take() else { return };
        let owner = id_of(2, "variable");
        let title = if d.original.is_some() { tr("Edit variable", "Editar variable") } else { tr("Add variable", "Añadir variable") };
        let list = env::is_list(&d.name);
        let ok = env::valid_variable(&Var::new(&d.name, &d.value));
        let buttons = [(tr("Save", "Guardar"), Kind::Accent, ok), (tr("Cancel", "Cancelar"), Kind::Standard, true)];
        // What a profile can take over.
        let mut known: Vec<(String, String)> = match (d.set, &d.original) {
            (Set::Profile(_), None) => self.user.iter().chain(&self.system).cloned().collect(),
            _ => vec![],
        };
        known.sort_by_key(|v| v.0.to_lowercase());
        let (width, height) = ((ui.size.0 - 80.).min(680.), (ui.size.1 - 180.).min(if list { 420. } else { 190. }));
        let hit = ui.dialog(owner, title, width, height, &buttons, |ui, r| {
            let mut y = r.y;
            if !known.is_empty() {
                let mut names = vec![tr("Copy an existing variable…", "Copiar una variable existente…")];
                names.extend(known.iter().map(|v| v.0.as_str()));
                let label = tr("Existing variables", "Variables existentes");
                if let Some(n) = named(ui, label, |ui| ui.dropdown(id_of(owner, "known"), rect(r.x, y, r.w, ROW), &names, Some(0), true))
                    && n > 0
                {
                    (d.name, d.value) = known[n - 1].clone();
                    ui.reset_text(id_of(owner, "name"));
                    ui.wake_at(ui.now);
                }
                y += ROW + 8.;
            }
            for (n, (label, value)) in [(tr("Name", "Nombre"), &mut d.name), (tr("Value", "Valor"), &mut d.value)].into_iter().enumerate() {
                if n == 1 && list {
                    break;
                }
                ui.say(label, CAPTION, r.x, y + 8., r.w, ui.th.ink2);
                let id = id_of(owner, if n == 0 { "name" } else { "value" });
                let typed = named(ui, label, |ui| ui.text_box(id, rect(r.x, y + 18., r.w, ROW), value, BoxOpts { mono: n == 1, ..Default::default() }));
                if let Typed::Changed(s) | Typed::Done(s) = typed
                    && *value != s
                {
                    *value = s;
                    ui.wake_at(ui.now);
                }
                y += 58.;
            }
            if list {
                list_editor(ui, owner, &mut d, rect(r.x, y, r.w, r.bottom() - y));
            }
        });
        if hit.is_none() && ui.is_open(owner) {
            return self.draft = Some(d);
        }
        if ui.is_open(owner) {
            ui.close_popup();
        }
        ui.reset_text(id_of(owner, "name"));
        ui.reset_text(id_of(owner, "value"));
        if hit == Some(0) {
            self.write(d.set, d.original.as_deref(), Var::new(&d.name, &d.value));
        }
    }

    fn profile_dialog(&mut self, ui: &mut Ui) {
        let Some((at, mut name, mut apply)) = self.profile.take() else { return };
        let owner = id_of(2, "profile");
        let title = if at.is_some() { tr("Edit profile", "Editar perfil") } else { tr("New profile", "Nuevo perfil") };
        let buttons = [(tr("Save", "Guardar"), Kind::Accent, env::valid_name(&name, true)), (tr("Cancel", "Cancelar"), Kind::Standard, true)];
        let hit = ui.dialog(owner, title, 420., 100., &buttons, |ui, r| {
            let label = tr("Profile name", "Nombre del perfil");
            ui.say(label, CAPTION, r.x, r.y + 8., r.w, ui.th.ink2);
            let typed = named(ui, label, |ui| ui.text_box(id_of(owner, "name"), rect(r.x, r.y + 18., r.w, ROW), &name, BoxOpts::default()));
            if let Typed::Changed(s) | Typed::Done(s) = typed
                && name != s
            {
                name = s;
                ui.wake_at(ui.now);
            }
            ui.say(tr("Applied", "Aplicado"), BODY, r.x, r.y + 76., r.w - 60., ui.th.ink);
            if named(ui, tr("Applied", "Aplicado"), |ui| ui.toggle(id_of(owner, "applied"), r.right(), r.y + 76., apply, true)) {
                apply = !apply;
            }
        });
        if hit.is_none() && ui.is_open(owner) {
            return self.profile = Some((at, name, apply));
        }
        if ui.is_open(owner) {
            ui.close_popup();
        }
        ui.reset_text(id_of(owner, "name"));
        if hit != Some(0) {
            return;
        }
        let i = match at {
            Some(i) => {
                // The backups carry the old name, so it is applied again under the new one.
                if self.profiles[i].enabled {
                    let r = self.turn_off();
                    self.done(r);
                }
                self.profiles[i].name = name;
                i
            }
            None => {
                let id = unsafe { CoCreateGuid() }.map_or_else(|_| String::new(), |g| format!("{g:?}").to_lowercase());
                self.profiles.push(Profile { id, name, ..Default::default() });
                self.open.insert(Set::Profile(self.profiles.len() - 1));
                self.profiles.len() - 1
            }
        };
        if apply {
            self.turn_on(i);
        } else {
            self.save();
        }
    }
}

/// The entries of a PATH-like value, one per line.
fn list_editor(ui: &mut Ui, owner: Id, d: &mut Draft, r: Rect) {
    let mut items: Vec<String> = d.value.split(';').map(String::from).collect();
    let before = items.clone();
    let mut x = r.x;
    if tool(ui, id_of(owner, "more"), &mut x, r.y, tr("Add entry", "Añadir entrada"), '\u{E710}', true) {
        items.push(String::new());
    }
    if env::same(&d.name, "PATH") && tool(ui, id_of(owner, "dedupe"), &mut x, r.y, tr("Remove duplicates", "Quitar duplicados"), '\u{E8C8}', true) {
        let clean = env::without_duplicates(&d.value, expand);
        items = clean.split(';').map(String::from).collect();
    }
    let area = rect(r.x, r.y + ROW + 6., r.w, r.h - ROW - 6.);
    let mut reset = items != before;
    ui.scroll_area(id_of(owner, "entries"), area, |ui, top| {
        let count = items.len();
        let mut act = None;
        for (i, item) in items.iter_mut().enumerate() {
            let y = top + i as f32 * 36.;
            if y + 36. <= area.y || y >= area.bottom() {
                continue;
            }
            let id = id_of(owner, ("entry", i));
            let label = format!("{} {}", tr("Entry", "Entrada"), i + 1);
            let typed = named(ui, &label, |ui| ui.text_box(id, rect(area.x, y + 2., area.w - 3. * ROW - 14., ROW), item, BoxOpts { mono: true, ..Default::default() }));
            if let Typed::Changed(s) | Typed::Done(s) = typed
                && !reset
                && *item != s
            {
                *item = s;
                ui.wake_at(ui.now);
            }
            let x = area.right() - 3. * ROW - 10.;
            for (k, (name, glyph, enabled)) in [(tr("Move up", "Subir"), '\u{E70E}', i > 0), (tr("Move down", "Bajar"), '\u{E70D}', i + 1 < count), (tr("Remove", "Quitar"), '\u{E74D}', true)].into_iter().enumerate() {
                if small(ui, id_of(owner, ("entry", i, k)), (x + k as f32 * ROW, y + 2.), &format!("{name} {}", i + 1), glyph, Kind::Subtle, enabled) {
                    act = Some((i, k));
                }
            }
        }
        if let Some((i, k)) = act {
            match k {
                0 => items.swap(i, i - 1),
                1 => items.swap(i, i + 1),
                _ => _ = items.remove(i),
            }
            reset = true;
        }
        top + items.len() as f32 * 36.
    });
    if items != before {
        d.value = items.join(";");
        // The boxes keep what they are editing: after rows move, it belongs to another one.
        if reset {
            (0..before.len().max(items.len())).for_each(|i| ui.reset_text(id_of(owner, ("entry", i))));
        }
        ui.wake_at(ui.now);
    }
}

impl View for EnvWindow {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        let title = Editor::Environment.title();
        let title = if self.elevated { format!("{}: {title}", tr("Administrator", "Administrador")) } else { title.to_string() };
        caption(ui, '\u{E8FD}', &title);
        let mut y = window::CAPTION;
        let pages = [tr("Variables", "Variables"), tr("Applied variables", "Variables aplicadas")];
        let width = ui.segmented_width(&pages);
        if let Some(p) = ui.segmented(id_of(1, "pages"), 16. + width, y + ROW / 2., &pages, Some(self.page), true) {
            self.page = p;
        }
        let mut x = 16. + width + 12.;
        if tool(ui, id_of(1, "profile"), &mut x, y, tr("New profile", "Nuevo perfil"), '\u{E710}', true) {
            self.profile = Some((None, String::new(), false));
            ui.open(id_of(2, "profile"), false);
        }
        if !self.elevated && tool(ui, id_of(1, "elevate"), &mut x, y, tr("Run as administrator", "Ejecutar como administrador"), '\u{E7EF}', true) {
            ui.close |= start(Editor::Environment, &self.root, self.private, true, None);
        }
        y += ROW + 8.;
        if let Some(e) = self.error.clone() {
            y += ui.info(16., y, w - 32., Tone::Warn, &e) + 6.;
        }
        let area = rect(0., y, w, h - y - 8.);
        ui.scroll_area(id_of(1, ("list", self.page)), area, |ui, top| {
            if self.page == 0 { self.lists(ui, top, w - 32., area) } else { self.applied_list(ui, top, w - 32., area) }
        });
        self.variable_dialog(ui);
        self.profile_dialog(ui);
        if let Some(doomed) = self.doomed.take() {
            let text = match &doomed {
                Doomed::Profile(i) => format!("{}\n{}", tr("Delete this profile? If it is applied, its variables are removed.", "¿Eliminar este perfil? Si está aplicado, se quitan sus variables."), self.profiles[*i].name),
                Doomed::Variable(_, name) => format!("{}\n{name}", tr("Are you sure you want to delete this variable?", "¿Seguro que quieres eliminar esta variable?")),
            };
            match ask(ui, id_of(2, "delete"), tr("Delete", "Eliminar"), &text, tr("Yes", "Sí"), tr("No", "No")) {
                Some(true) => self.remove(doomed),
                Some(false) => {}
                None => self.doomed = Some(doomed),
            }
        }
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            Notice::Active(true) if !ui.any_popup() => self.load(),
            _ => {}
        }
    }
}

pub(super) fn run(root: PathBuf, private: bool, icon: HICON) -> Result<()> {
    let view = EnvWindow::new(Box::new(Registry), root, private, sys::elevated());
    show(Editor::Environment, private, (900., 700.), (600., 440.), icon, None, Box::new(view))
}
