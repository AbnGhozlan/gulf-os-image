//! Filesystem operations, FreeDesktop Trash spec, Smart Extract, storage probing,
//! and background worker helper (zero `tokio` runtime).

use gtk4::glib;
use std::collections::{HashSet, VecDeque};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Runs blocking work on a lightweight `std::thread` and invokes `on_done` on the GTK main thread.
pub fn spawn_bg<T, F, C>(work: F, on_done: C)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    C: FnOnce(T) + 'static,
{
    let (tx, rx) = mpsc::channel::<T>();
    thread::spawn(move || {
        let _ = tx.send(work());
    });

    let mut callback = Some(on_done);
    glib::timeout_add_local(Duration::from_millis(30), move || match rx.try_recv() {
        Ok(value) => {
            if let Some(cb) = callback.take() {
                cb(value);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

// ── Formatting & Naming ──────────────────────────────────────────────────────

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

pub fn format_modified(time: Option<SystemTime>) -> String {
    let Some(t) = time else {
        return "—".to_string();
    };
    let Ok(dur) = t.duration_since(UNIX_EPOCH) else {
        return "—".to_string();
    };
    let secs = dur.as_secs() as i64;
    glib::DateTime::from_unix_local(secs)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "—".to_string())
}

const COMPOUND_EXTS: &[&str] = &[".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"];

pub fn split_stem_ext(file_name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (file_name, "");
    }
    let lower = file_name.to_ascii_lowercase();
    for ext in COMPOUND_EXTS {
        if lower.ends_with(ext) && file_name.len() > ext.len() {
            let cut = file_name.len() - ext.len();
            if let (Some(stem), Some(suffix)) = (file_name.get(..cut), file_name.get(cut..)) {
                return (stem, suffix);
            }
        }
    }
    match file_name.rfind('.') {
        Some(idx) if idx > 0 => match (file_name.get(..idx), file_name.get(idx..)) {
            (Some(stem), Some(suffix)) => (stem, suffix),
            _ => (file_name, ""),
        },
        _ => (file_name, ""),
    }
}

/// Returns a collision-free path inside `dest_dir` using `name (copy).ext`,
/// `name (copy 2).ext`, etc.
pub fn collision_safe_path(dest_dir: &Path, file_name: &str, is_dir: bool) -> PathBuf {
    let first = dest_dir.join(file_name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_stem_ext(file_name, is_dir);
    let copy_one = dest_dir.join(format!("{} (copy){}", stem, ext));
    if !copy_one.exists() {
        return copy_one;
    }
    let mut n = 2usize;
    loop {
        let candidate = dest_dir.join(format!("{} (copy {}){}", stem, n, ext));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Parses CLI `[PATH]` arguments including `file://` URIs and `~` expansion.
pub fn parse_cli_target(arg: &str) -> PathBuf {
    let trimmed = arg.trim();
    if let Some(stripped) = trimmed.strip_prefix("file://") {
        return PathBuf::from(decode_trash_path(stripped));
    }
    if trimmed == "~" {
        return crate::tags::home_dir();
    }
    if let Some(sub) = trimmed.strip_prefix("~/") {
        return crate::tags::home_dir().join(sub);
    }
    PathBuf::from(trimmed)
}

// ── Recursive Copy, Safe Cross-FS Move, Rename, New Folder ───────────────────

pub fn copy_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(src)
        .map_err(|e| format!("Could not read '{}': {}", src.display(), e))?;

    if meta.is_dir() {
        if let (Ok(c_src), Ok(c_dst)) = (src.canonicalize(), dst.parent().map(|p| p.canonicalize()).transpose()) {
            if let Some(parent_canon) = c_dst {
                if parent_canon.starts_with(&c_src) {
                    return Err("Cannot copy a folder into itself.".to_string());
                }
            }
        }
        fs::create_dir_all(dst)
            .map_err(|e| format!("Could not create folder '{}': {}", dst.display(), e))?;
        let entries = fs::read_dir(src)
            .map_err(|e| format!("Could not read folder '{}': {}", src.display(), e))?;
        for entry in entries.flatten() {
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            copy_recursive(&child_src, &child_dst)?;
        }
        Ok(())
    } else if meta.file_type().is_symlink() {
        let target = fs::read_link(src)
            .map_err(|e| format!("Could not read link '{}': {}", src.display(), e))?;
        std::os::unix::fs::symlink(&target, dst)
            .map_err(|e| format!("Could not create link '{}': {}", dst.display(), e))
    } else {
        fs::copy(src, dst)
            .map(|_| ())
            .map_err(|e| format!("Could not copy '{}': {}", src.display(), e))
    }
}

pub fn remove_path_permanent(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Could not inspect '{}': {}", path.display(), e))?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path)
            .map_err(|e| format!("Could not remove folder '{}': {}", path.display(), e))
    } else {
        fs::remove_file(path)
            .map_err(|e| format!("Could not remove '{}': {}", path.display(), e))
    }
}

pub fn move_path(src: &Path, dst: &Path) -> Result<(), String> {
    if src == dst {
        return Ok(());
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // Cross-filesystem fallback: recursive copy followed by safe removal.
    copy_recursive(src, dst)?;
    remove_path_permanent(src)
}

pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains('/') {
        return Err("Please enter a valid file name.".to_string());
    }
    let Some(parent) = path.parent() else {
        return Err("Cannot rename this item.".to_string());
    };
    let target = parent.join(trimmed);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        return Err(format!("'{}' already exists.", trimmed));
    }
    fs::rename(path, &target).map_err(|e| format!("Could not rename: {}", e))?;
    Ok(target)
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains('/') {
        return Err("Please enter a valid folder name.".to_string());
    }
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not prepare parent folder: {}", e))?;
    let target = parent.join(trimmed);
    if target.exists() {
        return Err(format!("'{}' already exists.", trimmed));
    }
    fs::create_dir(&target).map_err(|e| format!("Could not create folder: {}", e))?;
    Ok(target)
}

// ── Standard XDG Directories & Properties Helpers ───────────────────────────

pub const STANDARD_USER_DIRS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Music",
    "Videos",
];

pub fn ensure_dir_exists(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path)
        .map_err(|e| format!("Could not create folder '{}': {}", path.display(), e))
}

pub fn ensure_trash_dirs_in(root: &Path) -> Result<(), String> {
    fs::create_dir_all(root.join("files"))
        .map_err(|e| format!("Could not create Trash files folder: {}", e))?;
    fs::create_dir_all(root.join("info"))
        .map_err(|e| format!("Could not create Trash info folder: {}", e))
}

pub fn ensure_standard_user_dirs_in(home: &Path, trash_dir: &Path) {
    for name in STANDARD_USER_DIRS {
        let _ = ensure_dir_exists(&home.join(name));
    }
    let _ = ensure_trash_dirs_in(trash_dir);
}

pub fn ensure_standard_user_dirs() {
    ensure_standard_user_dirs_in(&crate::tags::home_dir(), &trash_root());
}

pub fn compute_dir_size_and_count(path: &Path) -> (u64, usize) {
    let mut total_bytes = 0u64;
    let mut item_count = 0usize;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            item_count += 1;
            if meta.is_dir() && !meta.file_type().is_symlink() {
                stack.push(p);
            } else {
                total_bytes = total_bytes.saturating_add(meta.len());
            }
        }
    }
    (total_bytes, item_count)
}

