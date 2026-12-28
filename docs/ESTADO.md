# Estado del porte

Referencia: PowerToys, commit `bc4e1883` (26-12-2026).

## Portado

| Módulo | Diferencias con el original |
|---|---|
| Always On Top | Falta el aviso al fijar ventanas de administrador. |
| Awake | Se maneja desde un submenú del icono común. La línea de comandos es `toysrust --awake`. |
| Color Picker | Falta exportar el historial. |
| FancyZones | El editor guarda cada cambio al momento y solo edita el diseño aplicado en el monitor. El cambio de escritorio virtual se comprueba al usarlo, no se vigila. |
| Find My Mouse | – |
| Mouse Highlighter | – |
| Mouse Pointer Crosshairs | El cursor deslizante recorre toda la pantalla virtual; el original empieza en la coordenada 0 y no llega a monitores situados a la izquierda o encima del principal. |
| Cursor Wrap, Mouse Button Lock, Auto Hide Cursor, Alt Window Cycle | – |
| Grab And Move | Faltan los gestos de panel táctil. |
| Mouse Jump | Faltan los diseños de varios equipos (Mouse Without Borders). |
| Keyboard Manager | Faltan el botón de examinar, la lista de programas abiertos y el cambio de perfil. |
| Quick Accent | La barra tiene fondo acrílico (PowerToys tampoco la anima). La guía de caracteres no incluye los juegos definidos por el usuario. |
| Light Switch | Faltan los globos de ayuda de la cronología. La detección de ubicación no se ha probado. |
| Text Extractor | – |
| Crop And Lock | – |
| Mouse Without Borders | El servicio (opcional, desde su página) solo da ratón y teclado en las pantallas de bloqueo e inicio de sesión: sin portapapeles ni archivos, sin avisos de UAC ni ventanas de administrador, sin enviar Ctrl+Alt+Supr, y hay que reactivarlo tras emparejar, mover equipos o actualizar. Desinstalar ToysRust lo quita (pide permisos de administrador; sin probar). **El servicio no se ha instalado ni ejecutado nunca.** No lee la clave que PowerToys cifra en modo servicio. Faltan dibujar el cursor en equipos sin ratón, la validación inversa de IP, la captura de pantalla remota y el botón del cortafuegos. La red está probada en un solo equipo (contra el código de PowerToys en `tests/mwb.rs`); falta probarlo con dos. |
| Advanced Paste | Faltan la IA, las acciones propias, la conversión de audio y vídeo y el historial del portapapeles. El Markdown sale de un conversor propio y puede variar. |
| Hosts | Sin ping. Se reordena con botones, no arrastrando. |
| Variables de entorno | Se vuelve a leer al activar la ventana. Las variables existentes se copian a un perfil de una en una. |
| Registry Preview | Sin colores de sintaxis ni arrastrar archivos; límite de 1 MB (10 MB en el original). No se ofrece como programa predeterminado para `.reg`. |
| Command Not Found | No busca `pwsh-preview`. |
| Workspaces | El lanzador y el colocador de ventanas son un solo proceso sin elevar: no mueve ventanas de administrador salvo que ToysRust lo sea. Los accesos directos usan el icono de la aplicación, no el compuesto. El aviso de programas sin firmar es más sencillo. |
| ZoomIt | Zoom fijo, dibujo, cronómetro de descanso, zoom en vivo, recortes, grabación a MP4 o GIF, DemoType, capturas con desplazamiento y DemoMirror, con los ajustes del registro que usa PowerToys. Faltan el dictado, la webcam en las grabaciones y la reducción de ruido del micrófono. El recorte del vídeo solo vale para MP4 y solo corta el principio y el final (sin probar su diálogo); WebP es sin pérdida. Al bloquear durante el descanso, el cronómetro no se ve en la pantalla de bloqueo (el original usa un salvapantallas). El descanso en la segunda pantalla no la activa si está desconectada del escritorio. La captura con desplazamiento solo sigue el desplazamiento hacia abajo, y es un método propio más sencillo. DemoMirror solo copia la zona de pantalla de la ventana, no su contenido tapado. Los dibujos son vectores (no se pixelan al ampliar). Sin probar en el escritorio real: la selección de región, DemoType escribiendo en otro programa, el desplazamiento, el espejo en un segundo monitor ni el icono de la bandeja. |
| Peek | La vista web (HTML, Markdown, PDF, SVG) necesita el runtime de WebView2; sin él se ve como antes y el texto no se puede seleccionar. SQLite muestra hasta 30 tablas de 200 filas, sin árbol. La integración de la ventana (colocación, teclas, enlaces, carpetas especiales, barra de la unidad) está sin probar en el escritorio real. |
| PowerToys Run | Los veinte complementos de PowerToys, con sus opciones: Programas, Calculadora, Carpetas, Comandos, Ventanas, Web, URI, Sistema (con IP y MAC), Configuración de Windows, Fecha y hora (con formatos propios), Unidades, Generador, Registro, Servicios, Historial, PowerToys, Windows Terminal, Búsqueda de Windows, VS Code y OneNote. La búsqueda de Windows, OneNote, VS Code y las direcciones se consultan en un hilo aparte. La espera al teclear, el pinyin (con las lecturas de la ICU de Windows: una sola por carácter), las miniaturas y sustituir Win+R; PowerToys no muestra esa última opción en sus ajustes. Falta sustituir Win+S. La Configuración de Windows solo está en inglés, el conversor admite menos unidades que UnitsNet, las abreviaturas de mes y día de los formatos propios son las tres primeras letras y no se leen las directivas de cada complemento. OneNote está sin probar con la aplicación instalada, y la ventana, sin probar en el escritorio real. |
| Power Display | Panel de PowerToys (brillo, contraste, volumen, temperatura de color, fuente de entrada, energía, rotación, frecuencia, brillo vinculado, perfiles, identificar, icono de bandeja con rueda), DDC/CI y WMI, recuperación tras un cuelgue, página de ajustes completa y perfiles de Light Switch. Falta la línea de comandos y su canal IPC, y migrar los identificadores de monitor antiguos; los perfiles se ordenan con Subir/Bajar, sin arrastrar. |
| Command Palette | Paleta y ajustes propios, con los archivos de Command Palette (`settings.json`, `state.json`, `bookmarks.json`): aplicaciones, comandos, calculadora, archivos (solo por ruta), marcadores, ventanas, web, portapapeles, Terminal de Windows, Configuración de Windows, Registro, servicios, fecha y hora, sistema, Escritorio remoto y PowerToys; alias, atajos por comando, fijados, recientes y menú de comandos. Carga extensiones de terceros (sin comandos alternativos, bandas en el dock, formularios, filtros, rejillas, etiquetas ni ajustes propios; no se ha probado con ninguna real) y tiene dock (sin ocultarse solo, solo en el monitor principal, sin apariencia ni foco de teclado; sin probar en el escritorio real). Faltan el indizador de Windows, WinGet, el monitor de rendimiento, las paletas de Windows, las acciones de Windows, la galería, la apariencia (temas y fondos), el menú de la bandeja propio, los filtros, rejillas, formularios adaptables, mover o redimensionar la ventana, los marcadores con parámetros y casi todos los ajustes de cada extensión. Sin probar en el escritorio real. |
| Screen Ruler | – |
| Vistas previas y miniaturas del Explorador | Van en `toysrust_explorer.dll`, junto al `.exe`, con CLSID propios; un tipo de archivo que ya tenga otro manejador del usuario (PowerToys incluido) no se toca. Sin WebView: el SVG no dibuja texto ni hojas de estilo, el código usa el coloreado de Peek (sin selección, minimapa ni desplazamiento fijo) y el Markdown no interpreta HTML. No se registra el tipo "imagen" de todo el equipo (KindMap), que exige administrador. Mensajes solo en inglés y español. |
| Shortcut Guide | Sin transparencias ni animaciones. Toma las listas de atajos de un PowerToys instalado o de `Assets\ShortcutGuide\Manifests` junto al `.exe`; sin ellas sale vacía. |
| PowerRename, Image Resizer, File Locksmith, New+ | En Windows 11 sus menús salen en "Mostrar más opciones". Faltan "Cambiar tamaño aquí" al arrastrar, el editor de tamaños y el escalado con IA. New+ muestra 15 plantillas como mucho. |
| Anfitrión | Ventana de ajustes como la de PowerToys (inicio, buscador, navegación por grupos), bienvenida ("Welcome to PowerToys") y novedades (leídas de `CHANGELOG.md`), panel de la bandeja como el Quick Access, página de consumo, inicio con Windows, copia de seguridad, modo administrador y directivas de grupo de los módulos y del inicio. "Ejecutar siempre como administrador" pide permiso en cada arranque. Además, lo que PowerToys no tiene: color de énfasis, sin animaciones, vista compacta, sin notificaciones, abrir por la última página, páginas recientes en el buscador, restablecer una utilidad (con deshacer) y el material de ventanas y paneles emergentes (sólido, Mica, Mica Alt, acrílico o un cristal ajustable); se guarda en `ToysRust\settings.json`, junto a los archivos de PowerToys. Instalador por usuario (`--install`, `--uninstall`) y actualizaciones desde las releases de GitHub: la copia instalada busca una vez al día, descarga sola si se quiere (no en conexiones de uso medido), comprueba el SHA-256 que publica GitHub y se instala con un botón. Faltan el canal de versiones preliminares, el instalador para todo el equipo y la firma de código. Sin probar: una actualización contra una release real (aún no hay ninguna), los diálogos del instalador y la instalación en las carpetas reales. Faltan las demás directivas. |

