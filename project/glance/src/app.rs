//! The Glance window. Layout, spacing and colours follow `Glance Preview.dc.html`.

use crate::preview::{self, Cat, Entry, Kind, Preview};
use crate::settings::{self, Direction, FolderView, Settings, Theme};
use crate::theme::{palette, Palette};
use crate::{explorer, win};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CursorIcon, FontFamily, FontId, Id, Rect,
    Rounding, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, Vec2,
    ViewportCommand,
};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

const HEADER_H: f32 = 44.0;
const POPOVER_W: f32 = 264.0;
const COLLAPSED: Vec2 = Vec2::new(260.0, 42.0);

struct Loaded {
    preview: Preview,
    image: Option<ColorImage>,
}

#[derive(Clone, Copy, PartialEq)]
enum Btn {
    Primary,
    Secondary,
}

pub struct GlanceApp {
    store: settings::Store,
    explorer_rx: Receiver<PathBuf>,
    loader_tx: Sender<(PathBuf, Settings)>,
    loaded_rx: Receiver<Loaded>,
    current: Option<Preview>,
    texture: Option<TextureHandle>,
    pending: Option<PathBuf>,
    back: Vec<PathBuf>,
    filter: String,
    pinned: bool,
    collapsed: Option<Vec2>,
    show_settings: bool,
    json_open: bool,
    json_text: String,
    json_err: Option<String>,
    toast: Option<(String, Instant)>,
    dark: bool,
    dark_checked: Instant,
    applied: Option<(Direction, bool)>,
    applied_settings: Settings,
    pal: Palette,
    first_frame: bool,
    /// Ignore size mismatches until then: a resize Glance asked for is still landing.
    size_guard: Instant,
    /// A user resize waiting to settle before it is written to settings.json.
    size_seen: Option<(Vec2, Instant)>,
    _tray: Option<tray_icon::TrayIcon>,
}

fn txt(s: impl Into<String>, size: f32, color: Color32) -> egui::RichText {
    egui::RichText::new(s).size(size).color(color)
}
fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn prop(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

impl GlanceApp {
    pub fn new(cc: &eframe::CreationContext<'_>, store: settings::Store) -> Self {
        install_fonts(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = cc.window_handle() {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                win::set_main_hwnd(w.hwnd.get());
            }
        }

        let (etx, explorer_rx) = channel();
        explorer::spawn(etx, cc.egui_ctx.clone());
        let (loader_tx, loaded_rx) = spawn_loader(cc.egui_ctx.clone());
        win::spawn_hotkey(cc.egui_ctx.clone());
        let tray = make_tray(&cc.egui_ctx);

        let dark = win::system_dark();
        let s = store.settings.clone();
        Self {
            pal: palette(s.direction, dark, s.opacity),
            applied_settings: s,
            store,
            explorer_rx,
            loader_tx,
            loaded_rx,
            current: None,
            texture: None,
            pending: None,
            back: Vec::new(),
            filter: String::new(),
            pinned: false,
            collapsed: None,
            show_settings: false,
            json_open: false,
            json_text: String::new(),
            json_err: None,
            toast: None,
            dark,
            dark_checked: Instant::now(),
            applied: None,
            first_frame: true,
            size_guard: Instant::now(),
            size_seen: None,
            _tray: tray,
        }
    }

    fn request(&mut self, path: PathBuf) {
        self.pending = Some(path.clone());
        self.filter.clear();
        let _ = self.loader_tx.send((path, self.store.settings.clone()));
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn is_dark(&self) -> bool {
        match self.store.settings.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::System => self.dark,
        }
    }

    fn save_settings(&mut self) {
        self.store.save();
    }

    /// Resize to `size`, or remember it for Expand when collapsed.
    fn apply_size(&mut self, ctx: &egui::Context, size: Vec2) {
        if self.collapsed.is_some() {
            self.collapsed = Some(size);
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        self.size_guard = Instant::now() + Duration::from_secs(1);
        self.size_seen = None;
    }

    /// Writes a size the user dragged to back into settings.json, once it has
    /// held still for half a second.
    fn track_resize(&mut self, ctx: &egui::Context) {
        if self.collapsed.is_some() || Instant::now() < self.size_guard {
            self.size_seen = None;
            return;
        }
        let cur = ctx.screen_rect().size().round();
        let clamped = vec2(
            cur.x.clamp(settings::MIN_WIDTH as f32, settings::MAX_SIDE as f32),
            cur.y.clamp(settings::MIN_HEIGHT as f32, settings::MAX_SIDE as f32),
        );
        if clamped == Vec2::from(self.store.settings.window_size()) {
            self.size_seen = None;
            return;
        }
        match self.size_seen {
            Some((seen, since)) if seen == clamped => {
                if since.elapsed() >= Duration::from_millis(500) {
                    self.size_seen = None;
                    let (w, h) = (clamped.x as u32, clamped.y as u32);
                    self.store.settings.width = w;
                    self.store.settings.height = h;
                    // Already the window's size: keep sync() from resizing again.
                    self.applied_settings.width = w;
                    self.applied_settings.height = h;
                    self.save_settings();
                    if self.json_open && self.json_err.is_none() {
                        if let Ok(t) = serde_json::to_string_pretty(&self.store.settings) {
                            self.json_text = t;
                        }
                    }
                }
            }
            _ => self.size_seen = Some((clamped, Instant::now())),
        }
    }

    /// Pull in Explorer selections, finished loads, settings-file edits; push
    /// side effects (backdrop, z-order, autostart) when settings change.
    fn sync(&mut self, ctx: &egui::Context) {
        let mut latest = None;
        while let Ok(p) = self.explorer_rx.try_recv() {
            latest = Some(p);
        }
        if let Some(p) = latest {
            if !self.pinned {
                self.back.clear();
                self.request(p);
            }
        }
        while let Ok(l) = self.loaded_rx.try_recv() {
            if self.pending.as_ref() == Some(&l.preview.path) {
                self.texture = l
                    .image
                    .map(|img| ctx.load_texture("glance-preview", img, TextureOptions::LINEAR));
                self.current = Some(l.preview);
            }
        }
        if self.store.poll() && self.json_open {
            if let Ok(t) = serde_json::to_string_pretty(&self.store.settings) {
                if self.json_err.is_none() {
                    self.json_text = t;
                }
            }
        }
        if self.dark_checked.elapsed() > Duration::from_secs(2) {
            self.dark = win::system_dark();
            self.dark_checked = Instant::now();
        }

        let s = self.store.settings.clone();
        let dark = self.is_dark();
        if self.applied != Some((s.direction, dark)) {
            win::apply_backdrop(s.direction, dark);
            self.applied = Some((s.direction, dark));
        }
        if s.always_on_top != self.applied_settings.always_on_top {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if s.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if s.window_size() != self.applied_settings.window_size() {
            self.apply_size(ctx, Vec2::from(s.window_size()));
        }
        let reload = s.hidden_extensions != self.applied_settings.hidden_extensions
            || s.max_text_preview_kb != self.applied_settings.max_text_preview_kb;
        if reload {
            if let Some(p) = self.current.as_ref().map(|c| c.path.clone()) {
                let f = std::mem::take(&mut self.filter);
                self.request(p);
                self.filter = f;
            }
        }
        self.applied_settings = s.clone();
        self.pal = palette(s.direction, dark, s.opacity);
        apply_style(ctx, &self.pal);
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        // Ctrl + Shift + wheel over Glance changes the Acrylic opacity.
        if self.store.settings.direction == Direction::Acrylic {
            let steps: i32 = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, modifiers, .. }
                            if modifiers.ctrl && modifiers.shift =>
                        {
                            let d = if delta.y != 0.0 { delta.y } else { delta.x };
                            (d != 0.0).then_some(if d > 0.0 { 1 } else { -1 })
                        }
                        _ => None,
                    })
                    .sum()
            });
            if steps != 0 {
                let o = self.store.settings.opacity as i32 + steps * 5;
                self.store.settings.opacity = o.clamp(20, 100) as u8;
                self.save_settings();
            }
        }
        let editing = ctx.wants_keyboard_input();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.json_open {
                self.json_open = false;
            } else {
                self.show_settings = false;
            }
        }
        if !editing
            && ctx.input(|i| {
                i.key_pressed(egui::Key::Backspace)
                    || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
            })
        {
            if let Some(p) = self.back.pop() {
                self.request(p);
            }
        }
    }
}

