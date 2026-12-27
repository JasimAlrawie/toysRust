//! The controls of `MouseWithoutBordersPage.xaml`: the key, connecting, the layout and the options.
use super::{cards::{Card, Col}, pages::{self, Shape}, *};
use crate::mwb::{self, engine::ENCRYPTED, machines::{MAX_MACHINE, same}, options::{DEFAULT_KEYS, Options}, wire};
use crate::ui::widgets::Kind as Button;

const KEY: &str = crate::modules::mouse_without_borders::KEY;
const RECONNECT: &str = "PowerToysMWB-ReconnectEvent-b8d7c6a5-f4e3-2b1c-0a9d-8e7f6a5b4c3d";

#[derive(Default)]
pub struct Form {
    device: String,
    key: String,
    shown: bool,
    /// Text being typed in a box that saves when left: (property or place in the matrix, text).
    editing: Option<(&'static str, String)>,
    status: Value,
    read_at: f64,
    top: f32,
}

const SLOTS: [&str; MAX_MACHINE] = ["machine1", "machine2", "machine3", "machine4"];

impl Settings {
    fn mwb_save(&mut self, key: &str, v: Value) {
        if let Some(page) = pages::of(KEY) {
            debug_assert!(matches!(page.shape, Shape::Except(_)));
            self.data.save(page, key, v);
        }
    }

    /// Writes several properties at once, so the resident process never sees half of a pairing.
    fn mwb_pair(&mut self, key: String, matrix: [String; MAX_MACHINE], easy_mouse: Option<i32>) {
        let pool: Vec<String> = matrix.iter().map(|m| if m.is_empty() { ":".into() } else { format!("{m}:") }).collect();
        let r = Store::update(&self.data.store.module_path(KEY), |d| {
            d["name"] = json!(KEY);
            if d["version"].is_null() {
                d["version"] = json!("1.1");
            }
            let p = &mut d["properties"];
            p["SecurityKey"] = json!({ "value": key });
            p["MachineMatrixString"] = json!(matrix);
            p["MachinePool"] = json!({ "value": pool.join(",") });
            if let Some(v) = easy_mouse {
                p["EasyMouse"] = json!({ "value": v });
            }
        });
        self.data.done(r);
    }

    /// A card with a switch.
    fn mwb_switch(&mut self, ui: &mut Ui, c: &mut Col, i: usize, key: &'static str, (title, desc): (&str, &str), (value, enabled): (bool, bool)) {
        self.reveal(ui, c, self.mwb.top, i, key);
        let control = cards::switch_width(ui);
        let at = cards::card(ui, c, &Card { desc, enabled, control, ..Card::new(title) });
        if cards::switch(ui, ui.id(key), at, value, enabled) {
            self.mwb_save(key, json!(!value));
        }
    }

    /// A box that saves what was typed when it is left.
    fn mwb_box(&mut self, ui: &mut Ui, id: Id, at: Rect, tag: &'static str, saved: &str, opts: BoxOpts) -> Option<String> {
        let value = match &self.mwb.editing {
            Some((t, text)) if *t == tag => text.clone(),
            _ => saved.to_string(),
        };
        match ui.text_box(id, at, &value, opts) {
            Typed::No => None,
            Typed::Changed(s) => {
                self.mwb.editing = Some((tag, s));
                None
            }
            Typed::Done(s) => {
                self.mwb.editing = None;
                (s != saved).then_some(s)
            }
        }
    }

    pub(super) fn mouse_without_borders(&mut self, ui: &mut Ui, c: &mut Col, top: f32, i: usize) {
        self.mwb.top = top;
        let enabled = self.data.enabled(i);
        let doc = self.data.docs[i].clone();
        let o = Options::read(&Props(&doc));
        let me = crate::modules::mouse_without_borders::machine_name();
        if ui.now >= self.mwb.read_at {
            self.mwb.status = Store::read(&mwb::status_path(self.data.private)).unwrap_or(Value::Null);
            self.mwb.read_at = ui.now + 1000.;
        }
        ui.wake_at(self.mwb.read_at);
        self.mwb_pairing(ui, c, i, &o, &me, enabled);
        self.mwb_layout(ui, c, i, &o, &me, enabled);
        self.mwb_options(ui, c, i, &o, &doc, enabled);
        ui.label = Default::default();
    }

