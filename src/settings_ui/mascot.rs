//! The brick of the logo, alive. It is a box in 3D: turned 45 degrees and asleep it is the logo; awake it faces you.
//! Everything is a few flat paths moved by springs, so it takes no pictures and no memory, and it only paints while
//! something moves. The same drawing, line by line, is in the website's `mascot.js`.
use crate::{settings::Argb, ui::{Id, Role, Ui, gfx::*, id_of}};
use std::{cell::RefCell, collections::HashMap};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows_numerics::Vector2;

type P = (f32, f32);
/// What describes a posture, by the constants below.
type Q = [f32; 23];
const YAW: usize = 0;
const PITCH: usize = 1;
const RISE: usize = 2;
const LIDS: usize = 3;
const OPEN: usize = 4; // of the left eye, then of the right one; the same with the others that have two
const JOY: usize = 6;
const TALK: usize = 7;
const ARM: usize = 8;
const UP: usize = 10;
const FORE: usize = 12;
const LOOK_X: usize = 14;
const LOOK_Y: usize = 15;
const SQUASH: usize = 16;
const LEAN: usize = 17;
const HOP: usize = 18;
const STEP: usize = 19;
const HAT: usize = 21;
/// Its own size apart from `size`, so that the small logo grows when it wakes up.
const GROW: usize = 22;

const REST: Q = [45., 30.7, 0., 0., 0., 0., 0., 0., 0., 0., -60., -60., -80., -80., 0., 0., 0., 0., 0., 0., 0., 0., 0.];
/// Stiffness and damping of the spring that moves each one.
const SPRING: [(f32, f32); 23] = [
    (170., 21.), (170., 21.), (420., 24.), (900., 50.), (1500., 66.), (1500., 66.), (900., 50.), (700., 40.), (420., 27.), (420., 27.), (330., 24.), (330., 24.),
    (260., 15.), (260., 15.), (800., 48.), (800., 48.), (620., 24.), (300., 17.), (520., 30.), (900., 50.), (900., 50.), (380., 15.), (300., 26.),
];

const HALF: f32 = 69.3;
/// Where its feet are, in the units of the logo, whose picture goes from (20, 43) to (236, 259).
const FLOOR: f32 = 246.;
const INK: Argb = Argb::rgb(0x2A1007);
const WHITE: Argb = Argb::rgb(0xFFFFFF);

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// A number from 0 to 1 that looks random, the same for the same `n`.
fn odd(n: f32) -> f32 {
    let x = (n as f64 * 127.1 + 11.7).sin() * 43758.5453;
    (x - x.floor()) as f32
}

enum Seg {
    Line(P),
    Quad(P, P),
    Cubic(P, P, P),
}

struct Shape {
    from: P,
    rest: Vec<Seg>,
    closed: bool,
    fill: Option<Argb>,
    line: Option<(Argb, f32)>,
}

fn polygon(points: &[P], c: Argb, width: f32) -> Shape {
    Shape { from: points[0], rest: points[1..].iter().map(|p| Seg::Line(*p)).collect(), closed: true, fill: Some(c), line: Some((c, width)) }
}
fn stroke(from: P, to: Seg, c: Argb, width: f32) -> Shape {
    Shape { from, rest: vec![to], closed: false, fill: None, line: Some((c, width)) }
}
fn oval(map: impl Fn(f32, f32) -> P, x: f32, y: f32, rx: f32, ry: f32, c: Argb) -> Shape {
    const K: f32 = 0.5523;
    let m = |a: f32, b: f32| map(x + a * rx, y + b * ry);
    let rest = vec![
        Seg::Cubic(m(1., K), m(K, 1.), m(0., 1.)),
        Seg::Cubic(m(-K, 1.), m(-1., K), m(-1., 0.)),
        Seg::Cubic(m(-1., -K), m(-K, -1.), m(0., -1.)),
        Seg::Cubic(m(K, -1.), m(1., -K), m(1., 0.)),
    ];
    Shape { from: m(1., 0.), rest, closed: true, fill: Some(c), line: None }
}

