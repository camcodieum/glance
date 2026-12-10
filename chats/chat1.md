# File preview sidebar application

_Started 2026-12-09 23:02 UTC_

---

## User

I want an application that ties into microsoft explorer.exe. The app should be made with rust coding language. The app displays an immediate preview of the file  you clicked on. If a folder is clicked on, it list the files and folders inside. the app can be moved where ever needed on the screen. It just saves the user time by not opening the folders and searching for files.

## Assistant



## Assistant



## Assistant



## User

<artifact-content-authored-by-others/>
Answered — Asked for follow-up questions; vibe: Minimal utility (flat, monochrome, dense, monospace details); theme: Both (follow system); variations: 2–3 to compare

## Assistant



## Assistant

I'll design the app's UI as an interactive prototype. I can't compile Rust here, but I can include a Rust implementation spec in the handoff. A few questions first:

_[tool: ask_user]_

Your form came back empty, so I'll pick the functional defaults myself. Before I design, I need a visual direction:

_[tool: ask_user]_

I'll go with sensible defaults: a native-feeling Windows 11 style, light and dark themes, and one polished interactive prototype. The Rust architecture goes in a short companion doc.

_[tool: update_todos]_

_[tool: dc_write]_

_[tool: write_file]_

_[tool: ready_for_verification]_

_[tool: ask_user]_

Building three directions in one file: Native, Minimal utility, and Acrylic. Acrylic gets an opacity slider, presets, and Ctrl+Shift+wheel, like Windows Terminal. Theme can follow the system.

_[tool: run_script]_

_[tool: dc_set_props]_

_[tool: run_script]_

_[tool: ready_for_verification]_

I've added three directions to **Glance Preview** — Native, Minimal utility (the default) and Acrylic — and you switch between them with the **Direction** control at the bottom right. Light or dark follows your system setting, and you can override it in Tweaks or with the half-circle button in the panel header. A background check of this version is still running.

- **Acrylic** has a translucent, blurred panel like Windows Terminal. Only the background fades, so text stays readable. Change it with the % button in the header (a slider plus 100/80/60/40 presets) or hold Ctrl + Shift and scroll over the panel. The blur only shows when the panel sits over something, so drag it on top of the Explorer window to see the effect.
- I also fixed the problems the first check found: the panel no longer covers the Explorer list on first load, there's no sideways scrollbar, and the footer buttons no longer wrap onto two lines.

The Rust plan is in `Glance – Rust architecture.md`. It covers how the app hears about selections in Explorer, how it reuses Windows' own preview handlers for PDF, Office and video, and how the translucent backdrop and always-on-top window work. Next step: pick a direction and I'll refine it, or add a settings screen and a tray menu.

## User

<artifact-content-authored-by-others/>
Found issues — fixing…

## User

Found issues — fixing…

## User

Found issues — fixing…

## Assistant

Root cause: the width is read once at mount, when the iframe is still 0 wide, and never updates. Fix: use a ResizeObserver on the scene.

_[tool: run_script]_

_[tool: ready_for_verification]_

I found the cause of the overlap: the page measured its width once while it was still loading, when the width read as zero, and never checked again. It now keeps checking the actual window width. That means:

- **Explorer columns:** they hide and show as the window narrows, so dates no longer draw over file names.
- **Panel position:** the Glance panel stays at the right edge until you drag it somewhere yourself.

A fresh check is running now.

## User

<artifact-content-authored-by-others/>
Answered — opacity_control: Slider in a settings popover, Slider always visible in the header; opacity_scope: Background only (text stays fully readable); lineup: Minimal utility + Acrylic + the current Windows 11 version; open_q: 1. customizable json file.

## Assistant

Most of this is already in place: all three directions, and opacity that fades only the background. I'm adding an always-visible opacity slider in the Acrylic header, a settings popover, and an editable settings.json that applies changes live, like Windows Terminal.

_[tool: run_script]_

_[tool: run_script]_

_[tool: str_replace_edit]_

_[tool: ready_for_verification]_

I've added the opacity controls and a settings.json editor; a background check is still running.

