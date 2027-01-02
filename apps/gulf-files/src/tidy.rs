//! Smart Tidy (`✦ Tidy`) with mandatory Dry-Run Preview and one-click Undo.

use crate::fs_ops::{collision_safe_path, move_path};
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Expander, Label, Orientation, PolicyType, ScrolledWindow,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TidyCategory {
    Images,
    Documents,
    Videos,
    Audio,
    Archives,
    Code,
    Installers,
}

impl TidyCategory {
    pub const fn folder_name(self) -> &'static str {
        match self {
            TidyCategory::Images => "Images",
            TidyCategory::Documents => "Documents",
            TidyCategory::Videos => "Videos",
            TidyCategory::Audio => "Audio",
            TidyCategory::Archives => "Archives",
            TidyCategory::Code => "Code",
            TidyCategory::Installers => "Installers",
        }
    }
}

pub fn classify_file(path: &Path) -> Option<TidyCategory> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.starts_with('.') {
        return None;
    }
    if name.ends_with(".tar.gz")
        || name.ends_with(".tar.xz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tar.zst")
        || name.ends_with(".tgz")
    {
        return Some(TidyCategory::Archives);
    }

    let ext = Path::new(&name).extension()?.to_str()?;
    match ext {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" | "heic" => {
            Some(TidyCategory::Images)
        }
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "csv" | "ods"
        | "ppt" | "pptx" | "odp" | "epub" => Some(TidyCategory::Documents),
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "flv" | "m4v" => Some(TidyCategory::Videos),
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => Some(TidyCategory::Audio),
        "zip" | "tar" | "gz" | "xz" | "bz2" | "7z" | "rar" | "zst" => Some(TidyCategory::Archives),
        "rs" | "py" | "js" | "ts" | "jsx" | "tsx" | "c" | "h" | "cpp" | "hpp" | "go" | "java"
        | "kt" | "sh" | "json" | "toml" | "yaml" | "yml" | "kdl" | "html" | "css" | "xml"
        | "sql" => Some(TidyCategory::Code),
        "rpm" | "deb" | "appimage" | "flatpak" | "flatpakref" | "iso" | "exe" | "msi" | "dmg" => {
            Some(TidyCategory::Installers)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TidyMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub category: TidyCategory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TidyPlan {
    pub root_dir: PathBuf,
    pub moves: Vec<TidyMove>,
    pub folder_counts: BTreeMap<TidyCategory, usize>,
}

impl TidyPlan {
    pub fn file_count(&self) -> usize {
        self.moves.len()
    }

    pub fn folder_count(&self) -> usize {
        self.folder_counts.len()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TidyManifest {
    pub root_dir: PathBuf,
    pub timestamp_unix: u64,
    pub moves: Vec<TidyMove>,
}

pub fn default_manifest_path() -> PathBuf {
    crate::tags::home_dir().join(".local/share/gulf-os/files-last-tidy.json")
}

pub fn has_last_tidy_manifest() -> bool {
    load_last_tidy_manifest(&default_manifest_path())
        .map(|m| !m.moves.is_empty())
        .unwrap_or(false)
}

pub fn load_last_tidy_manifest(path: &Path) -> Option<TidyManifest> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<TidyManifest>(&raw).ok()
}

fn save_manifest(path: &Path, manifest: &TidyManifest) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Could not prepare undo storage.".to_string());
    };
    fs::create_dir_all(parent).map_err(|_| "Could not prepare undo storage.".to_string())?;
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|_| "Could not save undo history.".to_string())?;
    fs::write(path, format!("{}\n", json)).map_err(|_| "Could not save undo history.".to_string())
}

/// Computes a non-destructive dry-run plan for loose top-level files in `dir`.
/// Never touches subfolders or hidden files.
pub fn plan_tidy(dir: &Path) -> Result<TidyPlan, String> {
    let entries = fs::read_dir(dir).map_err(|_| "Could not inspect this folder.".to_string())?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    paths.sort();

    let mut moves = Vec::new();
    let mut folder_counts: BTreeMap<TidyCategory, usize> = BTreeMap::new();
    let mut reserved: HashSet<PathBuf> = HashSet::new();

    for src in paths {
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(category) = classify_file(&src) else {
            continue;
        };

        let cat_dir = dir.join(category.folder_name());
        let mut target = collision_safe_path(&cat_dir, name, false);
        let mut counter = 2usize;
        while reserved.contains(&target) {
            let (stem, ext) = crate::fs_ops::split_stem_ext(name, false);
            target = cat_dir.join(format!("{} (copy {}){}", stem, counter, ext));
            counter += 1;
        }
        reserved.insert(target.clone());
        *folder_counts.entry(category).or_insert(0) += 1;
        moves.push(TidyMove {
            from: src,
            to: target,
            category,
        });
    }

    Ok(TidyPlan {
        root_dir: dir.to_path_buf(),
        moves,
        folder_counts,
    })
}

