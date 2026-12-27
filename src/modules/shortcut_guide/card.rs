//! The window of the guide, painted with GDI: title and search box, the applications at the left and the
//! shortcuts of the selected one.
use crate::{app::{log_err, tr}, comp::ui_color, settings::Store, shortcuts::*, sys, zones::Rect};
use serde_json::{Value, json};
use std::path::PathBuf;
use windows::{
    UI::ViewManagement::UIColorType,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{Input::KeyboardAndMouse::*, Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
    core::*,
};

// Sizes at 96 dpi.
const HEADER: i32 = 48;
const RAIL: i32 = 72;
const TAB: i32 = 60;
const PAD: i32 = 16;
const KEYS: i32 = 160;
const CAP: i32 = 24;
const MENU_PIN: usize = 1;

pub struct App {
    id: String,
    title: String,
    manifest: Manifest,
    icon: Option<HICON>,
}
impl App {
    pub fn new(id: String, path: Option<String>, manifest: Manifest) -> Self {
        let title = if id == SHELL { "Windows".into() } else { manifest.name.clone() };
        let icon = path.and_then(|p| {
            let mut icon = HICON::default();
            let p = sys::wide(&p);
            let n = unsafe { ExtractIconExW(PCWSTR(p.as_ptr()), 0, Some(&mut icon), None, 1) };
            (n > 0 && !icon.is_invalid()).then_some(icon)
        });
        Self { id, title, manifest, icon }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        if let Some(i) = self.icon {
            let _ = unsafe { DestroyIcon(i) };
        }
    }
}

pub enum Out {
    Nothing,
    Close,
    /// Another application is shown.
    Selected,
}

struct Theme {
    back: COLORREF,
    content: COLORREF,
    ink: COLORREF,
    faint: COLORREF,
    line: COLORREF,
    cap: COLORREF,
    accent: COLORREF,
}

/// A row with its place in the scrolled list.
struct Item {
    row: Row,
    top: i32,
    height: i32,
}

/// Fonts and the picture that is painted.
struct Gdi {
    dc: HDC,
    bitmap: HBITMAP,
    size: (i32, i32),
    body: HFONT,
    bold: HFONT,
    small: HFONT,
    icons: HFONT,
}
impl Drop for Gdi {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            for o in [self.bitmap.into(), self.body.into(), self.bold.into(), self.small.into(), self.icons.into()] {
                let _ = DeleteObject(o);
            }
        }
    }
}

pub struct Card {
    pub hwnd: HWND,
    apps: Vec<App>,
    selected: usize,
    query: String,
    scroll: i32,
    items: Vec<Item>,
    pins: Value,
    pins_path: PathBuf,
    theme: Theme,
    scale: f32,
    gdi: Gdi,
    key_name: fn(u32) -> String,
}

fn rgb(v: u32) -> COLORREF {
    COLORREF((v >> 16) | (v & 0xFF00) | (v & 0xFF) << 16)
}
fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT { left, top, right: left + width, bottom: top + height }
}

