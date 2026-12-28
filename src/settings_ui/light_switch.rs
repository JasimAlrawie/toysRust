//! What Light Switch's page has that the cards cannot say: the location with its dialog, and the
//! timeline of the day (`Timeline.xaml` and `LightSwitchPage.xaml` of PowerToys).
use super::{cards::{Card, Col}, pages::Page as ModulePage, special::{Dialog, owner}, *};
use crate::{lang::res, modules::light_switch::today_sun, schedule, ui::widgets::Kind as Button};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};

/// The answer to come, and when it was first awaited.
type Detecting = (Receiver<Option<(f64, f64)>>, Option<f64>);

/// The location dialog.
pub struct Form {
    latitude: String,
    longitude: String,
    /// The boxes changed: the sun times show and it can be saved.
    edited: bool,
    /// The position Windows was asked for, and since when.
    detecting: Option<Detecting>,
    error: &'static str,
}

/// PowerToys gives Windows this long to say where it is, in milliseconds.
const TIMEOUT: f64 = 10_000.;

/// Minutes after midnight as the user's clock writes them.
fn clock(minutes: i32) -> String {
    let m = minutes.rem_euclid(1440) as u16;
    let time = windows::Win32::Foundation::SYSTEMTIME { wYear: 2000, wMonth: 1, wDay: 1, wHour: m / 60, wMinute: m % 60, ..Default::default() };
    let mut out = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&time), PCWSTR::null(), Some(&mut out)) };
    String::from_utf16_lossy(&out[..(n.max(1) - 1) as usize])
}

/// The saved location; PowerToys' "0.0" means none.
fn place(p: &Props) -> Option<(f64, f64)> {
    schedule::Config::parse_place(p.str("latitude").unwrap_or(""), p.str("longitude").unwrap_or(""))
}

/// A box of the dialog as a coordinate.
fn coordinate(s: &str, limit: f64) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.abs() <= limit)
}

/// The sun times that are saved, else those of the saved location.
fn sun(p: &Props) -> (i32, i32) {
    let saved = (p.int("lightTime", -1, -1..=1439), p.int("darkTime", -1, -1..=1439));
    if saved.0 >= 0 && saved.1 >= 0 { saved } else { place(p).map_or((480, 1200), today_sun) }
}

/// What the offset number `n` (sunrise, sunset) may be.
pub(super) fn offset_range(p: &Props, n: usize) -> (i32, i32) {
    let (light, dark) = sun(p);
    let offset = |key| p.int(key, 0, -1439..=1439);
    schedule::offset_ranges(light, dark, offset("sunrise_offset"), offset("sunset_offset"))[n.min(1)]
}

/// Windows' own position, rounded to whole degrees as PowerToys does.
fn detect() -> Option<(f64, f64)> {
    use windows::{Devices::Geolocation::*, Win32::System::WinRT::*};
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    if Geolocator::RequestAccessAsync().ok()?.join().ok()? != GeolocationAccessStatus::Allowed {
        return None;
    }
    let at = Geolocator::new().ok()?.GetGeopositionAsync().ok()?.join().ok()?.Coordinate().ok()?.Point().ok()?.Position().ok()?;
    (at.Latitude.is_finite() && at.Longitude.is_finite()).then(|| (at.Latitude.round(), at.Longitude.round()))
}

impl Settings {
    pub(super) fn location(&mut self, ui: &mut Ui, c: &mut Col, i: usize, page: &'static ModulePage, enabled: bool) {
        let doc = self.data.docs[i].clone();
        let p = Props(&doc);
        let shown = format!("{}°,{}°", p.str("latitude").unwrap_or("0.0"), p.str("longitude").unwrap_or("0.0"));
        let button = res("LightSwitch_SetLocationButton.Content");
        let (text_w, button_w) = (ui.measure(&shown, BODY), ui.button_width(button, None));
        let what = Card { desc: res("LightSwitch_LocationSettingsCard.Description"), control: text_w + 8. + button_w, enabled, ..Card::new(res("LightSwitch_LocationSettingsCard.Header")) };
        let at = cards::card(ui, c, &what);
        ui.say(&shown, BODY, at.x, at.cy(), text_w + 1., ui.th.ink2);
        if ui.button(ui.id("set-location"), rect(at.right() - button_w, at.y, button_w, at.h), button, None, Button::Standard, enabled) {
            let [latitude, longitude] = match place(&p) {
                Some((lat, lon)) => [lat.to_string(), lon.to_string()],
                None => Default::default(),
            };
            self.show(ui, Dialog::Location(Form { latitude, longitude, edited: false, detecting: None, error: "" }));
        }
        let Some(Dialog::Location(form)) = &self.dialog else { return };
        let valid = form.edited && form.detecting.is_none() && coordinate(&form.latitude, 90.).is_some() && coordinate(&form.longitude, 180.).is_some();
        let buttons = [(res("LightSwitch_LocationDialog.PrimaryButtonText"), Button::Accent, valid), (res("LightSwitch_LocationDialog.SecondaryButtonText"), Button::Standard, true)];
        let hit = self.dialog_of(ui, res("LightSwitch_LocationDialog.Title"), 448., 230., &buttons, |ui, at, form| {
            let Dialog::Location(form) = form else { return };
            location_body(ui, at, form);
        });
        if hit == Some(0)
            && let Some(Dialog::Location(form)) = self.dialog.take()
            && let (Some(lat), Some(lon)) = (coordinate(&form.latitude, 90.), coordinate(&form.longitude, 180.))
        {
            self.save_location(i, page, (lat, lon));
        } else if hit.is_some() {
            self.dialog = None;
        }
    }

