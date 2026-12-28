use super::{gesture::*, name_of, picker::*, read_usage, usage_json};
use std::cell::Cell;

/// Every letter has accents and stays held until said otherwise.
#[derive(Default)]
struct Keyboard {
    now: Cell<u64>,
    released: Cell<bool>,
    modifier: Cell<bool>,
    suppressed: Cell<bool>,
}
impl World for Keyboard {
    fn has_accents(&self, vk: u32) -> bool {
        vk != 0x51
    }
    fn held(&self, _: u32) -> bool {
        !self.released.get()
    }
    fn blocking_modifier(&self) -> bool {
        self.modifier.get()
    }
    fn suppressed(&self) -> bool {
        self.suppressed.get()
    }
    fn now(&self) -> u64 {
        self.now.get()
    }
}

const E: u32 = 0x45;

/// Presses a key at time `at` and returns whether it was swallowed, with what has to be done.
fn down(g: &mut Gesture, k: &Keyboard, activation: Activation, vk: u32, at: u64) -> (bool, Vec<Action>) {
    k.now.set(at);
    let mut out = vec![];
    let swallowed = g.down(vk, Timing { activation, ..Default::default() }, k, &mut out);
    (swallowed, out)
}
fn up(g: &mut Gesture, k: &Keyboard, vk: u32, at: u64) -> Vec<Action> {
    k.now.set(at);
    let mut out = vec![];
    g.up(vk, k, &mut out);
    out
}
const SHOW: Action = Action::Show { letter: E, delay: 300 };
const NEXT: Action = Action::Next { trigger: SPACE, shift: false };

#[test]
fn letter_and_space() {
    let (mut g, k) = (Gesture::default(), Keyboard::default());
    assert_eq!(down(&mut g, &k, Activation::Both, E, 0), (false, vec![]));
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 100), (true, vec![SHOW, NEXT]));
    // The repeats of the letter are not typed.
    assert_eq!(down(&mut g, &k, Activation::Both, E, 150), (true, vec![]));
    assert_eq!(down(&mut g, &k, Activation::Both, 0xA0, 200), (false, vec![]));
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 250), (true, vec![Action::Next { trigger: SPACE, shift: true }]));
    assert_eq!(up(&mut g, &k, E, 400), [Action::Accept]);
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 500), (false, vec![]));
}

#[test]
fn too_fast_types_the_trigger() {
    let (mut g, k) = (Gesture::default(), Keyboard::default());
    down(&mut g, &k, Activation::Both, E, 0);
    down(&mut g, &k, Activation::Both, RIGHT, 50);
    assert_eq!(up(&mut g, &k, E, 299), [Action::Abort(Some(RIGHT))]);
}

#[test]
fn only_the_chosen_triggers() {
    let k = Keyboard::default();
    for (activation, ignored) in [(Activation::Arrows, SPACE), (Activation::Space, LEFT)] {
        let mut g = Gesture::default();
        down(&mut g, &k, activation, E, 0);
        assert_eq!(down(&mut g, &k, activation, ignored, 10), (false, vec![]));
    }
    // Not for a letter without accents, one already released, or a suppressed app.
    let mut g = Gesture::default();
    down(&mut g, &k, Activation::Both, 0x51, 0);
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 10), (false, vec![]));
    down(&mut g, &k, Activation::Both, E, 20);
    k.released.set(true);
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 30), (false, vec![]));
    k.released.set(false);
    k.suppressed.set(true);
    assert_eq!(down(&mut g, &k, Activation::Both, SPACE, 40), (false, vec![]));
}

#[test]
fn press_and_hold() {
    let (mut g, k) = (Gesture::default(), Keyboard::default());
    let hold = Activation::Hold;
    let show = Action::Show { letter: E, delay: 500 };
    assert_eq!(down(&mut g, &k, hold, E, 0), (false, vec![show]));
    assert_eq!(down(&mut g, &k, hold, E, 30), (true, vec![]));
    assert_eq!(down(&mut g, &k, hold, SPACE, 600), (true, vec![NEXT]));
    assert_eq!(up(&mut g, &k, E, 700), [Action::Accept]);
    // A tap.
    down(&mut g, &k, hold, E, 1000);
    assert_eq!(up(&mut g, &k, E, 1100), [Action::Abort(None)]);
    // Another letter or an early trigger cancels it.
    down(&mut g, &k, hold, E, 2000);
    assert_eq!(down(&mut g, &k, hold, 0x52, 2100), (false, vec![Action::Cancel]));
    assert_eq!(up(&mut g, &k, E, 2200), []);
    down(&mut g, &k, hold, E, 3000);
    assert_eq!(down(&mut g, &k, hold, SPACE, 3100), (false, vec![Action::Cancel]));
    assert_eq!(down(&mut g, &k, hold, SPACE, 3600), (false, vec![]));
    assert_eq!(up(&mut g, &k, E, 3700), []);
    k.modifier.set(true);
    assert_eq!(down(&mut g, &k, hold, E, 4000), (false, vec![]));
}