/// Executes a previewed `TidyPlan` and saves the undo manifest.
pub fn execute_tidy(plan: &TidyPlan, manifest_path: &Path) -> Result<TidyManifest, String> {
    let mut executed = Vec::new();
    for mv in &plan.moves {
        if !mv.from.exists() {
            continue;
        }
        if let Some(parent) = mv.to.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create folder '{}': {}", parent.display(), e))?;
        }
        move_path(&mv.from, &mv.to)?;
        executed.push(mv.clone());
    }

    let timestamp_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let manifest = TidyManifest {
        root_dir: plan.root_dir.clone(),
        timestamp_unix,
        moves: executed,
    };
    save_manifest(manifest_path, &manifest)?;
    Ok(manifest)
}

/// Restores every moved file from the last Smart Tidy manifest and deletes empty category folders.
pub fn undo_tidy(manifest_path: &Path) -> Result<usize, String> {
    let manifest = load_last_tidy_manifest(manifest_path)
        .ok_or_else(|| "No recent tidy action to undo.".to_string())?;
    let mut restored = 0usize;
    let mut touched_dirs = HashSet::new();

    for mv in manifest.moves.iter().rev() {
        if let Some(parent) = mv.to.parent() {
            touched_dirs.insert(parent.to_path_buf());
        }
        if !mv.to.exists() {
            continue;
        }
        if let Some(orig_parent) = mv.from.parent() {
            let _ = fs::create_dir_all(orig_parent);
        }
        let dest = if mv.from.exists() {
            let name = mv
                .from
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("restored");
            let parent = mv.from.parent().unwrap_or(&manifest.root_dir);
            collision_safe_path(parent, name, false)
        } else {
            mv.from.clone()
        };
        move_path(&mv.to, &dest)?;
        restored += 1;
    }

    for dir in touched_dirs {
        let is_empty = fs::read_dir(&dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false);
        if is_empty {
            let _ = fs::remove_dir(&dir);
        }
    }

    let _ = fs::remove_file(manifest_path);
    Ok(restored)
}