- **Acrylic header:** an opacity slider and percentage are always visible. Holding Ctrl + Shift and scrolling over the panel still works too.
- **Settings popover (··· button):** it holds the opacity slider and presets (Acrylic only), plus switches for direction, theme (System, Light, Dark), preview trigger and folder view.
- **Edit settings.json:** this opens the settings as text in the panel, like Windows Terminal. Changes apply as you type. If the text isn't valid JSON, it shows the error and keeps the last working settings.

The Rust doc now also covers the settings.json format and how the app reloads it when the file is saved.

The theme toggle moved from the header into the settings popover to make room for the slider.

## User

Found issues — fixing…

## Assistant

_[tool: run_script]_

_[tool: ready_for_verification]_

I changed how the page tracks its width, so the panel and the Explorer columns should now fit narrow windows. It's being checked again now.

- **Width:** the page now reads the real width every time it redraws and on every window resize, instead of measuring once when it loads.
- **Panel:** it stays at the right edge until you drag it. After that it can't be dragged off-screen, and dragging starts from where the panel actually is.

## User

Found issues — fixing…

## Assistant

_[tool: dc_js_str_replace]_

_[tool: ready_for_verification]_

I fixed the settings.json editor, which was opening blank and wiping anything you typed. It now opens showing your current settings, and edits apply as you type. I made this one-line fix without running another check. The last check confirmed the layout fits narrow windows, and the Acrylic slider and settings popover worked.

## User

I just want the additional screen that connects to explorer. Is this how it functions?

## Assistant

Yes. In the real app, Glance is only the floating window. You keep using normal File Explorer, and Glance reads whatever you select there and previews it. It doesn't replace or redraw Explorer.

The Explorer window in the prototype is a stand-in so you can click files and see Glance react. It wouldn't ship.

The flow:
1. You open File Explorer as usual.
2. Glance runs in the background, with a tray icon and a shortcut (Alt+Shift+G) to show or hide it.
3. You click a file in Explorer, and Glance shows it right away: an image, text, PDF pages, video, or a list of what's inside a zip.
4. You click a folder, and Glance lists what's inside without you opening it. You can go into subfolders, filter, and go back, all within Glance.
5. You can drag Glance anywhere, pin a preview, collapse it to a small bar, and set its opacity.

Do you want me to remove the stand-in Explorer so the file shows only the Glance window? I'd keep a small control to switch between sample files so each preview type can still be shown.

## User

yes

## Assistant

_[tool: read_file]_

_[tool: copy_files]_

_[tool: run_script]_

_[tool: ready_for_verification]_

The prototype now shows only the Glance window, centred and still draggable. A background check is still running.

- **Sample files:** a strip of 10 sample files and folders along the bottom stands in for clicking in Explorer. It's labelled as prototype-only, and the arrow keys step through it.
- **Explorer buttons:** "Open" and "Show in Explorer" now show a short message describing what the real app would do.
- **Direction:** the Native / Minimal / Acrylic switch now lives only in the ··· settings and in Tweaks.
- **Old version:** the version with the stand-in Explorer is saved as `Glance Preview (with Explorer mock).dc.html`.

With nothing behind the window, the Acrylic blur shows only as a tint. If you want, I can add a spot to drop in a wallpaper image so the see-through effect is visible.

## User

yes. Also provide me the .msi please

## Assistant

_[tool: copy_starter_component]_

_[tool: run_script]_

_[tool: ready_for_verification]_

I added the wallpaper spot: drag any image onto the background behind the Glance window, and it stays after a reload. The blur then shows through properly when Glance is set to Acrylic. It's being checked in the background.

I can't give you an .msi. I can design and write code here, but I can't compile Rust or build Windows installers.

What I can do is write the full Rust project for you. It would include the source code, the project file, and a setup file for cargo-wix, a tool that turns the app into an .msi. You'd then build the installer on a Windows PC with Rust and the WiX Toolset installed, using `cargo wix`.

I couldn't test the code, so expect a round of fixes when you first build it. Should I write it?

## User

Found issues — fixing…

## Assistant

_[tool: dc_html_str_replace]_

_[tool: ready_for_verification]_

The wallpaper instructions were hidden behind the Glance window, so I added them to the caption above the sample files. It now also says "drop an image on the background to set a wallpaper". I skipped the background check for this one-line text change.

My earlier question still stands: do you want me to write the full Rust project, which you'd then build into an .msi on a Windows PC?

## User

yes, windows 11.

## Assistant

## User

yes, send me the .msi

