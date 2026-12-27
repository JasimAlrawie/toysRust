//! The arithmetic of ZoomIt's zoom, without Win32: the steps, the animation (ZoomAnimation.cpp) and which part
//! of the screen is shown.

/// `g_ZoomLevels`: the initial level chosen in the settings.
pub const LEVELS: [f32; 6] = [1.25, 1.5, 1.75, 2., 3., 4.];
const MIN: f32 = 1.;
const MAX: f32 = 256.;
/// The pointer moves the view when it gets this close to its border.
const MOVE_REGIONS: f32 = 8.;

/// The level after one step of the wheel or of an arrow key.
pub fn step(target: f32, zoom_in: bool) -> f32 {
    if zoom_in {
        if target >= MAX { target } else if target < 2. { 2. } else { target * 2. }
    } else if target <= MIN {
        target
    } else if target <= 2. {
        (target * 0.75).max(MIN)
    } else {
        target / 2.
    }
}

/// How long ZoomIt takes to go from one level to another, in ms.
pub fn duration(current: f32, target: f32, first_step_was_immediate: bool) -> u64 {
    if current <= 0. || target <= 0. || current == target {
        return 0;
    }
    let (mut at, mut steps) = (current, 0u64);
    if target > current {
        while at < target {
            at *= 1.1;
            steps += 1;
        }
    } else {
        while at > target {
            at *= 0.8;
            steps += 1;
        }
    }
    if first_step_was_immediate && steps != 0 {
        steps -= 1;
    }
    steps * 40 * 3 / 2
}

/// A Hermite curve on the logarithm of the level, which keeps its speed when the target changes.
#[derive(Clone, Copy)]
pub struct Animation {
    start: f32,
    current: f32,
    target: f32,
    began: u64,
    length: u64,
    velocity: f32,
    active: bool,
}

impl Animation {
    pub fn still(level: f32) -> Self {
        Self { start: level, current: level, target: level, began: 0, length: 0, velocity: 0., active: false }
    }
    pub fn start(&mut self, current: f32, target: f32, now: u64, length: u64) {
        *self = Self { start: current, current, target, began: now, length, velocity: 0., active: current > 0. && target > 0. && current != target && length != 0 };
        if !self.active {
            self.current = target;
        }
    }
    /// Changes the target on the way. Returns the level now.
    pub fn retarget(&mut self, target: f32, now: u64, length: u64) -> f32 {
        let mut velocity = 0.;
        if self.active && self.length != 0 {
            let p = (now.saturating_sub(self.began) as f32 / self.length as f32).min(1.);
            let (a, b, d) = (self.start.ln(), self.target.ln(), self.length as f32);
            velocity = ((6. * p * p - 6. * p) * a + (3. * p * p - 4. * p + 1.) * d * self.velocity + (-6. * p * p + 6. * p) * b) / d;
        }
        let current = self.sample(now);
        self.start(current, target, now, length);
        if self.active {
            let distance = target.ln() - current.ln();
            if velocity * distance > 0. {
                let most = 3. * distance.abs() / length as f32;
                self.velocity = velocity.clamp(-most, most);
            }
        }
        self.current
    }
    pub fn sample(&mut self, now: u64) -> f32 {
        if !self.active {
            return self.current;
        }
        let elapsed = now.saturating_sub(self.began);
        if elapsed >= self.length {
            (self.current, self.active) = (self.target, false);
            return self.current;
        }
        let p = elapsed as f32 / self.length as f32;
        let (p2, p3) = (p * p, p * p * p);
        let ln = (2. * p3 - 3. * p2 + 1.) * self.start.ln() + (p3 - 2. * p2 + p) * self.length as f32 * self.velocity + (-2. * p3 + 3. * p2) * self.target.ln();
        self.current = ln.exp();
        self.current
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn target(&self) -> f32 {
        self.target
    }
}

fn axis(level: f32, cursor: f32, size: f32) -> f32 {
    let view = size / level;
    let mut at = (cursor - cursor / size * view).min(size - view).max(0.);
    let edge = view / MOVE_REGIONS;
    if cursor - at < edge {
        at = (cursor - edge).max(0.);
    } else if at + view - cursor < edge {
        at = (cursor + edge - view).min(size - view);
    }
    at
}

/// Top left corner of the part of the screen that is shown, with the pointer at `cursor`.
pub fn source(level: f32, cursor: (f32, f32), size: (f32, f32)) -> (f32, f32) {
    (axis(level, cursor.0, size.0), axis(level, cursor.1, size.1))
}

/// Live zoom only moves its view when the pointer comes near the border of the part shown (`[left, width]`
/// per axis, in screen pixels).
pub fn follow(left: f32, width: f32, cursor: f32) -> f32 {
    let region = (width / MOVE_REGIONS).floor();
    let at = cursor - left;
    if at < region {
        left - (region - at)
    } else if at > region * (MOVE_REGIONS - 1.) {
        left + (at - region * (MOVE_REGIONS - 1.))
    } else {
        left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_double_and_halve() {
        let mut l = 2.;
        for want in [4., 8., 16.] {
            l = step(l, true);
            assert_eq!(l, want);
        }
        assert_eq!((step(1.25, true), step(256., true)), (2., 256.));
        assert_eq!((step(16., false), step(2., false), step(1.5, false), step(1.125, false), step(1., false)), (8., 1.5, 1.125, 1., 1.));
    }

    #[test]
    fn durations_match_zoomanimation() {
        // 1 * 1.1^8 = 2.14: eight steps, one done at once, 40 ms each, half as much again.
        assert_eq!(duration(1., 2., true), 420);
        assert_eq!(duration(1., 2., false), 480);
        // 2 * 0.8^4 = 0.82.
        assert_eq!(duration(2., 1., false), 240);
        assert_eq!(duration(2., 2., false), 0);
    }

    #[test]
    fn the_animation_reaches_the_target_without_going_back() {
        let mut a = Animation::still(1.);
        a.start(1., 4., 1000, 600);
        let mut last = 1.;
        for t in (1000..1300).step_by(10) {
            let l = a.sample(t);
            assert!(l >= last && l < 4., "{l}");
            last = l;
        }
        // A new step on the way goes on from where it was.
        let l = a.retarget(8., 1300, 600);
        assert!((l - a.sample(1300)).abs() < 1e-4 && l >= last);
        assert!(a.sample(1310) > l);
        assert_eq!((a.sample(2000), a.active()), (8., false));
        a.start(2., 2., 0, 100);
        assert!(!a.active());
    }

    #[test]
    fn the_pointer_stays_over_the_same_point() {
        let size = (1920., 1080.);
        let cursor = (480., 810.);
        let at = source(4., cursor, size);
        // The point under the pointer is the one shown under the pointer.
        assert_eq!(((cursor.0 - at.0) * 4., (cursor.1 - at.1) * 4.), cursor);
        assert_eq!(source(1., cursor, size), (0., 0.));
        // Near the borders the view keeps a margin around the pointer and never leaves the screen.
        for c in [(0., 0.), (1919., 1079.), (30., 1050.)] {
            let (x, y) = source(2., c, size);
            assert!((0. ..=960.).contains(&x) && (0. ..=540.).contains(&y), "{x} {y}");
        }
    }

    #[test]
    fn live_zoom_moves_only_near_the_border() {
        assert_eq!(follow(100., 800., 500.), 100.);
        assert_eq!(follow(100., 800., 150.), 50.);
        assert_eq!(follow(100., 800., 850.), 150.);
    }
}
