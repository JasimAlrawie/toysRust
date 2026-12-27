//! What each module's page shows. A module without an entry here still gets a page with its switch,
//! so adding one is: an entry in `PAGES` with the property names and defaults of PowerToys.
use super::Window;
use crate::editors::Editor;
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
    /// Saved as the word of the chosen option, shown with its text.
    Words { default: &'static str, options: &'static [(&'static str, Text)] },
    /// Any number of options: their words joined with commas, or `ALL`.
    Set(&'static [(&'static str, Text)]),
    /// `{"width": x, "height": y}`
    Size { width: i32, height: i32 },
    Color { default: &'static str, alpha: bool },
    Keys(Hotkey),
    Text,
    /// Excluded applications, one per line.
    Apps,
    /// A button that opens a window of the module.
    Open(Window),
}

pub struct Field {
    pub key: &'static str,
    pub title: Text,
    pub desc: Text,
    pub kind: Kind,
    /// Shown only while this property (and its default) has this value; switches count as 0 or 1.
    pub when: Option<(&'static str, i64, i64)>,
    /// The same for a property that holds a word: (key, default, word).
    pub word: Option<(&'static str, &'static str, &'static str)>,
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
    /// All but these.
    Except(&'static [&'static str]),
    /// `"key": x` at the top level of a file of its own, not settings.json.
    Flat(&'static str),
    /// Wrapped, except these keys, which are at the top level of a second file, wrapped too.
    Split(&'static str, &'static [&'static str]),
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
    Field { key, title, desc: ("", ""), kind, when: None, word: None }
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
    Field { key, title: ("Excluded apps", "Aplicaciones excluidas"), desc: ("One program name or window title per line.", "Un nombre de programa o título de ventana por línea."), kind: Kind::Apps, when: None, word: None }
}
const fn only(f: Field, key: &'static str, default: i64, value: i64) -> Field {
    Field { when: Some((key, default, value)), ..f }
}
const fn only_word(f: Field, key: &'static str, default: &'static str, want: &'static str) -> Field {
    Field { word: Some((key, default, want)), ..f }
}
const fn note(f: Field, en: &'static str, es: &'static str) -> Field {
    Field { desc: (en, es), ..f }
}
const NO_KEYS: Hotkey = Hotkey { win: false, ctrl: false, shift: false, alt: false, key: 0 };
/// The rows of one of Advanced Paste's file actions, hidden with their group.
const fn file_action(key: &'static str, en: &'static str, es: &'static str) -> Field {
    only(switch(key, false, en, es), "additional-actions/paste-as-file/isShown", 1, 1)
}
const fn file_keys(key: &'static str, shown: &'static str, en: &'static str, es: &'static str) -> Field {
    only(shortcut(key, NO_KEYS, en, es), shown, 0, 1)
}
const GAME: (&str, &str) = ("Do not activate in game mode", "No activar en modo juego");
const AUTO: (&str, &str) = ("Turn on when ToysRust starts", "Activar al iniciar ToysRust");
const CLICK: &[Text] = &[("Copy and open the editor", "Copiar y abrir el editor"), ("Copy and close", "Copiar y cerrar"), ("Close", "Cerrar")];
const ACTIVATE: &[Text] = &[("Open the editor", "Abrir el editor"), ("Pick a color", "Elegir un color")];

const SCHEDULES: &[(&str, Text)] = &[
    ("Off", ("Off", "Desactivado")),
    ("FixedHours", ("Fixed hours", "Horas fijas")),
    ("SunsetToSunrise", ("Sunset to sunrise", "Del anochecer al amanecer")),
    ("FollowNightLight", ("Follow Night light", "Seguir la luz nocturna")),
];
const fn custom(f: Field) -> Field {
    only_word(f, "preview_type", "Bezelled", "Custom")
}
/// Quick Accent's character sets, with the codes and names of PowerToys.
const LANGUAGES: &[(&str, Text)] = &[
    ("BE_CYRL", ("Belarusian Cyrillic", "Bielorruso cirílico")), ("BE", ("Belarusian Latin", "Bielorruso latino")), ("BG", ("Bulgarian", "Búlgaro")),
    ("CA", ("Catalan", "Catalán")), ("CRH", ("Crimean Tatar", "Tártaro de Crimea")), ("HR", ("Croatian", "Croata")), ("CUR", ("Currency", "Monedas")),
    ("CZ", ("Czech", "Checo")), ("DK", ("Danish", "Danés")), ("NL", ("Dutch", "Neerlandés")), ("EPO", ("Esperanto", "Esperanto")), ("EST", ("Estonian", "Estonio")),
    ("FI", ("Finnish", "Finés")), ("FR", ("French", "Francés")), ("GA", ("Gaeilge", "Irlandés")), ("GD", ("Gàidhlig", "Gaélico escocés")), ("DE", ("German", "Alemán")),
    ("EL", ("Greek", "Griego")), ("GRC", ("Greek Polytonic", "Griego politónico")), ("HE", ("Hebrew", "Hebreo")), ("HU", ("Hungarian", "Húngaro")),
    ("IS", ("Icelandic", "Islandés")), ("IPA", ("IPA", "AFI")), ("IT", ("Italian", "Italiano")), ("KU", ("Kurdish", "Kurdo")), ("LT", ("Lithuanian", "Lituano")),
    ("MK", ("Macedonian", "Macedonio")), ("MT", ("Maltese", "Maltés")), ("MI", ("Maori", "Maorí")), ("ROM", ("Middle Eastern Romanization", "Romanización (O. Próximo)")),
    ("NO", ("Norwegian", "Noruego")), ("PI", ("Pinyin", "Pinyin")), ("PJT", ("Pitjantjatjara", "Pitjantjatjara")), ("PL", ("Polish", "Polaco")), ("PT", ("Portuguese", "Portugués")),
    ("PIE", ("Proto Indo European", "Protoindoeuropeo")), ("RO", ("Romanian", "Rumano")), ("SR", ("Serbian", "Serbio")), ("SR_CYRL", ("Serbian Cyrillic", "Serbio cirílico")),
    ("SK", ("Slovak", "Eslovaco")), ("SL", ("Slovenian", "Esloveno")), ("SP", ("Spanish", "Español")), ("SPECIAL", ("Special Characters", "Caracteres especiales")),
    ("SV", ("Swedish", "Sueco")), ("TK", ("Turkish", "Turco")), ("VI", ("Vietnamese", "Vietnamita")), ("CY", ("Welsh", "Galés")),
];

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
            field("activationaction", ("The shortcut", "El atajo"), Kind::Choice { default: 1, options: ACTIVATE }),
            field("editor", ("Colors and formats", "Colores y formatos"), Kind::Open(Window::Colors)),
            field("copiedcolorrepresentation", ("Copied format", "Formato copiado"), Kind::Names { default: "HEX", options: &[
                "HEX", "RGB", "HSL", "HSV", "CMYK", "HSB", "HSI", "HWB", "NCol", "CIEXYZ", "CIELAB", "Oklab", "Oklch", "VEC4", "Decimal", "HEX Int",
            ] }),
            heading("Mouse buttons", "Botones del ratón"),
            field("primaryclickaction", ("Main button", "Botón principal"), Kind::Choice { default: 0, options: CLICK }),
            field("middleclickaction", ("Middle button", "Botón central"), Kind::Choice { default: 1, options: CLICK }),
            field("secondaryclickaction", ("Secondary button", "Botón secundario"), Kind::Choice { default: 2, options: CLICK }),
            number("colorhistorylimit", (20, 0, 1000), "Colors to remember", "Colores que se recuerdan"),
            heading("Appearance", "Apariencia"),
            switch("changecursor", false, "Cross pointer while picking", "Puntero en cruz al elegir"),
            switch("showcolorname", false, "Show the name of the color", "Mostrar el nombre del color"),
            switch("editoralwaysontop", true, "Keep the editor on top", "Mantener el editor siempre visible"),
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
    Page {
        key: "FancyZones",
        icon: '\u{F0E2}',
        desc: ("Arranges windows in zones.", "Coloca las ventanas en zonas."),
        shape: Shape::AllWrapped,
        version: "1.0",
        fields: &[
            heading("Dragging", "Al arrastrar"),
            switch("fancyzones_shiftDrag", true, "Hold Shift to show the zones", "Mantener Mayús para mostrar las zonas"),
            switch("fancyzones_mouseSwitch", false, "Another mouse button shows or hides them", "Otro botón del ratón las muestra u oculta"),
            switch("fancyzones_mouseMiddleClickSpanningMultipleZones", false, "Middle button selects several zones", "El botón central elige varias zonas"),
            switch("fancyzones_mouseWheelLayoutSwitch", false, "Mouse wheel changes the layout", "La rueda del ratón cambia el diseño"),
            switch("fancyzones_show_on_all_monitors", false, "Show the zones on all screens", "Mostrar las zonas en todas las pantallas"),
            switch("fancyzones_span_zones_across_monitors", false, "Let zones span several screens", "Permitir zonas que ocupen varias pantallas"),
            switch("fancyzones_makeDraggedWindowTransparent", true, "Make the dragged window transparent", "Hacer transparente la ventana arrastrada"),
            field("fancyzones_overlappingZonesAlgorithm", ("Where zones overlap", "Donde se solapan las zonas"), Kind::Choice { default: 0, options: &[
                ("Smallest zone", "La zona más pequeña"), ("Largest zone", "La zona más grande"), ("Split by position", "Según la posición"), ("Closest center", "El centro más cercano"),
            ] }),
            heading("Keyboard", "Teclado"),
            shortcut("fancyzones_editor_hotkey", win(false, true, false, 0xC0), "Open the layout editor", "Abrir el editor de diseños"),
            switch("use_cursorpos_editor_startupscreen", true, "Open the editor on the screen of the pointer", "Abrir el editor en la pantalla del puntero"),
            switch("fancyzones_monitorRotation", false, "Rotate windows across screens", "Rotar las ventanas entre pantallas"),
            only(shortcut("fancyzones_monitorRotation_hotkey", Hotkey { win: false, ctrl: false, shift: false, alt: true, key: b'X' }, "Hold it, then Left or Right", "Mantenerlo y pulsar Izquierda o Derecha"), "fancyzones_monitorRotation", 1, 1),
            switch("fancyzones_overrideSnapHotkeys", false, "Win + arrows move windows between zones", "Win + flechas mueven las ventanas entre zonas"),
            only(switch("fancyzones_moveWindowAcrossMonitors", false, "Also between screens", "También entre pantallas"), "fancyzones_overrideSnapHotkeys", 0, 1),
            only(switch("fancyzones_moveWindowsBasedOnPosition", false, "By position instead of zone number", "Según la posición y no el número de zona"), "fancyzones_overrideSnapHotkeys", 0, 1),
            switch("fancyzones_quickLayoutSwitch", true, "Quick layout shortcuts", "Atajos rápidos de diseños"),
            only(switch("fancyzones_flashZonesOnQuickSwitch", true, "Flash the zones on change", "Mostrar un momento las zonas al cambiar"), "fancyzones_quickLayoutSwitch", 1, 1),
            switch("fancyzones_windowSwitching", true, "Switch between windows of a zone", "Cambiar entre las ventanas de una zona"),
            only(shortcut("fancyzones_nextTab_hotkey", win(false, false, false, 0x22), "Next window", "Ventana siguiente"), "fancyzones_windowSwitching", 1, 1),
            only(shortcut("fancyzones_prevTab_hotkey", win(false, false, false, 0x21), "Previous window", "Ventana anterior"), "fancyzones_windowSwitching", 1, 1),
            heading("Window behavior", "Ventanas"),
            switch("fancyzones_displayOrWorkAreaChange_moveWindows", true, "Keep windows in their zones when the screens change", "Mantener las ventanas en su zona si cambian las pantallas"),
            switch("fancyzones_zoneSetChange_moveWindows", false, "Move windows when the layout changes", "Mover las ventanas al cambiar el diseño"),
            switch("fancyzones_appLastZone_moveWindows", false, "Open windows in their last zone", "Abrir las ventanas en su última zona"),
            switch("fancyzones_openWindowOnActiveMonitor", false, "Open windows on the active screen", "Abrir las ventanas en la pantalla activa"),
            switch("fancyzones_restoreSize", false, "Restore the size when leaving a zone", "Recuperar el tamaño al salir de una zona"),
            switch("fancyzones_allowChildWindowSnap", false, "Allow child windows", "Permitir ventanas secundarias"),
            switch("fancyzones_disableRoundCornersOnSnap", false, "Square corners inside zones", "Esquinas rectas dentro de las zonas"),
            heading("Appearance", "Apariencia"),
            percent("fancyzones_highlight_opacity", 50, "Opacity (%)", "Opacidad (%)"),
            switch("fancyzones_systemTheme", true, "Use the colors of Windows", "Usar los colores de Windows"),
            only(color("fancyzones_zoneColor", "#AACDFF", false, "Zone color", "Color de las zonas"), "fancyzones_systemTheme", 1, 0),
            only(color("fancyzones_zoneBorderColor", "#FFFFFF", false, "Border color", "Color del borde"), "fancyzones_systemTheme", 1, 0),
            only(color("fancyzones_zoneHighlightColor", "#008CFF", false, "Chosen zone color", "Color de la zona elegida"), "fancyzones_systemTheme", 1, 0),
            only(color("fancyzones_zoneNumberColor", "#000000", false, "Number color", "Color de los números"), "fancyzones_systemTheme", 1, 0),
            switch("fancyzones_showZoneNumber", true, "Show zone numbers", "Mostrar los números de zona"),
            switch("fancyzones_layoutNameLabelEnabled", true, "Show the layout name", "Mostrar el nombre del diseño"),
            apps("fancyzones_excluded_apps"),
        ],
    },
    Page {
        key: "CursorWrap",
        icon: '\u{E7AD}',
        desc: ("The pointer leaves one edge of the desktop and enters by the opposite one.", "El puntero sale por un borde del escritorio y entra por el opuesto."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            activation("activation_shortcut", win(false, false, true, b'U')),
            field("auto_activate", AUTO, Kind::Switch(false)),
            field("wrap_mode", ("Edges", "Bordes"), Kind::Choice { default: 0, options: &[("All", "Todos"), ("Top and bottom", "Arriba y abajo"), ("Left and right", "Izquierda y derecha")] }),
            field("activation_mode", ("Wrap", "Saltar"), Kind::Choice { default: 0, options: &[("Always", "Siempre"), ("While holding Ctrl", "Con Ctrl pulsado"), ("While holding Shift", "Con Mayús pulsado")] }),
            switch("disable_wrap_during_drag", true, "Not while dragging", "No saltar al arrastrar"),
            switch("disable_cursor_wrap_on_single_monitor", false, "Not with a single screen", "No saltar con una sola pantalla"),
            switch("disable_cursor_wrap_in_game_mode", false, GAME.0, GAME.1),
        ],
    },
    Page {
        key: "MouseButtonLock",
        icon: '\u{E72E}',
        desc: ("Hold a mouse button for a moment to keep it pressed.", "Mantén un botón del ratón un momento para dejarlo pulsado."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            switch("lmb_lock_enabled", false, "Left button", "Botón izquierdo"),
            switch("rmb_lock_enabled", true, "Right button", "Botón derecho"),
            switch("mmb_lock_enabled", false, "Middle button", "Botón central"),
            number("hold_duration_ms", (1200, 200, 60_000), "Hold time (ms)", "Tiempo de pulsación (ms)"),
            number("move_cancel_pixels", (5, 0, 10_000), "Movement that cancels it (pixels)", "Movimiento que lo cancela (píxeles)"),
        ],
    },
    Page {
        key: "AutoHideCursor",
        icon: '\u{ED1A}',
        desc: ("Hides the pointer while you do not use it.", "Oculta el puntero mientras no lo usas."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            switch("hide_on_typing", true, "Hide while typing", "Ocultar al escribir"),
            switch("hide_on_idle", false, "Hide when idle", "Ocultar si no se mueve"),
            only(number("idle_delay_ms", (5000, 1000, 60_000), "Idle time (ms)", "Tiempo sin moverse (ms)"), "hide_on_idle", 0, 1),
        ],
    },
    Page {
        key: "AltWindowCycle",
        icon: '\u{E8A7}',
        desc: ("Switches between the windows of the same program.", "Cambia entre las ventanas de un mismo programa."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            shortcut("next_window_shortcut", Hotkey { win: false, ctrl: false, shift: false, alt: true, key: 0xC0 }, "Next window", "Ventana siguiente"),
            shortcut("previous_window_shortcut", Hotkey { win: false, ctrl: false, shift: true, alt: true, key: 0xC0 }, "Previous window", "Ventana anterior"),
        ],
    },
    Page {
        key: "GrabAndMove",
        icon: '\u{E7C2}',
        desc: ("Moves and resizes windows from any point while holding a key.", "Mueve y cambia el tamaño de las ventanas desde cualquier punto con una tecla pulsada."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            field("modifierKey", ("Key to hold", "Tecla que se mantiene"), Kind::Choice { default: 0, options: &[("Alt", "Alt"), ("Windows", "Windows")] }),
            switch("useAltResize", true, "Resize with the right button", "Cambiar el tamaño con el botón derecho"),
            field("oppositeResizeModifier", ("Resize the opposite side too with", "Cambiar también el lado opuesto con"), Kind::Choice { default: 0, options: &[("Ctrl", "Ctrl"), ("Shift", "Mayús"), ("Never", "Nunca")] }),
            switch("shouldAbsorbAlt", true, "Do not open menus with that Alt", "Que ese Alt no abra menús"),
            switch("showGeometry", false, "Show position and size", "Mostrar posición y tamaño"),
            switch("doNotActivateOnGameMode", true, GAME.0, GAME.1),
            apps("excluded_apps"),
        ],
    },
    Page {
        key: "MouseJump",
        icon: '\u{E8B0}',
        desc: ("Shows a small picture of the desktop to jump anywhere with a click.", "Muestra una miniatura del escritorio para saltar a cualquier punto con un clic."),
        shape: Shape::Wrapped,
        version: "1.1",
        fields: &[
            activation("activation_shortcut", win(false, true, false, b'D')),
            field("thumbnail_size", ("Largest size of the preview", "Tamaño máximo de la vista previa"), Kind::Size { width: 1600, height: 1200 }),
            heading("Appearance", "Apariencia"),
            field("preview_type", ("Style", "Estilo"), Kind::Words { default: "Bezelled", options: &[("Compact", ("Compact", "Compacto")), ("Bezelled", ("Bezelled", "Con bisel")), ("Custom", ("Custom", "Personalizado"))] }),
            custom(color("background_color_1", "#0D57D2", false, "Background, first color", "Fondo, primer color")),
            custom(color("background_color_2", "#0344C0", false, "Background, second color", "Fondo, segundo color")),
            custom(number("border_thickness", (6, 0, 25), "Border thickness", "Grosor del borde")),
            custom(color("border_color", "#0078D4", false, "Border color", "Color del borde")),
            custom(number("border_3d_depth", (0, 0, 25), "Border depth", "Relieve del borde")),
            custom(number("border_padding", (4, 0, 25), "Padding", "Espacio interior")),
            custom(number("bezel_thickness", (15, 0, 25), "Bezel thickness", "Grosor del bisel")),
            custom(color("bezel_color", "#222222", false, "Bezel color", "Color del bisel")),
            custom(number("bezel_3d_depth", (3, 0, 25), "Bezel depth", "Relieve del bisel")),
            custom(number("screen_margin", (4, 0, 25), "Space between screens", "Espacio entre pantallas")),
            custom(color("screen_color_1", "#191970", false, "Screen, first color", "Pantalla, primer color")),
            custom(color("screen_color_2", "#191970", false, "Screen, second color", "Pantalla, segundo color")),
        ],
    },
    Page {
        key: "LightSwitch",
        icon: '\u{E793}',
        desc: ("Changes between the light and dark themes.", "Cambia entre el tema claro y el oscuro."),
        shape: Shape::AllWrapped,
        version: "1.0",
        fields: &[
            shortcut("toggle-theme-hotkey", win(true, true, false, b'D'), "Change the theme now", "Cambiar el tema ahora"),
            field("scheduleMode", ("Schedule", "Horario"), Kind::Words { default: "Off", options: SCHEDULES }),
            only_word(note(number("lightTime", (480, 0, 1439), "Light from", "Claro desde"), "Minutes after midnight.", "Minutos desde medianoche."), "scheduleMode", "Off", "FixedHours"),
            only_word(note(number("darkTime", (1200, 0, 1439), "Dark from", "Oscuro desde"), "Minutes after midnight.", "Minutos desde medianoche."), "scheduleMode", "Off", "FixedHours"),
            only_word(number("sunrise_offset", (0, -1439, 1439), "Minutes after sunrise", "Minutos después del amanecer"), "scheduleMode", "Off", "SunsetToSunrise"),
            only_word(number("sunset_offset", (0, -1439, 1439), "Minutes after sunset", "Minutos después del anochecer"), "scheduleMode", "Off", "SunsetToSunrise"),
            only_word(field("latitude", ("Latitude", "Latitud"), Kind::Text), "scheduleMode", "Off", "SunsetToSunrise"),
            only_word(field("longitude", ("Longitude", "Longitud"), Kind::Text), "scheduleMode", "Off", "SunsetToSunrise"),
            switch("changeSystem", true, "Taskbar and Start", "Barra de tareas e Inicio"),
            switch("changeApps", true, "Applications", "Aplicaciones"),
        ],
    },
    Page {
        key: "TextExtractor",
        icon: '\u{E8D2}',
        desc: ("Copies the text of any part of the screen.", "Copia el texto de cualquier parte de la pantalla."),
        shape: Shape::Bare,
        version: "1",
        fields: &[
            activation("ActivationShortcut", win(false, true, false, b'T')),
            note(field("PreferredLanguage", ("Language", "Idioma"), Kind::Text), "Name of a language installed in Windows. Empty: the one of the keyboard.", "Nombre de un idioma instalado en Windows. Vacío: el del teclado."),
        ],
    },
    Page {
        key: "CropAndLock",
        icon: '\u{E7A8}',
        desc: ("Makes a small window with part of another one.", "Crea una ventana pequeña con parte de otra."),
        shape: Shape::AllWrapped,
        version: "0.0.1",
        fields: &[
            shortcut("reparent-hotkey", win(true, true, false, b'R'), "Crop the window itself", "Recortar la propia ventana"),
            shortcut("thumbnail-hotkey", win(true, true, false, b'T'), "Live copy", "Copia en directo"),
            shortcut("screenshot-hotkey", win(true, true, false, b'S'), "Still picture", "Imagen fija"),
        ],
    },
    Page {
        key: "AdvancedPaste",
        icon: '\u{E77F}',
        desc: ("Pastes the clipboard as plain text, Markdown, JSON or a file.", "Pega el portapapeles como texto, Markdown, JSON o un archivo."),
        shape: Shape::Wrapped,
        version: "1",
        fields: &[
            heading("Window", "Ventana"),
            shortcut("advanced-paste-ui-hotkey", win(false, true, false, b'V'), "Open Advanced Paste", "Abrir Advanced Paste"),
            switch("EnableClipboardPreview", true, "Show what the clipboard holds", "Mostrar el contenido del portapapeles"),
            switch("ShowCustomPreview", true, "Preview the text read from an image", "Ver el texto leído de una imagen antes de pegar"),
            switch("CloseAfterLosingFocus", false, "Close when clicking elsewhere", "Cerrar al hacer clic fuera"),
            heading("Direct shortcuts", "Atajos directos"),
            shortcut("paste-as-plain-hotkey", win(true, false, true, b'V'), "Paste as plain text", "Pegar como texto sin formato"),
            shortcut("paste-as-markdown-hotkey", NO_KEYS, "Paste as markdown", "Pegar como Markdown"),
            shortcut("paste-as-json-hotkey", NO_KEYS, "Paste as JSON", "Pegar como JSON"),
            heading("Additional actions", "Acciones adicionales"),
            switch("additional-actions/image-to-text/isShown", false, "Image to text", "Imagen a texto"),
            only(shortcut("additional-actions/image-to-text/shortcut", NO_KEYS, "Shortcut", "Atajo"), "additional-actions/image-to-text/isShown", 0, 1),
            switch("additional-actions/paste-as-file/isShown", true, "Paste as file", "Pegar como archivo"),
            file_action("additional-actions/paste-as-file/paste-as-txt-file/isShown", "Paste as .txt file", "Pegar como archivo .txt"),
            file_keys("additional-actions/paste-as-file/paste-as-txt-file/shortcut", "additional-actions/paste-as-file/paste-as-txt-file/isShown", "Shortcut for .txt", "Atajo para .txt"),
            file_action("additional-actions/paste-as-file/paste-as-png-file/isShown", "Paste as .png file", "Pegar como archivo .png"),
            file_keys("additional-actions/paste-as-file/paste-as-png-file/shortcut", "additional-actions/paste-as-file/paste-as-png-file/isShown", "Shortcut for .png", "Atajo para .png"),
            file_action("additional-actions/paste-as-file/paste-as-jpg-file/isShown", "Paste as .jpg file", "Pegar como archivo .jpg"),
            file_keys("additional-actions/paste-as-file/paste-as-jpg-file/shortcut", "additional-actions/paste-as-file/paste-as-jpg-file/isShown", "Shortcut for .jpg", "Atajo para .jpg"),
            percent("paste-as-jpg-quality", 90, "JPEG quality", "Calidad del JPEG"),
            file_action("additional-actions/paste-as-file/paste-as-html-file/isShown", "Paste as .html file", "Pegar como archivo .html"),
            file_keys("additional-actions/paste-as-file/paste-as-html-file/shortcut", "additional-actions/paste-as-file/paste-as-html-file/isShown", "Shortcut for .html", "Atajo para .html"),
        ],
    },
    Page {
        key: "Keyboard Manager",
        icon: '\u{E92E}',
        desc: ("Keys and shortcuts that do something else.", "Teclas y atajos que hacen otra cosa."),
        shape: Shape::Wrapped,
        version: "1",
        fields: &[
            field("editor", ("Keys and shortcuts to remap", "Teclas y atajos reasignados"), Kind::Open(Window::Keyboard)),
            shortcut("EditorShortcut", crate::modules::KEYBOARD_EDITOR_SHORTCUT, "Shortcut that opens the editor", "Atajo que abre el editor"),
        ],
    },
    Page {
        key: "QuickAccent",
        icon: '\u{E8D3}',
        desc: ("Hold a letter and press Space or an arrow to choose its accent.", "Mantén una letra y pulsa Espacio o una flecha para elegir su acento."),
        shape: Shape::Except(&["activation_key", "do_not_activate_on_game_mode", "show_description", "sort_by_usage_frequency", "start_selection_from_the_left"]),
        version: "0.0.1",
        fields: &[
            field("selected_lang", ("Character sets", "Juegos de caracteres"), Kind::Set(LANGUAGES)),
            field("activation_key", ("Activate with", "Activar con"), Kind::Choice { default: 2, options: &[("Arrows", "Flechas"), ("Space", "Espacio"), ("Both", "Ambas"), ("Holding the letter", "Manteniendo la letra")] }),
            number("input_time_ms", (300, 0, 10_000), "Wait before showing it (ms)", "Espera antes de mostrarlo (ms)"),
            only(number("hold_duration_ms", (500, 0, 10_000), "Hold time (ms)", "Tiempo de pulsación (ms)"), "activation_key", 2, 3),
            field("toolbar_position", ("Position", "Posición"), Kind::Names { default: "Top center", options: &["Top center", "Bottom center", "Top left corner", "Top right corner", "Bottom left corner", "Bottom right corner", "Left", "Right", "Center"] }),
            switch("show_description", false, "Show the name of the letter", "Mostrar el nombre de la letra"),
            switch("sort_by_usage_frequency", false, "Most used first", "Primero las más usadas"),
            switch("start_selection_from_the_left", false, "Start from the left", "Empezar por la izquierda"),
            switch("do_not_activate_on_game_mode", true, GAME.0, GAME.1),
            apps("excluded_apps"),
        ],
    },
    Page {
        key: "Measure Tool",
        icon: '\u{ECC6}',
        desc: ("Measures distances on the screen.", "Mide distancias en la pantalla."),
        shape: Shape::Except(&["ActivationShortcut", "ContinuousCapture", "DrawFeetOnCross", "PerColorChannelEdgeDetection"]),
        version: "1",
        fields: &[
            activation("ActivationShortcut", win(true, true, false, b'M')),
            field("DefaultMeasureStyle", ("Start with", "Empezar con"), Kind::Choice { default: 0, options: &[("Nothing", "Nada"), ("Bounds", "Límites"), ("Cross", "Cruz"), ("Horizontal", "Horizontal"), ("Vertical", "Vertical")] }),
            field("UnitsOfMeasure", ("Second unit", "Segunda unidad"), Kind::Choice { default: 0, options: &[("Only pixels", "Solo píxeles"), ("Inches", "Pulgadas"), ("Centimeters", "Centímetros"), ("Millimeters", "Milímetros"), ("Scaled pixels", "Píxeles escalados")] }),
            number("PixelTolerance", (30, 0, 255), "Tolerance", "Tolerancia"),
            switch("PerColorChannelEdgeDetection", false, "Compare each color channel", "Comparar cada canal de color"),
            switch("ContinuousCapture", false, "Follow changes on the screen", "Seguir los cambios de la pantalla"),
            switch("DrawFeetOnCross", true, "Ends on the lines", "Remates en las líneas"),
            color("MeasureCrossColor", "#FF4500", false, "Line color", "Color de las líneas"),
        ],
    },
    Page {
        key: "Shortcut Guide",
        icon: '\u{E765}',
        desc: ("Lists the shortcuts of Windows and of the active program.", "Muestra los atajos de Windows y del programa activo."),
        shape: Shape::Wrapped,
        version: "2.0",
        fields: &[
            activation("open_shortcutguide", win(false, true, false, 0xBF)),
            field("win_key_action", ("Holding the Windows key", "Al mantener la tecla Windows"), Kind::Choice { default: 1, options: &[("Does nothing", "No hace nada"), ("Numbers the taskbar", "Numera la barra de tareas"), ("Opens the guide", "Abre la guía")] }),
            number("press_time", (900, 100, 5000), "Hold time (ms)", "Tiempo de pulsación (ms)"),
            switch("close_on_windows_key_release", true, "Close on release", "Cerrar al soltarla"),
            field("theme", ("Theme", "Tema"), Kind::Names { default: "system", options: &["system", "light", "dark"] }),
            field("window_position", ("Side", "Lado"), Kind::Choice { default: 0, options: &[("Left", "Izquierda"), ("Right", "Derecha")] }),
            apps("disabled_apps"),
        ],
    },
    Page {
        key: "PowerRename",
        icon: '\u{E8AC}',
        desc: ("Renames many files at once, from the Explorer menu (Show more options in Windows 11).", "Cambia el nombre de muchos archivos a la vez, desde el menú del Explorador (Mostrar más opciones en Windows 11)."),
        shape: Shape::Flat("power-rename-settings.json"),
        version: "",
        fields: &[
            switch("ShowIcon", true, "Icon in the menu", "Icono en el menú"),
            switch("ExtendedContextMenuOnly", false, "Only with Shift and right click", "Solo con Mayús y clic derecho"),
            switch("PersistState", true, "Remember the last search", "Recordar la última búsqueda"),
            switch("MRUEnabled", true, "Suggest recent texts", "Sugerir textos recientes"),
            number("MaxMRUSize", (10, 0, 1000), "Recent texts to keep", "Textos recientes que se guardan"),
            switch("UseBoostLib", false, "Boost syntax for regular expressions", "Sintaxis de Boost en las expresiones regulares"),
        ],
    },
    Page {
        key: "Peek",
        icon: '\u{E8A7}',
        desc: ("Previews the file selected in Explorer or on the desktop.", "Muestra una vista previa del archivo seleccionado en el Explorador o en el escritorio."),
        shape: Shape::Split("preview-settings.json", &["SourceCodeWrapText", "SourceCodeTryFormat", "SourceCodeFontSize", "SourceCodeMaxFileSize"]),
        version: "0.0.2",
        fields: &[
            switch("EnableSpaceToActivate", true, "Open with the space bar", "Abrir con la barra espaciadora"),
            only(activation("ActivationShortcut", Hotkey { win: false, ctrl: true, shift: false, alt: false, key: 0x20 }), "EnableSpaceToActivate", 1, 0),
            switch("AlwaysOnTop", false, "Keep the window on top", "Mantener la ventana encima"),
            switch("ShowTaskbarIcon", true, "Show in the taskbar", "Mostrar en la barra de tareas"),
            switch("CloseAfterLosingFocus", false, "Close when it loses the focus", "Cerrar al perder el foco"),
            switch("ConfirmFileDelete", true, "Ask before deleting a file", "Preguntar antes de eliminar un archivo"),
            switch("ShowFilePreviewTooltip", true, "Details when the pointer rests on the preview", "Detalles al dejar el puntero sobre la vista previa"),
            heading("Text and source code", "Texto y código fuente"),
            switch("SourceCodeWrapText", false, "Wrap long lines", "Ajustar las líneas largas"),
            switch("SourceCodeTryFormat", false, "Format JSON", "Formatear JSON"),
            number("SourceCodeFontSize", (14, 6, 72), "Font size", "Tamaño de letra"),
            number("SourceCodeMaxFileSize", (10240, 1, 102400), "Largest text file shown, in KB", "Mayor archivo de texto que se muestra, en KB"),
        ],
    },
    Page {
        key: "Image Resizer",
        icon: '\u{EB9F}',
        desc: ("Resizes pictures from the Explorer menu (Show more options in Windows 11).", "Cambia el tamaño de imágenes desde el menú del Explorador (Mostrar más opciones en Windows 11)."),
        shape: Shape::Wrapped,
        version: "1",
        fields: &[
            switch("imageresizer_shrinkOnly", false, "Make pictures smaller but not larger", "Reducir las imágenes, pero no ampliarlas"),
            switch("imageresizer_replace", false, "Resize the originals, without copies", "Cambiar los originales, sin copias"),
            switch("imageresizer_ignoreOrientation", true, "Ignore the orientation of pictures", "Ignorar la orientación de las imágenes"),
            switch("imageresizer_keepDateModified", false, "Keep the date of the original", "Conservar la fecha del original"),
            number("imageresizer_jpegQualityLevel", (90, 1, 100), "JPEG quality", "Calidad JPEG"),
            field("imageresizer_pngInterlaceOption", ("PNG interlacing", "Entrelazado PNG"), Kind::Choice { default: 0, options: &[("Default", "Predeterminado"), ("On", "Activado"), ("Off", "Desactivado")] }),
            field("imageresizer_tiffCompressOption", ("TIFF compression", "Compresión TIFF"), Kind::Choice { default: 0, options: &[("Default", "Predeterminada"), ("None", "Ninguna"), ("CCITT3", "CCITT3"), ("CCITT4", "CCITT4"), ("LZW", "LZW"), ("RLE", "RLE"), ("Zip", "Zip")] }),
            note(field("imageresizer_fileName", ("Name of the result", "Nombre del resultado"), Kind::Text), "%1 name, %2 size, %3 and %4 width and height of the size, %5 and %6 pixels of the result.", "%1 nombre, %2 tamaño, %3 y %4 ancho y alto del tamaño, %5 y %6 píxeles del resultado."),
        ],
    },
    Page {
        key: "File Locksmith",
        icon: '\u{E72E}',
        desc: ("Shows which processes use a file, from the Explorer menu (Show more options in Windows 11).", "Muestra qué procesos usan un archivo, desde el menú del Explorador (Mostrar más opciones en Windows 11)."),
        shape: Shape::Flat("file-locksmith-settings.json"),
        version: "",
        fields: &[
            switch("showInExtendedContextMenu", false, "Only with Shift and right click", "Solo con Mayús y clic derecho"),
            switch("confirmOnlyForOthers", false, "Do not ask before ending your own processes", "No preguntar antes de finalizar tus propios procesos"),
        ],
    },
    Page {
        key: "NewPlus",
        icon: '\u{E8F4}',
        desc: ("New files and folders from your templates, from the menu of a folder's background (Show more options in Windows 11).", "Archivos y carpetas nuevos a partir de tus plantillas, desde el menú del fondo de una carpeta (Mostrar más opciones en Windows 11)."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            note(field("TemplateLocation", ("Templates folder", "Carpeta de plantillas"), Kind::Text), "Empty uses the folder NewPlus\\Templates next to these settings.", "Vacío usa la carpeta NewPlus\\Templates junto a estos ajustes."),
            switch("HideFileExtension", true, "Hide extensions in the menu", "Ocultar las extensiones en el menú"),
            switch("HideStartingDigits", true, "Hide the digits that start a name", "Ocultar los números del principio del nombre"),
            switch("ReplaceVariables", false, "Replace variables in names", "Sustituir variables en los nombres"),
        ],
    },
    Page {
        key: "Hosts",
        icon: '\u{E774}',
        desc: ("Edits the hosts file, which gives names to addresses on this computer.", "Edita el archivo hosts, que pone nombres a direcciones en este equipo."),
        shape: Shape::Except(&["AdditionalLinesPosition", "Encoding", "BackupPath", "DeleteBackupsMode", "DeleteBackupsDays", "DeleteBackupsCount"]),
        version: "1.0",
        fields: &[
            field("open", ("Hosts File Editor", "Editor del archivo hosts"), Kind::Open(Window::Editor(Editor::Hosts))),
            switch("LaunchAdministrator", true, "Open as administrator", "Abrir como administrador"),
            switch("ShowStartupWarning", true, "Warn when it opens", "Advertir al abrirlo"),
            switch("LoopbackDuplicates", false, "Count loopback addresses as duplicates", "Contar como duplicadas las direcciones de bucle invertido"),
            field("AdditionalLinesPosition", ("Additional lines go", "Las líneas adicionales van"), Kind::Choice { default: 0, options: &[("At the top", "Arriba"), ("At the bottom", "Abajo")] }),
            field("Encoding", ("Encoding", "Codificación"), Kind::Choice { default: 0, options: &[("UTF-8", "UTF-8"), ("UTF-8 with BOM", "UTF-8 con BOM")] }),
            switch("NoLeadingSpaces", false, "Do not indent the active entries", "No sangrar las entradas activas"),
            heading("Backups", "Copias de seguridad"),
            switch("BackupHosts", true, "Back the file up before the first change", "Copiar el archivo antes del primer cambio"),
            note(field("BackupPath", ("Folder of the copies", "Carpeta de las copias"), Kind::Text), "Empty uses the folder of the hosts file.", "Vacío usa la carpeta del archivo hosts."),
            field("DeleteBackupsMode", ("Delete old copies", "Borrar copias antiguas"), Kind::Choice { default: 2, options: &[("Never", "Nunca"), ("By number", "Por número"), ("By age", "Por antigüedad")] }),
            number("DeleteBackupsDays", (15, 1, 10000), "Delete after this many days", "Borrar pasados estos días"),
            number("DeleteBackupsCount", (5, 0, 10000), "Copies always kept", "Copias que se conservan siempre"),
        ],
    },

    Page {
        key: "EnvironmentVariables",
        icon: '\u{E8FD}',
        desc: ("Edits environment variables, with profiles that change several at once.", "Edita las variables de entorno, con perfiles que cambian varias a la vez."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[
            field("open", ("Environment Variables", "Variables de entorno"), Kind::Open(Window::Editor(Editor::Environment))),
            switch("LaunchAdministrator", true, "Open as administrator", "Abrir como administrador"),
        ],
    },
    Page {
        key: "RegistryPreview",
        icon: '\u{E74C}',
        desc: ("Shows and edits .reg files before writing them to the registry, also from the Explorer menu (Show more options in Windows 11).", "Muestra y edita archivos .reg antes de escribirlos en el Registro, también desde el menú del Explorador (Mostrar más opciones en Windows 11)."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[field("open", ("Registry Preview", "Vista previa del Registro"), Kind::Open(Window::Editor(Editor::Registry)))],
    },
    Page {
        key: "CmdNotFound",
        icon: '\u{E756}',
        desc: ("Suggests the WinGet package to install when PowerShell 7 does not find a command. Installing it adds two lines to your PowerShell profile.", "Sugiere el paquete de WinGet que instalar cuando PowerShell 7 no encuentra un comando. Al instalarlo se añaden dos líneas a tu perfil de PowerShell."),
        shape: Shape::Wrapped,
        version: "1.0",
        fields: &[field("open", ("Install or uninstall", "Instalar o desinstalar"), Kind::Open(Window::Editor(Editor::CommandNotFound)))],
    },
    Page {
        key: "Workspaces",
        icon: '\u{E737}',
        desc: ("Workspaces is a quick and easy way to launch a set of applications to custom positions and configurations with one-click.", "Workspaces permite abrir de un clic un conjunto de aplicaciones en las posiciones y con la configuración que quieras."),
        shape: Shape::AllWrapped,
        version: "0.0.1",
        fields: &[
            shortcut("hotkey", win(true, false, false, 0xC0), "Activation shortcut", "Atajo de activación"),
            field("open", ("Open editor", "Abrir el editor"), Kind::Open(Window::Editor(Editor::Workspaces))),
        ],
    },
];