    /// As PowerToys' `ApplyLocation`: the place, today's sun times and the offsets that still fit.
    pub(super) fn save_location(&mut self, i: usize, page: &'static ModulePage, at: (f64, f64)) {
        let (light, dark) = today_sun(at);
        let p = Props(&self.data.docs[i]);
        let offset = |key| p.int(key, 0, -1439..=1439);
        let (rise, set) = schedule::clamp_offsets(light, dark, offset("sunrise_offset"), offset("sunset_offset"));
        for (key, value) in [("latitude", json!(at.0.to_string())), ("longitude", json!(at.1.to_string())), ("lightTime", json!(light)), ("darkTime", json!(dark)), ("sunrise_offset", json!(rise)), ("sunset_offset", json!(set))] {
            self.data.save(page, key, value);
        }
    }

    pub(super) fn location_warning(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        if place(&Props(&self.data.docs[i])).is_some() {
            return;
        }
        ui.label = Default::default();
        let text = format!("{}. {}", res("LightSwitch_LocationWarningBar.Title"), res("LightSwitch_LocationWarningBar.Message"));
        c.y += ui.info(c.x, c.y, c.w, Tone::Info, &text) + 2.;
    }

    /// The day from 00 to 24: the light hours, the dark ones and, following the sun, its rise and set.
    pub(super) fn timeline(&mut self, ui: &mut Ui, c: &mut Col, i: usize) {
        let p = Props(&self.data.docs[i]);
        let sunny = p.str("scheduleMode") == Some("SunsetToSunrise");
        if sunny && place(&p).is_none() {
            return;
        }
        let (light, dark, sun) = if sunny {
            let (rise, set) = sun(&p);
            let offset = |key| p.int(key, 0, -1439..=1439);
            ((rise + offset("sunrise_offset")).rem_euclid(1440), (set + offset("sunset_offset")).rem_euclid(1440), Some((rise, set)))
        } else {
            (p.int("lightTime", 480, 0..=1439), p.int("darkTime", 1200, 0..=1439), None)
        };
        let row = cards::panel(ui, c, 140.);
        let (x, w, top) = (row.x + 58., row.w - 58. - PAD, row.y + 24.);
        let at = |m: i32| x + (m as f32 / 1440. * w).round();
        let band = rect(x, top + 24., w, 36.);

        ui.label = Default::default();
        let name = tr("Timeline from {0} to {1}", "Cronología de {0} a {1}").replace("{0}", &clock(light)).replace("{1}", &clock(dark));
        ui.node(ui.id("timeline"), band, Role::Text, &name, true, 0);

        // The light hours, and the dark ones around them.
        let ranges = |from: i32, to: i32| if from < to { vec![(from, to)] } else { vec![(from, 1440), (0, to)] };
        for (from, to) in ranges(light, dark) {
            ui.fill(rect(at(from), band.y, at(to) - at(from), band.h), 0., ui.th.card);
        }
        let night = if light == dark { vec![] } else { ranges(dark, light) };
        for (from, to) in night {
            let r = rect(at(from), band.y, at(to) - at(from), band.h);
            if r.w > 0. {
                ui.fill(r, 8., ui.th.accent.alpha(0.8));
                if r.w >= 22. {
                    ui.icon('\u{E793}', 14., r.cx(), r.cy(), ui.th.on_accent);
                }
            }
        }
        ui.stroke(band, 8., ui.th.card_line, 1.);
        for hour in (2..24).step_by(2) {
            let (len, width) = if hour % 6 == 0 { (band.h * 0.2, 2.) } else { (band.h * 0.1, 1.) };
            ui.line((at(hour * 60), band.bottom()), (at(hour * 60), band.bottom() + len), ui.th.ink3, width);
        }
        // Where the times of the schedule fall.
        for m in [light, dark] {
            let text = clock(m);
            let tw = ui.measure(&text, STRONG);
            ui.say(&text, STRONG, (at(m) - tw / 2.).min(x + w - tw).max(x), top + 10., tw + 1., ui.th.accent);
        }
        let below = band.bottom() + 20.;
        let mut taken = Vec::new();
        for (m, glyph) in sun.into_iter().flat_map(|(rise, set)| [(rise, '\u{EC8A}'), (set, '\u{ED3A}')]) {
            let mut y = band.y;
            while y < band.bottom() + 8. {
                ui.line((at(m), y), (at(m), y + 2.), ui.th.ink3, 1.);
                y += 4.;
            }
            let left = (at(m) - 9.).min(x + w - 18.).max(x);
            ui.icon(glyph, 18., left + 9., below, ui.th.ink3);
            taken.push((left, left + 18.));
        }
        for hour in [0, 6, 12, 18, 24] {
            let text = clock(hour * 60 % 1440);
            let tw = ui.measure(&text, CAPTION);
            let left = (at(hour * 60) - tw / 2.).min(x + w - tw).max(x);
            if !taken.iter().any(|(from, to)| left < to + 4. && left + tw + 4. > *from) {
                ui.say(&text, CAPTION, left, below, tw + 1., ui.th.ink3);
            }
        }
    }
}

