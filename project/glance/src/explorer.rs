//! Watches File Explorer and reports the selected item (or the open folder when nothing is selected).
//!
//! Polls every 120 ms on its own COM thread: if the foreground window is an Explorer window,
//! it finds that window in IShellWindows, picks the active tab (Windows 11 tabs share one
//! top-level HWND), and reads IShellFolderViewDual::SelectedItems.

use eframe::egui;
use std::{path::PathBuf, sync::mpsc::Sender, thread, time::Duration};
use windows::core::{w, Interface, PCWSTR, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    Folder2, FolderItem, IShellBrowser, IShellFolderViewDual, IShellWindows, IWebBrowser2,
    SID_STopLevelBrowser, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetClassNameW, GetForegroundWindow};

/// Some Win32 calls return `HWND`, others `Result<HWND>`, depending on the windows-rs version.
trait IntoHwnd {
    fn hwnd(self) -> Option<HWND>;
}
impl IntoHwnd for HWND {
    fn hwnd(self) -> Option<HWND> {
        if self.0 as isize == 0 { None } else { Some(self) }
    }
}
impl IntoHwnd for windows::core::Result<HWND> {
    fn hwnd(self) -> Option<HWND> {
        self.ok().and_then(|h| h.hwnd())
    }
}

pub fn spawn(tx: Sender<PathBuf>, ctx: egui::Context) {
    thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut shell: Option<IShellWindows> = None;
        let mut last: Option<PathBuf> = None;
        loop {
            thread::sleep(Duration::from_millis(120));
            let Some(fg) = GetForegroundWindow().hwnd() else { continue };
            if !is_explorer(fg) {
                continue;
            }
            if shell.is_none() {
                shell = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok();
            }
            let Some(sw) = shell.as_ref() else { continue };
            if let Some(p) = selection(sw, fg) {
                if last.as_ref() != Some(&p) {
                    last = Some(p.clone());
                    if tx.send(p).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        }
    });
}

unsafe fn is_explorer(h: HWND) -> bool {
    let mut buf = [0u16; 64];
    let n = GetClassNameW(h, &mut buf);
    n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "CabinetWClass"
}

unsafe fn active_tab(fg: HWND) -> Option<HWND> {
    FindWindowExW(fg, HWND::default(), w!("ShellTabWindowClass"), PCWSTR::null()).hwnd()
}

unsafe fn tab_of(browser: &IWebBrowser2) -> Option<HWND> {
    let sp: IServiceProvider = browser.cast().ok()?;
    let sb: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser).ok()?;
    sb.GetWindow().hwnd()
}

unsafe fn selection(shell: &IShellWindows, fg: HWND) -> Option<PathBuf> {
    let active = active_tab(fg);
    let count = shell.Count().ok()?;
    let mut fallback: Option<IWebBrowser2> = None;
    let mut chosen: Option<IWebBrowser2> = None;
    for i in 0..count {
        let Ok(disp) = shell.Item(&VARIANT::from(i)) else { continue };
        let Ok(browser) = disp.cast::<IWebBrowser2>() else { continue };
        let Ok(h) = browser.HWND() else { continue };
        if h.0 as isize != fg.0 as isize {
            continue;
        }
        match (active, tab_of(&browser)) {
            (Some(a), Some(t)) if a.0 as isize == t.0 as isize => {
                chosen = Some(browser);
                break;
            }
            _ => {
                if fallback.is_none() {
                    fallback = Some(browser);
                }
            }
        }
    }
    let browser = chosen.or(fallback)?;
    let view: IShellFolderViewDual = browser.Document().ok()?.cast().ok()?;
    let items = view.SelectedItems().ok()?;
    let item: FolderItem = if items.Count().ok()? > 0 {
        items.Item(&VARIANT::from(0i32)).ok()?
    } else {
        view.Folder().ok()?.cast::<Folder2>().ok()?.Self_().ok()?
    };
    let p = item.Path().ok()?.to_string();
    // Virtual locations (Home, This PC, Recycle Bin) have no file-system path.
    if p.is_empty() || p.starts_with("::") {
        return None;
    }
    Some(PathBuf::from(p))
}