#[test]
fn languages() {
    assert_eq!(characters(E, "FR"), ["é", "è", "ê", "ë", "€"]);
    assert!(characters(E, "").is_empty() && characters(0x70, "ALL").is_empty());
    let all = characters(E, "ALL");
    assert!(all.len() > 20 && all.iter().collect::<std::collections::HashSet<_>>().len() == all.len());
    // Popup order, not the order of the setting.
    assert_eq!(characters(E, "PL, FR"), characters(E, "fr,pl"));
    assert!(!characters(0xBE, "ALL").is_empty());
}

/// PowerToys' `CharacterRankingTests`.
#[test]
fn ranking() {
    let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let usage = |v: &[(&str, u64, u64)]| v.iter().map(|&(c, n, t)| (c.to_string(), (n, t))).collect::<Usage>();
    let u = usage(&[("Ω", 2, 0), ("α", 2, 0), ("Α", 1, 0), ("ω", 1, 0)]);
    assert_eq!(rank(s(&["α", "ω"]), true, Some(&u)), ["Ω", "Α"]);
    assert_eq!(rank(s(&["α", "ω"]), false, Some(&u)), ["α", "ω"]);
    assert_eq!(rank(s(&["α", "ω"]), true, Some(&usage(&[("Α", 1, 1), ("Ω", 1, 2)]))), ["Ω", "Α"]);
    assert_eq!(rank(s(&["α", "ω"]), true, Some(&Usage::new())), ["Α", "Ω"]);
    assert_eq!(rank(s(&["α", "ϑ", "ß", "ᾳ"]), true, None), ["Α", "ẞ", "ᾼ"]);
    assert_eq!(rank(s(&["σ", "ς", "ϛ"]), true, Some(&usage(&[("Σ", 2, 0)]))), ["Σ", "Ϛ"]);
    let saved = usage(&[("é", 3, 7)]);
    assert_eq!(read_usage(&usage_json(&saved)), saved);
}

#[test]
fn selection() {
    let first = |trigger, shift, left| select(None, 6, trigger, shift, left);
    assert_eq!([first(SPACE, false, false), first(SPACE, true, false), first(LEFT, false, false), first(RIGHT, false, false), first(RIGHT, false, true)], [0, 5, 2, 3, 0]);
    assert_eq!(select(None, 1, LEFT, false, false), 0);
    assert_eq!([select(Some(0), 6, LEFT, false, false), select(Some(5), 6, RIGHT, false, false), select(Some(2), 6, SPACE, true, false)], [5, 0, 1]);
}

/// Some of PowerToys' `CalculationTests`, and the description format.
#[test]
fn placement_and_descriptions() {
    let screen = (0., 0., 1920., 1080.);
    assert_eq!(place("Top center", screen, (200., 52.), 1.), (860., 24.));
    assert_eq!(place("Bottom right corner", screen, (200., 52.), 1.), (1696., 1004.));
    assert_eq!(place("Center", screen, (200., 52.), 1.5), (810., 501.));
    assert_eq!(place("Left", (1920., 0., 2560., 1440.), (200., 52.), 2.), (1944., 668.));
    assert_eq!([width(3, 48., 51., 0., 1000.), width(40, 48., 51., 0., 1000.), width(1, 48., 51., 300., 1000.), width(0, 48., 51., 0., 10.)], [195., 1000., 300., 99.]);
    assert_eq!(describe("é", name_of), "(U+00E9) LATIN SMALL LETTER E WITH ACUTE");
    assert_eq!(describe("°C", |_| "n".into()), "°: (U+00B0) - C: (U+0043): n, n");
}

/// Shows the bar over stripes and takes its picture from the screen, with acrylic and with glass.
#[test]
#[ignore = "needs a desktop: shows windows"]
fn bar_materials() {
    use super::{Bar, QuickAccent};
    use crate::{modules::Cx, prefs, settings::Store, settings_ui::tests::capture, sys};
    use windows::Win32::{Foundation::*, System::Com::*, UI::{HiDpi::*, WindowsAndMessaging::*}};
    let root = std::env::temp_dir().join(format!("toysrust-accent-{}", std::process::id()));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    sys::create_host().unwrap();
    for material in ["default", "glass", "none"] {
        prefs::apply(&serde_json::json!({"material": material}));
        let cx = Cx { index: 0, store: std::rc::Rc::new(Store { root: root.clone() }), private: true };
        let mut module = QuickAccent::new(cx);
        module.description = true;
        let characters: Vec<String> = ["é", "è", "ê", "ë", "ē"].map(String::from).into();
        let descriptions = characters.iter().map(|c| super::picker::describe(c, name_of)).collect();
        module.bar = Some(Bar { characters, descriptions, selected: Some(1), shift_at_start: false, foreground: HWND::default(), window: None, drawing: None });
        module.position = "Center".into();
        module.show().unwrap();
        let window = module.bar.as_ref().unwrap().window.unwrap();
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(window, &mut r).unwrap();
            let behind = capture::stripes(r);
            SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap();
            let end = sys::now() + 1000;
            let mut msg = MSG::default();
            while sys::now() < end {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            capture::screen(&format!("accent-{material}"), RECT { left: r.left - 30, top: r.top - 30, right: r.right + 30, bottom: r.bottom + 30 });
            DestroyWindow(behind).unwrap();
        }
    }
    prefs::apply(&serde_json::Value::Null);
}
