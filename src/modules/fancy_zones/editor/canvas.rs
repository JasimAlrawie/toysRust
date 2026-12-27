//! Editing a canvas layout: free rectangles (x, y, width, height) on a work area, in the units of
//! the layout file. Placement and snapping as in PowerToys' CanvasZone. No Win32 here.

pub type Zone = [i32; 4];
pub const MIN: (i32, i32) = (64, 72);

/// What a gesture changes along one axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    /// Left or top.
    Start,
    /// Right or bottom.
    End,
    /// Both: the zone moves.
    Both,
}

/// Adds a zone, stepped down and right from the previous new one.
pub fn add(zones: &mut Vec<Zone>, (w, h): (i32, i32)) {
    const FIRST: i32 = 100;
    let (zw, zh) = ((w as f64 * 0.4) as i32, (h as f64 * 0.4) as i32);
    let mut at = match zones.last() {
        Some(&[x, y, ..]) if x == y && x >= FIRST && (x - FIRST) % 50 == 0 => x + 50,
        _ => FIRST,
    };
    if at + zw >= w || at + zh >= h {
        at = FIRST;
    }
    zones.push([at, at, zw, zh]);
}

/// The zones of a layout made for a `from` sized area, on one of size `to`.
pub fn scale(zones: &[Zone], from: (i32, i32), to: (i32, i32)) -> Vec<Zone> {
    if from.0 <= 0 || from.1 <= 0 || from == to {
        return zones.to_vec();
    }
    let k = |v: i32, to: i32, from: i32| (v as f64 * to as f64 / from as f64) as i32;
    zones.iter().map(|z| [k(z[0], to.0, from.0), k(z[1], to.1, from.1), k(z[2], to.0, from.0), k(z[3], to.1, from.1)]).collect()
}

/// One axis of a gesture.
pub struct Drag {
    edge: Edge,
    /// Positions that attract: edges of the other zones and of the screen.
    keys: Vec<i32>,
    min: i32,
    max: i32,
    screen: i32,
    pos: i32,
}

impl Drag {
    pub fn new(zones: &[Zone], i: usize, x: bool, edge: Edge, screen: i32) -> Self {
        let (p, s, min) = if x { (0, 2, MIN.0) } else { (1, 3, MIN.1) };
        let (at, size) = (zones[i][p], zones[i][s]);
        let edges = zones.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, z)| [z[p], z[p] + z[s]]).chain([0, screen]);
        let mut keys: Vec<i32> = edges.flat_map(|k| [Some(k), (edge == Edge::Both).then(|| k - size)]).flatten().collect();
        keys.sort_unstable();
        keys.dedup();
        let (min, max, pos) = match edge {
            Edge::Start => (0, at + size - min, at),
            Edge::End => (at + min, screen, at + size),
            Edge::Both => (0, screen - size, at),
        };
        Self { edge, keys, min, max: max.max(min), screen, pos }
    }
    /// Moves by `delta` and writes the result in the zone. `magnetic` sticks to the edges nearby.
    pub fn by(&mut self, z: &mut Zone, x: bool, delta: i32, magnetic: bool) {
        let mut to = self.pos + delta;
        if magnetic {
            let reach = |i: usize| {
                let previous = if i == 0 { 0 } else { self.keys[i - 1] };
                let next = self.keys.get(i + 1).copied().unwrap_or(self.screen);
                (self.keys[i] - previous).min((next - self.keys[i]).min((0.08 * self.screen as f64) as i32)) / 2
            };
            if let Some((key, r)) = (0..self.keys.len()).map(|i| (self.keys[i], reach(i))).find(|(k, r)| (to - k).abs() <= *r) {
                to = if (to - key).abs() <= (r + 1) / 2 { key } else if to < key { to + (to - (key - r)) } else { to - (key + r - to) };
            }
        }
        self.pos = to.min(self.max).max(self.min);
        let (p, s) = if x { (0, 2) } else { (1, 3) };
        match self.edge {
            Edge::Start => (z[p], z[s]) = (self.pos, z[s] + z[p] - self.pos),
            Edge::End => z[s] = self.pos - z[p],
            Edge::Both => z[p] = self.pos,
        }
    }
}

/// An arrow key: moves the zone by `step`, or with `resize` grows (right, up) or shrinks it from both sides.
pub fn key(zones: &mut [Zone], i: usize, (dx, dy): (i32, i32), step: i32, resize: bool, screen: (i32, i32)) {
    for (x, d) in [(true, dx), (false, dy)] {
        if d == 0 {
            continue;
        }
        let screen = if x { screen.0 } else { screen.1 };
        // Up grows, like right does.
        let grow = if x { d * step } else { -d * step };
        let moves: &[(Edge, i32)] = if resize { &[(Edge::End, grow), (Edge::Start, -grow)] } else { &[(Edge::Both, d * step)] };
        for &(edge, delta) in moves {
            let mut g = Drag::new(zones, i, x, edge, screen);
            g.by(&mut zones[i], x, delta, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_zones_are_stepped_and_wrap() {
        let mut z = vec![];
        add(&mut z, (1000, 600));
        add(&mut z, (1000, 600));
        assert_eq!(z, [[100, 100, 400, 240], [150, 150, 400, 240]]);
        (0..10).for_each(|_| add(&mut z, (1000, 600)));
        assert!(z.iter().all(|z| z[1] + z[3] < 600));
        assert_eq!(scale(&[[100, 50, 200, 100]], (1000, 500), (2000, 500)), [[200, 50, 400, 100]]);
    }

    #[test]
    fn dragging_snaps_and_keeps_limits() {
        let mut z = vec![[0, 0, 300, 300], [500, 0, 300, 300]];
        let mut d = Drag::new(&z, 0, true, Edge::Both, 1000);
        // Its right edge sticks to the left one of the other zone.
        d.by(&mut z[0], true, 195, true);
        assert_eq!(z[0], [200, 0, 300, 300]);
        d.by(&mut z[0], true, 5000, false);
        assert_eq!(z[0][0], 700);
        let mut left = Drag::new(&z, 1, true, Edge::Start, 1000);
        left.by(&mut z[1], true, 1000, false);
        assert_eq!(z[1], [736, 0, 64, 300], "minimum width");
        let mut bottom = Drag::new(&z, 1, false, Edge::End, 600);
        bottom.by(&mut z[1], false, -1000, false);
        assert_eq!(z[1][3], 72);
    }

    #[test]
    fn arrows_move_and_resize() {
        let mut z = vec![[100, 100, 200, 200]];
        key(&mut z, 0, (1, 0), 10, false, (1000, 600));
        key(&mut z, 0, (0, 1), 1, false, (1000, 600));
        assert_eq!(z[0], [110, 101, 200, 200]);
        key(&mut z, 0, (1, 0), 10, true, (1000, 600));
        assert_eq!(z[0], [100, 101, 220, 200]);
        key(&mut z, 0, (0, 1), 10, true, (1000, 600));
        assert_eq!(z[0], [100, 111, 220, 180], "down shrinks");
    }
}
