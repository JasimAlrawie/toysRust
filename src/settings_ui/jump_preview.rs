//! The picture of Mouse Jump's window in its settings: PowerToys' made-up desktop of two screens,
//! drawn by the module's own code.
use super::{assets, cards::{self, Col}, *};
use crate::{input::jump::{Layout, layout, style}, modules::mouse_jump::{capture, draw, system_color}, paint, zones::Rect as Area};
use std::cell::RefCell;

const DESKTOP: &[u8] = include_bytes!("../../assets/MouseJump-Desktop.png");
/// Where its two screens are, the second one first, as PowerToys has them.
const SCREENS: [Area; 2] = [Area { left: 635, top: 172, right: 907, bottom: 340 }, Area { left: 0, top: 0, right: 635, bottom: 339 }];
/// The height PowerToys leaves for it in its card.
const HEIGHT: i32 = 283;

fn render(settings: &Value) -> windows::core::Result<Image> {
    let all = Area::new(0, 0, 907, 340);
    let mut look = style(settings, &system_color);
    look.canvas = (all.width(), HEIGHT);
    let l: Layout = layout(&look, &SCREENS, all);
    let canvas = draw(&look, &l)?;
    let photo = assets::decode(DESKTOP, 0.)?;
    let source = paint::Canvas::new(photo.size.0 as i32, photo.size.1 as i32)?;
    source.set_pixels(&photo.pixels);
    capture(&canvas, &l, look.border, &SCREENS, source.dc);
    Ok(Image { size: (canvas.w as u32, canvas.h as u32), pixels: std::rc::Rc::new(canvas.pixels().to_vec()) })
}

pub(super) fn show(ui: &mut Ui, c: &mut Col, settings: &Value, name: &str) {
    // Drawn again only when the settings change.
    thread_local!(static LAST: RefCell<Option<(Value, Image)>> = const { RefCell::new(None) });
    let image = LAST.with_borrow_mut(|last| {
        if last.as_ref().is_none_or(|(of, _)| of != settings) {
            *last = render(settings).map_err(|e| log_err("draw the Mouse Jump preview", Err::<(), _>(e))).ok().map(|i| (settings.clone(), i));
        }
        last.as_ref().map(|(_, i)| i.clone())
    });
    let Some(image) = image else { return };
    let (w, h) = (image.size.0 as f32, image.size.1 as f32);
    let fit = ((c.w - 2. * PAD) / w).min(1.);
    let row = cards::panel(ui, c, h * fit + 16.);
    let at = rect(row.x + (row.w - w * fit) / 2., row.y + 8., w * fit, h * fit);
    ui.label = Default::default();
    ui.node(ui.id("preview"), at, Role::Text, name, true, 0);
    ui.image(at, &image);
}
