//! What each module's page shows. A module without an entry here still gets a page with its switch,
//! so adding one is: an entry in `PAGES` with the property names and defaults of PowerToys.
use crate::settings::Hotkey;

pub type Text = (&'static str, &'static str);

pub enum Kind {
    Heading,
    Switch(bool),
    Number { default: i32, min: i32, max: i32 },
    Slider { default: f64, min: f64, max: f64, step: f64 },
    /// Saved as the position of the chosen option.
    Choice { default: i32, options: &'static [Text] },
    /// Saved as the chosen word.
    Names { default: &'static str, options: &'static [&'static str] },
    Color { default: &'static str, alpha: bool },
    Keys(Hotkey),
    Text,
    /// Excluded applications, one per line.
    Apps,
}

pub struct Field {
    pub key: &'static str,
    pub title: Text,
    pub desc: Text,
    pub kind: Kind,
    /// Shown only while this property (and its default) has this value; switches count as 0 or 1.
    pub when: Option<(&'static str, i64, i64)>,
}

/// How PowerToys writes a property that is not in the file yet.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    /// `"key": x`
    Bare,
    /// `"key": {"value": x}`, except shortcuts.
    Wrapped,
    /// Shortcuts too.
    AllWrapped,
}

pub struct Page {
    pub key: &'static str,
    pub icon: char,
    pub desc: Text,
    pub shape: Shape,
    /// Version PowerToys expects in a new file.
    pub version: &'static str,
    pub fields: &'static [Field],
}

pub fn of(key: &str) -> Option<&'static Page> {
    PAGES.iter().find(|p| p.key == key)
}

const fn field(key: &'static str, title: Text, kind: Kind) -> Field {
    Field { key, title, desc: ("", ""), kind, when: None }
}
const fn heading(en: &'static str, es: &'static str) -> Field {
    field("", (en, es), Kind::Heading)
}
const fn switch(key: &'static str, default: bool, en: &'static str, es: &'static str) -> Field {
    field(key, (en, es), Kind::Switch(default))
}
const fn number(key: &'static str, (default, min, max): (i32, i32, i32), en: &'static str, es: &'static str) -> Field {
    field(key, (en, es), Kind::Number { default, min, max })
}
const fn percent(key: &'static str, default: i32, en: &'static str, es: &'static str) -> Field {
    field(key, (en, es), Kind::Slider { default: default as f64, min: 0., max: 100., step: 1. })
}
const fn color(key: &'static str, default: &'static str, alpha: bool, en: &'static str, es: &'static str) -> Field {
    field(key, (en, es), Kind::Color { default, alpha })
}
const fn shortcut(key: &'static str, keys: Hotkey, en: &'static str, es: &'static str) -> Field {
    field(key, (en, es), Kind::Keys(keys))
}
const fn activation(key: &'static str, keys: Hotkey) -> Field {
    shortcut(key, keys, "Activation shortcut", "Atajo de activación")
}
const fn win(ctrl: bool, shift: bool, alt: bool, key: u8) -> Hotkey {
    Hotkey { win: true, ctrl, shift, alt, key }
}
const fn apps(key: &'static str) -> Field {
    Field { key, title: ("Excluded apps", "Aplicaciones excluidas"), desc: ("One program name or window title per line.", "Un nombre de programa o título de ventana por línea."), kind: Kind::Apps, when: None }
}
const fn only(f: Field, key: &'static str, default: i64, value: i64) -> Field {
    Field { when: Some((key, default, value)), ..f }
}
const fn note(f: Field, en: &'static str, es: &'static str) -> Field {
    Field { desc: (en, es), ..f }
}
const GAME: (&str, &str) = ("Do not activate in game mode", "No activar en modo juego");
const AUTO: (&str, &str) = ("Turn on when ToysRust starts", "Activar al iniciar ToysRust");
const CLICK: &[Text] = &[("Copy and open the editor", "Copiar y abrir el editor"), ("Copy and close", "Copiar y cerrar"), ("Close", "Cerrar")];

pub const PAGES: &[Page] = &[
    Page {
        key: "AlwaysOnTop",
        icon: '\u{E718}',
        desc: ("Keeps the active window above all others.", "Mantiene la ventana activa por encima de las demás."),
        shape: Shape::AllWrapped,
        version: "1.0",
        fields: &[
            heading("Shortcuts", "Atajos"),
            shortcut("hotkey", win(true, false, false, b'T'), "Pin or unpin the window", "Fijar o soltar la ventana"),
            shortcut("increase-opacity-hotkey", win(true, false, false, 0xBB), "More opaque", "Más opaca"),
            shortcut("decrease-opacity-hotkey", win(true, false, false, 0xBD), "More transparent", "Más transparente"),
            heading("Frame", "Marco"),
            switch("frame-enabled", true, "Frame around pinned windows", "Marco alrededor de las ventanas fijadas"),
            switch("frame-accent-color", true, "Use the accent color of Windows", "Usar el color de énfasis de Windows"),
            only(color("frame-color", "#0099cc", false, "Frame color", "Color del marco"), "frame-accent-color", 1, 0),
            number("frame-thickness", (4, 1, 100), "Thickness", "Grosor"),
            percent("frame-opacity", 100, "Frame opacity (%)", "Opacidad del marco (%)"),
            switch("round-corners-enabled", true, "Round corners", "Esquinas redondeadas"),
            heading("Behavior", "Comportamiento"),
            switch("sound-enabled", true, "Play a sound", "Reproducir un sonido"),
            switch("do-not-activate-on-game-mode", true, GAME.0, GAME.1),
            switch("show-in-system-menu", false, "Add to the window menu", "Añadir al menú de la ventana"),
            apps("excluded-apps"),
        ],
    },
    Page {
        key: "Awake",
        icon: '\u{E708}',
        desc: ("Keeps the computer awake without changing the power plan.", "Mantiene el equipo despierto sin cambiar el plan de energía."),
        shape: Shape::Bare,
        version: "1.0",
        fields: &[
            field("mode", ("Mode", "Modo"), Kind::Choice { default: 0, options: &[
                ("Use the power plan", "Según el plan de energía"),
                ("Indefinitely", "Indefinidamente"),
                ("For a while", "Durante un tiempo"),
                ("Until a date", "Hasta una fecha"),
            ] }),
            only(number("intervalHours", (0, 0, 100_000), "Hours", "Horas"), "mode", 0, 2),
            only(number("intervalMinutes", (1, 0, 100_000), "Minutes", "Minutos"), "mode", 0, 2),
            only(note(field("expirationDateTime", ("Until", "Hasta"), Kind::Text), "Date and time, such as 2030-01-31T18:00:00+01:00.", "Fecha y hora, como 2030-01-31T18:00:00+01:00."), "mode", 0, 3),
            switch("keepDisplayOn", false, "Keep the screen on", "Mantener la pantalla encendida"),
            switch("allowDisplayOffWhileLocked", true, "Let the screen turn off while locked", "Permitir que se apague la pantalla si está bloqueado"),
        ],
    },
    Page {
        key: "ColorPicker",
        icon: '\u{E790}',
        desc: ("Copies the color of any pixel on screen.", "Copia el color de cualquier píxel de la pantalla."),
        shape: Shape::Bare,
        version: "2.1",
        fields: &[
            activation("ActivationShortcut", win(false, true, false, b'C')),
            field("copiedcolorrepresentation", ("Copied format", "Formato copiado"), Kind::Names { default: "HEX", options: &[
                "HEX", "RGB", "HSL", "HSV", "CMYK", "HSB", "HSI", "HWB", "NCol", "CIEXYZ", "CIELAB", "Oklab", "Oklch", "VEC4", "Decimal", "HEX Int",
            ] }),
            heading("Mouse buttons", "Botones del ratón"),
            field("primaryclickaction", ("Main button", "Botón principal"), Kind::Choice { default: 1, options: CLICK }),
            field("middleclickaction", ("Middle button", "Botón central"), Kind::Choice { default: 1, options: CLICK }),
            field("secondaryclickaction", ("Secondary button", "Botón secundario"), Kind::Choice { default: 2, options: CLICK }),
            number("colorhistorylimit", (20, 0, 1000), "Colors to remember", "Colores que se recuerdan"),
        ],
    },
    Page {
        key: "FindMyMouse",
        icon: '\u{E962}',
        desc: ("Puts a spotlight on the pointer.", "Ilumina la posición del puntero."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            field("activation_method", ("Activate with", "Activar con"), Kind::Choice { default: 0, options: &[
                ("Left Ctrl twice", "Ctrl izquierdo dos veces"),
                ("Right Ctrl twice", "Ctrl derecho dos veces"),
                ("Shaking the mouse", "Agitando el ratón"),
                ("A shortcut", "Un atajo"),
            ] }),
            only(activation("activation_shortcut", win(false, true, false, b'F')), "activation_method", 0, 3),
            switch("include_win_key", false, "Require the Windows key too", "Exigir también la tecla Windows"),
            switch("do_not_activate_on_game_mode", true, GAME.0, GAME.1),
            only(number("shaking_minimum_distance", (1000, 1, 100_000), "Minimum distance to shake", "Distancia mínima al agitar"), "activation_method", 0, 2),
            only(number("shaking_interval_ms", (1000, 1, 60_000), "Shake interval (ms)", "Intervalo del agitado (ms)"), "activation_method", 0, 2),
            only(number("shaking_factor", (400, 1, 100_000), "Shake factor (%)", "Factor de agitado (%)"), "activation_method", 0, 2),
            heading("Appearance", "Apariencia"),
            color("background_color", "#80000000", true, "Background color", "Color de fondo"),
            color("spotlight_color", "#80FFFFFF", true, "Spotlight color", "Color del foco"),
            number("spotlight_radius", (100, 1, 2000), "Spotlight radius", "Radio del foco"),
            number("spotlight_initial_zoom", (9, 1, 50), "Initial zoom", "Ampliación inicial"),
            number("animation_duration_ms", (500, 1, 10_000), "Animation (ms)", "Animación (ms)"),
            apps("excluded_apps"),
        ],
    },
    Page {
        key: "MouseHighlighter",
        icon: '\u{E7C9}',
        desc: ("Shows where you click.", "Muestra dónde haces clic."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            activation("activation_shortcut", win(false, true, false, b'H')),
            field("auto_activate", AUTO, Kind::Switch(false)),
            heading("Colors", "Colores"),
            color("left_button_click_color", "#a6BFFF00", true, "Left button", "Botón izquierdo"),
            color("right_button_click_color", "#a600BFFF", true, "Right button", "Botón derecho"),
            color("always_color", "#00FF0000", true, "Always shown around the pointer", "Siempre visible junto al puntero"),
            switch("spotlight_mode", false, "Spotlight mode", "Modo foco"),
            heading("Ripples and circles", "Ondas y círculos"),
            switch("ripple_mode", true, "Ripples", "Ondas"),
            only(number("ripple_size", (60, 1, 2000), "Ripple size", "Tamaño de la onda"), "ripple_mode", 1, 1),
            only(field("ripple_intensity", ("Ripple intensity", "Intensidad de la onda"), Kind::Slider { default: 0.7, min: 0.15, max: 1.35, step: 0.05 }), "ripple_mode", 1, 1),
            only(number("ripple_duration_ms", (480, 60, 2000), "Ripple duration (ms)", "Duración de la onda (ms)"), "ripple_mode", 1, 1),
            only(switch("ripple_show_drag_trail", true, "Trail while dragging", "Estela al arrastrar"), "ripple_mode", 1, 1),
            only(switch("ripple_show_release_pulse", true, "Pulse on release", "Pulso al soltar"), "ripple_mode", 1, 1),
            number("highlight_radius", (30, 1, 2000), "Circle radius", "Radio del círculo"),
            number("highlight_fade_delay_ms", (400, 1, 60_000), "Fade delay (ms)", "Espera antes de desvanecerse (ms)"),
            number("highlight_fade_duration_ms", (400, 1, 60_000), "Fade duration (ms)", "Duración del desvanecido (ms)"),
        ],
    },
    Page {
        key: "MousePointerCrosshairs",
        icon: '\u{E81D}',
        desc: ("Draws lines that cross at the pointer.", "Dibuja líneas que se cruzan en el puntero."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            activation("activation_shortcut", win(false, false, true, b'P')),
            field("auto_activate", AUTO, Kind::Switch(false)),
            heading("Appearance", "Apariencia"),
            color("crosshairs_color", "#FF0000", false, "Color", "Color"),
            color("crosshairs_border_color", "#FFFFFF", false, "Border color", "Color del borde"),
            percent("crosshairs_opacity", 75, "Opacity (%)", "Opacidad (%)"),
            number("crosshairs_radius", (20, 0, 500), "Gap around the pointer", "Hueco alrededor del puntero"),
            number("crosshairs_thickness", (5, 1, 50), "Thickness", "Grosor"),
            number("crosshairs_border_size", (1, 0, 50), "Border size", "Grosor del borde"),
            field("crosshairs_orientation", ("Lines", "Líneas"), Kind::Choice { default: 0, options: &[("Both", "Ambas"), ("Vertical only", "Solo vertical"), ("Horizontal only", "Solo horizontal")] }),
            switch("crosshairs_auto_hide", false, "Hide together with the pointer", "Ocultar junto con el puntero"),
            switch("crosshairs_is_fixed_length_enabled", false, "Fixed length", "Longitud fija"),
            only(number("crosshairs_fixed_length", (1, 1, 10_000), "Length", "Longitud"), "crosshairs_is_fixed_length_enabled", 0, 1),
        ],
    },
];
