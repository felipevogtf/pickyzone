# pickyzone

Share one part of your screen in a call, on Windows 11. Made for ultrawide monitors, where sharing everything is unreadable for the others.

**Status:** in development. It has the zone selector, the border, the buttons, the tray icon and its settings; there is no installer or Microsoft Store package yet.

## Use it

```powershell
cargo run --release
```

It stays in the tray. Running it again while it is open opens the selector.

| Shortcut | Action |
|---|---|
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd> | Open the zone selector, or close it. Sharing goes on meanwhile |
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>X</kbd> | Pause or go on. While paused, the others see the last picture |

Both shortcuts can be changed in the settings.

In the selector:

| Input | Action |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> or a click | Share the left, center or right zone |
| <kbd>←</kbd> <kbd>→</kbd> and <kbd>Enter</kbd> | Highlight a zone and share it |
| Drag | Share any region. Hold <kbd>Shift</kbd> to keep 16:9 |
| <kbd>Delete</kbd> | Stop sharing |
| <kbd>Esc</kbd> | Close the selector |

While sharing, a border and three buttons (pause, change zone, stop) surround the region. Only you see them.

Choosing a zone while paused ends the pause. Monitors turned to portrait in Windows cannot be shared yet.

In the call, share the window **Zona compartida** (**Shared zone** in English).

## Tray icon

A click opens the selector. A right click (or the menu key) opens the menu:

| Entry | Action |
|---|---|
| Choose zone | The same as the shortcut |
| Settings… | Opens the settings |
| Start with Windows | Off by default |
| Exit | Stops sharing and closes the program |

## Settings

**Settings…** in the menu of the tray icon (or `pickyzone.exe --settings`) opens a small panel by the tray, in light or dark as the apps of Windows are:

| Row | Control |
|---|---|
| Choose zone, Pause | **Change**, then press the new combination. It needs <kbd>Ctrl</kbd>, <kbd>Alt</kbd> or <kbd>Win</kbd> with another key. <kbd>Esc</kbd> alone cancels, and so do 10 seconds without a key |
| Start with Windows | A switch |
| Language | Opens a view with Automatic (the one of Windows), Español and English. <kbd>Esc</kbd> or the arrow go back |

Changes are saved at once. A combination that another app or the other action already has is refused, and the row says why. So are those that write a character with <kbd>AltGr</kbd>, or that every app uses, such as <kbd>Ctrl</kbd> + <kbd>C</kbd>. The window being shared keeps its title until the next time. The panel closes with <kbd>Esc</kbd> or by clicking elsewhere, and works with the keyboard: <kbd>Tab</kbd> or the arrows to move, <kbd>Space</kbd> or <kbd>Enter</kbd> to activate. Screen readers do not read it yet.

While it waits for a combination, a low-level keyboard hook keeps the keys from Windows and from the shortcuts of this program. It exists only then, and only takes what is typed while the panel has the keyboard.

### What is stored

In the registry, under `HKCU\Software\PickyZone`: the two shortcuts, the language (the one of Windows by default), the last region and the bounds of its monitor, and whether the welcome and the hint were shown. A missing or invalid value means the default; delete the key to start over. The selector highlights the last region when the monitor has the same bounds.

Starting with Windows is the value `PickyZone` of `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Structure

The program runs as separate processes. `app` stays in memory with the tray icon and only waits for the shortcut. `session` does the sharing and ends with it, because graphics drivers keep about 100 MB until the process that used them ends. `panel` is the settings and ends when they close.

| File | Responsibility |
|---|---|
| `src/app.rs` | The process that waits |
| `src/session.rs` | The process that shares |
| `src/tray.rs` | The tray icon, its menu and its notifications |
| `src/panel.rs` | The settings panel |
| `src/settings.rs` | What is remembered, in the registry |
| `src/autostart.rs` | Starting with Windows |
| `src/sharing.rs` | One zone being shared: its window and the thread that updates it |
| `src/capture.rs` | The picture of the screen, cursor included |
| `src/mirror.rs` | The window people share |
| `src/gpu.rs` | The graphics device and the crop |
| `src/monitor.rs` | The monitor to share from |
| `src/selector.rs` | Where the zone is chosen |
| `src/frame.rs` | The border around the shared region |
| `src/pill.rs` | The buttons next to the region, and their labels |
| `src/canvas.rs` | Transparent drawing with Direct2D and DirectComposition |
| `src/theme.rs` | The colors and animations Windows is set to |
| `src/text.rs` | Every string, in Spanish and English |
| `src/region.rs` | Which part of a monitor is shared, and where things go around it. No Windows here |
| `src/window.rs` | The windows and how their messages reach the code |

`scripts\check.ps1` runs format, lint and tests. `scripts\icon.ps1` draws `assets\icon.ico`, which `build.rs` puts in the program. `cargo run --release --example window_check` shares a zone, captures its window as a call app would and counts the changes that arrive.

In debug builds, `PICKYZONE_VISIBLE=1` leaves the selector, border and buttons visible to screenshots, and `PICKYZONE_INSTANCE=-dev` runs a copy beside the installed one, with settings of its own.