**Comprobado en el escritorio real** (`tests/live.rs`): todos los módulos menos Grab And Move (ignora el ratón simulado, como el original), Light Switch, Advanced Paste y Keyboard Manager. De Text Extractor, Screen Ruler, Crop And Lock, Mouse Jump y Shortcut Guide solo se comprueba que abren y se cierran. También abren y se cierran la ventana de ajustes, todos los editores y las ventanas de Advanced Paste, PowerRename y File Locksmith. Sin probar: pegar de verdad con Advanced Paste, escribir en hosts, el entorno, el Registro o el perfil de PowerShell, `--awake`, el reinicio como administrador, Image Resizer, New+, los menús del Explorador, el panel de la bandeja (clic, doble clic y atajo), la apertura de la bienvenida y las novedades al arrancar, "Abrir configuración" desde la bienvenida y el inicio con Windows.

## Materiales

- En Ajustes generales, grupo ToysRust: material de las ventanas y de los paneles emergentes, "sólido al maximizar" y, con Cristal, esmerilado, color e intensidad del tinte, saturación y opacidad, con vista previa. Por defecto, como antes: Mica en ventanas y acrílico en paneles.
- En ventanas, Mica, Mica Alt y acrílico son los de Windows. El cristal y los materiales de los paneles emergentes y de la barra de Quick Accent se dibujan con Composition (lo que hay detrás que da Windows, más desenfoque y saturación), porque Windows no pinta los suyos en ventanas sin marco o que no están activas.
- Todo es sólido con la transparencia de Windows desactivada, en alto contraste, con ahorro de batería o antes de Windows 11 22H2. La opacidad del cristal es la que se elija, con un aviso por debajo del valor en que los textos secundarios pierden 4,5:1 sobre algún fondo (alrededor del 70 % en tema oscuro); los paneles de acrílico y Mica, que no tienen ese ajuste, no bajan de ahí.
- Comprobado con capturas de pantalla (`cargo test --lib capture::materials -- --ignored` y `bar_materials`). Sin probar: Windows 10, ahorro de batería, "sólido al maximizar" en el escritorio real, y Run, Command Palette y los editores uno a uno (usan la misma ventana). El ahorro de batería y el interruptor de transparencia se miran al repintar, no se vigilan.
- Las listas desplegables dentro de las ventanas y el menú del icono de la bandeja siguen siendo sólidos.

