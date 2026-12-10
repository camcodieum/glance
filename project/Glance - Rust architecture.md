# Glance: Rust architecture notes

A floating, always-on-top preview window that follows the selection in File Explorer.

## Crates
- `windows` (windows-rs): Win32 + COM (Shell, DWM, preview handlers)
- `slint` or `egui/eframe`: UI. Slint is a good fit for a small native-looking window
- `image`: image decode and thumbnails (or WIC through `windows`)
- `syntect`: syntax highlighting for text and code
- `zip`: archive listings
- `notify`: refresh the folder list when its contents change

## Listening to Explorer
1. Run a COM STA thread and create `ShellWindows` (`IShellWindows`).
2. For each Explorer window, get `IWebBrowser2::Document` → `IShellFolderViewDual`.
3. Subscribe to `DShellFolderViewEvents::SelectionChanged` with a connection point. On each event, read `SelectedItems()` → full path.
4. Subscribe to `DShellWindowsEvents::WindowRegistered` to pick up Explorer windows opened later.
5. Send paths over a channel to the UI thread. Debounce about 80 ms so arrow-key scrolling stays smooth.

The hover trigger needs UI Automation (`IUIAutomation::ElementFromPoint` on a short timer). Treat it as optional; click selection is the reliable path.

## Rendering previews
- Folder: `std::fs::read_dir` on a worker thread. Cap it at about 500 entries and load more lazily.
- Images: `IShellItemImageFactory::GetImage` (fast, uses the Windows thumbnail cache), then a full decode on demand.
- Text and code: read the first 64 KB and highlight it with syntect.
- PDF, Office, video, and audio: host the registered `IPreviewHandler` for the extension (the same handlers the Explorer preview pane uses) in a child HWND.
- Archives: list the entries with `zip`.
- Everything else: show details only (size, dates, version info from `GetFileVersionInfoW`).

## Window
- `WS_EX_TOOLWINDOW | WS_EX_TOPMOST` keeps the window out of the taskbar and above other windows.
- Mica backdrop: `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW)`.
- Drag area: custom title bar via `WM_NCHITTEST` → `HTCAPTION`.
- Save the position, size, pin state, and theme to `%APPDATA%\Glance\config.toml`.
- Tray icon (`Shell_NotifyIconW`) and a global hotkey (`RegisterHotKey`) to show or hide the window.

## settings.json
Stored at `%APPDATA%\Glance\settings.json`. Watch the file with `notify` and hot-reload it on save, like Windows Terminal. Parse it with `serde_json` into a `#[serde(default)]` struct so missing keys fall back to defaults. If the JSON is invalid, keep the last good settings and show the error.

```json
{
  "direction": "acrylic",
  "theme": "system",
  "opacity": 72,
  "previewTrigger": "click",
  "folderView": "list",
  "alwaysOnTop": true,
  "hotkey": "Alt+Shift+G",
  "maxTextPreviewKB": 64,
  "hiddenExtensions": [".tmp", ".lnk"]
}
```

`opacity` changes only the alpha of the backdrop tint, never text or content.
