# Estado del porte

Referencia: PowerToys, commit `bc4e1883` (26-12-2026).

## Portado

| Módulo | Diferencias con el original |
|---|---|
| Always On Top | Falta el aviso al fijar ventanas de administrador. |
| Awake | Se maneja desde un submenú del icono común. Faltan la vinculación a un proceso y la línea de comandos. |
| Color Picker | Falta el editor: la acción "elegir y abrir editor" copia el color y cierra. Falta el nombre del color (`%Na`). |
| FancyZones | El editor es por ahora un menú: aplica plantillas, diseños ya creados, número de zonas y separación, pero no dibuja diseños nuevos. Faltan la rotación de ventanas entre monitores (desactivada de serie) y el aviso al arrastrar ventanas de administrador. El cambio de escritorio virtual se comprueba al usarlo, no se vigila. |
| Find My Mouse | – |
| Mouse Highlighter | – |
| Mouse Pointer Crosshairs | El cursor deslizante recorre toda la pantalla virtual; el original empieza en la coordenada 0 y no llega a monitores situados a la izquierda o encima del principal. |
| Cursor Wrap, Mouse Button Lock, Auto Hide Cursor, Alt Window Cycle | – |
| Grab And Move | Faltan los gestos de panel táctil. |
| Mouse Jump | Faltan los diseños de varios equipos y parte de los colores con nombre. Solo el atajo se puede cambiar en la ventana de ajustes. |
| Keyboard Manager | Aplica los cambios ya creados en PowerToys; falta el editor. |
| Quick Accent | Sin transparencias ni animaciones. La lista de idiomas se cambia en el `settings.json`. |
| Light Switch, Text Extractor | – |
| Crop And Lock | – |
| Advanced Paste | Solo pegar como texto sin formato. |
| Screen Ruler | – |
| Shortcut Guide | Sin transparencias ni animaciones. Toma las listas de atajos de un PowerToys instalado o de `Assets\ShortcutGuide\Manifests` junto al `.exe`; sin ellas sale vacía. |
| PowerRename, Image Resizer, File Locksmith | Solo los motores, con pruebas: faltan las ventanas y el menú del Explorador, así que aún no se pueden usar. |
| Anfitrión | Ventana de ajustes, panel de la bandeja, página de consumo e inicio con Windows. Faltan las directivas de grupo, las actualizaciones y el icono y manifiesto del `.exe`. |

**Comprobado en el escritorio real** (`tests/live.rs`): Always On Top, Awake, Color Picker (menos copiar el color), FancyZones, Find My Mouse y el cierre del programa. Los módulos añadidos después (de Cursor Wrap a Shortcut Guide), la ventana de ajustes, el panel y el inicio con Windows solo tienen pruebas automáticas y capturas: falta usarlos a mano.

## Pendiente

Orden propuesto, por uso y por ahorro:

1. Probar a mano los módulos nuevos y la ventana de ajustes.
2. Ventanas de PowerRename, Image Resizer y File Locksmith, y su entrada en el menú del Explorador.
3. Editor gráfico de FancyZones y editor de Keyboard Manager.
4. Peek, New+, vistas previas del Explorador, Power Display.
5. PowerToys Run y Command Palette (unas 250.000 líneas en el original), el resto de Advanced Paste, Workspaces, ZoomIt, Mouse Without Borders, editores de hosts, registro y variables de entorno, Command Not Found.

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