impl eframe::App for GlanceApp {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.first_frame) {
            // eframe restores last session's size, possibly the collapsed bar;
            // settings.json width/height win.
            self.apply_size(ctx, Vec2::from(self.store.settings.window_size()));
        }
        self.sync(ctx);
        self.track_resize(ctx);
        self.handle_input(ctx);
        ctx.request_repaint_after(Duration::from_millis(700)); // settings.json hot reload

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let full = ui.max_rect();
            if self.collapsed.is_some() {
                self.collapsed_bar(ui, full);
            } else {
                self.panel(ui, full);
            }
        });
        self.overlays(ctx);
    }
}

// ───────────────────────────── layout ─────────────────────────────

impl GlanceApp {
    fn collapsed_bar(&mut self, ui: &mut Ui, full: Rect) {
        let p = self.pal.clone();
        let painter = ui.painter().clone();
        painter.rect(full.shrink(0.5), p.r_pill, p.panel, Stroke::new(1.0_f32, p.line));
        let drag = ui.interact(full, Id::new("drag-collapsed"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let cy = full.center().y;
        painter.rect_filled(
            Rect::from_center_size(pos2(full.left() + 21.0, cy), vec2(10.0, 10.0)),
            3.0,
            p.accent,
        );
        let title = self.current.as_ref().map(|c| c.name.clone()).unwrap_or_else(|| "Glance".into());
        let expand_w = text_w(ui, "Expand", prop(12.0)) + 24.0;
        let title_rect = Rect::from_min_max(
            pos2(full.left() + 36.0, full.top()),
            pos2(full.right() - 6.0 - expand_w - 10.0, full.bottom()),
        );
        elided(&painter, title_rect, &title, prop(12.5), p.ink);
        let r = Rect::from_center_size(
            pos2(full.right() - 6.0 - expand_w / 2.0, cy),
            vec2(expand_w, p.ctl),
        );
        if paint_button(ui, &p, r, "Expand", prop(12.0), p.sel, p.ink, None, p.r_pill).clicked() {
            if let Some(size) = self.collapsed.take() {
                ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(size));
            }
        }
    }

    fn panel(&mut self, ui: &mut Ui, full: Rect) {
        let p = self.pal.clone();
        ui.painter().rect(full.shrink(0.5), p.r_l, p.panel, Stroke::new(1.0_f32, p.line));

        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_H));
        self.header(ui, header);

