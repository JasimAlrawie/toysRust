//! Quick Accent's character reference guide (`PowerAccentReferenceGuideWindow` of PowerToys): every
//! character set, the chosen ones first, with a search and a click to copy.
use super::{pages::{LANGUAGES, Text}, *};
use crate::modules::quick_accent::{KEY, name_of, picker};
use crate::lang::res;
use windows::Win32::{Globalization::u_charType, UI::Input::KeyboardAndMouse::VK_F};

/// Sets that are not the alphabet of a language.
pub const SPECIAL: [&str; 6] = ["CUR", "GRC", "IPA", "PIE", "ROM", "SPECIAL"];
const CHARACTER: Style = Style { size: 18., wrap: Wrap::No, ..BODY };
/// Height of a character and space around it.
const CELL: (f32, f32) = (30., 4.);
const LABEL: f32 = 96.;
/// How long the tick of a copied character stays, in milliseconds.
const COPIED: f64 = 1500.;

struct Language {
    code: &'static str,
    name: &'static str,
    keys: Vec<(&'static str, Vec<&'static str>)>,
    /// Widths of its characters, measured when first needed.
    widths: Vec<Vec<f32>>,
}

/// Where each character of a card goes, from its top left corner, where each key's row starts and
/// the card's height.
struct Arrangement {
    places: Vec<Vec<(f32, f32)>>,
    rows: Vec<f32>,
    height: f32,
}

pub struct Guide {
    root: PathBuf,
    selected: String,
    languages: Vec<Language>,
    query: String,
    /// The character that was just copied, and when.
    copied: Option<(Id, f64)>,
}

/// A mark alone needs a letter to sit on.
fn shown(value: &str) -> String {
    // Unicode's non-spacing, enclosing and spacing marks.
    let mark = |c: char| (6..=8).contains(&unsafe { u_charType(c as i32) });
    if value.chars().all(mark) { format!("\u{25CC}{value}") } else { value.to_string() }
}

fn tooltip(value: &str) -> String {
    let names: Vec<_> = value.chars().map(name_of).filter(|n| !n.is_empty()).collect();
    if names.is_empty() { value.to_string() } else { names.join(" + ") }
}

fn matches(language: &Language, query: &str) -> bool {
    let query = query.to_lowercase();
    language.keys.iter().any(|k| k.1.iter().any(|c| c.to_lowercase().contains(&query)))
}

impl Guide {
    pub fn new(root: PathBuf) -> Self {
        let mut me = Self { root, selected: String::new(), languages: vec![], query: String::new(), copied: None };
        me.reload();
        me
    }

