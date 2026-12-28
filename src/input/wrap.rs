//! Cursor Wrap: which outer edge of the desktop the pointer touches and where it comes back.
//! Same answers as PowerToys' MonitorTopology and CursorWrapCore; see `tests/wrap_oracle.rs`.
use crate::zones::Rect;

/// Monitors that do not quite touch still count as neighbors up to this distance.
const TOLERANCE: i32 = 50;
/// After a wrap nothing happens until the pointer has moved this far away.
const SETTLE: i32 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}
use Side::*;

impl Side {
    fn opposite(self) -> Self {
        match self {
            Left => Right,
            Right => Left,
            Top => Bottom,
            Bottom => Top,
        }
    }
    fn horizontal(self) -> bool {
        matches!(self, Left | Right)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Both,
    Vertical,
    Horizontal,
}

struct Edge {
    monitor: usize,
    side: Side,
    /// Last pixel inside the monitor.
    position: i32,
    start: i32,
    end: i32,
}

impl Edge {
    fn all(monitor: usize, r: &Rect) -> [Self; 4] {
        let edge = |side, position, start, end| Self { monitor, side, position, start, end };
        [edge(Left, r.left, r.top, r.bottom), edge(Right, r.right - 1, r.top, r.bottom), edge(Top, r.top, r.left, r.right), edge(Bottom, r.bottom - 1, r.left, r.right)]
    }
    fn touches(&self, o: &Self) -> bool {
        self.monitor != o.monitor
            && self.side == o.side.opposite()
            && (self.position - o.position).abs() <= TOLERANCE
            && self.end.min(o.end) > self.start.max(o.start) + TOLERANCE
    }
}

pub struct Desktop {
    pub monitors: Vec<Rect>,
    outer: Vec<Edge>,
}

impl Desktop {
    pub fn new(monitors: Vec<Rect>) -> Self {
        let edges = || monitors.iter().enumerate().flat_map(|(i, r)| Edge::all(i, r));
        let outer = edges().filter(|e| !edges().any(|o| e.touches(&o))).collect();
        Self { monitors, outer }
    }

    /// Where a pointer at (x, y) of `monitor`, moving by (dx, dy), should jump to.
    pub fn wrap(&self, monitor: usize, (x, y): (i32, i32), (dx, dy): (i32, i32), mode: Mode) -> Option<(i32, i32)> {
        let r = self.monitors.get(monitor)?;
        let mut touched: Vec<&Edge> = self.outer.iter().filter(|e| e.monitor == monitor && match e.side {
            Left => mode != Mode::Vertical && x <= r.left + 1,
            Right => mode != Mode::Vertical && x >= r.right - 2,
            Top => mode != Mode::Horizontal && y <= r.top + 1,
            Bottom => mode != Mode::Horizontal && y >= r.bottom - 2,
        }).collect();
        // In a corner, first the edge it is being pushed against, then the other one on that axis.
        let along_x = dx.abs() >= dy.abs();
        touched.sort_by_key(|e| match e.side {
            Left if along_x && dx < 0 => 0,
            Right if along_x && dx > 0 => 0,
            Top if !along_x && dy < 0 => 0,
            Bottom if !along_x && dy > 0 => 0,
            s if s.horizontal() == along_x => 1,
            _ => 2,
        });
        touched.iter().find_map(|from| {
            let at = if from.side.horizontal() { y } else { x };
            let far = matches!(from.side, Left | Top);
            // The one in front, or else the closest; the farthest across if there are several.
            let to = self.outer.iter().filter(|e| e.side == from.side.opposite()).min_by_key(|e| {
                let gap = (e.start - at).max(at - e.end).max(0);
                (gap, if far { -e.position } else { e.position })
            })?;
            let at = if (to.start..=to.end).contains(&at) {
                at
            } else if at < from.start.max(to.start) {
                (to.start + 1).min(to.end - 1)
            } else {
                to.end - 1
            };
            Some(if from.side.horizontal() { (to.position, at) } else { (at, to.position) })
        })
    }
}

#[derive(Default)]
pub struct Wrap {
    landed: Option<(i32, i32)>,
}

impl Wrap {
    /// The pointer moved. Returns where to put it, if anywhere.
    pub fn moved(&mut self, desktop: &Desktop, monitor: usize, at: (i32, i32), delta: (i32, i32), mode: Mode) -> Option<(i32, i32)> {
        if self.landed.is_some_and(|l| (at.0 - l.0).pow(2) + (at.1 - l.1).pow(2) <= SETTLE * SETTLE) {
            return None;
        }
        self.landed = desktop.wrap(monitor, at, delta, mode).filter(|to| *to != at);
        self.landed
    }
}