pub fn format_permissions(mode: u32) -> String {
    let bits = [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ];
    let mut text = String::with_capacity(9);
    for (mask, ch) in bits {
        text.push(if mode & mask != 0 { ch } else { '-' });
    }
    format!("{} ({:04o})", text, mode & 0o7777)
}

// ── FreeDesktop Trash Specification ──────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashInfo {
    pub original_path: PathBuf,
    pub deletion_date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashItem {
    pub trash_name: String,
    pub trashed_path: PathBuf,
    pub info_path: PathBuf,
    pub original_path: PathBuf,
    pub deletion_date: String,
}

pub fn trash_root() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("Trash");
        }
    }
    crate::tags::home_dir().join(".local/share/Trash")
}

/// Percent-encodes a filesystem path per FreeDesktop Trash spec (preserving `/` and unreserved ASCII).
pub fn encode_trash_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

/// Decodes a percent-encoded FreeDesktop Trash path back into UTF-8.
pub fn decode_trash_path(encoded: &str) -> String {
    let bytes = encoded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn format_trashinfo(original_path: &Path, deletion_date: &str) -> String {
    let encoded = encode_trash_path(&original_path.to_string_lossy());
    format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded, deletion_date
    )
}

pub fn parse_trashinfo(content: &str) -> Option<TrashInfo> {
    let mut in_section = false;
    let mut orig: Option<String> = None;
    let mut deleted: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line == "[Trash Info]";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(val) = line.strip_prefix("Path=") {
            orig = Some(decode_trash_path(val));
        } else if let Some(val) = line.strip_prefix("DeletionDate=") {
            deleted = Some(val.to_string());
        }
    }

    Some(TrashInfo {
        original_path: PathBuf::from(orig?),
        deletion_date: deleted.unwrap_or_default(),
    })
}

fn current_iso_timestamp() -> String {
    glib::DateTime::now_local()
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%dT%H:%M:%S").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "1970-01-01T00:00:00".to_string())
}

