# Architecture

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

## Moving the zone

The picture is held from the moment the button goes down until it is let go, so nothing the zone crosses on its way reaches the call. The size does not change, so the shared window and its swap chain stay. The buttons never have the keyboard: Esc is a global shortcut, registered only while the zone is being moved.

## Recording a shortcut

While the panel waits for a combination, a low-level keyboard hook keeps the keys from Windows and from the shortcuts of this program: Win would open the Start menu otherwise. It exists only then, takes only what is typed while the panel has the keyboard, and ends with the keys up, when the panel loses the keyboard or after 10 seconds without a key.

## What is stored

In the registry, under `HKCU\Software\PickyZone`: the two shortcuts, the language (the one of Windows by default), the last region and the bounds of its monitor, and whether the welcome and the hint were shown. A missing or invalid value means the default; delete the key to start over. The selector highlights the last region when the monitor has the same bounds.

Starting with Windows is the value `PickyZone` of `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## The copy from Microsoft Store

`scripts/msix.ps1` packs the same program with `msix/AppxManifest.xml`. Two things change when it runs from that package:

- Starting with Windows is the startup task `PickyZone` of the manifest, because Windows ignores the `Run` key of a package. Once the user turns it off in Windows, the app cannot turn it on again: the settings say so.
- Windows keeps what it writes to the registry apart, and deletes it with the package. Until it saves a setting of its own, it reads the one of the copy of the installer, if there is any.

Only one of the two copies can run at a time. If both start with Windows, the second one to start leaves quietly when it is the one from the Store; the other one cannot tell, and opens the selector.

## Accent color

The app follows the accent of Windows. Over a card, a gray or black accent becomes a gray that can be read in light and dark. Over the screen it becomes blue, because the border turns gray to say that sharing is paused.

## Performance

Measured on one PC with Windows 11 and a 5120 x 1440 monitor, over a few seconds each. The CPU is the share of the whole processor used by the app: it does not include the GPU or the work of Windows itself.

| | Result |
|---|---|
| Waiting in the tray | About 2 MB of private memory and 0 ms of CPU in 6 s |
| Opening the selector | 46 to 48 ms |
| Opening the settings | 40 to 80 ms |
| Sharing 2560 x 1440 | 72 MB and 0.07 % of CPU |
| From a change on the screen to the shared window | About 36 ms |

The interface is drawn by software (WARP): only creating the device of the graphics card took about 175 ms. The picture of the zone is copied by the graphics card.

## Debugging

In debug builds, `PICKYZONE_VISIBLE=1` leaves the selector, border and buttons visible to screenshots, and `PICKYZONE_INSTANCE=-dev` runs a copy beside the installed one, with settings of its own.
