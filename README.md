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

Another app may have those keys: the icon's menu offers <kbd>Ctrl</kbd> + <kbd>Alt</kbd> and <kbd>Alt</kbd> + <kbd>Shift</kbd> instead, for both shortcuts. What is already being shared keeps the pause shortcut it started with.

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

In the call, share the window **Zona compartida** (**Shared zone** when Windows is not in Spanish).

## Tray icon

A click opens the selector. A right click (or the menu key) opens the menu:

| Entry | Action |
|---|---|
| Choose zone | The same as the shortcut |
| Shortcut | Win+Shift (default), Ctrl+Alt or Alt+Shift |
| Start with Windows | Off by default |
| Exit | Stops sharing and closes the program |

## Settings

In the registry, under `HKCU\Software\PickyZone`: the shortcut, the last region and the bounds of its monitor, and whether the welcome and the hint were shown. A missing or invalid value means the default; delete the key to start over. The selector highlights the last region when the monitor has the same bounds.

Starting with Windows is the value `PickyZone` of `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Structure

The program runs as two processes. `app` stays in memory with the tray icon and only waits for the shortcut. `session` does the sharing and ends with it, because graphics drivers keep about 100 MB until the process that used them ends.

| File | Responsibility |
|---|---|
| `src/app.rs` | The process that waits |
| `src/session.rs` | The process that shares |
| `src/tray.rs` | The tray icon, its menu and its notifications |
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