    fn reload(&mut self) {
        let doc = Store::read(&Store { root: self.root.clone() }.module_path(KEY)).unwrap_or_default();
        self.selected = Props(&doc).str("selected_lang").unwrap_or("ALL").to_string();
        let name = |o: &(&'static str, Text)| res(o.1.0);
        self.languages = LANGUAGES.iter().map(|o| Language { code: o.0, name: name(o), keys: picker::mappings(o.0), widths: vec![] }).collect();
        self.languages.sort_by_key(|l| l.name.to_lowercase());
    }

    /// The groups to show: (title, places in `languages`).
    fn groups(&self) -> Vec<(&'static str, Vec<usize>)> {
        let chosen: Vec<&str> = self.selected.split(',').map(str::trim).collect();
        let is_chosen = |code: &str| chosen.iter().any(|c| c.eq_ignore_ascii_case("ALL") || c.eq_ignore_ascii_case(code));
        let found = |n: &usize| self.query.is_empty() || matches(&self.languages[*n], &self.query);
        let all = || (0..self.languages.len()).filter(found);
        let special = |n: usize| SPECIAL.contains(&self.languages[n].code);
        [
            (res("QuickAccent_ReferenceGuide_SelectedSets"), all().filter(|n| is_chosen(self.languages[*n].code)).collect::<Vec<_>>()),
            (res("QuickAccent_Group_Language"), all().filter(|n| !is_chosen(self.languages[*n].code) && !special(*n)).collect()),
            (res("QuickAccent_Group_Special"), all().filter(|n| !is_chosen(self.languages[*n].code) && special(*n)).collect()),
        ]
        .into_iter()
        .filter(|g| !g.1.is_empty())
        .collect()
    }

    fn arrange(widths: &[Vec<f32>], w: f32) -> Arrangement {
        let room = (w - 32. - LABEL).max(40.);
        let mut y = 48.;
        let mut rows = vec![];
        let places = widths
            .iter()
            .map(|row| {
                rows.push(y);
                let mut x = 0.;
                let out = row
                    .iter()
                    .map(|cw| {
                        if x > 0. && x + cw > room {
                            (x, y) = (0., y + CELL.0);
                        }
                        let at = (16. + LABEL + x, y);
                        x += cw + CELL.1;
                        at
                    })
                    .collect();
                y += CELL.0 + CELL.1;
                out
            })
            .collect();
        Arrangement { places, rows, height: y + 12. }
    }

    fn card(&mut self, ui: &mut Ui, n: usize, r: Rect, Arrangement { places, rows, .. }: &Arrangement) {
        let language = &self.languages[n];
        ui.fill(r, 8., ui.th.card);
        ui.stroke(r, 8., ui.th.card_line, 1.);
        ui.label = Default::default();
        ui.heading(language.name, STRONG, r.x + 16., r.y + 21., r.w - 32.);
        ui.fill(rect(r.x, r.y + 42., r.w, 1.), 0., ui.th.line);
        for (k, (label, characters)) in language.keys.iter().enumerate() {
            ui.say(label, Style { weight: 600, size: 13., ..BODY }, r.x + 16., r.y + rows[k] + CELL.0 / 2., LABEL, ui.th.ink2);
            for (i, value) in characters.iter().enumerate() {
                let (x, y) = places[k][i];
                let cell = rect(r.x + x, r.y + y, language.widths[k][i], CELL.0);
                let id = ui.id((language.code, *label, i));
                let name = tooltip(value);
                ui.label = Default::default();
                let st = ui.node(id, cell, Role::Button, &name, true, 0);
                if st.hover {
                    ui.fill(cell, 4., ui.th.hover);
                }
                ui.ring(st, cell, 4.);
                ui.tip(id, &name);
                if self.copied.is_some_and(|c| c.0 == id) {
                    ui.icon('\u{E73E}', 14., cell.cx(), cell.cy(), ui.th.ink);
                } else {
                    let text = shown(value);
                    let tw = ui.measure(&text, CHARACTER);
                    ui.say(&text, CHARACTER, cell.cx() - tw / 2., cell.cy(), tw + 1., ui.th.ink);
                }
                if ui.clicked(id) {
                    ui.copy(value);
                    self.copied = Some((id, ui.now));
                }
            }
        }
    }
}

impl View for Guide {
    fn view(&mut self, ui: &mut Ui) {
        let (w, h) = ui.size;
        let cy = window::CAPTION / 2.;
        assets::icon(ui, "QuickAccent", 16., 24., cy);
        let search = res("QuickAccent_ReferenceGuide_Search.PlaceholderText");
        let box_id = ui.id("search");
        if ui.shortcut(VK_F, true) {
            ui.set_focus(box_id, true);
        }
        let bw = (w - 48. - 150.).min(480.);
        ui.label = (search.to_string(), String::new());
        let at = rect(((w - bw) / 2.).clamp(48., w - 150. - bw), cy - 16., bw, ROW);
        if let Typed::Changed(s) | Typed::Done(s) = ui.text_box(box_id, at, &self.query, BoxOpts { placeholder: search, ..Default::default() }) {
            self.query = s;
        }

        // The tick goes away by itself.
        if let Some((_, since)) = self.copied {
            if ui.now - since > COPIED {
                self.copied = None;
            } else {
                ui.wake_at(since + COPIED + 1.);
            }
        }
        let view = rect(0., window::CAPTION, w, h - window::CAPTION);
        let groups = self.groups();
        if groups.is_empty() {
            ui.label = Default::default();
            ui.paragraph(res("QuickAccent_ReferenceGuide_NoResults.Text"), BODY, 16., view.y + 16., w - 32., ui.th.ink);
        }
        ui.scroll_area(ui.id("languages"), view, |ui, top| {
            let cw = w - 32.;
            let mut y = top;
            for (title, list) in &groups {
                ui.label = Default::default();
                ui.heading(title, BODY, 16., y + 18., cw);
                y += 32.;
                for &n in list {
                    if self.languages[n].widths.is_empty() {
                        let widths = self.languages[n].keys.iter().map(|k| k.1.iter().map(|c| (ui.measure(&shown(c), CHARACTER) + 12.).max(32.)).collect()).collect();
                        self.languages[n].widths = widths;
                    }
                    let arranged = Self::arrange(&self.languages[n].widths, cw);
                    let height = arranged.height;
                    // Only what is near the view, one screen to spare so that Tab goes on.
                    if y + height > view.y - view.h && y < view.bottom() + view.h {
                        self.card(ui, n, rect(16., y, cw, height), &arranged);
                    }
                    y += height + 8.;
                }
            }
            y + 16.
        });
        if let Some((_, since)) = self.copied {
            // Read out by screen readers when it appears.
            let text = res("QuickAccent_ReferenceGuide_CharacterButton.CopiedMessage");
            ui.label = Default::default();
            ui.node(ui.id(("copied", since.to_bits())), rect(0., h - 1., w, 1.), Role::Alert, text, true, 0);
        }
        ui.caption_buttons();
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::Signal => self.reload(),
            Notice::SystemColors => ui.th = Theme::load(Mode::System),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_sets_come_first_and_the_search_keeps_those_with_the_character() {
        let root = std::env::temp_dir().join(format!("toysrust-guide-{}", std::process::id()));
        Store::write(&Store { root: root.clone() }.module_path(KEY), &serde_json::json!({"properties": {"selected_lang": {"value": "SP"}}})).unwrap();
        let mut guide = Guide::new(root.clone());
        let codes = |g: &Guide| g.groups().into_iter().map(|(k, l)| (k, l.into_iter().map(|n| g.languages[n].code).collect::<Vec<_>>())).collect::<Vec<_>>();
        let all = codes(&guide);
        assert_eq!(all[0], (res("QuickAccent_ReferenceGuide_SelectedSets"), vec!["SP"]));
        assert_eq!(all.iter().map(|g| g.1.len()).sum::<usize>(), LANGUAGES.len());
        assert!(all[2].1.contains(&"CUR") && all[1].1.contains(&"PI"));
        guide.query = "Ñ".into();
        assert!(codes(&guide)[0].1 == ["SP"] && !codes(&guide).iter().any(|g| g.1.contains(&"CUR")));
        guide.query = "nothing".into();
        assert!(codes(&guide).is_empty());
        assert_eq!(shown("\u{301}"), "\u{25CC}\u{301}");
        std::fs::remove_dir_all(root).unwrap();
    }
}
