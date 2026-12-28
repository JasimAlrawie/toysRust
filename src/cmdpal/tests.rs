use super::{pages::*, settings::{self, Config}, window::{HEIGHT, Palette, WIDTH}};
use crate::{
    run::{self, Action, plugins::{App, Browser, Host, RegKey, Service, Win}, tests::Fake as Computer, timedate::Moment},
    settings::{Argb, Store},
    ui::{theme::Theme, *},
};
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, rc::Rc};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Run's made-up computer, with what Command Palette adds.
pub struct Fake;

impl Sys for Fake {
    fn clipboard(&self) -> Vec<String> {
        vec!["first copied text\nwith two lines".into(), "https://example.com".into()]
    }
    fn terminal_profiles(&self) -> Vec<(String, String)> {
        vec![("PowerShell".into(), "WT!App".into()), ("Ubuntu".into(), "WT!App".into())]
    }
    fn rdp_servers(&self) -> Vec<String> {
        vec!["server01".into()]
    }
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $type:ty),*) -> $out:ty;)*) => {
        impl Host for Fake { $(fn $name(&self $(, $arg: $type)*) -> $out { Computer.$name($($arg),*) })* }
    };
}
forward! {
    apps() -> Rc<Vec<App>>; windows() -> Vec<Win>; services() -> Vec<Service>; registry(a: &str, b: &str) -> Option<RegKey>;
    list(a: &str) -> Option<Vec<(String, bool)>>; kind(a: &str) -> Option<bool>; env() -> Vec<(String, String)>;
    shell_history() -> Vec<(String, i64)>; decimal() -> char; now() -> Moment; offset_at(a: i64) -> i32;
    time_text(a: &Moment, b: bool) -> String; date_text(a: &Moment, b: bool) -> String; day_name(a: u32) -> String;
    month_name(a: u32) -> String; first_day_of_week() -> u32; browser() -> Browser; uefi() -> bool;
}

fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("toysrust-cmdpal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn items(dir: &Path, cfg: &Config, page: Page, query: &str) -> Vec<Item> {
    Ctx { sys: &Fake, cfg, state: &Value::Null, dir, root: dir.into(), extra: &[] }.items(page, query, 0)
}

#[test]
fn the_settings_are_read_and_changed_as_command_palette_writes_them() {
    let cfg = Config::read(&Value::Null);
    assert_eq!(cfg.hotkey, Some(settings::DEFAULT_HOTKEY));
    assert_eq!(cfg.alias_of("com.microsoft.cmdpal.calculator"), Some("="));
    let mut doc = json!({"Theme": "Dark", "SummonOn": "ToPrimary", "EscapeKeyBehaviorSetting": "AlwaysHide", "Hotkey": {"win": false, "ctrl": true, "code": 32}});
    let cfg = Config::read(&doc);
    assert_eq!((cfg.summon_on, cfg.escape, cfg.hotkey.map(|h| (h.win, h.ctrl))), (1, 3, Some((false, true))));
    // An alias belongs to one command, and the defaults are kept beside it.
    settings::set_alias(&mut doc, "com.microsoft.cmdpal.run", "=");
    let cfg = Config::read(&doc);
    assert_eq!(cfg.alias_of("com.microsoft.cmdpal.run"), Some("="));
    assert_eq!(cfg.alias_of("com.microsoft.cmdpal.calculator"), None);
    assert_eq!(cfg.alias_of("com.microsoft.cmdpal.registry"), Some(":"));
    settings::set_provider(&mut doc, "AllApps", false);
    settings::pin(&mut doc, "Bookmarks", "b1", true);
    let cfg = Config::read(&doc);
    assert!(!cfg.enabled("AllApps"));
    assert_eq!(cfg.pinned, [("Bookmarks".to_string(), "b1".to_string())]);
    assert_eq!(doc["Theme"], "Dark");
}

#[test]
fn what_was_used_lately_weighs_more_and_fades() {
    let mut state = json!({"Other": 1});
    let now = 1_800_000_000;
    settings::record(&mut state, "a", now);
    settings::record(&mut state, "b", now);
    settings::record(&mut state, "a", now);
    assert_eq!(state["RecentCommands"]["History"][0]["CommandId"], "a");
    assert_eq!(settings::weight(&state, "b", now), 20);
    assert_eq!(settings::weight(&state, "b", now + 3 * 86400), 10);
    assert!(settings::weight(&state, "a", now) > 20);
    assert_eq!(settings::weight(&state, "c", now), 0);
    assert_eq!(state["Other"], 1);
}