    fn mwb_pairing(&mut self, ui: &mut Ui, c: &mut Col, i: usize, o: &Options, me: &str, enabled: bool) {
        cards::group(ui, c, res("MouseWithoutBorders_KeySettings.Header"));
        self.reveal(ui, c, self.mwb.top, i, "SecurityKey");
        // PowerToys' service mode keeps the key for itself.
        let encrypted = o.key.starts_with(ENCRYPTED);
        if encrypted {
            c.y += ui.info(c.x, c.y, c.w, Tone::Bad, res("MouseWithoutBorders_PairingSetupRequired.Title")) + 8.;
        }
        let new_key = res("MouseWithoutBorders_NewKey.Content");
        let shown = if encrypted || o.key.is_empty() { String::new() } else if self.mwb.shown { o.key.clone() } else { "\u{2022}".repeat(o.key.chars().count()) };
        let widths = [ui.button_width(tr("Show", "Mostrar"), None).max(ui.button_width(tr("Hide", "Ocultar"), None)), ui.button_width(tr("Copy", "Copiar"), None), ui.button_width(new_key, None)];
        let card = Card { desc: res("MouseWithoutBorders_SecurityKey.Description"), enabled, control: 190. + widths.iter().sum::<f32>() + 18., ..Card::new(res("MouseWithoutBorders_SecurityKey.Header")) };
        let at = cards::card(ui, c, &card);
        let buttons = widths.iter().sum::<f32>() + 18.;
        ui.say(&shown, BODY, at.x, at.cy(), (at.w - buttons).max(0.), ui.th.ink2);
        let mut x = at.right() - buttons + 6.;
        let mut button = |ui: &mut Ui, label: &str, w: f32, on: bool| {
            let r = rect(x, at.y, w, at.h);
            x += w + 6.;
            ui.button(ui.id(label), r, label, None, Button::Standard, on)
        };
        let usable = !shown.is_empty();
        if button(ui, if self.mwb.shown { tr("Hide", "Ocultar") } else { tr("Show", "Mostrar") }, widths[0], usable) {
            self.mwb.shown = !self.mwb.shown;
        }
        if button(ui, tr("Copy", "Copiar"), widths[1], usable) {
            sys::set_clipboard(&o.key);
        }
        if button(ui, new_key, widths[2], enabled) {
            let mut matrix: [String; MAX_MACHINE] = Default::default();
            matrix[0] = me.to_string();
            self.mwb_pair(wire::random_key(), matrix, Some(1));
        }

        let copy = res("MouseWithoutBorders_CopyMachineName.Text");
        let width = ui.button_width(copy, None);
        let at = cards::card(ui, c, &Card { desc: me, enabled, control: width, ..Card::new(res("MouseWithoutBorders_ThisMachineNameLabel.Header")) });
        if ui.button(ui.id("copy name"), at, copy, None, Button::Standard, enabled) {
            sys::set_clipboard(me);
        }

        // Connecting to a machine that has the key already.
        let connect = res("MouseWithoutBorders_Connect.Content");
        let button = ui.button_width(connect, None);
        let at = cards::card(ui, c, &Card { enabled, control: 420. + button, ..Card::new(connect) });
        let field = ((at.w - button - 12.) / 2.).max(60.);
        for (n, (text, hint)) in [(&mut self.mwb.device, res("MWB_PCNameLabel.PlaceholderText")), (&mut self.mwb.key, res("MWB_SecurityKeyLabel.PlaceholderText"))].into_iter().enumerate() {
            ui.label = (hint.to_string(), connect.to_string());
            let r = rect(at.x + n as f32 * (field + 6.), at.y, field, at.h);
            if let Typed::Changed(s) | Typed::Done(s) = ui.text_box(ui.id(hint), r, text, BoxOpts { placeholder: hint, enabled, ..Default::default() }) {
                *text = s;
            }
        }
        let (device, key) = (self.mwb.device.trim().to_uppercase(), self.mwb.key.trim().to_string());
        let ready = enabled && !device.is_empty() && !same(&device, me) && wire::key_is_valid(&key) && !key.starts_with(ENCRYPTED);
        if ui.button(ui.id("connect"), rect(at.right() - button, at.y, button, at.h), connect, None, Button::Accent, ready) {
            let matrix = [device, me.to_string(), String::new(), String::new()];
            self.mwb_pair(key, matrix, None);
            (self.mwb.device, self.mwb.key) = Default::default();
        }
    }

