//! The machines known (`MachinePool`), their layout (the matrix) and where the pointer goes when it
//! leaves a screen (`MoveToMyNeighbourIfNeeded`, `MachineStuff.cs`).
use super::wire::{ALL, NONE};

pub const MAX_MACHINE: usize = 4;
/// Milliseconds a machine is remembered as alive without hearing from it.
pub const HEARTBEAT_TIMEOUT: u64 = 1_500_000;
const SKIP_PIXELS: i32 = 1;
const JUMP_PIXELS: i32 = 2;

pub fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

#[derive(Clone, PartialEq, Debug)]
pub struct Machine {
    pub name: String,
    pub id: u32,
    pub time: u64,
}

#[derive(Default)]
pub struct Pool(pub Vec<Machine>);

impl Pool {
    /// `name:id,name:id,:,:`, as the `MachinePool` setting.
    pub fn parse(s: &str) -> Self {
        let mut pool = Self::default();
        for (name, id) in s.split(',').filter_map(|m| m.split_once(':')) {
            if !name.trim().is_empty() && pool.0.len() < MAX_MACHINE && pool.find(name).is_none() {
                pool.0.push(Machine { name: name.trim().into(), id: id.trim().parse().unwrap_or(NONE), time: 0 });
            }
        }
        pool
    }
    pub fn serialize(&self) -> String {
        let mut parts: Vec<String> = self.0.iter().map(|m| format!("{}:{}", m.name, m.id)).collect();
        parts.resize(MAX_MACHINE, ":".into());
        parts.join(",")
    }
    pub fn find(&self, name: &str) -> Option<&Machine> {
        self.0.iter().find(|m| same(&m.name, name))
    }
    pub fn id_of(&self, name: &str) -> u32 {
        self.find(name).map_or(NONE, |m| m.id)
    }
    pub fn name_of(&self, id: u32) -> Option<&str> {
        self.0.iter().find(|m| m.id == id && id != NONE).map(|m| m.name.as_str())
    }
    /// Adds a machine, making room by forgetting one that is not in the matrix.
    pub fn learn(&mut self, name: &str, matrix: &[String]) -> bool {
        if name.trim().is_empty() || self.find(name).is_some() {
            return false;
        }
        if self.0.len() >= MAX_MACHINE {
            match self.0.iter().position(|m| !in_matrix(matrix, &m.name)) {
                Some(i) => self.0.remove(i),
                None => return false,
            };
        }
        self.0.push(Machine { name: name.trim().into(), id: NONE, time: 0 });
        true
    }
    /// The id now belongs to that name and to no other.
    pub fn set_id(&mut self, name: &str, id: u32, now: u64) {
        for m in &mut self.0 {
            if same(&m.name, name) {
                (m.id, m.time) = (id, now);
            } else if m.id == id {
                (m.id, m.time) = (NONE, now);
            }
        }
    }
    pub fn alive(m: &Machine, now: u64, connected: impl Fn(u32) -> bool) -> bool {
        m.id != NONE && (now.saturating_sub(m.time) <= HEARTBEAT_TIMEOUT || connected(m.id))
    }
}

pub fn in_matrix(matrix: &[String], name: &str) -> bool {
    !name.trim().is_empty() && matrix.iter().any(|m| !m.trim().is_empty() && same(m, name))
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(1)
    }
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(1)
    }
    pub fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }
    /// A pixel of this area as 0..65535 (`ConvertToUniversalValue`).
    pub fn universal(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let scale = |v: i32, from: i32, size: i32| (i64::from(v - from) * 65535 / i64::from(size)) as i32;
        (scale(x, self.left, self.width()), scale(y, self.top, self.height()))
    }
}

#[derive(Clone, Default, Debug)]
pub struct Screens {
    pub primary: Area,
    /// The whole virtual desktop.
    pub desktop: Area,
    pub monitors: Vec<Area>,
}

impl Screens {
    /// Within 100 pixels of a corner of some monitor.
    pub fn at_corner(&self, (x, y): (i32, i32)) -> bool {
        self.monitors.iter().any(|m| [m.left, m.right].iter().any(|cx| (cx - x).abs() < 100) && [m.top, m.bottom].iter().any(|cy| (cy - y).abs() < 100))
    }
}

#[derive(Clone, Copy)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

/// The name on that side of `current`. `matrix` is `[0 1 2 3]` in one row, or `[0 1 / 2 3]` in two.
/// In one row, the empty places (machines that are not connected) are skipped.
pub fn neighbour<'a>(matrix: &'a [String; MAX_MACHINE], current: &str, side: Side, one_row: bool, circle: bool) -> Option<&'a str> {
    let at = matrix.iter().position(|m| !m.is_empty() && same(m, current))?;
    let taken = |i: usize| Some(matrix[i].as_str()).filter(|m| !m.is_empty());
    if one_row {
        let ahead: Vec<usize> = match side {
            Side::Right => (at + 1..MAX_MACHINE).chain(0..if circle { at } else { 0 }).collect(),
            Side::Left => (0..at).rev().chain((at + 1..if circle { MAX_MACHINE } else { 0 }).rev()).collect(),
            _ => vec![],
        };
        return ahead.into_iter().find_map(taken);
    }
    let (row, column) = (at / 2, at % 2);
    let (in_place, other) = match side {
        Side::Right => (column == 0, row * 2 + 1 - column),
        Side::Left => (column == 1, row * 2 + 1 - column),
        Side::Down => (row == 0, (1 - row) * 2 + column),
        Side::Up => (row == 1, (1 - row) * 2 + column),
    };
    (in_place || circle).then(|| taken(other)).flatten()
}