#[test]
fn the_home_page_offers_commands_apps_and_fallbacks() {
    let dir = folder("home");
    let mut cfg = Config::read(&Value::Null);
    let all = items(&dir, &cfg, Page::Home, "");
    assert!(all.iter().any(|i| i.primary.does == Do::Go(Page::Calculator)));
    assert!(all.iter().all(|i| i.provider != "AllApps" || i.primary.does == Do::Go(Page::Apps)));
    let found = items(&dir, &cfg, Page::Home, "notepad");
    assert_eq!(found[0].title, "Notepad");
    // Nothing typed reaches a shell by itself: running it is one more result.
    assert!(found.iter().any(|i| i.provider == "com.microsoft.cmdpal.builtin.run"));
    assert!(found.iter().any(|i| i.provider == "com.microsoft.cmdpal.builtin.websearch"));
    let sum = items(&dir, &cfg, Page::Home, "6*7");
    assert!(sum.iter().any(|i| i.primary.does == Do::Act(Action::Copy("42".into()))));
    // Pinned commands come first.
    cfg.pinned = vec![("".into(), "com.microsoft.cmdpal.timedate".into())];
    assert_eq!(items(&dir, &cfg, Page::Home, "")[0].id, "com.microsoft.cmdpal.timedate");
    // Also those of inside a page: once each, and not when typing finds them already.
    let app = "shell:AppsFolder\\id.Notepad";
    cfg.pinned = vec![("AllApps".into(), app.into()), ("com.microsoft.cmdpal.builtin.system".into(), format!("com.microsoft.cmdpal.system.{}", crate::app::tr("Lock", "Bloquear")))];
    let home = items(&dir, &cfg, Page::Home, "");
    assert_eq!((home[0].id.as_str(), home[1].provider), (app, "com.microsoft.cmdpal.builtin.system"));
    assert_eq!(home.iter().filter(|i| i.id == app).count(), 1);
    assert_eq!(home[0].more.iter().filter(|c| matches!(c.does, Do::Pin(..))).count(), 1);
    cfg.disabled = vec!["AllApps".into()];
    assert!(items(&dir, &cfg, Page::Home, "notepad").iter().all(|i| i.provider != "AllApps"));
}

#[test]
fn each_page_lists_its_own() {
    let dir = folder("pages");
    let cfg = Config::read(&Value::Null);
    let first = |page, q: &str| items(&dir, &cfg, page, q).first().map(|i| i.title.clone()).unwrap_or_default();
    assert_eq!(first(Page::Apps, "code"), "Visual Studio Code");
    assert_eq!(items(&dir, &cfg, Page::Apps, "").len(), 3);
    assert_eq!(first(Page::Calculator, "2^10"), "1024");
    assert_eq!(first(Page::Terminal, "ubu"), "Ubuntu");
    assert_eq!(first(Page::RemoteDesktop, "server"), "server01");
    // Nothing that would add arguments to mstsc.
    assert!(items(&dir, &cfg, Page::RemoteDesktop, "x /admin").is_empty());
    assert_eq!(items(&dir, &cfg, Page::Clipboard, "two")[0].primary.does, Do::Paste("first copied text\nwith two lines".into()));
    let power = items(&dir, &cfg, Page::System, "");
    let off = power.iter().find(|i| i.id == "com.microsoft.cmdpal.system.Shut down").unwrap();
    assert!(matches!(&off.primary.does, Do::Act(Action::Confirm(..))));
    for page in [Page::Run, Page::Windows, Page::Web, Page::WindowsSettings, Page::Registry, Page::TimeDate, Page::Services, Page::Files, Page::PowerToys] {
        assert!(!items(&dir, &cfg, page, "").is_empty(), "{page:?}");
    }
}

fn open(root: &Path, query: &str) -> Palette {
    let mut view = Palette::new(root.into(), true, Rc::new(Fake));
    view.set_query(query);
    view
}

fn screen() -> Ui {
    let mut ui = Ui::new(Theme::plain(true, Argb::rgb(0x4CC2FF))).unwrap();
    ui.size = (WIDTH, HEIGHT);
    ui.motion = false;
    ui
}