impl Card {
    pub fn new(apps: Vec<App>, pins_path: PathBuf, dark: bool, scale: f32, key_name: fn(u32) -> String) -> Result<Self> {
        let accent = ui_color(if dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 });
        let accent = accent.map_or(rgb(0x0078D4), |c| rgb((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32));
        let [back, content, ink, faint, line, cap] = if dark { [0x202020, 0x272727, 0xFFFFFF, 0xC5C5C5, 0x3A3A3A, 0x373737] } else { [0xF3F3F3, 0xFBFBFB, 0x1B1B1B, 0x606060, 0xE0E0E0, 0xFFFFFF] }.map(rgb);
        let theme = Theme { back, content, ink, faint, line, cap, accent };
        let font = |size: i32, weight: i32, face: PCWSTR| unsafe { CreateFontW(-(size as f32 * scale).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face) };
        let pins = Store::read(&pins_path).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
        let hwnd = sys::create_panel(WS_EX_TOPMOST, RECT::default())?;
        sys::panel_cursor(hwnd, Some(IDC_ARROW));
        let round = DWMWCP_ROUND;
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const _, 4) };
        let gdi = Gdi {
            dc: unsafe { CreateCompatibleDC(None) },
            bitmap: HBITMAP::default(),
            size: (0, 0),
            body: font(14, 400, w!("Segoe UI")),
            bold: font(14, 600, w!("Segoe UI")),
            small: font(12, 400, w!("Segoe UI")),
            icons: font(16, 400, w!("Segoe Fluent Icons")),
        };
        Ok(Self { hwnd, apps, selected: 0, query: String::new(), scroll: 0, items: vec![], pins, pins_path, theme, scale, gdi, key_name })
    }

    pub fn uses_taskbar(&self) -> bool {
        self.apps.get(self.selected).is_some_and(|a| a.manifest.uses_taskbar())
    }

    /// Moves it, and paints it again if its size changed.
    pub fn place(&mut self, r: Rect) {
        let size = (r.right - r.left, r.bottom - r.top);
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), r.left, r.top, size.0, size.1, SWP_NOACTIVATE) };
        if size != self.gdi.size {
            unsafe {
                let screen = GetDC(None);
                let bitmap = CreateCompatibleBitmap(screen, size.0.max(1), size.1.max(1));
                SelectObject(self.gdi.dc, bitmap.into());
                let _ = DeleteObject(self.gdi.bitmap.into());
                ReleaseDC(None, screen);
                self.gdi.bitmap = bitmap;
            }
            self.gdi.size = size;
            self.layout();
            self.paint();
        }
    }

    pub fn show(&self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOW) };
        self.present();
    }

    pub fn present(&self) {
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = BitBlt(dc, 0, 0, self.gdi.size.0, self.gdi.size.1, Some(self.gdi.dc), 0, 0, SRCCOPY);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }

    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    /// Left and width of the list.
    fn list(&self) -> (i32, i32) {
        (self.px(RAIL), self.gdi.size.0 - self.px(RAIL))
    }
    fn viewport(&self) -> i32 {
        self.gdi.size.1 - self.px(HEADER)
    }
    fn name_width(&self) -> i32 {
        (self.list().1 - self.px(PAD * 3 + KEYS)).max(1)
    }

    fn text(&self, text: &str, font: HFONT, ink: COLORREF, mut r: RECT, format: DRAW_TEXT_FORMAT) -> i32 {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        if text.is_empty() {
            return 0;
        }
        unsafe {
            SelectObject(self.gdi.dc, font.into());
            SetTextColor(self.gdi.dc, ink);
            SetBkMode(self.gdi.dc, TRANSPARENT);
            DrawTextW(self.gdi.dc, &mut text, &mut r, format | DT_NOPREFIX)
        }
    }
    fn wrapped_height(&self, text: &str, font: HFONT, width: i32) -> i32 {
        let mut r = rect(0, 0, width, 0);
        let mut text: Vec<u16> = text.encode_utf16().collect();
        if text.is_empty() {
            return 0;
        }
        unsafe {
            SelectObject(self.gdi.dc, font.into());
            DrawTextW(self.gdi.dc, &mut text, &mut r, DT_WORDBREAK | DT_CALCRECT | DT_NOPREFIX)
        }
    }
    fn width_of(&self, text: &str, font: HFONT) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            SelectObject(self.gdi.dc, font.into());
            let _ = GetTextExtentPoint32W(self.gdi.dc, &text, &mut size);
        }
        size.cx
    }
    fn fill(&self, r: RECT, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(self.gdi.dc, &r, brush);
            let _ = DeleteObject(brush.into());
        }
    }
    fn round(&self, r: RECT, radius: i32, fill: COLORREF, border: COLORREF) {
        unsafe {
            let (brush, pen) = (CreateSolidBrush(fill), CreatePen(PS_SOLID, 1, border));
            let old = (SelectObject(self.gdi.dc, brush.into()), SelectObject(self.gdi.dc, pen.into()));
            let _ = RoundRect(self.gdi.dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
            SelectObject(self.gdi.dc, old.0);
            SelectObject(self.gdi.dc, old.1);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(pen.into());
        }
    }

    /// Where each key of an entry goes, relative to the column, and how tall they are together.
    fn caps(&self, e: &Entry) -> (Vec<(Cap, RECT)>, i32) {
        let (mut placed, mut y) = (vec![], 0);
        let (h, gap, column) = (self.px(CAP), self.px(4), self.px(KEYS));
        for chord in &e.chords {
            let mut x = 0;
            for cap in caps(chord, &self.key_name) {
                let inside = match &cap {
                    Cap::Text(t) => self.width_of(t, self.gdi.small),
                    Cap::Glyph(g) => self.width_of(g, self.gdi.icons),
                    Cap::WindowsLogo | Cap::Underlined => self.px(12),
                };
                let w = (inside + self.px(12)).max(h).min(column);
                if x > 0 && x + w > column {
                    (x, y) = (0, y + h + gap);
                }
                placed.push((cap, rect(x, y, w, h)));
                x += w + gap;
            }
            if x > 0 {
                y += h + gap;
            }
        }
        (placed, (y - gap).max(0))
    }

    fn layout(&mut self) {
        let pinned_now = self.apps.get(self.selected).map(|a| pinned(&self.pins, &a.id)).unwrap_or_default();
        let found = self.apps.get(self.selected).map_or_else(Vec::new, |a| rows(&a.manifest, &pinned_now, &self.query, &self.key_name));
        let width = self.list().1 - self.px(PAD * 2);
        let mut top = 0;
        self.items = found.into_iter().map(|row| {
            let height = match &row {
                Row::Pinned | Row::Recommended | Row::Section(_) | Row::Taskbar => self.px(48),
                Row::NothingPinned => self.px(28),
                Row::TaskbarNote => self.wrapped_height(&text_of(&row), self.gdi.body, width) + self.px(10),
                Row::Shortcut(e) => {
                    let mut name = self.wrapped_height(&e.name, self.gdi.body, self.name_width());
                    if let Some(d) = &e.description {
                        name += self.wrapped_height(d, self.gdi.small, self.name_width());
                    }
                    name.max(self.caps(e).1) + self.px(16)
                }
            };
            let item = Item { row, top, height };
            top += height;
            item
        }).collect();
        self.scroll_to(self.scroll);
    }

    fn scroll_to(&mut self, y: i32) {
        let end = self.items.last().map_or(0, |i| i.top + i.height + self.px(24));
        self.scroll = y.min(end - self.viewport()).max(0);
    }

    fn search_box(&self) -> RECT {
        let close = self.close_button();
        let left = self.px(PAD * 2 + 16) + self.width_of("Shortcut Guide", self.gdi.small) + self.px(PAD);
        let width = (close.left - self.px(12) - left).min(self.px(220)).max(0);
        rect(left, self.px(8), width, self.px(32))
    }
    fn close_button(&self) -> RECT {
        rect(self.gdi.size.0 - self.px(PAD + 32), self.px(8), self.px(32), self.px(32))
    }

    fn paint(&self) {
        let t = &self.theme;
        let (w, h) = self.gdi.size;
        let (left, width) = self.list();
        let head = self.px(HEADER);
        self.fill(rect(0, 0, w, h), t.back);
        self.round(rect(left, head, width + self.px(8), h - head + self.px(8)), self.px(8), t.content, t.line);
        let one = DT_SINGLELINE | DT_VCENTER;
        let visible = self.items.iter().filter(|i| i.top + i.height > self.scroll && i.top - self.scroll < self.viewport());
        unsafe {
            SaveDC(self.gdi.dc);
            IntersectClipRect(self.gdi.dc, left + 1, head + 1, w, h);
        }
        for item in visible {
            let y = head + item.top - self.scroll;
            let line = rect(left + self.px(PAD), y, width - self.px(PAD * 2), item.height);
            match &item.row {
                Row::Shortcut(e) => {
                    let name = rect(line.left, y + self.px(8), self.name_width(), item.height);
                    let used = self.text(&e.name, self.gdi.body, t.ink, name, DT_WORDBREAK);
                    if let Some(d) = &e.description {
                        self.text(d, self.gdi.small, t.faint, rect(name.left, name.top + used, self.name_width(), item.height), DT_WORDBREAK);
                    }
                    let (keys, tall) = self.caps(e);
                    let (kx, ky) = (line.right - self.px(KEYS), y + (item.height - tall) / 2);
                    for (cap, r) in keys {
                        self.key(&cap, rect(r.left + kx, r.top + ky, r.right - r.left, r.bottom - r.top));
                    }
                    self.fill(rect(left + 1, y + item.height - 1, width, 1), t.line);
                }
                Row::NothingPinned => drop(self.text(&text_of(&item.row), self.gdi.body, t.faint, line, DT_SINGLELINE)),
                Row::TaskbarNote => drop(self.text(&text_of(&item.row), self.gdi.body, t.faint, line, DT_WORDBREAK)),
                row => drop(self.text(&text_of(row), self.gdi.bold, t.ink, rect(line.left, y + self.px(20), line.right - line.left, self.px(22)), one | DT_END_ELLIPSIS)),
            }
        }
        if self.items.is_empty() && !self.query.trim().is_empty() {
            self.text(tr("No results", "Sin resultados"), self.gdi.body, t.faint, rect(left + self.px(PAD), head + self.px(16), width, self.px(24)), one);
        }
        unsafe {
            let _ = RestoreDC(self.gdi.dc, -1);
        }
        // Where we are in a long list.
        let end = self.items.last().map_or(0, |i| i.top + i.height + self.px(24));
        if end > self.viewport() {
            let view = self.viewport();
            let thumb = (view * view / end).max(self.px(24));
            let y = head + (view - thumb) * self.scroll / (end - view);
            self.fill(rect(w - self.px(4), y, self.px(2), thumb), t.faint);
        }

        self.text("\u{E765}", self.gdi.icons, t.accent, rect(self.px(PAD), 0, self.px(20), head), one);
        self.text("Shortcut Guide", self.gdi.small, t.ink, rect(self.px(PAD * 2 + 16), 0, w, head), one);
        let search = self.search_box();
        self.round(search, self.px(4), t.content, t.line);
        self.fill(rect(search.left + 2, search.bottom - 2, search.right - search.left - 4, 2), t.accent);
        let inner = rect(search.left + self.px(8), search.top, search.right - search.left - self.px(32), search.bottom - search.top);
        if self.query.is_empty() {
            self.text(tr("Search shortcuts", "Buscar accesos directos"), self.gdi.body, t.faint, inner, one | DT_END_ELLIPSIS);
        } else {
            self.text(&self.query, self.gdi.body, t.ink, inner, one);
        }
        let caret = (inner.left + self.width_of(&self.query, self.gdi.body)).min(inner.right);
        self.fill(rect(caret, search.top + self.px(7), 1, self.px(18)), t.ink);
        self.text("\u{E721}", self.gdi.icons, t.faint, rect(search.right - self.px(24), search.top, self.px(20), self.px(32)), one);
        self.text("\u{E711}", self.gdi.icons, t.ink, self.close_button(), one | DT_CENTER);

        for (i, app) in self.apps.iter().enumerate() {
            let tab = rect(self.px(4), head + self.px(TAB) * i as i32, self.px(RAIL - 8), self.px(TAB - 4));
            if i == self.selected {
                self.round(tab, self.px(4), t.content, t.line);
                self.fill(rect(tab.left, tab.top + self.px(16), self.px(3), self.px(24)), t.accent);
            }
            let (x, y, size) = ((tab.left + tab.right - self.px(20)) / 2, tab.top + self.px(8), self.px(20));
            match app.icon {
                Some(icon) => drop(unsafe { DrawIconEx(self.gdi.dc, x, y, icon, size, size, 0, None, DI_NORMAL) }),
                None if app.id == SHELL => self.logo(rect(x, y, size, size), t.ink),
                None => drop(self.text("\u{EB91}", self.gdi.icons, t.ink, rect(x, y, size, size), one | DT_CENTER)),
            }
            self.text(&app.title, self.gdi.small, t.ink, rect(tab.left, tab.top + self.px(34), tab.right - tab.left, self.px(18)), one | DT_CENTER | DT_END_ELLIPSIS);
        }
        self.present();
    }

    fn logo(&self, r: RECT, color: COLORREF) {
        let side = ((r.right - r.left) - 2) / 2;
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            self.fill(rect(r.left + x * (side + 2), r.top + y * (side + 2), side, side), color);
        }
    }

    fn key(&self, cap: &Cap, r: RECT) {
        let t = &self.theme;
        self.round(r, self.px(4), t.cap, t.line);
        let center = DT_SINGLELINE | DT_VCENTER | DT_CENTER;
        let (mid, size) = (((r.left + r.right) / 2, (r.top + r.bottom) / 2), self.px(12));
        match cap {
            Cap::Text(s) => drop(self.text(s, self.gdi.small, t.faint, r, center | DT_END_ELLIPSIS)),
            Cap::Glyph(g) => drop(self.text(g, self.gdi.icons, t.faint, r, center)),
            Cap::WindowsLogo => self.logo(rect(mid.0 - size / 2, mid.1 - size / 2, size, size), t.faint),
            Cap::Underlined => {
                self.text("A", self.gdi.small, t.faint, r, center);
                self.fill(rect(mid.0 - size / 3, r.bottom - self.px(5), size * 2 / 3, 1), t.faint);
            }
        }
    }

    fn select(&mut self, i: usize) -> Out {
        if i == self.selected || i >= self.apps.len() {
            return Out::Nothing;
        }
        (self.selected, self.scroll) = (i, 0);
        self.layout();
        self.paint();
        Out::Selected
    }

    fn search(&mut self, query: String) {
        (self.query, self.scroll) = (query, 0);
        self.layout();
        self.paint();
    }

    /// Menu to pin or unpin the shortcut under the pointer.
    fn pin_menu(&mut self, x: i32, y: i32) {
        let at = y - self.px(HEADER) + self.scroll;
        if x < self.list().0 || y < self.px(HEADER) {
            return;
        }
        let Some(Row::Shortcut(entry)) = self.items.iter().find(|i| (i.top..i.top + i.height).contains(&at)).map(|i| i.row.clone()) else { return };
        let Some(app) = self.apps.get(self.selected) else { return };
        let label = if pinned(&self.pins, &app.id).contains(&entry) { tr("Unpin", "Desanclar") } else { tr("Pin", "Anclar") };
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let label = sys::wide(label);
            let _ = AppendMenuW(menu, MF_STRING, MENU_PIN, PCWSTR(label.as_ptr()));
            let p = sys::cursor();
            let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, self.hwnd, None);
            let _ = DestroyMenu(menu);
            id.0 as usize
        };
        if chosen == MENU_PIN {
            toggle_pin(&mut self.pins, &app.id, &entry);
            if let Some(folder) = self.pins_path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            log_err("save pinned shortcuts", Store::write(&self.pins_path, &self.pins));
            self.layout();
            self.paint();
        }
    }

    pub fn message(&mut self, msg: u32, wp: usize, lp: isize) -> Result<Out> {
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        let vk = VIRTUAL_KEY(wp as u16);
        match msg {
            // Something else was clicked or started.
            WM_ACTIVATE if wp as u16 == WA_INACTIVE as u16 => return Ok(Out::Close),
            WM_CLOSE => return Ok(Out::Close),
            WM_LBUTTONUP => {
                let p = POINT { x, y };
                if sys::inside(&self.close_button(), p) {
                    return Ok(Out::Close);
                }
                if x < self.list().0 && y >= self.px(HEADER) {
                    return Ok(self.select(((y - self.px(HEADER)) / self.px(TAB)) as usize));
                }
            }
            WM_RBUTTONUP => self.pin_menu(x, y),
            WM_MOUSEWHEEL => {
                let notches = (wp >> 16) as i16 as i32;
                self.scroll_to(self.scroll - notches * self.px(60) / 120);
                self.paint();
            }
            WM_KEYDOWN => {
                let page = self.viewport();
                let to = match vk {
                    VK_ESCAPE if self.query.is_empty() => return Ok(Out::Close),
                    VK_ESCAPE => {
                        self.search(String::new());
                        return Ok(Out::Nothing);
                    }
                    VK_TAB if !self.apps.is_empty() => {
                        let step = if sys::is_down(VK_SHIFT) { self.apps.len() - 1 } else { 1 };
                        return Ok(self.select((self.selected + step) % self.apps.len()));
                    }
                    VK_UP => self.scroll - self.px(40),
                    VK_DOWN => self.scroll + self.px(40),
                    VK_PRIOR => self.scroll - page,
                    VK_NEXT => self.scroll + page,
                    VK_HOME => 0,
                    VK_END => i32::MAX / 2,
                    _ => return Ok(Out::Nothing),
                };
                self.scroll_to(to);
                self.paint();
            }
            WM_CHAR => {
                let mut query = self.query.clone();
                match char::from_u32(wp as u32) {
                    Some('\u{8}') => drop(query.pop()),
                    // Ctrl+Backspace.
                    Some('\u{7f}') => query.clear(),
                    Some(c) if !c.is_control() => query.push(c),
                    _ => return Ok(Out::Nothing),
                }
                self.search(query);
            }
            _ => {}
        }
        Ok(Out::Nothing)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Text of the rows that are not shortcuts.
fn text_of(row: &Row) -> String {
    match row {
        Row::Pinned => tr("Pinned shortcuts", "Accesos directos anclados"),
        Row::NothingPinned => tr("No pinned shortcuts", "No hay accesos directos anclados"),
        Row::Recommended => tr("Recommended shortcuts", "Accesos directos recomendados"),
        Row::Taskbar => tr("Taskbar shortcuts", "Accesos directos de la barra de tareas"),
        Row::TaskbarNote => tr("In combination with the number shown above the taskbar", "En combinación con el número que aparece sobre la barra de tareas"),
        Row::Section(name) => return name.clone(),
        Row::Shortcut(e) => return e.name.clone(),
    }
    .into()
}
