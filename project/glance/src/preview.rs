use crate::settings::Settings;
use chrono::{DateTime, Local};
use std::{
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cat {
    Folder,
    Image,
    Video,
    Audio,
    Pdf,
    Office,
    Text,
    Archive,
    Other,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub cat: Cat,
    pub ext: String,
    /// Child count for folders (`None` when not counted).
    pub items: Option<usize>,
}

pub enum Kind {
    Folder { entries: Vec<Entry>, files: usize, folders: usize },
    Image,
    /// PDF / Office / video / audio / non-native images: shown through the
    /// Windows thumbnail cache (same images Explorer shows) when one exists.
    Media,
    Text { lines: Vec<String>, truncated: bool, limit_kb: u64 },
    Archive { entries: Vec<Entry>, count: usize, total: u64 },
    Details,
}

pub struct Preview {
    pub path: PathBuf,
    pub name: String,
    pub ext: String,
    pub cat: Cat,
    pub kind: Kind,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub dims: Option<(u32, u32)>,
    pub error: Option<String>,
}

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "ico"];
const TEXT_EXT: &[&str] = &[
    "txt", "md", "rs", "toml", "json", "yaml", "yml", "xml", "html", "htm", "css", "js", "ts",
    "tsx", "jsx", "py", "c", "h", "cpp", "hpp", "cs", "java", "go", "rb", "php", "sh", "ps1",
    "bat", "cmd", "ini", "cfg", "conf", "log", "csv", "sql", "swift", "kt", "lua", "gitignore",
];

pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn cat_of(ext: &str) -> Cat {
    match ext {
        e if IMAGE_EXT.contains(&e) => Cat::Image,
        "heic" | "tif" | "tiff" | "svg" | "raw" | "psd" => Cat::Image,
        "mp4" | "mov" | "mkv" | "avi" | "wmv" | "webm" => Cat::Video,
        "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "wma" => Cat::Audio,
        "pdf" => Cat::Pdf,
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "rtf" => Cat::Office,
        "zip" | "7z" | "rar" | "tar" | "gz" => Cat::Archive,
        e if TEXT_EXT.contains(&e) => Cat::Text,
        _ => Cat::Other,
    }
}

pub fn type_label(cat: Cat, ext: &str) -> String {
    let e = ext.to_uppercase();
    match cat {
        Cat::Folder => "Folder".into(),
        Cat::Image => format!("{e} image"),
        Cat::Video => format!("{e} video"),
        Cat::Audio => format!("{e} audio"),
        Cat::Pdf => "PDF document".into(),
        Cat::Office => format!("{e} document"),
        Cat::Archive => format!("{e} archive"),
        Cat::Text => format!("{e} text"),
        Cat::Other if e.is_empty() => "File".into(),
        Cat::Other => format!("{e} file"),
    }
}

