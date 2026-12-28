//! "Welcome to PowerToys" (`OobeWindow.xaml`, the pages of `OOBE/Views`) and "What's new"
//! (`ScoobeWindow.xaml`), each a window of its own. PowerToys reads the release notes from GitHub;
//! ours are `CHANGELOG.md`, packed in the program.
use super::{assets, cards::Art, catalog::own, panel, shell::{NavItem, nav_item}, *};
use crate::{lang::res, ui::widgets::Kind as Button};
use windows::Win32::Globalization::{DATE_LONGDATE, DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS};

/// A still of each of PowerToys' pictures and videos, downscaled.
macro_rules! heroes {
    ($($name:literal),* $(,)?) => { &[$(($name, include_bytes!(concat!("../../assets/oobe/", $name, ".jpg")) as &[u8])),*] };
}
const HEROES: &[(&str, &[u8])] = heroes!(
    "AdvancedPaste", "AlwaysOnTop", "Awake", "CmdNotFound", "CmdPal", "ColorPicker", "CropAndLock", "EnvironmentVariables", "FancyZones",
    "FileExplorer", "FileLocksmith", "GrabAndMove", "HostsFileEditor", "ImageResizer", "KBM", "LightSwitch", "MouseUtils",
    "MouseWithoutBorders", "NewPlus", "Peek", "PowerDisplay", "PowerRename", "QuickAccent", "RegistryPreview", "Run", "ScreenRuler",
    "ShortcutGuide", "TextExtractor", "WindowHopper", "Workspaces", "ZoomIt",
);

const MOUSE: &str = "Mouse";

/// The pages after "Getting started", in the order of `OobeWindow.xaml`: (module, picture).
/// Those of utilities we do not have are left out.
const PAGES: [[&str; 2]; 31] = [
    ["AdvancedPaste", "AdvancedPaste"], ["AlwaysOnTop", "AlwaysOnTop"], ["Awake", "Awake"], ["ColorPicker", "ColorPicker"], ["CmdPal", "CmdPal"],
    ["CmdNotFound", "CmdNotFound"], ["CropAndLock", "CropAndLock"], ["EnvironmentVariables", "EnvironmentVariables"], ["FancyZones", "FancyZones"],
    ["File Locksmith", "FileLocksmith"], ["File Explorer", "FileExplorer"], ["GrabAndMove", "GrabAndMove"], ["Hosts", "HostsFileEditor"],
    ["Image Resizer", "ImageResizer"], ["Keyboard Manager", "KBM"], ["LightSwitch", "LightSwitch"], [MOUSE, "MouseUtils"],
    ["MouseWithoutBorders", "MouseWithoutBorders"], ["NewPlus", "NewPlus"], ["Peek", "Peek"], ["PowerDisplay", "PowerDisplay"],
    ["PowerRename", "PowerRename"], ["PowerToys Run", "Run"], ["QuickAccent", "QuickAccent"], ["RegistryPreview", "RegistryPreview"],
    ["Measure Tool", "ScreenRuler"], ["Shortcut Guide", "ShortcutGuide"], ["TextExtractor", "TextExtractor"], ["AltWindowCycle", "WindowHopper"],
    ["Workspaces", "Workspaces"], ["ZoomIt", "ZoomIt"],
];