#[test]
fn the_keyboard_walks_pages_and_commands() {
    let root = folder("window");
    let mut view = open(&root, "");
    let mut ui = screen();
    ui.pass(&mut view);
    let key = |ui: &mut Ui, view: &mut Palette, vk: VIRTUAL_KEY, ctrl| {
        ui.key(view, vk.0, Mods { ctrl, ..Default::default() });
    };
    // An alias goes straight into its page.
    for c in "=6*7".encode_utf16() {
        ui.char(&mut view, c);
        ui.pass(&mut view);
    }
    assert_eq!((view.page, view.query.as_str()), (Page::Calculator, "6*7"));
    key(&mut ui, &mut view, VK_RETURN, false);
    assert_eq!(view.done, Some(Do::Act(Action::Copy("42".into()))));
    ui.after.clear();
    // Escape clears first and then goes back.
    key(&mut ui, &mut view, VK_ESCAPE, false);
    assert_eq!((view.page, view.query.as_str()), (Page::Calculator, ""));
    key(&mut ui, &mut view, VK_ESCAPE, false);
    assert_eq!(view.page, Page::Home);

    // The "more" menu pins a command; the pin is saved and shows first.
    view.set_query("Time and date");
    ui.pass(&mut view);
    key(&mut ui, &mut view, VK_K, true);
    assert!(view.menu.is_some());
    ui.pass(&mut view);
    key(&mut ui, &mut view, VK_DOWN, false);
    key(&mut ui, &mut view, VK_RETURN, false);
    assert!(view.menu.is_none());
    let doc = Store::read(&settings::path(&view.dir)).unwrap();
    assert_eq!(doc["PinnedCommands"][0]["CommandId"], "com.microsoft.cmdpal.timedate");

    // Turning the computer off asks first.
    view.go(Page::System);
    view.set_query("shut");
    ui.pass(&mut view);
    key(&mut ui, &mut view, VK_RETURN, false);
    assert!(view.confirm.is_some());
    view.done = None;
    key(&mut ui, &mut view, VK_ESCAPE, false);
    assert!(view.confirm.is_none() && view.done.is_none());

    // A bookmark is added from its form and listed.
    view.go(Page::AddBookmark);
    ui.pass(&mut view);
    view.form = ("Docs".into(), "https://example.com".into());
    key(&mut ui, &mut view, VK_RETURN, false);
    ui.pass(&mut view);
    let saved = settings::bookmarks(&Store::read(&settings::bookmarks_path(&view.dir)).unwrap());
    assert_eq!((saved[0].name.as_str(), saved[0].target.as_str()), ("Docs", "https://example.com"));
    let history = Store::read(&settings::state_path(&view.dir)).unwrap();
    assert!(history["RecentCommands"]["History"].as_array().is_some_and(|a| !a.is_empty()));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_settings_window_saves_what_is_flipped() {
    let root = folder("settings");
    let mut view = super::settings_window::SettingsView::new(root.clone(), true);
    let mut ui = screen();
    ui.size = (680., 2000.);
    ui.pass(&mut view);
    let toggle = ui.nodes.iter().find(|n| matches!(n.role, Role::Toggle(_))).map(|n| n.id).unwrap();
    ui.click(&mut view, toggle);
    let doc = Store::read(&settings::path(&settings::folder(&root, true))).unwrap();
    assert_eq!(doc["HighlightSearchOnActivate"], false);
    view.extensions = true;
    ui.pass(&mut view);
    let toggle = ui.nodes.iter().find(|n| matches!(n.role, Role::Toggle(_))).map(|n| n.id).unwrap();
    ui.click(&mut view, toggle);
    let doc = Store::read(&settings::path(&settings::folder(&root, true))).unwrap();
    assert_eq!(doc["ProviderSettings"]["AllApps"]["IsEnabled"], false);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn terminal_profiles_skip_comments_and_hidden_ones() {
    let text = "{ // note\n \"profiles\": { \"list\": [ {\"name\": \"A // not a comment\"}, /* c */ {\"name\": \"B\", \"hidden\": true} ] } }";
    assert_eq!(super::os::profiles(text), ["A // not a comment"]);
    let _ = run::KEY;
}

/// `cargo test capture_cmdpal -- --ignored`
#[test]
#[ignore]
fn capture_cmdpal() {
    let root = folder("capture");
    let dir = settings::folder(&root, true);
    Store::write(&settings::bookmarks_path(&dir), &json!({"Data": [{"Id": "1", "Name": "PowerToys docs", "Bookmark": "https://aka.ms/powertoys"}]})).unwrap();
    let shots: [(&str, Page, &str, bool); 6] = [("cmdpal-home", Page::Home, "", false), ("cmdpal-search", Page::Home, "note", false), ("cmdpal-menu", Page::Home, "note", true), ("cmdpal-clipboard", Page::Clipboard, "", false), ("cmdpal-add", Page::AddBookmark, "", false), ("cmdpal-system", Page::System, "", false)];
    for (name, page, query, menu) in shots {
        let root = root.clone();
        crate::settings_ui::tests::capture::shot(name, (WIDTH, HEIGHT), true, move || {
            let mut view = open(&root, "");
            if page != Page::Home {
                view.go(page);
            }
            view.set_query(query);
            if menu {
                view.menu = Some(Default::default());
            }
            view.quit_on_close();
            Box::new(view)
        });
    }
    for (name, extensions) in [("cmdpal-settings", false), ("cmdpal-extensions", true)] {
        let root = root.clone();
        crate::settings_ui::tests::capture::shot(name, (680., 640.), true, move || {
            let mut view = super::settings_window::SettingsView::new(root.clone(), true);
            view.extensions = extensions;
            Box::new(view)
        });
    }
}

/// `cargo test --release film_ -- --ignored`: a film for the README.
#[test]
#[ignore = "needs a desktop: opens a window off screen"]
fn film_cmdpal() {
    use crate::settings_ui::tests::capture::{Do, film};
    let root = folder("film");
    let at = root.clone();
    let script = [(1200, Do::Type("note")), (2600, Do::Key(VK_DOWN.0)), (3000, Do::Key(VK_DOWN.0)), (3800, Do::Key(VK_HOME.0))];
    film("cmdpal", (WIDTH, HEIGHT), true, 5200, &script, move || {
        let mut view = open(&at, "");
        view.quit_on_close();
        Box::new(view)
    });
    let _ = std::fs::remove_dir_all(root);
}
