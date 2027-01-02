mod fs_ops;
mod git_status;
mod icons;
mod open_with;
mod pane;
mod quick_look;
mod recent;
mod shelf;
mod style;
mod tabs;
mod tags;
mod tidy;
mod transfers;

use fs_ops::{
    compute_dir_size_and_count, create_document_from_template, create_folder, decode_drag_paths,
    delete_from_trash, empty_trash, ensure_dir_exists, ensure_standard_user_dirs,
    ensure_trash_dirs_in, format_modified, format_permissions, format_size, list_mounted_drives,
    move_to_trash, open_detached, open_in_terminal, parse_cli_target, query_disk_usage,
    remove_path_permanent, rename_entry, restore_from_trash, safe_eject_mount, spawn_bg,
    trash_root,
};
use git_status::probe_git_status;
use gtk4::prelude::*;
use gtk4::{
    gdk, gio, glib, pango, Align, Application, ApplicationWindow, Box as GtkBox, Button,
    DropTarget, Editable, Entry, EventControllerKey, GestureClick, Image, Label, Orientation,
    Overflow, Paned, PolicyType, Popover, ProgressBar, PropagationPhase, ScrolledWindow, TextView,
    WindowHandle,
};
use gulf_ui::ToastController;
use icons::{classify_icon, file_type_label, icon_image};
use open_with::{
    build_open_with_card, detect_mime_type, launch_desktop_app, scan_installed_apps,
    set_default_app_for_mime,
};
use pane::{FilePane, NavDirection, PaneAction, PaneCallbacks, PaneLocation, SortColumn, ViewMode};
use quick_look::build_quick_look_card;
use recent::record_opened_file;
use shelf::{DropShelf, ShelfCallbacks};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tabs::{
    load_pinned_locations, save_pinned_locations, tab_title, CloseTabResult, TabManager,
};
use tags::{home_dir, resolve_input, AliasStore, ResolvedLocation, TagColor, TagStore};
use tidy::{
    build_organize_dialog_card, default_manifest_path, execute_tidy, has_last_tidy_manifest,
    plan_tidy, undo_tidy,
};
use transfers::{TransferManager, TransferStatus};

const SIDEBAR_WIDTH_PX: i32 = 228;
const WINDOW_WIDTH_PX: i32 = 1040;
const WINDOW_HEIGHT_PX: i32 = 660;

#[derive(Debug, Clone)]
enum ClipboardOp {
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    None,
    QuickLook,
    Organize,
    Prompt,
    Confirm,
    Properties,
    OpenWith,
}

#[derive(Clone)]
struct ModalHost {
    backdrop: GtkBox,
    active_kind: Rc<Cell<ModalKind>>,
}

impl ModalHost {
    fn new() -> Self {
        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.add_css_class("modal-backdrop");
        backdrop.set_halign(Align::Fill);
        backdrop.set_valign(Align::Fill);
        backdrop.set_hexpand(true);
        backdrop.set_vexpand(true);
        backdrop.set_visible(false);

        let host = Self {
            backdrop,
            active_kind: Rc::new(Cell::new(ModalKind::None)),
        };

        let host_c = host.clone();
        let click = GestureClick::new();
        click.set_button(1);
        click.connect_pressed(move |_, _, x, y| {
            if let Some(child) = host_c.backdrop.first_child() {
                if let Some(bounds) = child.compute_bounds(&host_c.backdrop) {
                    if x >= bounds.x() as f64
                        && x <= (bounds.x() + bounds.width()) as f64
                        && y >= bounds.y() as f64
                        && y <= (bounds.y() + bounds.height()) as f64
                    {
                        return;
                    }
                }
            }
            host_c.close();
        });
        host.backdrop.add_controller(click);
        host
    }

    fn widget(&self) -> &GtkBox {
        &self.backdrop
    }

    fn kind(&self) -> ModalKind {
        self.active_kind.get()
    }

    fn is_open(&self) -> bool {
        self.active_kind.get() != ModalKind::None
    }

    fn show(&self, kind: ModalKind, card: &GtkBox) {
        while let Some(child) = self.backdrop.first_child() {
            self.backdrop.remove(&child);
        }
        card.set_halign(Align::Center);
        card.set_valign(Align::Center);
        card.set_vexpand(true);
        self.backdrop.append(card);
        self.active_kind.set(kind);
        self.backdrop.set_visible(true);
    }

    fn close(&self) {
        while let Some(child) = self.backdrop.first_child() {
            self.backdrop.remove(&child);
        }
        self.active_kind.set(ModalKind::None);
        self.backdrop.set_visible(false);
    }
}

fn build_prompt_card<FC, FS>(
    title: &str,
    subtitle: &str,
    initial_value: &str,
    placeholder: &str,
    confirm_label: &str,
    on_close: FC,
    on_submit: FS,
) -> (GtkBox, Entry)
where
    FC: Fn() + 'static,
    FS: Fn(String) + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("prompt-dialog-card");
    card.set_size_request(400, -1);

    let on_close = Rc::new(on_close);
    let on_submit = Rc::new(on_submit);

    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);
    let t_lbl = Label::new(Some(title));
    t_lbl.add_css_class("section-title");
    t_lbl.set_halign(Align::Start);
    let s_lbl = Label::new(Some(subtitle));
    s_lbl.add_css_class("section-subtitle");
    s_lbl.set_halign(Align::Start);
    s_lbl.set_wrap(true);
    titles.append(&t_lbl);
    titles.append(&s_lbl);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&titles);
    hdr.append(&close_x);

    let entry = Entry::new();
    entry.add_css_class("gulf-entry");
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(initial_value);
    {
        let sub_c = on_submit.clone();
        entry.connect_activate(move |e| {
            sub_c(e.text().to_string());
        });
    }

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);
    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("action-btn");
    {
        let cb = on_close.clone();
        cancel_btn.connect_clicked(move |_| cb());
    }
    let ok_btn = Button::with_label(confirm_label);
    ok_btn.add_css_class("primary-btn");
    {
        let e_c = entry.clone();
        let sub_c = on_submit.clone();
        ok_btn.connect_clicked(move |_| {
            sub_c(e_c.text().to_string());
        });
    }
    footer.append(&cancel_btn);
    footer.append(&ok_btn);

    card.append(&hdr);
    card.append(&entry);
    card.append(&footer);
    (card, entry)
}

fn build_confirm_delete_card<FC, FD>(paths: &[PathBuf], on_close: FC, on_confirm: FD) -> GtkBox
where
    FC: Fn() + 'static,
    FD: Fn() + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("prompt-dialog-card");
    card.set_size_request(420, -1);
    let on_close = Rc::new(on_close);

    let hdr = GtkBox::new(Orientation::Horizontal, 8);
    let title = Label::new(Some("Delete Permanently?"));
    title.add_css_class("section-title");
    title.set_halign(Align::Start);
    title.set_hexpand(true);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&title);
    hdr.append(&close_x);

    let desc = if paths.len() == 1 {
        let name = paths
            .first()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("this item");
        format!(
            "\"{}\" will be permanently removed and cannot be recovered from Trash.",
            name
        )
    } else {
        format!(
            "{} selected items will be permanently removed and cannot be recovered from Trash.",
            paths.len()
        )
    };
    let sub = Label::new(Some(&desc));
    sub.add_css_class("section-subtitle");
    sub.set_halign(Align::Start);
    sub.set_xalign(0.0);
    sub.set_wrap(true);
    sub.set_max_width_chars(46);

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);

    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("action-btn");
    {
        let cb = on_close.clone();
        cancel_btn.connect_clicked(move |_| cb());
    }
    let del_btn = Button::with_label("Delete Permanently");
    del_btn.add_css_class("danger-btn");
    del_btn.connect_clicked(move |_| on_confirm());

    footer.append(&cancel_btn);
    footer.append(&del_btn);

    card.append(&hdr);
    card.append(&sub);
    card.append(&footer);
    card
}

fn add_prop_row(grid: &GtkBox, label: &str, value: &str) -> Label {
    let row = GtkBox::new(Orientation::Horizontal, 12);
    let k = Label::new(Some(label));
    k.add_css_class("field-label");
    k.set_size_request(92, -1);
    k.set_halign(Align::Start);
    k.set_xalign(0.0);
    k.set_valign(Align::Start);

    let v = Label::new(Some(value));
    v.add_css_class("file-name-label");
    v.set_halign(Align::Start);
    v.set_xalign(0.0);
    v.set_hexpand(true);
    v.set_wrap(true);
    v.set_selectable(true);
    v.set_max_width_chars(38);

    row.append(&k);
    row.append(&v);
    grid.append(&row);
    v
}

fn build_properties_card<FC>(path: &Path, tags: &[TagColor], on_close: FC) -> GtkBox
where
    FC: Fn() + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("prompt-dialog-card");
    card.set_size_request(440, -1);
    let on_close = Rc::new(on_close);

    let meta = fs::symlink_metadata(path).ok();
    let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("/")
        .to_string();
    let kind_label = file_type_label(path, is_dir);
    let location = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "/".to_string());
    let mod_text = format_modified(meta.as_ref().and_then(|m| m.modified().ok()));
    let perm_text = meta
        .as_ref()
        .map(|m| format_permissions(m.permissions().mode()))
        .unwrap_or_else(|| "—".to_string());

    let hdr = GtkBox::new(Orientation::Horizontal, 12);
    let ico = icon_image(classify_icon(path, is_dir), 48);
    ico.set_valign(Align::Center);

    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);
    titles.set_valign(Align::Center);
    let t_lbl = Label::new(Some(&name));
    t_lbl.add_css_class("section-title");
    t_lbl.set_halign(Align::Start);
    t_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    t_lbl.set_max_width_chars(32);
    let s_lbl = Label::new(Some(&kind_label));
    s_lbl.add_css_class("section-subtitle");
    s_lbl.set_halign(Align::Start);
    titles.append(&t_lbl);
    titles.append(&s_lbl);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    close_x.set_valign(Align::Start);
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&ico);
    hdr.append(&titles);
    hdr.append(&close_x);

    let grid = GtkBox::new(Orientation::Vertical, 8);
    grid.add_css_class("props-grid");
    add_prop_row(&grid, "Type", &kind_label);
    add_prop_row(&grid, "Location", &location);
    let size_val = add_prop_row(
        &grid,
        "Size",
        &if is_dir {
            "Calculating…".to_string()
        } else {
            meta.as_ref()
                .map(|m| format!("{} ({} bytes)", format_size(m.len()), m.len()))
                .unwrap_or_else(|| "—".to_string())
        },
    );
    add_prop_row(&grid, "Modified", &mod_text);
    add_prop_row(&grid, "Permissions", &perm_text);
    if !tags.is_empty() {
        let names: Vec<&str> = tags.iter().map(|t| t.label()).collect();
        add_prop_row(&grid, "Tags", &names.join(", "));
    }

    if is_dir {
        let dir_bg = path.to_path_buf();
        spawn_bg(
            move || compute_dir_size_and_count(&dir_bg),
            move |(bytes, count)| {
                size_val.set_text(&format!(
                    "{} ({} {})",
                    format_size(bytes),
                    count,
                    if count == 1 { "item" } else { "items" }
                ));
            },
        );
    }

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);
    let done_btn = Button::with_label("Close");
    done_btn.add_css_class("primary-btn");
    {
        let cb = on_close.clone();
        done_btn.connect_clicked(move |_| cb());
    }
    footer.append(&done_btn);

    card.append(&hdr);
    card.append(&grid);
    card.append(&footer);
    card
}

fn select_active_pane<T: Clone>(
    left: &Option<T>,
    right: &Option<T>,
    dual_enabled: bool,
    active_idx: usize,
) -> Option<T> {
    if dual_enabled && active_idx == 1 {
        right.clone().or_else(|| left.clone())
    } else {
        left.clone().or_else(|| right.clone())
    }
}

fn is_text_input_focused(win: &ApplicationWindow) -> bool {
    let Some(focus) = gtk4::prelude::GtkWindowExt::focus(win) else {
        return false;
    };
    focus.is::<Entry>()
        || focus.is::<TextView>()
        || focus.is::<Editable>()
        || focus.ancestor(Entry::static_type()).is_some()
        || focus.ancestor(TextView::static_type()).is_some()
}

fn rebuild_header_breadcrumbs(
    bar: &GtkBox,
    loc: &PaneLocation,
    on_jump: &Rc<dyn Fn(PaneLocation)>,
) {
    while let Some(child) = bar.first_child() {
        bar.remove(&child);
    }

    match loc {
        PaneLocation::Recent => {
            let lbl = Label::new(Some("Recent"));
            lbl.add_css_class("crumb-btn");
            lbl.add_css_class("crumb-current");
            bar.append(&lbl);
        }
        PaneLocation::Trash => {
            let lbl = Label::new(Some("Trash"));
            lbl.add_css_class("crumb-btn");
            lbl.add_css_class("crumb-current");
            bar.append(&lbl);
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
            bar.append(&wrap);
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

            let start_idx = segments.len().saturating_sub(4);
            if start_idx > 0 {
                let dots = Label::new(Some("…"));
                dots.add_css_class("crumb-sep");
                bar.append(&dots);
                let sep = Label::new(Some("›"));
                sep.add_css_class("crumb-sep");
                bar.append(&sep);
            }

            for (idx, (label, path)) in segments.iter().enumerate().skip(start_idx) {
                let is_last = idx + 1 == segments.len();
                let btn = Button::with_label(label);
                btn.add_css_class("crumb-btn");
                btn.set_focusable(false);
                if is_last {
                    btn.add_css_class("crumb-current");
                }
                let jump = on_jump.clone();
                let target = path.clone();
                btn.connect_clicked(move |_| {
                    jump(PaneLocation::Directory(target.clone()));
                });
                bar.append(&btn);
                if !is_last {
                    let sep = Label::new(Some("›"));
                    sep.add_css_class("crumb-sep");
                    bar.append(&sep);
                }
            }
        }
    }
}

