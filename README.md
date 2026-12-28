<img src="assets/logo.svg" alt="" width="96">

# ToysRust

Reimplementación de [Microsoft PowerToys](https://github.com/microsoft/PowerToys) en Rust, con un objetivo: hacer lo mismo gastando mucho menos.

- **Un solo proceso, un solo hilo.** Un módulo desactivado no existe: ni memoria, ni hooks, ni ventanas.
- **Sustituto directo.** Lee y escribe la misma configuración (`%LOCALAPPDATA%\Microsoft\PowerToys`) y responde a los mismos eventos con nombre. No arranca si PowerToys está abierto.
- **Un `.exe` de unos 5 MB** y una DLL para el Explorador, sin dependencias.

Estado: 30 módulos portados. En inglés por defecto, con siete idiomas más a elegir. Lo que falta está en [docs/ESTADO.md](docs/ESTADO.md).

## Consumo en reposo

Medido el 27-12-2026 en el mismo PC y a la vez, durante 50 s, con PowerToys 0.103:

| Proceso | Memoria privada | Hilos |
|---|---:|---:|
| **toysrust** (6 módulos activos) | **1,8 MB** | **1** |
| PowerToys (anfitrión) | 92,4 MB | 49 |
| PowerToys.AlwaysOnTop | 18,4 MB | 3 |
| PowerToys.Awake | 14,1 MB | 14 |
| PowerToys.ColorPickerUI | 130,2 MB | 42 |

La comparación no es exacta: el anfitrión de PowerToys también atiende módulos que aquí aún no existen. En CPU no hubo diferencia apreciable: todos estuvieron por debajo de 20 ms en 50 s.

Con los 21 módulos activos, recién abierto y en reposo, usa 2 MB de memoria privada.

## Compilar

No hace falta Visual Studio ni ser administrador. Con [rustup](https://rustup.rs) instalado:

```sh
winget install MartinStorsjo.LLVM-MinGW.UCRT
rustup toolchain install stable-x86_64-pc-windows-gnullvm
. ./env.sh                 # en Git Bash, una vez por terminal
cargo build --release      # target/release/toysrust.exe and toysrust_explorer.dll (keep it next to the .exe)
```

## Instalar

Con el `toysrust.exe` de una release (lleva dentro la DLL del Explorador y la escribe al instalarse), o con los dos archivos recién compilados en la misma carpeta:

```sh
./toysrust.exe --install          # pregunta, y ofrece iniciar con Windows
./toysrust.exe --install --quiet  # sin preguntas
```

También está el botón "Instalar en este equipo" en Ajustes generales. Se instala solo para tu usuario, sin ser administrador, en `%LOCALAPPDATA%\Programs\ToysRust`, con acceso directo en el menú Inicio y entrada en "Aplicaciones instaladas". Se desinstala desde ahí o con `toysrust.exe --uninstall`; los ajustes se conservan.

La copia instalada busca actualizaciones una vez al día en las releases de GitHub y pregunta antes de instalarlas. Para publicar una, la etiqueta es la versión (`v0.3.0`) y el adjunto el programa con la DLL dentro, `toysrust-0.3.0-x64.exe`. Hasta que no queden copias 0.1.0 o 0.2.0, que solo entienden un zip, se adjunta también `toysrust-0.3.0-x64.zip` con los dos archivos:

```powershell
cargo build --release -p toysrust-explorer
$env:TOYSRUST_EXPLORER_DLL = "$PWD\target\release\toysrust_explorer.dll"; cargo build --release -p toysrust; Remove-Item Env:TOYSRUST_EXPLORER_DLL
Copy-Item target/release/toysrust.exe toysrust-0.3.0-x64.exe
Compress-Archive target/release/toysrust.exe, target/release/toysrust_explorer.dll toysrust-0.3.0-x64.zip
```

## Usar

Cierra PowerToys desde su icono de la bandeja y abre `toysrust.exe`. Usará tus atajos y opciones actuales.

Para probarlo sin cerrar PowerToys, con configuración y eventos propios:

```sh
target/release/toysrust.exe --settings-dir C:/ruta/a/una/carpeta
```

En ese modo los atajos por defecto son los de PowerToys: cámbialos en los `settings.json` de esa carpeta si ambos van a estar abiertos.

## Pruebas

```sh
cargo test                                                  # lógica y formatos de color
cargo test --release --test live -- --ignored --nocapture   # el programa real en el escritorio
```

- `color_oracle` compara los formatos de Color Picker con lo que devuelve el C# original. El programa que graba esos resultados está en `oracle/` y necesita el SDK de .NET.
- `zones_oracle` compara los diseños, la zona bajo el puntero y los movimientos de FancyZones con el C++ original (`oracle/zones/build.sh` regenera sus respuestas).
- `live` toma el foco unos segundos. Espera a que el PC lleve 20 s sin uso y no afecta a un PowerToys abierto.

`oracle/` y el trabajo de porte usan una copia de referencia en `PowerToys/` (ignorada por git), en el commit `bc4e1883ba70751c937d0da3dc10166436ded72b`:

```sh
git clone --depth 1 https://github.com/microsoft/PowerToys
```

## Licencias

Parte del código es un porte de PowerToys, © Microsoft Corporation, licencia MIT: ver [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Proyecto independiente, sin relación con Microsoft.
