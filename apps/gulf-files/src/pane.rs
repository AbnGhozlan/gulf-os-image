//! Reusable self-contained `FilePane` supporting Grid/List views with clickable
//! column headers, sorting, cohesive vector icons, async `128×128` thumbnails,
//! virtual `Recent` view, `Ctrl+A` multi-select, and Dual-Pane context menus.

use crate::fs_ops::{
    ensure_dir_exists, ensure_trash_dirs_in, format_modified, format_size, is_archive, list_trash,
    spawn_bg, trash_root,
};
use crate::icons::{classify_icon, file_type_label, icon_image};
use crate::quick_look::{decode_scaled_image, is_image_ext};
use crate::recent::{collect_default_recent_entries, format_relative_time, now_unix_secs};
use crate::tags::{home_dir, TagColor, TagStore};
use gtk4::prelude::*;
use gtk4::{
    gdk, pango, Align, Box as GtkBox, Button, ContentFit, Entry, FlowBox, GestureClick, Image,
    Label, Orientation, Overflow, Picture, Popover, ScrolledWindow, SelectionMode,
};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering as CmpOrdering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const THUMB_SIZE_PX: i32 = 128;
const LIST_COL_TYPE_W: i32 = 124;
const LIST_COL_SIZE_W: i32 = 86;
const LIST_COL_MOD_W: i32 = 134;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneLocation {
    Recent,
    Directory(PathBuf),
    Trash,
    Tag(TagColor),
}

impl PaneLocation {
    pub fn as_dir(&self) -> Option<&Path> {
        match self {
            PaneLocation::Directory(p) => Some(p.as_path()),
            _ => None,
        }
    }

    pub fn display_input(&self) -> String {
        match self {
            PaneLocation::Recent => "@recent".to_string(),
            PaneLocation::Directory(p) => p.to_string_lossy().to_string(),
            PaneLocation::Trash => "@trash".to_string(),
            PaneLocation::Tag(tag) => format!("@tag:{}", tag.id()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Modified,
    Kind,
    Size,
}

impl SortColumn {
    pub const ALL: [SortColumn; 4] = [
        SortColumn::Name,
        SortColumn::Modified,
        SortColumn::Kind,
        SortColumn::Size,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            SortColumn::Name => "Name",
            SortColumn::Modified => "Modified",
            SortColumn::Kind => "Type",
            SortColumn::Size => "Size",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    pub const fn toggle(self) -> Self {
        match self {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        }
    }

    pub const fn arrow(self) -> &'static str {
        match self {
            SortDirection::Asc => "▲",
            SortDirection::Desc => "▼",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub type_label: String,
    pub recent_timestamp: Option<u64>,
    pub parent_name: Option<String>,
    pub trash_name: Option<String>,
    pub original_path: Option<PathBuf>,
}

fn modified_epoch(entry: &FileEntry) -> u64 {
    if let Some(ts) = entry.recent_timestamp {
        return ts;
    }
    entry
        .modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Sorts file entries deterministically by column and direction.
pub fn sort_entries(
    entries: &mut [FileEntry],
    col: SortColumn,
    dir: SortDirection,
    folders_first: bool,
) {
    entries.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir {
            return b.is_dir.cmp(&a.is_dir);
        }
        let ord = match col {
            SortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortColumn::Modified => modified_epoch(a)
                .cmp(&modified_epoch(b))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            SortColumn::Kind => a
                .type_label
                .to_lowercase()
                .cmp(&b.type_label.to_lowercase())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            SortColumn::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
        };
        match dir {
            SortDirection::Asc => ord,
            SortDirection::Desc => ord.reverse(),
        }
        .then_with(|| {
            if ord == CmpOrdering::Equal {
                a.name.cmp(&b.name)
            } else {
                CmpOrdering::Equal
            }
        })
    });
}

pub enum PaneAction {
    OpenExternal(PathBuf),
    QuickLook(PathBuf),
    CopyToOtherPane(Vec<PathBuf>),
    MoveToOtherPane(Vec<PathBuf>),
    PinToShelf(Vec<PathBuf>),
    CopyClipboard(Vec<PathBuf>),
    CutClipboard(Vec<PathBuf>),
    PasteClipboard,
    Rename(PathBuf),
    Trash(Vec<PathBuf>),
    #[allow(dead_code)]
    PermanentDelete(Vec<PathBuf>),
    RestoreTrash(String),
    DeleteTrashForever(String),
    EmptyTrash,
    SmartExtract(PathBuf),
    OpenTerminal(PathBuf),
    OpenContainingFolder(PathBuf),
    Properties(PathBuf),
    NewFolder,
    ToggleTag(PathBuf, TagColor),
    BookmarkAlias(PathBuf),
    ResolvePathInput(String),
    EntriesUpdated,
}

pub struct PaneCallbacks {
    pub on_focus: Rc<dyn Fn()>,
    pub on_navigate: Rc<dyn Fn(&PaneLocation)>,
    pub on_action: Rc<dyn Fn(PaneAction)>,
    pub is_dual_pane: Rc<dyn Fn() -> bool>,
    pub tag_store: Rc<RefCell<TagStore>>,
}

fn ensure_location_exists(loc: &PaneLocation) {
    match loc {
        PaneLocation::Directory(dir) => {
            let home = home_dir();
            for name in crate::fs_ops::STANDARD_USER_DIRS {
                if dir == &home.join(name) {
                    let _ = ensure_dir_exists(dir);
                    break;
                }
            }
        }
        PaneLocation::Trash => {
            let _ = ensure_trash_dirs_in(&trash_root());
        }
        PaneLocation::Recent | PaneLocation::Tag(_) => {}
    }
}

fn load_entries_sync(
    loc: &PaneLocation,
    show_hidden: bool,
    filter: &str,
    tags: &TagStore,
) -> Vec<FileEntry> {
    let filter_lc = filter.trim().to_ascii_lowercase();
    let mut out = Vec::new();

    match loc {
        PaneLocation::Recent => return Vec::new(),
        PaneLocation::Directory(dir) => {
            let Ok(read_dir) = fs::read_dir(dir) else {
                return Vec::new();
            };
            for item in read_dir.flatten() {
                let path = item.path();
                let name = item.file_name().to_string_lossy().to_string();
                if !show_hidden && name.starts_with('.') {
                    continue;
                }
                if !filter_lc.is_empty() && !name.to_ascii_lowercase().contains(&filter_lc) {
                    continue;
                }
                let meta = fs::metadata(&path).ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = meta.as_ref().and_then(|m| m.modified().ok());
                let type_label = file_type_label(&path, is_dir);
                out.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    size,
                    modified,
                    type_label,
                    recent_timestamp: None,
                    parent_name: None,
                    trash_name: None,
                    original_path: None,
                });
            }
        }
        PaneLocation::Trash => {
            for item in list_trash() {
                let display_name = item
                    .original_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&item.trash_name)
                    .to_string();
                if !filter_lc.is_empty() && !display_name.to_ascii_lowercase().contains(&filter_lc)
                {
                    continue;
                }
                let meta = fs::metadata(&item.trashed_path).ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = meta.as_ref().and_then(|m| m.modified().ok());
                let type_label = file_type_label(&item.original_path, is_dir);
                out.push(FileEntry {
                    name: display_name,
                    path: item.trashed_path,
                    is_dir,
                    size,
                    modified,
                    type_label,
                    recent_timestamp: None,
                    parent_name: None,
                    trash_name: Some(item.trash_name),
                    original_path: Some(item.original_path),
                });
            }
        }
        PaneLocation::Tag(tag) => {
            for path in tags.paths_for_tag(*tag) {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("item")
                    .to_string();
                if !filter_lc.is_empty() && !name.to_ascii_lowercase().contains(&filter_lc) {
                    continue;
                }
                let meta = fs::metadata(&path).ok();
                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified = meta.as_ref().and_then(|m| m.modified().ok());
                let type_label = file_type_label(&path, is_dir);
                out.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    size,
                    modified,
                    type_label,
                    recent_timestamp: None,
                    parent_name: None,
                    trash_name: None,
                    original_path: None,
                });
            }
        }
    }
    out
}