        let mut top = header.bottom();
        if let Some(err) = self.store.error.clone() {
            let r = Rect::from_min_size(pos2(full.left(), top), vec2(full.width(), 22.0));
            elided(
                ui.painter(),
                r.shrink2(vec2(14.0, 0.0)),
                &format!("{err} · keeping last good settings"),
                mono(11.0),
                p.error,
            );
            top += 22.0;
        }
        let rest = Rect::from_min_max(pos2(full.left(), top), full.max);
        if self.json_open {
            self.json_editor(ui, rest);
        } else {
            self.preview_view(ui, rest);
        }
    }

    fn header(&mut self, ui: &mut Ui, r: Rect) {
        let p = self.pal.clone();
        let ctx = ui.ctx().clone();
        let drag = ui.interact(r, Id::new("drag-header"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let cy = r.center().y;
        let painter = ui.painter().clone();
        painter.rect_filled(
            Rect::from_center_size(pos2(r.left() + 19.0, cy), vec2(10.0, 10.0)),
            3.0,
            p.accent,
        );
        let g = painter.layout_no_wrap("Glance".into(), semibold(13.0), p.ink);
        let gw = g.size().x;
        painter.galley(pos2(r.left() + 32.0, cy - g.size().y / 2.0), g, p.ink);
        if self.pinned {
            let chip = painter.layout_no_wrap("Pinned".into(), prop(11.0), p.ink);
            let cr = Rect::from_min_size(
                pos2(r.left() + 32.0 + gw + 8.0, cy - 9.0),
                vec2(chip.size().x + 16.0, 18.0),
            );
            painter.rect_filled(cr, p.r_l, p.sel);
            painter.galley(cr.center() - chip.size() / 2.0, chip, p.ink);
        }

        // Right-to-left: ×, collapse, pin, ···, [opacity]
        let c = p.ctl;
        let mut x = r.right() - 8.0;
        let mut slot = |w: f32| {
            x -= w;
            let rr = Rect::from_min_size(pos2(x, cy - c / 2.0), vec2(w, c));
            rr
        };
        let close_r = slot(c);
        let collapse_r = slot(c);
        let pin_r = slot(c);
        let set_r = slot(c);

        if paint_button(ui, &p, close_r, "×", prop(18.0), Color32::TRANSPARENT, p.muted, None, p.r_m)
            .on_hover_text("Hide to tray (Alt+Shift+G)")
            .clicked()
        {
            win::set_visible(false, &ctx);
        }
        let cr = paint_button(ui, &p, collapse_r, "", prop(12.0), Color32::TRANSPARENT, p.muted, None, p.r_m)
            .on_hover_text("Collapse");
        ui.painter().rect_filled(
            Rect::from_center_size(collapse_r.center(), vec2(11.0, 1.5)),
            0.0,
            p.muted,
        );
        if cr.clicked() {
            self.collapsed = Some(ctx.screen_rect().size());
            self.show_settings = false;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(COLLAPSED));
        }
        let (pin_bg, pin_fg) = if self.pinned { (p.accent, p.accent_ink) } else { (Color32::TRANSPARENT, p.muted) };
        let pr = paint_button(ui, &p, pin_r, "", prop(12.0), pin_bg, pin_fg, None, p.r_m)
            .on_hover_text("Pin this preview");
        ui.painter().circle_stroke(pin_r.center(), 4.25, Stroke::new(1.5_f32, pin_fg));
        if pr.clicked() {
            self.pinned = !self.pinned;
            self.toast(if self.pinned {
                "Preview pinned. New selections won’t replace it."
            } else {
                "Unpinned. Preview follows your selection."
            });
        }
        let set_bg = if self.show_settings { p.sel } else { Color32::TRANSPARENT };
        if paint_button(ui, &p, set_r, "···", semibold(14.0), set_bg, p.muted, None, p.r_m)
            .on_hover_text("Settings")
            .clicked()
        {
            self.show_settings = !self.show_settings;
        }

        if self.store.settings.direction == Direction::Acrylic {
            let pct_r = Rect::from_min_size(pos2(set_r.left() - 8.0 - 32.0, cy - 8.0), vec2(32.0, 16.0));
            painter.text(
                pct_r.right_center(),
                Align2::RIGHT_CENTER,
                format!("{}%", self.store.settings.opacity),
                mono(11.0),
                p.muted,
            );
            let slider_r = Rect::from_min_size(pos2(pct_r.left() - 6.0 - 72.0, cy - 10.0), vec2(72.0, 20.0));
            if opacity_slider(ui, slider_r, &mut self.store.settings.opacity)
                .on_hover_text("Background opacity (Ctrl + Shift + wheel)")
                .changed()
            {
                self.save_settings();
            }
        }
    }

    fn sub_header(&mut self, ui: &mut Ui, r: Rect) {
        let p = self.pal.clone();
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
        let inner = Rect::from_min_max(pos2(r.left() + 14.0, r.top() + 2.0), pos2(r.right() - 14.0, r.bottom() - 12.0));
        let cy = inner.center().y;
        let mut x = inner.left();

        if !self.back.is_empty() {
            let br = Rect::from_min_size(pos2(x, cy - 14.0), vec2(28.0, 28.0));
            if paint_button(ui, &p, br, "‹", prop(15.0), p.field, p.ink, Some(p.line), p.r_m)
                .on_hover_text("Back")
                .clicked()
            {
                if let Some(b) = self.back.pop() {
                    self.request(b);
                }
            }
            x += 38.0;
        }
        let (title, sub) = match &self.current {
            None => ("Nothing selected".to_string(), "Click a file or folder in File Explorer".to_string()),
            Some(c) => {
                let painter = ui.painter();
                if c.cat == Cat::Folder {
                    folder_icon(painter, Rect::from_min_size(pos2(x, cy - 11.5), vec2(30.0, 23.0)), &p, 4.0);
                    x += 40.0;
                } else {
                    badge(painter, Rect::from_min_size(pos2(x, cy - 12.0), vec2(34.0, 24.0)), &p, c.cat, &c.ext, 10.0);
                    x += 44.0;
                }
                let sub = match &c.kind {
                    Kind::Folder { files, folders, .. } => format!(
                        "{files} {}, {folders} {}",
                        if *files == 1 { "file" } else { "files" },
                        if *folders == 1 { "folder" } else { "folders" }
                    ),
                    _ => format!("{} · {}", preview::type_label(c.cat, &c.ext), preview::fmt_size(c.size)),
                };
                (c.name.clone(), sub)
            }
        };
        let painter = ui.painter();
        let tr = Rect::from_min_max(pos2(x, cy - 18.0), pos2(inner.right(), cy + 1.0));
        elided(painter, tr, &title, semibold(14.0), p.ink);
        let sf = if p.mono_detail { mono(11.5) } else { prop(12.0) };
        let sr = Rect::from_min_max(pos2(x, cy + 1.0), pos2(inner.right(), cy + 18.0));
        elided(painter, sr, &sub, sf, p.muted);
    }

    fn footer_buttons(&mut self, ui: &mut Ui, r: Rect, items: &[(&str, Btn)]) -> Option<usize> {
        let p = self.pal.clone();
        ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0_f32, p.line));
        let mut x = r.left() + 12.0;
        let cy = r.center().y;
        let mut hit = None;
        for (i, (label, kind)) in items.iter().enumerate() {
            let font = if *kind == Btn::Primary { semibold(12.5) } else { prop(12.5) };
            let w = text_w(ui, label, font.clone()) + if *kind == Btn::Primary { 28.0 } else { 24.0 };
            let br = Rect::from_min_size(pos2(x, cy - p.ctl / 2.0), vec2(w, p.ctl));
            let (bg, fg, st) = match kind {
                Btn::Primary => (p.accent, p.accent_ink, None),
                Btn::Secondary => (p.field, p.ink, Some(p.line)),
            };
            if paint_button(ui, &p, br, label, font, bg, fg, st, p.r_m).clicked() {
                hit = Some(i);
            }
            x += w + 8.0;
        }
        // Resize grip, bottom-right.
        let grip = Rect::from_min_size(r.right_bottom() - vec2(14.0, 14.0), vec2(14.0, 14.0));
        let g = ui.interact(grip, Id::new("grip"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeNwSe);
        for (dx, dy) in [(4.0, 10.0), (7.0, 10.0), (10.0, 10.0), (7.0, 7.0), (10.0, 7.0), (10.0, 4.0)] {
            ui.painter().circle_filled(grip.min + vec2(dx, dy), 0.9, p.faint);
        }
        if g.drag_started() {
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::BeginResize(egui::ResizeDirection::SouthEast));
        }
        hit
    }

    fn preview_view(&mut self, ui: &mut Ui, r: Rect) {
        let p = self.pal.clone();
        let sub_h = 52.0;
        let foot_h = p.ctl + 20.0;
        let sub = Rect::from_min_size(r.min, vec2(r.width(), sub_h));
        self.sub_header(ui, sub);
        let has = self.current.is_some();
        let body_bottom = if has { r.bottom() - foot_h } else { r.bottom() };
        let body = Rect::from_min_max(pos2(r.left(), sub.bottom()), pos2(r.right(), body_bottom));

        let mut child = ui.new_child(UiBuilder::new().max_rect(body.shrink2(vec2(0.0, 0.0))));
        child.set_clip_rect(body);
        egui::ScrollArea::vertical()
            .id_salt("body")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                egui::Frame::none().inner_margin(14.0).show(ui, |ui| {
                    ui.set_width(body.width() - 28.0);
                    self.body(ui);
                });
            });

        if has {
            let foot = Rect::from_min_max(pos2(r.left(), body_bottom), r.max);
            let hit = self.footer_buttons(
                ui,
                foot,
                &[("Open", Btn::Primary), ("Copy path", Btn::Secondary), ("Show in Explorer", Btn::Secondary)],
            );
            if let (Some(i), Some(c)) = (hit, self.current.as_ref()) {
                let path = c.path.clone();
                match i {
                    0 => win::open_path(&path),
                    1 => {
                        let t = path.display().to_string();
                        ui.ctx().copy_text(t.clone());
                        self.toast(format!("Copied {t}"));
                    }
                    _ => win::reveal_in_explorer(&path),
                }
            }
        }
    }

    fn body(&mut self, ui: &mut Ui) {
        let p = self.pal.clone();
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let w = ui.available_width();
        let Some(cur) = self.current.take() else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(txt("Click any file in File Explorer to preview it here.", 12.5, p.muted));
                ui.add_space(6.0);
                ui.label(txt("Alt + Shift + G shows or hides Glance.", 11.5, p.faint).family(FontFamily::Monospace));
            });
            return;
        };

        if let Some(err) = &cur.error {
            dashed_box(ui, &p, w, 96.0, &format!("Can’t read this item · {err}"));
        } else {
            match &cur.kind {
                Kind::Folder { entries, .. } => self.folder(ui, entries, w),
                Kind::Image | Kind::Media => self.media(ui, &cur, w),
                Kind::Text { lines, truncated, limit_kb } => text_block(ui, &p, lines, *truncated, *limit_kb, w),
                Kind::Archive { entries, count, total } => archive(ui, &p, entries, *count, *total, w),
                Kind::Details => dashed_box(ui, &p, w, 96.0, "No visual preview · details only"),
            }
            if cur.cat != Cat::Folder {
                ui.add_space(16.0);
                meta_grid(ui, &p, &preview::meta_rows(&cur), w);
            }
        }
        self.current = Some(cur);
    }

    fn folder(&mut self, ui: &mut Ui, entries: &[Entry], w: f32) {
        let p = self.pal.clone();
        // Filter + List/Grid toggle
        let seg_w = text_w(ui, "List", prop(12.0)) + text_w(ui, "Grid", prop(12.0)) + 20.0 * 2.0 + 2.0 + 4.0 + 2.0;
        let (row, _) = ui.allocate_exact_size(vec2(w, p.ctl), Sense::hover());
        let fr = Rect::from_min_max(row.min, pos2(row.right() - seg_w - 8.0, row.bottom()));
        text_field(ui, &p, fr, &mut self.filter, "Filter this folder", Id::new("filter"));
        let sr = Rect::from_min_max(pos2(row.right() - seg_w, row.top()), row.max);
        let cur = if self.store.settings.folder_view == FolderView::Grid { 1 } else { 0 };
        if let Some(i) = segmented(ui, &p, sr, &["List", "Grid"], cur, p.sel, p.ink, 24.0) {
            self.store.settings.folder_view = if i == 0 { FolderView::List } else { FolderView::Grid };
            self.save_settings();
        }
        ui.add_space(10.0);

        let q = self.filter.trim().to_lowercase();
        let shown: Vec<&Entry> = entries.iter().filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q)).collect();
        if shown.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                let t = if entries.is_empty() {
                    "This folder is empty".to_string()
                } else {
                    format!("Nothing matches \"{}\"", self.filter)
                };
                ui.label(txt(t, 12.5, p.muted));
            });
            ui.add_space(28.0);
            return;
        }

        let mut go: Option<PathBuf> = None;
        let mut open: Option<PathBuf> = None;
        let size_text = |e: &Entry| match (e.is_dir, e.items) {
            (true, Some(n)) => format!("{n} {}", if n == 1 { "item" } else { "items" }),
            (true, None) => String::new(),
            _ => preview::fmt_size(e.size),
        };
        if self.store.settings.folder_view == FolderView::List {
            for e in shown.iter().take(1000) {
                let (r, resp) = ui.allocate_exact_size(vec2(w, p.row), Sense::click());
                ui.add_space(1.0);
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let painter = ui.painter();
                if resp.hovered() {
                    painter.rect_filled(r, p.r_m, p.hover);
                }
                let cy = r.center().y;
                let mut x = r.left() + 8.0;
                if e.is_dir {
                    folder_icon(painter, Rect::from_min_size(pos2(x, cy - 7.5), vec2(20.0, 15.0)), &p, 3.0);
                    x += 20.0 + 10.0;
                } else {
                    badge(painter, Rect::from_min_size(pos2(x, cy - 9.0), vec2(26.0, 18.0)), &p, e.cat, &e.ext, 8.5);
                    x += 26.0 + 10.0;
                }
                let chev_w = 10.0;
                let st = size_text(e);
                let sf = if p.mono_detail { mono(11.5) } else { prop(12.0) };
                let sw = text_w(ui, &st, sf.clone());
                let right = r.right() - 8.0;
                let painter = ui.painter();
                if e.is_dir {
                    painter.text(pos2(right - chev_w / 2.0, cy), Align2::CENTER_CENTER, "›", prop(13.0), p.faint);
                }
                painter.text(pos2(right - chev_w - 10.0, cy), Align2::RIGHT_CENTER, &st, sf, p.muted);
                let nr = Rect::from_min_max(pos2(x, r.top()), pos2(right - chev_w - 10.0 - sw - 10.0, r.bottom()));
                elided(painter, nr, &e.name, prop(p.body_size), p.ink);
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                if resp.double_clicked() {
                    open = Some(e.path.clone());
                } else if resp.clicked() {
                    go = Some(e.path.clone());
                }
            }
        } else {
            let gap = 6.0;
            let tw = (w - gap * 2.0) / 3.0;
            let th = 6.0 + 68.0 + 6.0 + 16.0 + 6.0;
            for chunk in shown.chunks(3).take(400) {
                let (row, _) = ui.allocate_exact_size(vec2(w, th), Sense::hover());
                ui.add_space(gap);
                if !ui.is_rect_visible(row) {
                    continue;
                }
                for (i, e) in chunk.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(row.left() + i as f32 * (tw + gap), row.top()), vec2(tw, th));
                    let resp = ui
                        .interact(r, Id::new(("tile", &e.path)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let painter = ui.painter();
                    if resp.hovered() {
                        painter.rect_filled(r, p.r_m, p.hover);
                    }
                    let thumb = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(tw - 12.0, 68.0));
                    painter.rect(thumb, p.r_m, p.code, Stroke::new(1.0_f32, p.line));
                    if e.is_dir {
                        folder_icon(painter, Rect::from_center_size(thumb.center(), vec2(40.0, p.ctl)), &p, 5.0);
                    } else if e.cat == Cat::Image {
                        stripes(painter, thumb.shrink(1.0), p.stripe_a, p.stripe_b, 6.0);
                    } else {
                        badge(painter, Rect::from_center_size(thumb.center(), vec2(34.0, 24.0)), &p, e.cat, &e.ext, 10.0);
                    }
                    let nr = Rect::from_min_size(pos2(r.left() + 6.0, thumb.bottom() + 6.0), vec2(tw - 12.0, 16.0));
                    elided(painter, nr, &e.name, prop(12.0), p.ink);
                    if resp.double_clicked() {
                        open = Some(e.path.clone());
                    } else if resp.clicked() {
                        go = Some(e.path.clone());
                    }
                }
            }
        }
        if shown.len() > 1000 {
            ui.add_space(8.0);
            ui.label(txt(format!("+ {} more", shown.len() - 1000), 12.0, p.muted));
        }
        if let Some(o) = open {
            win::open_path(&o);
        } else if let Some(g) = go {
            if let Some(c) = &self.current {
                self.back.push(c.path.clone());
            }
            self.request(g);
        }
    }

    fn media(&mut self, ui: &mut Ui, cur: &Preview, w: f32) {
        let p = self.pal.clone();
        let label = format!(
            "{} · {}{}",
            preview::type_label(cur.cat, &cur.ext),
            cur.name,
            cur.dims.map(|(a, b)| format!(" · {a} × {b}")).unwrap_or_default()
        );
        let Some(tex) = &self.texture else {
            let h = w * 3.0 / 4.0;
            let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(r, p.r_m, p.code);
            stripes(painter, r, p.stripe_a, p.stripe_b, 8.0);
            painter.rect_stroke(r, p.r_m, Stroke::new(1.0_f32, p.line));
            let g = painter.layout(
                format!("{label}\nNo thumbnail available · press Open"),
                mono(11.5),
                p.muted,
                w - 32.0,
            );
            painter.galley(r.center() - g.size() / 2.0, g, p.muted);
            return;
        };
        let ts = tex.size_vec2();
        let max_h = 380.0;
        let scale = (w / ts.x).min(max_h / ts.y).min(if cur.cat == Cat::Image { 4.0 } else { 1.5 });
        let size = ts * scale;
        let (r, resp) = ui.allocate_exact_size(vec2(w, size.y.max(60.0)), Sense::click());
        let painter = ui.painter();
        painter.rect(r, p.r_m, p.code, Stroke::new(1.0_f32, p.line));
        let img = Rect::from_center_size(r.center(), size);
        egui::Image::new((tex.id(), size)).rounding(Rounding::same(p.r_m - 1.0)).paint_at(ui, img);
        if cur.cat == Cat::Video {
            let painter = ui.painter();
            let c = img.center();
            painter.circle_filled(c, 24.0, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
            painter.add(Shape::convex_polygon(
                vec![c + vec2(-5.0, -9.0), c + vec2(-5.0, 9.0), c + vec2(10.0, 0.0)],
                Color32::from_rgb(0x15, 0x17, 0x1a),
                Stroke::NONE,
            ));
            painter.text(img.left_top() + vec2(12.0, 10.0), Align2::LEFT_TOP, &label, mono(11.0), Color32::from_white_alpha(170));
            if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Play in default app").clicked() {
                win::open_path(&cur.path);
            }
        }
    }

    fn json_editor(&mut self, ui: &mut Ui, r: Rect) {
        let p = self.pal.clone();
        let sub = Rect::from_min_size(r.min, vec2(r.width(), 52.0));
        ui.painter().hline(sub.x_range(), sub.bottom() - 0.5, Stroke::new(1.0_f32, p.line));
        let cy = sub.top() + 2.0 + 19.0;
        let br = Rect::from_min_size(pos2(sub.left() + 14.0, cy - 12.0), vec2(34.0, 24.0));
        ui.painter().rect_filled(br, p.r_s, p.ink);
        ui.painter().text(br.center(), Align2::CENTER_CENTER, "{ }", FontId::new(10.0, FontFamily::Monospace), p.win);
        let x = br.right() + 10.0;
        elided(ui.painter(), Rect::from_min_max(pos2(x, cy - 18.0), pos2(sub.right() - 14.0, cy + 1.0)), "settings.json", semibold(14.0), p.ink);
        elided(
            ui.painter(),
            Rect::from_min_max(pos2(x, cy + 1.0), pos2(sub.right() - 14.0, cy + 18.0)),
            &settings::path().display().to_string(),
            mono(11.5),
            p.muted,
        );

        let foot_h = p.ctl + 20.0;
        let body = Rect::from_min_max(pos2(r.left() + 14.0, sub.bottom() + 12.0), pos2(r.right() - 14.0, r.bottom() - foot_h - 12.0));
        let status_h = 18.0;
        let area = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - status_h - 8.0));
        let border = if self.json_err.is_some() { p.error } else { p.line };
        ui.painter().rect(area, p.r_m, p.code, Stroke::new(1.0_f32, border));
        let mut child = ui.new_child(UiBuilder::new().max_rect(area.shrink2(vec2(12.0, 10.0))));
        let changed = egui::ScrollArea::both()
            .id_salt("json")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.json_text)
                        .font(FontId::new(12.0, FontFamily::Monospace))
                        .frame(false)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(16)
                        .text_color(p.ink),
                )
                .changed()
            })
            .inner;
        if changed {
            match serde_json::from_str::<Settings>(&self.json_text) {
                Ok(s) => {
                    self.store.settings = s;
                    self.json_err = None;
                    self.save_settings();
                }
                Err(e) => self.json_err = Some(e.to_string()),
            }
        }
        let (status, color) = match &self.json_err {
            Some(e) => (format!("Not applied: {e}"), p.error),
            None => ("Valid. Changes apply as you type.".to_string(), p.muted),
        };
        elided(ui.painter(), Rect::from_min_max(pos2(body.left(), body.bottom() - status_h), body.max), &status, mono(11.5), color);

        let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - foot_h), r.max);
        match self.footer_buttons(ui, foot, &[("Done", Btn::Primary), ("Reset to defaults", Btn::Secondary)]) {
            Some(0) => self.json_open = false,
            Some(_) => {
                self.store.settings = Settings::default();
                self.save_settings();
                self.json_err = None;
                self.json_text = serde_json::to_string_pretty(&self.store.settings).unwrap_or_default();
            }
            None => {}
        }
    }

    fn overlays(&mut self, ctx: &egui::Context) {
        let p = self.pal.clone();
        let screen = ctx.screen_rect();
        if self.show_settings && !self.json_open && self.collapsed.is_none() {
            egui::Area::new(Id::new("settings-popover"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(screen.right() - 8.0 - POPOVER_W, screen.top() + HEADER_H))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(p.win)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .rounding(p.r_m)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.set_width(POPOVER_W - 24.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            self.settings_popover(ui);
                        });
                });
        }
        if let Some((msg, t)) = &self.toast {
            if t.elapsed() > Duration::from_millis(1800) {
                self.toast = None;
            } else {
                let msg = msg.clone();
                ctx.request_repaint_after(Duration::from_millis(200));
                let y = screen.bottom() - p.ctl - 20.0 - 16.0;
                egui::Area::new(Id::new("toast"))
                    .order(egui::Order::Tooltip)
                    .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -(screen.bottom() - y)))
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(p.ink)
                            .rounding(p.r_m)
                            .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_max_width(screen.width() - 48.0);
                                ui.add(egui::Label::new(txt(msg, 12.5, p.win)).truncate());
                            });
                    });
            }
        }
    }

    fn settings_popover(&mut self, ui: &mut Ui) {
        let p = self.pal.clone();
        let w = ui.available_width();
        let s = &mut self.store.settings;
        let mut dirty = false;
        if s.direction == Direction::Acrylic {
            let (r, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, "Background opacity", prop(12.0), p.muted);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{}%", s.opacity), mono(12.0), p.ink);
            ui.add_space(6.0);
            let (sr, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
            dirty |= opacity_slider(ui, sr, &mut s.opacity).changed();
            ui.add_space(6.0);
            let (pr, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
            let presets = [100u8, 80, 60, 40];
            let bw = (w - 6.0) / 4.0;
            for (i, v) in presets.iter().enumerate() {
                let br = Rect::from_min_size(pos2(pr.left() + i as f32 * (bw + 2.0), pr.top()), vec2(bw, 22.0));
                let bg = if s.opacity == *v { p.sel } else { Color32::TRANSPARENT };
                if paint_button(ui, &p, br, &v.to_string(), mono(11.0), bg, p.ink, None, p.r_s).clicked() {
                    s.opacity = *v;
                    dirty = true;
                }
            }
            ui.add_space(12.0);
        }
        let rows: [(&str, [&str; 3]); 2] = [("Direction", ["Native", "Minimal", "Acrylic"]), ("Theme", ["System", "Light", "Dark"])];
        for (label, opts) in rows {
            ui.label(txt(label, 12.0, p.muted));
            ui.add_space(6.0);
            let cur = match label {
                "Direction" => s.direction as usize,
                _ => s.theme as usize,
            };
            let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
            if let Some(i) = segmented(ui, &p, r, &opts, cur, p.accent, p.accent_ink, 24.0) {
                match label {
                    "Direction" => s.direction = [Direction::Native, Direction::Minimal, Direction::Acrylic][i],
                    _ => s.theme = [Theme::System, Theme::Light, Theme::Dark][i],
                }
                dirty = true;
            }
            ui.add_space(12.0);
        }
        ui.label(txt("Folders", 12.0, p.muted));
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let cur = (s.folder_view == FolderView::Grid) as usize;
        if let Some(i) = segmented(ui, &p, r, &["List", "Grid"], cur, p.accent, p.accent_ink, 24.0) {
            s.folder_view = if i == 0 { FolderView::List } else { FolderView::Grid };
            dirty = true;
        }
        ui.add_space(12.0);
        ui.label(txt("Window", 12.0, p.muted));
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let cur = (!s.always_on_top) as usize;
        if let Some(i) = segmented(ui, &p, r, &["Always on top", "Normal"], cur, p.accent, p.accent_ink, 24.0) {
            s.always_on_top = i == 0;
            dirty = true;
        }
        ui.add_space(12.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, p.ctl), Sense::hover());
        if paint_button(ui, &p, r, "Edit settings.json", mono(12.0), p.field, p.ink, Some(p.line), p.r_m).clicked() {
            self.json_open = true;
            self.show_settings = false;
            self.json_err = None;
            self.json_text = serde_json::to_string_pretty(&self.store.settings).unwrap_or_default();
        }
        if dirty {
            self.save_settings();
        }
    }
}

