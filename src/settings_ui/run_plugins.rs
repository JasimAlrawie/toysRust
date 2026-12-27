//! PowerToys Run's list of plugins, under the options of its page.
use super::{cards::{Card, Col}, *};
use crate::run::{Config, KEY, OptKind, PLUGINS, Spec, complete, default_option, text};

const KEYWORD: f32 = 240.;

impl Settings {
    pub(super) fn run_plugins(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let enabled = self.data.enabled(i);
        let cfg = Config::read(&self.data.docs[i]);
        cards::group(ui, c, res("Run_PluginUse.Header"));
        for (n, (spec, p)) in PLUGINS.iter().zip(&cfg.plugins).enumerate() {
            ui.scope(("run-plugin", n), |ui| {
                let desc = if p.keyword.is_empty() && !p.global { res("Run_NotAccessibleWarning.Title") } else { text(spec.about) };
                let open = self.run_open & (1 << n) != 0;
                let control = cards::switch_width(ui);
                let what = Card { desc, control, enabled, ..Card::new(text(spec.name)) };
                let (at, now) = cards::expander(ui, ui.id("expander"), c, what, open);
                self.run_open = self.run_open & !(1 << n) | u32::from(now) << n;
                if cards::switch(ui, ui.id("on"), at, p.on, enabled) {
                    self.plugin(spec, |e| e["Disabled"] = json!(p.on));
                }
                ui.label = Default::default();
                if !now {
                    return;
                }
                let enabled = enabled && p.on;
                let title = res("PowerLauncher_ActionKeyword.Header");
                let at = cards::card(ui, c, &Card { control: KEYWORD, enabled, ..Card::new(title) });
                if let Typed::Changed(word) | Typed::Done(word) = ui.text_box(ui.id("keyword"), at, &p.keyword, BoxOpts { mono: true, enabled, ..Default::default() })
                    && word != p.keyword
                {
                    self.plugin(spec, |e| e["ActionKeyword"] = json!(word.trim()));
                }
                let control = cards::switch_width(ui);
                let what = Card { desc: res("PowerLauncher_IncludeInGlobalResultDescription.Text"), control, enabled, ..Card::new(res("PowerLauncher_IncludeInGlobalResultTitle.Text")) };
                let at = cards::card(ui, c, &what);
                if cards::switch(ui, ui.id("global"), at, p.global, enabled) {
                    self.plugin(spec, |e| e["IsGlobal"] = json!(!p.global));
                }
                let what = Card { desc: res("PowerLauncher_PluginWeightBoost.Description"), control: KEYWORD, enabled, ..Card::new(res("PowerLauncher_PluginWeightBoost.Header")) };
                let at = cards::card(ui, c, &what);
                if let Some(v) = ui.number(ui.id("boost"), at, p.boost as f64, Span { min: -10000., max: 10000., step: 10. }, enabled) {
                    self.plugin(spec, |e| e["WeightBoost"] = json!(v.round() as i64));
                }
                for o in spec.options {
                    ui.scope(o.key, |ui| {
                        let label = text(o.label);
                        match o.kind {
                            OptKind::Switch(_) => {
                                let on = p.flag(spec, o.key);
                                let control = cards::switch_width(ui);
                                let at = cards::card(ui, c, &Card { control, enabled, ..Card::new(label) });
                                if cards::switch(ui, ui.id("option"), at, on, enabled) {
                                    self.plugin_option(spec, o.key, "Value", json!(!on));
                                }
                            }
                            OptKind::Choice(_, items) => {
                                let names: Vec<&str> = items.iter().map(|x| text(x.1)).collect();
                                let value = p.choice(spec, o.key);
                                let control = ui.dropdown_width(&names).max(KEYWORD);
                                let at = cards::card(ui, c, &Card { control, enabled, ..Card::new(label) });
                                if let Some(k) = ui.dropdown(ui.id("option"), at, &names, items.iter().position(|x| x.0 == value), enabled) {
                                    self.plugin_option(spec, o.key, "ComboBoxValue", json!(items[k].0));
                                }
                            }
                        }
                    });
                }
                cards::close(c);
            });
        }
        ui.label = Default::default();
    }

    /// Changes a plugin's entry in the file, adding what PowerToys would have written.
    fn plugin(&mut self, spec: &Spec, change: impl FnOnce(&mut Value)) {
        let path = self.data.store.module_path(KEY);
        let r = Store::update(&path, |doc| {
            complete(doc);
            if let Some(e) = doc["plugins"].as_array_mut().and_then(|a| a.iter_mut().find(|e| e["Id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(spec.guid)))) {
                change(e);
            }
        });
        self.data.done(r);
    }

    fn plugin_option(&mut self, spec: &Spec, key: &str, field: &str, v: Value) {
        self.plugin(spec, |e| {
            if !e["AdditionalOptions"].is_array() {
                e["AdditionalOptions"] = json!([]);
            }
            let Some(all) = e["AdditionalOptions"].as_array_mut() else { return };
            if !all.iter().any(|o| o["Key"] == key) {
                all.extend(spec.options.iter().filter(|o| o.key == key).map(default_option));
            }
            if let Some(o) = all.iter_mut().find(|o| o["Key"] == key) {
                o[field] = v;
            }
        });
    }
}
