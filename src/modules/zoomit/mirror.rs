//! ZoomIt's DemoMirror: a monitor, a region or a window shown live, with the pointer, on a second monitor, on top
//! of a slide show. It is magnification.dll's lens again, so zoom and drawings on the source show too.
use super::live::Lens;
use crate::{comp::{Overlay, color}, settings::Argb, sys};
use windows::{
    Win32::{
        Foundation::*,
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

/// How often the picture is refreshed, in ms.
const FRAME: u32 = 16;

/// What is mirrored.
#[derive(Clone, Copy)]
pub enum Source {
    Rect(RECT),
    /// Followed wherever it goes.
    Window(isize),
}

/// The level and the rectangle that show a source of that size as large as fits, centered, in `into`.
pub fn fit((w, h): (i32, i32), into: RECT) -> (f32, RECT) {
    let (iw, ih) = (into.right - into.left, into.bottom - into.top);
    let level = (iw as f32 / w.max(1) as f32).min(ih as f32 / h.max(1) as f32);
    let (nw, nh) = ((w as f32 * level).round() as i32, (h as f32 * level).round() as i32);
    let (left, top) = (into.left + (iw - nw) / 2, into.top + (ih - nh) / 2);
    (level, RECT { left, top, right: left + nw, bottom: top + nh })
}

pub struct Mirror {
    source: Source,
    target: RECT,
    /// The lens and the size of the source it was made for.
    lens: Option<(Lens, (i32, i32))>,
    /// Black around what does not fill the monitor.
    _backdrop: Overlay,
    timer: usize,
}

impl Mirror {
    pub fn new(source: Source, target: RECT, timer: usize) -> Result<Self> {
        let backdrop = Overlay::new(target)?;
        let black = backdrop.c.CreateSpriteVisual()?;
        black.SetBrush(&backdrop.c.CreateColorBrushWithColor(color(Argb::rgb(0)))?)?;
        backdrop.fill(&black, 0., 0., (target.right - target.left) as f32, (target.bottom - target.top) as f32)?;
        backdrop.root.Children()?.InsertAtTop(&black)?;
        backdrop.show(true);
        let mut me = Self { source, target, lens: None, _backdrop: backdrop, timer };
        if !me.frame()? {
            return Err(Error::new(E_FAIL, "nothing to mirror"));
        }
        sys::set_timer(timer, FRAME);
        Ok(me)
    }

    /// False once the window mirrored is gone.
    pub fn frame(&mut self) -> Result<bool> {
        let r = match self.source {
            Source::Rect(r) => r,
            Source::Window(w) => match crate::win::rect(HWND(w as _)) {
                Some(r) if unsafe { IsWindowVisible(HWND(w as _)) }.as_bool() => r,
                _ => return Ok(false),
            },
        };
        let size = (r.right - r.left, r.bottom - r.top);
        // A minimized window leaves the last picture.
        if size.0 <= 0 || size.1 <= 0 || unsafe { matches!(self.source, Source::Window(w) if IsIconic(HWND(w as _)).as_bool()) } {
            return Ok(true);
        }
        let (level, at) = fit(size, self.target);
        if self.lens.as_ref().is_none_or(|l| l.1 != size) {
            self.lens = None;
            let lens = Lens::new(at)?;
            unsafe { SetWindowPos(lens.host, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW) }?;
            self.lens = Some((lens, size));
        }
        if let Some((lens, _)) = &self.lens {
            lens.set(level, (r.left as f32, r.top as f32))?;
        }
        Ok(true)
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        sys::kill_timer(self.timer);
    }
}

/// The monitor to mirror onto: the one with PowerPoint's slide show, or else another than the source's.
pub fn target(source: POINT) -> Option<RECT> {
    let from = sys::monitor_rect(source);
    let other = |r: &RECT| *r != from;
    let slides = unsafe { FindWindowW(w!("screenClass"), None) }.ok().filter(|&w| unsafe { IsWindowVisible(w) }.as_bool());
    let slides = slides.and_then(crate::win::rect).map(|r| sys::monitor_rect(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }));
    slides.filter(other).or_else(|| sys::monitors().into_iter().map(|m| m.1.rcMonitor).find(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Onto a place off every screen.
    #[test]
    #[ignore = "needs a desktop: opens windows off screen"]
    fn mirrors_a_region() {
        sys::create_host().unwrap();
        let target = RECT { left: -30_000, top: 0, right: -29_000, bottom: 600 };
        let mut m = Mirror::new(Source::Rect(RECT { left: 0, top: 0, right: 320, bottom: 200 }), target, 7).unwrap();
        assert!(m.frame().unwrap());
    }

    #[test]
    fn fits_the_source_centered() {
        let into = RECT { left: 1920, top: 0, right: 3200, bottom: 1024 };
        assert_eq!(fit((1920, 1080), into), (2. / 3., RECT { left: 1920, top: 152, right: 3200, bottom: 872 }));
        assert_eq!(fit((320, 512), into), (2., RECT { left: 2240, top: 0, right: 2880, bottom: 1024 }));
    }
}