fn parse_cli_args() -> Result<Option<PathBuf>, ExitCode> {
    let mut target: Option<PathBuf> = None;
    for arg in env::args().skip(1) {
        if arg == "--help" || arg == "-h" {
            println!("Gulf Files — Gulf OS File Manager");
            println!("Usage: gulf-files [PATH]");
            return Err(ExitCode::SUCCESS);
        }
        if arg.starts_with('-') {
            eprintln!("gulf-files: unknown option '{}'", arg);
            return Err(ExitCode::FAILURE);
        }
        if target.is_none() {
            let candidate = parse_cli_target(&arg);
            if candidate.exists() {
                target = Some(if candidate.is_file() {
                    candidate.parent().map(Path::to_path_buf).unwrap_or(candidate)
                } else {
                    candidate
                });
            }
        }
    }
    Ok(target)
}

fn build_ui(app: &Application, initial_dir: PathBuf, explicit_cli_target: bool) {
    // Guarantee standard XDG folders and Trash directories exist before UI initializes.
    ensure_standard_user_dirs();

    let appearance = gulf_ui::load_appearance();
    style::load_css();
    style::apply_appearance(&appearance);

    let watch_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(Some(
        gulf_ui::watch_appearance(|cfg| style::apply_files_overrides(cfg)),
    )));

    let win = ApplicationWindow::builder()
        .application(app)
        .title("Gulf Files")
        .decorated(false)
        .default_width(WINDOW_WIDTH_PX)
        .default_height(WINDOW_HEIGHT_PX)
        .build();
    win.set_size_request(640, 440);
    win.add_css_class("gulf-window");
    win.add_css_class("files-window");
    win.set_icon_name(Some("gulf-files"));

    {
        let watch_c = watch_id.clone();
        win.connect_close_request(move |_| {
            let taken = { watch_c.borrow_mut().take() };
            if let Some(id) = taken {
                id.remove();
            }
            glib::Propagation::Proceed
        });
    }

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("glass-root");
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_overflow(Overflow::Hidden);

    // Frameless edge/corner interactive resize handles via Niri/Wayland begin_resize.
    gulf_ui::attach_window_resize_handles(&win, &root);

    let tag_store = Rc::new(RefCell::new(TagStore::load()));
    let alias_store = Rc::new(RefCell::new(AliasStore::load()));
    let clipboard: Rc<RefCell<Option<ClipboardOp>>> = Rc::new(RefCell::new(None));
    let dual_pane_enabled = Rc::new(Cell::new(false));
    let active_pane_idx = Rc::new(Cell::new(0usize));
    let path_edit_active = Rc::new(Cell::new(false));
    let ctrl_held = Rc::new(Cell::new(false));
    let git_gen = Arc::new(AtomicU64::new(0));
    let modal = ModalHost::new();
    let transfers = TransferManager::new();

    let tab_manager = Rc::new(RefCell::new(TabManager::new(
        PaneLocation::Directory(initial_dir),
        load_pinned_locations(),
        explicit_cli_target,
    )));
    let initial_tab_loc = tab_manager
        .borrow()
        .active_tab()
        .map(|t| t.snapshot.location.clone())
        .unwrap_or_else(|| PaneLocation::Directory(home_dir()));

    let toast = ToastController::new(&root);
    toast.add_overlay(modal.widget());

    // ── Left Sidebar ─────────────────────────────────────────────────────────
    let sidebar = GtkBox::new(Orientation::Vertical, 6);
    sidebar.add_css_class("files-sidebar");
    sidebar.set_size_request(SIDEBAR_WIDTH_PX, -1);
    sidebar.set_hexpand(false);
    sidebar.set_vexpand(true);

    let brand_handle = WindowHandle::new();
    let brand_box = GtkBox::new(Orientation::Horizontal, 8);
    brand_box.set_margin_top(14);
    brand_box.set_margin_bottom(6);
    brand_box.set_margin_start(14);
    brand_box.set_margin_end(14);

    let app_title = Label::new(Some("Gulf Files"));
    app_title.add_css_class("app-title");
    app_title.set_halign(Align::Start);
    app_title.set_xalign(0.0);
    brand_box.append(&app_title);
    brand_handle.set_child(Some(&brand_box));
    sidebar.append(&brand_handle);

    let nav_scroll = ScrolledWindow::new();
    nav_scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
    nav_scroll.set_overlay_scrolling(true);
    nav_scroll.set_vexpand(true);

    let nav_box = GtkBox::new(Orientation::Vertical, 3);
    nav_box.set_margin_start(10);
    nav_box.set_margin_end(10);
    nav_box.set_margin_bottom(8);

    let places_hdr = Label::new(Some("PLACES"));
    places_hdr.add_css_class("nav-section-header");
    places_hdr.set_halign(Align::Start);
    nav_box.append(&places_hdr);

    let home = home_dir();
    let places: Vec<(&str, &str, &str, PaneLocation)> = vec![
        ("Recent", "document-open-recent-symbolic", "gold", PaneLocation::Recent),
        ("Home", "user-home-symbolic", "teal", PaneLocation::Directory(home.clone())),
        ("Desktop", "user-desktop-symbolic", "indigo", PaneLocation::Directory(home.join("Desktop"))),
        ("Documents", "folder-documents-symbolic", "blue", PaneLocation::Directory(home.join("Documents"))),
        ("Downloads", "folder-download-symbolic", "emerald", PaneLocation::Directory(home.join("Downloads"))),
        ("Pictures", "folder-pictures-symbolic", "purple", PaneLocation::Directory(home.join("Pictures"))),
        ("Music", "folder-music-symbolic", "amber", PaneLocation::Directory(home.join("Music"))),
        ("Videos", "folder-videos-symbolic", "sky", PaneLocation::Directory(home.join("Videos"))),
        ("Trash", "user-trash-symbolic", "slate", PaneLocation::Trash),
    ];

    let place_buttons: Rc<RefCell<Vec<(PaneLocation, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let tag_buttons: Rc<RefCell<Vec<(TagColor, Button, Label)>>> = Rc::new(RefCell::new(Vec::new()));

    let tags_hdr = Label::new(Some("TAGS"));
    tags_hdr.add_css_class("nav-section-header");
    tags_hdr.set_halign(Align::Start);
    tags_hdr.set_margin_top(6);

    // Storage card pinned at sidebar bottom
    let storage_card = GtkBox::new(Orientation::Vertical, 6);
    storage_card.add_css_class("storage-card");
    storage_card.set_margin_start(10);
    storage_card.set_margin_end(10);
    storage_card.set_margin_bottom(12);

    let storage_hdr = GtkBox::new(Orientation::Horizontal, 6);
    let storage_title = Label::new(Some("STORAGE"));
    storage_title.add_css_class("nav-section-header");
    storage_title.set_halign(Align::Start);
    storage_title.set_hexpand(true);
    storage_hdr.append(&storage_title);
    storage_card.append(&storage_hdr);

    let storage_bar = ProgressBar::new();
    storage_bar.add_css_class("usage-bar");
    storage_bar.set_fraction(0.0);
    storage_card.append(&storage_bar);

    let storage_sub = Label::new(Some("Checking free space…"));
    storage_sub.add_css_class("storage-sub");
    storage_sub.set_halign(Align::Start);
    storage_sub.set_xalign(0.0);
    storage_card.append(&storage_sub);

    let drives_box = GtkBox::new(Orientation::Vertical, 4);
    drives_box.set_visible(false);
    storage_card.append(&drives_box);

    // ── Right Main Area: Single Unified Header Bar + Content + Drop Shelf ───
    let main_col = GtkBox::new(Orientation::Vertical, 0);
    main_col.add_css_class("content-pane");
    main_col.set_hexpand(true);
    main_col.set_vexpand(true);

    let header_bar = GtkBox::new(Orientation::Horizontal, 8);
    header_bar.add_css_class("files-header");
    header_bar.set_valign(Align::Center);

    // Left: Segmented Navigation Capsule (<, >, ^)
    let nav_capsule = GtkBox::new(Orientation::Horizontal, 1);
    nav_capsule.add_css_class("nav-capsule");
    nav_capsule.set_valign(Align::Center);

    let back_btn = Button::from_icon_name("go-previous-symbolic");
    back_btn.add_css_class("capsule-btn");
    back_btn.set_focusable(false);
    back_btn.set_tooltip_text(Some("Back (Alt+Left / Backspace)"));

    let fwd_btn = Button::from_icon_name("go-next-symbolic");
    fwd_btn.add_css_class("capsule-btn");
    fwd_btn.set_focusable(false);
    fwd_btn.set_tooltip_text(Some("Forward (Alt+Right)"));

    let up_btn = Button::from_icon_name("go-up-symbolic");
    up_btn.add_css_class("capsule-btn");
    up_btn.set_focusable(false);
    up_btn.set_tooltip_text(Some("Up (Alt+Up)"));

    nav_capsule.append(&back_btn);
    nav_capsule.append(&fwd_btn);
    nav_capsule.append(&up_btn);

    // Center (Expanding): Frosted Address & Breadcrumb Bar + Git Pill + Item Count + Inline Search
    let address_bar = GtkBox::new(Orientation::Horizontal, 6);
    address_bar.add_css_class("address-bar");
    address_bar.set_hexpand(true);
    address_bar.set_valign(Align::Center);

    let header_breadcrumbs = GtkBox::new(Orientation::Horizontal, 2);
    header_breadcrumbs.add_css_class("breadcrumb-bar");
    header_breadcrumbs.set_hexpand(true);
    header_breadcrumbs.set_halign(Align::Start);
    header_breadcrumbs.set_valign(Align::Center);

    let header_path_entry = Entry::new();
    header_path_entry.add_css_class("path-entry");
    header_path_entry.set_hexpand(true);
    header_path_entry.set_placeholder_text(Some("Enter path or @alias (e.g. @recent, @dl, @trash)"));
    header_path_entry.set_visible(false);

    let git_pill = Label::new(None);
    git_pill.add_css_class("git-pill");
    git_pill.set_valign(Align::Center);
    git_pill.set_visible(false);

    let header_count_pill = Label::new(Some("0 items"));
    header_count_pill.add_css_class("pane-count-pill");
    header_count_pill.set_valign(Align::Center);

    let filter_entry = Entry::new();
    filter_entry.add_css_class("filter-entry");
    filter_entry.set_placeholder_text(Some("Search…"));
    filter_entry.set_size_request(135, -1);
    filter_entry.set_visible(false);

    let subfolders_chip = Button::with_label("Subfolders");
    subfolders_chip.add_css_class("subfolders-chip");
    subfolders_chip.set_focusable(false);
    subfolders_chip.set_tooltip_text(Some("Search recursively across subfolders"));
    subfolders_chip.set_visible(false);

    let filter_toggle = Button::from_icon_name("system-search-symbolic");
    filter_toggle.add_css_class("inline-search-btn");
    filter_toggle.set_focusable(false);
    filter_toggle.set_tooltip_text(Some("Search folder (Ctrl+F)"));

    address_bar.append(&header_breadcrumbs);
    address_bar.append(&header_path_entry);
    address_bar.append(&git_pill);
    address_bar.append(&header_count_pill);
    address_bar.append(&filter_entry);
    address_bar.append(&subfolders_chip);
    address_bar.append(&filter_toggle);

    // Right Action Cluster: + New Tab (when tab strip hidden), Live Transfer Pill, Neutral Organize, View Switcher, Overflow (⋯), Window Controls
    let header_new_tab_btn = Button::with_label("+");
    header_new_tab_btn.add_css_class("tab-add-btn");
    header_new_tab_btn.set_focusable(false);
    header_new_tab_btn.set_tooltip_text(Some("New Tab (Ctrl+T)"));
    header_new_tab_btn.set_visible(false);

    let organize_btn = Button::with_label("Organize");
    organize_btn.add_css_class("toolbar-btn");
    organize_btn.set_focusable(false);
    organize_btn.set_tooltip_text(Some("Organize loose files into tidy folders"));

    let view_switcher = GtkBox::new(Orientation::Horizontal, 1);
    view_switcher.add_css_class("view-switcher");
    view_switcher.set_valign(Align::Center);

    let grid_view_btn = Button::from_icon_name("view-grid-symbolic");
    grid_view_btn.add_css_class("capsule-btn");
    grid_view_btn.set_focusable(false);
    grid_view_btn.set_tooltip_text(Some("Grid View"));

    let list_view_btn = Button::from_icon_name("view-list-symbolic");
    list_view_btn.add_css_class("capsule-btn");
    list_view_btn.set_focusable(false);
    list_view_btn.set_tooltip_text(Some("List View"));

    view_switcher.append(&grid_view_btn);
    view_switcher.append(&list_view_btn);

    let overflow_btn = Button::from_icon_name("view-more-symbolic");
    overflow_btn.add_css_class("toolbar-btn");
    overflow_btn.set_focusable(false);
    overflow_btn.set_tooltip_text(Some("More options"));

    let win_ctrl_box = {
        let win_c = win.clone();
        gulf_ui::window_controls(move || win_c.close())
    };

    header_bar.append(&nav_capsule);
    header_bar.append(&address_bar);
    header_bar.append(&header_new_tab_btn);
    header_bar.append(transfers.pill_widget());
    header_bar.append(&organize_btn);
    header_bar.append(&view_switcher);
    header_bar.append(&overflow_btn);
    header_bar.append(&win_ctrl_box);

    let header_handle = WindowHandle::new();
    header_handle.set_child(Some(&header_bar));

    // Slim frosted tab strip (auto-shown when 2+ tabs or any pinned tab exists)
    let tab_strip = GtkBox::new(Orientation::Horizontal, 4);
    tab_strip.add_css_class("tab-strip");
    tab_strip.set_valign(Align::Center);
    tab_strip.set_visible(false);

    // Dual-pane container (`gtk4::Paned`)
    let paned = Paned::new(Orientation::Horizontal);
    paned.set_hexpand(true);
    paned.set_vexpand(true);
    paned.set_shrink_start_child(false);
    paned.set_shrink_end_child(false);

    let left_slot: Rc<RefCell<Option<FilePane>>> = Rc::new(RefCell::new(None));
    let right_slot: Rc<RefCell<Option<FilePane>>> = Rc::new(RefCell::new(None));
    let shelf_slot: Rc<RefCell<Option<DropShelf>>> = Rc::new(RefCell::new(None));
    let overflow_pop_slot: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));
    let tab_pop_slot: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));

    let active_pane = {
        let l = left_slot.clone();
        let r = right_slot.clone();
        let idx = active_pane_idx.clone();
        let dual = dual_pane_enabled.clone();
        Rc::new(move || -> Option<FilePane> {
            let left_guard = l.borrow();
            let right_guard = r.borrow();
            select_active_pane(&left_guard, &right_guard, dual.get(), idx.get())
        })
    };

    let other_pane = {
        let l = left_slot.clone();
        let r = right_slot.clone();
        let idx = active_pane_idx.clone();
        Rc::new(move || -> Option<FilePane> {
            if idx.get() == 0 {
                r.borrow().clone()
            } else {
                l.borrow().clone()
            }
        })
    };

    let set_address_edit_mode = {
        let edit_flag = path_edit_active.clone();
        let crumbs = header_breadcrumbs.clone();
        let entry = header_path_entry.clone();
        let ap = active_pane.clone();
        Rc::new(move |edit: bool| {
            edit_flag.set(edit);
            crumbs.set_visible(!edit);
            entry.set_visible(edit);
            if edit {
                if let Some(pane) = ap() {
                    entry.set_text(&pane.location().display_input());
                }
                entry.grab_focus();
                entry.select_region(0, -1);
            }
        })
    };

    // Click empty area of address bar to enter edit mode (Ctrl+L equivalent)
    {
        let enter_edit = set_address_edit_mode.clone();
        let addr_click = GestureClick::new();
        addr_click.set_button(1);
        addr_click.connect_pressed(move |gesture, _, x, y| {
            let Some(widget) = gesture.widget() else {
                return;
            };
            if let Some(picked) = widget.pick(x, y, gtk4::PickFlags::DEFAULT) {
                if picked.ancestor(Button::static_type()).is_some()
                    || picked.ancestor(Entry::static_type()).is_some()
                {
                    return;
                }
            }
            enter_edit(true);
        });
        address_bar.add_controller(addr_click);
    }

    let refresh_tag_counts = {
        let store_c = tag_store.clone();
        let btns_c = tag_buttons.clone();
        Rc::new(move || {
            let store = store_c.borrow();
            for (tag, _, pill) in btns_c.borrow().iter() {
                let count = store.count_for_tag(*tag);
                pill.set_text(&count.to_string());
                pill.set_visible(count > 0);
            }
        })
    };

    let refresh_both_panes = {
        let l = left_slot.clone();
        let r = right_slot.clone();
        let rtc = refresh_tag_counts.clone();
        Rc::new(move || {
            let lp = { l.borrow().clone() };
            let rp = { r.borrow().clone() };
            if let Some(p) = lp {
                p.refresh();
            }
            if let Some(p) = rp {
                p.refresh();
            }
            rtc();
        })
    };

    let sync_header = {
        let active_p = active_pane.clone();
        let back_c = back_btn.clone();
        let fwd_c = fwd_btn.clone();
        let up_c = up_btn.clone();
        let grid_c = grid_view_btn.clone();
        let list_c = list_view_btn.clone();
        let org_c = organize_btn.clone();
        let place_btns = place_buttons.clone();
        let tag_btns = tag_buttons.clone();
        let git_lbl = git_pill.clone();
        let count_lbl = header_count_pill.clone();
        let crumbs = header_breadcrumbs.clone();
        let git_gen_c = git_gen.clone();
        let l = left_slot.clone();
        let r = right_slot.clone();
        let dual_c = dual_pane_enabled.clone();
        let idx_c = active_pane_idx.clone();

        Rc::new(move || {
            let Some(pane) = active_p() else {
                return;
            };
            let loc = pane.location();
            back_c.set_sensitive(pane.can_go_back());
            fwd_c.set_sensitive(pane.can_go_forward());
            up_c.set_sensitive(pane.can_go_up());
            org_c.set_sensitive(loc.as_dir().is_some());

            let n = pane.entry_count();
            count_lbl.set_text(&if n == 1 {
                "1 item".to_string()
            } else {
                format!("{} items", n)
            });

            let jump_cb: Rc<dyn Fn(PaneLocation)> = {
                let ap = active_p.clone();
                Rc::new(move |target| {
                    if let Some(p) = ap() {
                        p.navigate_to(target);
                    }
                })
            };
            rebuild_header_breadcrumbs(&crumbs, &loc, &jump_cb);

            let is_list = pane.view_mode() == ViewMode::List;
            gulf_ui::set_css_flag(&grid_c, "active", !is_list);
            gulf_ui::set_css_flag(&list_c, "active", is_list);

            if let (Some(lp), Some(rp)) = (l.borrow().as_ref(), r.borrow().as_ref()) {
                let d = dual_c.get();
                lp.set_show_header(d);
                rp.set_show_header(d);
                lp.set_active_highlight(d && idx_c.get() == 0);
                rp.set_active_highlight(d && idx_c.get() == 1);
            }

            for (ploc, btn) in place_btns.borrow().iter() {
                gulf_ui::set_css_flag(btn, "active", *ploc == loc);
            }
            for (tag, btn, _) in tag_btns.borrow().iter() {
                gulf_ui::set_css_flag(btn, "active", loc == PaneLocation::Tag(*tag));
            }

            let gen = git_gen_c.fetch_add(1, Ordering::AcqRel) + 1;
            if let Some(dir) = loc.as_dir().map(Path::to_path_buf) {
                let lbl = git_lbl.clone();
                let g_guard = git_gen_c.clone();
                spawn_bg(
                    move || probe_git_status(&dir),
                    move |status| {
                        if g_guard.load(Ordering::Acquire) != gen {
                            return;
                        }
                        if let Some(st) = status {
                            lbl.set_text(&st.pill_text());
                            gulf_ui::set_css_flag(&lbl, "git-pill-dirty", st.is_dirty());
                            lbl.set_visible(true);
                        } else {
                            lbl.set_visible(false);
                        }
                    },
                );
            } else {
                git_lbl.set_visible(false);
            }
        })
    };

    let open_quick_look: Rc<dyn Fn(PathBuf)> = {
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let xfer_c = transfers.clone();
        Rc::new(move |path: PathBuf| {
            if path.is_file() {
                record_opened_file(&path);
            }
            let m_close = modal_c.clone();
            let t_open = toast_c.clone();
            let t_ext = toast_c.clone();
            let r_ext = refresh_c.clone();
            let x_ext = xfer_c.clone();
            let card = build_quick_look_card(
                &path,
                move || m_close.close(),
                move |p| {
                    record_opened_file(&p);
                    if let Err(err) = open_detached(&p) {
                        t_open.show_error(&err);
                    }
                },
                move |p| {
                    let t_done = t_ext.clone();
                    let r_done = r_ext.clone();
                    x_ext.start_extract(p, move |snap| {
                        r_done();
                        if snap.status == TransferStatus::Done {
                            if let Some(msg) = snap.result_message {
                                t_done.show(&msg);
                            }
                        } else if let Some(err) = snap.error {
                            t_done.show_error(&err);
                        }
                    });
                },
            );
            modal_c.show(ModalKind::QuickLook, &card);
        })
    };

    let run_undo_organize: Rc<dyn Fn()> = {
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let sync_c = sync_header.clone();
        let modal_c = modal.clone();
        Rc::new(move || {
            modal_c.close();
            let t_done = toast_c.clone();
            let r_done = refresh_c.clone();
            let s_done = sync_c.clone();
            spawn_bg(
                move || undo_tidy(&default_manifest_path()),
                move |res| match res {
                    Ok(n) => {
                        r_done();
                        s_done();
                        t_done.show(&format!(
                            "Restored {} {}",
                            n,
                            if n == 1 { "file" } else { "files" }
                        ));
                    }
                    Err(err) => t_done.show_error(&err),
                },
            );
        })
    };

    let open_organize_dialog: Rc<dyn Fn()> = {
        let active_p = active_pane.clone();
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let sync_c = sync_header.clone();
        let undo_c = run_undo_organize.clone();
        Rc::new(move || {
            let Some(dir) = active_p().and_then(|p| p.current_dir()) else {
                toast_c.show_error("Open a folder to organize files.");
                return;
            };
            let plan = match plan_tidy(&dir) {
                Ok(p) => p,
                Err(err) => {
                    toast_c.show_error(&err);
                    return;
                }
            };
            let m_close = modal_c.clone();
            let m_apply = modal_c.clone();
            let t_apply = toast_c.clone();
            let r_apply = refresh_c.clone();
            let s_apply = sync_c.clone();
            let u_cb = undo_c.clone();
            let u_toast = undo_c.clone();
            let card = build_organize_dialog_card(
                &plan,
                has_last_tidy_manifest(),
                move || m_close.close(),
                move |planned| {
                    m_apply.close();
                    let t_done = t_apply.clone();
                    let r_done = r_apply.clone();
                    let s_done = s_apply.clone();
                    let u_done = u_toast.clone();
                    spawn_bg(
                        move || execute_tidy(&planned, &default_manifest_path()),
                        move |res| match res {
                            Ok(manifest) => {
                                r_done();
                                s_done();
                                let n = manifest.moves.len();
                                let u_click = u_done.clone();
                                t_done.show_with_action(
                                    &format!(
                                        "Organized {} {}",
                                        n,
                                        if n == 1 { "file" } else { "files" }
                                    ),
                                    "Undo",
                                    Duration::from_secs(6),
                                    move || u_click(),
                                );
                            }
                            Err(err) => t_done.show_error(&err),
                        },
                    );
                },
                move || u_cb(),
            );
            modal_c.show(ModalKind::Organize, &card);
        })
    };

    let open_permanent_delete_modal: Rc<dyn Fn(Vec<PathBuf>)> = {
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        Rc::new(move |paths: Vec<PathBuf>| {
            if paths.is_empty() {
                return;
            }
            let m_close = modal_c.clone();
            let m_del = modal_c.clone();
            let t_del = toast_c.clone();
            let r_del = refresh_c.clone();
            let p_del = paths.clone();
            let card = build_confirm_delete_card(
                &paths,
                move || m_close.close(),
                move || {
                    m_del.close();
                    let targets = p_del.clone();
                    let t_done = t_del.clone();
                    let r_done = r_del.clone();
                    spawn_bg(
                        move || -> Result<usize, String> {
                            let mut count = 0usize;
                            for p in targets {
                                if p.exists() {
                                    remove_path_permanent(&p)?;
                                    count += 1;
                                }
                            }
                            Ok(count)
                        },
                        move |res| match res {
                            Ok(n) => {
                                r_done();
                                t_done.show(&format!(
                                    "Permanently deleted {} {}",
                                    n,
                                    if n == 1 { "item" } else { "items" }
                                ));
                            }
                            Err(err) => t_done.show_error(&err),
                        },
                    );
                },
            );
            modal_c.show(ModalKind::Confirm, &card);
        })
    };

    let open_properties_modal: Rc<dyn Fn(PathBuf)> = {
        let modal_c = modal.clone();
        let tags_c = tag_store.clone();
        Rc::new(move |target: PathBuf| {
            let tags = tags_c.borrow().tags_for(&target);
            let m_close = modal_c.clone();
            let card = build_properties_card(&target, &tags, move || m_close.close());
            modal_c.show(ModalKind::Properties, &card);
        })
    };

    let open_rename_prompt: Rc<dyn Fn(PathBuf)> = {
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let tags_c = tag_store.clone();
        let refresh_c = refresh_both_panes.clone();
        let ap_focus = active_pane.clone();
        Rc::new(move |target: PathBuf| {
            let current_name = target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let stem_len = if target.is_dir() {
                current_name.chars().count() as i32
            } else {
                let (stem, _) = fs_ops::split_stem_ext(&current_name, false);
                stem.chars().count() as i32
            };
            let m_close = modal_c.clone();
            let m_sub = modal_c.clone();
            let t_sub = toast_c.clone();
            let ts_sub = tags_c.clone();
            let r_sub = refresh_c.clone();
            let ap_c = ap_focus.clone();
            let ap_sub = ap_focus.clone();
            let p_sub = target.clone();
            let (card, entry) = build_prompt_card(
                "Rename Item",
                "Enter a new name for this file or folder.",
                &current_name,
                "New name…",
                "Rename",
                move || {
                    m_close.close();
                    if let Some(p) = ap_c() {
                        p.focus_content();
                    }
                },
                move |val| match rename_entry(&p_sub, &val) {
                    Ok(new_path) => {
                        {
                            let mut ts = ts_sub.borrow_mut();
                            ts.rekey_path(&p_sub, &new_path);
                            let _ = ts.save();
                        }
                        m_sub.close();
                        r_sub();
                        if let Some(p) = ap_sub() {
                            p.select_single_path(&new_path);
                            p.focus_content();
                        }
                        t_sub.show("Renamed");
                    }
                    Err(err) => t_sub.show_error(&err),
                },
            );
            modal_c.show(ModalKind::Prompt, &card);
            entry.grab_focus();
            entry.select_region(0, stem_len);
        })
    };

    let open_with_dialog: Rc<dyn Fn(PathBuf)> = {
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let ap_focus = active_pane.clone();
        Rc::new(move |file_path: PathBuf| {
            let mime = detect_mime_type(&file_path);
            let m_c = modal_c.clone();
            let t_c = toast_c.clone();
            let ap_c = ap_focus.clone();
            let p_bg = file_path.clone();
            spawn_bg(scan_installed_apps, move |apps| {
                let m_close = m_c.clone();
                let m_launch = m_c.clone();
                let ap_close = ap_c.clone();
                let ap_launch = ap_c.clone();
                let t_launch = t_c.clone();
                let p_launch = p_bg.clone();
                let mime_launch = mime.clone();
                let card = build_open_with_card(
                    &p_bg,
                    &mime,
                    apps,
                    move || {
                        m_close.close();
                        if let Some(p) = ap_close() {
                            p.focus_content();
                        }
                    },
                    move |app, set_default| {
                        m_launch.close();
                        if let Some(p) = ap_launch() {
                            p.focus_content();
                        }
                        if let Err(err) = launch_desktop_app(&app, &p_launch) {
                            t_launch.show_error(&err);
                            return;
                        }
                        record_opened_file(&p_launch);
                        if set_default {
                            let id = app.desktop_id.clone();
                            let m_str = mime_launch.clone();
                            let app_name = app.name.clone();
                            let t_def = t_launch.clone();
                            spawn_bg(
                                move || set_default_app_for_mime(&id, &m_str),
                                move |res| match res {
                                    Ok(()) => {
                                        t_def.show(&format!("Set {} as default", app_name))
                                    }
                                    Err(err) => t_def.show_error(&err),
                                },
                            );
                        }
                    },
                );
                m_c.show(ModalKind::OpenWith, &card);
            });
        })
    };

    let open_new_folder_prompt: Rc<dyn Fn()> = {
        let active_p = active_pane.clone();
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        Rc::new(move || {
            let Some(dir) = active_p().and_then(|p| p.current_dir()) else {
                toast_c.show_error("Open a folder to create a new subfolder.");
                return;
            };
            let m_close = modal_c.clone();
            let m_sub = modal_c.clone();
            let t_sub = toast_c.clone();
            let r_sub = refresh_c.clone();
            let (card, entry) = build_prompt_card(
                "New Folder",
                "Create a folder inside the current location.",
                "New Folder",
                "Folder name…",
                "Create",
                move || m_close.close(),
                move |val| match create_folder(&dir, &val) {
                    Ok(_) => {
                        m_sub.close();
                        r_sub();
                        t_sub.show("Folder created");
                    }
                    Err(err) => t_sub.show_error(&err),
                },
            );
            modal_c.show(ModalKind::Prompt, &card);
            entry.grab_focus();
            entry.select_region(0, -1);
        })
    };

    let open_alias_prompt: Rc<dyn Fn(PathBuf)> = {
        let modal_c = modal.clone();
        let toast_c = toast.clone();
        let aliases_c = alias_store.clone();
        Rc::new(move |dir: PathBuf| {
            let suggestion = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("folder")
                .to_ascii_lowercase();
            let m_close = modal_c.clone();
            let m_sub = modal_c.clone();
            let t_sub = toast_c.clone();
            let a_sub = aliases_c.clone();
            let (card, entry) = build_prompt_card(
                "Bookmark as @Alias",
                "Jump here quickly anytime by typing @name in the address bar.",
                &suggestion,
                "e.g. work, bills, assets",
                "Save Alias",
                move || m_close.close(),
                move |val| {
                    let saved = {
                        let mut store = a_sub.borrow_mut();
                        let res = store.set_alias(&val, &dir);
                        if res.is_ok() {
                            let _ = store.save();
                        }
                        res
                    };
                    match saved {
                        Ok(clean) => {
                            m_sub.close();
                            t_sub.show(&format!("Saved @{}", clean));
                        }
                        Err(err) => t_sub.show_error(&err),
                    }
                },
            );
            modal_c.show(ModalKind::Prompt, &card);
            entry.grab_focus();
            entry.select_region(0, -1);
        })
    };

    let execute_paste: Rc<dyn Fn()> = {
        let active_p = active_pane.clone();
        let clip_c = clipboard.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let tags_c = tag_store.clone();
        let xfer_c = transfers.clone();
        Rc::new(move || {
            let Some(dest_dir) = active_p().and_then(|p| p.current_dir()) else {
                toast_c.show_error("Open a folder to paste items.");
                return;
            };
            let Some(op) = clip_c.borrow().clone() else {
                return;
            };
            match op {
                ClipboardOp::Copy(sources) => {
                    let t_done = toast_c.clone();
                    let r_done = refresh_c.clone();
                    xfer_c.start_copy(sources, dest_dir, move |snap| {
                        r_done();
                        match snap.status {
                            TransferStatus::Done => {
                                if let Some(msg) = snap.result_message {
                                    t_done.show(&msg);
                                }
                            }
                            TransferStatus::Cancelled => t_done.show("Copy cancelled"),
                            _ => {
                                if let Some(err) = snap.error {
                                    t_done.show_error(&err);
                                }
                            }
                        }
                    });
                }
                ClipboardOp::Cut(sources) => {
                    let t_done = toast_c.clone();
                    let r_done = refresh_c.clone();
                    let c_done = clip_c.clone();
                    let ts_done = tags_c.clone();
                    xfer_c.start_move(sources, dest_dir, move |snap| {
                        if snap.status == TransferStatus::Done {
                            {
                                let mut ts = ts_done.borrow_mut();
                                for (old, new) in &snap.moved_pairs {
                                    ts.rekey_path(old, new);
                                }
                                let _ = ts.save();
                            }
                            *c_done.borrow_mut() = None;
                            r_done();
                            if let Some(msg) = snap.result_message {
                                t_done.show(&msg);
                            }
                        } else if snap.status == TransferStatus::Cancelled {
                            r_done();
                            t_done.show("Move cancelled");
                        } else if let Some(err) = snap.error {
                            r_done();
                            t_done.show_error(&err);
                        }
                    });
                }
            }
        })
    };

    let resolve_and_navigate = {
        let active_p = active_pane.clone();
        let aliases_c = alias_store.clone();
        let ql_c = open_quick_look.clone();
        let toast_c = toast.clone();
        Rc::new(move |raw: String| {
            let Some(pane) = active_p() else {
                return;
            };
            let resolved = {
                let store = aliases_c.borrow();
                resolve_input(&raw, &home_dir(), &store)
            };
            match resolved {
                Some(ResolvedLocation::Recent) => pane.navigate_to(PaneLocation::Recent),
                Some(ResolvedLocation::Trash) => {
                    let _ = ensure_trash_dirs_in(&trash_root());
                    pane.navigate_to(PaneLocation::Trash);
                }
                Some(ResolvedLocation::Tag(tag)) => pane.navigate_to(PaneLocation::Tag(tag)),
                Some(ResolvedLocation::Path(p)) if p.is_dir() => {
                    pane.navigate_to(PaneLocation::Directory(p));
                }
                Some(ResolvedLocation::Path(p)) if p.is_file() => ql_c(p),
                _ => toast_c.show_error("Folder or @alias not found."),
            }
        })
    };

    // Wire header address bar Enter key
    {
        let enter_edit = set_address_edit_mode.clone();
        let resolve_c = resolve_and_navigate.clone();
        header_path_entry.connect_activate(move |entry| {
            let text = entry.text().to_string();
            enter_edit(false);
            resolve_c(text);
        });
    }

    let run_drop_transfer: Rc<dyn Fn(Vec<PathBuf>, PathBuf, bool)> = {
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let tags_c = tag_store.clone();
        let xfer_c = transfers.clone();
        Rc::new(move |sources: Vec<PathBuf>, dest: PathBuf, copy: bool| {
            let valid: Vec<PathBuf> = sources
                .into_iter()
                .filter(|src| {
                    if src == &dest || dest.starts_with(src) {
                        return false;
                    }
                    if !copy && src.parent() == Some(dest.as_path()) {
                        return false;
                    }
                    true
                })
                .collect();
            if valid.is_empty() {
                return;
            }
            if copy {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                xfer_c.start_copy(valid, dest, move |snap| {
                    r();
                    if snap.status == TransferStatus::Done {
                        if let Some(msg) = snap.result_message {
                            t.show(&msg);
                        }
                    } else if snap.status == TransferStatus::Cancelled {
                        t.show("Copy cancelled");
                    } else if let Some(err) = snap.error {
                        t.show_error(&err);
                    }
                });
            } else {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                let ts = tags_c.clone();
                xfer_c.start_move(valid, dest, move |snap| {
                    if snap.status == TransferStatus::Done {
                        {
                            let mut store = ts.borrow_mut();
                            for (old, new) in &snap.moved_pairs {
                                store.rekey_path(old, new);
                            }
                            let _ = store.save();
                        }
                        r();
                        if let Some(msg) = snap.result_message {
                            t.show(&msg);
                        }
                    } else if snap.status == TransferStatus::Cancelled {
                        r();
                        t.show("Move cancelled");
                    } else if let Some(err) = snap.error {
                        r();
                        t.show_error(&err);
                    }
                });
            }
        })
    };

    let tab_ui_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let call_rebuild_tabs: Rc<dyn Fn()> = {
        let slot = tab_ui_slot.clone();
        Rc::new(move || {
            let cb_opt = { slot.borrow().clone() };
            if let Some(cb) = cb_opt {
                cb();
            }
        })
    };

    let sync_active_tab_snapshot: Rc<dyn Fn()> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        Rc::new(move || {
            let snap = { ls.borrow().as_ref().map(|p| p.export_snapshot()) };
            if let Some(s) = snap {
                tm.borrow_mut().update_active_snapshot(s);
            }
        })
    };

    let switch_to_tab: Rc<dyn Fn(usize)> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        let sync_snap = sync_active_tab_snapshot.clone();
        let sync_c = sync_header.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |target_idx: usize| {
            sync_snap();
            let snap = { tm.borrow_mut().select_tab(target_idx).map(|t| t.snapshot.clone()) };
            if let Some(s) = snap {
                let lp = { ls.borrow().clone() };
                if let Some(pane) = lp {
                    pane.restore_snapshot(&s);
                }
                sync_c();
                rebuild();
            }
        })
    };

    let open_new_tab: Rc<dyn Fn(PaneLocation)> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        let sync_snap = sync_active_tab_snapshot.clone();
        let sync_c = sync_header.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |loc: PaneLocation| {
            sync_snap();
            let snap = {
                let mut mgr = tm.borrow_mut();
                let idx = mgr.open_tab(loc, true);
                mgr.tabs().get(idx).map(|t| t.snapshot.clone())
            };
            if let Some(s) = snap {
                let lp = { ls.borrow().clone() };
                if let Some(pane) = lp {
                    pane.restore_snapshot(&s);
                }
                sync_c();
                rebuild();
            }
        })
    };

    let close_tab_at: Rc<dyn Fn(usize)> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        let win_c = win.clone();
        let toast_c = toast.clone();
        let sync_snap = sync_active_tab_snapshot.clone();
        let sync_c = sync_header.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |idx: usize| {
            sync_snap();
            let (res, snap) = {
                let mut mgr = tm.borrow_mut();
                let r = mgr.close_tab(idx);
                let s = mgr.active_tab().map(|t| t.snapshot.clone());
                (r, s)
            };
            match res {
                CloseTabResult::LastTabCloseWindow => win_c.close(),
                CloseTabResult::PinnedBlocked => {
                    toast_c.show("Unpin this tab before closing it");
                }
                CloseTabResult::Switched(_) => {
                    if let Some(s) = snap {
                        let lp = { ls.borrow().clone() };
                        if let Some(pane) = lp {
                            pane.restore_snapshot(&s);
                        }
                    }
                    sync_c();
                    rebuild();
                }
            }
        })
    };

    let cycle_tab: Rc<dyn Fn(bool)> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        let sync_snap = sync_active_tab_snapshot.clone();
        let sync_c = sync_header.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |forward: bool| {
            let count = tm.borrow().tabs().len();
            if count <= 1 {
                return;
            }
            sync_snap();
            let snap = {
                let mut mgr = tm.borrow_mut();
                if forward {
                    mgr.cycle_next();
                } else {
                    mgr.cycle_prev();
                }
                mgr.active_tab().map(|t| t.snapshot.clone())
            };
            if let Some(s) = snap {
                let lp = { ls.borrow().clone() };
                if let Some(pane) = lp {
                    pane.restore_snapshot(&s);
                }
                sync_c();
                rebuild();
            }
        })
    };

    let toggle_pin_tab: Rc<dyn Fn(usize)> = {
        let tm = tab_manager.clone();
        let toast_c = toast.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |idx: usize| {
            let (pinned_res, pinned_locs) = {
                let mut mgr = tm.borrow_mut();
                let res = mgr.toggle_pin(idx);
                (res, mgr.pinned_locations())
            };
            if let Some(is_pinned) = pinned_res {
                if let Err(err) = save_pinned_locations(&pinned_locs) {
                    toast_c.show_error(&err);
                } else {
                    toast_c.show(if is_pinned {
                        "Tab pinned"
                    } else {
                        "Tab unpinned"
                    });
                }
                rebuild();
            }
        })
    };

    let close_other_tabs_fn: Rc<dyn Fn(usize)> = {
        let tm = tab_manager.clone();
        let ls = left_slot.clone();
        let sync_snap = sync_active_tab_snapshot.clone();
        let sync_c = sync_header.clone();
        let rebuild = call_rebuild_tabs.clone();
        Rc::new(move |keep_idx: usize| {
            sync_snap();
            let snap = {
                let mut mgr = tm.borrow_mut();
                mgr.close_other_tabs(keep_idx);
                mgr.active_tab().map(|t| t.snapshot.clone())
            };
            if let Some(s) = snap {
                let lp = { ls.borrow().clone() };
                if let Some(pane) = lp {
                    pane.restore_snapshot(&s);
                }
            }
            sync_c();
            rebuild();
        })
    };

    let rebuild_tab_strip: Rc<dyn Fn()> = {
        let strip = tab_strip.clone();
        let hdr_add = header_new_tab_btn.clone();
        let tm = tab_manager.clone();
        let pop_slot = tab_pop_slot.clone();
        let switch_c = switch_to_tab.clone();
        let open_c = open_new_tab.clone();
        let close_c = close_tab_at.clone();
        let pin_c = toggle_pin_tab.clone();
        let close_oth_c = close_other_tabs_fn.clone();
        let ap = active_pane.clone();

        Rc::new(move || {
            let old_pop = { pop_slot.borrow_mut().take() };
            if let Some(p) = old_pop {
                p.popdown();
                p.unparent();
            }
            while let Some(child) = strip.first_child() {
                strip.remove(&child);
            }

            let (tabs_vec, active_idx, show_strip) = {
                let mgr = tm.borrow();
                (mgr.tabs().to_vec(), mgr.active_index(), mgr.should_show_strip())
            };

            strip.set_visible(show_strip);
            hdr_add.set_visible(!show_strip);
            if !show_strip {
                return;
            }

            for (idx, tab) in tabs_vec.iter().enumerate() {
                let pill = GtkBox::new(Orientation::Horizontal, 5);
                pill.add_css_class("tab-pill");
                gulf_ui::set_css_flag(&pill, "active", idx == active_idx);
                pill.set_valign(Align::Center);

                if tab.pinned {
                    let pin_ico = Image::from_icon_name("view-pin-symbolic");
                    pin_ico.set_pixel_size(12);
                    pill.append(&pin_ico);
                } else {
                    let ico_name = match &tab.snapshot.location {
                        PaneLocation::Recent => "document-open-recent-symbolic",
                        PaneLocation::Trash => "user-trash-symbolic",
                        PaneLocation::Tag(_) => "starred-symbolic",
                        PaneLocation::Directory(_) => "folder-symbolic",
                    };
                    let ico = Image::from_icon_name(ico_name);
                    ico.set_pixel_size(13);
                    pill.append(&ico);
                }

                let lbl = Label::new(Some(&tab_title(&tab.snapshot.location)));
                lbl.add_css_class("tab-pill-label");
                lbl.set_ellipsize(pango::EllipsizeMode::End);
                lbl.set_max_width_chars(18);
                lbl.set_single_line_mode(true);
                pill.append(&lbl);

                if !tab.pinned && tabs_vec.len() > 1 {
                    let x_btn = Button::with_label("×");
                    x_btn.add_css_class("tab-close-btn");
                    x_btn.set_focusable(false);
                    x_btn.set_tooltip_text(Some("Close Tab (Ctrl+W)"));
                    let cc = close_c.clone();
                    x_btn.connect_clicked(move |_| cc(idx));
                    pill.append(&x_btn);
                }

                // Left-click pill to switch tabs
                {
                    let sw = switch_c.clone();
                    let lclick = GestureClick::new();
                    lclick.set_button(1);
                    lclick.connect_pressed(move |_, _, _, _| {
                        sw(idx);
                    });
                    pill.add_controller(lclick);
                }

                // Middle-click unpinned pill to close
                if !tab.pinned {
                    let cc = close_c.clone();
                    let mclick = GestureClick::new();
                    mclick.set_button(2);
                    mclick.connect_pressed(move |gesture, _, _, _| {
                        gesture.set_state(gtk4::EventSequenceState::Claimed);
                        cc(idx);
                    });
                    pill.add_controller(mclick);
                }

                // Right-click context popover (Pin/Unpin, Duplicate, Close, Close Others)
                {
                    let is_pinned = tab.pinned;
                    let loc_dup = tab.snapshot.location.clone();
                    let tab_count = tabs_vec.len();
                    let pill_c = pill.clone();
                    let slot_c = pop_slot.clone();
                    let pc = pin_c.clone();
                    let oc = open_c.clone();
                    let cc = close_c.clone();
                    let coc = close_oth_c.clone();

                    let rclick = GestureClick::new();
                    rclick.set_button(3);
                    rclick.connect_pressed(move |gesture, _, x, y| {
                        gesture.set_state(gtk4::EventSequenceState::Claimed);
                        let old = { slot_c.borrow_mut().take() };
                        if let Some(p) = old {
                            p.popdown();
                            p.unparent();
                        }
                        let pop = Popover::new();
                        pop.add_css_class("context-popover");
                        pop.set_has_arrow(false);
                        pop.set_parent(&pill_c);
                        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                        {
                            let sc = slot_c.clone();
                            pop.connect_closed(move |p| {
                                let mut g = sc.borrow_mut();
                                if g.as_ref() == Some(p) {
                                    g.take();
                                }
                            });
                        }

                        let box_v = GtkBox::new(Orientation::Vertical, 2);
                        box_v.set_size_request(185, -1);

                        let mk_btn = |text: &str| -> Button {
                            let b = Button::new();
                            b.add_css_class("context-menu-btn");
                            let l = Label::new(Some(text));
                            l.set_halign(Align::Start);
                            l.set_xalign(0.0);
                            b.set_child(Some(&l));
                            b
                        };

                        let pin_btn = mk_btn(if is_pinned { "Unpin Tab" } else { "Pin Tab" });
                        {
                            let pop_x = pop.clone();
                            let pc_x = pc.clone();
                            pin_btn.connect_clicked(move |_| {
                                pop_x.popdown();
                                pc_x(idx);
                            });
                        }
                        box_v.append(&pin_btn);

                        let dup_btn = mk_btn("Duplicate Tab");
                        {
                            let pop_x = pop.clone();
                            let oc_x = oc.clone();
                            let loc_x = loc_dup.clone();
                            dup_btn.connect_clicked(move |_| {
                                pop_x.popdown();
                                oc_x(loc_x.clone());
                            });
                        }
                        box_v.append(&dup_btn);

                        if !is_pinned && tab_count > 1 {
                            box_v.append(&gulf_ui::divider());
                            let cl_btn = mk_btn("Close Tab");
                            {
                                let pop_x = pop.clone();
                                let cc_x = cc.clone();
                                cl_btn.connect_clicked(move |_| {
                                    pop_x.popdown();
                                    cc_x(idx);
                                });
                            }
                            box_v.append(&cl_btn);
                        }

                        if tab_count > 1 {
                            let co_btn = mk_btn("Close Other Tabs");
                            {
                                let pop_x = pop.clone();
                                let coc_x = coc.clone();
                                co_btn.connect_clicked(move |_| {
                                    pop_x.popdown();
                                    coc_x(idx);
                                });
                            }
                            box_v.append(&co_btn);
                        }

                        pop.set_child(Some(&box_v));
                        *slot_c.borrow_mut() = Some(pop.clone());
                        pop.popup();
                    });
                    pill.add_controller(rclick);
                }

                strip.append(&pill);
            }

            let add_btn = Button::with_label("+");
            add_btn.add_css_class("tab-add-btn");
            add_btn.set_focusable(false);
            add_btn.set_tooltip_text(Some("New Tab (Ctrl+T)"));
            {
                let oc = open_c.clone();
                let ap_c = ap.clone();
                add_btn.connect_clicked(move |_| {
                    let loc = ap_c()
                        .map(|p| p.location())
                        .unwrap_or_else(|| PaneLocation::Directory(home_dir()));
                    oc(loc);
                });
            }
            strip.append(&add_btn);

            let drag_spacer = WindowHandle::new();
            drag_spacer.set_hexpand(true);
            strip.append(&drag_spacer);
        })
    };
    *tab_ui_slot.borrow_mut() = Some(rebuild_tab_strip.clone());

    let make_pane_action_handler = {
        let active_p = active_pane.clone();
        let other_p = other_pane.clone();
        let shelf_c = shelf_slot.clone();
        let clip_c = clipboard.clone();
        let toast_c = toast.clone();
        let tags_c = tag_store.clone();
        let refresh_c = refresh_both_panes.clone();
        let sync_c = sync_header.clone();
        let ql_c = open_quick_look.clone();
        let ow_c = open_with_dialog.clone();
        let tab_open_c = open_new_tab.clone();
        let drop_c = run_drop_transfer.clone();
        let rename_c = open_rename_prompt.clone();
        let mkdir_c = open_new_folder_prompt.clone();
        let alias_c = open_alias_prompt.clone();
        let paste_c = execute_paste.clone();
        let del_c = open_permanent_delete_modal.clone();
        let prop_c = open_properties_modal.clone();
        let resolve_c = resolve_and_navigate.clone();
        let xfer_c = transfers.clone();

        move |action: PaneAction| match action {
            PaneAction::EntriesUpdated => sync_c(),
            PaneAction::OpenExternal(p) => {
                record_opened_file(&p);
                if let Err(err) = open_detached(&p) {
                    toast_c.show_error(&err);
                }
            }
            PaneAction::OpenWith(p) => ow_c(p),
            PaneAction::OpenInNewTab(loc) => tab_open_c(loc),
            PaneAction::QuickLook(p) => ql_c(p),
            PaneAction::CopyToOtherPane(paths) => {
                let Some(dest) = other_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder in the other pane first.");
                    return;
                };
                drop_c(paths, dest, true);
            }
            PaneAction::MoveToOtherPane(paths) => {
                let Some(dest) = other_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder in the other pane first.");
                    return;
                };
                drop_c(paths, dest, false);
            }
            PaneAction::DropTransfer {
                sources,
                dest,
                copy,
            } => drop_c(sources, dest, copy),
            PaneAction::PinToShelf(paths) => {
                if let Some(shelf) = shelf_c.borrow().as_ref() {
                    let added = shelf.pin_paths(&paths);
                    if added > 0 {
                        toast_c.show(&format!("Pinned {} to Drop Shelf", added));
                    } else {
                        toast_c.show("Already on Drop Shelf");
                    }
                }
            }
            PaneAction::CopyClipboard(paths) => {
                let n = paths.len();
                *clip_c.borrow_mut() = Some(ClipboardOp::Copy(paths));
                toast_c.show(&format!("Copied {} {}", n, if n == 1 { "item" } else { "items" }));
            }
            PaneAction::CutClipboard(paths) => {
                let n = paths.len();
                *clip_c.borrow_mut() = Some(ClipboardOp::Cut(paths));
                toast_c.show(&format!("Cut {} {}", n, if n == 1 { "item" } else { "items" }));
            }
            PaneAction::PasteClipboard => paste_c(),
            PaneAction::Rename(p) => rename_c(p),
            PaneAction::Trash(paths) => {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                spawn_bg(
                    move || -> Result<usize, String> {
                        let mut count = 0usize;
                        for p in paths {
                            move_to_trash(&p)?;
                            count += 1;
                        }
                        Ok(count)
                    },
                    move |res| match res {
                        Ok(n) => {
                            r();
                            t.show(&format!("Moved {} to Trash", n));
                        }
                        Err(err) => t.show_error(&err),
                    },
                );
            }
            PaneAction::PermanentDelete(paths) => del_c(paths),
            PaneAction::RestoreTrash(name) => {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                spawn_bg(
                    move || restore_from_trash(&name),
                    move |res| match res {
                        Ok(_) => {
                            r();
                            t.show("Restored from Trash");
                        }
                        Err(err) => t.show_error(&err),
                    },
                );
            }
            PaneAction::DeleteTrashForever(name) => {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                spawn_bg(
                    move || delete_from_trash(&name),
                    move |res| match res {
                        Ok(()) => {
                            r();
                            t.show("Deleted permanently");
                        }
                        Err(err) => t.show_error(&err),
                    },
                );
            }
            PaneAction::EmptyTrash => {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                spawn_bg(empty_trash, move |res| match res {
                    Ok(n) => {
                        r();
                        t.show(&format!("Emptied Trash ({} removed)", n));
                    }
                    Err(err) => t.show_error(&err),
                });
            }
            PaneAction::SmartExtract(p) => {
                let t = toast_c.clone();
                let r = refresh_c.clone();
                xfer_c.start_extract(p, move |snap| {
                    r();
                    if snap.status == TransferStatus::Done {
                        if let Some(msg) = snap.result_message {
                            t.show(&msg);
                        }
                    } else if let Some(err) = snap.error {
                        t.show_error(&err);
                    }
                });
            }
            PaneAction::OpenTerminal(dir) => {
                if let Err(err) = open_in_terminal(&dir) {
                    toast_c.show_error(&err);
                }
            }
            PaneAction::OpenContainingFolder(file_path) => {
                if let (Some(parent), Some(pane)) =
                    (file_path.parent().map(Path::to_path_buf), active_p())
                {
                    pane.navigate_to(PaneLocation::Directory(parent));
                    pane.select_single_path(&file_path);
                }
            }
            PaneAction::Properties(p) => prop_c(p),
            PaneAction::NewFolder => mkdir_c(),
            PaneAction::NewDocument(template) => {
                let Some(dir) = active_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder to create a document.");
                    return;
                };
                match create_document_from_template(&dir, template) {
                    Ok(created) => {
                        refresh_c();
                        if let Some(pane) = active_p() {
                            pane.select_single_path(&created);
                        }
                        rename_c(created);
                    }
                    Err(err) => toast_c.show_error(&err),
                }
            }
            PaneAction::ToggleTag(p, tag) => {
                let added = {
                    let mut store = tags_c.borrow_mut();
                    let on = store.toggle_tag(&p, tag);
                    let _ = store.save();
                    on
                };
                refresh_c();
                toast_c.show(&if added {
                    format!("Tagged as {}", tag.label())
                } else {
                    format!("Removed {} tag", tag.label())
                });
            }
            PaneAction::BookmarkAlias(dir) => alias_c(dir),
            PaneAction::ResolvePathInput(raw) => resolve_c(raw),
        }
    };

    let left_pane = FilePane::new(
        initial_tab_loc,
        PaneCallbacks {
            on_focus: {
                let idx_c = active_pane_idx.clone();
                let sync_c = sync_header.clone();
                Rc::new(move || {
                    if idx_c.replace(0) != 0 {
                        sync_c();
                    }
                })
            },
            on_navigate: {
                let sync_c = sync_header.clone();
                let sync_snap = sync_active_tab_snapshot.clone();
                let rebuild = call_rebuild_tabs.clone();
                Rc::new(move |_| {
                    sync_snap();
                    sync_c();
                    rebuild();
                })
            },
            on_action: Rc::new(make_pane_action_handler.clone()),
            is_dual_pane: {
                let d = dual_pane_enabled.clone();
                Rc::new(move || d.get())
            },
            tag_store: tag_store.clone(),
            ctrl_held: ctrl_held.clone(),
        },
    );

    let right_pane = FilePane::new(
        PaneLocation::Directory(home_dir()),
        PaneCallbacks {
            on_focus: {
                let idx_c = active_pane_idx.clone();
                let sync_c = sync_header.clone();
                Rc::new(move || {
                    if idx_c.replace(1) != 1 {
                        sync_c();
                    }
                })
            },
            on_navigate: {
                let sync_c = sync_header.clone();
                Rc::new(move |_| sync_c())
            },
            on_action: Rc::new(make_pane_action_handler),
            is_dual_pane: {
                let d = dual_pane_enabled.clone();
                Rc::new(move || d.get())
            },
            tag_store: tag_store.clone(),
            ctrl_held: ctrl_held.clone(),
        },
    );

    *left_slot.borrow_mut() = Some(left_pane.clone());
    *right_slot.borrow_mut() = Some(right_pane.clone());

    paned.set_start_child(Some(left_pane.widget()));
    paned.set_end_child(None::<&GtkBox>);

    // Now that both pane slots are wired, populate initial left pane entries cleanly.
    left_pane.refresh();

    // Populate Sidebar Places (auto-ensuring standard directories & Trash exist on click)
    for (label, icon, badge, loc) in places {
        let btn = gulf_ui::sidebar_nav_button(icon, badge, label);
        btn.set_focusable(false);
        let active_p = active_pane.clone();
        let target = loc.clone();
        btn.connect_clicked(move |_| {
            match &target {
                PaneLocation::Directory(dir) => {
                    let _ = ensure_dir_exists(dir);
                }
                PaneLocation::Trash => {
                    let _ = ensure_trash_dirs_in(&trash_root());
                }
                PaneLocation::Recent | PaneLocation::Tag(_) => {}
            }
            if let Some(pane) = active_p() {
                pane.navigate_to(target.clone());
                pane.focus_content();
            }
        });

        // Native Drag-and-Drop onto sidebar Places (Directories and Trash)
        if matches!(loc, PaneLocation::Directory(_) | PaneLocation::Trash) {
            let dt = DropTarget::new(
                String::static_type(),
                gdk::DragAction::MOVE | gdk::DragAction::COPY,
            );
            {
                let b_e = btn.clone();
                let loc_e = loc.clone();
                let ctrl_e = ctrl_held.clone();
                dt.connect_enter(move |target_dt, _, _| {
                    b_e.add_css_class("drop-target-hover");
                    if loc_e == PaneLocation::Trash {
                        return gdk::DragAction::MOVE;
                    }
                    let offered = target_dt
                        .current_drop()
                        .map(|d| d.actions())
                        .unwrap_or(gdk::DragAction::MOVE);
                    if ctrl_e.get() || offered == gdk::DragAction::COPY {
                        gdk::DragAction::COPY
                    } else {
                        gdk::DragAction::MOVE
                    }
                });
            }
            {
                let loc_m = loc.clone();
                let ctrl_m = ctrl_held.clone();
                dt.connect_motion(move |target_dt, _, _| {
                    if loc_m == PaneLocation::Trash {
                        return gdk::DragAction::MOVE;
                    }
                    let offered = target_dt
                        .current_drop()
                        .map(|d| d.actions())
                        .unwrap_or(gdk::DragAction::MOVE);
                    if ctrl_m.get() || offered == gdk::DragAction::COPY {
                        gdk::DragAction::COPY
                    } else {
                        gdk::DragAction::MOVE
                    }
                });
            }
            {
                let b_l = btn.clone();
                dt.connect_leave(move |_| {
                    b_l.remove_css_class("drop-target-hover");
                });
            }
            {
                let b_d = btn.clone();
                let loc_d = loc.clone();
                let ctrl_d = ctrl_held.clone();
                let drop_fn = run_drop_transfer.clone();
                let toast_d = toast.clone();
                let refresh_d = refresh_both_panes.clone();
                dt.connect_drop(move |target_dt, value, _, _| {
                    b_d.remove_css_class("drop-target-hover");
                    let Ok(raw) = value.get::<String>() else {
                        return false;
                    };
                    let sources = decode_drag_paths(&raw);
                    if sources.is_empty() {
                        return false;
                    }
                    match &loc_d {
                        PaneLocation::Trash => {
                            let t = toast_d.clone();
                            let r = refresh_d.clone();
                            spawn_bg(
                                move || -> Result<usize, String> {
                                    let mut count = 0usize;
                                    for p in sources {
                                        move_to_trash(&p)?;
                                        count += 1;
                                    }
                                    Ok(count)
                                },
                                move |res| match res {
                                    Ok(n) => {
                                        r();
                                        t.show(&format!("Moved {} to Trash", n));
                                    }
                                    Err(err) => t.show_error(&err),
                                },
                            );
                            true
                        }
                        PaneLocation::Directory(dest) => {
                            let offered = target_dt
                                .current_drop()
                                .map(|d| d.actions())
                                .unwrap_or(gdk::DragAction::MOVE);
                            let copy = ctrl_d.get() || offered == gdk::DragAction::COPY;
                            drop_fn(sources, dest.clone(), copy);
                            true
                        }
                        _ => false,
                    }
                });
            }
            btn.add_controller(dt);
        }

        nav_box.append(&btn);
        place_buttons.borrow_mut().push((loc, btn));
    }

    // Populate Sidebar Tags
    nav_box.append(&tags_hdr);
    for tag in TagColor::ALL {
        let btn = Button::new();
        btn.add_css_class("tag-nav-btn");
        btn.set_focusable(false);
        btn.set_halign(Align::Fill);
        btn.set_hexpand(true);

        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_valign(Align::Center);
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("tag-dot");
        dot.add_css_class(tag.dot_class());
        dot.set_valign(Align::Center);

        let lbl = Label::new(Some(tag.label()));
        lbl.set_halign(Align::Start);
        lbl.set_xalign(0.0);
        lbl.set_hexpand(true);

        let count_pill = Label::new(Some("0"));
        count_pill.add_css_class("tag-count-pill");
        count_pill.set_visible(false);

        row.append(&dot);
        row.append(&lbl);
        row.append(&count_pill);
        btn.set_child(Some(&row));

        let active_p = active_pane.clone();
        btn.connect_clicked(move |_| {
            if let Some(pane) = active_p() {
                pane.navigate_to(PaneLocation::Tag(tag));
            }
        });
        nav_box.append(&btn);
        tag_buttons.borrow_mut().push((tag, btn, count_pill));
    }

    nav_scroll.set_child(Some(&nav_box));
    sidebar.append(&nav_scroll);
    sidebar.append(&storage_card);

    // Floating Drop Shelf (completely hidden when empty)
    let shelf = DropShelf::new(ShelfCallbacks {
        on_move_all: {
            let active_p = active_pane.clone();
            let toast_c = toast.clone();
            let refresh_c = refresh_both_panes.clone();
            let tags_c = tag_store.clone();
            let s_slot = shelf_slot.clone();
            let xfer_c = transfers.clone();
            Rc::new(move |paths| {
                let Some(dest) = active_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder to move shelf items here.");
                    return;
                };
                let t = toast_c.clone();
                let r = refresh_c.clone();
                let ts = tags_c.clone();
                let s_done = s_slot.clone();
                xfer_c.start_move(paths, dest, move |snap| {
                    if snap.status == TransferStatus::Done {
                        {
                            let mut store = ts.borrow_mut();
                            for (old, new) in &snap.moved_pairs {
                                store.rekey_path(old, new);
                            }
                            let _ = store.save();
                        }
                        let sh_opt = { s_done.borrow().clone() };
                        if let Some(sh) = sh_opt {
                            sh.clear();
                        }
                        r();
                        t.show(&format!("Moved {} items from Shelf", snap.moved_pairs.len()));
                    } else if snap.status == TransferStatus::Cancelled {
                        r();
                        t.show("Move cancelled");
                    } else if let Some(err) = snap.error {
                        r();
                        t.show_error(&err);
                    }
                });
            })
        },
        on_copy_all: {
            let active_p = active_pane.clone();
            let toast_c = toast.clone();
            let refresh_c = refresh_both_panes.clone();
            let s_slot = shelf_slot.clone();
            let xfer_c = transfers.clone();
            Rc::new(move |paths| {
                let Some(dest) = active_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder to copy shelf items here.");
                    return;
                };
                let t = toast_c.clone();
                let r = refresh_c.clone();
                let s_done = s_slot.clone();
                xfer_c.start_copy(paths, dest, move |snap| {
                    if snap.status == TransferStatus::Done {
                        let sh_opt = { s_done.borrow().clone() };
                        if let Some(sh) = sh_opt {
                            sh.clear();
                        }
                        r();
                        if let Some(msg) = snap.result_message {
                            t.show(&msg);
                        }
                    } else if snap.status == TransferStatus::Cancelled {
                        r();
                        t.show("Copy cancelled");
                    } else if let Some(err) = snap.error {
                        r();
                        t.show_error(&err);
                    }
                });
            })
        },
        on_archive: {
            let active_p = active_pane.clone();
            let toast_c = toast.clone();
            let refresh_c = refresh_both_panes.clone();
            let s_slot = shelf_slot.clone();
            let xfer_c = transfers.clone();
            Rc::new(move |paths, use_zip| {
                let Some(dest) = active_p().and_then(|p| p.current_dir()) else {
                    toast_c.show_error("Open a folder to save the archive.");
                    return;
                };
                let t = toast_c.clone();
                let r = refresh_c.clone();
                let s_done = s_slot.clone();
                xfer_c.start_archive(paths, dest, "shelf-archive", use_zip, move |snap| {
                    if snap.status == TransferStatus::Done {
                        let sh_opt = { s_done.borrow().clone() };
                        if let Some(sh) = sh_opt {
                            sh.clear();
                        }
                        r();
                        if let Some(msg) = snap.result_message {
                            t.show(&msg);
                        }
                    } else if let Some(err) = snap.error {
                        t.show_error(&err);
                    }
                });
            })
        },
    });
    *shelf_slot.borrow_mut() = Some(shelf.clone());

    let toggle_dual_pane = {
        let dual_c = dual_pane_enabled.clone();
        let paned_c = paned.clone();
        let right_c = right_pane.clone();
        let idx_c = active_pane_idx.clone();
        let sync_c = sync_header.clone();
        Rc::new(move || {
            let next = !dual_c.get();
            dual_c.set(next);
            if next {
                paned_c.set_end_child(Some(right_c.widget()));
                right_c.refresh();
                let half = (paned_c.width() / 2).max(300);
                paned_c.set_position(half);
            } else {
                paned_c.set_end_child(None::<&GtkBox>);
                idx_c.set(0);
            }
            sync_c();
        })
    };

    // Header button wiring
    {
        let ap = active_pane.clone();
        back_btn.connect_clicked(move |_| {
            if let Some(p) = ap() {
                p.go_back();
            }
        });
    }
    {
        let ap = active_pane.clone();
        fwd_btn.connect_clicked(move |_| {
            if let Some(p) = ap() {
                p.go_forward();
            }
        });
    }
    {
        let ap = active_pane.clone();
        up_btn.connect_clicked(move |_| {
            if let Some(p) = ap() {
                p.go_up();
            }
        });
    }
    {
        let oc = open_new_tab.clone();
        let ap = active_pane.clone();
        header_new_tab_btn.connect_clicked(move |_| {
            let loc = ap()
                .map(|p| p.location())
                .unwrap_or_else(|| PaneLocation::Directory(home_dir()));
            oc(loc);
        });
    }
    {
        let fe = filter_entry.clone();
        let sc = subfolders_chip.clone();
        let ap = active_pane.clone();
        filter_toggle.connect_clicked(move |btn| {
            let show = !WidgetExt::is_visible(&fe);
            fe.set_visible(show);
            sc.set_visible(show);
            gulf_ui::set_css_flag(btn, "active", show);
            if show {
                fe.grab_focus();
            } else {
                fe.set_text("");
                gulf_ui::set_css_flag(&sc, "active", false);
                if let Some(p) = ap() {
                    p.set_recursive_search(false);
                    p.set_filter("");
                    p.focus_content();
                }
            }
        });
    }
    {
        let ap = active_pane.clone();
        subfolders_chip.connect_clicked(move |btn| {
            if let Some(p) = ap() {
                let next = !p.is_recursive_search();
                gulf_ui::set_css_flag(btn, "active", next);
                p.set_recursive_search(next);
            }
        });
    }
    {
        let ap = active_pane.clone();
        filter_entry.connect_changed(move |entry| {
            if let Some(p) = ap() {
                p.set_filter(&entry.text());
            }
        });
    }
    {
        let org = open_organize_dialog.clone();
        organize_btn.connect_clicked(move |_| org());
    }
    {
        let ap = active_pane.clone();
        let sync_c = sync_header.clone();
        grid_view_btn.connect_clicked(move |_| {
            if let Some(p) = ap() {
                p.set_view_mode(ViewMode::Grid);
                sync_c();
            }
        });
    }
    {
        let ap = active_pane.clone();
        let sync_c = sync_header.clone();
        list_view_btn.connect_clicked(move |_| {
            if let Some(p) = ap() {
                p.set_view_mode(ViewMode::List);
                sync_c();
            }
        });
    }

    // Overflow Menu (⋯): Split View, New Folder, Show Hidden, Sort, Undo Organize
    {
        let pop_slot = overflow_pop_slot.clone();
        let dual_c = dual_pane_enabled.clone();
        let tdp = toggle_dual_pane.clone();
        let mk = open_new_folder_prompt.clone();
        let ap = active_pane.clone();
        let sync_c = sync_header.clone();
        let undo_c = run_undo_organize.clone();

        overflow_btn.connect_clicked(move |btn| {
            let old_pop = { pop_slot.borrow_mut().take() };
            if let Some(old) = old_pop {
                old.popdown();
                old.unparent();
                return;
            }
            let Some(cur_pane) = ap() else {
                return;
            };
            let pop = Popover::new();
            pop.add_css_class("context-popover");
            pop.set_has_arrow(false);
            pop.set_parent(btn);
            {
                let slot_c = pop_slot.clone();
                pop.connect_closed(move |p| {
                    let mut g = slot_c.borrow_mut();
                    if g.as_ref() == Some(p) {
                        g.take();
                    }
                });
            }

            let box_v = GtkBox::new(Orientation::Vertical, 2);
            box_v.set_size_request(215, -1);

            let mk_item = |text: &str| -> Button {
                let b = Button::new();
                b.add_css_class("context-menu-btn");
                let lbl = Label::new(Some(text));
                lbl.set_halign(Align::Start);
                lbl.set_xalign(0.0);
                b.set_child(Some(&lbl));
                b
            };

            let split_txt = if dual_c.get() {
                "✓  Split View  (F3)"
            } else {
                "Split View  (F3)"
            };
            let split_item = mk_item(split_txt);
            {
                let pop_c = pop.clone();
                let tdp_c = tdp.clone();
                split_item.connect_clicked(move |_| {
                    pop_c.popdown();
                    tdp_c();
                });
            }
            box_v.append(&split_item);

            let new_dir_item = mk_item("New Folder  (Ctrl+Shift+N)");
            {
                let pop_c = pop.clone();
                let mk_c = mk.clone();
                new_dir_item.connect_clicked(move |_| {
                    pop_c.popdown();
                    mk_c();
                });
            }
            box_v.append(&new_dir_item);

            let hidden_txt = if cur_pane.show_hidden() {
                "✓  Show Hidden  (Ctrl+H)"
            } else {
                "Show Hidden  (Ctrl+H)"
            };
            let hidden_item = mk_item(hidden_txt);
            {
                let pop_c = pop.clone();
                let ap_c = ap.clone();
                let sc = sync_c.clone();
                hidden_item.connect_clicked(move |_| {
                    pop_c.popdown();
                    if let Some(p) = ap_c() {
                        p.set_show_hidden(!p.show_hidden());
                        sc();
                    }
                });
            }
            box_v.append(&hidden_item);

            box_v.append(&gulf_ui::divider());
            let sort_hdr = Label::new(Some("Sort by"));
            sort_hdr.add_css_class("file-meta-label");
            sort_hdr.set_halign(Align::Start);
            sort_hdr.set_margin_start(8);
            sort_hdr.set_margin_top(2);
            box_v.append(&sort_hdr);

            let (active_col, active_dir) = cur_pane.sort_state();
            for col in SortColumn::ALL {
                let text = if col == active_col {
                    format!("{}  {}", col.label(), active_dir.arrow())
                } else {
                    col.label().to_string()
                };
                let item = mk_item(&text);
                let pop_c = pop.clone();
                let ap_c = ap.clone();
                item.connect_clicked(move |_| {
                    pop_c.popdown();
                    if let Some(p) = ap_c() {
                        p.toggle_sort(col);
                    }
                });
                box_v.append(&item);
            }

            if has_last_tidy_manifest() {
                box_v.append(&gulf_ui::divider());
                let undo_item = mk_item("Undo Last Organize");
                let pop_c = pop.clone();
                let u_c = undo_c.clone();
                undo_item.connect_clicked(move |_| {
                    pop_c.popdown();
                    u_c();
                });
                box_v.append(&undo_item);
            }

            pop.set_child(Some(&box_v));
            *pop_slot.borrow_mut() = Some(pop.clone());
            pop.popup();
        });
    }

    // Assemble main window
    main_col.append(&header_handle);
    main_col.append(&tab_strip);
    main_col.append(&paned);
    main_col.append(shelf.widget());
    root.append(&sidebar);
    root.append(&main_col);
    win.set_child(Some(toast.overlay()));

    // Global Windows & Deepin keyboard shortcuts (strictly guarded while typing!)
    let key_ctrl = EventControllerKey::new();
    key_ctrl.set_propagation_phase(PropagationPhase::Capture);
    {
        let ch_rel = ctrl_held.clone();
        key_ctrl.connect_key_released(move |_, key, _, _| {
            if key == gdk::Key::Control_L || key == gdk::Key::Control_R {
                ch_rel.set(false);
            }
        });
    }
    {
        let win_c = win.clone();
        let modal_c = modal.clone();
        let ap = active_pane.clone();
        let tdp = toggle_dual_pane.clone();
        let ql = open_quick_look.clone();
        let ren = open_rename_prompt.clone();
        let mk = open_new_folder_prompt.clone();
        let del_perm = open_permanent_delete_modal.clone();
        let props = open_properties_modal.clone();
        let paste_c = execute_paste.clone();
        let clip_c = clipboard.clone();
        let shelf_c = shelf_slot.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_both_panes.clone();
        let sync_c = sync_header.clone();
        let fe = filter_entry.clone();
        let sc = subfolders_chip.clone();
        let ft = filter_toggle.clone();
        let set_edit = set_address_edit_mode.clone();
        let edit_flag = path_edit_active.clone();
        let ch_press = ctrl_held.clone();
        let tab_new = open_new_tab.clone();
        let tab_close = close_tab_at.clone();
        let tab_cycle = cycle_tab.clone();
        let tm = tab_manager.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Control_L || key == gdk::Key::Control_R {
                ch_press.set(true);
            } else {
                ch_press.set(mods.contains(gdk::ModifierType::CONTROL_MASK));
            }
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = mods.contains(gdk::ModifierType::ALT_MASK);
            let typing = is_text_input_focused(&win_c);

            if key == gdk::Key::Escape {
                if modal_c.is_open() {
                    modal_c.close();
                    if let Some(p) = ap() {
                        p.focus_content();
                    }
                    return glib::Propagation::Stop;
                }
                if edit_flag.get() {
                    set_edit(false);
                    if let Some(p) = ap() {
                        p.focus_content();
                    }
                    return glib::Propagation::Stop;
                }
                if let Some(p) = ap() {
                    if p.is_path_entry_focused() {
                        p.set_path_edit_mode(false);
                        p.focus_content();
                        return glib::Propagation::Stop;
                    }
                }
                if WidgetExt::is_visible(&fe) {
                    fe.set_text("");
                    fe.set_visible(false);
                    sc.set_visible(false);
                    gulf_ui::set_css_flag(&sc, "active", false);
                    gulf_ui::set_css_flag(&ft, "active", false);
                    if let Some(p) = ap() {
                        p.set_recursive_search(false);
                        p.set_filter("");
                        p.focus_content();
                    }
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            if modal_c.kind() == ModalKind::QuickLook && key == gdk::Key::space {
                modal_c.close();
                if let Some(p) = ap() {
                    p.focus_content();
                }
                return glib::Propagation::Stop;
            }

            if modal_c.is_open() {
                return glib::Propagation::Proceed;
            }

            if key == gdk::Key::F3 {
                tdp();
                return glib::Propagation::Stop;
            }

            if ctrl && (key == gdk::Key::l || key == gdk::Key::L) {
                set_edit(true);
                return glib::Propagation::Stop;
            }

            if ctrl && (key == gdk::Key::f || key == gdk::Key::F) {
                fe.set_visible(true);
                sc.set_visible(true);
                gulf_ui::set_css_flag(&ft, "active", true);
                fe.grab_focus();
                return glib::Propagation::Stop;
            }

            // Tab shortcuts (Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+Shift+Tab)
            if ctrl && !alt && (key == gdk::Key::t || key == gdk::Key::T) {
                let loc = ap()
                    .map(|p| p.location())
                    .unwrap_or_else(|| PaneLocation::Directory(home_dir()));
                tab_new(loc);
                return glib::Propagation::Stop;
            }
            if ctrl && !alt && (key == gdk::Key::w || key == gdk::Key::W) {
                let active_i = tm.borrow().active_index();
                tab_close(active_i);
                return glib::Propagation::Stop;
            }
            if ctrl && !alt && key == gdk::Key::ISO_Left_Tab {
                tab_cycle(false);
                return glib::Propagation::Stop;
            }
            if ctrl && !alt && key == gdk::Key::Tab {
                tab_cycle(!shift);
                return glib::Propagation::Stop;
            }

            // NEVER intercept Backspace, Arrows, Space, Type-Ahead, etc. while any text input has focus.
            if typing {
                return glib::Propagation::Proceed;
            }

            let Some(pane) = ap() else {
                return glib::Propagation::Proceed;
            };

            if !ctrl && !alt {
                let nav_dir = match key {
                    gdk::Key::Left => Some(NavDirection::Left),
                    gdk::Key::Right => Some(NavDirection::Right),
                    gdk::Key::Up => Some(NavDirection::Up),
                    gdk::Key::Down => Some(NavDirection::Down),
                    gdk::Key::Home => Some(NavDirection::Home),
                    gdk::Key::End => Some(NavDirection::End),
                    _ => None,
                };
                if let Some(dir) = nav_dir {
                    pane.navigate_keyboard(dir, shift);
                    return glib::Propagation::Stop;
                }
            }

            if key == gdk::Key::BackSpace {
                if pane.can_go_back() {
                    pane.go_back();
                } else if pane.can_go_up() {
                    pane.go_up();
                }
                return glib::Propagation::Stop;
            }

            if ctrl && (key == gdk::Key::a || key == gdk::Key::A) {
                pane.select_all();
                return glib::Propagation::Stop;
            }

            if alt && (key == gdk::Key::Return || key == gdk::Key::KP_Enter) {
                if let Some(entry) = pane.selected_entry() {
                    props(entry.path);
                } else if let Some(dir) = pane.current_dir() {
                    props(dir);
                }
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::space {
                if let Some(entry) = pane.selected_entry() {
                    if entry.trash_name.is_none() {
                        ql(entry.path);
                        return glib::Propagation::Stop;
                    }
                }
            }

            if key == gdk::Key::F2 {
                if let Some(entry) = pane.selected_entry() {
                    if entry.trash_name.is_none() {
                        ren(entry.path);
                        return glib::Propagation::Stop;
                    }
                }
            }

            if key == gdk::Key::F5 || (ctrl && (key == gdk::Key::r || key == gdk::Key::R)) {
                refresh_c();
                sync_c();
                return glib::Propagation::Stop;
            }

            if key == gdk::Key::Delete {
                let paths = pane.selected_paths();
                if !paths.is_empty() && pane.current_dir().is_some() {
                    if shift {
                        del_perm(paths);
                    } else {
                        let t = toast_c.clone();
                        let r = refresh_c.clone();
                        spawn_bg(
                            move || -> Result<usize, String> {
                                let mut c = 0usize;
                                for p in paths {
                                    move_to_trash(&p)?;
                                    c += 1;
                                }
                                Ok(c)
                            },
                            move |res| match res {
                                Ok(n) => {
                                    r();
                                    t.show(&format!("Moved {} to Trash", n));
                                }
                                Err(err) => t.show_error(&err),
                            },
                        );
                    }
                    return glib::Propagation::Stop;
                }
            }

            if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
                pane.activate_selected();
                return glib::Propagation::Stop;
            }

            if alt && key == gdk::Key::Left {
                pane.go_back();
                return glib::Propagation::Stop;
            }
            if alt && key == gdk::Key::Right {
                pane.go_forward();
                return glib::Propagation::Stop;
            }
            if alt && key == gdk::Key::Up {
                pane.go_up();
                return glib::Propagation::Stop;
            }

            if ctrl && shift && (key == gdk::Key::n || key == gdk::Key::N) {
                mk();
                return glib::Propagation::Stop;
            }

            if ctrl && (key == gdk::Key::h || key == gdk::Key::H) {
                pane.set_show_hidden(!pane.show_hidden());
                sync_c();
                return glib::Propagation::Stop;
            }

            if ctrl && (key == gdk::Key::b || key == gdk::Key::B) {
                let paths = pane.selected_paths();
                if !paths.is_empty() {
                    let sh_opt = { shelf_c.borrow().clone() };
                    if let Some(sh) = sh_opt {
                        let added = sh.pin_paths(&paths);
                        if added > 0 {
                            toast_c.show(&format!("Pinned {} to Drop Shelf", added));
                        } else {
                            toast_c.show("Already on Drop Shelf");
                        }
                    }
                    return glib::Propagation::Stop;
                }
            }

            if ctrl && (key == gdk::Key::c || key == gdk::Key::C) {
                let paths = pane.selected_paths();
                if !paths.is_empty() {
                    let n = paths.len();
                    *clip_c.borrow_mut() = Some(ClipboardOp::Copy(paths));
                    toast_c.show(&format!("Copied {} {}", n, if n == 1 { "item" } else { "items" }));
                    return glib::Propagation::Stop;
                }
            }

            if ctrl && (key == gdk::Key::x || key == gdk::Key::X) {
                let paths = pane.selected_paths();
                if !paths.is_empty() {
                    let n = paths.len();
                    *clip_c.borrow_mut() = Some(ClipboardOp::Cut(paths));
                    toast_c.show(&format!("Cut {} {}", n, if n == 1 { "item" } else { "items" }));
                    return glib::Propagation::Stop;
                }
            }

            if ctrl && (key == gdk::Key::v || key == gdk::Key::V) {
                paste_c();
                return glib::Propagation::Stop;
            }

            // Type-ahead find on printable filename characters (guarded against text inputs above)
            if !ctrl && !alt {
                if let Some(ch) = key.to_unicode() {
                    if ch.is_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                        pane.typeahead_char(ch);
                        return glib::Propagation::Stop;
                    }
                }
            }

            glib::Propagation::Proceed
        });
    }
    win.add_controller(key_ctrl);

    // Populate storage usage & mounted drives asynchronously (with Safe Eject & D&D)
    let drive_pop_slot: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));
    let refresh_storage_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let refresh_storage_and_drives: Rc<dyn Fn()> = {
        let bar_c = storage_bar.clone();
        let sub_c = storage_sub.clone();
        let drives_c = drives_box.clone();
        let ap = active_pane.clone();
        let ls = left_slot.clone();
        let rs = right_slot.clone();
        let toast_c = toast.clone();
        let pop_slot = drive_pop_slot.clone();
        let ctrl_c = ctrl_held.clone();
        let drop_fn = run_drop_transfer.clone();
        let self_slot = refresh_storage_slot.clone();

        Rc::new(move || {
            let home_bg = home_dir();
            let bar_x = bar_c.clone();
            let sub_x = sub_c.clone();
            let drives_x = drives_c.clone();
            let ap_x = ap.clone();
            let ls_x = ls.clone();
            let rs_x = rs.clone();
            let toast_x = toast_c.clone();
            let pop_x = pop_slot.clone();
            let ctrl_x = ctrl_c.clone();
            let drop_x = drop_fn.clone();
            let self_x = self_slot.clone();

            spawn_bg(
                move || (query_disk_usage(&home_bg), list_mounted_drives()),
                move |(usage, drives)| {
                    if let Some((total, avail)) = usage {
                        let used = total.saturating_sub(avail);
                        let frac = if total > 0 {
                            (used as f64 / total as f64).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        bar_x.set_fraction(frac);
                        gulf_ui::set_css_flag(&bar_x, "usage-warn", frac >= 0.78 && frac < 0.90);
                        gulf_ui::set_css_flag(&bar_x, "usage-crit", frac >= 0.90);
                        sub_x.set_text(&format!(
                            "{} free of {}",
                            format_size(avail),
                            format_size(total)
                        ));
                    } else {
                        sub_x.set_text("Storage ready");
                    }

                    while let Some(child) = drives_x.first_child() {
                        drives_x.remove(&child);
                    }

                    if !drives.is_empty() {
                        for (name, path) in drives {
                            let row_wrap = GtkBox::new(Orientation::Horizontal, 4);
                            row_wrap.add_css_class("drive-row");

                            let btn = Button::new();
                            btn.add_css_class("drive-btn");
                            btn.set_focusable(false);
                            btn.set_hexpand(true);
                            let inner = GtkBox::new(Orientation::Horizontal, 6);
                            let ico = Image::from_icon_name("drive-removable-media-symbolic");
                            ico.set_pixel_size(14);
                            let lbl = Label::new(Some(&name));
                            lbl.set_ellipsize(pango::EllipsizeMode::End);
                            lbl.set_halign(Align::Start);
                            inner.append(&ico);
                            inner.append(&lbl);
                            btn.set_child(Some(&inner));

                            {
                                let ap_d = ap_x.clone();
                                let p_d = path.clone();
                                btn.connect_clicked(move |_| {
                                    if let Some(pane) = ap_d() {
                                        pane.navigate_to(PaneLocation::Directory(p_d.clone()));
                                        pane.focus_content();
                                    }
                                });
                            }

                            // Allow dropping files directly onto removable USB drives
                            {
                                let dt = DropTarget::new(
                                    String::static_type(),
                                    gdk::DragAction::MOVE | gdk::DragAction::COPY,
                                );
                                let b_e = btn.clone();
                                let c_e = ctrl_x.clone();
                                dt.connect_enter(move |target_dt, _, _| {
                                    b_e.add_css_class("drop-target-hover");
                                    let offered = target_dt
                                        .current_drop()
                                        .map(|d| d.actions())
                                        .unwrap_or(gdk::DragAction::MOVE);
                                    if c_e.get() || offered == gdk::DragAction::COPY {
                                        gdk::DragAction::COPY
                                    } else {
                                        gdk::DragAction::MOVE
                                    }
                                });
                                let c_m = ctrl_x.clone();
                                dt.connect_motion(move |target_dt, _, _| {
                                    let offered = target_dt
                                        .current_drop()
                                        .map(|d| d.actions())
                                        .unwrap_or(gdk::DragAction::MOVE);
                                    if c_m.get() || offered == gdk::DragAction::COPY {
                                        gdk::DragAction::COPY
                                    } else {
                                        gdk::DragAction::MOVE
                                    }
                                });
                                let b_l = btn.clone();
                                dt.connect_leave(move |_| {
                                    b_l.remove_css_class("drop-target-hover");
                                });
                                let b_dp = btn.clone();
                                let c_dp = ctrl_x.clone();
                                let d_fn = drop_x.clone();
                                let dest_dp = path.clone();
                                dt.connect_drop(move |target_dt, value, _, _| {
                                    b_dp.remove_css_class("drop-target-hover");
                                    let Ok(raw) = value.get::<String>() else {
                                        return false;
                                    };
                                    let sources = decode_drag_paths(&raw);
                                    if sources.is_empty() {
                                        return false;
                                    }
                                    let offered = target_dt
                                        .current_drop()
                                        .map(|d| d.actions())
                                        .unwrap_or(gdk::DragAction::MOVE);
                                    let copy = c_dp.get() || offered == gdk::DragAction::COPY;
                                    d_fn(sources, dest_dp.clone(), copy);
                                    true
                                });
                                btn.add_controller(dt);
                            }

                            let trigger_eject: Rc<dyn Fn()> = {
                                let p_ej = path.clone();
                                let ls_ej = ls_x.clone();
                                let rs_ej = rs_x.clone();
                                let t_ej = toast_x.clone();
                                let s_ej = self_x.clone();
                                Rc::new(move || {
                                    let fallback = PaneLocation::Directory(home_dir());
                                    if let Some(lp) = ls_ej.borrow().clone() {
                                        if let Some(cur) = lp.current_dir() {
                                            if cur.starts_with(&p_ej) {
                                                lp.navigate_to(fallback.clone());
                                            }
                                        }
                                    }
                                    if let Some(rp) = rs_ej.borrow().clone() {
                                        if let Some(cur) = rp.current_dir() {
                                            if cur.starts_with(&p_ej) {
                                                rp.navigate_to(fallback.clone());
                                            }
                                        }
                                    }
                                    let p_bg = p_ej.clone();
                                    let t_done = t_ej.clone();
                                    let s_done = s_ej.clone();
                                    spawn_bg(
                                        move || safe_eject_mount(&p_bg),
                                        move |res| {
                                            match res {
                                                Ok(msg) => t_done.show(&msg),
                                                Err(err) => t_done.show_error(&err),
                                            }
                                            let cb_opt = { s_done.borrow().clone() };
                                            if let Some(cb) = cb_opt {
                                                cb();
                                            }
                                        },
                                    );
                                })
                            };

                            // Right-click context popover on drive button
                            {
                                let b_r = btn.clone();
                                let pop_s = pop_x.clone();
                                let ap_r = ap_x.clone();
                                let p_r = path.clone();
                                let ej_r = trigger_eject.clone();
                                let rclick = GestureClick::new();
                                rclick.set_button(3);
                                rclick.connect_pressed(move |gesture, _, x, y| {
                                    gesture.set_state(gtk4::EventSequenceState::Claimed);
                                    let old = { pop_s.borrow_mut().take() };
                                    if let Some(p) = old {
                                        p.popdown();
                                        p.unparent();
                                    }
                                    let pop = Popover::new();
                                    pop.add_css_class("context-popover");
                                    pop.set_has_arrow(false);
                                    pop.set_parent(&b_r);
                                    pop.set_pointing_to(Some(&gdk::Rectangle::new(
                                        x as i32, y as i32, 1, 1,
                                    )));
                                    {
                                        let ps = pop_s.clone();
                                        pop.connect_closed(move |p| {
                                            let mut g = ps.borrow_mut();
                                            if g.as_ref() == Some(p) {
                                                g.take();
                                            }
                                        });
                                    }
                                    let box_v = GtkBox::new(Orientation::Vertical, 2);
                                    box_v.set_size_request(190, -1);

                                    let open_b = Button::new();
                                    open_b.add_css_class("context-menu-btn");
                                    let ol = Label::new(Some("Open"));
                                    ol.set_halign(Align::Start);
                                    open_b.set_child(Some(&ol));
                                    {
                                        let pop_o = pop.clone();
                                        let ap_o = ap_r.clone();
                                        let p_o = p_r.clone();
                                        open_b.connect_clicked(move |_| {
                                            pop_o.popdown();
                                            if let Some(pane) = ap_o() {
                                                pane.navigate_to(PaneLocation::Directory(
                                                    p_o.clone(),
                                                ));
                                            }
                                        });
                                    }

                                    let eject_b = Button::new();
                                    eject_b.add_css_class("context-menu-btn");
                                    eject_b.add_css_class("danger");
                                    let el = Label::new(Some("Safe Eject / Unmount"));
                                    el.set_halign(Align::Start);
                                    eject_b.set_child(Some(&el));
                                    {
                                        let pop_e = pop.clone();
                                        let ej_c = ej_r.clone();
                                        eject_b.connect_clicked(move |_| {
                                            pop_e.popdown();
                                            ej_c();
                                        });
                                    }

                                    box_v.append(&open_b);
                                    box_v.append(&eject_b);
                                    pop.set_child(Some(&box_v));
                                    *pop_s.borrow_mut() = Some(pop.clone());
                                    pop.popup();
                                });
                                btn.add_controller(rclick);
                            }

                            let eject_btn = Button::from_icon_name("media-eject-symbolic");
                            eject_btn.add_css_class("drive-eject-btn");
                            eject_btn.set_focusable(false);
                            eject_btn.set_tooltip_text(Some("Safe Eject / Unmount"));
                            {
                                let ej_c = trigger_eject;
                                eject_btn.connect_clicked(move |_| ej_c());
                            }

                            row_wrap.append(&btn);
                            row_wrap.append(&eject_btn);
                            drives_x.append(&row_wrap);
                        }
                        drives_x.set_visible(true);
                    } else {
                        drives_x.set_visible(false);
                    }
                },
            );
        })
    };
    *refresh_storage_slot.borrow_mut() = Some(refresh_storage_and_drives.clone());
    refresh_storage_and_drives();

    rebuild_tab_strip();
    refresh_tag_counts();
    sync_header();
    win.present();
    left_pane.focus_content();
}