/// The drawing of a posture, from the back to the front.
fn shapes(q: &Q) -> Vec<Shape> {
    let mut out = vec![];
    let (sy, cy) = q[YAW].to_radians().sin_cos();
    let (sp, cp) = q[PITCH].to_radians().sin_cos();
    let seen = (sy.abs() / 0.5).min(1.);
    let big = 1. + 0.24 * (1. - seen);
    let base = 243. - HALF * (cy + sy.abs()) * sp - 94.3 * cp;
    let (up, tilt, sx, sz) = (q[RISE] * 30., q[LEAN].to_radians(), 1. + 0.16 * q[SQUASH], 1. - 0.2 * q[SQUASH]);
    let hop = q[HOP];
    // On the floor, and on the body, which also squashes, leans and stands on the legs.
    let world = move |x: f32, y: f32| (128. + (x - 128.) * big, FLOOR + (y - FLOOR - hop) * big);
    let body = move |x: f32, y: f32| {
        let (a, b) = ((x - 128.) * sx, (y - 243.) * sz);
        world(128. + a * tilt.cos() - b * tilt.sin(), 243. - up + a * tilt.sin() + b * tilt.cos())
    };
    let at = move |x: f32, y: f32, z: f32| body(128. + (x * cy - y * sy) * (1. - (1. - seen) * 0.07 * (1. - y / HALF)), base + (x * sy + y * cy) * sp - z * cp);
    let side = if sy < 0. { -1. } else { 1. };
    let away = |x: f32| seen > 0.5 && x == side;
    if q[RISE] > 0.02 {
        let w = 74. * q[RISE].min(1.) * (1. - (hop / 90.).min(0.5));
        out.push(oval(|x, y| (128. + (x - 128.) * big, FLOOR + (y - FLOOR) * big), 128., 245., w, 6., INK.alpha(0.16)));
        for (i, x) in [-1f32, 1.].into_iter().enumerate() {
            let c = Argb::rgb(if away(x) { 0x7E280F } else { 0xA83A17 });
            let (fx, fy) = (128. + x * 32., 237. - q[STEP + i]);
            out.push(stroke(body(fx, 225.), Seg::Line(world(fx, fy - 4.)), c, 21. * big));
            out.push(stroke(world(fx - 10., fy), Seg::Line(world(fx + 10., fy)), c, 18. * big));
        }
    }
    let wide = HALF * (cy + sy.abs());
    for (i, x) in [-1f32, 1.].into_iter().enumerate() {
        let o = q[ARM + i];
        if o <= 0.03 {
            continue;
        }
        let c = Argb::rgb(if away(x) { 0x7E280F } else { 0xC44A1E });
        let (u, f, r, l) = (q[UP + i].to_radians(), q[FORE + i].to_radians(), 32. * o * big, 38. * o * big);
        let s = body(128. + x * (wide - 4.), base + 54. * cp);
        let e = (s.0 + x * u.cos() * r, s.1 - u.sin() * r);
        let h = (e.0 + x * f.cos() * l, e.1 - f.sin() * l);
        out.push(stroke(s, Seg::Quad(e, h), c, 15. * (o * 2.).min(1.) * big));
        let hand = 13. * (o * 1.6).min(1.) * big;
        out.push(oval(|a, b| (a, b), h.0, h.1, hand, hand, c));
    }
    let (top, low, soft, gap) = (-mix(11.8, 16.3, seen), -94.3, 5. * (1. - seen), 8.5 * seen);
    if sy.abs() * 2. * HALF > 12. {
        let (x, y) = (HALF * side, HALF - 6. / sy.abs());
        out.push(polygon(&[at(x, -HALF, -16.3), at(x, y, -16.3), at(x, y, low), at(x, -HALF, low)], Argb::rgb(0xA83A17), 12. * big));
    }
    let a = -HALF + if side < 0. { gap } else { 0. } + soft;
    let b = HALF - if side > 0. { gap } else { 0. } - soft;
    out.push(polygon(&[at(-HALF, -HALF, 0.), at(HALF, -HALF, 0.), at(HALF, HALF, 0.), at(-HALF, HALF, 0.)], Argb::rgb(0xFFB066), 12. * big));
    out.push(polygon(&[at(a, HALF, top - soft), at(b, HALF, top - soft), at(b, HALF, low + soft), at(a, HALF, low + soft)], Argb::rgb(0xE8622F), (12. + 2. * soft) * big));
    // The stud on top, a little loose: it jumps when the rest stops.
    let (c, k) = (base - 15.7 * sp, 0.5523);
    let (h, ry) = (c - 30.2 * cp - q[HAT], 46. * sp);
    let rest = vec![
        Seg::Line(body(82., c)),
        Seg::Cubic(body(82., c + ry * k), body(128. - 46. * k, c + ry), body(128., c + ry)),
        Seg::Cubic(body(128. + 46. * k, c + ry), body(174., c + ry * k), body(174., c)),
        Seg::Line(body(174., h)),
    ];
    out.push(Shape { from: body(82., h), rest, closed: true, fill: Some(Argb::rgb(0xD9793C)), line: None });
    out.push(oval(body, 128., h, 46., ry, Argb::rgb(0xFFD3A1)));
    let lids = q[LIDS];
    if lids <= 0.03 {
        return out;
    }
    let face = move |x: f32, y: f32| at((a + b) / 2. + x, HALF, top - 32. - y);
    let (joy, widest) = (q[JOY], q[OPEN].max(q[OPEN + 1]).max(q[JOY]).clamp(0., 1.));
    for (i, x) in [-27f32, 27.].into_iter().enumerate() {
        let open = q[OPEN + i].clamp(0., 1.15) * (1. - joy);
        if open > 0.14 {
            let eye = move |u: f32, v: f32| face(x + u, v - 6.);
            let (lx, ly) = (q[LOOK_X] * 6., q[LOOK_Y] * 6. * open);
            out.push(oval(eye, 0., 0., 15.5 * lids, 18.5 * open, WHITE));
            out.push(oval(eye, lx, ly, 9.5, 12. * open, INK));
            out.push(oval(eye, lx + 3.5, ly - 5. * open, 3.6, 3.6 * open.min(1.), WHITE));
        } else {
            let w = 12. * lids;
            out.push(stroke(face(x - w, -4.), Seg::Quad(face(x, -4. + mix(9., -15., joy)), face(x + w, -4.)), INK, 6. * big));
        }
    }
    let (t, w) = (q[TALK], mix(5., 15., widest) * lids);
    if t > 0.12 {
        let m = 17. + 21. * t;
        let rest = vec![Seg::Quad(face(0., 20.), face(w, 17.)), Seg::Cubic(face(w, mix(17., m, 0.67)), face(w * 0.67, m), face(0., m)), Seg::Cubic(face(-w * 0.67, m), face(-w, mix(17., m, 0.67)), face(-w, 17.))];
        out.push(Shape { from: face(-w, 17.), rest, closed: true, fill: Some(INK), line: None });
        out.push(oval(face, 0., 17. + 16.5 * t, w * 0.5, 4. * t, Argb::rgb(0xFF8E7A)));
    } else {
        out.push(stroke(face(-w, 19.), Seg::Quad(face(0., 30.), face(w, 19.)), INK, 5.5 * big));
    }
    for x in [-51., 51.] {
        out.push(oval(face, x, 15., 8. * widest, 5.5 * widest, Argb::rgb(0xFF9A6B)));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pose {
    Idle,
    /// Points at something: to its left (-1) or right (1), and how many degrees upwards.
    Point(f32, f32),
    /// Jumps for joy three times, and then waits.
    Joy,
}

pub struct Mascot {
    awake: bool,
    pose: Pose,
    /// Turned as the logo instead of facing you.
    corner: bool,
    /// Seconds since it woke up or hid, since the pose, and since anything asked for its attention.
    t: f32,
    p: f32,
    calm: f32,
    /// Seconds it goes on talking.
    say: f32,
    /// Where it looks, from -1 to 1 each way; by itself if None.
    pub look: Option<P>,
    q: Q,
    v: Q,
    last: f64,
}

impl Mascot {
    pub fn new(corner: bool) -> Self {
        Self { awake: false, pose: Pose::Idle, corner, t: 9., p: 0., calm: 0., say: 0., look: None, q: REST, v: [0.; 23], last: 0. }
    }
    /// `quick` skips the drowsy part.
    pub fn wake(&mut self, quick: bool) {
        if !self.awake {
            self.awake = true;
            self.calm = 0.;
            self.t = if self.q[RISE] > 0.5 { 1.5 } else if quick { 0.96 } else { 0. };
        }
    }
    /// Crouches, closes its eyes and is the logo again.
    pub fn hide(&mut self) {
        if self.awake {
            (self.awake, self.pose, self.t) = (false, Pose::Idle, 0.);
        }
    }
    pub fn act(&mut self, pose: Pose) {
        self.wake(true);
        (self.pose, self.p, self.calm) = (pose, 0., 0.);
        if self.t > 1.5 && pose != Pose::Idle {
            self.t = self.t.max(3.6);
        }
    }
    pub fn talk(&mut self, seconds: f32) {
        self.say = seconds;
    }
    pub fn asleep(&self) -> bool {
        !self.awake && self.t > 1.8
    }
    pub fn awake(&self) -> bool {
        self.awake
    }

    /// What it wants at this moment. The springs do the moving, so it can change its mind anywhere.
    fn aim(&self) -> Q {
        let t = self.t;
        let mut q = REST;
        (q[LIDS], q[OPEN], q[OPEN + 1]) = (1., 1., 1.);
        let mut set = |values: &[(usize, f32)]| {
            values.iter().for_each(|(i, v)| q[*i] = *v);
            q
        };
        const L: usize = 0;
        const R: usize = 1;
        if !self.awake {
            if t < 0.14 && self.q[RISE] > 0.4 {
                return set(&[(YAW, self.q[YAW]), (PITCH, self.q[PITCH]), (RISE, 1.1), (SQUASH, -0.25), (LOOK_Y, 0.9), (ARM + L, 0.8), (ARM + R, 0.8), (UP + L, 30.), (UP + R, 30.), (GROW, 1.)]);
            }
            if t < 0.36 {
                return set(&[(SQUASH, 0.5), (OPEN + L, 0.5), (OPEN + R, 0.5)]);
            }
            return set(&[(OPEN + L, 0.), (OPEN + R, 0.), (LIDS, if t > 0.75 { 0. } else { 1. })]);
        }
        set(&[(GROW, 1.)]);
        match t {
            // Something stirs inside; then one eye first, and the other; it blinks twice and gathers strength.
            _ if t < 0.28 => return set(&[(LIDS, 0.), (OPEN + L, 0.), (OPEN + R, 0.), (LEAN, 5. * (t * 45.).sin() * (1. - t * 2.5)), (HAT, 5.)]),
            _ if t < 0.52 => return set(&[(OPEN + L, 0.), (OPEN + R, 0.7), (LOOK_X, -0.9), (LOOK_Y, 0.2)]),
            _ if t < 0.74 => return set(&[(OPEN + L, 0.75), (LOOK_X, 0.9), (LEAN, -2.)]),
            _ if t < 0.81 || t > 0.89 && t < 0.96 => return set(&[(OPEN + L, 0.), (OPEN + R, 0.)]),
            _ if t < 0.96 => return set(&[]),
            _ if t < 1.14 => return set(&[(SQUASH, 0.75), (LOOK_Y, -0.9), (OPEN + L, 1.1), (OPEN + R, 1.1)]),
            _ => {}
        }
        let (yaw, pitch) = if self.corner { (45., 30.7) } else { (0., 15.) };
        set(&[(RISE, 1.), (YAW, yaw), (PITCH, pitch), (ARM + L, 1.), (ARM + R, 1.), (UP + L, -48.), (UP + R, -48.)]);
        if t < 1.36 {
            // Jumps, turning in the air, and lands.
            return set(&[(HOP, 46.), (SQUASH, -0.6), (UP + L, 45.), (UP + R, 45.), (OPEN + L, 1.1), (OPEN + R, 1.1), (TALK, 0.7)]);
        }
        if t < 1.5 {
            return set(&[(SQUASH, 0.55), (UP + L, -10.), (UP + R, -10.)]);
        }
        // Alive while it waits: breathes, looks around, blinks, and has its little ways. Left alone it only blinks.
        let still = self.resting();
        let breath = if still { 0. } else { (t * 2.7).sin() };
        q[RISE] += 0.045 * breath;
        q[SQUASH] += 0.05 * breath;
        q[UP] += 4. * breath;
        q[UP + 1] += 4. * breath;
        q[LEAN] += if still { 0. } else { 1.2 * (t * 1.1).sin() };
        let n = (t / 1.45).floor();
        (q[LOOK_X], q[LOOK_Y]) = self.look.unwrap_or(if still || odd(n) < 0.5 { (0., 0.) } else { (odd(n + 0.3) * 1.8 - 0.9, odd(n + 0.6) * 1.2 - 0.7) });
        let blink = t % BLINK;
        if blink < 0.1 || odd((t / BLINK).floor()) > 0.6 && blink > 0.2 && blink < 0.3 {
            (q[OPEN], q[OPEN + 1]) = (0., 0.);
        }
        let (p, k, u) = (self.p, (t / 6.2).floor(), t % 6.2);
        match self.pose {
            Pose::Point(s, height) => {
                let arm = (s > 0.) as usize;
                if p < 0.16 {
                    (q[LEAN], q[SQUASH], q[ARM + arm], q[LOOK_X]) = (-7. * s, 0.3, 0.45, s);
                    return q;
                }
                let nudge = if !still && p % 1.7 < 0.22 { 1. } else { 0. };
                (q[UP + arm], q[ARM + arm], q[LEAN]) = (4. + height, 1.05 + 0.2 * nudge, (5. + 3. * nudge) * s);
                if self.look.is_none() {
                    (q[LOOK_X], q[LOOK_Y]) = if p % 3.4 < 1.9 && !still { (s, 0.1 - height / 60.) } else { (0., 0.) };
                }
            }
            Pose::Joy if p < 1.75 => {
                let h = p % 0.58;
                (q[JOY], q[TALK]) = (1., 1.);
                (q[UP], q[UP + 1]) = if h < 0.1 { (20., 20.) } else { (72., 72.) };
                (q[HOP], q[SQUASH]) = if h < 0.1 { (0., 0.7) } else if h < 0.34 { (44., -0.45) } else { (0., 0.35) };
                q[LEAN] = if (p / 0.58) as i32 % 2 == 1 { 5. } else { -5. };
            }
            _ if t > 1.6 && t < 3.5 => {
                // Waves from the elbow, with the whole body.
                let (arm, foot, s) = if self.corner { (0, 1, -1.) } else { (1, 0, 1.) };
                let w = t - 1.6;
                (q[UP + arm], q[FORE + arm]) = (28., 66. + 40. * (w * 13.5).sin());
                q[LEAN] = (3. * (w * 6.75).sin() - 5.) * s;
                q[TALK] = 0.55 + 0.45 * (t * 11.).sin();
                q[JOY] = if t > 2.3 && t < 3. { 1. } else { 0. };
                q[STEP + foot] = (w * 6.75).sin().max(0.) * 5.;
            }
            _ if u < 1. && k > 0. && !still => match (odd(k) * 3.) as i32 {
                0 => {
                    let (hop, squash, arms) = if u < 0.14 { (0., 0.5, -48.) } else if u < 0.34 { (20., -0.3, 20.) } else if u < 0.46 { (0., 0.3, -48.) } else { (0., 0., -48.) };
                    (q[HOP], q[SQUASH], q[UP], q[UP + 1]) = (hop, squash, arms, arms);
                }
                // Wonders, or taps a foot.
                1 => (q[LEAN], q[LOOK_X], q[LOOK_Y]) = (9., 0.7, -0.6),
                _ => q[STEP + 1] = (u * 19.).sin().max(0.) * 8.,
            },
            _ => {}
        }
        if self.say > 0. {
            q[TALK] = q[TALK].max(0.3 + 0.35 * (t * 17.).sin() + 0.25 * (t * 9.3).sin());
        }
        q
    }
    /// Nothing has happened for a while.
    fn resting(&self) -> bool {
        self.calm > 12.
    }

    fn step(&mut self, dt: f32) {
        self.t += dt;
        self.say = (self.say - dt).max(0.);
        self.calm += dt;
        if self.t > 1.5 {
            self.p += dt;
        }
        let mut a = self.aim();
        let (q, v) = (&mut self.q, &mut self.v);
        let was = q[RISE] * 30. + q[HOP];
        for i in 0..2 {
            // The forearm follows the arm, late.
            if a[FORE + i] == REST[FORE + i] {
                a[FORE + i] = a[UP + i] - 14.;
            }
        }
        for i in 0..q.len() {
            let (stiff, damp) = SPRING[i];
            v[i] += ((a[i] - q[i]) * stiff - v[i] * damp) * dt;
            q[i] += v[i] * dt;
        }
        v[HAT] -= (q[RISE] * 30. + q[HOP] - was) * 0.55;
        if q[HAT] < -5. {
            (q[HAT], v[HAT]) = (-5., v[HAT].abs() * 0.4);
        }
        if q[HOP] < 0. {
            (q[HOP], v[HOP]) = (0., 0.);
        }
        q[SQUASH] = q[SQUASH].clamp(-0.8, 1.);
        if self.asleep() {
            (self.q, self.v) = (REST, [0.; 23]);
        }
    }

    /// Lets the time pass until now and asks to be painted again when it must.
    pub fn live(&mut self, ui: &mut Ui) {
        let gone = ((ui.now - self.last) / 1000.) as f32;
        self.last = ui.now;
        if !ui.motion {
            // Without animations it goes from one posture to the other.
            self.t = if self.awake { 4.4 } else { 9. };
            (self.p, self.calm, self.say) = (1., 99., 0.);
            self.q = self.aim();
            for i in 0..2 {
                self.q[FORE + i] = self.q[UP + i] - 14.;
            }
            return;
        }
        if self.asleep() {
            return;
        }
        // What it slept through is not made up for.
        if gone > 0.1 && self.resting() {
            self.t += gone - 0.1;
        }
        const STEP: f32 = 1. / 240.;
        for _ in 0..(gone.clamp(0., 0.1) / STEP).round() as usize {
            self.step(STEP);
        }
        let moving = self.v.iter().zip(SPRING).any(|(v, s)| v.abs() > s.0 * 0.0004);
        let acting = !self.awake || self.t < 3.7 || matches!(self.pose, Pose::Joy) && self.p < 2.5 || matches!(self.pose, Pose::Point(..)) && self.p < 0.8;
        ui.wake_at(match () {
            // As often as a screen shows, not as often as it can.
            _ if acting => ui.now + 15.,
            _ if self.resting() && !moving => ui.now + ((BLINK - self.t % BLINK) as f64 * 1000.).max(16.),
            // Breathing needs no more than this.
            _ => ui.now + 33.,
        });
    }

    /// Draws it as the logo of that `size` centred at `cx` that stands on `floor`.
    pub fn draw(&self, ui: &mut Ui, size: f32, cx: f32, floor: f32) {
        let s = size / 216.;
        let shapes = shapes(&self.q);
        let to = move |p: P| Vector2 { x: cx + (p.0 - 128.) * s, y: floor + (p.1 - FLOOR) * s };
        // With the arms up it is larger than the logo.
        let bounds = rect(cx - size, floor - size * 1.7, size * 2., size * 1.8);
        let look = (self.q.map(f32::to_bits), [size, cx, floor].map(f32::to_bits));
        ui.custom_as(bounds, look, move |ctx| unsafe {
            let factory = ctx.GetFactory()?;
            let round = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10., ..Default::default() };
            let style = factory.CreateStrokeStyle(&round, None)?;
            let brush = |c: Argb| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: c.r as f32 / 255., g: c.g as f32 / 255., b: c.b as f32 / 255., a: c.a as f32 / 255. }, None);
            for shape in &shapes {
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(to(shape.from), if shape.fill.is_some() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                for seg in &shape.rest {
                    match *seg {
                        Seg::Line(p) => sink.AddLine(to(p)),
                        Seg::Quad(a, p) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: to(a), point2: to(p) }),
                        Seg::Cubic(a, b, p) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: to(a), point2: to(b), point3: to(p) }),
                    }
                }
                sink.EndFigure(if shape.closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close()?;
                if let Some(c) = shape.fill {
                    ctx.FillGeometry(&path, &brush(c)?, None);
                }
                if let Some((c, w)) = shape.line {
                    ctx.DrawGeometry(&path, &brush(c)?, w * s, &style);
                }
            }
            Ok(())
        });
    }
}