enum Block {
    Head(&'static str),
    /// A text of PowerToys, with its `**bold**`.
    Text(&'static str),
    /// The shortcut of a setting and what it does.
    Keys(&'static str, &'static str),
}

struct Guide {
    title: &'static str,
    about: &'static str,
    blocks: Vec<Block>,
    /// The text of the button that opens the utility.
    launch: Option<&'static str>,
}

fn guide(key: &str) -> Guide {
    use Block::{Head, Keys, Text};
    let how = || Head(res("Oobe_HowToUse.Text"));
    let start = || Head(res("Oobe_HowToLaunch.Text"));
    let tips = || Head(res("Oobe_TipsAndTricks.Text"));
    let g = |title, about, blocks| Guide { title, about, blocks, launch: None };
    let open = |title, about, blocks, launch| Guide { title, about, blocks, launch: Some(launch) };
    match key {
        "AdvancedPaste" => g(res("Oobe_AdvancedPaste.Title"), res("Oobe_AdvancedPaste.Description"), vec![how(),
            Keys("advanced-paste-ui-hotkey", res("Oobe_AdvancedPasteUI_HowToUse.Text")),
            Keys("paste-as-plain-hotkey", res("Oobe_AdvancedPastePlain_HowToUse.Text")),
            Keys("paste-as-markdown-hotkey", res("Oobe_AdvancedPasteMarkdown_HowToUse.Text")),
            Keys("paste-as-json-hotkey", res("Oobe_AdvancedPasteJson_HowToUse.Text"))]),
        "AlwaysOnTop" => g(res("Oobe_AlwaysOnTop.Title"), res("Oobe_AlwaysOnTop.Description"), vec![how(),
            Keys("hotkey", res("Oobe_AlwaysOnTop_HowToUse.Text")), tips(), Text(res("Oobe_AlwaysOnTop_TipsAndTricks.Text"))]),
        "Awake" => g(res("Oobe_Awake.Title"), res("Oobe_Awake.Description"), vec![how(), Text(res("Oobe_Awake_HowToUse.Text")),
            tips(), Text(res("Oobe_Awake_TipsAndTricks.Text"))]),
        "ColorPicker" => open(res("Oobe_ColorPicker.Title"), res("Oobe_ColorPicker.Description"), vec![how(),
            Keys("ActivationShortcut", res("Oobe_ColorPicker_HowToUse.Text")), tips(), Text(res("Oobe_ColorPicker_TipsAndTricks.Text"))],
            res("Launch_ColorPicker.Content")),
        "CmdPal" => g(res("Oobe_CmdPal.Title"), res("Oobe_CmdPal.Description"), vec![how(),
            Keys("Hotkey", res("Oobe_CmdPal_HowToUse.Text")), tips(), Text(res("Oobe_CmdPal_TipsAndTricks.Text"))]),
        "CmdNotFound" => g(res("Oobe_CmdNotFound.Title"), res("Oobe_CmdNotFound.Description"), vec![how(), Text(res("Oobe_CmdNotFound_HowToUse.Text"))]),
        "CropAndLock" => g(res("Oobe_CropAndLock.Title"), res("Oobe_CropAndLock.Description"), vec![how(),
            Keys("thumbnail-hotkey", res("Oobe_CropAndLock_HowToUse_Thumbnail.Text")),
            Keys("reparent-hotkey", res("Oobe_CropAndLock_HowToUse_Reparent.Text")),
            Keys("screenshot-hotkey", res("Oobe_CropAndLock_HowToUse_Screenshot.Text"))]),
        "EnvironmentVariables" => open(res("Oobe_EnvironmentVariables.Title"), res("Oobe_EnvironmentVariables.Description"), vec![],
            res("Launch_EnvironmentVariables.Content")),
        "FancyZones" => g(res("Oobe_FancyZones.Title"), res("Oobe_FancyZones.Description"), vec![how(), Text(res("Oobe_FancyZones_HowToUse.Text")),
            Keys("fancyzones_editor_hotkey", res("Oobe_FancyZones_HowToUse_Shortcut.Text")), tips(), Text(res("Oobe_FancyZones_TipsAndTricks.Text"))]),
        "File Locksmith" => g(res("Oobe_FileLocksmith.Title"), res("Oobe_FileLocksmith.Description"), vec![how(),
            Text(res("Oobe_FileLocksmith_HowToUse.Text")), tips(), Text(res("Oobe_FileLocksmith_TipsAndTricks.Text"))]),
        "File Explorer" => g(res("Oobe_FileExplorer.Title"), res("Oobe_FileExplorer.Description"), vec![
            Head(res("Oobe_HowToEnable.Text")), Text(res("Oobe_FileExplorer_HowToEnable.Text"))]),
        "GrabAndMove" => g(res("Oobe_GrabAndMove.Title"), res("Oobe_GrabAndMove.Description"), vec![how(),
            Text(res("Oobe_GrabAndMove_HowToUse.Text")), tips(), Text(res("Oobe_GrabAndMove_TipsAndTricks.Text"))]),
        "Hosts" => open(res("Oobe_Hosts.Title"), res("Oobe_Hosts.Description"), vec![], res("Launch_Hosts.Content")),
        "Image Resizer" => g(res("Oobe_ImageResizer.Title"), res("Oobe_ImageResizer.Description"), vec![start(),
            Text(res("Oobe_ImageResizer_HowToLaunch.Text")), tips(), Text(res("Oobe_ImageResizer_TipsAndTricks.Text"))]),
        "Keyboard Manager" => g(res("Oobe_KBM.Title"), res("Oobe_KBM.Description"), vec![Head(res("Oobe_HowToCreateMappings.Text")),
            Text(res("Oobe_KBM_HowToCreateMappings.Text")), tips(), Text(res("Oobe_KBM_TipsAndTricks.Text"))]),
        "LightSwitch" => g(res("Oobe_LightSwitch.Title"), res("Oobe_LightSwitch.Description"), vec![how(),
            Text(res("Oobe_LightSwitch_HowToUse.Text")), tips(), Text(res("Oobe_LightSwitch_TipsAndTricks.Text"))]),
        MOUSE => {
            let mut blocks = Vec::new();
            for (name, about) in [
                (res("Oobe_MouseUtils_CursorHide.Text"), res("Oobe_MouseUtils_CursorHide_Description.Text")),
                (res("Oobe_MouseUtils_CursorWrap.Text"), res("Oobe_MouseUtils_CursorWrap_Description.Text")),
                (res("Oobe_MouseUtils_FindMyMouse.Text"), res("Oobe_MouseUtils_FindMyMouse_Description.Text")),
                (res("Oobe_MouseUtils_MouseButtonLock.Text"), res("Oobe_MouseUtils_MouseButtonLock_Description.Text")),
                (res("Oobe_MouseUtils_MouseHighlighter.Text"), res("Oobe_MouseUtils_MouseHighlighter_Description.Text")),
                (res("Oobe_MouseUtils_MouseJump.Text"), res("Oobe_MouseUtils_MouseJump_Description.Text")),
                (res("Oobe_MouseUtils_MousePointerCrosshairs.Text"), res("Oobe_MouseUtils_MousePointerCrosshairs_Description.Text")),
            ] {
                blocks.extend([Head(name), Text(about)]);
            }
            g(res("Oobe_MouseUtils.Title"), res("Oobe_MouseUtils.Description"), blocks)
        }
        "MouseWithoutBorders" => g(res("Oobe_MouseWithoutBorders.Title"), res("Oobe_MouseWithoutBorders.Description"), vec![how(),
            Text(res("Oobe_MouseWithoutBorders_HowToUse.Text")), tips(), Text(res("Oobe_MouseWithoutBorders_TipsAndTricks.Text"))]),
        "NewPlus" => g(res("Oobe_NewPlus.Title"), res("Oobe_NewPlus.Description"), vec![how(), Text(res("Oobe_NewPlus_HowToUse.Text")),
            tips(), Text(res("Oobe_NewPlus_TipsAndTricks.Text"))]),
        "Peek" => g(res("Oobe_Peek.Title"), res("Oobe_Peek.Description"), vec![how(), Keys("ActivationShortcut", res("Oobe_Peek_HowToUse.Text"))]),
        "PowerDisplay" => open(res("Oobe_PowerDisplay.Title"), res("Oobe_PowerDisplay.Description"), vec![start(),
            Keys("activation_shortcut", res("Oobe_PowerDisplay_Activation.Text")), tips(), Text(res("Oobe_PowerDisplay_TipsAndTricks.Text"))],
            res("Launch_PowerDisplay.Content")),
        "PowerRename" => g(res("Oobe_PowerRename.Title"), res("Oobe_PowerRename.Description"), vec![how(),
            Text(res("Oobe_PowerRename_HowToUse.Text")), tips(), Text(res("Oobe_PowerRename_TipsAndTricks.Text"))]),
        "PowerToys Run" => open(res("Oobe_Run.Title"), res("Oobe_Run.Description"), vec![start(),
            Keys("open_powerlauncher", res("Oobe_Run_HowToLaunch.Text")), tips(), Text(res("Oobe_Run_TipsAndTricks.Text"))],
            res("Launch_Run.Content")),
        "QuickAccent" => g(res("Oobe_QuickAccent.Title"), res("Oobe_QuickAccent.Description"), vec![how(), Text(res("Oobe_QuickAccent_HowToUse.Text"))]),
        "RegistryPreview" => open(res("Oobe_RegistryPreview.Title"), res("Oobe_RegistryPreview.Description"), vec![how(),
            Text(res("Oobe_RegistryPreview_HowToUse.Text")), tips(), Text(res("Oobe_RegistryPreview_TipsAndTricks.Text"))],
            res("Launch_RegistryPreview.Content")),
        "Measure Tool" => g(res("Oobe_MeasureTool.Title"), res("Oobe_MeasureTool.Description"), vec![start(),
            Keys("ActivationShortcut", res("Oobe_MeasureTool_Activation.Text")), Text(res("Oobe_MeasureTool_HowToLaunch.Text"))]),
        "Shortcut Guide" => open(res("Oobe_ShortcutGuide.Title"), res("Oobe_ShortcutGuide.Description"), vec![start(),
            Keys("open_shortcutguide", res("Oobe_ShortcutGuide_HowToLaunch.Text"))], res("Launch_ShortcutGuide.Content")),
        "TextExtractor" => g(res("Oobe_TextExtractor.Title"), res("Oobe_TextExtractor.Description"), vec![how(),
            Keys("ActivationShortcut", res("Oobe_TextExtractor_HowToUse.Text")), tips(), Text(res("Oobe_TextExtractor_TipsAndTricks.Text"))]),
        "AltWindowCycle" => g(res("Oobe_AltWindowCycle.Title"), res("Oobe_AltWindowCycle.Description"), vec![how(),
            Keys("next_window_shortcut", res("Oobe_AltWindowCycle_HowToUse_Next.Text")),
            Keys("previous_window_shortcut", res("Oobe_AltWindowCycle_HowToUse_Previous.Text")),
            tips(), Text(res("Oobe_AltWindowCycle_TipsAndTricks.Text"))]),
        "Workspaces" => g(res("Oobe_Workspaces.Title"), res("Oobe_Workspaces.Description"), vec![how(), Text(res("Oobe_Workspaces_HowToUse.Text")),
            Keys("hotkey", res("Oobe_Workspaces_HowToUse_Shortcut.Text")), tips(), Text(res("Oobe_Workspaces_TipsAndTricks.Text"))]),
        _ => g(res("Oobe_ZoomIt.Title"), res("Oobe_ZoomIt.Description"), vec![how(), Text(res("Oobe_ZoomIt_HowToUse.Text"))]),
    }
}

fn module(key: &str) -> Option<usize> {
    let key = if key == MOUSE { "FindMyMouse" } else { key };
    ALL.iter().position(|m| m.key == key)
}

/// The icons of the hero, those nearest to the logo first: (icon, module).
const TILES: [[&str; 2]; 20] = [
    ["AdvancedPaste", "AdvancedPaste"], ["FancyZones", "FancyZones"], ["ColorPicker", "ColorPicker"], ["PowerRename", "PowerRename"],
    ["Peek", "Peek"], ["Workspaces", "Workspaces"], ["LightSwitch", "LightSwitch"], ["TextExtractor", "TextExtractor"], ["ZoomIt", "ZoomIt"],
    ["KeyboardManager", "Keyboard Manager"], ["EnvironmentVariables", "EnvironmentVariables"], ["ImageResizer", "Image Resizer"],
    ["AlwaysOnTop", "AlwaysOnTop"], ["FileLocksmith", "File Locksmith"], ["NewPlus", "NewPlus"], ["MouseWithoutBorders", "MouseWithoutBorders"],
    ["Awake", "Awake"], ["CropAndLock", "CropAndLock"], ["ScreenRuler", "Measure Tool"], ["ShortcutGuide", "Shortcut Guide"],
];
const HERO: f32 = 320.;

/// Where each tile goes from the logo: a funnel of diamonds, row by row.
fn slots() -> impl Iterator<Item = (f32, f32)> {
    (1..=5).flat_map(|row: i32| {
        let mut across: Vec<i32> = (0..=row).map(|j| 2 * j - row).collect();
        across.sort_by_key(|x| x.abs());
        across.into_iter().map(move |x| (x as f32 * 48., row as f32 * -46.))
    })
}

/// A picture that fills `r`, cropped evenly.
fn cover(ui: &mut Ui, name: &'static str, r: Rect) {
    // A radius of its own keeps it apart from the icon of the same name in the cache.
    let Some(image) = assets::load(name, HEROES, 1.) else { return };
    let (iw, ih) = (image.size.0 as f32, image.size.1 as f32);
    let s = (r.w / iw).max(r.h / ih);
    ui.clipped(r, |ui| ui.image(rect(r.cx() - iw * s / 2., r.cy() - ih * s / 2., iw * s, ih * s), &image));
}

/// What both windows share: title bar, pane (a popup when narrow) and page.
fn frame<T>(ui: &mut Ui, view: &mut T, title: &str, pane_w: f32, pane: fn(&mut T, &mut Ui, Rect) -> bool, page: fn(&mut T, &mut Ui, Rect)) {
    let (w, h) = ui.size;
    let narrow = w < shell::NARROW;
    let side = if narrow { 0. } else { pane_w };
    if !narrow {
        pane(view, ui, rect(0., window::CAPTION, side, h - window::CAPTION - 4.));
    }
    page(view, ui, rect(side, window::CAPTION, w - side, h - window::CAPTION));
    let cy = window::CAPTION / 2.;
    let mut x = 16.;
    if narrow {
        let owner = id_of(8, "menu");
        ui.label = (tr("Menu", "Menú").to_string(), String::new());
        if ui.button(owner, rect(4., 8., 40., 32.), "", Some('\u{E700}'), Button::Subtle, true) {
            ui.open(owner, true);
        }
        ui.label = Default::default();
        ui.popup(owner, |ui, _| {
            let r = rect(0., window::CAPTION, pane_w.min(ui.size.0), ui.size.1 - window::CAPTION);
            ui.node(id_of(owner, "face"), r, Role::Handle, "", true, 0);
            ui.fill(r, 8., ui.th.flyout);
            ui.stroke(r, 8., ui.th.flyout_line, 1.);
            if pane(view, ui, r.inset(0., 4.)) {
                ui.close_popup();
            }
        });
        x = 52.;
    }
    super::logo(ui, 16., x + 8., cy);
    ui.say(title, CAPTION, x + 28., cy, w - x - 180., ui.th.ink);
    ui.caption_buttons();
}

fn footer(ui: &mut Ui, area: Rect, id: Id, glyph: char, label: &str) -> bool {
    let y = area.bottom() - 45.;
    ui.fill(rect(area.x + 16., y + 3., area.w - 32., 1.), 0., ui.th.line);
    let item = NavItem { art: Art::Glyph(glyph), label, current: false, child: false, group: None };
    nav_item(ui, id, rect(area.x + 4., y + 7., area.w - 8., 36.), &item)
}

pub struct Welcome {
    pub data: Data,
    host: HWND,
    /// Module of the page shown; none for "Getting started".
    pub page: Option<&'static str>,
    /// The icons already flew into place.
    introduced: bool,
}

impl Welcome {
    pub fn new(data: Data, host: HWND) -> Self {
        Self { data, host, page: None, introduced: false }
    }

    fn settings(&self, page: &str) {
        open_page(&self.data.store.root, self.data.private, self.host, page);
    }

    /// Returns true when a page was chosen.
    fn pane(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let (x, w) = (area.x + 4., area.w - 8.);
        let mut chosen = None;
        ui.scroll_area(id_of(8, "side"), rect(area.x, area.y, area.w, area.h - 45.), |ui, top| {
            let mut y = top + 2.;
            let welcome = NavItem { art: Art::Icon("PowerToys"), label: res("Shell_Welcome.Content"), current: self.page.is_none(), child: false, group: None };
            if nav_item(ui, id_of(8, "welcome"), rect(x, y, w, 36.), &welcome) {
                chosen = Some(None);
            }
            y += 40.;
            for [key, _] in PAGES {
                let Some(i) = module(key) else { continue };
                let (icon, label) = if key == MOUSE { ("MouseUtils", res("Shell_MouseUtilities.Content")) } else { (catalog::entry(i).icon, catalog::name(i)) };
                let item = NavItem { art: Art::Icon(icon), label, current: self.page == Some(key), child: false, group: None };
                if nav_item(ui, id_of(8, key), rect(x, y, w, 36.), &item) {
                    chosen = Some(Some(key));
                }
                y += 40.;
            }
            y + 2.
        });
        if footer(ui, area, id_of(8, "news"), '\u{E789}', res("Shell_WhatsNew.Content")) {
            open_window(Window::WhatsNew, &self.data.store.root, self.data.private, self.host);
        }
        if let Some(page) = chosen {
            self.page = page;
            ui.scroll_to(id_of(8, "page"), 0.);
        }
        chosen.is_some()
    }

    fn content(&mut self, ui: &mut Ui, area: Rect) {
        match self.page {
            None => self.overview(ui, area),
            Some(key) => self.guide_page(ui, area, key),
        }
    }

    fn overview(&mut self, ui: &mut Ui, area: Rect) {
        let id = id_of(8, "intro");
        if !std::mem::replace(&mut self.introduced, true) {
            ui.replay(id, 600.);
        }
        let t = ui.anim(id, 1., 600.);
        ui.scroll_area(id_of(8, "page"), area, |ui, top| {
            let (cx, apex) = (area.cx(), top + HERO - 62.);
            let mut hovered = None;
            let shown = TILES.iter().filter_map(|[icon, key]| module(key).map(|i| (*icon, *key, i)));
            for ((icon, key, i), (dx, dy)) in shown.zip(slots()) {
                let r = rect(cx + dx * t - 23., apex + dy * t - 23., 46., 46.);
                let tile = id_of(8, ("tile", key));
                // For the mouse only, as PowerToys hides them from assistive programs: the pane leads to the same pages.
                let st = ui.node(tile, r, Role::Handle, "", true, 0);
                ui.fill(r, 12., if st.hover { ui.th.control_hover } else { ui.th.card });
                ui.stroke(r, 12., ui.th.card_line, 1.);
                assets::icon(ui, icon, 30., r.cx(), r.cy());
                if st.hover {
                    hovered = Some((r, catalog::name(i)));
                }
                if ui.clicked(tile) {
                    self.page = Some(PAGES.iter().find(|p| p[0] == key).map_or(MOUSE, |p| p[0]));
                }
            }
            super::logo(ui, 76., cx, apex);
            if let Some((r, name)) = hovered {
                let w = ui.measure(name, CAPTION) + 20.;
                let pill = rect(r.cx() - w / 2., r.y - 30., w, 26.);
                ui.fill(pill, 7., ui.th.flyout);
                ui.stroke(pill, 7., ui.th.flyout_line, 1.);
                ui.centered(name, CAPTION, pill, ui.th.ink);
            }
            let (w, ink2) = ((area.w - 64.).min(720.), ui.th.ink2);
            let mut y = top + HERO + 4.;
            let title = own(res("Oobe_Overview_Title.Text"));
            let big = Style { size: 28., ..TITLE };
            let tw = ui.measure(title, big).min(w);
            ui.label = Default::default();
            ui.heading(title, big, cx - tw / 2., y + 18., tw + 1.);
            y += 48.;
            for line in own(res("Oobe_Overview_Description.Text")).lines().map(str::trim).filter(|l| !l.is_empty()) {
                // PowerToys' English text ends in "..".
                let line = format!("{}.", line.trim_end_matches('.'));
                let width = (ui.measure(&line, BODY) + 1.).min(w);
                y += ui.paragraph(&line, BODY, cx - width / 2., y, width, ink2) + 8.;
            }
            y += 16.;
            let configure = own(res("Oobe_Overview_ConfigurePowerToysButton_Text.Text"));
            let docs = res("Oobe_Overview_DescriptionLinkText.Text");
            let (bw, lw) = (ui.button_width(configure, Some('\u{E713}')), ui.measure(docs, BODY));
            let start = (cx - (bw + lw + 16.) / 2.).max(area.x + 16.);
            if ui.button(id_of(8, "configure"), rect(start, y, bw, ROW), configure, Some('\u{E713}'), Button::Standard, true) {
                self.settings("Home");
            }
            if ui.link(id_of(8, "docs"), start + bw + 16., y + ROW / 2., docs) {
                cards::open_url(super::catalog::docs!("toysrust-utilities"));
            }
            y + ROW + 24.
        });
    }

    fn guide_page(&mut self, ui: &mut Ui, area: Rect, key: &'static str) {
        let Some(i) = module(key) else { return };
        let picture = PAGES.iter().find(|p| p[0] == key).map_or("", |p| p[1]);
        let hero = 280f32.min(area.h * 0.45);
        cover(ui, picture, rect(area.x, area.y, area.w, hero));
        let guide = guide(key);
        // The texts name the program; "PowerToys Run" is the name of the utility.
        let mine = |s: &'static str| if key == "PowerToys Run" { s } else { own(s) };
        ui.scroll_area(id_of(8, "page"), rect(area.x, area.y + hero, area.w, area.h - hero), |ui, top| {
            let (x, w, ink, ink2) = (area.x + 32., area.w - 64., ui.th.ink, ui.th.ink2);
            ui.label = Default::default();
            ui.heading(mine(guide.title), Style { size: 28., ..TITLE }, x, top + 40., w);
            let mut y = top + 68.;
            y += ui.markdown(mine(guide.about), BODY, x, y, w, ink2) + 20.;
            for block in &guide.blocks {
                match block {
                    Block::Head(text) => {
                        y += 4.;
                        ui.label = Default::default();
                        ui.heading(text, Style { size: 16., ..HEADING }, x, y + 11., w);
                        y += 30.;
                    }
                    Block::Text(text) => y += ui.markdown(mine(text), BODY, x, y, w, ink) + 12.,
                    Block::Keys(field, text) => {
                        // Like PowerToys, nothing is said of a shortcut that is not set.
                        let Some(keys) = self.data.shortcut(i, field) else { continue };
                        let kw = ui.caps_width(keys, 32.);
                        ui.caps(keys, x, y + 16., 32., false, 1.);
                        ui.node(id_of(8, field), rect(x, y, kw, 32.), Role::Text, &crate::ui::hotkey::describe(keys), true, 0);
                        let beside = w - kw - 12.;
                        if beside >= 220. {
                            let th = ui.markdown_height(mine(text), BODY, beside);
                            ui.markdown(mine(text), BODY, x + kw + 12., y + (32. - th).max(0.) / 2., beside, ink);
                            y += th.max(32.) + 12.;
                        } else {
                            y += 40. + ui.markdown(mine(text), BODY, x, y + 40., w, ink) + 12.;
                        }
                    }
                }
            }
            y += 8.;
            let mut bx = x;
            // To the next line if it does not fit.
            let mut place = |width: f32, y: &mut f32| {
                if bx > x && bx + width > x + w {
                    (bx, *y) = (x, *y + ROW + 8.);
                }
                let r = rect(bx, *y, width, ROW);
                bx += width + 8.;
                r
            };
            if let Some(label) = guide.launch {
                let at = place(ui.button_width(label, None), &mut y);
                let start = panel::how(key);
                if ui.button(id_of(8, "launch"), at, label, None, Button::Accent, self.data.enabled(i) && start.is_some())
                    && let Some(start) = start
                {
                    panel::launch(&self.data, self.host, i, start);
                }
            }
            let settings = res("OOBE_Settings.Content");
            let at = place(ui.button_width(settings, None), &mut y);
            if ui.button(id_of(8, "settings"), at, settings, None, Button::Standard, true) {
                self.settings(ALL[i].key);
            }
            if let Some((text, url)) = catalog::learn(i) {
                let at = place(ui.measure(&text, BODY) + 8., &mut y);
                if ui.link(id_of(8, "learn"), at.x + 4., at.cy(), &text) {
                    cards::open_url(&url);
                }
            }
            y + ROW + 24.
        });
    }
}

impl View for Welcome {
    fn view(&mut self, ui: &mut Ui) {
        frame(ui, self, own(res("OobeWindow_Title")), 296., Self::pane, Self::content);
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        match n {
            Notice::Signal | Notice::Active(true) => self.data.reload(),
            Notice::SystemColors => ui.th = Theme::load(host::mode_of(&self.data.general)),
            _ => {}
        }
    }
}

// ---- What's new -------------------------------------------------------------

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

struct Release {
    version: &'static str,
    /// (year, month, day)
    date: (u16, u16, u16),
    body: &'static str,
}

/// The sections of the changelog, each headed `## version - yyyy-mm-dd`, newest first.
fn releases(text: &'static str) -> Vec<Release> {
    text.split("\n## ")
        .skip(1)
        .filter_map(|section| {
            let (head, body) = section.split_once('\n')?;
            let (version, date) = head.trim().split_once(" - ")?;
            let mut parts = date.split('-').map(|n| n.parse().unwrap_or(0));
            let date = (parts.next()?, parts.next()?, parts.next()?);
            Some(Release { version, date, body })
        })
        .collect()
}

/// "December 28, 2026" as the language of the interface writes it.
fn date((year, month, day): (u16, u16, u16), form: ENUM_DATE_FORMATS_FLAGS) -> String {
    use windows::Win32::{Foundation::SYSTEMTIME, Globalization::GetDateFormatEx};
    let lang = crate::lang::current();
    let tag = sys::wide(crate::lang::LANGS.iter().find(|l| l.0 == lang).map_or("en-US", |l| l.1));
    let time = SYSTEMTIME { wYear: year, wMonth: month, wDay: day, ..Default::default() };
    let mut out = [0u16; 80];
    let n = unsafe { GetDateFormatEx(PCWSTR(tag.as_ptr()), form, Some(&time), PCWSTR::null(), Some(&mut out), PCWSTR::null()) };
    if n > 0 { String::from_utf16_lossy(&out[..n as usize - 1]) } else { format!("{year}-{month:02}-{day:02}") }
}

/// The part of Markdown the changelog uses: `###` headings, `-` lists, paragraphs and `**bold**`.
fn notes(ui: &mut Ui, body: &str, x: f32, mut y: f32, w: f32) -> f32 {
    let (ink, mut text, mut bullet) = (ui.th.ink, String::new(), false);
    // An empty line at the end writes what is pending.
    for line in body.lines().map(str::trim).chain([""]) {
        let item = line.strip_prefix("- ");
        let head = line.strip_prefix("### ");
        if (line.is_empty() || item.is_some() || head.is_some()) && !text.is_empty() {
            let indent = if bullet { 20. } else { 0. };
            if bullet {
                ui.fill(rect(x + 6., y + 8., 5., 5.), 2.5, ink);
            }
            y += ui.markdown(&text, BODY, x + indent, y, w - indent, ink) + if bullet { 4. } else { 10. };
            text.clear();
        }
        if let Some(head) = head {
            ui.label = Default::default();
            ui.heading(head, Style { size: 16., ..HEADING }, x, y + 24., w);
            y += 44.;
        } else if !line.is_empty() {
            if text.is_empty() {
                bullet = item.is_some();
            } else {
                text.push(' ');
            }
            text.push_str(item.unwrap_or(line));
        }
    }
    y
}

pub struct News {
    pub data: Data,
    host: HWND,
    chosen: usize,
    releases: Vec<Release>,
}

impl News {
    pub fn new(data: Data, host: HWND) -> Self {
        Self { data, host, chosen: 0, releases: releases(CHANGELOG) }
    }

    fn pane(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let (x, w) = (area.x + 4., area.w - 8.);
        let mut hit = false;
        ui.scroll_area(id_of(9, "side"), rect(area.x, area.y, area.w, area.h - 45.), |ui, top| {
            let mut y = top + 2.;
            for (n, release) in self.releases.iter().enumerate() {
                let r = rect(x, y, w, 52.);
                let (id, date, version) = (id_of(9, n), date(release.date, DATE_SHORTDATE), format!("ToysRust {}", release.version));
                ui.label = Default::default();
                let st = ui.node(id, r, Role::Nav(self.chosen == n), &format!("{date}, {version}"), true, id_of(9, "nav"));
                if self.chosen == n {
                    ui.fill(r, 4., ui.th.chosen);
                    ui.fill(rect(r.x, r.cy() - 8., 3., 16.), 1.5, ui.th.accent);
                } else if st.hover {
                    ui.fill(r, 4., ui.th.hover);
                }
                ui.say(&date, BODY, r.x + 12., r.y + 17., r.w - 16., ui.th.ink);
                ui.say(&version, CAPTION, r.x + 12., r.y + 36., r.w - 16., ui.th.ink2);
                ui.ring(st, r.inset(1., 1.), 4.);
                if ui.clicked(id) {
                    (self.chosen, hit) = (n, true);
                    ui.scroll_to(id_of(9, "page"), 0.);
                }
                y += 56.;
            }
            y + 2.
        });
        if footer(ui, area, id_of(9, "settings"), '\u{E713}', res("Scoobe_OpenSettings.Content")) {
            open(&self.data.store.root, self.data.private, self.host);
        }
        hit
    }

    fn content(&mut self, ui: &mut Ui, area: Rect) {
        let Some(release) = self.releases.get(self.chosen) else { return };
        ui.scroll_area(id_of(9, "page"), area, |ui, top| {
            let (x, w) = (area.x + 32., (area.w - 64.).min(1000.));
            ui.label = Default::default();
            ui.heading(&format!("ToysRust {}", release.version), Style { size: 28., ..TITLE }, x, top + 36., w);
            ui.say(&date(release.date, DATE_LONGDATE), BODY, x, top + 70., w, ui.th.ink2);
            notes(ui, release.body, x, top + 92., w) + 24.
        });
    }
}

impl View for News {
    fn view(&mut self, ui: &mut Ui) {
        frame(ui, self, own(res("ScoobeWindow_Title")), 186., Self::pane, Self::content);
    }

    fn notice(&mut self, ui: &mut Ui, n: Notice) {
        if let Notice::SystemColors = n {
            ui.th = Theme::load(host::mode_of(&self.data.general));
        }
    }
}

// ---- when they show by themselves -------------------------------------------

/// PowerToys' `oobe_settings.json`, so whoever used PowerToys is not welcomed again.
const OPENED: &str = "oobe_settings.json";
/// A file of our own: PowerToys' `last_version_run.json` would make each program think it was updated
/// every time the other one ran.
const LAST_VERSION: &str = "toysrust_last_version_run.json";

/// As PowerToys' runner: the welcome window the first time, and the release notes after an update
/// unless they are turned off. Remembers that it did.
pub fn first_window(root: &std::path::Path, version: &str, news_allowed: bool) -> Option<Window> {
    let opened = Store::read(&root.join(OPENED)).unwrap_or_default()["openedAtFirstLaunch"].as_bool() == Some(true);
    let updated = Store::read(&root.join(LAST_VERSION)).unwrap_or_default()["last_version"].as_str() != Some(version);
    if updated {
        log_err("remember the version", Store::write(&root.join(LAST_VERSION), &json!({ "last_version": version })));
    }
    if !opened {
        log_err("remember the welcome", Store::write(&root.join(OPENED), &json!({ "openedAtFirstLaunch": true })));
        return Some(Window::Oobe);
    }
    let general = Store::read(&Store { root: root.into() }.general_path()).unwrap_or_default();
    (updated && news_allowed && general["show_whats_new_after_updates"].as_bool() != Some(false)).then_some(Window::WhatsNew)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_words_and_picture() {
        for [key, picture] in PAGES {
            let g = guide(key);
            assert!(!g.title.is_empty() && !g.about.is_empty(), "{key}");
            assert!(g.blocks.iter().all(|b| !matches!(b, Block::Head("") | Block::Text("") | Block::Keys(_, ""))), "{key}");
            assert!(HEROES.iter().any(|h| h.0 == picture), "{key}");
        }
        assert!(HEROES.iter().all(|h| assets::decode(h.1, 0.).is_ok()));
        assert!(HEROES.iter().map(|h| h.1.len()).sum::<usize>() < 450_000);
        assert_eq!(slots().count(), TILES.len());
    }

    #[test]
    fn the_changelog_has_the_version_of_the_program() {
        let all = releases(CHANGELOG);
        assert_eq!(all[0].version, env!("CARGO_PKG_VERSION"));
        assert!(all.iter().all(|r| r.date.0 >= 2026 && (1..=12).contains(&r.date.1) && !r.body.trim().is_empty()));
    }

    #[test]
    fn welcome_once_and_news_after_an_update() {
        let root = std::env::temp_dir().join(format!("toysrust-first-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let first = |v: &str, allowed| first_window(&root, v, allowed).map(|w| matches!(w, Window::Oobe));
        assert_eq!(first("1", true), Some(true));
        assert_eq!(first("1", true), None);
        assert_eq!(first("2", true), Some(false));
        assert_eq!(first("3", false), None);
        Store::write(&root.join("settings.json"), &json!({"show_whats_new_after_updates": false})).unwrap();
        assert_eq!(first("4", true), None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
