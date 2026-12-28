# Changes of ToysRust

The "What's new" window shows this file. Newest first, each release headed `## version - yyyy-mm-dd`;
`###` headings, `-` lists and `**bold**` are understood.

## 0.4.0 - 2026-12-28

### New

- **Meet Bricky:** the brick of the logo has a name, and shows you around ToysRust the first time. The tour is also in General.
- **ARM64:** a release has a program of its own for ARM PCs, next to the x64 one.
- **Power Display:** hide a monitor from its card and bring it back with the eye, undo and redo your changes (`Ctrl+Z`, `Ctrl+Y`), and rest the pointer on an icon to read what it changes.
- **Shortcut Guide:** the shortcuts of Windows are in your language, and those of more than 40 programs come inside. The bar can be dragged, the list glides, and the whole name of each program shows under the pointer.
- **Quick Access:** each icon says what its utility does and its shortcut. Choose which icons appear and in what order in General. The window is as tall as what it shows.
- **More settings:** text size, wide scrollbars and the sound of notifications.
- **Command line:** `--help` and `--version`.

### Fixes

- **Installing** works with the file as it is downloaded: it no longer has to be called `toysrust.exe`.
- **Opened by hand,** ToysRust shows its window, also when it was already running.
- **Touchpads:** Shortcut Guide follows small turns, and the brightness, the magnifiers of Color Picker and ZoomIt and the tolerance of Screen Ruler move little by little.
- **Large text** shrinks to fit before it is cut.
- **Power Display** opens and closes reliably, and takes the place of one left behind by an older version.
- **Slow network folders** no longer hold up PowerToys Run and Command Palette.
- Windows paint only what changed.

## 0.3.3 - 2026-12-28

### Releases

- **Built on GitHub:** each release is built by GitHub Actions from this repository, with an attestation anyone can check with `gh attestation verify`.
- **One file:** the release is a single `.exe`, with everything inside.
- **VirusTotal:** every release is scanned, and the reports are linked at the end of its notes.

## 0.3.2 - 2026-12-28

### Fixes

- **Glass:** the opacity goes all the way down to 0 %. It used to stop at around 70 % without saying so; now a note tells you when texts may be hard to read.
- **Power Display:** monitors that do not report what they can do (some LG UltraGear among them) are no longer left out without a word. The flyout says why, with the risk, and a button asks them anyway (the maximum compatibility mode of the settings).
- **Windows that opened behind:** Peek, the Color Picker editor, Advanced Paste, Hosts, Environment Variables, Registry Preview, Workspaces and the windows opened from the tiles now come to the front.
- **Mouse Without Borders:** the Reconnect and Toggle Easy Mouse shortcuts work while no other computer is connected.

## 0.3.1 - 2026-12-28

### Fixes

- **Welcome:** a picture of our own on the first page, the ToysRust logo on a pile of toy bricks.
- **Report a bug** opens ToysRust's page for a new issue on GitHub, and nothing else.

## 0.3.0 - 2026-12-28

### New

- **Asks before updating:** when a new version is found, a window asks whether to install it now. ToysRust then restarts by itself.
- **One file:** a release is now a single `toysrust.exe`; it carries the File Explorer add-ons and writes them beside itself.
- **Sharp pictures:** the welcome window and the settings pages have new drawings, sharp at any scale and in light and dark themes.
- **ToysRust links:** help, documentation and bug reports open ToysRust's pages on GitHub. The tray menu has Settings, Documentation, Report a bug and Exit, as PowerToys.

### Fixes

- The program's properties show its real version.
- The welcome page of Command Palette shows its shortcut.

## 0.2.0 - 2026-12-28

### New

- **Glass and acrylic:** choose the material of the windows and of the flyouts in General: as PowerToys, none, Mica, Mica Alt, Acrylic or an adjustable Glass (tint, frost, saturation and opacity), optionally solid when maximized. It turns solid by itself when Windows transparency is off, in high contrast or on battery saver. The Quick Accent bar has its acrylic background.
- **Peek:** HTML, Markdown, PDF, SVG and code files are shown in a web view (when WebView2 is installed), plus SQLite files, drives and special folders.
- **Command Palette:** third-party extensions and the dock.
- **ZoomIt:** trim recorded videos and save screenshots as WebP.
- **Mouse Without Borders:** an optional service to keep sharing the mouse and keyboard on the lock and sign-in screens. It is off unless you turn it on, and uninstalling ToysRust removes it.
- **Install and updates:** `toysrust.exe --install` (or "Install on this computer" in General) installs ToysRust for your user, without administrator rights. The installed copy checks the GitHub releases once a day and can download and install them.

### Differences with PowerToys

- The only network connection is the daily check for updates of the installed copy; no diagnostic data is sent.

## 0.1.0 - 2026-12-28

PowerToys rewritten in Rust: the same utilities, settings files and shortcuts, in a small program
that only loads what is turned on.

### Highlights

- **Window management:** FancyZones with its editor, Always On Top, Crop And Lock, Grab And Move, Workspaces and Window Hopper.
- **Mouse and keyboard:** the mouse utilities, Mouse Without Borders, Keyboard Manager and Quick Accent.
- **Tools:** PowerToys Run, Color Picker, Text Extractor, Screen Ruler, ZoomIt, Advanced Paste, Awake, Light Switch and Shortcut Guide.
- **Files:** Peek, PowerRename, Image Resizer, File Locksmith, New+ and the File Explorer add-ons.
- **Advanced:** the editors of Hosts, Environment Variables and Registry Preview, and Command Not Found.

### This version

- **Welcome to ToysRust:** a guide to every utility, shown the first time ToysRust starts and from the navigation of the settings.
- **What's new:** these notes, shown after an update unless you turn them off in General.
- **Quick Access:** a click on the tray icon opens the flyout with your shortcuts to the utilities and all their switches.
- **ToysRust options** in General: accent color, animations, compact view, notifications and opening on the last page. The search box offers the pages visited last, and each utility can go back to its default settings, with undo.
- **Eight languages** and support for screen readers, the keyboard, high contrast and larger text.

### Differences with PowerToys

- ToysRust never connects to the network, so it does not look for updates or send diagnostic data.
