//! Reusable self-contained `FilePane` supporting Grid/List views, breadcrumbs,
//! `Ctrl+L` path/`@alias` entry, async `128×128` thumbnails, double-click empty space up,
//! color tags, and dynamic Dual-Pane context menus.

use crate::fs_ops::{format_modified, format_size, is_archive, list_trash, spawn_bg};
use crate::quick_look::{decode_scaled_image, is_image_ext};
use crate::tags::{home_dir, TagColor, TagStore};
use gtk4::prelude::*;
use gtk4::{
    gdk, pango, Align, Box as GtkBox, Button, ContentFit, Entry, FlowBox, GestureClick, Image,
    Label, Orientation, Overflow, Picture, Popover, ScrolledWindow, SelectionMode,
};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

const THUMB_SIZE_PX: i32 = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneLocation {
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

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub trash_name: Option<String>,
    pub original_path: Option<PathBuf>,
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
    RestoreTrash(String),
    DeleteTrashForever(String),
    EmptyTrash,
    SmartExtract(PathBuf),
    OpenTerminal(PathBuf),
    NewFolder,
    ToggleTag(PathBuf, TagColor),
    BookmarkAlias(PathBuf),
    ResolvePathInput(String),
}

pub struct PaneCallbacks {
    pub on_focus: Rc<dyn Fn()>,
    pub on_navigate: Rc<dyn Fn(&PaneLocation)>,
    pub on_action: Rc<dyn Fn(PaneAction)>,
    pub is_dual_pane: Rc<dyn Fn() -> bool>,
    pub tag_store: Rc<RefCell<TagStore>>,
}

fn entry_icon_name(entry: &FileEntry) -> &'static str {
    if entry.is_dir {
        return "folder-symbolic";
    }
    if is_archive(&entry.path) {
        return "package-x-generic-symbolic";
    }
    if is_image_ext(&entry.path) {
        return "image-x-generic-symbolic";
    }
    let ext = entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => "audio-x-generic-symbolic",
        "mp4" | "mkv" | "webm" | "mov" | "avi" => "video-x-generic-symbolic",
        "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "rtf" => "text-x-generic-symbolic",
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "json" | "toml" | "kdl" | "sh" | "html"
        | "css" => "text-x-script-symbolic",
        _ => "text-x-generic-symbolic",
    }
}

fn load_entries_for_location(
    loc: &PaneLocation,
    show_hidden: bool,
    filter: &str,
    tags: &TagStore,
) -> Vec<FileEntry> {
    let filter_lc = filter.trim().to_ascii_lowercase();
    let mut out = Vec::new();

    match loc {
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
                out.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    size,
                    modified,
                    trash_name: None,
                    original_path: None,
                });
            }
            out.sort_by(|a, b| {
                b.is_dir
                    .cmp(&a.is_dir)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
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
                out.push(FileEntry {
                    name: display_name,
                    path: item.trashed_path,
                    is_dir,
                    size,
                    modified,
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
                out.push(FileEntry {
                    name,
                    path,
                    is_dir,
                    size,
                    modified,
                    trash_name: None,
                    original_path: None,
                });
            }
            out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        }
    }
    out
}

fn make_tag_dots(tags: &[TagColor]) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.set_valign(Align::Center);
    for t in tags {
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("tag-dot");
        dot.add_css_class(t.dot_class());
        row.append(&dot);
    }
    row
}

struct PaneState {
    location: PaneLocation,
    back_stack: Vec<PaneLocation>,
    forward_stack: Vec<PaneLocation>,
    show_hidden: bool,
    filter: String,
    view_mode: ViewMode,
    entries: Vec<FileEntry>,
    selected: HashSet<PathBuf>,
    item_buttons: Vec<(PathBuf, Button)>,
    path_edit_mode: bool,
    active_popover: Option<Popover>,
}

#[derive(Clone)]
pub struct FilePane {
    root: GtkBox,
    breadcrumb_bar: GtkBox,
    path_entry: Entry,
    count_pill: Label,
    content_box: GtkBox,
    scroller: ScrolledWindow,
    state: Rc<RefCell<PaneState>>,
    callbacks: Rc<PaneCallbacks>,
    thumb_gen: Arc<AtomicU64>,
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

        // Header: clickable breadcrumbs / Ctrl+L path entry + count pill
        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.add_css_class("pane-header");
        header.set_valign(Align::Center);

        let breadcrumb_bar = GtkBox::new(Orientation::Horizontal, 2);
        breadcrumb_bar.add_css_class("breadcrumb-bar");
        breadcrumb_bar.set_hexpand(true);
        breadcrumb_bar.set_halign(Align::Start);

        let path_entry = Entry::new();
        path_entry.add_css_class("path-entry");
        path_entry.set_hexpand(true);
        path_entry.set_placeholder_text(Some("Enter path or @alias (e.g. @dl, @docs, @trash)"));
        path_entry.set_visible(false);

