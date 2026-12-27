//! Windows.UI.Composition helpers. Visuals are animated by DWM, so overlays cost us no CPU per frame
//! and no full-screen bitmaps. The compositor only lives while an overlay is on screen.
use crate::{settings::Argb, sys};
use std::{cell::RefCell, rc::{Rc, Weak}};
use windows::{
    Foundation::TimeSpan,
    System::DispatcherQueueController,
    UI::{Color, Composition::{Desktop::DesktopWindowTarget, *}},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::WinRT::{Composition::ICompositorDesktopInterop, *},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};
use windows_numerics::{Vector2, Vector3};

thread_local! {
    static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
    static SHARED: RefCell<Weak<Compositor>> = const { RefCell::new(Weak::new()) };
}

pub fn compositor() -> Result<Rc<Compositor>> {
    if let Some(c) = SHARED.with_borrow(Weak::upgrade) {
        return Ok(c);
    }
    QUEUE.with_borrow_mut(|q| -> Result<()> {
        if q.is_none() {
            let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
            *q = Some(unsafe { CreateDispatcherQueueController(options) }?);
        }
        Ok(())
    })?;
    let c = Rc::new(Compositor::new()?);
    SHARED.set(Rc::downgrade(&c));
    Ok(c)
}

pub fn color(c: Argb) -> Color {
    Color { A: c.a, R: c.r, G: c.g, B: c.b }
}
pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}
pub fn ms(ms: u32) -> TimeSpan {
    TimeSpan { duration: ms as i64 * 10_000 }
}

/// Click-through window with a composition tree. Destroyed on drop.
pub struct Overlay {
    pub hwnd: HWND,
    pub root: ContainerVisual,
    pub c: Rc<Compositor>,
    target: DesktopWindowTarget,
}

impl Overlay {
    pub fn new(r: RECT) -> Result<Self> {
        let c = compositor()?;
        let hwnd = sys::create_overlay(WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST, r)?;
        let build = || -> Result<_> {
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false) }?;
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(v2(1., 1.))?;
            target.SetRoot(&root)?;
            Ok((target, root))
        };
        match build() {
            Ok((target, root)) => Ok(Self { hwnd, root, c, target }),
            Err(e) => {
                let _ = unsafe { DestroyWindow(hwnd) };
                Err(e)
            }
        }
    }
    pub fn full_screen() -> Result<Self> {
        Self::new(sys::overlay_rect())
    }
    /// Re-asserts topmost order and full-screen size.
    pub fn raise(&self) {
        let r = sys::overlay_rect();
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE) };
    }
    pub fn show(&self, on: bool) {
        let _ = unsafe { ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }
    pub fn to_client(&self, mut p: POINT) -> (f32, f32) {
        let _ = unsafe { ScreenToClient(self.hwnd, &mut p) };
        (p.x as f32, p.y as f32)
    }
    pub fn ease(&self, a: (f32, f32), b: (f32, f32)) -> Result<CubicBezierEasingFunction> {
        self.c.CreateCubicBezierEasingFunction(v2(a.0, a.1), v2(b.0, b.1))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn animate_v2(&self, on: &CompositionObject, prop: &HSTRING, from: Vector2, to: Vector2, delay: u32, dur: u32, ease: &CubicBezierEasingFunction) -> Result<()> {
        let a = self.c.CreateVector2KeyFrameAnimation()?;
        a.InsertKeyFrame(0., from)?;
        a.InsertKeyFrameWithEasingFunction(1., to, ease)?;
        a.SetDelayTime(ms(delay))?;
        a.SetDuration(ms(dur.max(1)))?;
        on.StartAnimation(prop, &a)
    }
    pub fn animate_color(&self, brush: &CompositionColorBrush, to: Argb, delay: u32, dur: u32, ease: Option<&CubicBezierEasingFunction>) -> Result<()> {
        let a = self.c.CreateColorKeyFrameAnimation()?;
        match ease {
            Some(e) => a.InsertKeyFrameWithEasingFunction(1., color(to), e)?,
            None => a.InsertKeyFrame(1., color(to))?,
        }
        a.SetDelayTime(ms(delay))?;
        a.SetDuration(ms(dur.max(1)))?;
        brush.StartAnimation(h!("Color"), &a)
    }
    pub fn fill(&self, visual: &SpriteVisual, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        visual.SetOffset(Vector3 { x, y, z: 0. })?;
        visual.SetSize(v2(w, h))
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = self.target.SetRoot(None);
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Solid color everywhere except a round hole; used by both spotlight effects.
pub struct Hole {
    pub gradient: CompositionRadialGradientBrush,
    pub inner: CompositionColorGradientStop,
    pub visual: SpriteVisual,
}

impl Hole {
    pub fn new(c: &Compositor, dim: Argb) -> Result<Self> {
        let gradient = c.CreateRadialGradientBrush()?;
        gradient.SetMappingMode(CompositionMappingMode::Absolute)?;
        let clear = Color::default();
        let stops = gradient.ColorStops()?;
        let stop = |offset, col| c.CreateColorGradientStopWithOffsetAndColor(offset, col);
        let inner = stop(0.99, clear)?;
        stops.Append(&stop(0., clear)?)?;
        stops.Append(&inner)?;
        stops.Append(&stop(1., Color { A: 255, R: 255, G: 255, B: 255 })?)?;
        let mask = c.CreateMaskBrush()?;
        mask.SetSource(&c.CreateColorBrushWithColor(color(dim))?)?;
        mask.SetMask(&gradient)?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetRelativeSizeAdjustment(v2(1., 1.))?;
        visual.SetBrush(&mask)?;
        Ok(Self { gradient, inner, visual })
    }
    pub fn center(&self, (x, y): (f32, f32)) -> Result<()> {
        self.gradient.SetEllipseCenter(v2(x, y))
    }
    pub fn radius(&self, r: f32) -> Result<()> {
        self.gradient.SetEllipseRadius(v2(r, r))?;
        // Keep the soft edge about one pixel wide.
        self.inner.SetOffset(1. - (1. / r.max(1.)).min(0.25))
    }
}
