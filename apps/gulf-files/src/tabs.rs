//! Multi-tab state manager and persistent pinned tabs (`~/.config/gulf-os/files-pinned-tabs.json`).

use crate::pane::{PaneLocation, SortColumn, SortDirection, ViewMode};
use crate::tags::{home_dir, TagColor};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneSnapshot {
    pub location: PaneLocation,
    pub back_stack: Vec<PaneLocation>,
    pub forward_stack: Vec<PaneLocation>,
    pub view_mode: ViewMode,
    pub show_hidden: bool,
    pub sort_col: SortColumn,
    pub sort_dir: SortDirection,
}

impl PaneSnapshot {
    pub fn fresh(location: PaneLocation) -> Self {
        Self {
            location,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            view_mode: ViewMode::Grid,
            show_hidden: false,
            sort_col: SortColumn::Name,
            sort_dir: SortDirection::Asc,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabEntry {
    pub id: u64,
    pub snapshot: PaneSnapshot,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseTabResult {
    Switched(usize),
    LastTabCloseWindow,
    PinnedBlocked,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
struct PinnedTabsFile {
    #[serde(default)]
    pinned: Vec<String>,
}

pub fn default_pinned_tabs_path() -> PathBuf {
    home_dir().join(".config/gulf-os/files-pinned-tabs.json")
}

pub fn encode_location(loc: &PaneLocation) -> String {
    match loc {
        PaneLocation::Recent => "@recent".to_string(),
        PaneLocation::Trash => "@trash".to_string(),
        PaneLocation::Tag(tag) => format!("@tag:{}", tag.id()),
        PaneLocation::Directory(p) => p.to_string_lossy().to_string(),
    }
}

pub fn decode_location(raw: &str) -> Option<PaneLocation> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.eq_ignore_ascii_case("@recent") {
        return Some(PaneLocation::Recent);
    }
    if trimmed.eq_ignore_ascii_case("@trash") {
        return Some(PaneLocation::Trash);
    }
    if let Some(tag_id) = trimmed.strip_prefix("@tag:") {
        return TagColor::from_id(tag_id).map(PaneLocation::Tag);
    }
    Some(PaneLocation::Directory(PathBuf::from(trimmed)))
}

pub fn load_pinned_locations_from(path: &Path) -> Vec<PaneLocation> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<PinnedTabsFile>(&raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in parsed.pinned {
        let Some(loc) = decode_location(&item) else {
            continue;
        };
        if let PaneLocation::Directory(ref dir) = loc {
            if !dir.is_dir() {
                continue;
            }
        }
        if !out.contains(&loc) {
            out.push(loc);
        }
    }
    out
}

pub fn save_pinned_locations_to(path: &Path, locs: &[PaneLocation]) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Could not prepare config folder.".to_string());
    };
    fs::create_dir_all(parent).map_err(|_| "Could not prepare config folder.".to_string())?;
    let payload = PinnedTabsFile {
        pinned: locs.iter().map(encode_location).collect(),
    };
    let json = serde_json::to_string_pretty(&payload)
        .map_err(|_| "Could not serialize pinned tabs.".to_string())?;
    let content = format!("{}\n", json);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("files-pinned-tabs.json");
    let tmp = parent.join(format!(".{}.{}.tmp", name, std::process::id()));
    fs::write(&tmp, &content).map_err(|_| "Could not save pinned tabs.".to_string())?;
    if fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp);
    fs::write(path, &content).map_err(|_| "Could not save pinned tabs.".to_string())
}

pub fn load_pinned_locations() -> Vec<PaneLocation> {
    load_pinned_locations_from(&default_pinned_tabs_path())
}

pub fn save_pinned_locations(locs: &[PaneLocation]) -> Result<(), String> {
    save_pinned_locations_to(&default_pinned_tabs_path(), locs)
}

pub fn tab_title(loc: &PaneLocation) -> String {
    match loc {
        PaneLocation::Recent => "Recent".to_string(),
        PaneLocation::Trash => "Trash".to_string(),
        PaneLocation::Tag(tag) => format!("Tag: {}", tag.label()),
        PaneLocation::Directory(dir) => {
            if dir == &home_dir() {
                return "Home".to_string();
            }
            if dir == Path::new("/") {
                return "/".to_string();
            }
            dir.file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Folder")
                .to_string()
        }
    }
}

pub struct TabManager {
    tabs: Vec<TabEntry>,
    active: usize,
    next_id: u64,
}

impl TabManager {
    pub fn new(
        initial: PaneLocation,
        pinned: Vec<PaneLocation>,
        explicit_cli_target: bool,
    ) -> Self {
        let mut mgr = Self {
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
        };

        for loc in pinned {
            let id = mgr.alloc_id();
            mgr.tabs.push(TabEntry {
                id,
                snapshot: PaneSnapshot::fresh(loc),
                pinned: true,
            });
        }

        if mgr.tabs.is_empty() {
            let id = mgr.alloc_id();
            mgr.tabs.push(TabEntry {
                id,
                snapshot: PaneSnapshot::fresh(initial),
                pinned: false,
            });
            mgr.active = 0;
        } else if explicit_cli_target {
            if let Some(pos) = mgr.tabs.iter().position(|t| t.snapshot.location == initial) {
                mgr.active = pos;
            } else {
                let id = mgr.alloc_id();
                mgr.tabs.push(TabEntry {
                    id,
                    snapshot: PaneSnapshot::fresh(initial),
                    pinned: false,
                });
                mgr.active = mgr.tabs.len() - 1;
            }
        } else {
            mgr.active = 0;
        }

        mgr
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn tabs(&self) -> &[TabEntry] {
        &self.tabs
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active_tab(&self) -> Option<&TabEntry> {
        self.tabs.get(self.active)
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn should_show_strip(&self) -> bool {
        self.tabs.len() > 1 || self.tabs.iter().any(|t| t.pinned)
    }

    pub fn update_active_snapshot(&mut self, snap: PaneSnapshot) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.snapshot = snap;
        }
    }

    pub fn open_tab(&mut self, loc: PaneLocation, inherit_from_active: bool) -> usize {
        let snapshot = if inherit_from_active {
            if let Some(cur) = self.tabs.get(self.active) {
                PaneSnapshot {
                    location: loc,
                    back_stack: Vec::new(),
                    forward_stack: Vec::new(),
                    view_mode: cur.snapshot.view_mode,
                    show_hidden: cur.snapshot.show_hidden,
                    sort_col: cur.snapshot.sort_col,
                    sort_dir: cur.snapshot.sort_dir,
                }
            } else {
                PaneSnapshot::fresh(loc)
            }
        } else {
            PaneSnapshot::fresh(loc)
        };
        let id = self.alloc_id();
        self.tabs.push(TabEntry {
            id,
            snapshot,
            pinned: false,
        });
        self.active = self.tabs.len() - 1;
        self.active
    }

    pub fn select_tab(&mut self, idx: usize) -> Option<&TabEntry> {
        if idx < self.tabs.len() {
            self.active = idx;
            self.tabs.get(idx)
        } else {
            None
        }
    }

    pub fn cycle_next(&mut self) -> usize {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
        self.active
    }

    pub fn cycle_prev(&mut self) -> usize {
        if !self.tabs.is_empty() {
            self.active = if self.active == 0 {
                self.tabs.len() - 1
            } else {
                self.active - 1
            };
        }
        self.active
    }

    pub fn close_tab(&mut self, idx: usize) -> CloseTabResult {
        if self.tabs.len() <= 1 {
            return CloseTabResult::LastTabCloseWindow;
        }
        if self.tabs.get(idx).map(|t| t.pinned).unwrap_or(false) {
            return CloseTabResult::PinnedBlocked;
        }
        if idx >= self.tabs.len() {
            return CloseTabResult::Switched(self.active);
        }
        self.tabs.remove(idx);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if idx < self.active {
            self.active -= 1;
        }
        CloseTabResult::Switched(self.active)
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize) {
        let keep_id = self.tabs.get(keep_idx).map(|t| t.id);
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        self.tabs
            .retain(|t| t.pinned || Some(t.id) == keep_id);
        if self.tabs.is_empty() {
            self.active = 0;
            return;
        }
        if let Some(pos) = active_id.and_then(|id| self.tabs.iter().position(|t| t.id == id)) {
            self.active = pos;
        } else if let Some(pos) = keep_id.and_then(|id| self.tabs.iter().position(|t| t.id == id)) {
            self.active = pos;
        } else {
            self.active = 0;
        }
    }

    pub fn toggle_pin(&mut self, idx: usize) -> Option<bool> {
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        let new_pinned = {
            let tab = self.tabs.get_mut(idx)?;
            tab.pinned = !tab.pinned;
            tab.pinned
        };

        // Keep all pinned tabs grouped to the left while preserving relative order.
        let mut pinned_tabs = Vec::new();
        let mut normal_tabs = Vec::new();
        for tab in self.tabs.drain(..) {
            if tab.pinned {
                pinned_tabs.push(tab);
            } else {
                normal_tabs.push(tab);
            }
        }
        pinned_tabs.extend(normal_tabs);
        self.tabs = pinned_tabs;

        if let Some(pos) = active_id.and_then(|id| self.tabs.iter().position(|t| t.id == id)) {
            self.active = pos;
        } else {
            self.active = 0;
        }
        Some(new_pinned)
    }

    pub fn pinned_locations(&self) -> Vec<PaneLocation> {
        self.tabs
            .iter()
            .filter(|t| t.pinned)
            .map(|t| t.snapshot.location.clone())
            .collect()
    }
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
        let dir = std::env::temp_dir().join(format!("gulf-files-tabs-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn tab_lifecycle_open_cycle_close_and_pin_reordering() {
        let mut mgr = TabManager::new(PaneLocation::Directory(PathBuf::from("/tmp/a")), vec![], false);
        assert_eq!(mgr.len(), 1);
        assert!(!mgr.should_show_strip());
        assert_eq!(mgr.close_tab(0), CloseTabResult::LastTabCloseWindow);

        let b_idx = mgr.open_tab(PaneLocation::Directory(PathBuf::from("/tmp/b")), true);
        let c_idx = mgr.open_tab(PaneLocation::Directory(PathBuf::from("/tmp/c")), false);
        assert_eq!(b_idx, 1);
        assert_eq!(c_idx, 2);
        assert!(mgr.should_show_strip());
        assert_eq!(mgr.active_index(), 2);

        assert_eq!(mgr.cycle_next(), 0);
        assert_eq!(mgr.cycle_prev(), 2);

        // Pin tab c (index 2): it should move to index 0 while staying active.
        assert_eq!(mgr.toggle_pin(2), Some(true));
        assert_eq!(mgr.active_index(), 0);
        assert_eq!(
            mgr.active_tab().map(|t| &t.snapshot.location),
            Some(&PaneLocation::Directory(PathBuf::from("/tmp/c")))
        );
        assert_eq!(mgr.close_tab(0), CloseTabResult::PinnedBlocked);

        // Close tab b (now index 2)
        assert_eq!(mgr.close_tab(2), CloseTabResult::Switched(0));
        assert_eq!(mgr.len(), 2);

        // Unpin tab c (index 0): no pinned tabs remain, relative order [c, a] keeps c active at 0.
        assert_eq!(mgr.toggle_pin(0), Some(false));
        assert_eq!(mgr.active_index(), 0);
        assert_eq!(
            mgr.active_tab().map(|t| &t.snapshot.location),
            Some(&PaneLocation::Directory(PathBuf::from("/tmp/c")))
        );
        assert_eq!(mgr.pinned_locations(), Vec::<PaneLocation>::new());
    }

    #[test]
    fn pinned_tabs_persist_roundtrip_and_skip_missing_dirs() {
        let dir = temp_dir("persist");
        let existing = dir.join("Projects");
        fs::create_dir_all(&existing).expect("create Projects");
        let file = dir.join("files-pinned-tabs.json");

        let to_save = vec![
            PaneLocation::Recent,
            PaneLocation::Directory(existing.clone()),
            PaneLocation::Tag(TagColor::Work),
            PaneLocation::Trash,
        ];
        save_pinned_locations_to(&file, &to_save).expect("save pinned");
        let loaded = load_pinned_locations_from(&file);
        assert_eq!(loaded, to_save);

        // Inject a missing directory and ensure it is skipped gracefully on load.
        let missing_json = format!(
            r#"{{ "pinned": ["@recent", "{}", "{}"] }}"#,
            existing.display(),
            dir.join("DoesNotExist").display()
        );
        fs::write(&file, missing_json).expect("write missing json");
        let filtered = load_pinned_locations_from(&file);
        assert_eq!(
            filtered,
            vec![PaneLocation::Recent, PaneLocation::Directory(existing)]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_with_pinned_and_explicit_cli_target() {
        let p1 = PaneLocation::Directory(PathBuf::from("/tmp/p1"));
        let p2 = PaneLocation::Directory(PathBuf::from("/tmp/p2"));
        let cli = PaneLocation::Directory(PathBuf::from("/tmp/cli"));

        let mgr_default = TabManager::new(cli.clone(), vec![p1.clone(), p2.clone()], false);
        assert_eq!(mgr_default.len(), 2);
        assert_eq!(mgr_default.active_index(), 0);
        assert!(mgr_default.should_show_strip());

        let mgr_cli = TabManager::new(cli.clone(), vec![p1.clone(), p2.clone()], true);
        assert_eq!(mgr_cli.len(), 3);
        assert_eq!(mgr_cli.active_index(), 2);

        let mgr_match = TabManager::new(p2.clone(), vec![p1, p2], true);
        assert_eq!(mgr_match.len(), 2);
        assert_eq!(mgr_match.active_index(), 1);
    }
}