fn main() -> ExitCode {
    let parsed_cli = match parse_cli_args() {
        Ok(val) => val,
        Err(code) => return code,
    };
    let explicit_cli_target = parsed_cli.is_some();
    let initial_dir = parsed_cli.unwrap_or_else(home_dir);

    glib::set_prgname(Some("gulf-files"));
    glib::set_application_name("Gulf Files");

    let app = Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |application| {
        build_ui(application, initial_dir.clone(), explicit_cli_target);
    });

    let gtk_code = app.run_with_args::<&str>(&[]);
    if gtk_code == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_active_pane_never_panics_before_slots_are_populated() {
        // Reproduces the exact startup condition where a callback fires before
        // `left_slot` / `right_slot` are assigned: must return `None` cleanly.
        let empty_left: Option<&str> = None;
        let empty_right: Option<&str> = None;
        assert_eq!(select_active_pane(&empty_left, &empty_right, false, 0), None);
        assert_eq!(select_active_pane(&empty_left, &empty_right, true, 1), None);

        // Partial and full initialization across single-pane and dual-pane modes.
        let left = Some("left");
        let right = Some("right");
        assert_eq!(select_active_pane(&left, &empty_right, false, 0), Some("left"));
        assert_eq!(select_active_pane(&left, &empty_right, true, 1), Some("left"));
        assert_eq!(select_active_pane(&empty_left, &right, false, 0), Some("right"));
        assert_eq!(select_active_pane(&left, &right, false, 1), Some("left"));
        assert_eq!(select_active_pane(&left, &right, true, 0), Some("left"));
        assert_eq!(select_active_pane(&left, &right, true, 1), Some("right"));
    }
}