// ───────────────────────────── painters ─────────────────────────────

fn text_w(ui: &Ui, s: &str, font: FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_string(), font, Color32::WHITE).size().x
}

/// Single-line text clipped with an ellipsis to `r`, vertically centred.
fn elided(painter: &egui::Painter, r: Rect, s: &str, font: FontId, color: Color32) {
    if r.width() <= 4.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        s.to_string(),
        egui::TextFormat { font_id: font, color, ..Default::default() },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let g = painter.layout_job(job);
    painter.galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, color);
}

#[allow(clippy::too_many_arguments)]
fn paint_button(
    ui: &mut Ui,
    p: &Palette,
    r: Rect,
    label: &str,
    font: FontId,
    bg: Color32,
    fg: Color32,
    stroke: Option<Color32>,
    rounding: f32,
) -> egui::Response {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    painter.rect_filled(r, rounding, bg);
    if resp.hovered() {
        if bg == p.accent {
            painter.rect_filled(r, rounding, Color32::from_white_alpha(20));
        } else if let Some(s) = stroke {
            let _ = s;
            painter.rect_filled(r, rounding, p.hover);
        } else if bg == Color32::TRANSPARENT {
            painter.rect_filled(r, rounding, p.hover);
        } else {
            painter.rect_stroke(r.shrink(0.5), rounding, Stroke::new(1.0_f32, p.line));
        }
    }
    if let Some(s) = stroke {
        painter.rect_stroke(r.shrink(0.5), rounding, Stroke::new(1.0_f32, s));
    }
    if !label.is_empty() {
        painter.text(r.center(), Align2::CENTER_CENTER, label, font, fg);
    }
    resp
}

