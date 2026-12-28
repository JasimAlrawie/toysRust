//! PowerToys Run's list of plugins, under the options of its page (`PowerLauncherPage.xaml`).
use super::{cards::{Art, Card, Col}, *};
use crate::{run::{Config, KEY, OptKind, PLUGINS, Spec, complete, default_option, text, window::picture}, ui::widgets::Tone};

const WIDE: f32 = 240.;
/// In `opened`, the plugins are kept apart from the fields of the pages.
const PLUGIN: usize = usize::MAX;

impl Settings {
    pub(super) fn run_plugins(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let enabled = self.data.enabled(i);
        let cfg = Config::read(&self.data.docs[i]);
        cards::group(ui, c, res("PowerLauncher_Plugins.Header"));
        ui.label = Default::default();
        c.y += ui.info(c.x, c.y, c.w, Tone::Info, catalog::own(res("Run_ConflictingKeywordInfo.Title"))) + 2.;
        let r = cards::panel(ui, c, 36.);
        cards::web_link(ui, r.x + 48., r.cy(), res("Run_ConflictingKeywordInfo_Link.Content"), "https://aka.ms/PowerToysOverview_PowerToysRun#direct-activation-commands");
        let what = Card { art: Art::Glyph('\u{EA86}'), desc: catalog::own(res("Run_PluginUseDescription.Text")), enabled, ..Card::new(res("Run_PluginUse.Header")) };
        cards::card(ui, c, &what);
        let r = cards::panel(ui, c, 36.);
        cards::web_link(ui, r.x + 58., r.cy(), res("Run_PluginUseFindMorePlugins.Content"), "https://aka.ms/powerToysRunPlugins");
        if cfg.plugins.iter().all(|p| !p.on) {
            ui.label = Default::default();
            let text = format!("{}. {}", catalog::own(res("Run_AllPluginsDisabled.Title")), res("Run_AllPluginsDisabled.Message"));
            c.y += ui.info(c.x, c.y, c.w, Tone::Warn, &text) + 2.;
        }
        for (spec, p) in PLUGINS.iter().zip(&cfg.plugins) {
            ui.scope(("run-plugin", spec.guid), |ui| {
                let open = self.opened.get(&(PLUGIN, spec.guid)).copied().unwrap_or(false);
                let control = cards::switch_width(ui);
                // The empty glyph leaves the place for the plugin's picture.
                let what = Card { art: Art::Glyph(' '), desc: text(spec.about), control, enabled, ..Card::new(text(spec.name)) };
                let (at, now) = cards::expander(ui, ui.id("expander"), c, what, open);
                self.opened.insert((PLUGIN, spec.guid), now);
                if let Some(image) = picture(spec.icon, ui.th.dark) {
                    ui.image(rect(c.x + 18., at.cy() - 10., 20., 20.), &image);
                }
                ui.label = (text(spec.name).to_string(), String::new());
                if cards::switch(ui, ui.id("on"), at, p.on, enabled) {
                    self.plugin(spec, |e| e["Disabled"] = json!(p.on));
                }
                if !now {
                    return;
                }
                let enabled = enabled && p.on;
                let at = cards::card(ui, c, &Card { control: WIDE, enabled, ..Card::new(res("PowerLauncher_ActionKeyword.Header")) });
                if let Typed::Changed(word) | Typed::Done(word) = ui.text_box(ui.id("keyword"), at, &p.keyword, BoxOpts { mono: true, enabled, ..Default::default() })
                    && word != p.keyword
                {
                    self.plugin(spec, |e| e["ActionKeyword"] = json!(word.trim()));
                }
                if p.keyword.trim().is_empty() && !p.global {
                    ui.label = Default::default();
                    c.y += ui.info(c.x, c.y, c.w, Tone::Warn, res("Run_NotAccessibleWarning.Title")) - 1.;
                }
                if cards::check(ui, ui.id("global"), c, res("PowerLauncher_IncludeInGlobalResultTitle.Text"), res("PowerLauncher_IncludeInGlobalResultDescription.Text"), p.global, enabled) {
                    self.plugin(spec, |e| e["IsGlobal"] = json!(!p.global));
                }
                let weighs = enabled && p.global;
                let what = Card { desc: res("PowerLauncher_PluginWeightBoost.Description"), control: WIDE, enabled: weighs, ..Card::new(res("PowerLauncher_PluginWeightBoost.Header")) };
                let at = cards::card(ui, c, &what);
                if let Some(v) = ui.number(ui.id("boost"), at, p.boost as f64, Span { min: -20000., max: 20000., step: 10. }, weighs) {
                    self.plugin(spec, |e| e["WeightBoost"] = json!(v.round() as i64));
                }
                for o in spec.options {
                    ui.scope(o.key, |ui| {
                        let label = text(o.label);
                        match o.kind {
                            OptKind::Switch(_) => {
                                let on = p.flag(spec, o.key);
                                if cards::check(ui, ui.id("option"), c, label, text(o.desc), on, enabled) {
                                    self.plugin_option(spec, o.key, "Value", json!(!on));
                                }
                            }
                            OptKind::Lines => {
                                let value = p.lines(o.key).join("\n");
                                cards::card(ui, c, &Card { desc: text(o.desc), enabled, ..Card::new(label) });
                                let r = cards::panel(ui, c, 116.);
                                ui.label = (label.to_string(), String::new());
                                let at = rect(r.x + 58., r.y + 12., r.w - 58. - 16., 92.);
                                if let Typed::Changed(typed) | Typed::Done(typed) = ui.text_box(ui.id("option"), at, &value, BoxOpts { lines: true, enabled, ..Default::default() })
                                    && typed != value
                                {
                                    // PowerToys separates the lines with a carriage return.
                                    self.plugin_option(spec, o.key, "TextValue", json!(typed.replace("\r\n", "\n").replace('\n', "\r")));
                                }
                            }
                            OptKind::Choice(_, items) => {
                                let names: Vec<&str> = items.iter().map(|x| text(x.1)).collect();
                                let value = p.choice(spec, o.key);
                                let control = ui.dropdown_width(&names).max(WIDE);
                                let at = cards::card(ui, c, &Card { desc: text(o.desc), control, enabled, ..Card::new(label) });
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
