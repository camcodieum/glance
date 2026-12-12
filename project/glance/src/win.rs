//! Thin Win32 helpers: backdrop, theme, shell actions, thumbnails, hotkey.

use crate::settings::Direction;
use eframe::egui;
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicIsize, Ordering},
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, SIZE};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWCP_ROUND, DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_SHIFT};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, ShellExecuteW, SIIGBF_BIGGERSIZEOK,
    SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, IsWindowVisible, SetForegroundWindow, ShowWindow, MSG, SW_HIDE, SW_SHOW,
    SW_SHOWNORMAL, WM_HOTKEY,
};

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn set_main_hwnd(h: isize) {
    MAIN_HWND.store(h, Ordering::SeqCst);
}
pub fn main_hwnd() -> Option<HWND> {
    match MAIN_HWND.load(Ordering::SeqCst) {
        0 => None,
        h => Some(HWND(h as *mut c_void)),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn wide_path(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// Windows "app mode" (Settings → Personalization → Colors).
pub fn system_dark() -> bool {
    unsafe {
        let mut v: u32 = 1;
        let mut n = std::mem::size_of::<u32>() as u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut n),
        );
        r.is_ok() && v == 0
    }
}

/// Native → Mica, Acrylic → system acrylic (our tint is painted on top with the
/// user's opacity), Minimal → flat, square-ish.
pub fn apply_backdrop(dir: Direction, dark: bool) {
    let Some(h) = main_hwnd() else { return };
    unsafe {
        let dark_flag: i32 = dark as i32;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_flag as *const _ as *const c_void,
            4,
        );
        // 1 = none, 2 = Mica (main window), 3 = Acrylic (transient window)
        let kind = DWM_SYSTEMBACKDROP_TYPE(match dir {
            Direction::Native => 2,
            Direction::Acrylic => 3,
            Direction::Minimal => 1,
        });
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(h, &margins);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const _ as *const c_void,
            4,
        );
        let corner: DWM_WINDOW_CORNER_PREFERENCE = match dir {
            Direction::Minimal => DWMWCP_DONOTROUND,
            _ => DWMWCP_ROUND,
        };
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            4,
        );
    }
}

pub fn open_path(p: &Path) {
    let f = wide_path(p);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

pub fn reveal_in_explorer(p: &Path) {
    let args = wide(&format!("/select,\"{}\"", p.display()));
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            PCWSTR(args.as_ptr()),
            None,
            SW_SHOWNORMAL,
        );
    }
}

/// Thumbnail from the Windows thumbnail cache (first page of a PDF/Office file,
/// a video frame, album art…). Returns RGBA pixels.
pub fn thumbnail(p: &Path, size: i32) -> Option<(usize, usize, Vec<u8>)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let f = wide_path(p);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(f.as_ptr()), None).ok()?;
        let hbmp = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_BIGGERSIZEOK | SIIGBF_THUMBNAILONLY)
            .ok()?;
        let mut bm = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(hbmp.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut c_void),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let (wd, ht) = (bm.bmWidth as usize, bm.bmHeight as usize);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: wd as i32,
            biHeight: -(ht as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut px = vec![0u8; wd * ht * 4];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            hbmp,
            0,
            ht as u32,
            Some(px.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return None;
        }
        let opaque = px.chunks_exact(4).all(|c| c[3] == 0);
        for c in px.chunks_exact_mut(4) {
            c.swap(0, 2); // BGRA → RGBA
            if opaque {
                c[3] = 255;
            }
        }
        Some((wd, ht, px))
    }
}

/// Returns false when another Glance is already running.
pub fn claim_single_instance() -> bool {
    unsafe {
        match CreateMutexW(None, true, w!("Local\\Glance.SingleInstance")) {
            // The handle is intentionally never closed: it lives as long as the process.
            Ok(_h) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

pub fn is_visible() -> bool {
    main_hwnd().map(|h| unsafe { IsWindowVisible(h).as_bool() }).unwrap_or(true)
}

pub fn set_visible(v: bool, ctx: &egui::Context) {
    if let Some(h) = main_hwnd() {
        unsafe {
            let _ = ShowWindow(h, if v { SW_SHOW } else { SW_HIDE });
            if v {
                let _ = SetForegroundWindow(h);
            }
        }
    }
    ctx.request_repaint();
}

pub fn toggle_visible(ctx: &egui::Context) {
    set_visible(!is_visible(), ctx);
}

/// Alt+Shift+G shows / hides Glance from anywhere.
pub fn spawn_hotkey(ctx: egui::Context) {
    std::thread::spawn(move || unsafe {
        // 'G' = 0x47
        if RegisterHotKey(None, 1, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, 0x47).is_err() {
            return; // another app owns the combo
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                toggle_visible(&ctx);
            }
        }
    });
}
