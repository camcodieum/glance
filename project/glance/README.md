# Glance

A small floating window that previews whatever you select in File Explorer:
images, text and code, PDF/Office/video thumbnails, zip contents, and folder
listings you can browse without opening them. Windows 10 (1809+) / 11, x64.
The Mica and Acrylic backdrops need Windows 11.

## Install

Run `Glance-0.1.0-x64.msi`. It installs to `C:\Program Files\Glance`, adds a
Start menu shortcut and a Startup shortcut (so Glance runs when you sign in),
and uninstalls cleanly from **Settings → Apps**. The installer isn't code-signed,
so SmartScreen will warn on first run: choose **More info → Run anyway**.

`glance.exe` on its own also works as a portable build.

## Use

| Action | How |
|---|---|
| Preview | Click a file or folder in File Explorer |
| Browse a folder inside Glance | Click a row; **‹** or Backspace goes back |
| Open in default app | **Open**, or double-click a row |
| Show / hide Glance | **Alt + Shift + G**, the tray icon, or **×** |
| Move / resize | Drag the header / drag the bottom-right grip |
| Keep the current preview | Pin button (ring icon) |
| Small bar mode | Collapse button (–) |
| Acrylic opacity | Header slider, ··· menu presets, or **Ctrl + Shift + wheel** |

## Settings

`%APPDATA%\Glance\settings.json` is reloaded live when saved, like Windows
Terminal. Invalid JSON keeps the last good settings and shows the error. You
can also edit it inside Glance with **··· → Edit settings.json**.

```json
{
  "direction": "acrylic",
  "theme": "system",
  "opacity": 72,
  "folderView": "list",
  "alwaysOnTop": true,
  "maxTextPreviewKB": 64,
  "hiddenExtensions": [".tmp", ".lnk"],
  "width": 400,
  "height": 600
}
```

`direction`: `native` | `minimal` | `acrylic`. `theme`: `system` | `light` | `dark`.
`opacity`: 20–100, Acrylic only; it fades the backdrop, never the text. `folderView`:
`list` | `grid`. `width` / `height`: window size in pixels at 100% display
scaling (minimum 260 × 200); saving the file resizes Glance right away, and
dragging the resize grip writes the new size back here. Missing keys fall back
to these defaults.

## Build

From Linux (what produced the shipped files):

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt-get install gcc-mingw-w64-x86-64 wixl
./build-windows.sh            # → dist/glance.exe, dist/Glance-0.1.0-x64.msi
```

On Windows: `cargo build --release`, then build the MSI with WiX 3
(`candle -arch x64 wix\glance.wxs` + `light`) after pointing the `File Source=`
in `wix/glance.wxs` at `target\release\glance.exe`.

Regenerate the icon with `python3 tools/make_icon.py`.

## Layout

| File | Role |
|---|---|
| `src/explorer.rs` | Polls the foreground Explorer window (IShellWindows, active tab) for the selection |
| `src/preview.rs` | Classifies the item and loads folder listings, text, zip entries and metadata |
| `src/app.rs` | The egui UI, ported from `Glance Preview.dc.html` |
| `src/theme.rs` | Native / Minimal / Acrylic × light / dark tokens from the design |
| `src/win.rs` | DWM backdrop, thumbnails (IShellItemImageFactory), shell open/reveal, hotkey |
| `src/settings.rs` | settings.json load, save and hot reload |
| `wix/glance.wxs` | MSI definition |

## Known limits

- **Preview on hover** from the prototype isn't implemented. Previews follow
  the click selection.
- PDF, Office, video and audio show the Windows thumbnail (first page, a frame,
  or album art) rather than a full in-pane viewer. There's no page flipping or
  in-place playback yet; **Open** hands off to the default app.
- Grid view shows type tiles, not per-file thumbnails.