## Idioma y accesibilidad

- **Idioma:** inglés por defecto; en Ajustes generales se elige inglés, español, francés, alemán, italiano, portugués de Brasil, japonés, chino simplificado o el idioma de Windows. La elección se guarda en el `language.json` de PowerToys, así que los dos programas la comparten. Sin ese archivo, ToysRust sale en inglés aunque PowerToys siga el idioma de Windows. Las traducciones que no son el español las hizo una IA y no las ha revisado nadie que hable el idioma. Los nombres de los módulos no se traducen, como en PowerToys.
- **Accesibilidad:** las ventanas se exponen a UI Automation (lectores de pantalla, control por voz), se manejan con el teclado, siguen el alto contraste, respetan la opción de desactivar animaciones y agrandan el texto con el "Tamaño del texto" de Windows. Los avisos se leen en voz alta al aparecer. Sin probar con Narrador ni NVDA.

## Pendiente

Comparación con los 36 interruptores de módulos de PowerToys (`EnabledModules.cs`), sus archivos de ajustes y `src/modules`, a 27-12-2026. Tamaño: líneas del original sin pruebas.

| Lo que falta | Líneas | Estado |
|---|---:|---|
| Advanced Paste: acciones propias y conversión de audio y vídeo (la IA se descarta) | – | Sin empezar |
| Command Palette: apariencia y el resto de la columna de arriba | – | Sin empezar |