fn unique_trash_name(files_dir: &Path, info_dir: &Path, file_name: &str, is_dir: bool) -> String {
    let first_f = files_dir.join(file_name);
    let first_i = info_dir.join(format!("{}.trashinfo", file_name));
    if !first_f.exists() && !first_i.exists() {
        return file_name.to_string();
    }
    let (stem, ext) = split_stem_ext(file_name, is_dir);
    let mut n = 2usize;
    loop {
        let candidate = format!("{} ({}){}", stem, n, ext);
        if !files_dir.join(&candidate).exists()
            && !info_dir.join(format!("{}.trashinfo", candidate)).exists()
        {
            return candidate;
        }
        n += 1;
    }
}

pub fn move_to_trash_in(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    fs::create_dir_all(&files_dir).map_err(|_| "Could not open Trash folder.".to_string())?;
    fs::create_dir_all(&info_dir).map_err(|_| "Could not open Trash info folder.".to_string())?;

    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|c| c.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid item name.".to_string())?;

    let trash_name = unique_trash_name(&files_dir, &info_dir, name, abs.is_dir());
    let trashed_path = files_dir.join(&trash_name);
    let info_path = info_dir.join(format!("{}.trashinfo", trash_name));

    let info_content = format_trashinfo(&abs, &current_iso_timestamp());
    fs::write(&info_path, info_content)
        .map_err(|e| format!("Could not record trash metadata: {}", e))?;

    if let Err(err) = move_path(&abs, &trashed_path) {
        let _ = fs::remove_file(&info_path);
        return Err(err);
    }
    Ok(trashed_path)
}

pub fn move_to_trash(path: &Path) -> Result<PathBuf, String> {
    move_to_trash_in(&trash_root(), path)
}

pub fn list_trash_in(root: &Path) -> Vec<TrashItem> {
    let files_dir = root.join("files");
    let info_dir = root.join("info");
    let Ok(entries) = fs::read_dir(&files_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let trashed_path = entry.path();
        let trash_name = entry.file_name().to_string_lossy().to_string();
        let info_path = info_dir.join(format!("{}.trashinfo", trash_name));
        let (original_path, deletion_date) = fs::read_to_string(&info_path)
            .ok()
            .and_then(|raw| parse_trashinfo(&raw))
            .map(|info| (info.original_path, info.deletion_date))
            .unwrap_or_else(|| (PathBuf::from(&trash_name), String::new()));

        items.push(TrashItem {
            trash_name,
            trashed_path,
            info_path,
            original_path,
            deletion_date,
        });
    }
    items.sort_by(|a, b| b.deletion_date.cmp(&a.deletion_date).then_with(|| a.trash_name.cmp(&b.trash_name)));
    items
}

pub fn list_trash() -> Vec<TrashItem> {
    list_trash_in(&trash_root())
}

pub fn restore_from_trash_in(root: &Path, trash_name: &str) -> Result<PathBuf, String> {
    let trashed = root.join("files").join(trash_name);
    let info_path = root.join("info").join(format!("{}.trashinfo", trash_name));
    if !trashed.exists() {
        return Err("Item is no longer in Trash.".to_string());
    }
    let raw = fs::read_to_string(&info_path)
        .map_err(|_| "Missing original location info for trashed item.".to_string())?;
    let info = parse_trashinfo(&raw)
        .ok_or_else(|| "Could not read original location info.".to_string())?;
    let dest_dir = info
        .original_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(crate::tags::home_dir);
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Could not restore destination folder: {}", e))?;
    let file_name = info
        .original_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(trash_name);
    let target = collision_safe_path(&dest_dir, file_name, trashed.is_dir());
    move_path(&trashed, &target)?;
    let _ = fs::remove_file(&info_path);
    Ok(target)
}

pub fn restore_from_trash(trash_name: &str) -> Result<PathBuf, String> {
    restore_from_trash_in(&trash_root(), trash_name)
}

pub fn delete_from_trash_in(root: &Path, trash_name: &str) -> Result<(), String> {
    let trashed = root.join("files").join(trash_name);
    let info_path = root.join("info").join(format!("{}.trashinfo", trash_name));
    if trashed.exists() {
        remove_path_permanent(&trashed)?;
    }
    let _ = fs::remove_file(&info_path);
    Ok(())
}

pub fn delete_from_trash(trash_name: &str) -> Result<(), String> {
    delete_from_trash_in(&trash_root(), trash_name)
}

pub fn empty_trash_in(root: &Path) -> Result<usize, String> {
    let items = list_trash_in(root);
    let mut removed = 0usize;
    for item in items {
        delete_from_trash_in(root, &item.trash_name)?;
        removed += 1;
    }
    Ok(removed)
}

pub fn empty_trash() -> Result<usize, String> {
    empty_trash_in(&trash_root())
}

// ── Detached Openers ─────────────────────────────────────────────────────────

pub fn open_detached(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|_| "Could not open file with default app.".to_string())
}

