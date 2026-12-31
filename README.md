<p align="center">
  <img src="docs/images/social-preview.png" alt="PickyZone, share one part of an ultrawide screen in a call, opened with Win + Shift + Z" width="820">
</p>

<h1 align="center">PickyZone: share one part of your screen on Windows 11</h1>

<p align="center">
  Press <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd>, pick a zone, and the call sees only that.<br>
  Made for ultrawide monitors, where a whole shared screen is too small for the others to read.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11">
  <img src="https://img.shields.io/badge/built_with-Rust-b7410e" alt="Rust">
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#share-a-zone">Share a zone</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="README.es.md">Español</a>
</p>

## Features

- **Opens anywhere** with a global shortcut you can change.
- **Left, center or right** with one key, or drag to share any part of the screen.
- **A normal window for the call:** it shares a window called **Shared zone**, so it needs no plugin or virtual camera.
- **Your controls stay yours:** the border and the buttons around the zone are not in what the others see.
- **Pause** when you need to look at something else. The others keep the last picture.
- **Looks like Windows**, with its light or dark mode and its accent color.
- **English and Spanish,** following the language of Windows, or the one you choose.
- **Light on your PC:** about 2 MB of memory and no CPU while it waits. The selector opens in about 50 ms. See [the measurements](docs/architecture.md#performance).

<table>
  <tr>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
        <img src="docs/images/settings-light.png" alt="Settings with the two shortcuts, start with Windows and language" width="300">
      </picture><br>Settings
    </td>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/language-dark.png">
        <img src="docs/images/language-light.png" alt="The language view, with Automatic, Español and English" width="300">
      </picture><br>Language
    </td>
  </tr>
</table>

## Install

1. Open [Releases](https://github.com/felipevogtf/pickyzone/releases) and download `PickyZone_x.y.z_x64-setup.exe`.
2. Run it. It installs for your user only, without administrator rights.
3. The installer is not code-signed, so Windows may show "Windows protected your PC". If you trust this project, choose **More info**, then **Run anyway**.
   You can also [build it yourself](#development).

It stays in the system tray. To open it every day, turn on **Start with Windows** in its settings.

To update it, run the new installer: your settings stay. To uninstall it, use **Settings > Apps > Installed apps** in Windows, which removes its settings too.

## Share a zone

1. Press <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd>, or click the tray icon.
2. Pick **Left**, **Center** or **Right**, or drag over the part you want.
3. In your call, choose to share a **window** and pick **Shared zone**.

A border marks what is being shared. The buttons next to it pause, change the zone, move it or stop. To move it, hold the button with four arrows and drag: the others see the last picture until you let go, and <kbd>Esc</kbd> puts it back. You can change or move the zone without sharing again in the call.

## Keyboard shortcuts

| Key | Action |
|---|---|
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd> | Open or close the zone selector. Sharing goes on meanwhile |
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>X</kbd> | Pause or resume |

In the selector:

| Key | Action |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> or click | Share the left, center or right zone |
| <kbd>←</kbd> <kbd>→</kbd> and <kbd>Enter</kbd> | Move between zones and share one |
| Drag | Share any part. Hold <kbd>Shift</kbd> to keep 16:9 |
| <kbd>Delete</kbd> | Stop sharing |
| <kbd>Esc</kbd> | Close the selector |

## Settings

Right-click the tray icon and choose **Settings…**. Changes are saved at once.

| Setting | What it does |
|---|---|
| Choose zone, Pause | Choose **Change** and press the new keys. It needs `Win`, or two of `Ctrl`, `Alt` and `Shift`. `Ctrl` or `Alt` alone work only with `F1` to `F24`, except `Alt` + `F4` |
| Start with Windows | Opens PickyZone in the tray when you sign in. Off by default |
| Language | **Automatic** follows Windows: Spanish if Windows is in Spanish, English for any other language. You can also pick one |

A combination that is already taken, or that writes a character with `AltGr`, is refused, and the row says why.

## Privacy

- No account, no telemetry and no connection to the internet. The picture goes only to the window you share.
- Nothing is recorded or saved to disk.
- While you record a new shortcut, and only then, PickyZone listens to the keyboard to know which keys you press. It ignores what is typed in other windows.
- Its settings stay on your PC, in the registry under `HKCU\Software\PickyZone`.

The full text is in the [privacy policy](PRIVACY.md).

## FAQ

**The shortcut does nothing.** Another app may be using it. Open **Settings…** from the tray icon and choose a different one.

**I do not see "Shared zone" in the call.** Choose the zone first: the window exists only while you share. Then look for it among the windows, not the screens.

**What do the others see while it is paused?** The last picture before the pause. Choosing another zone ends the pause; moving it does not.

**Can I share a monitor in portrait?** Not yet. PickyZone tells you when the monitor is rotated.

**Does it work with a screen reader?** The tray menu does. The settings panel works with the keyboard, but screen readers cannot read it yet.

**How do I close it completely?** Right-click the tray icon and choose **Exit**.

**Does it work on Windows 10, macOS or Linux?** It is made for and tested on Windows 11 only.

## Development

You need stable Rust and the Visual Studio C++ Build Tools.

```powershell
git clone https://github.com/felipevogtf/pickyzone.git
cd pickyzone
cargo build --release
.\target\release\pickyzone.exe
```

| Command | Purpose |
|---|---|
| `cargo run` | A debug build |
| `scripts\check.ps1` | Format, lint and tests. Needs PowerShell 7 |
| `scripts\icon.ps1` | Draws `assets\icon.ico` and the images of the Store package |
| `scripts\installer.ps1` | Builds the installer. Needs PowerShell 7 and [Inno Setup 6](https://jrsoftware.org/isinfo.php) |
| `scripts\msix.ps1` | Builds the package for Microsoft Store. Needs PowerShell 7 and the Windows SDK |
| `cargo run --release --example window_check` | Shares a zone, captures its window as a call app would and counts the changes that arrive |

PickyZone is built with Rust and the Windows API, without a web view. The structure and the reasons behind it are in [docs/architecture.md](docs/architecture.md).

## License

[MIT](LICENSE) © Felipe Vogt. The licenses of what it includes are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

PickyZone is an independent project, not affiliated with Microsoft. From the author of [StickyPicky](https://github.com/felipevogtf/stickypicky), a sticker and GIF picker for Windows 11.