## Mejoras que pide la comunidad

Peticiones abiertas con más votos en PowerToys (consulta de diciembre de 2026) y una primera valoración. Se harán después del porte.

| Petición | 👍 | Valoración |
|---|---:|---|
| [#25595](https://github.com/microsoft/PowerToys/issues/25595) Texto nítido en pantallas OLED | 822 | Difícil: depende de cómo dibuja el texto cada programa. |
| [#58](https://github.com/microsoft/PowerToys/issues/58) Escritorios virtuales por monitor | 341 | Difícil: Windows no ofrece una API pública. |
| [#279](https://github.com/microsoft/PowerToys/issues/279) Maximizar dentro de la zona | 339 | Viable con FancyZones. |
| [#4](https://github.com/microsoft/PowerToys/issues/4) Gestor de ventanas completo | 293 | Por partes, a partir de FancyZones. |
| [#33](https://github.com/microsoft/PowerToys/issues/33) Personalizar el menú contextual | 270 | Medio: implica tocar el registro. |
| [#2694](https://github.com/microsoft/PowerToys/issues/2694) Mosaico automático | 249 | Viable con FancyZones. |
| [#492](https://github.com/microsoft/PowerToys/issues/492) Atajos para zonas | 184 | Fácil con FancyZones. |
| [#65](https://github.com/microsoft/PowerToys/issues/65) Evitar que otros programas roben el foco | 170 | Medio: hay casos que no se pueden bloquear. |
| [#5074](https://github.com/microsoft/PowerToys/issues/5074) Expansión de texto | 146 | Viable: el hook de teclado ya existe. |
| [#1305](https://github.com/microsoft/PowerToys/issues/1305) Esquinas activas | 133 | **Fácil.** |
| [#1475](https://github.com/microsoft/PowerToys/issues/1475) Reasignar botones del ratón | 115 | Viable con Keyboard Manager. |
| [#6756](https://github.com/microsoft/PowerToys/issues/6756) Reasignar teclas por programa | 100 | Viable con Keyboard Manager. |
| [#47](https://github.com/microsoft/PowerToys/issues/47) Minimizar a la bandeja | 96 | Medio. |
| [#38604](https://github.com/microsoft/PowerToys/issues/38604) Silenciar el micrófono con un atajo | 62 | **Fácil.** |
| [#4964](https://github.com/microsoft/PowerToys/issues/4964) Cambiar la salida de audio con un atajo | 50 | Medio: usa una API no documentada. |
| [#14286](https://github.com/microsoft/PowerToys/issues/14286) Borde en la ventana activa | 28 | **Fácil**: reutiliza el marco de Always On Top. |

## rust-anything

Probado con la versión 6.4.1. Sirve para lógica pura en C#, no para interfaz ni para C++ (no figura entre los lenguajes que admite).

Prueba real con los formatos de Color Picker: 12 de las 15 funciones no cruzaban su puente tal cual, porque usan `Color` o tuplas. Con una clase intermedia de una línea grabó 152 casos del C# y el porte en Rust coincidió en los 152. Escribir el Rust sigue siendo trabajo propio: la herramienta genera el esqueleto y comprueba el resultado.
