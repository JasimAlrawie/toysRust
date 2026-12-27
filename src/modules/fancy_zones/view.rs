//! Drawing the zones of a work area.
use crate::{comp::*, settings::Argb, zones::{Layout, Rect}};
use windows::{
    UI::{Composition::*, ViewManagement::UIColorType},
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::*,
};

#[derive(Clone, Copy)]
pub struct Look {
    pub inactive: Argb,
    pub border: Argb,
    pub highlight: Argb,
    pub number: Argb,
    pub show_numbers: bool,
}

impl Look {
    /// Colors of the Windows theme.
    pub fn system(alpha: u8, show_numbers: bool) -> Self {
        let white = Argb { a: 255, r: 255, g: 255, b: 255 };
        let black = Argb { r: 0, g: 0, b: 0, ..white };
        let accent = ui_color(UIColorType::Accent).unwrap_or(Argb { a: 255, r: 0, g: 120, b: 215 });
        let background = ui_color(UIColorType::Background).unwrap_or(white);
        Self { inactive: Argb { a: alpha, ..background }, border: accent, highlight: Argb { a: alpha, ..accent }, number: if background == black { white } else { black }, show_numbers }
    }
}

#[derive(Clone, Copy)]
pub struct LabelLook {
    pub text: Argb,
    pub background: Argb,
    pub size: i32,
    pub padding: i32,
    pub duration: u32,
    /// 0 to 6: top left, centre, right; centre; bottom left, centre, right.
    pub place: i32,
}

struct Zone {
    id: usize,
    visual: ContainerVisual,
    fill: CompositionColorBrush,
}

/// Exists only while something is shown. DWM does all the drawing and animation.
pub struct View {
    overlay: Overlay,
    zones: ContainerVisual,
    items: Vec<Zone>,
    look: Look,
}

const FADE_IN: u32 = 200;

fn fade(c: &Compositor, on: &Visual, keys: &[(f32, f32)], duration: u32) -> Result<()> {
    let a = c.CreateScalarKeyFrameAnimation()?;
    for (at, v) in keys {
        a.InsertKeyFrame(*at, *v)?;
    }
    a.SetDuration(ms(duration))?;
    on.StartAnimation(h!("Opacity"), &a)
}

impl View {
    /// `area` is in screen coordinates; zones are relative to it.
    pub fn new(area: Rect, layout: &Layout, look: Look, animate: bool) -> Result<Self> {
        let overlay = Overlay::new(RECT { left: area.left, top: area.top, right: area.right, bottom: area.bottom })?;
        let c = overlay.c.clone();
        let zones = c.CreateContainerVisual()?;
        overlay.root.Children()?.InsertAtTop(&zones)?;
        let mut items = vec![];
        for (id, r) in &layout.zones {
            let visual = c.CreateContainerVisual()?;
            let (w, h) = (r.width() as f32, r.height() as f32);
            visual.SetOffset(windows_numerics::Vector3 { x: r.left as f32, y: r.top as f32, z: 0. })?;
            let fill = c.CreateColorBrushWithColor(color(look.inactive))?;
            let body = c.CreateSpriteVisual()?;
            body.SetSize(v2(w, h))?;
            body.SetBrush(&fill)?;
            let hollow = c.CreateNineGridBrush()?;
            hollow.SetInsets(1.)?;
            hollow.SetIsCenterHollow(true)?;
            hollow.SetSource(&c.CreateColorBrushWithColor(color(look.border))?)?;
            let border = c.CreateSpriteVisual()?;
            border.SetSize(v2(w, h))?;
            border.SetBrush(&hollow)?;
            let children = visual.Children()?;
            children.InsertAtTop(&body)?;
            children.InsertAtTop(&border)?;
            if look.show_numbers {
                let t = Text::new(&c, &(id + 1).to_string(), 80., 400, look.number, f32::MAX)?;
                t.visual.SetOffset(windows_numerics::Vector3 { x: ((w - t.width) / 2.).round(), y: ((h - t.height) / 2.).round(), z: 0. })?;
                children.InsertAtTop(&t.visual)?;
            }
            items.push(Zone { id: *id, visual, fill });
        }
        let mut view = Self { overlay, zones, items, look };
        view.highlight(&[])?;
        if animate && animations() {
            fade(&c, &view.zones.cast()?, &[(0., 0.), (1., 1.)], FADE_IN)?;
        }
        Ok(view)
    }
    /// Shows it right behind a window, or above everything.
    pub fn show(&self, behind: Option<HWND>) {
        let _ = unsafe { SetWindowPos(self.overlay.hwnd, Some(behind.unwrap_or(HWND_TOPMOST)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }
    /// Highlighted zones are drawn above the others.
    pub fn highlight(&mut self, zones: &[usize]) -> Result<()> {
        let children = self.zones.Children()?;
        children.RemoveAll()?;
        for on in [false, true] {
            for z in self.items.iter().filter(|z| zones.contains(&z.id) == on) {
                z.fill.SetColor(color(if on { self.look.highlight } else { self.look.inactive }))?;
                children.InsertAtTop(&z.visual)?;
            }
        }
        Ok(())
    }
    pub fn hide_zones(&mut self) -> Result<()> {
        self.zones.Children()?.RemoveAll()
    }
    /// Name of the layout, fading in and out by itself.
    pub fn label(&self, name: &str, area: Rect, l: &LabelLook) -> Result<()> {
        let c = &self.overlay.c;
        let (w, h) = (area.width() as f32, area.height() as f32);
        let (margin_x, margin_y) = (w * 0.02, h * 0.08);
        let (pad_x, pad_y) = (2. * l.padding as f32, l.padding as f32);
        let t = Text::new(c, name, l.size as f32, 600, l.text, (w - 2. * (margin_x + pad_x)).max(1.))?;
        let (chip_w, chip_h) = (t.width + 2. * pad_x, t.height + 2. * pad_y);
        let x = match l.place {
            0 | 4 => margin_x,
            2 | 6 => w - margin_x - chip_w,
            _ => (w - chip_w) / 2.,
        };
        let y = match l.place {
            3 => (h - chip_h) / 2.,
            4..=6 => h - margin_y - chip_h,
            _ => margin_y,
        };
        let chip = c.CreateContainerVisual()?;
        chip.SetOffset(windows_numerics::Vector3 { x: x.round(), y: y.round(), z: 0. })?;
        chip.SetSize(v2(chip_w, chip_h))?;
        let back = c.CreateShapeVisual()?;
        back.SetSize(v2(chip_w, chip_h))?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        shape.SetSize(v2(chip_w, chip_h))?;
        shape.SetCornerRadius(v2(8., 8.))?;
        let shape = c.CreateSpriteShapeWithGeometry(&shape)?;
        shape.SetFillBrush(&c.CreateColorBrushWithColor(color(Argb { a: 230, ..l.background }))?)?;
        back.Shapes()?.Append(&shape)?;
        t.visual.SetOffset(windows_numerics::Vector3 { x: pad_x, y: pad_y, z: 0. })?;
        chip.Children()?.InsertAtTop(&back)?;
        chip.Children()?.InsertAtTop(&t.visual)?;
        self.overlay.root.Children()?.InsertAtTop(&chip)?;
        if animations() {
            let d = l.duration as f32;
            let (fade_in, fade_out) = (150f32.min(d / 3.) / d, 300f32.min(d / 3.) / d);
            fade(c, &chip.cast()?, &[(0., 0.), (fade_in, 1.), (1. - fade_out, 1.), (1., 0.)], l.duration)?;
        }
        Ok(())
    }
}