    fn mwb_layout(&mut self, ui: &mut Ui, c: &mut Col, i: usize, o: &Options, me: &str, enabled: bool) {
        cards::group(ui, c, res("MouseWithoutBorders_DeviceLayoutSettings.Header"));
        self.reveal(ui, c, self.mwb.top, i, "MachineMatrixString");
        c.y += ui.paragraph(tr("Type the device names; the arrows rearrange their order.", "Escribe los nombres de los equipos; las flechas cambian su orden."), CAPTION, c.x + 1., c.y, c.w, ui.th.ink2) + 8.;
        let columns = if o.one_row && c.w >= 560. { MAX_MACHINE } else { 2 };
        let (w, h) = ((c.w - (columns - 1) as f32 * 8.) / columns as f32, 112.);
        let mut matrix = o.matrix.clone();
        let mut changed = false;
        for slot in 0..MAX_MACHINE {
            let r = rect(c.x + (slot % columns) as f32 * (w + 8.), c.y + (slot / columns) as f32 * (h + 8.), w, h);
            ui.card(r);
            let name = o.matrix[slot].as_str();
            let status = if name.is_empty() {
                ""
            } else if same(name, me) {
                tr("This device", "Este equipo")
            } else {
                let found = self.mwb.status.as_object().and_then(|s| s.iter().find(|s| same(s.0, name)));
                match found.and_then(|s| s.1.as_str()) {
                    Some("Connected") => tr("Connected", "Conectado"),
                    Some("Resolving" | "Connecting") => tr("Connecting...", "Conectando..."),
                    Some("InvalidKey") => tr("Invalid security key", "Clave de seguridad no válida"),
                    Some("Timeout") => tr("Not found", "No encontrado"),
                    Some(_) => tr("Error", "Error"),
                    None => tr("Not connected", "Sin conexión"),
                }
            };
            let title = format!("{} {}", res("MWB_PCNameLabel.PlaceholderText"), slot + 1);
            ui.say(&title, CAPTION, r.x + PAD, r.y + 16., r.w - 2. * PAD, ui.th.ink2);
            ui.label = (title.clone(), status.to_string());
            let at = rect(r.x + 8., r.y + 28., r.w - 16., ROW);
            if let Some(new) = self.mwb_box(ui, ui.id(SLOTS[slot]), at, SLOTS[slot], name, BoxOpts { placeholder: &title, enabled, ..Default::default() }) {
                // One place per machine.
                let new = new.trim().to_uppercase();
                matrix.iter_mut().filter(|m| same(m, &new)).for_each(String::clear);
                matrix[slot] = new;
                changed = true;
            }
            ui.say(status, CAPTION, r.x + PAD, r.y + 74., r.w - 2. * PAD, ui.th.ink2);
            for (n, (glyph, label, to)) in [('\u{E76B}', tr("Move left", "Mover a la izquierda"), slot.checked_sub(1)), ('\u{E76C}', tr("Move right", "Mover a la derecha"), Some(slot + 1).filter(|&s| s < MAX_MACHINE))].into_iter().enumerate() {
                let b = rect(r.right() - 68. + n as f32 * 32., r.bottom() - 32., 28., 26.);
                ui.label = (label.to_string(), title.clone());
                let icon = glyph.to_string();
                if ui.button(ui.id((SLOTS[slot], label)), b, "", icon.chars().next(), Button::Subtle, enabled && !name.is_empty() && to.is_some())
                    && let Some(to) = to
                {
                    matrix.swap(slot, to);
                    changed = true;
                }
            }
        }
        c.y += MAX_MACHINE.div_ceil(columns) as f32 * (h + 8.);
        if changed {
            self.mwb_save("MachineMatrixString", json!(matrix));
        }
        let label = res("MouseWithoutBorders_ReconnectButton.Text");
        let width = ui.button_width(label, None);
        let at = cards::card(ui, c, &Card { desc: res("MouseWithoutBorders_ReconnectTooltip.Text"), enabled, control: width, ..Card::new(label) });
        if ui.button(ui.id("reconnect"), at, label, None, Button::Standard, enabled) {
            super::home::signal(RECONNECT, self.data.private);
        }
        self.mwb_switch(ui, c, i, "MatrixOneRow", (res("MouseWithoutBorders_MatrixOneRow.Header"), res("MouseWithoutBorders_MatrixOneRow.Description")), (o.one_row, enabled));
    }