#[allow(clippy::too_many_arguments)]
fn segmented(
    ui: &mut Ui,
    p: &Palette,
    r: Rect,
    opts: &[&str],
    cur: usize,
    on_bg: Color32,
    on_fg: Color32,
    btn_h: f32,
) -> Option<usize> {
    ui.painter().rect(r.shrink(0.5), p.r_m, p.field, Stroke::new(1.0_f32, p.line));
    let inner = r.shrink(3.0);
    let n = opts.len() as f32;
    let bw = (inner.width() - 2.0 * (n - 1.0)) / n;
    let mut hit = None;
    for (i, o) in opts.iter().enumerate() {
        let br = Rect::from_min_size(
            pos2(inner.left() + i as f32 * (bw + 2.0), inner.center().y - btn_h / 2.0),
            vec2(bw, btn_h),
        );
        let (bg, fg) = if i == cur { (on_bg, on_fg) } else { (Color32::TRANSPARENT, p.ink) };
        if paint_button(ui, p, br, o, prop(12.0), bg, fg, None, p.r_s).clicked() {
            hit = Some(i);
        }
    }
    hit.filter(|i| *i != cur)
}

fn opacity_slider(ui: &mut Ui, r: Rect, v: &mut u8) -> egui::Response {
    let mut f = *v as f32;
    let resp = ui.put(
        r,
        egui::Slider::new(&mut f, 20.0..=100.0)
            .show_value(false)
            .trailing_fill(true)
            .step_by(1.0),
    );
    let nv = f.round() as u8;
    let mut resp = resp;
    if nv != *v {
        *v = nv;
        resp.mark_changed();
    }
    resp
}

