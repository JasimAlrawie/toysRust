//! Which keys summon the accent bar and move through it, as PowerToys' `KeyboardListener`.

pub const SPACE: u32 = 0x20;
pub const LEFT: u32 = 0x25;
pub const RIGHT: u32 = 0x27;
const LSHIFT: u32 = 0xA0;
const RSHIFT: u32 = 0xA1;

/// Keys that can have accents: digits, letters and some punctuation.
pub fn is_letter(vk: u32) -> bool {
    matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0xBB..=0xBE | 0x6A | 0xBF | 0x6F | 0xDC)
}

/// Numbers are the ones in the settings file.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Activation {
    Arrows,
    Space,
    #[default]
    Both,
    Hold,
}

#[derive(Clone, Copy)]
pub struct Timing {
    pub activation: Activation,
    pub input_time: u32,
    pub hold_duration: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self { activation: Activation::Both, input_time: 300, hold_duration: 500 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Prepare the bar for this key and put it on screen after `delay` milliseconds.
    Show { letter: u32, delay: u32 },
    Cancel,
    /// Hide it and type what was chosen.
    Accept,
    /// Hide it: it was too fast to be meant. The trigger key that was swallowed is typed, if any.
    Abort(Option<u32>),
    Next { trigger: u32, shift: bool },
}

/// What the tests replace.
pub trait World {
    /// Whether the chosen languages have accents for this key.
    fn has_accents(&self, vk: u32) -> bool;
    fn held(&self, vk: u32) -> bool;
    /// Ctrl, Alt or Win.
    fn blocking_modifier(&self) -> bool;
    /// Game mode or an excluded app.
    fn suppressed(&self) -> bool;
    fn now(&self) -> u64;
}

#[derive(Default)]
pub struct Gesture {
    letter: u32,
    pub visible: bool,
    trigger: u32,
    left_shift: bool,
    right_shift: bool,
    hold_cancelled: bool,
    pressed_at: u64,
    /// Settings as they were when the gesture started.
    timing: Timing,
}

impl Gesture {
    pub fn reset(&mut self) {
        *self = Self { timing: self.timing, ..Default::default() };
    }

    /// Whether to swallow the press.
    pub fn down(&mut self, vk: u32, now: Timing, w: &impl World, out: &mut Vec<Action>) -> bool {
        self.left_shift |= self.visible && vk == LSHIFT;
        self.right_shift |= self.visible && vk == RSHIFT;
        let letter = is_letter(vk);
        if letter && self.visible && self.timing.activation == Activation::Hold {
            if self.letter == vk {
                return true;
            }
            if !std::mem::replace(&mut self.hold_cancelled, true) {
                out.push(Action::Cancel);
            }
            return false;
        }
        if letter && w.has_accents(vk) {
            if self.visible && self.letter == vk {
                return true;
            }
            let new = self.letter != vk;
            (self.pressed_at, self.letter, self.hold_cancelled) = (w.now(), vk, false);
            if new && !self.visible {
                self.timing = now;
            }
        }
        let hold = self.timing.activation == Activation::Hold;
        if hold && !self.visible && self.letter != 0 && vk == self.letter && !w.blocking_modifier() && !w.suppressed() {
            (self.trigger, self.visible) = (0, true);
            out.push(Action::Show { letter: vk, delay: self.timing.hold_duration });
            return false;
        }
        let mut trigger = 0;
        if self.letter != 0 && matches!(vk, SPACE | LEFT | RIGHT) {
            trigger = vk;
            let activation = self.timing.activation;
            if !w.held(self.letter) || vk == SPACE && activation == Activation::Arrows || vk != SPACE && activation == Activation::Space {
                return false;
            }
        }
        if !hold && !self.visible && trigger != 0 && !w.suppressed() {
            (self.trigger, self.visible) = (trigger, true);
            out.push(Action::Show { letter: self.letter, delay: self.timing.input_time });
        }
        let early = w.now().saturating_sub(self.pressed_at) < self.timing.hold_duration as u64;
        if hold && self.visible && !self.hold_cancelled && trigger != 0 && early {
            self.hold_cancelled = true;
            out.push(Action::Cancel);
            return false;
        }
        if self.visible && !self.hold_cancelled && (!hold || !early) && trigger != 0 {
            out.push(Action::Next { trigger, shift: self.left_shift || self.right_shift });
            return true;
        }
        false
    }

    pub fn up(&mut self, vk: u32, w: &impl World, out: &mut Vec<Action>) {
        self.left_shift &= vk != LSHIFT;
        self.right_shift &= vk != RSHIFT;
        if !is_letter(vk) || self.letter != vk {
            return;
        }
        self.letter = 0;
        if std::mem::take(&mut self.hold_cancelled) {
            self.visible = false;
        } else if std::mem::take(&mut self.visible) {
            let threshold = if self.timing.activation == Activation::Hold { self.timing.hold_duration } else { self.timing.input_time };
            let fast = w.now().saturating_sub(self.pressed_at) < threshold as u64;
            out.push(if fast { Action::Abort((self.trigger != 0).then_some(self.trigger)) } else { Action::Accept });
            self.reset();
        }
    }
}
