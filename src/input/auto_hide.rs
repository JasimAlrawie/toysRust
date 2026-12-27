//! Auto Hide Cursor: when the pointer goes away and when it comes back.
//! Port of PowerToys' AutoHideCursorState.h and its tests.

#[derive(Default)]
pub struct AutoHide {
    pub on_typing: bool,
    /// Milliseconds without touching the mouse.
    pub idle: Option<u64>,
    last_input: u64,
    hidden_at: Option<(i32, i32)>,
}

pub fn is_modifier(vk: u32) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

impl AutoHide {
    pub fn new(on_typing: bool, idle: Option<u64>, now: u64) -> Self {
        Self { on_typing, idle, last_input: now, hidden_at: None }
    }
    pub fn hidden(&self) -> bool {
        self.hidden_at.is_some()
    }
    /// True to hide the pointer now.
    pub fn key(&mut self, vk: u32, at: (i32, i32)) -> bool {
        let hide = self.on_typing && !self.hidden() && !is_modifier(vk);
        if hide {
            self.hidden_at = Some(at);
        }
        hide
    }
    /// True to show it again. `click` includes the wheel.
    pub fn mouse(&mut self, now: u64, at: (i32, i32), click: bool) -> bool {
        self.last_input = now;
        // A bump on the table is not a movement.
        let moved = |h: (i32, i32)| (at.0 as i64 - h.0 as i64).pow(2) + (at.1 as i64 - h.1 as i64).pow(2) >= 4;
        self.hidden_at.is_some_and(|h| click || moved(h)) && self.show()
    }
    /// Hides the pointer (`Ok`) or tells how long to wait before asking again.
    pub fn timer(&mut self, now: u64, at: (i32, i32)) -> Result<(), u64> {
        let left = (self.last_input + self.idle.unwrap_or(u64::MAX / 2)).saturating_sub(now);
        if left > 0 {
            return Err(left);
        }
        self.hidden_at.get_or_insert(at);
        Ok(())
    }
    /// True if it was hidden.
    pub fn show(&mut self) -> bool {
        self.hidden_at.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: u32 = 'A' as u32;

    #[test]
    fn typing_hides_and_moving_shows() {
        let mut s = AutoHide::new(true, None, 0);
        assert!(s.key(A, (10, 10)) && !s.key(A, (10, 10)));
        assert!(!s.mouse(101, (11, 10), false) && s.hidden());
        assert!(s.mouse(102, (12, 10), false) && !s.hidden());
        assert!(!s.mouse(103, (90, 10), true));
        s.key(A, (10, 10));
        assert!(s.mouse(104, (10, 10), true));
        assert!(!s.show());
        s.key(A, (10, 10));
        assert!(s.show() && !s.show());
    }

    #[test]
    fn does_nothing_when_off() {
        let mut s = AutoHide::new(false, None, 0);
        assert!(!s.key(A, (10, 10)) && s.timer(10_000, (10, 10)).is_err() && !s.hidden());
    }

    #[test]
    fn idle_counts_from_the_last_mouse_input() {
        let mut s = AutoHide::new(false, Some(5000), 0);
        assert_eq!(s.timer(4999, (10, 10)), Err(1));
        s.mouse(4000, (20, 20), false);
        assert_eq!(s.timer(8999, (20, 20)), Err(1));
        assert_eq!(s.timer(9000, (20, 20)), Ok(()));
        assert!(s.hidden() && s.mouse(9500, (30, 20), false));
        assert_eq!(s.timer(9500, (30, 20)), Err(5000));
    }

    #[test]
    fn modifiers_are_not_typing() {
        assert!([0x10, 0xA3, 0x5B, 0x12, 0xA5].iter().all(|k| is_modifier(*k)));
        assert!([A, 0x08, 0x5D, 0x13, 0x9F, 0xA6].iter().all(|k| !is_modifier(*k)));
    }
}