fn text_field(ui: &mut Ui, p: &Palette, r: Rect, value: &mut String, hint: &str, id: Id) {
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect(
        r.shrink(0.5),
        p.r_m,
        p.field,
        Stroke::new(1.0_f32, if focused { p.accent } else { p.line }),
    );
    let inner = r.shrink2(vec2(10.0, 0.0));
    ui.put(
        inner,
        egui::TextEdit::singleline(value)
            .id(id)
            .frame(false)
            .hint_text(txt(hint, 12.5, p.faint))
            .font(prop(12.5))
            .text_color(p.ink)
            .vertical_align(egui::Align::Center)
            .desired_width(inner.width()),
    );
}

fn folder_icon(painter: &egui::Painter, r: Rect, p: &Palette, tab: f32) {
    painter.rect_filled(r, Rounding { nw: 2.0, ne: 3.0, sw: 3.0, se: 3.0 }, p.folder);
    painter.rect_filled(
        Rect::from_min_size(r.min, vec2(r.width(), tab)),
        Rounding { nw: 2.0, ne: 3.0, sw: 0.0, se: 0.0 },
        p.folder_tab,
    );
}

fn badge(painter: &egui::Painter, r: Rect, p: &Palette, cat: Cat, ext: &str, size: f32) {
    painter.rect_filled(r, p.r_s, p.badge_bg(cat));
    let label: String = ext.to_uppercase().chars().take(4).collect();
    let label = if label.is_empty() { "—".to_string() } else { label };
    painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::new(size, FontFamily::Name("mono-bold".into())), p.badge_ink);
}