pub fn open_in_terminal(dir: &Path) -> Result<(), String> {
    Command::new("foot")
        .arg("--working-directory")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|_| "Could not launch terminal.".to_string())
}

// ── Smart Extract & Archive Creation ─────────────────────────────────────────

pub fn is_archive(path: &Path) -> bool {
    let lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".tar")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar.bz2")
        || lower.ends_with(".tar.zst")
}

pub fn archive_stem(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("extracted");
    let lower = name.to_ascii_lowercase();
    for ext in [
        ".tar.gz",
        ".tar.xz",
        ".tar.bz2",
        ".tar.zst",
        ".tgz",
        ".tar",
        ".zip",
    ] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            if let Some(stem) = name.get(..name.len() - ext.len()) {
                return stem.to_string();
            }
        }
    }
    name.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractStrategy {
    DirectAlongside,
    IntoSubfolder,
}

/// Inspects archive entry paths: 1 single root item extracts directly alongside;
/// 0 or multiple distinct root items extract into a fresh folder named after the archive.
pub fn detect_extract_strategy(entries: &[String]) -> ExtractStrategy {
    let mut roots = HashSet::new();
    for raw in entries {
        let trimmed = raw.trim().trim_start_matches("./");
        if trimmed.is_empty() || trimmed == "." {
            continue;
        }
        if let Some(Component::Normal(first)) = Path::new(trimmed).components().next() {
            roots.insert(first.to_string_lossy().to_string());
            if roots.len() > 1 {
                return ExtractStrategy::IntoSubfolder;
            }
        }
    }
    if roots.len() == 1 {
        ExtractStrategy::DirectAlongside
    } else {
        ExtractStrategy::IntoSubfolder
    }
}

pub fn list_archive_entries(path: &Path) -> Result<Vec<String>, String> {
    let lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let output = if lower.ends_with(".zip") {
        Command::new("unzip")
            .args(["-Z1"])
            .arg(path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "Archive tool 'unzip' is not installed.".to_string())?
    } else {
        Command::new("tar")
            .args(["-tf"])
            .arg(path)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "Archive tool 'tar' is not installed.".to_string())?
    };

    if !output.status.success() {
        return Err("Could not inspect archive contents.".to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect())
}

pub fn smart_extract(archive_path: &Path) -> Result<PathBuf, String> {
    let parent = archive_path
        .parent()
        .ok_or_else(|| "Invalid archive location.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not prepare extraction parent folder: {}", e))?;
    let entries = list_archive_entries(archive_path)?;
    let strategy = detect_extract_strategy(&entries);

    let dest = match strategy {
        ExtractStrategy::DirectAlongside => parent.to_path_buf(),
        ExtractStrategy::IntoSubfolder => {
            let folder_name = archive_stem(archive_path);
            let target = collision_safe_path(parent, &folder_name, true);
            fs::create_dir_all(&target)
                .map_err(|e| format!("Could not create extraction folder: {}", e))?;
            target
        }
    };

    let lower = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let status = if lower.ends_with(".zip") {
        Command::new("unzip")
            .args(["-o"])
            .arg(archive_path)
            .arg("-d")
            .arg(&dest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "Archive tool 'unzip' is not installed.".to_string())?
    } else {
        Command::new("tar")
            .args(["-xf"])
            .arg(archive_path)
            .arg("-C")
            .arg(&dest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "Archive tool 'tar' is not installed.".to_string())?
    };

    if !status.success() {
        return Err("Archive extraction failed.".to_string());
    }
    Ok(dest)
}

pub fn create_archive(
    sources: &[PathBuf],
    dest_dir: &Path,
    base_name: &str,
    use_zip: bool,
) -> Result<PathBuf, String> {
    let valid: Vec<&PathBuf> = sources.iter().filter(|p| p.exists()).collect();
    if valid.is_empty() {
        return Err("No existing items to archive.".to_string());
    }
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Could not prepare archive folder: {}", e))?;
    let ext = if use_zip { ".zip" } else { ".tar.gz" };
    let out_path = collision_safe_path(dest_dir, &format!("{}{}", base_name, ext), false);

    if use_zip {
        // Stage symlinks/copies? Better: group into a clean temporary folder so multi-dir items
        // get tidy relative paths without leading slashes.
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let stage = std::env::temp_dir().join(format!("gulf-files-zip-{}", nonce));
        fs::create_dir_all(&stage).map_err(|_| "Could not stage archive.".to_string())?;
        for src in &valid {
            if let Some(name) = src.file_name().and_then(|n| n.to_str()) {
                let dst = collision_safe_path(&stage, name, src.is_dir());
                let _ = copy_recursive(src, &dst);
            }
        }
        let status = Command::new("zip")
            .arg("-rq")
            .arg(&out_path)
            .arg(".")
            .current_dir(&stage)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = fs::remove_dir_all(&stage);
        let status = status.map_err(|_| "Archive tool 'zip' is not installed.".to_string())?;
        if !status.success() {
            return Err("Could not create .zip archive.".to_string());
        }
    } else {
        let mut cmd = Command::new("tar");
        cmd.arg("-czf").arg(&out_path);
        for src in &valid {
            if let (Some(parent), Some(name)) = (src.parent(), src.file_name()) {
                cmd.arg("-C").arg(parent).arg(name);
            }
        }
        let status = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "Archive tool 'tar' is not installed.".to_string())?;
        if !status.success() {
            return Err("Could not create .tar.gz archive.".to_string());
        }
    }
    Ok(out_path)
}

