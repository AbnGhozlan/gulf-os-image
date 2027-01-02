//! Persistent color tags and `@` path aliases for Gulf Files.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagColor {
    Work,
    Urgent,
    Personal,
    Archive,
}

impl TagColor {
    pub const ALL: [TagColor; 4] = [
        TagColor::Work,
        TagColor::Urgent,
        TagColor::Personal,
        TagColor::Archive,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            TagColor::Work => "work",
            TagColor::Urgent => "urgent",
            TagColor::Personal => "personal",
            TagColor::Archive => "archive",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            TagColor::Work => "Work",
            TagColor::Urgent => "Urgent",
            TagColor::Personal => "Personal",
            TagColor::Archive => "Archive",
        }
    }

    pub const fn dot_class(self) -> &'static str {
        match self {
            TagColor::Work => "tag-dot-work",
            TagColor::Urgent => "tag-dot-urgent",
            TagColor::Personal => "tag-dot-personal",
            TagColor::Archive => "tag-dot-archive",
        }
    }

    #[allow(dead_code)]
    pub const fn hex(self) -> &'static str {
        match self {
            TagColor::Work => "#2563eb",
            TagColor::Urgent => "#e11d48",
            TagColor::Personal => "#0d9488",
            TagColor::Archive => "#d97706",
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "work" | "blue" => Some(TagColor::Work),
            "urgent" | "coral" | "red" => Some(TagColor::Urgent),
            "personal" | "teal" => Some(TagColor::Personal),
            "archive" | "gold" => Some(TagColor::Archive),
            _ => None,
        }
    }
}

pub fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn default_tags_path() -> PathBuf {
    home_dir().join(".local/share/gulf-os/file-tags.json")
}

pub fn default_aliases_path() -> PathBuf {
    home_dir().join(".config/gulf-os/file-aliases.json")
}

fn write_json_atomic(path: &Path, content: &str) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Could not prepare storage folder.".to_string());
    };
    fs::create_dir_all(parent).map_err(|_| "Could not prepare storage folder.".to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let tmp = parent.join(format!(".{}.{}.tmp", name, std::process::id()));
    fs::write(&tmp, content).map_err(|_| "Could not save data.".to_string())?;
    if fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp);
    fs::write(path, content).map_err(|_| "Could not save data.".to_string())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TagStore {
    #[serde(default)]
    pub entries: BTreeMap<String, Vec<TagColor>>,
}

impl TagStore {
    pub fn load() -> Self {
        Self::load_from(&default_tags_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<TagStore>(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&default_tags_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|_| "Could not serialize tags.".to_string())?;
        write_json_atomic(path, &format!("{}\n", json))
    }

    pub fn tags_for(&self, path: &Path) -> Vec<TagColor> {
        let key = path.to_string_lossy();
        self.entries.get(key.as_ref()).cloned().unwrap_or_default()
    }

    pub fn has_tag(&self, path: &Path, tag: TagColor) -> bool {
        let key = path.to_string_lossy();
        self.entries
            .get(key.as_ref())
            .map(|list| list.contains(&tag))
            .unwrap_or(false)
    }

    /// Toggles `tag` on `path`. Returns `true` if the tag is now attached, `false` if removed.
    pub fn toggle_tag(&mut self, path: &Path, tag: TagColor) -> bool {
        let key = path.to_string_lossy().to_string();
        let list = self.entries.entry(key.clone()).or_default();
        let added = if let Some(pos) = list.iter().position(|t| *t == tag) {
            list.remove(pos);
            false
        } else {
            list.push(tag);
            list.sort();
            true
        };
        if list.is_empty() {
            self.entries.remove(&key);
        }
        added
    }

    /// Returns existing paths tagged with `tag`, gracefully skipping missing files.
    pub fn paths_for_tag(&self, tag: TagColor) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for (raw_path, tags) in &self.entries {
            if tags.contains(&tag) {
                let p = PathBuf::from(raw_path);
                if p.exists() {
                    out.push(p);
                }
            }
        }
        out
    }

    pub fn count_for_tag(&self, tag: TagColor) -> usize {
        self.paths_for_tag(tag).len()
    }

