//! Mouse Button Lock: hold a button for a while and it stays pressed until the next click.
//! Port of PowerToys' MouseButtonLockCore.h and its tests.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}
pub const BUTTONS: [Button; 3] = [Button::Left, Button::Right, Button::Middle];

#[derive(Clone, Copy, Default)]
struct State {
    /// When and where it was pressed, while it is.
    down: Option<(u64, (i32, i32))>,
    /// That press became a drag, so it will not lock.
    dragged: bool,
    /// The press that ended a lock was swallowed; its release goes with it.
    swallow_up: bool,
    locked: bool,
}

pub struct Engine {
    pub enabled: [bool; 3],
    pub hold_ms: u64,
    pub slack: i32,
    buttons: [State; 3],
    /// Releases to inject outside the hook, and whether each one would open a context menu that
    /// nobody asked for.
    pub releases: Vec<(Button, bool)>,
}

impl Default for Engine {
    fn default() -> Self {
        Self { enabled: [false, true, false], hold_ms: 1200, slack: 5, buttons: Default::default(), releases: vec![] }
    }
}

impl Engine {
    /// The user pressed a button. True if nobody else should know. Any press ends every lock.
    pub fn press(&mut self, b: Button, now: u64, at: (i32, i32)) -> bool {
        let s = &mut self.buttons[b as usize];
        let own = std::mem::take(&mut s.locked);
        s.swallow_up = own;
        if own {
            self.releases.push((b, true));
        } else {
            (s.down, s.dragged) = (Some((now, at)), false);
        }
        // With another button down, the release opens no menu.
        self.unlock(|_| true, false);
        own
    }
    /// The user released a button. True if nobody else should know: that is what locks it.
    pub fn release(&mut self, b: Button, now: u64) -> bool {
        let s = &mut self.buttons[b as usize];
        if std::mem::take(&mut s.swallow_up) {
            return true;
        }
        s.locked = s.down.take().is_some_and(|(since, _)| self.enabled[b as usize] && !s.dragged && now - since >= self.hold_ms);
        s.locked
    }
    pub fn moved(&mut self, at: (i32, i32)) {
        for s in &mut self.buttons {
            if let Some((_, from)) = s.down {
                let (dx, dy) = (at.0 as f64 - from.0 as f64, at.1 as f64 - from.1 as f64);
                s.dragged |= dx * dx + dy * dy > (self.slack as f64).powi(2);
            }
        }
    }
    /// The release went by without passing through here.
    pub fn forget(&mut self, b: Button) {
        self.buttons[b as usize].down = None;
    }
    pub fn unlock(&mut self, which: impl Fn(Button) -> bool, menu: bool) {
        for b in BUTTONS {
            if which(b) && std::mem::take(&mut self.buttons[b as usize].locked) {
                self.releases.push((b, menu));
            }
        }
    }
    pub fn unlock_disabled(&mut self) {
        let enabled = self.enabled;
        self.unlock(|b| !enabled[b as usize], true);
    }
    /// Windows dropped the release we injected, so the button is still held.
    pub fn failed(&mut self, b: Button) {
        let s = &mut self.buttons[b as usize];
        if s.swallow_up {
            // The user's own release will do.
            s.swallow_up = false;
        } else if s.down.is_none() {
            s.locked = true;
        }
    }
    pub fn locked(&self, b: Button) -> bool {
        self.buttons[b as usize].locked
    }
    /// It is down and would lock if released late enough.
    pub fn may_lock(&self, b: Button) -> bool {
        let s = &self.buttons[b as usize];
        self.enabled[b as usize] && s.down.is_some() && !s.dragged
    }
    /// Whether some release or press may have to be swallowed.
    pub fn needs_hook(&self) -> bool {
        BUTTONS.iter().any(|b| self.may_lock(*b) || self.locked(*b) || self.buttons[*b as usize].swallow_up)
    }
}

#[cfg(test)]
mod tests {
    use super::{Button::*, *};

