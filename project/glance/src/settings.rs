use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Native,
    Minimal,
    Acrylic,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum FolderView {
    List,
    Grid,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub direction: Direction,
    pub theme: Theme,
    /// Backdrop opacity in percent (20–100). Only the background fades; text stays opaque.
    pub opacity: u8,
    pub folder_view: FolderView,
    pub always_on_top: bool,
    pub max_text_preview_kb: u64,
    pub hidden_extensions: Vec<String>,
    /// Window size in logical pixels. Dragging the resize grip writes it back here.
    pub width: u32,
    pub height: u32,
}

pub const MIN_WIDTH: u32 = 260;
pub const MIN_HEIGHT: u32 = 200;
pub const MAX_SIDE: u32 = 10_000;

impl Settings {
    /// `width` × `height`, clamped to what the window allows.
    pub fn window_size(&self) -> [f32; 2] {
        [
            self.width.clamp(MIN_WIDTH, MAX_SIDE) as f32,
            self.height.clamp(MIN_HEIGHT, MAX_SIDE) as f32,
        ]
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            direction: Direction::Acrylic,
            theme: Theme::System,
            opacity: 72,
            folder_view: FolderView::List,
            always_on_top: true,
            max_text_preview_kb: 64,
            hidden_extensions: vec![".tmp".into(), ".lnk".into()],
            width: 400,
            height: 600,
        }
    }
}

/// %APPDATA%\Glance\settings.json
pub fn path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Glance")
        .join("settings.json")
}

pub struct Store {
    pub settings: Settings,
    pub error: Option<String>,
    mtime: Option<SystemTime>,
    last_check: Instant,
}

impl Store {
    pub fn load() -> Self {
        let mut s = Store {
            settings: Settings::default(),
            error: None,
            mtime: None,
            last_check: Instant::now(),
        };
        if !path().exists() {
            s.save();
        }
        s.reload();
        s
    }

    fn file_mtime() -> Option<SystemTime> {
        fs::metadata(path()).and_then(|m| m.modified()).ok()
    }

    /// Invalid JSON keeps the last good settings and records the error.
    pub fn reload(&mut self) {
        self.mtime = Self::file_mtime();
        match fs::read_to_string(path()) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => {
                    self.settings = s;
                    self.error = None;
                }
                Err(e) => self.error = Some(format!("settings.json: {e}")),
            },
            Err(e) => self.error = Some(format!("settings.json: {e}")),
        }
    }

    pub fn save(&mut self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.settings) {
            let _ = fs::write(&p, text);
        }
        self.mtime = Self::file_mtime();
        self.error = None;
    }

    /// Hot reload: returns true when the file changed on disk.
    pub fn poll(&mut self) -> bool {
        if self.last_check.elapsed() < Duration::from_millis(700) {
            return false;
        }
        self.last_check = Instant::now();
        if Self::file_mtime() != self.mtime {
            self.reload();
            return true;
        }
        false
    }
}
