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