fn location_body(ui: &mut Ui, at: Rect, form: &mut Form) {
    if let Some((from, since)) = &mut form.detecting {
        let since = *since.get_or_insert(ui.now);
        let done = match from.try_recv() {
            Ok(found) => Some(found),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        };
        match done {
            Some(Some((lat, lon))) => {
                (form.latitude, form.longitude, form.edited, form.detecting) = (lat.to_string(), lon.to_string(), true, None);
                for name in ["latitude", "longitude"] {
                    ui.reset_text(id_of(owner(), name));
                }
            }
            Some(None) => (form.error, form.detecting) = (res("LightSwitch_LocationError_Unavailable"), None),
            None if ui.now - since > TIMEOUT => (form.error, form.detecting) = (res("LightSwitch_LocationError_Timeout"), None),
            None => ui.wake_at(ui.now + 100.),
        }
    }
    let mut y = at.y + ui.paragraph(res("LightSwitch_LocationDialog_Description.Text"), BODY, at.x, at.y, at.w, ui.th.ink2) + 12.;
    let idle = form.detecting.is_none();
    for (n, (name, title, value)) in [("latitude", res("LightSwitch_LatitudeBox.Header"), &mut form.latitude), ("longitude", res("LightSwitch_LongitudeBox.Header"), &mut form.longitude)].into_iter().enumerate() {
        let x = at.x + n as f32 * 108.;
        ui.say(title, BODY, x, y + 8., 104., ui.th.ink);
        ui.label = (title.to_string(), String::new());
        if let Typed::Changed(s) | Typed::Done(s) = ui.text_box(id_of(owner(), name), rect(x, y + 20., 104., ROW), value, BoxOpts { enabled: idle, ..Default::default() })
            && s != *value
        {
            (*value, form.edited, form.error) = (s, true, "");
            // Save was drawn before this.
            ui.wake_at(ui.now);
        }
    }
    ui.label = Default::default();
    let find = res("LightSwitch_FindLocation.Text");
    if ui.button(id_of(owner(), "find"), rect(at.x + 216., y + 20., at.w - 216., ROW), find, Some('\u{ECAF}'), Button::Standard, idle) {
        let (send, receive) = channel();
        std::thread::spawn(move || send.send(detect()));
        (form.detecting, form.error) = (Some((receive, None)), "");
        ui.wake_at(ui.now);
    }
    y += 20. + ROW + 20.;
    ui.label = Default::default();
    if !idle {
        // PowerToys shows a ring; ours is dots that turn once a second.
        let turn = (ui.now / 1000.).fract() as f32;
        for n in 0..8 {
            let a = (turn + n as f32 / 8.) * std::f32::consts::TAU;
            let dot = rect(at.cx() + 15. * a.cos() - 2., y + 24. + 15. * a.sin() - 2., 4., 4.);
            ui.fill(dot, 2., ui.th.accent.alpha((n + 1) as f32 / 8.));
        }
        ui.wake_at(ui.now + 33.);
    } else if !form.error.is_empty() {
        ui.paragraph(form.error, BODY, at.x, y, at.w, ui.tone(Tone::Bad));
    } else if form.edited
        && let (Some(lat), Some(lon)) = (coordinate(&form.latitude, 90.), coordinate(&form.longitude, 180.))
        && (lat, lon) != (0., 0.)
    {
        let (rise, set) = today_sun((lat, lon));
        for (n, (glyph, title, m)) in [('\u{ED39}', res("LightSwitch_SunriseTooltip.Text"), rise), ('\u{ED3A}', res("LightSwitch_SunsetTooltip.Text"), set)].into_iter().enumerate() {
            let cy = y + 10. + n as f32 * 32.;
            ui.icon(glyph, 20., at.x + 10., cy, ui.th.ink);
            let text = clock(m);
            ui.node(id_of(owner(), title), rect(at.x, cy - 10., 160., 20.), Role::Text, &format!("{title} {text}"), true, 0);
            ui.say(&text, BODY, at.x + 36., cy, 120., ui.th.ink2);
        }
    }
}