fn stripes(painter: &egui::Painter, r: Rect, a: Color32, b: Color32, step: f32) {
    let painter = painter.with_clip_rect(r);
    painter.rect_filled(r, 0.0, a);
    let h = r.height();
    let mut k = -h;
    while k < r.width() + h {
        painter.line_segment(
            [pos2(r.left() + k, r.top()), pos2(r.left() + k + h, r.bottom())],
            Stroke::new(step * 0.7, b),
        );
        k += step * 2.0;
    }
}

fn dashed_box(ui: &mut Ui, p: &Palette, w: f32, h: f32, msg: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let r = r.shrink(0.5);
    let pts = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    ui.painter()
        .extend(Shape::dashed_line(&pts, Stroke::new(1.0_f32, p.line), 4.0, 3.0));
    let g = ui.painter().layout(msg.to_string(), mono(11.5), p.muted, w - 24.0);
    ui.painter().galley(r.center() - g.size() / 2.0, g, p.muted);
}

fn text_block(ui: &mut Ui, p: &Palette, lines: &[String], truncated: bool, limit_kb: u64, w: f32) {
    let line_h = (12.0f32 * 1.65).round();
    let num_w = (lines.len().max(1).to_string().len() as f32 * 7.5).max(20.0);
    let font = mono(12.0);
    let content_w = lines
        .iter()
        .take(500)
        .map(|l| text_w(ui, l, font.clone()))
        .fold(0.0f32, f32::max)
        + 12.0 + num_w + 12.0 + 12.0;
    let h = lines.len().max(1) as f32 * line_h + 20.0;
    let (outer, _) = ui.allocate_exact_size(vec2(w, h + if content_w > w { 10.0 } else { 0.0 }), Sense::hover());
    ui.painter().rect(outer, p.r_m, p.code, Stroke::new(1.0_f32, p.line));
    let mut child = ui.new_child(UiBuilder::new().max_rect(outer.shrink(1.0)));
    egui::ScrollArea::horizontal()
        .id_salt("text-h")
        .auto_shrink([false, true])
        .show(&mut child, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(content_w.max(w - 2.0), h), Sense::hover());
            let painter = ui.painter();
            for (i, l) in lines.iter().enumerate() {
                let y = r.top() + 10.0 + i as f32 * line_h + line_h / 2.0;
                painter.text(pos2(r.left() + 12.0 + num_w, y), Align2::RIGHT_CENTER, (i + 1).to_string(), font.clone(), p.faint);
                painter.text(pos2(r.left() + 12.0 + num_w + 12.0, y), Align2::LEFT_CENTER, l, font.clone(), p.ink);
            }
        });
    if truncated {
        ui.add_space(6.0);
        ui.label(txt(format!("Showing the first {limit_kb} KB"), 11.5, p.muted).family(FontFamily::Monospace));
    }
}

fn archive(ui: &mut Ui, p: &Palette, entries: &[Entry], count: usize, total: u64, w: f32) {
    let sf = if p.mono_detail { FontFamily::Monospace } else { FontFamily::Proportional };
    ui.label(txt(format!("{count} items · {} unpacked", preview::fmt_size(total)), 12.0, p.muted).family(sf.clone()));
    ui.add_space(8.0);
    let row = p.ctl;
    let shown = entries.len().min(500);
    let h = shown as f32 * (row + 1.0) + 8.0;
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter();
    painter.rect_stroke(r.shrink(0.5), p.r_m, Stroke::new(1.0_f32, p.line));
    for (i, e) in entries.iter().take(shown).enumerate() {
        let rr = Rect::from_min_size(pos2(r.left() + 4.0, r.top() + 4.0 + i as f32 * (row + 1.0)), vec2(w - 8.0, row));
        if !ui.is_rect_visible(rr) {
            continue;
        }
        let cy = rr.center().y;
        badge(painter, Rect::from_min_size(pos2(rr.left() + 8.0, cy - 9.0), vec2(26.0, 18.0)), p, e.cat, if e.is_dir { "DIR" } else { &e.ext }, 8.5);
        let st = if e.is_dir { String::new() } else { preview::fmt_size(e.size) };
        let font = FontId::new(12.0, sf.clone());
        let sw = text_w(ui, &st, font.clone());
        painter.text(pos2(rr.right() - 8.0, cy), Align2::RIGHT_CENTER, &st, font, p.muted);
        elided(painter, Rect::from_min_max(pos2(rr.left() + 44.0, rr.top()), pos2(rr.right() - 8.0 - sw - 10.0, rr.bottom())), &e.name, prop(p.body_size), p.ink);
    }
    if count > shown {
        ui.add_space(6.0);
        ui.label(txt(format!("+ {} more", count - shown), 12.0, p.muted));
    }
}