const BLINK: f32 = 2.9;

/// The logo of a title bar: under the pointer it wakes up, grows a little and waves; a click makes it jump.
pub fn logo(ui: &mut Ui, id: Id, size: f32, cx: f32, cy: f32) {
    thread_local!(static ALIVE: RefCell<HashMap<Id, Mascot>> = RefCell::default());
    let r = rect(cx - size / 2., cy - size / 2., size, size);
    ui.label = Default::default();
    let id = id_of(id, "logo");
    let st = ui.node(id, r.inset(-6., -8.), Role::Handle, "", true, 0);
    ALIVE.with_borrow_mut(|all| {
        let m = all.entry(id).or_insert_with(|| Mascot::new(true));
        if ui.clicked(id) {
            m.act(Pose::Joy);
        } else if st.hover {
            m.wake(false);
        } else if m.t > 3.6 || !ui.motion {
            // It finishes its greeting.
            m.hide();
        }
        m.live(ui);
        if m.asleep() {
            super::logo(ui, size, cx, cy);
        } else {
            let grown = size * (1. + 0.6 * m.q[GROW].max(0.));
            m.draw(ui, grown, cx, cy + size * (FLOOR - 151.) / 216. + (grown - size) * 0.25);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Theme;

    fn run(m: &mut Mascot, ui: &mut Ui, seconds: f32) {
        for _ in 0..(seconds * 60.) as usize {
            ui.now += 1000. / 60.;
            m.live(ui);
            assert!(m.q.iter().all(|v| v.is_finite() && v.abs() < 200.), "{:?}", m.q);
        }
    }

    #[test]
    fn it_wakes_up_waits_without_painting_and_goes_back_to_be_the_logo() {
        let mut ui = Ui::new(Theme::plain(true, Argb::rgb(0x4CC2FF))).unwrap();
        ui.now = 1000.;
        let mut m = Mascot::new(false);
        run(&mut m, &mut ui, 0.5);
        assert!(m.asleep() && ui.next_paint().is_none(), "asleep it costs nothing");
        m.wake(false);
        run(&mut m, &mut ui, 2.);
        assert!(m.q[RISE] > 0.8 && m.q[YAW].abs() < 5. && m.q[LIDS] > 0.9);
        m.act(Pose::Point(1., 30.));
        run(&mut m, &mut ui, 1.);
        assert!(m.q[UP + 1] > 20.);
        m.act(Pose::Joy);
        run(&mut m, &mut ui, 14.4);
        assert!(m.resting());
        m.hide();
        run(&mut m, &mut ui, 2.);
        assert!(m.asleep() && m.q == REST);
        // Without animations it changes at once, and never asks to paint.
        ui.motion = false;
        m.wake(false);
        m.live(&mut ui);
        assert!(m.q[RISE] == 1. && m.q[OPEN] == 1.);
        m.hide();
        m.live(&mut ui);
        assert!(m.asleep());
    }
}
