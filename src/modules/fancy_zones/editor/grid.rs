//! Editing a grid layout: PowerToys' GridData and MagneticSnap. No Win32 here.
use crate::zones::Rect;

/// The sum of the row and of the column sizes.
pub const FULL: i32 = 10_000;

/// Equal numbers in neighbouring cells form one zone.
#[derive(Clone, PartialEq, Debug)]
pub struct Grid {
    pub rows: Vec<i32>,
    pub columns: Vec<i32>,
    pub map: Vec<Vec<i32>>,
}

/// An edge that can be dragged, with the zones at each side of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Resizer {
    /// Lies flat: it moves up and down.
    pub horizontal: bool,
    /// Above or to the left.
    pub before: Vec<usize>,
    pub after: Vec<usize>,
}

pub fn sums(parts: &[i32]) -> Vec<i32> {
    std::iter::once(0).chain(parts.iter().scan(0i32, |s, p| { *s = s.saturating_add(*p); Some(*s) })).collect()
}

impl Grid {
    pub fn single() -> Self {
        Self { rows: vec![FULL], columns: vec![FULL], map: vec![vec![0]] }
    }
    /// Zones by number, in units of `FULL`. None if this is not a grid of rectangles.
    pub fn zones(&self) -> Option<Vec<Rect>> {
        let (rows, columns) = (self.rows.len(), self.columns.len());
        let (ys, xs) = (sums(&self.rows), sums(&self.columns));
        let sized = |p: &[i32], s: &[i32]| !p.is_empty() && p.iter().all(|v| *v > 0) && s.last() == Some(&FULL);
        if !sized(&self.rows, &ys) || !sized(&self.columns, &xs) || self.map.len() != rows || self.map.iter().any(|r| r.len() != columns) {
            return None;
        }
        let count = usize::try_from(*self.map.iter().flatten().max()?).ok()? + 1;
        if count > rows * columns {
            return None;
        }
        // First and last row and column of each zone, and how many cells it has.
        let mut at = vec![(rows, 0, columns, 0, 0); count];
        for (r, line) in self.map.iter().enumerate() {
            for (c, z) in line.iter().enumerate() {
                let z = at.get_mut(usize::try_from(*z).ok()?)?;
                *z = (z.0.min(r), z.1.max(r), z.2.min(c), z.3.max(c), z.4 + 1);
            }
        }
        at.into_iter().map(|(top, bottom, left, right, n)| (n > 0 && n == (bottom + 1 - top) * (right + 1 - left)).then(|| Rect::new(xs[left], ys[top], xs[right + 1], ys[bottom + 1]))).collect()
    }
    fn from_zones(zones: &[Rect]) -> Self {
        let cuts = |ends: fn(&Rect) -> [i32; 2]| {
            let mut v: Vec<i32> = zones.iter().flat_map(ends).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let (xs, ys) = (cuts(|z| [z.left, z.right]), cuts(|z| [z.top, z.bottom]));
        let at = |v: &[i32], x: i32| v.binary_search(&x).unwrap_or(0);
        let mut map = vec![vec![0; xs.len() - 1]; ys.len() - 1];
        for (i, z) in zones.iter().enumerate() {
            for line in &mut map[at(&ys, z.top)..at(&ys, z.bottom)] {
                line[at(&xs, z.left)..at(&xs, z.right)].fill(i as i32);
            }
        }
        let parts = |v: &[i32]| v.windows(2).map(|w| w[1] - w[0]).collect();
        Self { rows: parts(&ys), columns: parts(&xs), map }
    }
    pub fn resizers(&self) -> Vec<Resizer> {
        let mut all = vec![];
        for horizontal in [true, false] {
            let (lines, cells) = if horizontal { (self.rows.len(), self.columns.len()) } else { (self.columns.len(), self.rows.len()) };
            let zone = |line: usize, cell: usize| if horizontal { self.map[line][cell] } else { self.map[cell][line] } as usize;
            for line in 1..lines {
                let edge = |cell| zone(line - 1, cell) != zone(line, cell);
                let mut start = 0;
                while start < cells {
                    let end = (start..cells).find(|c| !edge(*c)).unwrap_or(cells);
                    if end > start {
                        let side = |line| {
                            let mut v: Vec<usize> = (start..end).map(|c| zone(line, c)).collect();
                            v.dedup();
                            v
                        };
                        all.push(Resizer { horizontal, before: side(line - 1), after: side(line) });
                    }
                    start = end + 1;
                }
            }
        }
        all
    }
    /// Cuts a zone at `at`, leaving both parts at least `min` big. `horizontal`: with a flat line.
    pub fn split(&mut self, zone: usize, at: i32, horizontal: bool, min: (i32, i32)) -> bool {
        let Some(mut zones) = self.zones() else { return false };
        let Some(&z) = zones.get(zone) else { return false };
        let (low, high, min) = if horizontal { (z.top, z.bottom, min.1) } else { (z.left, z.right, min.0) };
        if at < low.saturating_add(min) || at > high - min {
            return false;
        }
        let (mut a, mut b) = (z, z);
        if horizontal {
            (a.bottom, b.top) = (at, at);
        } else {
            (a.right, b.left) = (at, at);
        }
        zones[zone] = a;
        zones.insert(zone + 1, b);
        *self = Self::from_zones(&zones);
        true
    }
    /// Moves a resizer by `delta`, unless some zone would get smaller than `min`.
    pub fn drag(&mut self, resizer: usize, delta: i32, min: (i32, i32)) -> bool {
        let (Some(mut zones), Some(r)) = (self.zones(), self.resizers().into_iter().nth(resizer)) else { return false };
        let size = |z: &Rect| if r.horizontal { z.height() } else { z.width() };
        let min = if r.horizontal { min.1 } else { min.0 };
        if r.after.iter().any(|z| size(&zones[*z]) - delta < min) || r.before.iter().any(|z| size(&zones[*z]) + delta < min) {
            return false;
        }
        for z in &r.after {
            if r.horizontal { zones[*z].top += delta } else { zones[*z].left += delta }
        }
        for z in &r.before {
            if r.horizontal { zones[*z].bottom += delta } else { zones[*z].right += delta }
        }
        *self = Self::from_zones(&zones);
        true
    }
    /// The zones that merging `chosen` takes with it, so that the result is a rectangle; and that rectangle.
    pub fn closure(&self, chosen: &[usize]) -> (Vec<usize>, Rect) {
        let zones = self.zones().unwrap_or_default();
        let Some(mut all) = chosen.iter().filter_map(|z| zones.get(*z).copied()).reduce(|a, b| a.union(&b)) else { return (vec![], Rect::default()) };
        let inside = |all: &Rect, z: &Rect| all.left <= z.left && z.right <= all.right && all.top <= z.top && z.bottom <= all.bottom;
        while let Some(cut) = zones.iter().find(|z| !inside(&all, z) && z.left < all.right && all.left < z.right && z.top < all.bottom && all.top < z.bottom) {
            all = all.union(cut);
        }
        ((0..zones.len()).filter(|z| inside(&all, &zones[*z])).collect(), all)
    }
    pub fn merge(&mut self, chosen: &[usize]) -> bool {
        let (taken, all) = self.closure(chosen);
        if taken.len() < 2 {
            return false;
        }
        let mut zones: Vec<Rect> = self.zones().unwrap_or_default().into_iter().enumerate().filter(|(i, _)| !taken.contains(i)).map(|z| z.1).collect();
        zones.insert(taken[0], all);
        *self = Self::from_zones(&zones);
        true
    }
}

/// A position along `size` pixels, in units of `FULL` between `low` and `high`, attracted by the
/// `keys` in between. Also says whether it sticks to one.
pub fn snap(keys: &[i32], size: f64, pixel: f64, low: i32, high: i32) -> (i32, bool) {
    const REACH: i32 = FULL / 12;
    let keys: Vec<i32> = keys.iter().copied().filter(|k| low < *k && *k < high).collect();
    // Half of the room to the nearest neighbour.
    let zone = |i: usize| {
        let previous = if i == 0 { low } else { keys[i - 1] };
        let next = keys.get(i + 1).copied().unwrap_or(high);
        (keys[i] - previous).min((next - keys[i]).min(REACH)) / 2
    };
    let at = ((pixel / size * FULL as f64).round_ties_even() as i32).clamp(low, high);
    let Some((key, reach)) = (0..keys.len()).map(|i| (keys[i], zone(i))).find(|(k, reach)| (at - k).abs() <= *reach) else { return (at, false) };
    // Stuck in the middle, and faster around it to make up for that.
    if (at - key).abs() <= (reach + 1) / 2 {
        (key.clamp(low, high), true)
    } else {
        let free = if at < key { at + (at - (key - reach)) } else { at - (key + reach - at) };
        (free.clamp(low, high), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Random editing sessions recorded from PowerToys' own GridData.cs (oracle/grid).
    #[test]
    fn matches_powertoys() {
        let ints = |v: &Value| v.as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as i32).collect::<Vec<_>>();
        let indices = |v: &Value| ints(v).into_iter().map(|v| v as usize).collect::<Vec<_>>();
        let mut steps = 0;
        for line in include_str!("../../../../tests/data/grid.jsonl").lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            let min = (ints(&v["min"])[0], ints(&v["min"])[1]);
            let mut g = Grid::single();
            for s in v["steps"].as_array().unwrap() {
                let (op, want) = (&s["op"], &s["grid"]);
                let n = |i: usize| op[i].as_i64().unwrap() as i32;
                match op[0].as_str().unwrap() {
                    "split" => _ = g.split(n(1) as usize, n(2), op[3].as_bool().unwrap(), min),
                    "drag" => _ = g.drag(n(1) as usize, n(2), min),
                    _ => {
                        assert_eq!(g.closure(&indices(&op[1])).0, indices(&op[2]), "{op}");
                        g.merge(&indices(&op[1]));
                    }
                }
                let map: Vec<Vec<i32>> = want["map"].as_array().unwrap().iter().map(ints).collect();
                assert_eq!(g, Grid { rows: ints(&want["rows"]), columns: ints(&want["columns"]), map }, "{op}");
                let resizers: Vec<Resizer> = want["resizers"].as_array().unwrap().iter().map(|r| Resizer { horizontal: r[0].as_bool().unwrap(), before: indices(&r[1]), after: indices(&r[2]) }).collect();
                assert_eq!(g.resizers(), resizers, "{op}");
                steps += 1;
            }
            let keys = ints(&v["keys"]);
            for p in v["points"].as_array().unwrap() {
                let n = |i: usize| p[i].as_i64().unwrap() as i32;
                assert_eq!(snap(&keys, 1920., p[0].as_f64().unwrap(), n(1), n(2)), (n(3), p[4].as_bool().unwrap()), "{p}");
            }
        }
        assert!(steps > 1000);
    }

    #[test]
    fn rejects_what_is_not_a_grid() {
        let broken = |map| Grid { rows: vec![5000, 5000], columns: vec![5000, 5000], map }.zones();
        assert!(broken(vec![vec![0, 1], vec![1, 0]]).is_none());
        assert!(broken(vec![vec![0, 2], vec![0, 2]]).is_none(), "a number is missing");
        assert!(Grid { rows: vec![4000], columns: vec![FULL], map: vec![vec![0]] }.zones().is_none());
        assert_eq!(broken(vec![vec![0, 0], vec![1, 2]]).map(|z| z.len()), Some(3));
    }
}