fn make_tag_dots(tags: &[TagColor]) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.set_valign(Align::Center);
    row.set_hexpand(false);
    for t in tags {
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("tag-dot");
        dot.add_css_class(t.dot_class());
        row.append(&dot);
    }
    row
}

fn make_column_header_button(
    col: SortColumn,
    width: Option<i32>,
    align: Align,
    xalign: f32,
) -> (Button, Label) {
    let btn = Button::new();
    btn.add_css_class("list-col-hdr");
    btn.set_focusable(false);
    if let Some(w) = width {
        btn.set_size_request(w, -1);
        btn.set_hexpand(false);
        btn.set_halign(align);
    } else {
        btn.set_hexpand(true);
        btn.set_halign(Align::Fill);
    }
    let lbl = Label::new(Some(col.label()));
    lbl.set_halign(align);
    lbl.set_xalign(xalign);
    lbl.set_hexpand(width.is_none());
    btn.set_child(Some(&lbl));
    (btn, lbl)
}

struct PaneState {
    location: PaneLocation,
    back_stack: Vec<PaneLocation>,
    forward_stack: Vec<PaneLocation>,
    show_hidden: bool,
    filter: String,
    view_mode: ViewMode,
    sort_col: SortColumn,
    sort_dir: SortDirection,
    entries: Vec<FileEntry>,
    selected: HashSet<PathBuf>,
    item_buttons: Vec<(PathBuf, Button)>,
    path_edit_mode: bool,
    active_popover: Option<Popover>,
}

#[derive(Clone)]
pub struct FilePane {
    root: GtkBox,
    header: GtkBox,
    breadcrumb_bar: GtkBox,
    path_entry: Entry,
    count_pill: Label,
    list_header_bar: GtkBox,
    col_labels: Rc<Vec<(SortColumn, Label)>>,
    content_box: GtkBox,
    scroller: ScrolledWindow,
    state: Rc<RefCell<PaneState>>,
    callbacks: Rc<PaneCallbacks>,
    thumb_gen: Arc<AtomicU64>,
    recent_gen: Arc<AtomicU64>,
    is_active_ui: Rc<Cell<bool>>,
}

impl FilePane {
    pub fn new(initial: PaneLocation, callbacks: PaneCallbacks) -> Self {
        let callbacks = Rc::new(callbacks);
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("pane-container");
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_overflow(Overflow::Hidden);

        // Dual-pane mini header (hidden in single-pane mode to avoid duplicate breadcrumb row)
        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.add_css_class("pane-header");
        header.set_valign(Align::Center);
        header.set_visible(false);

        let breadcrumb_bar = GtkBox::new(Orientation::Horizontal, 2);
        breadcrumb_bar.add_css_class("breadcrumb-bar");
        breadcrumb_bar.set_hexpand(true);
        breadcrumb_bar.set_halign(Align::Start);

        let path_entry = Entry::new();
        path_entry.add_css_class("path-entry");
        path_entry.set_hexpand(true);
        path_entry.set_placeholder_text(Some("Enter path or @alias (e.g. @recent, @dl, @trash)"));
        path_entry.set_visible(false);

        let count_pill = Label::new(Some("0 items"));
        count_pill.add_css_class("pane-count-pill");
        count_pill.set_valign(Align::Center);

        header.append(&breadcrumb_bar);
        header.append(&path_entry);
        header.append(&count_pill);

        // Sticky clickable column header bar (visible strictly in List View)
        let list_header_bar = GtkBox::new(Orientation::Horizontal, 10);
        list_header_bar.add_css_class("list-header-bar");
        list_header_bar.set_hexpand(true);
        list_header_bar.set_visible(false);

        let icon_spacer = GtkBox::new(Orientation::Horizontal, 0);
        icon_spacer.set_size_request(22, -1);
        icon_spacer.set_hexpand(false);

        let (name_hdr, name_lbl) =
            make_column_header_button(SortColumn::Name, None, Align::Start, 0.0);
        let (type_hdr, type_lbl) =
            make_column_header_button(SortColumn::Kind, Some(LIST_COL_TYPE_W), Align::Start, 0.0);
        let (size_hdr, size_lbl) =
            make_column_header_button(SortColumn::Size, Some(LIST_COL_SIZE_W), Align::End, 1.0);
        let (mod_hdr, mod_lbl) =
            make_column_header_button(SortColumn::Modified, Some(LIST_COL_MOD_W), Align::End, 1.0);

        list_header_bar.append(&icon_spacer);
        list_header_bar.append(&name_hdr);
        list_header_bar.append(&type_hdr);
        list_header_bar.append(&size_hdr);
        list_header_bar.append(&mod_hdr);

        let col_labels = Rc::new(vec![
            (SortColumn::Name, name_lbl),
            (SortColumn::Kind, type_lbl),
            (SortColumn::Size, size_lbl),
            (SortColumn::Modified, mod_lbl),
        ]);

        // Scrollable file view
        let scroller = gulf_ui::page_scroll();
        scroller.set_vexpand(true);
        scroller.set_hexpand(true);

        let content_box = GtkBox::new(Orientation::Vertical, 6);
        content_box.set_margin_top(10);
        content_box.set_margin_bottom(18);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);
        content_box.set_vexpand(true);
        content_box.set_hexpand(true);
        scroller.set_child(Some(&content_box));

        root.append(&header);
        root.append(&list_header_bar);
        root.append(&scroller);