    fn mwb_options(&mut self, ui: &mut Ui, c: &mut Col, i: usize, o: &Options, doc: &Value, enabled: bool) {
        cards::group(ui, c, res("MouseWithoutBorders_Settings.Header"));
        self.mwb_switch(ui, c, i, "WrapMouse", (res("MouseWithoutBorders_WrapMouse.Content"), ""), (o.wrap, enabled));
        self.mwb_switch(ui, c, i, "MoveMouseRelatively", (res("MouseWithoutBorders_MoveMouseRelatively.Header"), res("MouseWithoutBorders_MoveMouseRelatively.Description")), (o.relative, enabled));
        self.mwb_switch(ui, c, i, "BlockMouseAtScreenCorners", (res("MouseWithoutBorders_BlockMouseAtScreenCorners.Content"), ""), (o.block_corners, enabled));
        self.mwb_switch(ui, c, i, "HideMouseAtScreenEdge", (res("MouseWithoutBorders_HideMouseAtScreenEdge.Header"), res("MouseWithoutBorders_HideMouseAtScreenEdge.Description")), (o.hide_mouse, enabled));
        self.mwb_switch(ui, c, i, "ShareClipboard", (res("MouseWithoutBorders_ShareClipboard.Header"), res("MouseWithoutBorders_ShareClipboard.Description")), (o.share_clipboard, enabled));
        self.mwb_switch(ui, c, i, "TransferFile", (res("MouseWithoutBorders_TransferFile.Content"), ""), (o.transfer_file, enabled && o.share_clipboard));
        self.mwb_switch(ui, c, i, "SameSubnetOnly", (res("MouseWithoutBorders_SameSubnetOnly.Header"), res("MouseWithoutBorders_SameSubnetOnly.Description")), (o.same_subnet, enabled));
        self.mwb_switch(ui, c, i, "BlockScreenSaverOnOtherMachines", (res("MouseWithoutBorders_BlockScreenSaverOnOtherMachines.Header"), res("MouseWithoutBorders_BlockScreenSaverOnOtherMachines.Description")), (o.block_screensaver, enabled));
        self.mwb_switch(ui, c, i, "ShowClipboardAndNetworkStatusMessages", (res("MouseWithoutBorders_ShowClipboardAndNetworkStatusMessages.Header"), res("MouseWithoutBorders_ShowClipboardAndNetworkStatusMessages.Description")), (o.status_messages, enabled));

        cards::group(ui, c, res("MouseWithoutBorders_EasyMouseSettings_Group.Header"));
        let modes = [res("MouseWithoutBorders_EasyMouseOption_Disabled.Content"), res("MouseWithoutBorders_EasyMouseOption_Enabled.Content"), res("MouseWithoutBorders_EasyMouseOption_Ctrl.Content"), res("MouseWithoutBorders_EasyMouseOption_Shift.Content")];
        self.reveal(ui, c, self.mwb.top, i, "EasyMouse");
        let width = ui.dropdown_width(&modes).max(160.);
        let at = cards::card(ui, c, &Card { desc: res("MouseWithoutBorders_EasyMouseOption.Description"), enabled, control: width, ..Card::new(res("MouseWithoutBorders_EasyMouseOption.Header")) });
        if let Some(n) = ui.dropdown(ui.id("EasyMouse"), at, &modes, Some(o.easy_mouse as usize), enabled) {
            self.mwb_save("EasyMouse", json!(n));
        }
        let easy = enabled && o.easy_mouse != 0;
        self.mwb_switch(ui, c, i, "DisableEasyMouseWhenForegroundWindowIsFullscreen", (res("MouseWithoutBorders_DisableEasyMouseWhenForegroundWindowIsFullscreen.Header"), res("MouseWithoutBorders_DisableEasyMouseWhenForegroundWindowIsFullscreen.Description")), (o.disable_in_fullscreen, easy));
        if o.disable_in_fullscreen {
            let title = res("MouseWithoutBorders_DisableEasyMouseWhenForegroundWindowIsFullscreen_Expander.Header");
            let desc = res("MouseWithoutBorders_DisableEasyMouseWhenForegroundWindowIsFullscreen_Expander.Description");
            let saved = o.fullscreen_excluded.join("\n");
            let placeholder = res("MouseWithoutBorders_DisableEasyMouseWhenForegroundWindowIsFullscreen_TextBoxControl.PlaceholderText").replace("\r\n", "\n");
            if let Some(text) = self.mwb_lines(ui, c, ("apps", title, desc), &saved, &placeholder, easy) {
                let apps: Vec<&str> = text.split(['\n', '\r']).map(str::trim).filter(|a| !a.is_empty()).collect();
                self.mwb_save("EasyMouseFullscreenSwitchBlockExcludedApps", json!(apps));
            }
        }

        cards::group(ui, c, res("MouseWithoutBorders_KeyboardShortcuts_Group.Header"));
        let keys = [
            ("ToggleEasyMouseShortcut", res("MouseWithoutBorders_ToggleEasyMouseShortcut.Header"), res("MouseWithoutBorders_ToggleEasyMouseShortcut.Description"), o.toggle_easy_mouse, DEFAULT_KEYS[0]),
            ("LockMachineShortcut", res("MouseWithoutBorders_LockMachinesShortcut.Header"), res("MouseWithoutBorders_LockMachinesShortcut.Description"), o.lock_machines, DEFAULT_KEYS[1]),
            ("Switch2AllPCShortcut", res("MouseWithoutBorders_Switch2AllPcShortcut.Header"), "", o.switch_all, DEFAULT_KEYS[3]),
            ("ReconnectShortcut", res("MouseWithoutBorders_ReconnectShortcut.Header"), "", o.reconnect, DEFAULT_KEYS[2]),
        ];
        for (key, title, desc, value, default) in keys {
            self.reveal(ui, c, self.mwb.top, i, key);
            let width = ui.hotkey_width(value).max(150.);
            let at = cards::card(ui, c, &Card { desc, enabled, control: width, ..Card::new(title) });
            let data = &self.data;
            if let Some(h) = ui.hotkey(ui.id(key), at, value, default, enabled, &|h| data.clash(h, i, key)) {
                self.mwb_save(key, model::hotkey(h));
            }
        }
        let sets = [res("MouseWithoutBorders_SwitchBetweenMachineShortcut_F1.Content"), res("MouseWithoutBorders_SwitchBetweenMachineShortcut_1.Content"), tr("Disabled", "Desactivado")];
        const FIRST: [u32; 3] = [0x70, b'1' as u32, 0];
        let width = ui.dropdown_width(&sets).max(160.);
        let at = cards::card(ui, c, &Card { desc: res("MouseWithoutBorders_SwitchBetweenMachineShortcut.Description"), enabled, control: width, ..Card::new(res("MouseWithoutBorders_SwitchBetweenMachineShortcut.Header")) });
        if let Some(n) = ui.dropdown(ui.id("HotKeySwitchMachine"), at, &sets, FIRST.iter().position(|&k| k == o.switch_key), enabled) {
            self.mwb_save("HotKeySwitchMachine", json!(FIRST[n]));
        }

        cards::group(ui, c, res("MouseWithoutBorders_AdvancedSettings_Group.Header"));
        self.reveal(ui, c, self.mwb.top, i, "Name2IP");
        let title = res("MouseWithoutBorders_IPAddressMapping.Header");
        let desc = res("MouseWithoutBorders_IPAddressMapping.Description");
        let saved = doc["properties"]["Name2IP"]["value"].as_str().unwrap_or("").replace("\r\n", "\n").replace('\r', "\n");
        if let Some(text) = self.mwb_lines(ui, c, ("Name2IP", title, desc), &saved, res("MouseWithoutBorders_IPAddressMapping_TextBoxControl.PlaceholderText"), enabled) {
            self.mwb_save("Name2IP", json!(text.replace('\n', "\r\n")));
        }
    }

    /// A card with a box of several lines.
    fn mwb_lines(&mut self, ui: &mut Ui, c: &mut Col, (tag, title, desc): (&'static str, &str, &str), saved: &str, placeholder: &str, enabled: bool) -> Option<String> {
        let head = 40. + ui.paragraph_height(desc, CAPTION, c.w - 32.);
        let r = rect(c.x, c.y, c.w, head + 108.);
        ui.card(r);
        ui.say(title, BODY, r.x + PAD, r.y + 22., c.w - 32., if enabled { ui.th.ink } else { ui.th.ink3 });
        ui.paragraph(desc, CAPTION, r.x + PAD, r.y + 36., c.w - 32., ui.th.ink2);
        ui.label = (title.to_string(), desc.to_string());
        let at = rect(r.x + PAD, r.y + head + 4., c.w - 2. * PAD, 92.);
        let typed = self.mwb_box(ui, ui.id(tag), at, tag, saved, BoxOpts { lines: true, placeholder, enabled, ..Default::default() });
        c.y += r.h + 2.;
        typed
    }
}