// ── New Document Templates ──────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentTemplate {
    BlankText,
    Markdown,
    ShellScript,
}

impl DocumentTemplate {
    pub const fn default_name(self) -> &'static str {
        match self {
            DocumentTemplate::BlankText => "New Document.txt",
            DocumentTemplate::Markdown => "New Note.md",
            DocumentTemplate::ShellScript => "script.sh",
        }
    }

    pub const fn initial_content(self) -> &'static str {
        match self {
            DocumentTemplate::BlankText => "",
            DocumentTemplate::Markdown => "# New Note\n\n",
            DocumentTemplate::ShellScript => "#!/usr/bin/env bash\nset -euo pipefail\n\n",
        }
    }

    pub const fn is_executable(self) -> bool {
        matches!(self, DocumentTemplate::ShellScript)
    }
}

/// Returns a collision-free path for a newly created document (`name.ext`, `name 2.ext`, ...).
pub fn collision_safe_new_file_path(dest_dir: &Path, default_name: &str) -> PathBuf {
    let first = dest_dir.join(default_name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = split_stem_ext(default_name, false);
    let mut n = 2usize;
    loop {
        let candidate = dest_dir.join(format!("{} {}{}", stem, n, ext));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

pub fn create_document_from_template(
    dest_dir: &Path,
    template: DocumentTemplate,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Could not prepare destination folder: {}", e))?;
    let target = collision_safe_new_file_path(dest_dir, template.default_name());
    fs::write(&target, template.initial_content())
        .map_err(|e| format!("Could not create document: {}", e))?;
    if template.is_executable() {
        let mut perms = fs::metadata(&target)
            .map_err(|e| format!("Could not read script permissions: {}", e))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&target, perms)
            .map_err(|e| format!("Could not mark script executable: {}", e))?;
    }
    Ok(target)
}

// ── Deep Recursive Search ────────────────────────────────────────────────────

pub const MAX_RECURSIVE_MATCHES: usize = 500;

#[derive(Debug, Clone)]
pub struct RecursiveMatch {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub rel_parent: String,
}

pub fn is_skipped_recursive_dir(name: &str) -> bool {
    name == ".git" || name == "target"
}

/// Searches `root` recursively via iterative BFS, skipping `.git`, `target`, and symlinks.
pub fn search_directory_recursive(
    root: &Path,
    query: &str,
    show_hidden: bool,
    max_matches: usize,
    cancel_gen: &AtomicU64,
    expected_gen: u64,
) -> Vec<RecursiveMatch> {
    let query_lc = query.trim().to_ascii_lowercase();
    if query_lc.is_empty() || max_matches == 0 {
        return Vec::new();
    }

    let mut results = Vec::new();
    let mut queue = VecDeque::new();
    queue.push_back(root.to_path_buf());

    while let Some(dir) = queue.pop_front() {
        if cancel_gen.load(Ordering::Acquire) != expected_gen {
            return Vec::new();
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if cancel_gen.load(Ordering::Acquire) != expected_gen {
                return Vec::new();
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let meta = fs::symlink_metadata(&path).ok();
            let is_symlink = meta
                .as_ref()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);

            if is_dir && !is_symlink && !is_skipped_recursive_dir(&name) {
                queue.push_back(path.clone());
            }

            if name.to_ascii_lowercase().contains(&query_lc) {
                let rel_parent = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .map(|rel| {
                        let s = rel.to_string_lossy();
                        if s.is_empty() {
                            ".".to_string()
                        } else {
                            s.to_string()
                        }
                    })
                    .unwrap_or_else(|| ".".to_string());
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = meta.as_ref().and_then(|m| m.modified().ok());
                results.push(RecursiveMatch {
                    path,
                    name,
                    is_dir,
                    size,
                    modified,
                    rel_parent,
                });
                if results.len() >= max_matches {
                    return results;
                }
            }
        }
    }

    results
}

// ── Drag-and-Drop Path Codec ─────────────────────────────────────────────────

const DND_PREFIX: &str = "gulf-files-paths\n";

pub fn encode_drag_paths(paths: &[PathBuf]) -> String {
    let strings: Vec<String> = paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    let json = serde_json::to_string(&strings).unwrap_or_else(|_| "[]".to_string());
    format!("{}{}", DND_PREFIX, json)
}

pub fn decode_drag_paths(raw: &str) -> Vec<PathBuf> {
    if let Some(payload) = raw.strip_prefix(DND_PREFIX) {
        if let Ok(items) = serde_json::from_str::<Vec<String>>(payload.trim()) {
            return items
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect();
        }
        return Vec::new();
    }
    raw.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("file://"))
        .map(parse_cli_target)
        .collect()
}

// ── Storage Usage, Mounted Drives & Safe Eject ───────────────────────────────

pub fn parse_df_output(output: &str) -> Option<(u64, u64)> {
    let line = output.lines().nth(1)?;
    let mut parts = line.split_whitespace();
    let total = parts.next()?.parse::<u64>().ok()?;
    let avail = parts.next()?.parse::<u64>().ok()?;
    Some((total, avail))
}

pub fn query_disk_usage(path: &Path) -> Option<(u64, u64)> {
    let output = Command::new("df")
        .args(["-B1", "--output=size,avail"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_df_output(&text)
}

pub fn list_mounted_drives() -> Vec<(String, PathBuf)> {
    let mut drives = Vec::new();
    let user = env::var("USER").unwrap_or_default();
    let mut roots = Vec::new();
    if !user.is_empty() {
        roots.push(PathBuf::from("/run/media").join(&user));
        roots.push(PathBuf::from("/media").join(&user));
    }
    roots.push(PathBuf::from("/media"));

    let mut seen = HashSet::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == user || name.starts_with('.') {
                continue;
            }
            if seen.insert(path.clone()) {
                drives.push((name, path));
            }
        }
    }
    drives.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    drives
}

pub fn unescape_proc_mount_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            if let Some(code) = raw.get(i + 1..i + 4) {
                match code {
                    "040" => {
                        out.push(' ');
                        i += 4;
                        continue;
                    }
                    "011" => {
                        out.push('\t');
                        i += 4;
                        continue;
                    }
                    "012" => {
                        out.push('\n');
                        i += 4;
                        continue;
                    }
                    "134" => {
                        out.push('\\');
                        i += 4;
                        continue;
                    }
                    _ => {}
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn normalize_mount_key(path: &Path) -> String {
    let s = path.to_string_lossy();
    if s.len() > 1 {
        s.trim_end_matches('/').to_string()
    } else {
        s.to_string()
    }
}

pub fn parse_proc_mounts_device(proc_mounts: &str, mount_path: &Path) -> Option<String> {
    let target = normalize_mount_key(mount_path);
    for line in proc_mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(dev) = parts.next() else {
            continue;
        };
        let Some(mp_raw) = parts.next() else {
            continue;
        };
        if !dev.starts_with('/') {
            continue;
        }
        let unescaped = unescape_proc_mount_path(mp_raw);
        let candidate = normalize_mount_key(Path::new(&unescaped));
        if candidate == target {
            return Some(dev.to_string());
        }
    }
    None
}

pub fn find_block_device_for_mount(mount_path: &Path) -> Option<String> {
    let content = fs::read_to_string("/proc/mounts").ok()?;
    parse_proc_mounts_device(&content, mount_path)
}

pub fn safe_eject_mount(mount_path: &Path) -> Result<String, String> {
    let name = mount_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("drive")
        .to_string();

    if let Some(dev) = find_block_device_for_mount(mount_path) {
        let unmount_out = Command::new("udisksctl")
            .args(["unmount", "-b", &dev])
            .stdin(Stdio::null())
            .output();
        let unmounted = match unmount_out {
            Ok(out) if out.status.success() => true,
            _ => Command::new("umount")
                .arg(mount_path)
                .stdin(Stdio::null())
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false),
        };
        if !unmounted {
            return Err(format!("Could not eject '{}': drive may be in use.", name));
        }

        let powered_off = Command::new("udisksctl")
            .args(["power-off", "-b", &dev])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if powered_off {
            Ok(format!("Safely ejected {}", name))
        } else {
            Ok(format!("Unmounted {}", name))
        }
    } else {
        let unmounted = Command::new("umount")
            .arg(mount_path)
            .stdin(Stdio::null())
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if unmounted {
            Ok(format!("Unmounted {}", name))
        } else {
            Err(format!("Could not find active mount for '{}'.", name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-files-fs-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn formats_human_readable_sizes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024 + 512 * 1024 * 1024), "2.5 GB");
    }

    #[test]
    fn generates_collision_safe_copy_names() {
        let dir = temp_dir("collision");
        assert_eq!(
            collision_safe_path(&dir, "report.pdf", false),
            dir.join("report.pdf")
        );
        fs::write(dir.join("report.pdf"), b"1").expect("seed file");
        assert_eq!(
            collision_safe_path(&dir, "report.pdf", false),
            dir.join("report (copy).pdf")
        );
        fs::write(dir.join("report (copy).pdf"), b"2").expect("seed copy 1");
        assert_eq!(
            collision_safe_path(&dir, "report.pdf", false),
            dir.join("report (copy 2).pdf")
        );

        fs::write(dir.join("backup.tar.gz"), b"3").expect("seed archive");
        assert_eq!(
            collision_safe_path(&dir, "backup.tar.gz", false),
            dir.join("backup (copy).tar.gz")
        );

        fs::create_dir_all(dir.join("docs.v1")).expect("seed folder");
        assert_eq!(
            collision_safe_path(&dir, "docs.v1", true),
            dir.join("docs.v1 (copy)")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn trashinfo_encoding_decoding_and_lifecycle() {
        let orig = PathBuf::from("/home/user/My Docs/تقرير 100%.pdf");
        let formatted = format_trashinfo(&orig, "2027-01-02T17:30:00");
        assert!(formatted.starts_with("[Trash Info]\nPath=/home/user/My%20Docs/"));
        assert!(formatted.contains("100%25.pdf"));
        let parsed = parse_trashinfo(&formatted).expect("parse trashinfo");
        assert_eq!(parsed.original_path, orig);
        assert_eq!(parsed.deletion_date, "2027-01-02T17:30:00");

        let root = temp_dir("trash-root");
        let work = temp_dir("trash-work");
        let file = work.join("hello world.txt");
        fs::write(&file, b"hello").expect("write test file");

        move_to_trash_in(&root, &file).expect("move to trash");
        assert!(!file.exists());

        let listed = list_trash_in(&root);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].original_path, file);

        let restored = restore_from_trash_in(&root, &listed[0].trash_name).expect("restore");
        assert_eq!(restored, file);
        assert!(file.exists());
        assert!(list_trash_in(&root).is_empty());

        move_to_trash_in(&root, &file).expect("trash again");
        assert_eq!(empty_trash_in(&root).expect("empty trash"), 1);
        assert!(list_trash_in(&root).is_empty());

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn detects_smart_extract_strategy_and_archive_stem() {
        let single = vec![
            "project/".to_string(),
            "project/Cargo.toml".to_string(),
            "project/src/main.rs".to_string(),
        ];
        assert_eq!(detect_extract_strategy(&single), ExtractStrategy::DirectAlongside);

        let single_dot = vec!["./app/bin".to_string(), "./app/README.md".to_string()];
        assert_eq!(detect_extract_strategy(&single_dot), ExtractStrategy::DirectAlongside);

        let multi = vec!["README.md".to_string(), "src/main.rs".to_string()];
        assert_eq!(detect_extract_strategy(&multi), ExtractStrategy::IntoSubfolder);

        let empty: Vec<String> = Vec::new();
        assert_eq!(detect_extract_strategy(&empty), ExtractStrategy::IntoSubfolder);

        assert_eq!(archive_stem(Path::new("/tmp/my-app.tar.gz")), "my-app");
        assert_eq!(archive_stem(Path::new("/tmp/photos.zip")), "photos");
        assert_eq!(archive_stem(Path::new("/tmp/dump.tgz")), "dump");
        assert!(is_archive(Path::new("release.tar.xz")));
        assert!(!is_archive(Path::new("notes.md")));
    }

    #[test]
    fn parses_df_output() {
        let out = "     1B-blocks       Avail\n  107374182400 17179869184\n";
        assert_eq!(parse_df_output(out), Some((107_374_182_400, 17_179_869_184)));
        assert_eq!(parse_df_output("bad output"), None);
    }

    #[test]
    fn ensures_standard_user_dirs_and_creates_missing_parents() {
        let home = temp_dir("xdg-home");
        let trash = temp_dir("xdg-trash");

        ensure_standard_user_dirs_in(&home, &trash);
        for name in STANDARD_USER_DIRS {
            assert!(home.join(name).is_dir(), "missing {}", name);
        }
        assert!(trash.join("files").is_dir());
        assert!(trash.join("info").is_dir());

        // Idempotent second run.
        ensure_standard_user_dirs_in(&home, &trash);

        // create_folder auto-creates missing parent directories.
        let nested_parent = home.join("Missing/SubParent");
        let created = create_folder(&nested_parent, "NewDir").expect("create_folder");
        assert!(created.is_dir());
        assert_eq!(created, nested_parent.join("NewDir"));

        assert_eq!(format_permissions(0o100755), "rwxr-xr-x (0755)");
        assert_eq!(format_permissions(0o100644), "rw-r--r-- (0644)");

        let _ = fs::remove_dir_all(&home);
        let _ = fs::remove_dir_all(&trash);
    }

    #[test]
    fn creates_documents_with_collision_safe_names_and_script_mode() {
        let dir = temp_dir("templates");
        let t1 = create_document_from_template(&dir, DocumentTemplate::BlankText).expect("txt 1");
        let t2 = create_document_from_template(&dir, DocumentTemplate::BlankText).expect("txt 2");
        let t3 = create_document_from_template(&dir, DocumentTemplate::BlankText).expect("txt 3");
        assert_eq!(t1, dir.join("New Document.txt"));
        assert_eq!(t2, dir.join("New Document 2.txt"));
        assert_eq!(t3, dir.join("New Document 3.txt"));

        let md = create_document_from_template(&dir, DocumentTemplate::Markdown).expect("md");
        assert_eq!(md, dir.join("New Note.md"));
        assert!(fs::read_to_string(&md).expect("read md").starts_with("# New Note"));

        let sh = create_document_from_template(&dir, DocumentTemplate::ShellScript).expect("sh");
        assert_eq!(sh, dir.join("script.sh"));
        let mode = fs::metadata(&sh).expect("sh meta").permissions().mode();
        assert_eq!(mode & 0o111, 0o111);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_proc_mounts_device_with_escaped_spaces() {
        let sample = "\
proc /proc proc rw,nosuid 0 0
/dev/sda1 /run/media/ali/My\\040USB vfat rw,nosuid 0 0
/dev/sdb2 /run/media/ali/Backup ext4 rw 0 0
";
        assert_eq!(
            parse_proc_mounts_device(sample, Path::new("/run/media/ali/My USB")),
            Some("/dev/sda1".to_string())
        );
        assert_eq!(
            parse_proc_mounts_device(sample, Path::new("/run/media/ali/Backup/")),
            Some("/dev/sdb2".to_string())
        );
        assert_eq!(
            parse_proc_mounts_device(sample, Path::new("/run/media/ali/Missing")),
            None
        );
    }

    #[test]
    fn recursive_search_matches_nested_skips_noise_caps_and_cancels() {
        let root = temp_dir("rec-search");
        let docs = root.join("docs/sub");
        let git_dir = root.join(".git/objects");
        let target_dir = root.join("target/debug");
        fs::create_dir_all(&docs).expect("docs");
        fs::create_dir_all(&git_dir).expect("git");
        fs::create_dir_all(&target_dir).expect("target");

        fs::write(root.join("report-root.txt"), b"1").expect("root file");
        fs::write(docs.join("report-nested.md"), b"2").expect("nested file");
        fs::write(docs.join(".hidden-report.txt"), b"3").expect("hidden file");
        fs::write(git_dir.join("report-git.txt"), b"4").expect("git file");
        fs::write(target_dir.join("report-target.txt"), b"5").expect("target file");

        let gen = AtomicU64::new(7);
        let hits = search_directory_recursive(&root, "REPORT", false, 500, &gen, 7);
        let rels: Vec<(String, String)> = hits
            .iter()
            .map(|m| (m.name.clone(), m.rel_parent.clone()))
            .collect();
        assert!(rels.contains(&("report-root.txt".to_string(), ".".to_string())));
        assert!(rels.contains(&("report-nested.md".to_string(), "docs/sub".to_string())));
        assert!(!rels.iter().any(|(n, _)| n == ".hidden-report.txt"));
        assert!(!rels.iter().any(|(n, _)| n == "report-git.txt"));
        assert!(!rels.iter().any(|(n, _)| n == "report-target.txt"));

        // Hidden included when requested
        let with_hidden = search_directory_recursive(&root, "report", true, 500, &gen, 7);
        assert!(with_hidden.iter().any(|m| m.name == ".hidden-report.txt"));
        assert!(!with_hidden.iter().any(|m| m.name == "report-git.txt"));

        // Cap enforcement
        let capped = search_directory_recursive(&root, "report", true, 1, &gen, 7);
        assert_eq!(capped.len(), 1);

        // Cancellation guard
        let cancelled = search_directory_recursive(&root, "report", true, 500, &gen, 6);
        assert!(cancelled.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn encodes_and_decodes_drag_paths_and_file_uris() {
        let paths = vec![
            PathBuf::from("/home/user/My Docs/تقرير.pdf"),
            PathBuf::from("/home/user/Pictures/cat photo.png"),
        ];
        let encoded = encode_drag_paths(&paths);
        assert_eq!(decode_drag_paths(&encoded), paths);

        let uris = "file:///home/user/My%20Docs/notes.txt\nfile:///tmp/a.md\n";
        assert_eq!(
            decode_drag_paths(uris),
            vec![
                PathBuf::from("/home/user/My Docs/notes.txt"),
                PathBuf::from("/tmp/a.md"),
            ]
        );
    }
}