pub fn fmt_size(b: u64) -> String {
    if b < 1024 {
        return format!("{b} bytes");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut v = b as f64 / 1024.0;
    let mut i = 0;
    while v >= 1024.0 && i < 3 {
        v /= 1024.0;
        i += 1;
    }
    if v < 10.0 { format!("{v:.1} {}", units[i]) } else { format!("{v:.0} {}", units[i]) }
}

pub fn fmt_time(t: SystemTime) -> String {
    let d: DateTime<Local> = t.into();
    d.format("%b %-d, %Y  %H:%M").to_string()
}

fn hidden_or_system(md: &fs::Metadata) -> bool {
    md.file_attributes() & (0x2 | 0x4) != 0
}

pub fn load(path: &Path, s: &Settings) -> Preview {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let meta = fs::metadata(path);
    let (size, modified, is_dir) = match &meta {
        Ok(m) => (m.len(), m.modified().ok(), m.is_dir()),
        Err(_) => (0, None, false),
    };
    let ext = if is_dir { String::new() } else { ext_of(path) };
    let mut p = Preview {
        path: path.to_path_buf(),
        name,
        cat: if is_dir { Cat::Folder } else { cat_of(&ext) },
        ext,
        kind: Kind::Details,
        size,
        modified,
        dims: None,
        error: meta.as_ref().err().map(|e| e.to_string()),
    };
    if p.error.is_some() {
        return p;
    }
    if is_dir {
        match list_dir(path, s) {
            Ok(k) => p.kind = k,
            Err(e) => p.error = Some(e.to_string()),
        }
        return p;
    }
    p.kind = match p.cat {
        Cat::Image if IMAGE_EXT.contains(&p.ext.as_str()) => {
            p.dims = image::image_dimensions(path).ok();
            Kind::Image
        }
        Cat::Image | Cat::Video | Cat::Audio | Cat::Pdf | Cat::Office => Kind::Media,
        Cat::Text => read_text(path, s.max_text_preview_kb).unwrap_or(Kind::Details),
        Cat::Archive if p.ext == "zip" => read_zip(path).unwrap_or(Kind::Details),
        Cat::Other if size < 512 * 1024 => read_text(path, s.max_text_preview_kb).unwrap_or(Kind::Details),
        _ => Kind::Details,
    };
    p
}

fn list_dir(path: &Path, s: &Settings) -> std::io::Result<Kind> {
    let hidden: Vec<String> = s
        .hidden_extensions
        .iter()
        .map(|e| e.trim_start_matches('.').to_lowercase())
        .collect();
    let mut entries = Vec::new();
    let mut counted = 0usize;
    for e in fs::read_dir(path)?.flatten().take(5000) {
        let Ok(md) = e.metadata() else { continue };
        if hidden_or_system(&md) {
            continue;
        }
        let p = e.path();
        let is_dir = md.is_dir();
        let ext = if is_dir { String::new() } else { ext_of(&p) };
        if !is_dir && hidden.contains(&ext) {
            continue;
        }
        // Counting children is cheap locally; cap it so huge trees stay fast.
        let items = if is_dir && counted < 300 {
            counted += 1;
            fs::read_dir(&p).ok().map(|r| r.take(10_000).count())
        } else {
            None
        };
        entries.push(Entry {
            items,
            name: e.file_name().to_string_lossy().into_owned(),
            size: md.len(),
            cat: if is_dir { Cat::Folder } else { cat_of(&ext) },
            ext,
            path: p,
            is_dir,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let folders = entries.iter().filter(|e| e.is_dir).count();
    let files = entries.len() - folders;
    Ok(Kind::Folder { entries, files, folders })
}

fn read_text(path: &Path, max_kb: u64) -> Option<Kind> {
    let limit = max_kb.max(1) * 1024;
    let mut buf = Vec::new();
    fs::File::open(path).ok()?.take(limit).read_to_end(&mut buf).ok()?;
    if buf.contains(&0) {
        return None; // binary
    }
    let truncated = fs::metadata(path).map(|m| m.len() > limit).unwrap_or(false);
    let text = String::from_utf8_lossy(&buf);
    let lines = text.lines().take(500).map(|l| l.replace('\t', "    ")).collect();
    Some(Kind::Text { lines, truncated, limit_kb: max_kb })
}

fn read_zip(path: &Path) -> Option<Kind> {
    let mut z = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let count = z.len();
    let mut total = 0u64;
    let mut entries = Vec::new();
    for i in 0..count {
        let Ok(e) = z.by_index_raw(i) else { continue };
        total += e.size();
        if entries.len() < 500 {
            let name = e.name().to_string();
            let is_dir = name.ends_with('/');
            let ext = if is_dir { String::new() } else { ext_of(Path::new(&name)) };
            entries.push(Entry {
                items: None,
                cat: if is_dir { Cat::Folder } else { cat_of(&ext) },
                ext,
                size: e.size(),
                is_dir,
                path: PathBuf::new(),
                name,
            });
        }
    }
    Some(Kind::Archive { entries, count, total })
}

pub fn meta_rows(p: &Preview) -> Vec<(&'static str, String)> {
    let mut rows = vec![("Type", type_label(p.cat, &p.ext)), ("Size", fmt_size(p.size))];
    if let Some(m) = p.modified {
        rows.push(("Modified", fmt_time(m)));
    }
    if let Some((w, h)) = p.dims {
        rows.push(("Dimensions", format!("{w} × {h}")));
    }
    if let Some(parent) = p.path.parent() {
        rows.push(("Location", parent.display().to_string()));
    }
    rows
}
