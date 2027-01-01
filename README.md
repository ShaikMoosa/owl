<div align="center">

<img src="public/owl-logo.png" alt="" width="96" height="96">

# Owl

**A calm, local-first screenshot workspace for Windows.**

[![CI](https://github.com/ShaikMoosa/owl/actions/workflows/ci.yml/badge.svg)](https://github.com/ShaikMoosa/owl/actions/workflows/ci.yml)
![Platform: Windows 10 and 11](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4)
![Status: pre-release](https://img.shields.io/badge/status-pre--release-orange)

[Download](https://github.com/ShaikMoosa/owl/releases/tag/v0.2.0) ·
[Features](#features) ·
[Build from source](#build-from-source) ·
[Documentation](#documentation)

<img src="docs/screenshots/capture.png" alt="Owl's Capture screen, with capture modes, cursor and desktop icon options, and the Capture fullscreen button" width="900">

</div>

Owl takes screenshots, keeps a history of them and dresses them up for sharing.
Your captures stay on your computer.

> [!NOTE]
> Owl is an early pre-release. Several capture modes shown in the app are not
> built yet.

## Features

- **Capture** the whole display or a selected area, from the app, the tray or a
  system-wide shortcut. **Previous area** takes the last area again. Adjust an
  area before capturing it, with a magnifier, handles, typed sizes, an aspect
  lock or the keyboard.
- **All-In-One:** one shortcut freezes the screen with a bar to take an area, the
  whole display or its text.
- **Capture Text:** drag over text and it is copied, using the recognition built
  into Windows, on your computer. **Copy text** does the same for a finished
  capture, and in the editor for the picture as you have edited it, so words you
  redacted are not read. Choose the language, line breaks and link detection in
  **Settings**.
- **Change shortcuts** in **Settings**.
- **Annotate any image:** open, drop or paste a PNG, JPEG or WebP on the
  **Annotate** screen.
- **Options** to include the mouse cursor or hide desktop icons.
- **Copy** to the clipboard, or **save** as PNG to `Pictures\Owl`. The drawing
  editor also saves JPEG and WebP.
- **History** to browse, preview, pin and delete earlier captures, and to search
  them by date, time or size.
- **Projects:** save a drawing as an Owl project (`.owl`) and keep editing it
  later. A project holds the drawing and a flattened preview, never the original
  picture, and opens on the PC that made it. _(Not in the v0.2.0 installer.)_
- **Autosave:** unsaved drawings are kept as you work, and offered back if Owl or
  Windows closes unexpectedly. _(Not in the v0.2.0 installer.)_
- **Draw** on a capture: press **Annotate** on it to add boxes, ellipses, lines,
  straight, curved, tapered or double arrows, text, numbered counters, pencil
  strokes, highlights and spotlights. Turn, line up, layer, duplicate and hide
  what you drew, with the mouse or the keyboard.
- **Redact** with pixelate, blur or a solid block. The covered pixels are left
  out of what you copy or save, not just hidden.
- **Crop, resize, rotate and flip**, then copy the result or save a new file. The
  original is never changed.
- **Polish** any PNG on the **Annotate** screen: backgrounds and gradients,
  padding, rounded corners, drop shadow, aspect ratios, flip and rotate,
  reusable style presets and 2 to 9 image collages.

### Not built yet

Window, scrolling and timed capture, screen recording (Studio), automatic
detection of things to redact, combining and backgrounds inside the drawing
editor, opening a project on another PC, settings other than shortcuts, text
recognition and the update check, and cloud sharing.

## Screenshots

**Style a screenshot.** Pick a background, aspect ratio, alignment, padding and
corners.

<img src="docs/screenshots/annotate-controls.png" alt="Annotate screen with aspect ratio, background, alignment, shadow and padding controls" width="900">

**See the result.** The image is rendered locally, and the source file is never
overwritten.

<img src="docs/screenshots/annotate-result.png" alt="A sample chart framed on a blue gradient background with rounded corners and a shadow" width="900">

## Install

1. Download `Owl_0.2.0_x64-setup.exe` from the
   [v0.2.0 release](https://github.com/ShaikMoosa/owl/releases/tag/v0.2.0).
2. Optionally, check it against the `.sha256` file from the same release:

   ```powershell
   Get-FileHash .\Owl_0.2.0_x64-setup.exe -Algorithm SHA256
   ```

3. Run the installer. It installs for the current user only.

The installer is **not code-signed**, so Windows or your antivirus may warn you
before it runs. You need Windows 10 or 11 (x64).

Owl offers newer versions itself, in the sidebar and in **Settings**. 0.1.1 and
earlier cannot, so run this installer over them by hand; your history is kept.

## Usage

Open **Owl** from the Start menu. It lives in the system tray.

| Action | Shortcut | Also available from |
|---|---|---|
| All-In-One | `Ctrl+Shift+1` | Tray |
| Capture fullscreen | `Ctrl+Shift+3` | Capture screen, tray |
| Capture area | `Ctrl+Shift+4` | Capture screen, tray |
| Capture text | `Ctrl+Shift+T` | Capture screen (Text mode), tray |
| Capture previous area | none | Capture screen (Area mode), tray |
| Open capture history | none | Sidebar, tray |

After dragging an area, press `Enter` or double-click to capture it, or `Esc` to
cancel. The arrow keys move it, `Ctrl` with them resizes it, and `Shift` moves in
steps of 10. Capture text reads as soon as you release.

Change or switch off any shortcut in **Settings**. While Owl runs, a shortcut it
holds does not reach other programs: `Ctrl+Shift+T` reopens a closed tab in most
browsers, so change it if you use that. If another program already holds a
shortcut, Owl starts without it and **Settings** says so.

Capture text reads the languages installed in Windows. See
[the benchmark](docs/ocr-benchmark.md) for how well it does.

## Privacy

Captures, history and autosaved drawings are stored on your computer, under your
Windows user profile. This version has no cloud service or upload feature. A capture records
whatever is on screen, so check for private information before you share one.

When it starts, Owl asks GitHub whether there is a newer version, and sends
nothing about you or your captures. Switch **Check when Owl starts** off in
**Settings** to stop that.

## Build from source

**Prerequisites:** Node.js 24, npm 11+, Rust 1.89+ with the MSVC build tools, and
[Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/)
(including WebView2).

```powershell
git clone https://github.com/ShaikMoosa/owl.git
cd owl
npm install
npm run tauri dev
```

| Command | What it does |
|---|---|
| `npm run tauri dev` | Run the desktop app |
| `npm run dev` | Preview the interface in a browser at `http://127.0.0.1:1420` |
| `npm run check` | Type check, lint, test and build the frontend |
| `cargo test -p owl-core` | Test the Rust core |
| `npm run tauri -- build --bundles nsis` | Build the Windows installer |

## Project layout

Owl is a [Tauri 2](https://v2.tauri.app/) app: a Rust host with a React 19 and
TypeScript interface.

| Path | Purpose |
|---|---|
| `src/` | React interface |
| `src-tauri/` | Desktop host, tray, shortcuts and app commands |
| `crates/owl-core/` | Platform-neutral logic: actions, images, history, settings |
| `crates/owl-platform-windows/` | Windows screen capture, clipboard and window data |
| `contracts/` | Snapshot of the Rust-owned action list |
| `docs/` | Architecture, decisions, threat model and feature notes |

## Documentation

- [Engineering handbook](docs/README.md), with an index of all feature notes
- [Architecture](docs/architecture.md)
- [Architecture decision records](docs/adr/README.md)
- [Threat model](docs/security/threat-model.md)
- [Release smoke checklist](docs/release/v0.1-smoke.md)

## Contributing

Found a bug or have an idea?
[Open an issue](https://github.com/ShaikMoosa/owl/issues). Before sending a pull
request, read [CONTRIBUTING.md](CONTRIBUTING.md) and run the checks listed there.
Never include real captured screens, keys or tokens.

## License

No license has been chosen yet, so all rights are reserved. Third-party
components keep their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