    pub fn rekey_path(&mut self, old: &Path, new: &Path) {
        let old_key = old.to_string_lossy().to_string();
        if let Some(tags) = self.entries.remove(&old_key) {
            self.entries.insert(new.to_string_lossy().to_string(), tags);
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AliasStore {
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
}

impl AliasStore {
    pub fn load() -> Self {
        Self::load_from(&default_aliases_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<AliasStore>(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&default_aliases_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|_| "Could not serialize aliases.".to_string())?;
        write_json_atomic(path, &format!("{}\n", json))
    }

    pub fn normalize_name(raw: &str) -> String {
        raw.trim()
            .trim_start_matches('@')
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect()
    }

    pub fn set_alias(&mut self, raw_name: &str, path: &Path) -> Result<String, String> {
        let clean = Self::normalize_name(raw_name);
        if clean.is_empty() {
            return Err("Alias name must contain letters or numbers.".to_string());
        }
        self.aliases
            .insert(clean.clone(), path.to_string_lossy().to_string());
        Ok(clean)
    }

    #[allow(dead_code)]
    pub fn remove_alias(&mut self, raw_name: &str) -> bool {
        let clean = Self::normalize_name(raw_name);
        self.aliases.remove(&clean).is_some()
    }

    pub fn get(&self, name: &str) -> Option<PathBuf> {
        let clean = Self::normalize_name(name);
        self.aliases.get(&clean).map(PathBuf::from)
    }

    #[allow(dead_code)]
    pub fn list(&self) -> Vec<(String, PathBuf)> {
        self.aliases
            .iter()
            .map(|(k, v)| (k.clone(), PathBuf::from(v)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedLocation {
    Path(PathBuf),
    Recent,
    Trash,
    Tag(TagColor),
}

fn builtin_alias(name: &str, home: &Path) -> Option<ResolvedLocation> {
    match name {
        "recent" => Some(ResolvedLocation::Recent),
        "home" => Some(ResolvedLocation::Path(home.to_path_buf())),
        "dl" | "downloads" => Some(ResolvedLocation::Path(home.join("Downloads"))),
        "docs" | "documents" => Some(ResolvedLocation::Path(home.join("Documents"))),
        "pics" | "pictures" => Some(ResolvedLocation::Path(home.join("Pictures"))),
        "desk" | "desktop" => Some(ResolvedLocation::Path(home.join("Desktop"))),
        "music" => Some(ResolvedLocation::Path(home.join("Music"))),
        "videos" => Some(ResolvedLocation::Path(home.join("Videos"))),
        "trash" => Some(ResolvedLocation::Trash),
        "gulf" => {
            let p = home.join("GulfOS");
            if p.exists() {
                Some(ResolvedLocation::Path(p))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Resolves a path bar input supporting `@alias`, `@alias/sub`, `@tag:<id>`, `~`,
/// `file://` URIs, and plain filesystem paths.
pub fn resolve_input(
    input: &str,
    home: &Path,
    user_aliases: &AliasStore,
) -> Option<ResolvedLocation> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_at) = trimmed.strip_prefix('@') {
        let lower = after_at.to_ascii_lowercase();
        if let Some(tag_id) = lower.strip_prefix("tag:") {
            return TagColor::from_id(tag_id).map(ResolvedLocation::Tag);
        }

        let (raw_alias, rest) = match after_at.split_once('/') {
            Some((a, r)) => (a, Some(r)),
            None => (after_at, None),
        };
        let key = AliasStore::normalize_name(raw_alias);
        if key.is_empty() {
            return None;
        }

        // User-saved aliases take precedence over built-ins.
        let base = if let Some(p) = user_aliases.get(&key) {
            ResolvedLocation::Path(p)
        } else {
            builtin_alias(&key, home)?
        };

        return match (base, rest) {
            (ResolvedLocation::Path(mut p), Some(sub)) if !sub.is_empty() => {
                p.push(sub);
                Some(ResolvedLocation::Path(p))
            }
            (loc, _) => Some(loc),
        };
    }

    if let Some(stripped) = trimmed.strip_prefix("file://") {
        let decoded = crate::fs_ops::decode_trash_path(stripped);
        return Some(ResolvedLocation::Path(PathBuf::from(decoded)));
    }

    if trimmed == "~" {
        return Some(ResolvedLocation::Path(home.to_path_buf()));
    }
    if let Some(sub) = trimmed.strip_prefix("~/") {
        return Some(ResolvedLocation::Path(home.join(sub)));
    }

    Some(ResolvedLocation::Path(PathBuf::from(trimmed)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-files-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn tag_store_toggle_persist_and_skip_missing() {
        let dir = temp_dir("tags");
        let json_path = dir.join("file-tags.json");
        let existing = dir.join("report.pdf");
        let missing = dir.join("deleted.pdf");
        fs::write(&existing, b"ok").expect("write existing");

        let mut store = TagStore::default();
        assert!(store.toggle_tag(&existing, TagColor::Work));
        assert!(store.toggle_tag(&existing, TagColor::Urgent));
        assert!(store.toggle_tag(&missing, TagColor::Work));
        assert_eq!(store.tags_for(&existing), vec![TagColor::Work, TagColor::Urgent]);
        assert!(store.has_tag(&existing, TagColor::Work));

        store.save_to(&json_path).expect("save tags");
        let loaded = TagStore::load_from(&json_path);
        assert_eq!(loaded, store);
        assert_eq!(loaded.paths_for_tag(TagColor::Work), vec![existing.clone()]);
        assert_eq!(loaded.count_for_tag(TagColor::Work), 1);

        let mut toggled = loaded;
        assert!(!toggled.toggle_tag(&existing, TagColor::Work));
        assert!(!toggled.has_tag(&existing, TagColor::Work));
        assert!(toggled.has_tag(&existing, TagColor::Urgent));

        let moved = dir.join("renamed.pdf");
        toggled.rekey_path(&existing, &moved);
        assert!(toggled.has_tag(&moved, TagColor::Urgent));
        assert!(!toggled.has_tag(&existing, TagColor::Urgent));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn alias_resolution_supports_builtins_user_overrides_and_subpaths() {
        let home = temp_dir("alias-home");
        let gulf_dir = home.join("GulfOS");
        let projects_dir = home.join("Projects");
        fs::create_dir_all(&gulf_dir).expect("create GulfOS");
        fs::create_dir_all(&projects_dir).expect("create Projects");

        let mut aliases = AliasStore::default();
        let saved = aliases
            .set_alias("@Code", &projects_dir)
            .expect("set alias");
        assert_eq!(saved, "code");

        assert_eq!(
            resolve_input("@home", &home, &aliases),
            Some(ResolvedLocation::Path(home.clone()))
        );
        assert_eq!(
            resolve_input("@dl", &home, &aliases),
            Some(ResolvedLocation::Path(home.join("Downloads")))
        );
        assert_eq!(
            resolve_input("@docs/2027", &home, &aliases),
            Some(ResolvedLocation::Path(home.join("Documents/2027")))
        );
        assert_eq!(
            resolve_input("@pics", &home, &aliases),
            Some(ResolvedLocation::Path(home.join("Pictures")))
        );
        assert_eq!(
            resolve_input("@desk", &home, &aliases),
            Some(ResolvedLocation::Path(home.join("Desktop")))
        );
        assert_eq!(
            resolve_input("@recent", &home, &aliases),
            Some(ResolvedLocation::Recent)
        );
        assert_eq!(
            resolve_input("@trash", &home, &aliases),
            Some(ResolvedLocation::Trash)
        );
        assert_eq!(
            resolve_input("@gulf", &home, &aliases),
            Some(ResolvedLocation::Path(gulf_dir))
        );
        assert_eq!(
            resolve_input("@code/app", &home, &aliases),
            Some(ResolvedLocation::Path(projects_dir.join("app")))
        );
        assert_eq!(
            resolve_input("@tag:urgent", &home, &aliases),
            Some(ResolvedLocation::Tag(TagColor::Urgent))
        );
        assert_eq!(
            resolve_input("~/Notes", &home, &aliases),
            Some(ResolvedLocation::Path(home.join("Notes")))
        );
        assert_eq!(resolve_input("@unknown", &home, &aliases), None);

        // User alias overrides built-in.
        let custom_dl = home.join("MyDownloads");
        aliases.set_alias("dl", &custom_dl).expect("override dl");
        assert_eq!(
            resolve_input("@dl", &home, &aliases),
            Some(ResolvedLocation::Path(custom_dl))
        );

        let _ = fs::remove_dir_all(&home);
    }
}
