# Cómo se escribe un módulo

Un solo proceso, un solo hilo, un solo bucle de mensajes ([app.rs](../src/app.rs)). Cada utilidad es un archivo en `src/modules/` que implementa `Module` y una entrada en `ALL` ([mod.rs](../src/modules/mod.rs)).

## Reglas

1. **Lo que no se usa no existe.** El módulo se crea al activarlo y `Drop` deshace todo lo que hizo: ventanas, hooks, temporizadores y cambios en ventanas ajenas. En reposo no hay sondeos, hilos ni compositor vivos.
2. **Los callbacks solo encolan un `Event`** ([sys.rs](../src/sys.rs)); el bucle principal lo reparte. Un módulo nunca se ejecuta de forma reentrante.
3. **Nada bloquea el hilo**: aloja el hook de teclado de todo el sistema. Prohibido `Sleep`; se usan temporizadores (`cx.timer(n)`, con `n` de 0 a 255). Si un trabajo es lento de verdad, va a un hilo que termina al acabar y avisa con un mensaje a la ventana anfitriona.
4. **Hooks solo mientras hacen falta** y limitados al hilo de la ventana que interesa. El hook de ratón se pide con `sys::use_mouse_hook(cx.index, …)`.
5. **Compatible con PowerToys**: mismas claves, valores por defecto y archivos en `%LOCALAPPDATA%\Microsoft\PowerToys`, mismos eventos con nombre. Los campos desconocidos se conservan (`Store::update`).
6. **Modo privado** (`cx.private`): convive con un PowerToys real, así que no toca sus ventanas ni sus marcas.
7. **Sin red ni telemetría.** Los errores van al registro local con `log_err`. Las excepciones son Mouse Without Borders, que usa la red solo entre los equipos del propio usuario, y las actualizaciones ([update.rs](../src/update.rs)), que consultan las releases del repositorio en GitHub.

## Piezas comunes

| Archivo | Qué ofrece |
|---|---|
| `comp.rs` | `Overlay` (ventana transparente animada por DWM), `Text` (texto vectorial), `ui_color`, `animations` |
| `win.rs` | Leer y cambiar ventanas ajenas: marco, estilos, opacidad reversible, escritorio virtual, privilegios |
| `sys.rs` | Eventos, hooks, temporizadores, monitores, portapapeles, ruta del proceso |
| `settings.rs` | Lectura de los ajustes (`Props`) y escritura atómica (`Store`) |
| `ui/` | Ventanas propias (Direct2D): solo las carga el proceso que muestra una |
| `settings_ui/` | Ventana de ajustes y panel de la bandeja; la página de un módulo es una entrada en `pages.rs` |
| `logic.rs` | Lógica pura, sin Win32 y con pruebas |

## Comprobar

La lógica pura se separa de Win32 y se compara con el original: se compila el código de PowerToys (`oracle/`), se graban sus respuestas en `tests/data/` y las pruebas de Rust las contrastan. Antes de cada commit: `cargo test` y `cargo clippy --all-targets` sin avisos.

Los textos visibles van en inglés y español con `tr("…", "…")`.