fn meta_grid(ui: &mut Ui, p: &Palette, rows: &[(&'static str, String)], w: f32) {
    for (i, (k, v)) in rows.iter().enumerate() {
        if i > 0 {
            ui.add_space(7.0);
        }
        let font = if *k == "Location" { mono(12.0) } else { prop(12.0) };
        let g = ui.painter().layout(v.clone(), font, p.ink, w - 96.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y.max(16.0)), Sense::hover());
        ui.painter().text(r.left_top(), Align2::LEFT_TOP, *k, prop(12.0), p.muted);
        ui.painter().galley(pos2(r.left() + 96.0, r.top()), g, p.ink);
    }
}

// ───────────────────────────── setup ─────────────────────────────

fn apply_style(ctx: &egui::Context, p: &Palette) {
    ctx.style_mut(|s| {
        let v = &mut s.visuals;
        v.dark_mode = p.ink.r() > 128;
        v.override_text_color = Some(p.ink);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = p.win;
        v.extreme_bg_color = p.field;
        v.selection.bg_fill = p.accent.gamma_multiply(0.45);
        v.selection.stroke = Stroke::new(1.0_f32, p.accent);
        v.text_cursor.stroke = Stroke::new(1.5_f32, p.ink);
        v.hyperlink_color = p.accent;
        for wv in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            wv.bg_fill = p.accent;
            wv.weak_bg_fill = p.bar;
            wv.fg_stroke = Stroke::new(1.0_f32, p.ink);
            wv.bg_stroke = Stroke::NONE;
        }
        v.widgets.inactive.bg_fill = p.bar; // slider rail
        s.spacing.slider_rail_height = 4.0;
        s.spacing.interact_size.y = 18.0;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.text_styles.insert(egui::TextStyle::Body, prop(p.body_size));
        s.text_styles.insert(egui::TextStyle::Button, prop(p.body_size));
        s.text_styles.insert(egui::TextStyle::Monospace, mono(12.0));
    });
}

fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let load = |names: &[&str]| -> Option<Vec<u8>> {
        names.iter().find_map(|n| std::fs::read(format!("{dir}\\Fonts\\{n}")).ok())
    };
    let mut add = |key: &str, data: Option<Vec<u8>>| -> Option<String> {
        data.map(|d| {
            defs.font_data.insert(key.into(), egui::FontData::from_owned(d));
            key.to_string()
        })
    };
    let ui = add("segoe", load(&["SegoeUIVF.ttf", "segoeui.ttf"]));
    let sb = add("segoe-sb", load(&["seguisb.ttf"]));
    let mono_f = add("cascadia", load(&["CascadiaMono.ttf", "CascadiaCode.ttf", "consola.ttf"]));
    let mono_b = add("cascadia-b", load(&["consolab.ttf"]));
    let sym = add("symbol", load(&["seguisym.ttf"]));

    let prop_list = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mono_list = defs.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &[&Option<String>], rest: &[String]| -> Vec<String> {
        let mut v: Vec<String> = first.iter().filter_map(|o| (*o).clone()).collect();
        v.extend(rest.iter().cloned());
        if let Some(s) = &sym {
            v.push(s.clone());
        }
        v
    };
    let p = with(&[&ui], &prop_list);
    let m = with(&[&mono_f], &mono_list);
    defs.families.insert(FontFamily::Proportional, p.clone());
    defs.families.insert(FontFamily::Monospace, m.clone());
    defs.families.insert(FontFamily::Name("semibold".into()), with(&[&sb, &ui], &prop_list));
    defs.families.insert(FontFamily::Name("mono-bold".into()), with(&[&mono_b, &mono_f], &mono_list));
    ctx.set_fonts(defs);
}

/// Background loader: newest request wins, so arrow-key scrolling in Explorer stays smooth.
fn spawn_loader(ctx: egui::Context) -> (Sender<(PathBuf, Settings)>, Receiver<Loaded>) {
    let (tx, rx) = channel::<(PathBuf, Settings)>();
    let (otx, orx) = channel();
    thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            thread::sleep(Duration::from_millis(60)); // debounce
            while let Ok(newer) = rx.try_recv() {
                job = newer;
            }
            let (path, s) = job;
            let preview = preview::load(&path, &s);
            let image = match preview.kind {
                Kind::Image => decode_image(&path).or_else(|| thumb(&path, 768)),
                Kind::Media => thumb(&path, 768),
                _ => None,
            };
            if otx.send(Loaded { preview, image }).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (tx, orx)
}

fn decode_image(path: &std::path::Path) -> Option<ColorImage> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 1600 || img.height() > 1600 { img.thumbnail(1600, 1600) } else { img };
    let rgba = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

fn thumb(path: &std::path::Path, size: i32) -> Option<ColorImage> {
    let (w, h, px) = win::thumbnail(path, size)?;
    Some(ColorImage::from_rgba_unmultiplied([w, h], &px))
}

fn make_tray(ctx: &egui::Context) -> Option<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let img = image::load_from_memory(include_bytes!("../assets/icon-32.png")).ok()?.to_rgba8();
    let icon = tray_icon::Icon::from_rgba(img.to_vec(), img.width(), img.height()).ok()?;
    let menu = Menu::new();
    let show = MenuItem::new("Show / hide    Alt+Shift+G", true, None);
    let edit = MenuItem::new("Open settings.json", true, None);
    let quit = MenuItem::new("Quit Glance", true, None);
    let _ = menu.append_items(&[&show, &edit, &PredefinedMenuItem::separator(), &quit]);
    let (show_id, edit_id, quit_id) = (show.id().clone(), edit.id().clone(), quit.id().clone());

    let c = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id == show_id {
            win::toggle_visible(&c);
        } else if e.id == edit_id {
            win::open_path(&settings::path());
        } else if e.id == quit_id {
            std::process::exit(0);
        }
    }));
    let c = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            win::toggle_visible(&c);
        }
    }));
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Glance · Alt+Shift+G")
        .with_icon(icon)
        .build()
        .ok()
}
