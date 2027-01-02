//! Folder Organizer (`Organize`) with plain-English category checkboxes,
//! optional file preview, and one-click Undo.

use crate::fs_ops::{collision_safe_path, move_path};
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, CheckButton, Expander, Label, Orientation, PolicyType,
    ScrolledWindow,
};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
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

    #[allow(dead_code)]
    pub fn folder_count(&self) -> usize {
        self.folder_counts.len()
    }

    /// Returns a new plan containing only moves belonging to `enabled` categories.
    pub fn filtered_by_categories(&self, enabled: &HashSet<TidyCategory>) -> TidyPlan {
        let mut moves = Vec::new();
        let mut folder_counts: BTreeMap<TidyCategory, usize> = BTreeMap::new();
        for mv in &self.moves {
            if enabled.contains(&mv.category) {
                *folder_counts.entry(mv.category).or_insert(0) += 1;
                moves.push(mv.clone());
            }
        }
        TidyPlan {
            root_dir: self.root_dir.clone(),
            moves,
            folder_counts,
        }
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

fn populate_move_preview(list: &GtkBox, plan: &TidyPlan) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    if plan.moves.is_empty() {
        let empty = Label::new(Some("No categories selected."));
        empty.add_css_class("file-meta-label");
        empty.set_halign(Align::Start);
        empty.set_margin_start(4);
        list.append(&empty);
        return;
    }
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
}

/// Builds the simplified frosted Organize dialog card with category checkboxes
/// and a collapsed-by-default file preview.
pub fn build_organize_dialog_card<FC, FA, FU>(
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
    card.set_size_request(490, -1);

    let on_close = Rc::new(on_close);
    let enabled: Rc<RefCell<HashSet<TidyCategory>>> = Rc::new(RefCell::new(
        plan.folder_counts.keys().copied().collect(),
    ));

    // Header
    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);

    let title = Label::new(Some("Organize Folder"));
    title.add_css_class("section-title");
    title.set_halign(Align::Start);
    title.set_xalign(0.0);

    let folder_name = plan
        .root_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("this folder");
    let sub = Label::new(Some(&format!(
        "Sort loose files in {} into tidy folders. Subfolders and hidden files won't be touched.",
        folder_name
    )));
    sub.add_css_class("section-subtitle");
    sub.set_halign(Align::Start);
    sub.set_xalign(0.0);
    sub.set_wrap(true);
    sub.set_max_width_chars(52);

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

    // Footer buttons built early so checkboxes can update the Apply button live.
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_margin_top(4);

    if can_undo {
        let undo_btn = Button::with_label("Undo Last");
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

    if plan.moves.is_empty() {
        let empty = Label::new(Some(
            "Everything here is already organized — no loose files to sort.",
        ));
        empty.add_css_class("setting-subtitle");
        empty.set_halign(Align::Start);
        empty.set_margin_top(6);
        empty.set_margin_bottom(6);
        card.append(&empty);
    } else {
        let apply_btn = Button::with_label(&format!("Organize Now ({})", plan.file_count()));
        apply_btn.add_css_class("primary-btn");

        let list = GtkBox::new(Orientation::Vertical, 4);
        list.set_margin_top(6);
        list.set_margin_bottom(4);
        populate_move_preview(&list, plan);

        // Simple category checkboxes
        let checks_box = GtkBox::new(Orientation::Vertical, 6);
        for (cat, count) in &plan.folder_counts {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("organize-check-row");

            let cb = CheckButton::with_label(&format!(
                "{} — {} {}",
                cat.folder_name(),
                count,
                if *count == 1 { "file" } else { "files" }
            ));
            cb.set_active(true);
            cb.set_hexpand(true);

            let enabled_c = enabled.clone();
            let plan_c = plan.clone();
            let list_c = list.clone();
            let apply_c = apply_btn.clone();
            let cat_copy = *cat;
            cb.connect_toggled(move |btn| {
                {
                    let mut set = enabled_c.borrow_mut();
                    if btn.is_active() {
                        set.insert(cat_copy);
                    } else {
                        set.remove(&cat_copy);
                    }
                }
                let filtered = plan_c.filtered_by_categories(&enabled_c.borrow());
                let n = filtered.file_count();
                apply_c.set_sensitive(n > 0);
                apply_c.set_label(&if n > 0 {
                    format!("Organize Now ({})", n)
                } else {
                    "Organize Now".to_string()
                });
                populate_move_preview(&list_c, &filtered);
            });

            row.append(&cb);
            checks_box.append(&row);
        }
        card.append(&checks_box);

        // Collapsed-by-default preview expander
        let expander = Expander::new(Some("Preview files"));
        expander.add_css_class("advanced-expander");
        expander.set_expanded(false);

        let scroll = ScrolledWindow::new();
        scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroll.set_overlay_scrolling(true);
        scroll.set_max_content_height(200);
        scroll.set_propagate_natural_height(true);
        scroll.set_child(Some(&list));
        expander.set_child(Some(&scroll));
        card.append(&expander);

        let enabled_apply = enabled.clone();
        let plan_apply = plan.clone();
        apply_btn.connect_clicked(move |_| {
            let filtered = plan_apply.filtered_by_categories(&enabled_apply.borrow());
            if !filtered.moves.is_empty() {
                on_apply(filtered);
            }
        });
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

    #[test]
    fn filters_plan_by_checked_categories() {
        let dir = PathBuf::from("/tmp/org-filter");
        let mut folder_counts = BTreeMap::new();
        folder_counts.insert(TidyCategory::Images, 1);
        folder_counts.insert(TidyCategory::Code, 1);
        let plan = TidyPlan {
            root_dir: dir.clone(),
            moves: vec![
                TidyMove {
                    from: dir.join("a.png"),
                    to: dir.join("Images/a.png"),
                    category: TidyCategory::Images,
                },
                TidyMove {
                    from: dir.join("main.rs"),
                    to: dir.join("Code/main.rs"),
                    category: TidyCategory::Code,
                },
            ],
            folder_counts,
        };

        let mut only_images = HashSet::new();
        only_images.insert(TidyCategory::Images);
        let filtered = plan.filtered_by_categories(&only_images);
        assert_eq!(filtered.file_count(), 1);
        assert_eq!(filtered.folder_count(), 1);
        assert_eq!(filtered.moves[0].category, TidyCategory::Images);

        let empty = plan.filtered_by_categories(&HashSet::new());
        assert_eq!(empty.file_count(), 0);
        assert_eq!(empty.folder_count(), 0);
    }
}