    fn engine(enabled: [bool; 3]) -> Engine {
        Engine { enabled, hold_ms: 300, ..Default::default() }
    }
    fn locked(enabled: [bool; 3], b: Button) -> Engine {
        let mut e = engine(enabled);
        assert!(!e.press(b, 0, (0, 0)));
        assert!(e.release(b, 400) && e.locked(b) && e.releases.is_empty());
        e
    }
    const R: [bool; 3] = [false, true, false];
    const ALL: [bool; 3] = [true; 3];

    #[test]
    fn holding_locks_from_the_threshold_on() {
        for (ms, locks) in [(299, false), (300, true), (400, true)] {
            let mut e = engine(R);
            assert!(!e.press(Right, 0, (100, 100)));
            assert_eq!((e.release(Right, ms), e.locked(Right), e.needs_hook()), (locks, locks, locks));
        }
        let d = Engine::default();
        assert_eq!((d.enabled, d.hold_ms, d.slack), (R, 1200, 5));
    }

    #[test]
    fn tap_releases_and_is_swallowed() {
        for b in BUTTONS {
            let mut e = locked(ALL, b);
            assert!(e.press(b, 1000, (0, 0)));
            assert!(!e.locked(b) && e.needs_hook());
            assert_eq!(e.releases, [(b, true)]);
            assert!(e.release(b, 1005) && !e.needs_hook());
        }
    }

    #[test]
    fn dropped_release_is_repaired() {
        // Before the user lets go: their release is the one that counts.
        let mut e = locked(R, Right);
        e.press(Right, 1000, (0, 0));
        e.failed(Right);
        assert!(!e.release(Right, 1005) && !e.locked(Right));
        // After: locked again, and the next tap retries.
        let mut e = locked(R, Right);
        assert!(e.press(Right, 1000, (0, 0)) && e.release(Right, 1005));
        e.failed(Right);
        assert!(e.locked(Right) && e.press(Right, 2000, (0, 0)) && e.release(Right, 2005));
        assert_eq!(e.releases.len(), 2);
        // After a settings change there is no click to help.
        let mut e = locked(R, Right);
        e.enabled = [false; 3];
        e.unlock_disabled();
        assert!(!e.locked(Right));
        e.failed(Right);
        assert!(e.locked(Right));
        e.unlock_disabled();
        assert_eq!((e.locked(Right), &e.releases[..]), (false, &[(Right, true); 2][..]));
        // A new press explains why the button is down.
        assert!(!e.press(Right, 1000, (0, 0)));
        e.failed(Right);
        assert!(!e.locked(Right) && !e.release(Right, 1050) && !e.locked(Right));
        // Released by another button.
        let mut e = locked([false, true, true], Right);
        e.press(Middle, 500, (0, 0));
        e.failed(Right);
        assert!(e.locked(Right) && !e.release(Middle, 550) && !e.locked(Middle));
    }

    #[test]
    fn dragging_never_locks() {
        for (to, locks) in [((100, 100), false), ((3, 0), true), ((500, 500), false), ((5, 0), true), ((i32::MIN, i32::MAX), false)] {
            let mut e = engine(R);
            e.press(Right, 0, (0, 0));
            e.moved(to);
            assert_eq!(e.needs_hook(), locks);
            e.moved((0, 0));
            assert_eq!(e.release(Right, 400), locks, "{to:?}");
        }
        // Once locked, moving is the whole point.
        let mut e = locked(R, Right);
        e.moved((900, 900));
        assert!(e.locked(Right));
    }

    #[test]
    fn another_button_releases_without_menu() {
        let mut e = locked(ALL, Left);
        assert!(!e.press(Right, 500, (0, 0)));
        assert_eq!((e.locked(Left), &e.releases[..]), (false, &[(Left, false)][..]));
        assert!(!e.release(Right, 550) && !e.needs_hook());
    }

    #[test]
    fn disabled_buttons_do_not_lock() {
        for b in [Left, Middle] {
            let mut e = engine(R);
            e.press(b, 0, (0, 0));
            assert!(!e.needs_hook() && !e.release(b, 400) && !e.locked(b));
        }
        let mut e = engine(R);
        e.press(Right, 0, (0, 0));
        e.forget(Right);
        assert!(!e.release(Right, 100_000));
    }
}