        let pane = Self {
            root,
            header,
            breadcrumb_bar,
            path_entry,
            count_pill,
            list_header_bar,
            col_labels,
            content_box,
            scroller,
            state: Rc::new(RefCell::new(PaneState {
                location: initial,
                back_stack: Vec::new(),
                forward_stack: Vec::new(),
                show_hidden: false,
                filter: String::new(),
                view_mode: ViewMode::Grid,
                sort_col: SortColumn::Name,
                sort_dir: SortDirection::Asc,
                entries: Vec::new(),
                selected: HashSet::new(),
                item_buttons: Vec::new(),
                path_edit_mode: false,
                active_popover: None,
            })),
            callbacks,
            thumb_gen: Arc::new(AtomicU64::new(0)),
            recent_gen: Arc::new(AtomicU64::new(0)),
            is_active_ui: Rc::new(Cell::new(false)),
        };

        // Wire clickable sort column headers
        for (btn, col) in [
            (name_hdr, SortColumn::Name),
            (type_hdr, SortColumn::Kind),
            (size_hdr, SortColumn::Size),
            (mod_hdr, SortColumn::Modified),
        ] {
            let p_c = pane.clone();
            btn.connect_clicked(move |_| {
                p_c.toggle_sort(col);
            });
        }

        // Focus pane on click anywhere
        {
            let focus_cb = pane.callbacks.on_focus.clone();
            let click = GestureClick::new();
            click.set_button(0);
            click.set_propagation_phase(gtk4::PropagationPhase::Capture);
            click.connect_pressed(move |_, _, _, _| {
                focus_cb();
            });
            pane.root.add_controller(click);
        }

        // Double-click empty space to go up; right-click empty space for menu
        {
            let pane_dbl = pane.clone();
            let bg_click = GestureClick::new();
            bg_click.set_button(1);
            bg_click.connect_pressed(move |_, n_press, x, y| {
                if let Some(picked) = pane_dbl.scroller.pick(x, y, gtk4::PickFlags::DEFAULT) {
                    if picked.ancestor(Button::static_type()).is_some()
                        || picked.ancestor(Entry::static_type()).is_some()
                    {
                        return;
                    }
                }
                if n_press == 2 {
                    pane_dbl.go_up();
                } else if n_press == 1 {
                    pane_dbl.clear_selection();
                }
            });
            pane.scroller.add_controller(bg_click);

            let pane_ctx = pane.clone();
            let bg_rclick = GestureClick::new();
            bg_rclick.set_button(3);
            bg_rclick.connect_pressed(move |_, _, x, y| {
                if let Some(picked) = pane_ctx.scroller.pick(x, y, gtk4::PickFlags::DEFAULT) {
                    if picked.ancestor(Button::static_type()).is_some() {
                        return;
                    }
                }
                pane_ctx.show_empty_context_menu(x, y);
            });
            pane.scroller.add_controller(bg_rclick);
        }

        // Dual-pane path / @alias entry submit
        {
            let pane_c = pane.clone();
            pane.path_entry.connect_activate(move |entry| {
                let text = entry.text().to_string();
                pane_c.set_path_edit_mode(false);
                (pane_c.callbacks.on_action)(PaneAction::ResolvePathInput(text));
            });
        }