        let count_pill = Label::new(Some("0 items"));
        count_pill.add_css_class("pane-count-pill");
        count_pill.set_valign(Align::Center);

        header.append(&breadcrumb_bar);
        header.append(&path_entry);
        header.append(&count_pill);

        // Scrollable file view
        let scroller = gulf_ui::page_scroll();
        scroller.set_vexpand(true);
        scroller.set_hexpand(true);

        let content_box = GtkBox::new(Orientation::Vertical, 8);
        content_box.set_margin_top(10);
        content_box.set_margin_bottom(16);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);
        content_box.set_vexpand(true);
        content_box.set_hexpand(true);
        scroller.set_child(Some(&content_box));

        root.append(&header);
        root.append(&scroller);

        let pane = Self {
            root,
            breadcrumb_bar,
            path_entry,
            count_pill,
            content_box,
            scroller,
            state: Rc::new(RefCell::new(PaneState {
                location: initial,
                back_stack: Vec::new(),
                forward_stack: Vec::new(),
                show_hidden: false,
                filter: String::new(),
                view_mode: ViewMode::Grid,
                entries: Vec::new(),
                selected: HashSet::new(),
                item_buttons: Vec::new(),
                path_edit_mode: false,
                active_popover: None,
            })),
            callbacks,
            thumb_gen: Arc::new(AtomicU64::new(0)),
            is_active_ui: Rc::new(Cell::new(false)),
        };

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

        // Double-click empty space to go up to parent folder; right-click empty space for menu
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

        // Path / @alias entry submit
        {
            let pane_c = pane.clone();
            pane.path_entry.connect_activate(move |entry| {
                let text = entry.text().to_string();
                pane_c.set_path_edit_mode(false);
                (pane_c.callbacks.on_action)(PaneAction::ResolvePathInput(text));
            });
        }

        pane.refresh();
        pane
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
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
        if let Some(pop) = self.state.borrow_mut().active_popover.take() {
            pop.popdown();
            pop.unparent();
        }
    }

    pub fn refresh(&self) {
        self.close_active_popover();
        let (loc, show_hidden, filter) = {
            let st = self.state.borrow();
            (st.location.clone(), st.show_hidden, st.filter.clone())
        };
        let entries = {
            let tags = self.callbacks.tag_store.borrow();
            load_entries_for_location(&loc, show_hidden, &filter, &tags)
        };
        {
            let mut st = self.state.borrow_mut();
            let valid: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
            st.selected.retain(|p| valid.contains(p));
            st.entries = entries;
        }
        self.rebuild_breadcrumbs();
        self.rebuild_items();
    }

    fn rebuild_breadcrumbs(&self) {
        while let Some(child) = self.breadcrumb_bar.first_child() {
            self.breadcrumb_bar.remove(&child);
        }

        let loc = self.location();
        match loc {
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

                // Keep breadcrumb bar compact for deep paths.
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

        if entries.is_empty() {
            let empty = GtkBox::new(Orientation::Vertical, 6);
            empty.set_halign(Align::Center);
            empty.set_valign(Align::Center);
            empty.set_vexpand(true);
            empty.set_margin_top(60);

            let icon = Image::from_icon_name(match loc {
                PaneLocation::Trash => "user-trash-symbolic",
                PaneLocation::Tag(_) => "starred-symbolic",
                PaneLocation::Directory(_) => "folder-open-symbolic",
            });
            icon.set_pixel_size(44);

            let title = Label::new(Some(match loc {
                PaneLocation::Trash => "Trash is empty",
                PaneLocation::Tag(_) => "No items with this tag",
                PaneLocation::Directory(_) => "This folder is empty",
            }));
            title.add_css_class("empty-state-title");

            let sub = Label::new(Some(match loc {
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

        let mut new_buttons = Vec::with_capacity(entries.len());
        let mut thumb_jobs: Vec<(PathBuf, Picture, Image)> = Vec::new();

        match view_mode {
            ViewMode::Grid => {
                let flow = FlowBox::new();
                flow.set_selection_mode(SelectionMode::None);
                flow.set_row_spacing(10);
                flow.set_column_spacing(10);
                flow.set_homogeneous(true);
                flow.set_min_children_per_line(2);
                flow.set_max_children_per_line(8);
                flow.set_valign(Align::Start);

                for entry in &entries {
                    let tags = self.callbacks.tag_store.borrow().tags_for(&entry.path);
                    let btn = Button::new();
                    btn.add_css_class("file-grid-tile");
                    btn.set_size_request(126, 128);
                    btn.set_focusable(false);
                    if selected.contains(&entry.path) {
                        btn.add_css_class("selected");
                    }

                    let tile = GtkBox::new(Orientation::Vertical, 6);
                    tile.set_halign(Align::Center);
                    tile.set_valign(Align::Center);

                    let icon_frame = GtkBox::new(Orientation::Vertical, 0);
                    icon_frame.set_halign(Align::Center);
                    icon_frame.set_valign(Align::Center);
                    icon_frame.set_size_request(68, 68);
                    icon_frame.set_overflow(Overflow::Hidden);

                    let fallback_icon = Image::from_icon_name(entry_icon_name(entry));
                    fallback_icon.set_pixel_size(44);
                    fallback_icon.set_halign(Align::Center);
                    fallback_icon.set_valign(Align::Center);
                    fallback_icon.set_vexpand(true);
                    icon_frame.append(&fallback_icon);

                    if !entry.is_dir && is_image_ext(&entry.path) && entry.trash_name.is_none() {
                        icon_frame.add_css_class("file-thumb-frame");
                        let pic = Picture::new();
                        pic.set_content_fit(ContentFit::Cover);
                        pic.set_can_shrink(true);
                        pic.set_size_request(68, 68);
                        pic.set_visible(false);
                        icon_frame.append(&pic);
                        thumb_jobs.push((entry.path.clone(), pic, fallback_icon));
                    }

                    let name_lbl = Label::new(Some(&entry.name));
                    name_lbl.add_css_class("file-name-label");
                    name_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
                    name_lbl.set_max_width_chars(14);
                    name_lbl.set_halign(Align::Center);

                    tile.append(&icon_frame);
                    tile.append(&name_lbl);
                    if !tags.is_empty() {
                        let dots = make_tag_dots(&tags);
                        dots.set_halign(Align::Center);
                        tile.append(&dots);
                    }
                    btn.set_child(Some(&tile));
                    if let Some(ref orig) = entry.original_path {
                        btn.set_tooltip_text(Some(&format!("Original: {}", orig.display())));
                    }

                    self.attach_item_gestures(&btn, entry);
                    flow.insert(&btn, -1);
                    new_buttons.push((entry.path.clone(), btn));
                }
                self.content_box.append(&flow);
            }
            ViewMode::List => {
                let list = GtkBox::new(Orientation::Vertical, 4);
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
                    row.set_hexpand(true);
                    row.set_valign(Align::Center);

                    let icon_frame = GtkBox::new(Orientation::Horizontal, 0);
                    icon_frame.set_size_request(26, 26);
                    icon_frame.set_overflow(Overflow::Hidden);
                    let fallback_icon = Image::from_icon_name(entry_icon_name(entry));
                    fallback_icon.set_pixel_size(20);
                    fallback_icon.set_halign(Align::Center);
                    fallback_icon.set_valign(Align::Center);
                    fallback_icon.set_hexpand(true);
                    icon_frame.append(&fallback_icon);

                    if !entry.is_dir && is_image_ext(&entry.path) && entry.trash_name.is_none() {
                        icon_frame.add_css_class("file-thumb-frame");
                        let pic = Picture::new();
                        pic.set_content_fit(ContentFit::Cover);
                        pic.set_can_shrink(true);
                        pic.set_size_request(26, 26);
                        pic.set_visible(false);
                        icon_frame.append(&pic);
                        thumb_jobs.push((entry.path.clone(), pic, fallback_icon));
                    }

                    let name_lbl = Label::new(Some(&entry.name));
                    name_lbl.add_css_class("file-name-label");
                    name_lbl.set_hexpand(true);
                    name_lbl.set_halign(Align::Start);
                    name_lbl.set_xalign(0.0);
                    name_lbl.set_ellipsize(pango::EllipsizeMode::Middle);

                    let size_lbl = Label::new(Some(&if entry.is_dir {
                        "—".to_string()
                    } else {
                        format_size(entry.size)
                    }));
                    size_lbl.add_css_class("file-meta-label");
                    size_lbl.set_size_request(76, -1);
                    size_lbl.set_xalign(1.0);

                    let date_lbl = Label::new(Some(&format_modified(entry.modified)));
                    date_lbl.add_css_class("file-meta-label");
                    date_lbl.set_size_request(126, -1);
                    date_lbl.set_xalign(1.0);

                    row.append(&icon_frame);
                    row.append(&name_lbl);
                    if !tags.is_empty() {
                        row.append(&make_tag_dots(&tags));
                    }
                    row.append(&size_lbl);
                    row.append(&date_lbl);
                    btn.set_child(Some(&row));
                    if let Some(ref orig) = entry.original_path {
                        btn.set_tooltip_text(Some(&format!("Original: {}", orig.display())));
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

    fn add_menu_item(&self, pop: &Popover, box_v: &GtkBox, label: &str, danger: bool, action: PaneAction) {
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
            if let Some(act) = action_rc.borrow_mut().take() {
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
        box_v.set_size_request(210, -1);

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
            }

            // Inline 4-color Tag toggle row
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
        box_v.set_size_request(195, -1);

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
                    PaneAction::BookmarkAlias(dir),
                );
            }
            PaneLocation::Trash => {
                self.add_menu_item(&pop, &box_v, "Empty Trash", true, PaneAction::EmptyTrash);
            }
            PaneLocation::Tag(_) => {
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
