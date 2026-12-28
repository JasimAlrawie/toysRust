//! Puts a material behind a window: Windows' own backdrops, or our glass, which is Windows' picture of
//! what is behind with more blur and saturation, drawn by Composition under our drawing.
use crate::{app::log_err, comp, material::Kind};
use std::mem::size_of_val;
use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::*,
    UI::Composition::{CompositionEffectSourceParameter, Desktop::DesktopWindowTarget},
    Win32::{
        Foundation::{E_BOUNDS, E_INVALIDARG, HWND},
        Graphics::{Direct2D::{CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation}, Dwm::*},
        System::WinRT::{Composition::ICompositorDesktopInterop, Graphics::Direct2D::*},
    },
    core::*,
};

/// A Direct2D effect described as Composition wants it.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    /// Its properties, in Direct2D's order: numbers, or choices of a list.
    values: Vec<std::result::Result<f32, u32>>,
    source: IGraphicsEffectSource,
}

// Made once and never changed: every thread sees the same, as WinRT requires of an effect.
unsafe impl Send for Effect {}
unsafe impl Sync for Effect {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Effect_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match self.values.get(index as usize).ok_or(E_BOUNDS)? {
            Ok(v) => PropertyValue::CreateSingle(*v)?.cast(),
            Err(v) => PropertyValue::CreateUInt32(*v)?.cast(),
        }
    }
    fn GetSource(&self, _: u32) -> Result<IGraphicsEffectSource> {
        Ok(self.source.clone())
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// The layer of glass under a window's drawing. Gone on drop.
pub struct Glass {
    target: DesktopWindowTarget,
}

impl Glass {
    fn new(hwnd: HWND, frost: u8, saturation: u8) -> Result<Self> {
        let c = comp::compositor()?;
        let source: IGraphicsEffectSource = CompositionEffectSourceParameter::Create(h!("backdrop"))?.cast()?;
        // Balanced optimization and a hard border, so the edges do not fade.
        let blur: IGraphicsEffect = Effect { id: CLSID_D2D1GaussianBlur, values: vec![Ok(frost as f32 * 0.4), Err(1), Err(1)], source }.into();
        let color: IGraphicsEffect = Effect { id: CLSID_D2D1Saturation, values: vec![Ok(saturation as f32 / 100.)], source: blur.cast()? }.into();
        let brush = c.CreateEffectFactory(&color)?.CreateBrush()?;
        brush.SetSourceParameter(h!("backdrop"), &c.CreateHostBackdropBrush()?)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetRelativeSizeAdjustment(comp::v2(1., 1.))?;
        sprite.SetBrush(&brush)?;
        // Not topmost: it goes under what Direct2D draws.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false) }?;
        target.SetRoot(&sprite)?;
        Ok(Self { target })
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        let _ = self.target.SetRoot(None);
        let _ = self.target.Close();
    }
}

fn set<T>(hwnd: HWND, which: DWMWINDOWATTRIBUTE, v: T) -> bool {
    unsafe { DwmSetWindowAttribute(hwnd, which, &v as *const _ as *const _, size_of_val(&v) as u32) }.is_ok()
}

/// Sets the material of a window, replacing what `glass` had. False if Windows cannot (before
/// Windows 11 22H2), or for a solid background: then it must be painted opaque.
pub fn dress(hwnd: HWND, kind: Kind, frost: u8, saturation: u8, glass: &mut Option<Glass>) -> bool {
    *glass = None;
    let backdrop = match kind {
        Kind::Mica => DWMSBT_MAINWINDOW,
        Kind::MicaAlt => DWMSBT_TABBEDWINDOW,
        Kind::Acrylic => DWMSBT_TRANSIENTWINDOW,
        Kind::Default | Kind::Solid | Kind::Glass => DWMSBT_NONE,
    };
    let supported = set(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, backdrop);
    set(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL::from(kind == Kind::Glass));
    match kind {
        Kind::Glass if supported => {
            match Glass::new(hwnd, frost, saturation) {
                Ok(g) => *glass = Some(g),
                Err(e) => log_err("make the glass", Err(e)),
            }
            glass.is_some()
        }
        Kind::Default | Kind::Solid => false,
        _ => supported,
    }
}
