//! Colour tokens ported 1:1 from `themeVars()` in `Glance Preview.dc.html`.

use crate::preview::Cat;
use crate::settings::Direction;
use eframe::egui::Color32;

#[derive(Clone)]
pub struct Palette {
    pub win: Color32,
    pub panel: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub hover: Color32,
    pub sel: Color32,
    pub accent: Color32,
    pub accent_ink: Color32,
    pub field: Color32,
    pub stripe_a: Color32,
    pub stripe_b: Color32,
    pub code: Color32,
    pub bar: Color32,
    /// `Some` in Minimal: monochrome badges.
    pub badge: Option<Color32>,
    pub badge_ink: Color32,
    pub folder: Color32,
    pub folder_tab: Color32,
    pub error: Color32,
    pub r_s: f32,
    pub r_m: f32,
    pub r_l: f32,
    pub r_pill: f32,
    pub row: f32,
    pub ctl: f32,
    /// Detail text (sizes, subtitles) uses the monospace face.
    pub mono_detail: bool,
    pub body_size: f32,
}

/// OKLCH → sRGB (Björn Ottosson's reference matrices).
pub fn oklch(l: f32, c: f32, h_deg: f32) -> Color32 {
    let h = h_deg.to_radians();
    let (a, b) = (c * h.cos(), c * h.sin());
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_35 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let r = 4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3;
    let g = -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3;
    let enc = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        let v = if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u8
    };
    Color32::from_rgb(enc(r), enc(g), enc(bl))
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}
fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn palette(dir: Direction, dark: bool, opacity: u8) -> Palette {
    let mut p = if dark {
        Palette {
            win: hex(0x1e1f23),
            panel: rgba(38, 39, 44, 0.88),
            ink: hex(0xebecef),
            muted: hex(0xa3a6ad),
            faint: hex(0x72767e),
            line: rgba(255, 255, 255, 0.09),
            hover: rgba(255, 255, 255, 0.055),
            sel: oklch(0.37, 0.07, 250.0),
            accent: oklch(0.75, 0.12, 250.0),
            accent_ink: hex(0x0f1115),
            field: rgba(255, 255, 255, 0.05),
            stripe_a: rgba(255, 255, 255, 0.03),
            stripe_b: rgba(255, 255, 255, 0.07),
            code: rgba(255, 255, 255, 0.035),
            bar: rgba(255, 255, 255, 0.18),
            badge: None,
            badge_ink: Color32::WHITE,
            folder: oklch(0.8, 0.12, 82.0),
            folder_tab: oklch(0.72, 0.13, 72.0),
            error: oklch(0.6, 0.18, 25.0),
            r_s: 4.0,
            r_m: 6.0,
            r_l: 10.0,
            r_pill: 21.0,
            row: 32.0,
            ctl: 30.0,
            mono_detail: false,
            body_size: 13.0,
        }
    } else {
        Palette {
            win: hex(0xfbfbfc),
            panel: rgba(250, 250, 251, 0.86),
            ink: hex(0x1a1c20),
            muted: hex(0x5b6068),
            faint: hex(0x8b9098),
            line: rgba(20, 24, 32, 0.1),
            hover: rgba(20, 24, 32, 0.05),
            sel: oklch(0.92, 0.045, 250.0),
            accent: oklch(0.5, 0.15, 250.0),
            accent_ink: Color32::WHITE,
            field: Color32::WHITE,
            stripe_a: rgba(20, 24, 32, 0.035),
            stripe_b: rgba(20, 24, 32, 0.075),
            code: rgba(20, 24, 32, 0.035),
            bar: rgba(20, 24, 32, 0.16),
            badge: None,
            badge_ink: Color32::WHITE,
            folder: oklch(0.8, 0.12, 82.0),
            folder_tab: oklch(0.72, 0.13, 72.0),
            error: oklch(0.6, 0.18, 25.0),
            r_s: 4.0,
            r_m: 6.0,
            r_l: 10.0,
            r_pill: 21.0,
            row: 32.0,
            ctl: 30.0,
            mono_detail: false,
            body_size: 13.0,
        }
    };
    match dir {
        Direction::Native => {}
        Direction::Minimal => {
            p.r_s = 2.0;
            p.r_m = 3.0;
            p.r_l = 4.0;
            p.r_pill = 4.0;
            p.row = 26.0;
            p.ctl = 26.0;
            p.mono_detail = true;
            p.body_size = 12.5;
            if dark {
                p.win = hex(0x161616);
                p.panel = hex(0x161616);
                p.ink = hex(0xe6e6e6);
                p.muted = hex(0x9b9b9b);
                p.faint = hex(0x6b6b6b);
                p.line = rgba(255, 255, 255, 0.13);
                p.hover = rgba(255, 255, 255, 0.05);
                p.sel = rgba(255, 255, 255, 0.1);
                p.accent = hex(0xe6e6e6);
                p.accent_ink = hex(0x111111);
                p.field = rgba(255, 255, 255, 0.04);
                p.code = rgba(255, 255, 255, 0.03);
                p.bar = rgba(255, 255, 255, 0.16);
                p.badge = Some(rgba(255, 255, 255, 0.1));
                p.badge_ink = hex(0xe6e6e6);
                p.folder = hex(0x4f4f4f);
                p.folder_tab = hex(0x6e6e6e);
            } else {
                p.win = hex(0xfafafa);
                p.panel = hex(0xfafafa);
                p.ink = hex(0x111111);
                p.muted = hex(0x5a5a5a);
                p.faint = hex(0x8e8e8e);
                p.line = rgba(0, 0, 0, 0.14);
                p.hover = rgba(0, 0, 0, 0.05);
                p.sel = rgba(0, 0, 0, 0.09);
                p.accent = hex(0x111111);
                p.accent_ink = hex(0xfafafa);
                p.field = Color32::WHITE;
                p.code = rgba(0, 0, 0, 0.03);
                p.bar = rgba(0, 0, 0, 0.16);
                p.badge = Some(rgba(0, 0, 0, 0.08));
                p.badge_ink = hex(0x111111);
                p.folder = hex(0xc4c4c4);
                p.folder_tab = hex(0x9e9e9e);
            }
        }
        Direction::Acrylic => {
            let a = opacity.clamp(20, 100) as f32 / 100.0;
            p.panel = if dark { rgba(30, 31, 35, a) } else { rgba(246, 246, 248, a) };
            p.r_s = 4.0;
            p.r_m = 5.0;
            p.r_l = 8.0;
            p.r_pill = 20.0;
            p.row = 30.0;
            p.ctl = 28.0;
            p.mono_detail = true;
            p.field = if dark { rgba(255, 255, 255, 0.06) } else { rgba(255, 255, 255, 0.55) };
            p.code = if dark { rgba(0, 0, 0, 0.2) } else { rgba(255, 255, 255, 0.4) };
            p.line = if dark { rgba(255, 255, 255, 0.11) } else { rgba(20, 24, 32, 0.12) };
        }
    }
    p
}

impl Palette {
    /// Coloured file-type badge (`badge()` in the prototype).
    pub fn badge_bg(&self, cat: Cat) -> Color32 {
        if let Some(b) = self.badge {
            return b;
        }
        let hue = match cat {
            Cat::Image => 150.0,
            Cat::Video => 340.0,
            Cat::Audio => 295.0,
            Cat::Pdf => 25.0,
            Cat::Office => 235.0,
            Cat::Text => 255.0,
            Cat::Archive => 65.0,
            Cat::Folder | Cat::Other => return oklch(0.5, 0.0, 0.0),
        };
        oklch(0.53, 0.13, hue)
    }
}