/// Everything `MoveToMyNeighbourIfNeeded` looks at.
pub struct Switching<'a> {
    pub screens: &'a Screens,
    /// In one row, with the machines that are not connected left empty.
    pub matrix: &'a [String; MAX_MACHINE],
    pub pool: &'a Pool,
    pub one_row: bool,
    pub circle: bool,
    pub relative: bool,
    pub block_corners: bool,
    pub me: u32,
}

impl Switching<'_> {
    /// With the pointer at `(x, y)` while controlling `des`: the machine to go to and the place where
    /// it must appear, in 0..65535. The pointer is of the whole desktop when `des` is this machine,
    /// and of the primary screen (where it is parked) when it is another.
    pub fn check(&self, x: i32, y: i32, des: u32) -> Option<(u32, (i32, i32))> {
        if des == ALL || (self.block_corners && self.screens.at_corner((x, y))) {
            return None;
        }
        let (p, d) = (self.screens.primary, self.screens.desktop);
        let bounds = if des == self.me { d } else { p };
        let side = if x < bounds.left + SKIP_PIXELS {
            Side::Left
        } else if x >= bounds.right - SKIP_PIXELS {
            Side::Right
        } else if y < bounds.top + SKIP_PIXELS {
            Side::Up
        } else if y >= bounds.bottom - SKIP_PIXELS {
            Side::Down
        } else {
            return None;
        };
        let current = self.pool.name_of(des)?;
        let new = self.pool.id_of(neighbour(self.matrix, current, side, self.one_row, self.circle)?);
        if new == NONE || new == des {
            return None;
        }
        // Coming back, or leaving this machine, maps desktop to desktop; going from one controlled
        // machine to another starts from the primary screen, where the pointer lives.
        let from = if self.relative || (new != self.me && des == self.me) { d } else { p };
        let at = match side {
            Side::Left => (from.right - JUMP_PIXELS, y),
            Side::Right => (from.left + JUMP_PIXELS, y),
            Side::Up => (x, from.bottom - JUMP_PIXELS),
            Side::Down => (x, from.top + JUMP_PIXELS),
        };
        Some((new, from.universal(at)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: [&str; 4]) -> [String; 4] {
        n.map(String::from)
    }

    #[test]
    fn pool_round_trips_and_keeps_ids_unique() {
        let mut p = Pool::parse("A:1,B:2,:,:");
        assert_eq!(p.serialize(), "A:1,B:2,:,:");
        p.set_id("b", 1, 5);
        assert_eq!((p.id_of("A"), p.id_of("B")), (NONE, 1));
        let matrix = names(["A", "B", "", ""]);
        assert!(p.learn("C", &matrix) && p.learn("D", &matrix) && !p.learn("c", &matrix));
        assert!(p.learn("E", &matrix), "forgets one that is not in the matrix");
        assert_eq!((p.0.len(), p.find("C")), (4, None));
    }

    #[test]
    fn neighbours_in_one_and_two_rows() {
        let row = names(["A", "", "B", "C"]);
        let right = |m, circle| neighbour(&row, m, Side::Right, true, circle);
        assert_eq!((right("A", false), right("C", false), right("C", true)), (Some("B"), None, Some("A")));
        assert_eq!(neighbour(&row, "A", Side::Left, true, true), Some("C"));
        assert_eq!(neighbour(&row, "A", Side::Up, true, true), None);
        let grid = names(["A", "B", "C", "D"]);
        let go = |m, side, circle| neighbour(&grid, m, side, false, circle);
        assert_eq!((go("A", Side::Right, false), go("A", Side::Down, false), go("D", Side::Up, false)), (Some("B"), Some("C"), Some("B")));
        assert_eq!((go("A", Side::Left, false), go("A", Side::Left, true), go("C", Side::Down, true)), (None, Some("B"), Some("A")));
    }

    #[test]
    fn crossing_an_edge_lands_on_the_other_side() {
        let area = |left, top, right, bottom| Area { left, top, right, bottom };
        let primary = area(0, 0, 1000, 500);
        let screens = Screens { primary, desktop: area(-1000, 0, 1000, 500), monitors: vec![primary, area(-1000, 0, 0, 500)] };
        let pool = Pool::parse("ME:1,YOU:2,:,:");
        let matrix = names(["ME", "YOU", "", ""]);
        let mut s = Switching { screens: &screens, matrix: &matrix, pool: &pool, one_row: true, circle: false, relative: false, block_corners: false, me: 1 };
        assert_eq!(s.check(500, 250, 1), None);
        assert_eq!(s.check(-1000, 250, 1), None, "nothing on the left");
        // Leaving from the right edge of this machine: the left of the other, by the whole desktop.
        assert_eq!(s.check(999, 250, 1), Some((2, (65, 32767))));
        // Coming back from the machine on the right: by the primary screen.
        assert_eq!(s.check(0, 250, 2), Some((1, (65403, 32767))));
        s.block_corners = true;
        assert_eq!(s.check(999, 10, 1), None);
    }
}
