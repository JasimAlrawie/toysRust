//! fancyzones_monitorRotation: while the shortcut is held the windows of each monitor are shown, and
//! Left or Right moves all of them one monitor over.
use super::view::{LabelLook, Look, View};
use crate::{app::log_err, settings::Argb, zones::{Layout, LayoutData, Rect}};

pub fn target(source: usize, monitors: usize, back: bool) -> usize {
    (source + if back { monitors - 1 } else { 1 }) % monitors
}

/// The same place, in proportion, on another work area.
pub fn map(r: Rect, from: Rect, to: Rect) -> Rect {
    // Rounded like MulDiv.
    let scale = |v: i32, start: i32, size: i32, to_start: i32, to_size: i32| {
        if size == 0 { to_start } else { to_start + (((v - start) as f64 * to_size as f64 / size as f64).round() as i32) }
    };
    let x = |v| scale(v, from.left, from.width(), to.left, to.width());
    let y = |v| scale(v, from.top, from.height(), to.top, to.height());
    Rect::new(x(r.left), y(r.top), x(r.right), y(r.bottom))
}

/// An outline of each window on its monitor, and the monitor's number. `number` goes with the windows.
pub fn preview(area: Rect, windows: &[Rect], number: usize, look: Look) -> Option<View> {
    let zones = windows.iter().map(|r| r.offset(-area.left, -area.top)).enumerate().collect();
    let layout = Layout { data: LayoutData::default(), zones };
    let white = Argb { a: 255, r: 255, g: 255, b: 255 };
    let dark = Argb { r: 32, g: 32, b: 32, ..white };
    let label = LabelLook { text: white, background: dark, size: 96, padding: 24, duration: 60_000, place: 3 };
    let view = View::new(area, &layout, Look { show_numbers: false, ..look }, false).and_then(|v| v.label(&number.to_string(), area, &label).map(|_| v));
    match view {
        Ok(v) => {
            v.show(None);
            Some(v)
        }
        Err(e) => {
            log_err("fancy zones preview", Err(e));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keep_their_proportions() {
        let (from, to) = (Rect::new(0, 0, 1920, 1040), Rect::new(1920, 0, 1920 + 1280, 984));
        assert_eq!(map(Rect::new(960, 0, 1920, 520), from, to), Rect::new(2560, 0, 3200, 492));
        assert_eq!(map(from, from, to), to);
        assert_eq!((target(2, 3, false), target(0, 3, true), target(0, 3, false)), (0, 2, 1));
    }
}
