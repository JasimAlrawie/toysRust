# ToysRust utilities

One section per utility: what it does, its default shortcut, its main options and how it differs from PowerToys. Every option is on the utility's page in ToysRust's Settings, where the shortcuts can be changed.

ToysRust reads and writes the same settings as PowerToys (`%LOCALAPPDATA%\Microsoft\PowerToys`), and does not start while PowerToys is running.

- [Report a bug](https://github.com/iagoesteevezz/toysRust/issues/new)
- [Issues and feedback](https://github.com/iagoesteevezz/toysRust/issues)
- [Releases](https://github.com/iagoesteevezz/toysRust/releases)

## Running as administrator

Windows does not let a normal program act on windows that run as administrator: shortcuts may not reach them and their windows cannot be moved, pinned or snapped. In Settings > General, "Restart as administrator" starts ToysRust with those rights. "Always run as administrator" does it at every start, and Windows asks for permission each time.

## Always On Top

Keeps the active window above the others, with a colored border.

- Shortcut: `Win+Ctrl+T`. Opacity up and down: `Win+Ctrl+=` and `Win+Ctrl+-`.
- Options: border color, thickness and opacity, rounded corners, sound, excluded apps.
- Differences from PowerToys: no warning when pinning a window that runs as administrator.

## Awake

Keeps the computer awake without changing the power plan.

- No shortcut: use the Awake submenu of the tray icon, or `toysrust.exe --awake`.
- Options: keep awake indefinitely, for a time or until a date, and keep the screen on.
- Differences from PowerToys: it lives in ToysRust's own tray icon.

## Color Picker

Picks the color under the pointer and copies it in the format you choose.

- Shortcut: `Win+Shift+C`.
- Options: what the shortcut opens, copied format, custom formats, color name.
- Differences from PowerToys: the history cannot be exported.

## FancyZones

Snaps windows into zones of a layout.

- Shortcut: hold `Shift` while dragging a window. Editor: ``Win+Shift+` ``.
- Options: zone appearance, window switching within a zone, moving with `Win` and arrows, excluded apps.
- Differences from PowerToys: the editor saves each change at once and edits only the layout applied to the monitor.

## Mouse utilities

Seven helpers for the mouse, on one page of Settings.

### Find My Mouse

Dims the screen around the pointer. Press `Ctrl` twice, or choose shaking the mouse or a shortcut.

### Mouse Highlighter

Shows a circle on each click. Shortcut: `Win+Shift+H`.

### Mouse Pointer Crosshairs

Lines through the pointer, and a gliding cursor driven by the keyboard. Shortcuts: `Win+Alt+P` and `Win+Alt+.`. Unlike PowerToys, the gliding cursor also reaches monitors left of or above the main one.

### Cursor Wrap

Moves the pointer to the opposite side when it leaves the screen. Shortcut: `Win+Alt+U`.

### Mouse Button Lock

Holds a mouse button for you, to drag without keeping it pressed.

### Auto Hide Cursor

Hides the pointer while you type or after a rest.

### Mouse Jump

Shows a small picture of all screens: click to move the pointer there. Shortcut: `Win+Shift+D`. Unlike PowerToys, it has no layout for several computers.

## Window Hopper

Switches between the windows of the same application (Alt Window Cycle).

- Shortcut: ``Alt+` `` (with `Shift`, backwards).
- Options: the two shortcuts and excluded apps.
- Differences from PowerToys: none known.

## Workspaces

Saves a set of applications with their window positions and opens them again.

- Shortcut: ``Win+Ctrl+` `` for the editor.
- Options: capture, edit and launch workspaces, create desktop shortcuts.
- Differences from PowerToys: windows that run as administrator are not moved unless ToysRust does too; shortcuts use the application's own icon.

## Grab And Move

Moves a window by dragging anywhere in it with `Alt` held; the right button resizes it.

- Options: modifier key, excluded apps, off in games.
- Differences from PowerToys: no touchpad gestures.

## Mouse Without Borders

Uses one mouse and keyboard on several of your computers, and shares clipboard and files.

- Shortcuts: `Win+Ctrl+Alt+E` toggles Easy Mouse, `Win+Ctrl+Alt+L` locks the machines, `Win+Ctrl+Alt+R` reconnects.
- Options: security key, machine layout, Easy Mouse, clipboard and file transfer.
- Differences from PowerToys: the optional service only gives mouse and keyboard on the lock and sign-in screens, and remote screen capture and the firewall button are missing.

## Light Switch

Changes Windows between light and dark by time, by sunrise and sunset, or following Night light.

- Shortcut: `Win+Ctrl+Shift+D`.
- Options: schedule, what changes (system, apps), Power Display profiles.
- Differences from PowerToys: no help bubbles on the timeline.

## Text Extractor

Copies the text of a part of the screen.

- Shortcut: `Win+Shift+T`.
- Options: language, default mode (normal, single line, table).
- Differences from PowerToys: none known.

### Supported languages

Text is read by Windows' own OCR, so only the installed OCR language packs work. To see them, run PowerShell as administrator:

```powershell
Get-WindowsCapability -Online | Where-Object { $_.Name -like 'Language.OCR*' }
```

To add one, for example Spanish:

```powershell
Get-WindowsCapability -Online | Where-Object { $_.Name -like 'Language.OCR*es-ES*' } | Add-WindowsCapability -Online
```

Restart ToysRust afterwards.

## ZoomIt

Zoom and drawing for presentations, break timer and screen recording.

- Shortcuts: `Ctrl+1` zoom, `Ctrl+2` draw, `Ctrl+3` break timer, `Ctrl+4` live zoom, `Ctrl+5` record, `Ctrl+6` snip.
- Options: all of ZoomIt's, stored where ZoomIt keeps them.
- Differences from PowerToys: no dictation, webcam overlay or microphone noise cancellation; trimming only works with MP4.

## Crop And Lock

Shows a cropped part of a window in a small window of its own.

- Shortcuts: `Win+Ctrl+Shift+T` thumbnail, `Win+Ctrl+Shift+R` reparent, `Win+Ctrl+Shift+S` screenshot.
- Options: the shortcuts.
- Differences from PowerToys: none known.

## Advanced Paste

Pastes the clipboard as plain text, Markdown, JSON or a file.

- Shortcuts: `Win+Shift+V` opens the window, `Win+Ctrl+Alt+V` pastes as plain text.
- Options: shortcuts for each format, closing on losing focus.
- Differences from PowerToys: no AI, no custom actions, no audio or video conversion, no clipboard history.

## Keyboard Manager

Remaps keys and shortcuts.

- Shortcut: `Win+Shift+Q` opens the editor.
- Options: key and shortcut remappings, for all programs or one.
- Differences from PowerToys: no browse button, list of open programs or profile switching.

## Quick Accent

Types accented characters: hold a letter and press `Space` or an arrow.

- Options: languages, activation key, toolbar position, delays.
- Differences from PowerToys: the character guide leaves out user-defined sets.

## Screen Ruler

Measures pixels on the screen.

- Shortcut: `Win+Ctrl+Shift+M`.
- Options: line color, edge detection tolerance, units.
- Differences from PowerToys: none known.

## Shortcut Guide

Shows the keyboard shortcuts of Windows and of the active application.

- Shortcut: `Win+Shift+/`.
- Options: theme, opacity, excluded apps.
- Differences from PowerToys: no transparency or animations. The shortcut lists come from an installed PowerToys or from `Assets\ShortcutGuide\Manifests` next to the `.exe`; without them it is empty.

## Command Palette

A launcher for applications, commands, calculations, bookmarks, windows and extensions.

- Shortcut: `Win+Alt+Space`.
- Options: the shortcut, providers, aliases, dock.
- Differences from PowerToys: no file indexer, WinGet, gallery or themes; third-party extensions are only partly supported.

## PowerToys Run

A quick launcher.

- Shortcut: `Alt+Space`.
- Options: theme, position, number of results, and each plugin's keyword and settings.
- Differences from PowerToys: Windows Settings results are only in English, fewer units can be converted and `Win+S` cannot be replaced.

### Direct activation commands

Start a query with a plugin's keyword to ask only that plugin. The keywords can be changed on the Settings page.

| Keyword | Plugin |
|---|---|
| `=` | Calculator |
| `?` | Windows Search (files and folders) |
| `.` | Programs |
| `<` | Window walker |
| `??` | Web search |
| `//` | Web addresses |
| `>` | Shell commands |
| `$` | Windows Settings |
| `)` | Time and date |
| `%%` | Unit converter |
| `#` | Value generator |
| `:` | Registry |
| `!` | Services |
| `!!` | History |
| `@` | ToysRust utilities |
| `_` | Windows Terminal |
| `{` | VS Code workspaces |
| `o:` | OneNote |

### Plugins

ToysRust has PowerToys' twenty plugins built in. It does not load third-party PowerToys Run plugins.

## Peek

Previews the file selected in Explorer.

- Shortcut: `Space`.
- Options: the shortcut, closing on losing focus, source code preview.
- Differences from PowerToys: HTML, Markdown, PDF and SVG need the WebView2 runtime.

## Power Display

Controls brightness, contrast, volume and more of your monitors.

- Shortcut: `Win+Ctrl+Shift+P`.
- Options: which controls each monitor shows, profiles, tray icon.
- Differences from PowerToys: no command line.

### Monitor safety note

Power Display reads each monitor's DDC/CI capabilities when it starts. A few monitors report malformed data that can trigger a Windows kernel bug and crash the system. If that happens, Power Display turns itself off at the next start; leave it off with that monitor connected.

## PowerRename

Renames many files at once, with search and replace or regular expressions.

- No shortcut: right-click the selected files in Explorer (in Windows 11, under "Show more options").
- Options: menu position, autocomplete history.
- Differences from PowerToys: it is not in the new Windows 11 menu.

## Image Resizer

Resizes images from Explorer.

- No shortcut: right-click the images (in Windows 11, under "Show more options").
- Options: sizes, quality, format, file name.
- Differences from PowerToys: no size editor in the window, no "resize here" when dragging, no AI scaling.

## File Explorer add-ons

Previews and thumbnails in Explorer for SVG, source code, Markdown, PDF, G-code, QOI and STL.

- No shortcut.
- Options: each preview and thumbnail on or off.
- Differences from PowerToys: no WebView, so SVG text and style sheets are not drawn. File types that already have another handler are left alone.

## File Locksmith

Shows which processes are using a file or folder.

- No shortcut: right-click in Explorer (in Windows 11, under "Show more options").
- Options: normal or extended menu.
- Differences from PowerToys: it is not in the new Windows 11 menu.

## New+

Creates files and folders from your own templates.

- No shortcut: right-click the background of a folder (in Windows 11, under "Show more options").
- Options: templates folder, hiding extensions and leading digits, variables.
- Differences from PowerToys: at most 15 templates in the menu.

### Templates location

Templates are the files and folders inside `%LOCALAPPDATA%\Microsoft\PowerToys\NewPlus\Templates`. Put there anything you want to create often. Another folder can be chosen on the New+ page.

### Variables

With variables on, names may contain `$YYYY`, `$MM`, `$DD`, `$hh`, `$mm`, `$ss`, `$PARENT_FOLDER_NAME` and environment variables such as `%USERNAME%`.

## Hosts File Editor

Edits the hosts file.

- No shortcut: open it from Settings or Quick access.
- Options: backups, position of extra lines, encoding.
- Differences from PowerToys: no ping; entries are reordered with buttons.

## Environment Variables

Edits environment variables and groups them in profiles.

- No shortcut: open it from Settings or Quick access.
- Options: run as administrator.
- Differences from PowerToys: the list is read again when the window is activated.

## Registry Preview

Shows and edits `.reg` files.

- No shortcut: open it from Settings or Quick access.
- Options: none.
- Differences from PowerToys: no syntax colors or file dropping, files up to 1 MB, and it is not offered as the default program for `.reg`.

## Command Not Found

A PowerShell module that suggests the WinGet package of a command that is missing.

- No shortcut: install it from its Settings page.
- Options: install and uninstall.
- Differences from PowerToys: `pwsh-preview` is not searched.