        // Initialize column header labels without firing callbacks before parent slots are wired.
        pane.update_sort_headers();
        pane
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }

    pub fn set_show_header(&self, show: bool) {
        self.header.set_visible(show);
    }

    pub fn set_active_highlight(&self, active: bool) {
        self.is_active_ui.set(active);
        gulf_ui::set_css_flag(&self.root, "active-pane", active);
    }

    pub fn location(&self) -> PaneLocation {
        self.state.borrow().location.clone()
    }

    pub fn current_dir(&self) -> Option<PathBuf> {
        self.state.borrow().location.as_dir().map(Path::to_path_buf)
    }

    pub fn entry_count(&self) -> usize {
        self.state.borrow().entries.len()
    }

    pub fn can_go_back(&self) -> bool {
        !self.state.borrow().back_stack.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.state.borrow().forward_stack.is_empty()
    }

    pub fn can_go_up(&self) -> bool {
        match &self.state.borrow().location {
            PaneLocation::Directory(p) => p.parent().is_some(),
            _ => false,
        }
    }

    pub fn view_mode(&self) -> ViewMode {
        self.state.borrow().view_mode
    }

    pub fn show_hidden(&self) -> bool {
        self.state.borrow().show_hidden
    }

    pub fn sort_state(&self) -> (SortColumn, SortDirection) {
        let st = self.state.borrow();
        (st.sort_col, st.sort_dir)
    }

    pub fn toggle_sort(&self, col: SortColumn) {
        {
            let mut st = self.state.borrow_mut();
            if st.sort_col == col {
                st.sort_dir = st.sort_dir.toggle();
            } else {
                st.sort_col = col;
                st.sort_dir = match col {
                    SortColumn::Modified | SortColumn::Size => SortDirection::Desc,
                    SortColumn::Name | SortColumn::Kind => SortDirection::Asc,
                };
            }
            let folders_first = st.location != PaneLocation::Recent;
            let (c, d) = (st.sort_col, st.sort_dir);
            sort_entries(&mut st.entries, c, d, folders_first);
        }
        self.update_sort_headers();
        self.rebuild_items();
    }

    fn update_sort_headers(&self) {
        let (active_col, active_dir) = self.sort_state();
        for (col, lbl) in self.col_labels.iter() {
            if *col == active_col {
                lbl.set_text(&format!("{} {}", col.label(), active_dir.arrow()));
                lbl.add_css_class("active-sort-col");
            } else {
                lbl.set_text(col.label());
                lbl.remove_css_class("active-sort-col");
            }
        }
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        let st = self.state.borrow();
        st.entries
            .iter()
            .filter(|e| st.selected.contains(&e.path))
            .map(|e| e.path.clone())
            .collect()
    }

    pub fn selected_entry(&self) -> Option<FileEntry> {
        let st = self.state.borrow();
        st.entries
            .iter()
            .find(|e| st.selected.contains(&e.path))
            .cloned()
    }

    pub fn select_all(&self) {
        let mut st = self.state.borrow_mut();
        st.selected = st.entries.iter().map(|e| e.path.clone()).collect();
        for (p, btn) in &st.item_buttons {
            gulf_ui::set_css_flag(btn, "selected", st.selected.contains(p));
        }
    }

    pub fn select_single_path(&self, target: &Path) {
        self.select_path(target, false);
    }

    pub fn is_path_entry_focused(&self) -> bool {
        self.state.borrow().path_edit_mode && WidgetExt::is_visible(&self.path_entry)
    }

    pub fn set_path_edit_mode(&self, edit: bool) {
        let display = {
            let mut st = self.state.borrow_mut();
            st.path_edit_mode = edit;
            st.location.display_input()
        };
        self.breadcrumb_bar.set_visible(!edit);
        self.path_entry.set_visible(edit);
        if edit {
            self.path_entry.set_text(&display);
            self.path_entry.grab_focus();
            self.path_entry.select_region(0, -1);
        }
    }

    pub fn set_filter(&self, filter: &str) {
        self.state.borrow_mut().filter = filter.to_string();
        self.refresh();
    }

    pub fn set_show_hidden(&self, show: bool) {
        self.state.borrow_mut().show_hidden = show;
        self.refresh();
    }

    pub fn set_view_mode(&self, mode: ViewMode) {
        self.state.borrow_mut().view_mode = mode;
        self.rebuild_items();
    }

    pub fn navigate_to(&self, target: PaneLocation) {
        ensure_location_exists(&target);
        let changed = {
            let mut st = self.state.borrow_mut();
            if st.location == target {
                false
            } else {
                let prev = std::mem::replace(&mut st.location, target.clone());
                st.back_stack.push(prev);
                st.forward_stack.clear();
                st.selected.clear();
                true
            }
        };
        if changed {
            self.set_path_edit_mode(false);
            self.refresh();
            (self.callbacks.on_navigate)(&target);
        }
    }

    pub fn go_back(&self) {
        let target = {
            let mut st = self.state.borrow_mut();
            let Some(prev) = st.back_stack.pop() else {
                return;
            };
            let current = std::mem::replace(&mut st.location, prev.clone());
            st.forward_stack.push(current);
            st.selected.clear();
            prev
        };
        ensure_location_exists(&target);
        self.set_path_edit_mode(false);
        self.refresh();
        (self.callbacks.on_navigate)(&target);
    }

    pub fn go_forward(&self) {
        let target = {
            let mut st = self.state.borrow_mut();
            let Some(next) = st.forward_stack.pop() else {
                return;
            };
            let current = std::mem::replace(&mut st.location, next.clone());
            st.back_stack.push(current);
            st.selected.clear();
            next
        };
        ensure_location_exists(&target);
        self.set_path_edit_mode(false);
        self.refresh();
        (self.callbacks.on_navigate)(&target);
    }

    pub fn go_up(&self) {
        let parent = {
            let st = self.state.borrow();
            match &st.location {
                PaneLocation::Directory(p) => p.parent().map(Path::to_path_buf),
                _ => None,
            }
        };
        if let Some(p) = parent {
            self.navigate_to(PaneLocation::Directory(p));
        }
    }

    pub fn clear_selection(&self) {
        let mut st = self.state.borrow_mut();
        st.selected.clear();
        for (_, btn) in &st.item_buttons {
            btn.remove_css_class("selected");
        }
    }

    fn close_active_popover(&self) {
        let old_pop = { self.state.borrow_mut().active_popover.take() };
        if let Some(pop) = old_pop {
            pop.popdown();
            pop.unparent();
        }
    }

    pub fn refresh(&self) {
        self.close_active_popover();
        let (loc, show_hidden, filter, sort_col, sort_dir) = {
            let st = self.state.borrow();
            (
                st.location.clone(),
                st.show_hidden,
                st.filter.clone(),
                st.sort_col,
                st.sort_dir,
            )
        };
        ensure_location_exists(&loc);
        self.rebuild_breadcrumbs();

        if loc == PaneLocation::Recent {
            let gen = self.recent_gen.fetch_add(1, Ordering::AcqRel) + 1;
            let filter_lc = filter.trim().to_ascii_lowercase();
            let pane_c = self.clone();
            let gen_guard = self.recent_gen.clone();
            self.count_pill.set_text("Loading…");
            spawn_bg(
                move || {
                    let raw = collect_default_recent_entries();
                    let mut out = Vec::with_capacity(raw.len());
                    for item in raw {
                        if !filter_lc.is_empty()
                            && !item.name.to_ascii_lowercase().contains(&filter_lc)
                        {
                            continue;
                        }
                        let type_label = file_type_label(&item.path, false);
                        out.push(FileEntry {
                            name: item.name,
                            path: item.path,
                            is_dir: false,
                            size: item.size,
                            modified: item.modified,
                            type_label,
                            recent_timestamp: Some(item.timestamp_unix),
                            parent_name: Some(item.parent_name),
                            trash_name: None,
                            original_path: None,
                        });
                    }
                    out
                },
                move |mut entries| {
                    if gen_guard.load(Ordering::Acquire) != gen {
                        return;
                    }
                    let (sc, sd) = pane_c.sort_state();
                    if sc != SortColumn::Name || sd != SortDirection::Asc {
                        sort_entries(&mut entries, sc, sd, false);
                    }
                    {
                        let mut st = pane_c.state.borrow_mut();
                        if st.location != PaneLocation::Recent {
                            return;
                        }
                        let valid: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
                        st.selected.retain(|p| valid.contains(p));
                        st.entries = entries;
                    }
                    pane_c.update_sort_headers();
                    pane_c.rebuild_items();
                    (pane_c.callbacks.on_action)(PaneAction::EntriesUpdated);
                },
            );
            return;
        }

        // Cancel any in-flight Recent scan when switching away
        self.recent_gen.fetch_add(1, Ordering::AcqRel);

        let mut entries = {
            let tags = self.callbacks.tag_store.borrow();
            load_entries_sync(&loc, show_hidden, &filter, &tags)
        };
        sort_entries(&mut entries, sort_col, sort_dir, true);
        {
            let mut st = self.state.borrow_mut();
            let valid: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
            st.selected.retain(|p| valid.contains(p));
            st.entries = entries;
        }
        self.update_sort_headers();
        self.rebuild_items();
        (self.callbacks.on_action)(PaneAction::EntriesUpdated);
    }

    fn rebuild_breadcrumbs(&self) {
        while let Some(child) = self.breadcrumb_bar.first_child() {
            self.breadcrumb_bar.remove(&child);
        }

        let loc = self.location();
        match loc {
            PaneLocation::Recent => {
                let lbl = Label::new(Some("Recent"));
                lbl.add_css_class("crumb-btn");
                lbl.add_css_class("crumb-current");
                self.breadcrumb_bar.append(&lbl);
            }
            PaneLocation::Trash => {
                let lbl = Label::new(Some("Trash"));
                lbl.add_css_class("crumb-btn");
                lbl.add_css_class("crumb-current");
                self.breadcrumb_bar.append(&lbl);
            }
            PaneLocation::Tag(tag) => {
                let wrap = GtkBox::new(Orientation::Horizontal, 6);
                let dot = GtkBox::new(Orientation::Horizontal, 0);
                dot.add_css_class("tag-dot");
                dot.add_css_class(tag.dot_class());
                dot.set_valign(Align::Center);
                let lbl = Label::new(Some(&format!("Tag: {}", tag.label())));
                lbl.add_css_class("file-name-label");
                wrap.append(&dot);
                wrap.append(&lbl);
                self.breadcrumb_bar.append(&wrap);
            }
            PaneLocation::Directory(dir) => {
                let home = home_dir();
                let mut segments: Vec<(String, PathBuf)> = Vec::new();
                if let Ok(rel) = dir.strip_prefix(&home) {
                    segments.push(("Home".to_string(), home.clone()));
                    let mut cur = home.clone();
                    for comp in rel.components() {
                        cur.push(comp.as_os_str());
                        segments.push((comp.as_os_str().to_string_lossy().to_string(), cur.clone()));
                    }
                } else {
                    segments.push(("/".to_string(), PathBuf::from("/")));
                    let mut cur = PathBuf::from("/");
                    for comp in dir.components() {
                        let s = comp.as_os_str().to_string_lossy();
                        if s == "/" {
                            continue;
                        }
                        cur.push(comp.as_os_str());
                        segments.push((s.to_string(), cur.clone()));
                    }
                }

                let start_idx = segments.len().saturating_sub(5);
                if start_idx > 0 {
                    let dots = Label::new(Some("…"));
                    dots.add_css_class("crumb-sep");
                    self.breadcrumb_bar.append(&dots);
                    let sep = Label::new(Some("›"));
                    sep.add_css_class("crumb-sep");
                    self.breadcrumb_bar.append(&sep);
                }

                for (idx, (label, path)) in segments.iter().enumerate().skip(start_idx) {
                    let is_last = idx + 1 == segments.len();
                    let btn = Button::with_label(label);
                    btn.add_css_class("crumb-btn");
                    if is_last {
                        btn.add_css_class("crumb-current");
                    }
                    let pane_c = self.clone();
                    let target = path.clone();
                    btn.connect_clicked(move |_| {
                        pane_c.navigate_to(PaneLocation::Directory(target.clone()));
                    });
                    self.breadcrumb_bar.append(&btn);
                    if !is_last {
                        let sep = Label::new(Some("›"));
                        sep.add_css_class("crumb-sep");
                        self.breadcrumb_bar.append(&sep);
                    }
                }
            }
        }
    }

    fn rebuild_items(&self) {
        self.close_active_popover();
        while let Some(child) = self.content_box.first_child() {
            self.content_box.remove(&child);
        }

        let gen = self.thumb_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let (entries, view_mode, selected, loc) = {
            let mut st = self.state.borrow_mut();
            st.item_buttons.clear();
            (
                st.entries.clone(),
                st.view_mode,
                st.selected.clone(),
                st.location.clone(),
            )
        };

        let n = entries.len();
        self.count_pill.set_text(&if n == 1 {
            "1 item".to_string()
        } else {
            format!("{} items", n)
        });

        self.list_header_bar
            .set_visible(view_mode == ViewMode::List && !entries.is_empty());

        if entries.is_empty() {
            let empty = GtkBox::new(Orientation::Vertical, 6);
            empty.set_halign(Align::Center);
            empty.set_valign(Align::Center);
            empty.set_vexpand(true);
            empty.set_margin_top(64);

            let icon = Image::from_icon_name(match loc {
                PaneLocation::Recent => "document-open-recent-symbolic",
                PaneLocation::Trash => "user-trash-symbolic",
                PaneLocation::Tag(_) => "starred-symbolic",
                PaneLocation::Directory(_) => "folder-open-symbolic",
            });
            icon.set_pixel_size(44);

            let title = Label::new(Some(match loc {
                PaneLocation::Recent => "No recent files yet",
                PaneLocation::Trash => "Trash is empty",
                PaneLocation::Tag(_) => "No items with this tag",
                PaneLocation::Directory(_) => "This folder is empty",
            }));
            title.add_css_class("empty-state-title");

            let sub = Label::new(Some(match loc {
                PaneLocation::Recent => {
                    "Files you open or modify in your folders will appear here."
                }
                PaneLocation::Trash => "Deleted items will show up here for easy recovery.",
                PaneLocation::Tag(_) => "Right-click any file or folder to assign a color tag.",
                PaneLocation::Directory(_) => "Double-click empty space to go up a folder.",
            }));
            sub.add_css_class("empty-state-sub");

            empty.append(&icon);
            empty.append(&title);
            empty.append(&sub);
            self.content_box.append(&empty);
            return;
        }

        let now_ts = now_unix_secs();
        let is_recent = loc == PaneLocation::Recent;
        let mut new_buttons = Vec::with_capacity(entries.len());
        let mut thumb_jobs: Vec<(PathBuf, Picture, Image)> = Vec::new();

        match view_mode {
            ViewMode::Grid => {
                let flow = FlowBox::new();
                flow.set_selection_mode(SelectionMode::None);
                flow.set_row_spacing(10);
                flow.set_column_spacing(10);
                flow.set_homogeneous(false);
                flow.set_min_children_per_line(1);
                flow.set_max_children_per_line(16);
                flow.set_halign(Align::Fill);
                flow.set_valign(Align::Start);

                for entry in &entries {
                    let tags = self.callbacks.tag_store.borrow().tags_for(&entry.path);
                    let btn = Button::new();
                    btn.add_css_class("file-grid-tile");
                    btn.set_size_request(128, 124);
                    btn.set_halign(Align::Center);
                    btn.set_valign(Align::Start);
                    btn.set_focusable(false);
                    if selected.contains(&entry.path) {
                        btn.add_css_class("selected");
                    }

                    let tile = GtkBox::new(Orientation::Vertical, 6);
                    tile.set_halign(Align::Center);
                    tile.set_valign(Align::Center);
                    tile.set_hexpand(true);

                    let icon_frame = GtkBox::new(Orientation::Vertical, 0);
                    icon_frame.set_halign(Align::Center);
                    icon_frame.set_valign(Align::Center);
                    icon_frame.set_size_request(56, 56);
                    icon_frame.set_overflow(Overflow::Hidden);

                    let kind = classify_icon(&entry.path, entry.is_dir);
                    let fallback_icon = icon_image(kind, 52);
                    fallback_icon.set_halign(Align::Center);
                    fallback_icon.set_valign(Align::Center);
                    fallback_icon.set_vexpand(true);
                    icon_frame.append(&fallback_icon);

                    if !entry.is_dir && is_image_ext(&entry.path) && entry.trash_name.is_none() {
                        icon_frame.add_css_class("file-thumb-frame");
                        let pic = Picture::new();
                        pic.set_content_fit(ContentFit::Cover);
                        pic.set_can_shrink(true);
                        pic.set_size_request(56, 56);
                        pic.set_visible(false);
                        icon_frame.append(&pic);
                        thumb_jobs.push((entry.path.clone(), pic, fallback_icon));
                    }

                    let name_lbl = Label::new(Some(&entry.name));
                    name_lbl.add_css_class("file-name-label");
                    name_lbl.set_wrap(true);
                    name_lbl.set_wrap_mode(pango::WrapMode::WordChar);
                    name_lbl.set_lines(2);
                    name_lbl.set_ellipsize(pango::EllipsizeMode::End);
                    name_lbl.set_justify(gtk4::Justification::Center);
                    name_lbl.set_max_width_chars(14);
                    name_lbl.set_halign(Align::Center);

                    tile.append(&icon_frame);
                    tile.append(&name_lbl);

                    if is_recent {
                        if let Some(ref parent) = entry.parent_name {
                            let pill = Label::new(Some(parent));
                            pill.add_css_class("recent-parent-pill");
                            pill.set_halign(Align::Center);
                            pill.set_ellipsize(pango::EllipsizeMode::End);
                            pill.set_max_width_chars(13);
                            tile.append(&pill);
                        }
                    } else if !tags.is_empty() {
                        let dots = make_tag_dots(&tags);
                        dots.set_halign(Align::Center);
                        tile.append(&dots);
                    }

                    btn.set_child(Some(&tile));
                    if let Some(ref orig) = entry.original_path {
                        btn.set_tooltip_text(Some(&format!("Original: {}", orig.display())));
                    } else if is_recent {
                        let rel = entry
                            .recent_timestamp
                            .map(|ts| format_relative_time(ts, now_ts))
                            .unwrap_or_else(|| "—".to_string());
                        btn.set_tooltip_text(Some(&format!("{}  •  {}", entry.path.display(), rel)));
                    }

                    self.attach_item_gestures(&btn, entry);
                    flow.insert(&btn, -1);
                    new_buttons.push((entry.path.clone(), btn));
                }
                self.content_box.append(&flow);
            }
            ViewMode::List => {
                let list = GtkBox::new(Orientation::Vertical, 2);
                list.set_halign(Align::Fill);
                list.set_hexpand(true);
                list.set_valign(Align::Start);

                for entry in &entries {
                    let tags = self.callbacks.tag_store.borrow().tags_for(&entry.path);
                    let btn = Button::new();
                    btn.add_css_class("file-list-row");
                    btn.set_halign(Align::Fill);
                    btn.set_hexpand(true);
                    btn.set_focusable(false);
                    if selected.contains(&entry.path) {
                        btn.add_css_class("selected");
                    }

                    let row = GtkBox::new(Orientation::Horizontal, 10);
                    row.set_halign(Align::Fill);
                    row.set_hexpand(true);
                    row.set_valign(Align::Center);

                    // Fixed 22×22 icon slot (left-aligned)
                    let icon_frame = GtkBox::new(Orientation::Horizontal, 0);
                    icon_frame.set_size_request(22, 22);
                    icon_frame.set_halign(Align::Start);
                    icon_frame.set_valign(Align::Center);
                    icon_frame.set_hexpand(false);
                    icon_frame.set_overflow(Overflow::Hidden);

                    let kind = classify_icon(&entry.path, entry.is_dir);
                    let fallback_icon = icon_image(kind, 22);
                    fallback_icon.set_halign(Align::Center);
                    fallback_icon.set_valign(Align::Center);
                    fallback_icon.set_hexpand(true);
                    icon_frame.append(&fallback_icon);

                    if !entry.is_dir && is_image_ext(&entry.path) && entry.trash_name.is_none() {
                        icon_frame.add_css_class("file-thumb-frame");
                        let pic = Picture::new();
                        pic.set_content_fit(ContentFit::Cover);
                        pic.set_can_shrink(true);
                        pic.set_size_request(22, 22);
                        pic.set_visible(false);
                        icon_frame.append(&pic);
                        thumb_jobs.push((entry.path.clone(), pic, fallback_icon));
                    }

                    // Strictly left-aligned expanding filename + optional parent pill / tag dots
                    let name_box = GtkBox::new(Orientation::Horizontal, 8);
                    name_box.set_halign(Align::Fill);
                    name_box.set_hexpand(true);
                    name_box.set_valign(Align::Center);

                    let name_lbl = Label::new(Some(&entry.name));
                    name_lbl.add_css_class("file-name-label");
                    name_lbl.set_halign(Align::Fill);
                    name_lbl.set_hexpand(true);
                    name_lbl.set_xalign(0.0);
                    name_lbl.set_ellipsize(pango::EllipsizeMode::End);
                    name_lbl.set_single_line_mode(true);
                    name_box.append(&name_lbl);

                    if is_recent {
                        if let Some(ref parent) = entry.parent_name {
                            let pill = Label::new(Some(parent));
                            pill.add_css_class("recent-parent-pill");
                            pill.set_halign(Align::End);
                            pill.set_hexpand(false);
                            name_box.append(&pill);
                        }
                    }
                    if !tags.is_empty() {
                        name_box.append(&make_tag_dots(&tags));
                    }

                    let type_lbl = Label::new(Some(&entry.type_label));
                    type_lbl.add_css_class("file-meta-label");
                    type_lbl.set_size_request(LIST_COL_TYPE_W, -1);
                    type_lbl.set_halign(Align::Start);
                    type_lbl.set_xalign(0.0);
                    type_lbl.set_hexpand(false);
                    type_lbl.set_ellipsize(pango::EllipsizeMode::End);

                    let size_lbl = Label::new(Some(&if entry.is_dir {
                        "—".to_string()
                    } else {
                        format_size(entry.size)
                    }));
                    size_lbl.add_css_class("file-meta-label");
                    size_lbl.set_size_request(LIST_COL_SIZE_W, -1);
                    size_lbl.set_halign(Align::End);
                    size_lbl.set_xalign(1.0);
                    size_lbl.set_hexpand(false);

                    let mod_text = if is_recent {
                        entry
                            .recent_timestamp
                            .map(|ts| format_relative_time(ts, now_ts))
                            .unwrap_or_else(|| format_modified(entry.modified))
                    } else {
                        format_modified(entry.modified)
                    };
                    let date_lbl = Label::new(Some(&mod_text));
                    date_lbl.add_css_class("file-meta-label");
                    date_lbl.set_size_request(LIST_COL_MOD_W, -1);
                    date_lbl.set_halign(Align::End);
                    date_lbl.set_xalign(1.0);
                    date_lbl.set_hexpand(false);

                    row.append(&icon_frame);
                    row.append(&name_box);
                    row.append(&type_lbl);
                    row.append(&size_lbl);
                    row.append(&date_lbl);
                    btn.set_child(Some(&row));

                    if let Some(ref orig) = entry.original_path {
                        btn.set_tooltip_text(Some(&format!("Original: {}", orig.display())));
                    } else if is_recent {
                        btn.set_tooltip_text(Some(&entry.path.to_string_lossy()));
                    }

                    self.attach_item_gestures(&btn, entry);
                    list.append(&btn);
                    new_buttons.push((entry.path.clone(), btn));
                }
                self.content_box.append(&list);
            }
        }

        self.state.borrow_mut().item_buttons = new_buttons;

        // Generation-guarded async low-RAM 128×128 thumbnail decoding.
        if !thumb_jobs.is_empty() {
            let paths: Vec<PathBuf> = thumb_jobs.iter().map(|(p, _, _)| p.clone()).collect();
            let gen_guard = self.thumb_gen.clone();
            spawn_bg(
                move || {
                    let mut decoded: Vec<(usize, crate::quick_look::ThumbPixels)> = Vec::new();
                    for (idx, p) in paths.into_iter().enumerate() {
                        if gen_guard.load(Ordering::Acquire) != gen {
                            break;
                        }
                        if let Ok((pix, _)) = decode_scaled_image(&p, THUMB_SIZE_PX, THUMB_SIZE_PX)
                        {
                            decoded.push((idx, pix));
                        }
                    }
                    decoded
                },
                {
                    let gen_guard = self.thumb_gen.clone();
                    move |results: Vec<(usize, crate::quick_look::ThumbPixels)>| {
                        if gen_guard.load(Ordering::Acquire) != gen {
                            return;
                        }
                        for (idx, pix) in results {
                            if let Some((_, pic, fallback)) = thumb_jobs.get(idx) {
                                let tex = pix.into_texture();
                                pic.set_paintable(Some(&tex));
                                pic.set_visible(true);
                                fallback.set_visible(false);
                            }
                        }
                    }
                },
            );
        }
    }

    fn attach_item_gestures(&self, btn: &Button, entry: &FileEntry) {
        let pane_c = self.clone();
        let entry_c = entry.clone();
        let lclick = GestureClick::new();
        lclick.set_button(1);
        lclick.connect_pressed(move |gesture, n_press, _, _| {
            (pane_c.callbacks.on_focus)();
            let ctrl = gesture
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK);
            pane_c.select_path(&entry_c.path, ctrl);
            if n_press == 2 {
                pane_c.activate_entry(&entry_c);
            }
        });
        btn.add_controller(lclick);

        let pane_r = self.clone();
        let entry_r = entry.clone();
        let btn_r = btn.clone();
        let rclick = GestureClick::new();
        rclick.set_button(3);
        rclick.connect_pressed(move |_, _, x, y| {
            (pane_r.callbacks.on_focus)();
            if !pane_r.state.borrow().selected.contains(&entry_r.path) {
                pane_r.select_path(&entry_r.path, false);
            }
            pane_r.show_item_context_menu(&btn_r, &entry_r, x, y);
        });
        btn.add_controller(rclick);
    }

    fn select_path(&self, path: &Path, additive: bool) {
        let mut st = self.state.borrow_mut();
        if additive {
            if st.selected.contains(path) {
                st.selected.remove(path);
            } else {
                st.selected.insert(path.to_path_buf());
            }
        } else {
            st.selected.clear();
            st.selected.insert(path.to_path_buf());
        }
        for (p, btn) in &st.item_buttons {
            gulf_ui::set_css_flag(btn, "selected", st.selected.contains(p));
        }
    }

    pub fn activate_selected(&self) {
        if let Some(entry) = self.selected_entry() {
            self.activate_entry(&entry);
        }
    }

    fn activate_entry(&self, entry: &FileEntry) {
        if entry.trash_name.is_some() {
            return;
        }
        if entry.is_dir {
            self.navigate_to(PaneLocation::Directory(entry.path.clone()));
        } else {
            (self.callbacks.on_action)(PaneAction::OpenExternal(entry.path.clone()));
        }
    }

    fn add_menu_item(
        &self,
        pop: &Popover,
        box_v: &GtkBox,
        label: &str,
        danger: bool,
        action: PaneAction,
    ) {
        let btn = Button::with_label(label);
        btn.add_css_class("context-menu-btn");
        if danger {
            btn.add_css_class("danger");
        }
        let inner = Label::new(Some(label));
        inner.set_halign(Align::Start);
        inner.set_xalign(0.0);
        btn.set_child(Some(&inner));

        let pop_c = pop.clone();
        let cb = self.callbacks.on_action.clone();
        let action_rc = Rc::new(RefCell::new(Some(action)));
        btn.connect_clicked(move |_| {
            pop_c.popdown();
            let act_opt = { action_rc.borrow_mut().take() };
            if let Some(act) = act_opt {
                cb(act);
            }
        });
        box_v.append(&btn);
    }

    fn show_item_context_menu(&self, anchor: &Button, entry: &FileEntry, x: f64, y: f64) {
        self.close_active_popover();
        let pop = Popover::new();
        pop.add_css_class("context-popover");
        pop.set_has_arrow(false);
        pop.set_parent(anchor);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let box_v = GtkBox::new(Orientation::Vertical, 2);
        box_v.set_size_request(218, -1);

        if let Some(ref trash_name) = entry.trash_name {
            self.add_menu_item(
                &pop,
                &box_v,
                "Restore",
                false,
                PaneAction::RestoreTrash(trash_name.clone()),
            );
            self.add_menu_item(
                &pop,
                &box_v,
                "Delete Permanently",
                true,
                PaneAction::DeleteTrashForever(trash_name.clone()),
            );
            box_v.append(&gulf_ui::divider());
            self.add_menu_item(&pop, &box_v, "Empty Trash", true, PaneAction::EmptyTrash);
        } else {
            let selected = {
                let s = self.selected_paths();
                if s.is_empty() {
                    vec![entry.path.clone()]
                } else {
                    s
                }
            };
            let in_recent = self.location() == PaneLocation::Recent;

            if entry.is_dir {
                let pane_o = self.clone();
                let pop_o = pop.clone();
                let dir_o = entry.path.clone();
                let btn = Button::with_label("Open Folder");
                btn.add_css_class("context-menu-btn");
                let inner = Label::new(Some("Open Folder"));
                inner.set_halign(Align::Start);
                btn.set_child(Some(&inner));
                btn.connect_clicked(move |_| {
                    pop_o.popdown();
                    pane_o.navigate_to(PaneLocation::Directory(dir_o.clone()));
                });
                box_v.append(&btn);
            } else {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Quick Look  (Space)",
                    false,
                    PaneAction::QuickLook(entry.path.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Open",
                    false,
                    PaneAction::OpenExternal(entry.path.clone()),
                );
            }

            if in_recent {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Open Containing Folder",
                    false,
                    PaneAction::OpenContainingFolder(entry.path.clone()),
                );
            }

            if !entry.is_dir && is_archive(&entry.path) {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Smart Extract",
                    false,
                    PaneAction::SmartExtract(entry.path.clone()),
                );
            }

            if entry.is_dir {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Open in Terminal",
                    false,
                    PaneAction::OpenTerminal(entry.path.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Bookmark as @Alias",
                    false,
                    PaneAction::BookmarkAlias(entry.path.clone()),
                );
            }

            box_v.append(&gulf_ui::divider());

            self.add_menu_item(
                &pop,
                &box_v,
                "Pin to Drop Shelf  (Ctrl+B)",
                false,
                PaneAction::PinToShelf(selected.clone()),
            );

            if (self.callbacks.is_dual_pane)() {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Copy to Other Pane",
                    false,
                    PaneAction::CopyToOtherPane(selected.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Move to Other Pane",
                    false,
                    PaneAction::MoveToOtherPane(selected.clone()),
                );
            }

            box_v.append(&gulf_ui::divider());

            self.add_menu_item(
                &pop,
                &box_v,
                "Copy  (Ctrl+C)",
                false,
                PaneAction::CopyClipboard(selected.clone()),
            );
            self.add_menu_item(
                &pop,
                &box_v,
                "Cut  (Ctrl+X)",
                false,
                PaneAction::CutClipboard(selected.clone()),
            );
            if selected.len() == 1 {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Rename  (F2)",
                    false,
                    PaneAction::Rename(entry.path.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Properties  (Alt+Enter)",
                    false,
                    PaneAction::Properties(entry.path.clone()),
                );
            }

            box_v.append(&gulf_ui::divider());
            let tag_lbl = Label::new(Some("Tags"));
            tag_lbl.add_css_class("file-meta-label");
            tag_lbl.set_halign(Align::Start);
            tag_lbl.set_margin_start(6);
            tag_lbl.set_margin_top(2);
            box_v.append(&tag_lbl);

            let tag_grid = gtk4::FlowBox::new();
            tag_grid.set_selection_mode(SelectionMode::None);
            tag_grid.set_row_spacing(4);
            tag_grid.set_column_spacing(4);
            tag_grid.set_max_children_per_line(2);
            tag_grid.set_margin_start(4);
            tag_grid.set_margin_end(4);
            tag_grid.set_margin_bottom(2);

            for tag in TagColor::ALL {
                let is_on = self.callbacks.tag_store.borrow().has_tag(&entry.path, tag);
                let chip = Button::new();
                chip.add_css_class("tag-chip-toggle");
                gulf_ui::set_css_flag(&chip, "active", is_on);
                let inner = GtkBox::new(Orientation::Horizontal, 5);
                let dot = GtkBox::new(Orientation::Horizontal, 0);
                dot.add_css_class("tag-dot");
                dot.add_css_class(tag.dot_class());
                dot.set_valign(Align::Center);
                inner.append(&dot);
                inner.append(&Label::new(Some(tag.label())));
                chip.set_child(Some(&inner));

                let pop_t = pop.clone();
                let cb_t = self.callbacks.on_action.clone();
                let p_t = entry.path.clone();
                chip.connect_clicked(move |_| {
                    pop_t.popdown();
                    cb_t(PaneAction::ToggleTag(p_t.clone(), tag));
                });
                tag_grid.insert(&chip, -1);
            }
            box_v.append(&tag_grid);

            box_v.append(&gulf_ui::divider());
            self.add_menu_item(
                &pop,
                &box_v,
                "Move to Trash",
                true,
                PaneAction::Trash(selected),
            );
        }

        pop.set_child(Some(&box_v));
        self.state.borrow_mut().active_popover = Some(pop.clone());
        pop.popup();
    }

    fn show_empty_context_menu(&self, x: f64, y: f64) {
        self.close_active_popover();
        let loc = self.location();
        let pop = Popover::new();
        pop.add_css_class("context-popover");
        pop.set_has_arrow(false);
        pop.set_parent(&self.scroller);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let box_v = GtkBox::new(Orientation::Vertical, 2);
        box_v.set_size_request(200, -1);

        match loc {
            PaneLocation::Directory(dir) => {
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "New Folder  (Ctrl+Shift+N)",
                    false,
                    PaneAction::NewFolder,
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Paste  (Ctrl+V)",
                    false,
                    PaneAction::PasteClipboard,
                );
                box_v.append(&gulf_ui::divider());
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Open in Terminal",
                    false,
                    PaneAction::OpenTerminal(dir.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Bookmark Folder as @Alias",
                    false,
                    PaneAction::BookmarkAlias(dir.clone()),
                );
                self.add_menu_item(
                    &pop,
                    &box_v,
                    "Properties  (Alt+Enter)",
                    false,
                    PaneAction::Properties(dir),
                );
            }
            PaneLocation::Trash => {
                self.add_menu_item(&pop, &box_v, "Empty Trash", true, PaneAction::EmptyTrash);
            }
            PaneLocation::Recent | PaneLocation::Tag(_) => {
                let pane_c = self.clone();
                let pop_c = pop.clone();
                let btn = Button::with_label("Refresh");
                btn.add_css_class("context-menu-btn");
                btn.connect_clicked(move |_| {
                    pop_c.popdown();
                    pane_c.refresh();
                });
                box_v.append(&btn);
            }
        }

        pop.set_child(Some(&box_v));
        self.state.borrow_mut().active_popover = Some(pop.clone());
        pop.popup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, is_dir: bool, size: u64, ts: u64, kind: &str) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: PathBuf::from(format!("/tmp/{}", name)),
            is_dir,
            size,
            modified: Some(UNIX_EPOCH + std::time::Duration::from_secs(ts)),
            type_label: kind.to_string(),
            recent_timestamp: None,
            parent_name: None,
            trash_name: None,
            original_path: None,
        }
    }

    #[test]
    fn sorts_list_view_columns_asc_desc_and_folders_first() {
        let mut items = vec![
            entry("zeta.txt", false, 300, 100, "Text File"),
            entry("alpha.pdf", false, 100, 300, "PDF Document"),
            entry("Beta", true, 0, 200, "Folder"),
        ];

        sort_entries(&mut items, SortColumn::Name, SortDirection::Asc, true);
        assert_eq!(items[0].name, "Beta");
        assert_eq!(items[1].name, "alpha.pdf");
        assert_eq!(items[2].name, "zeta.txt");

        sort_entries(&mut items, SortColumn::Name, SortDirection::Desc, true);
        assert_eq!(items[0].name, "Beta");
        assert_eq!(items[1].name, "zeta.txt");
        assert_eq!(items[2].name, "alpha.pdf");

        sort_entries(&mut items, SortColumn::Size, SortDirection::Desc, false);
        assert_eq!(items[0].name, "zeta.txt");
        assert_eq!(items[1].name, "alpha.pdf");
        assert_eq!(items[2].name, "Beta");

        sort_entries(&mut items, SortColumn::Modified, SortDirection::Desc, false);
        assert_eq!(items[0].name, "alpha.pdf");
        assert_eq!(items[1].name, "Beta");
        assert_eq!(items[2].name, "zeta.txt");

        sort_entries(&mut items, SortColumn::Kind, SortDirection::Asc, false);
        assert_eq!(items[0].name, "Beta");
        assert_eq!(items[1].name, "alpha.pdf");
        assert_eq!(items[2].name, "zeta.txt");
    }
}