/// Builds the frosted Smart Tidy Dry-Run Preview dialog card.
pub fn build_tidy_preview_card<FC, FA, FU>(
    plan: &TidyPlan,
    can_undo: bool,
    on_close: FC,
    on_apply: FA,
    on_undo: FU,
) -> GtkBox
where
    FC: Fn() + 'static,
    FA: Fn(TidyPlan) + 'static,
    FU: Fn() + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("tidy-dialog-card");
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_size_request(520, -1);

    let on_close = Rc::new(on_close);

    // Header
    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);

    let title = Label::new(Some("✦ Smart Tidy Preview"));
    title.add_css_class("section-title");
    title.set_halign(Align::Start);
    title.set_xalign(0.0);

    let folder_name = plan
        .root_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("this folder");
    let sub = Label::new(Some(&format!(
        "Organize loose files inside {} without touching subfolders or hidden files.",
        folder_name
    )));
    sub.add_css_class("section-subtitle");
    sub.set_halign(Align::Start);
    sub.set_xalign(0.0);
    sub.set_wrap(true);
    sub.set_max_width_chars(56);

    titles.append(&title);
    titles.append(&sub);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    close_x.set_valign(Align::Start);
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&titles);
    hdr.append(&close_x);
    card.append(&hdr);

    if plan.moves.is_empty() {
        let empty = Label::new(Some("Everything here is already tidy — no loose files to sort."));
        empty.add_css_class("setting-subtitle");
        empty.set_halign(Align::Start);
        empty.set_margin_top(6);
        empty.set_margin_bottom(6);
        card.append(&empty);
    } else {
        // Summary pill + category breakdown chips
        let summary = Label::new(Some(&format!(
            "{} {} → {} {}",
            plan.file_count(),
            if plan.file_count() == 1 { "file" } else { "files" },
            plan.folder_count(),
            if plan.folder_count() == 1 {
                "folder"
            } else {
                "folders"
            }
        )));
        summary.add_css_class("tidy-stat-pill");
        summary.set_halign(Align::Start);
        card.append(&summary);

        let chips = gtk4::FlowBox::new();
        chips.set_selection_mode(gtk4::SelectionMode::None);
        chips.set_row_spacing(6);
        chips.set_column_spacing(6);
        chips.set_max_children_per_line(4);
        for (cat, count) in &plan.folder_counts {
            let chip = Label::new(Some(&format!("{} ({})", cat.folder_name(), count)));
            chip.add_css_class("pane-count-pill");
            chips.insert(&chip, -1);
        }
        card.append(&chips);

        // Expandable detailed moves preview
        let expander = Expander::new(Some("Preview planned moves"));
        expander.add_css_class("advanced-expander");
        expander.set_expanded(plan.file_count() <= 10);

        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_overlay_scrolling(true);
        scroll.set_max_content_height(220);
        scroll.set_propagate_natural_height(true);

        let list = GtkBox::new(Orientation::Vertical, 4);
        list.set_margin_top(6);
        list.set_margin_bottom(4);
        for mv in &plan.moves {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("tidy-move-row");

            let from_name = mv
                .from
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            let from_lbl = Label::new(Some(from_name));
            from_lbl.add_css_class("file-name-label");
            from_lbl.set_hexpand(true);
            from_lbl.set_halign(Align::Start);
            from_lbl.set_xalign(0.0);
            from_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);

            let arrow = Label::new(Some("→"));
            arrow.add_css_class("crumb-sep");

            let dest_lbl = Label::new(Some(&format!("{}/", mv.category.folder_name())));
            dest_lbl.add_css_class("pane-count-pill");

            row.append(&from_lbl);
            row.append(&arrow);
            row.append(&dest_lbl);
            list.append(&row);
        }
        scroll.set_child(Some(&list));
        expander.set_child(Some(&scroll));
        card.append(&expander);
    }

    // Footer actions
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_margin_top(4);

    if can_undo {
        let undo_btn = Button::with_label("Undo Last Tidy");
        undo_btn.add_css_class("action-btn");
        undo_btn.connect_clicked(move |_| on_undo());
        footer.append(&undo_btn);
    }

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    footer.append(&spacer);

    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("action-btn");
    {
        let cb = on_close.clone();
        cancel_btn.connect_clicked(move |_| cb());
    }
    footer.append(&cancel_btn);

    if !plan.moves.is_empty() {
        let apply_btn = Button::with_label("Apply Tidy");
        apply_btn.add_css_class("primary-btn");
        let plan_c = plan.clone();
        apply_btn.connect_clicked(move |_| on_apply(plan_c.clone()));
        footer.append(&apply_btn);
    }

    card.append(&footer);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-files-tidy-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn classifies_common_extensions_and_ignores_hidden() {
        assert_eq!(classify_file(Path::new("photo.PNG")), Some(TidyCategory::Images));
        assert_eq!(classify_file(Path::new("report.pdf")), Some(TidyCategory::Documents));
        assert_eq!(classify_file(Path::new("clip.mp4")), Some(TidyCategory::Videos));
        assert_eq!(classify_file(Path::new("track.flac")), Some(TidyCategory::Audio));
        assert_eq!(classify_file(Path::new("app.tar.gz")), Some(TidyCategory::Archives));
        assert_eq!(classify_file(Path::new("main.rs")), Some(TidyCategory::Code));
        assert_eq!(classify_file(Path::new("pkg.rpm")), Some(TidyCategory::Installers));
        assert_eq!(classify_file(Path::new(".hidden.png")), None);
        assert_eq!(classify_file(Path::new("mystery.xyz123")), None);
    }

    #[test]
    fn dry_run_execute_manifest_roundtrip_and_undo() {
        let dir = temp_dir("lifecycle");
        let manifest_path = dir.join("files-last-tidy.json");

        let img = dir.join("sunset.jpg");
        let doc = dir.join("notes.md");
        let code = dir.join("lib.rs");
        let hidden = dir.join(".env");
        let existing_sub = dir.join("KeepFolder");
        fs::create_dir_all(&existing_sub).expect("create subdir");
        let nested = existing_sub.join("inside.png");

        fs::write(&img, b"img").expect("write img");
        fs::write(&doc, b"doc").expect("write doc");
        fs::write(&code, b"code").expect("write code");
        fs::write(&hidden, b"secret").expect("write hidden");
        fs::write(&nested, b"nested").expect("write nested");

        let plan = plan_tidy(&dir).expect("plan tidy");
        assert_eq!(plan.file_count(), 3);
        assert_eq!(plan.folder_count(), 3);
        // Dry-run must not move any files.
        assert!(img.exists() && doc.exists() && code.exists());

        let manifest = execute_tidy(&plan, &manifest_path).expect("execute tidy");
        assert_eq!(manifest.moves.len(), 3);
        assert!(!img.exists());
        assert!(dir.join("Images/sunset.jpg").exists());
        assert!(dir.join("Documents/notes.md").exists());
        assert!(dir.join("Code/lib.rs").exists());
        assert!(hidden.exists());
        assert!(nested.exists());

        // Manifest JSON roundtrip check.
        let reloaded = load_last_tidy_manifest(&manifest_path).expect("reload manifest");
        assert_eq!(reloaded, manifest);

        // Undo restores all files and cleans empty category folders.
        let restored = undo_tidy(&manifest_path).expect("undo tidy");
        assert_eq!(restored, 3);
        assert!(img.exists() && doc.exists() && code.exists());
        assert!(!dir.join("Images").exists());
        assert!(!dir.join("Documents").exists());
        assert!(!dir.join("Code").exists());
        assert!(!manifest_path.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
