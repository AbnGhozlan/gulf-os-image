//! Chunked background file transfers with live progress, speed, cancellation,
//! and an animated header transfer pill (hidden when idle).

use crate::fs_ops::{
    collision_safe_path, create_archive, format_size, remove_path_permanent, smart_extract,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Label, Orientation, Popover, ProgressBar,
};
use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const CHUNK_SIZE: usize = 256 * 1024;
const MAX_RECENT_JOBS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    Cancelled,
    Io(String),
}

impl TransferError {
    pub fn message(&self) -> String {
        match self {
            TransferError::Cancelled => "Transfer cancelled.".to_string(),
            TransferError::Io(msg) => msg.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferStatus {
    Running,
    Done,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone)]
pub struct TransferSnapshot {
    pub transferred: u64,
    pub total: u64,
    pub indeterminate: bool,
    pub current_item: String,
    pub status: TransferStatus,
    pub error: Option<String>,
    pub result_message: Option<String>,
    pub moved_pairs: Vec<(PathBuf, PathBuf)>,
}

// ── Pure Math & Formatting Helpers ───────────────────────────────────────────

pub fn compute_transfer_percent(transferred: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    ((transferred as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
}

pub fn compute_transfer_speed(transferred: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.001 || transferred == 0 {
        return 0.0;
    }
    transferred as f64 / elapsed_secs
}

pub fn format_transfer_speed(bytes_per_sec: f64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes_per_sec <= 0.0 {
        "0 B/s".to_string()
    } else if bytes_per_sec < KB {
        format!("{:.0} B/s", bytes_per_sec)
    } else if bytes_per_sec < MB {
        format!("{:.1} KB/s", bytes_per_sec / KB)
    } else if bytes_per_sec < GB {
        format!("{:.1} MB/s", bytes_per_sec / MB)
    } else {
        format!("{:.2} GB/s", bytes_per_sec / GB)
    }
}

pub fn format_transfer_bytes(transferred: u64, total: u64) -> String {
    format!("{} / {}", format_size(transferred), format_size(total))
}

pub fn format_transfer_pill_label(percent: f64, speed_bps: f64, indeterminate: bool) -> String {
    if indeterminate {
        return "Working…".to_string();
    }
    let pct = percent.round().clamp(0.0, 100.0) as u32;
    if speed_bps > 0.0 {
        format!("{}% • {}", pct, format_transfer_speed(speed_bps))
    } else {
        format!("{}%", pct)
    }
}

// ── Chunked Filesystem Engine ────────────────────────────────────────────────

pub fn calculate_total_bytes(sources: &[PathBuf]) -> u64 {
    let mut total = 0u64;
    let mut stack = sources.to_vec();
    while let Some(path) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            if let Ok(entries) = fs::read_dir(&path) {
                for entry in entries.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

pub fn copy_file_chunked(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    on_chunk: &mut impl FnMut(u64),
) -> Result<(), TransferError> {
    if cancel.load(Ordering::Acquire) {
        return Err(TransferError::Cancelled);
    }
    let src_meta = fs::metadata(src)
        .map_err(|e| TransferError::Io(format!("Could not read '{}': {}", src.display(), e)))?;
    let mut reader = File::open(src)
        .map_err(|e| TransferError::Io(format!("Could not open '{}': {}", src.display(), e)))?;
    let mut writer = File::create(dst)
        .map_err(|e| TransferError::Io(format!("Could not create '{}': {}", dst.display(), e)))?;

    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        if cancel.load(Ordering::Acquire) {
            drop(writer);
            let _ = fs::remove_file(dst);
            return Err(TransferError::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(writer);
                let _ = fs::remove_file(dst);
                return Err(TransferError::Io(format!(
                    "Could not read '{}': {}",
                    src.display(),
                    e
                )));
            }
        };
        if let Err(e) = writer.write_all(&buf[..n]) {
            drop(writer);
            let _ = fs::remove_file(dst);
            return Err(TransferError::Io(format!(
                "Could not write '{}': {}",
                dst.display(),
                e
            )));
        }
        on_chunk(n as u64);
    }
    let _ = writer.flush();
    let _ = fs::set_permissions(dst, src_meta.permissions());
    Ok(())
}

pub fn copy_recursive_chunked(
    src: &Path,
    dst: &Path,
    cancel: &AtomicBool,
    on_file: &mut impl FnMut(&str),
    on_chunk: &mut impl FnMut(u64),
) -> Result<(), TransferError> {
    if cancel.load(Ordering::Acquire) {
        return Err(TransferError::Cancelled);
    }
    let meta = fs::symlink_metadata(src)
        .map_err(|e| TransferError::Io(format!("Could not read '{}': {}", src.display(), e)))?;

    if meta.is_dir() && !meta.file_type().is_symlink() {
        if let (Ok(c_src), Ok(c_dst)) = (
            src.canonicalize(),
            dst.parent().map(|p| p.canonicalize()).transpose(),
        ) {
            if let Some(parent_canon) = c_dst {
                if parent_canon.starts_with(&c_src) {
                    return Err(TransferError::Io(
                        "Cannot copy a folder into itself.".to_string(),
                    ));
                }
            }
        }
        fs::create_dir_all(dst).map_err(|e| {
            TransferError::Io(format!("Could not create folder '{}': {}", dst.display(), e))
        })?;
        let entries = fs::read_dir(src).map_err(|e| {
            TransferError::Io(format!("Could not read folder '{}': {}", src.display(), e))
        })?;
        for entry in entries.flatten() {
            let child_src = entry.path();
            let child_dst = dst.join(entry.file_name());
            copy_recursive_chunked(&child_src, &child_dst, cancel, on_file, on_chunk)?;
        }
        Ok(())
    } else if meta.file_type().is_symlink() {
        let target = fs::read_link(src).map_err(|e| {
            TransferError::Io(format!("Could not read link '{}': {}", src.display(), e))
        })?;
        std::os::unix::fs::symlink(&target, dst).map_err(|e| {
            TransferError::Io(format!("Could not create link '{}': {}", dst.display(), e))
        })
    } else {
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        on_file(name);
        copy_file_chunked(src, dst, cancel, on_chunk)
    }
}

pub fn copy_items_chunked(
    sources: &[PathBuf],
    dest_dir: &Path,
    cancel: &AtomicBool,
    state: &Arc<Mutex<TransferSnapshot>>,
) -> Result<usize, TransferError> {
    fs::create_dir_all(dest_dir)
        .map_err(|e| TransferError::Io(format!("Could not prepare destination folder: {}", e)))?;
    let mut count = 0usize;
    let mut transferred = 0u64;
    for src in sources {
        if cancel.load(Ordering::Acquire) {
            return Err(TransferError::Cancelled);
        }
        if !src.exists() {
            continue;
        }
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let target = collision_safe_path(dest_dir, name, src.is_dir());
        let st_file = state.clone();
        let st_chunk = state.clone();
        let mut on_file = |fname: &str| {
            if let Ok(mut g) = st_file.lock() {
                g.current_item = fname.to_string();
            }
        };
        let mut on_chunk = |n: u64| {
            transferred = transferred.saturating_add(n);
            if let Ok(mut g) = st_chunk.lock() {
                g.transferred = transferred;
            }
        };
        copy_recursive_chunked(src, &target, cancel, &mut on_file, &mut on_chunk)?;
        count += 1;
    }
    Ok(count)
}

pub fn move_items_chunked(
    sources: &[PathBuf],
    dest_dir: &Path,
    cancel: &AtomicBool,
    state: &Arc<Mutex<TransferSnapshot>>,
) -> Result<Vec<(PathBuf, PathBuf)>, TransferError> {
    fs::create_dir_all(dest_dir)
        .map_err(|e| TransferError::Io(format!("Could not prepare destination folder: {}", e)))?;
    let mut moved = Vec::new();
    let mut transferred = 0u64;
    for src in sources {
        if cancel.load(Ordering::Acquire) {
            return Err(TransferError::Cancelled);
        }
        if !src.exists() || src.parent() == Some(dest_dir) {
            continue;
        }
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Ok(mut g) = state.lock() {
            g.current_item = name.to_string();
        }
        let target = collision_safe_path(dest_dir, name, src.is_dir());
        if fs::rename(src, &target).is_ok() {
            let item_bytes = calculate_total_bytes(std::slice::from_ref(&target));
            transferred = transferred.saturating_add(item_bytes);
            if let Ok(mut g) = state.lock() {
                g.transferred = transferred;
            }
            moved.push((src.clone(), target));
        } else {
            let st_file = state.clone();
            let st_chunk = state.clone();
            let mut on_file = |fname: &str| {
                if let Ok(mut g) = st_file.lock() {
                    g.current_item = fname.to_string();
                }
            };
            let mut on_chunk = |n: u64| {
                transferred = transferred.saturating_add(n);
                if let Ok(mut g) = st_chunk.lock() {
                    g.transferred = transferred;
                }
            };
            copy_recursive_chunked(src, &target, cancel, &mut on_file, &mut on_chunk)?;
            remove_path_permanent(src).map_err(TransferError::Io)?;
            moved.push((src.clone(), target));
        }
    }
    Ok(moved)
}

// ── Live Transfer Manager & Header Pill ──────────────────────────────────────

struct TransferJob {
    #[allow(dead_code)]
    id: u64,
    title: String,
    state: Arc<Mutex<TransferSnapshot>>,
    cancel: Arc<AtomicBool>,
    started_at: Instant,
    finished: bool,
    on_done: Option<Box<dyn FnOnce(TransferSnapshot)>>,
}

#[derive(Clone)]
pub struct TransferManager {
    pill_btn: Button,
    pill_bar: ProgressBar,
    pill_label: Label,
    jobs: Rc<RefCell<Vec<TransferJob>>>,
    next_id: Rc<Cell<u64>>,
    timer_active: Rc<Cell<bool>>,
    popover: Rc<RefCell<Option<Popover>>>,
}

impl TransferManager {
    pub fn new() -> Self {
        let pill_btn = Button::new();
        pill_btn.add_css_class("transfer-pill");
        pill_btn.set_valign(Align::Center);
        pill_btn.set_focusable(false);
        pill_btn.set_visible(false);
        pill_btn.set_tooltip_text(Some("View active file transfers"));

        let pill_content = GtkBox::new(Orientation::Horizontal, 8);
        pill_content.set_valign(Align::Center);

        let pill_bar = ProgressBar::new();
        pill_bar.add_css_class("transfer-pill-bar");
        pill_bar.set_valign(Align::Center);
        pill_bar.set_size_request(52, -1);

        let pill_label = Label::new(Some("Working…"));
        pill_label.add_css_class("transfer-pill-label");
        pill_label.set_valign(Align::Center);

        pill_content.append(&pill_bar);
        pill_content.append(&pill_label);
        pill_btn.set_child(Some(&pill_content));

        let mgr = Self {
            pill_btn,
            pill_bar,
            pill_label,
            jobs: Rc::new(RefCell::new(Vec::new())),
            next_id: Rc::new(Cell::new(1)),
            timer_active: Rc::new(Cell::new(false)),
            popover: Rc::new(RefCell::new(None)),
        };

        let mgr_c = mgr.clone();
        mgr.pill_btn.connect_clicked(move |_| {
            mgr_c.toggle_popover();
        });

        mgr
    }

    pub fn pill_widget(&self) -> &Button {
        &self.pill_btn
    }

    fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1));
        id
    }

    fn trim_history(&self) {
        let mut jobs = self.jobs.borrow_mut();
        while jobs.len() > MAX_RECENT_JOBS {
            if let Some(pos) = jobs.iter().position(|j| j.finished) {
                jobs.remove(pos);
            } else {
                break;
            }
        }
    }

    pub fn start_copy<F>(&self, sources: Vec<PathBuf>, dest_dir: PathBuf, on_done: F)
    where
        F: FnOnce(TransferSnapshot) + 'static,
    {
        let title = if sources.len() == 1 {
            format!(
                "Copying {}",
                sources
                    .first()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("item")
            )
        } else {
            format!("Copying {} items", sources.len())
        };
        let state = Arc::new(Mutex::new(TransferSnapshot {
            transferred: 0,
            total: 0,
            indeterminate: false,
            current_item: "Calculating size…".to_string(),
            status: TransferStatus::Running,
            error: None,
            result_message: None,
            moved_pairs: Vec::new(),
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let st_bg = state.clone();
        let cancel_bg = cancel.clone();

        thread::spawn(move || {
            let total = calculate_total_bytes(&sources);
            if let Ok(mut g) = st_bg.lock() {
                g.total = total;
            }
            match copy_items_chunked(&sources, &dest_dir, &cancel_bg, &st_bg) {
                Ok(n) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.transferred = g.total.max(g.transferred);
                        g.status = TransferStatus::Done;
                        g.result_message = Some(format!(
                            "Copied {} {}",
                            n,
                            if n == 1 { "item" } else { "items" }
                        ));
                    }
                }
                Err(TransferError::Cancelled) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = TransferStatus::Cancelled;
                        g.error = Some("Transfer cancelled.".to_string());
                    }
                }
                Err(err) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = TransferStatus::Failed;
                        g.error = Some(err.message());
                    }
                }
            }
        });

        self.push_job(title, state, cancel, on_done);
    }

    pub fn start_move<F>(&self, sources: Vec<PathBuf>, dest_dir: PathBuf, on_done: F)
    where
        F: FnOnce(TransferSnapshot) + 'static,
    {
        let title = if sources.len() == 1 {
            format!(
                "Moving {}",
                sources
                    .first()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("item")
            )
        } else {
            format!("Moving {} items", sources.len())
        };
        let state = Arc::new(Mutex::new(TransferSnapshot {
            transferred: 0,
            total: 0,
            indeterminate: false,
            current_item: "Preparing move…".to_string(),
            status: TransferStatus::Running,
            error: None,
            result_message: None,
            moved_pairs: Vec::new(),
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let st_bg = state.clone();
        let cancel_bg = cancel.clone();

        thread::spawn(move || {
            let total = calculate_total_bytes(&sources);
            if let Ok(mut g) = st_bg.lock() {
                g.total = total;
            }
            match move_items_chunked(&sources, &dest_dir, &cancel_bg, &st_bg) {
                Ok(moved) => {
                    if let Ok(mut g) = st_bg.lock() {
                        let n = moved.len();
                        g.transferred = g.total.max(g.transferred);
                        g.status = TransferStatus::Done;
                        g.moved_pairs = moved;
                        g.result_message = Some(format!(
                            "Moved {} {}",
                            n,
                            if n == 1 { "item" } else { "items" }
                        ));
                    }
                }
                Err(TransferError::Cancelled) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = TransferStatus::Cancelled;
                        g.error = Some("Transfer cancelled.".to_string());
                    }
                }
                Err(err) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = TransferStatus::Failed;
                        g.error = Some(err.message());
                    }
                }
            }
        });

        self.push_job(title, state, cancel, on_done);
    }

    pub fn start_extract<F>(&self, archive_path: PathBuf, on_done: F)
    where
        F: FnOnce(TransferSnapshot) + 'static,
    {
        let name = archive_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("archive")
            .to_string();
        let state = Arc::new(Mutex::new(TransferSnapshot {
            transferred: 0,
            total: 0,
            indeterminate: true,
            current_item: name.clone(),
            status: TransferStatus::Running,
            error: None,
            result_message: None,
            moved_pairs: Vec::new(),
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let st_bg = state.clone();

        thread::spawn(move || match smart_extract(&archive_path) {
            Ok(dest) => {
                let dname = dest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("folder");
                if let Ok(mut g) = st_bg.lock() {
                    g.status = TransferStatus::Done;
                    g.indeterminate = false;
                    g.result_message = Some(format!("Extracted to {}", dname));
                }
            }
            Err(err) => {
                if let Ok(mut g) = st_bg.lock() {
                    g.status = TransferStatus::Failed;
                    g.indeterminate = false;
                    g.error = Some(err);
                }
            }
        });

        self.push_job(format!("Extracting {}", name), state, cancel, on_done);
    }

    pub fn start_archive<F>(
        &self,
        sources: Vec<PathBuf>,
        dest_dir: PathBuf,
        base_name: &str,
        use_zip: bool,
        on_done: F,
    ) where
        F: FnOnce(TransferSnapshot) + 'static,
    {
        let ext = if use_zip { ".zip" } else { ".tar.gz" };
        let title = format!("Archiving {}{}", base_name, ext);
        let state = Arc::new(Mutex::new(TransferSnapshot {
            transferred: 0,
            total: 0,
            indeterminate: true,
            current_item: format!("{} items", sources.len()),
            status: TransferStatus::Running,
            error: None,
            result_message: None,
            moved_pairs: Vec::new(),
        }));
        let cancel = Arc::new(AtomicBool::new(false));
        let st_bg = state.clone();
        let base_owned = base_name.to_string();

        thread::spawn(move || match create_archive(&sources, &dest_dir, &base_owned, use_zip) {
            Ok(out_path) => {
                let name = out_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("archive");
                if let Ok(mut g) = st_bg.lock() {
                    g.status = TransferStatus::Done;
                    g.indeterminate = false;
                    g.result_message = Some(format!("Created {}", name));
                }
            }
            Err(err) => {
                if let Ok(mut g) = st_bg.lock() {
                    g.status = TransferStatus::Failed;
                    g.indeterminate = false;
                    g.error = Some(err);
                }
            }
        });

        self.push_job(title, state, cancel, on_done);
    }

    fn push_job<F>(
        &self,
        title: String,
        state: Arc<Mutex<TransferSnapshot>>,
        cancel: Arc<AtomicBool>,
        on_done: F,
    ) where
        F: FnOnce(TransferSnapshot) + 'static,
    {
        let id = self.alloc_id();
        self.jobs.borrow_mut().push(TransferJob {
            id,
            title,
            state,
            cancel,
            started_at: Instant::now(),
            finished: false,
            on_done: Some(Box::new(on_done)),
        });
        self.trim_history();
        self.pill_btn.set_visible(true);
        self.ensure_poll_timer();
    }

    fn ensure_poll_timer(&self) {
        if self.timer_active.replace(true) {
            return;
        }
        let mgr = self.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            let keep_going = mgr.tick();
            if !keep_going {
                mgr.timer_active.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn tick(&self) -> bool {
        let mut callbacks = Vec::new();
        let mut total_bytes = 0u64;
        let mut transferred_bytes = 0u64;
        let mut any_running = false;
        let mut any_indeterminate = false;
        let mut aggregate_speed = 0.0f64;

        {
            let mut jobs = self.jobs.borrow_mut();
            for job in jobs.iter_mut() {
                let snap = match job.state.lock() {
                    Ok(g) => g.clone(),
                    Err(_) => continue,
                };
                if snap.status == TransferStatus::Running {
                    any_running = true;
                    if snap.indeterminate {
                        any_indeterminate = true;
                    } else {
                        total_bytes = total_bytes.saturating_add(snap.total);
                        transferred_bytes = transferred_bytes.saturating_add(snap.transferred);
                        let elapsed = job.started_at.elapsed().as_secs_f64();
                        aggregate_speed += compute_transfer_speed(snap.transferred, elapsed);
                    }
                } else if !job.finished {
                    job.finished = true;
                    if let Some(cb) = job.on_done.take() {
                        callbacks.push((cb, snap));
                    }
                }
            }
        }

        if any_running {
            self.pill_btn.set_visible(true);
            if any_indeterminate && total_bytes == 0 {
                self.pill_bar.pulse();
                self.pill_label.set_text("Working…");
            } else {
                let pct = compute_transfer_percent(transferred_bytes, total_bytes);
                self.pill_bar.set_fraction((pct / 100.0).clamp(0.0, 1.0));
                self.pill_label.set_text(&format_transfer_pill_label(
                    pct,
                    aggregate_speed,
                    any_indeterminate,
                ));
            }
            if self.popover.borrow().is_some() {
                self.refresh_popover_contents();
            }
        } else {
            self.pill_btn.set_visible(false);
            let old_pop = { self.popover.borrow_mut().take() };
            if let Some(pop) = old_pop {
                pop.popdown();
                pop.unparent();
            }
        }

        for (cb, snap) in callbacks {
            cb(snap);
        }

        any_running
    }

    fn toggle_popover(&self) {
        let old_pop = { self.popover.borrow_mut().take() };
        if let Some(pop) = old_pop {
            pop.popdown();
            pop.unparent();
            return;
        }
        let pop = Popover::new();
        pop.add_css_class("context-popover");
        pop.set_has_arrow(false);
        pop.set_parent(&self.pill_btn);
        {
            let pop_slot = self.popover.clone();
            pop.connect_closed(move |p| {
                let mut guard = pop_slot.borrow_mut();
                if guard.as_ref() == Some(p) {
                    guard.take();
                }
            });
        }
        *self.popover.borrow_mut() = Some(pop.clone());
        self.refresh_popover_contents();
        pop.popup();
    }

    fn refresh_popover_contents(&self) {
        let Some(pop) = self.popover.borrow().clone() else {
            return;
        };
        let box_v = GtkBox::new(Orientation::Vertical, 8);
        box_v.set_size_request(310, -1);
        box_v.set_margin_top(4);
        box_v.set_margin_bottom(4);
        box_v.set_margin_start(4);
        box_v.set_margin_end(4);

        let hdr = GtkBox::new(Orientation::Horizontal, 6);
        let title = Label::new(Some("Transfers"));
        title.add_css_class("section-title");
        title.set_halign(Align::Start);
        title.set_hexpand(true);
        hdr.append(&title);

        let has_finished = self.jobs.borrow().iter().any(|j| j.finished);
        if has_finished {
            let clear_btn = Button::with_label("Clear Finished");
            clear_btn.add_css_class("context-menu-btn");
            let mgr_c = self.clone();
            clear_btn.connect_clicked(move |_| {
                mgr_c.jobs.borrow_mut().retain(|j| !j.finished);
                mgr_c.refresh_popover_contents();
            });
            hdr.append(&clear_btn);
        }
        box_v.append(&hdr);

        let jobs = self.jobs.borrow();
        if jobs.is_empty() {
            let empty = Label::new(Some("No active transfers."));
            empty.add_css_class("file-meta-label");
            empty.set_halign(Align::Start);
            box_v.append(&empty);
        } else {
            for job in jobs.iter().rev() {
                let Ok(snap) = job.state.lock().map(|g| g.clone()) else {
                    continue;
                };
                let row = GtkBox::new(Orientation::Vertical, 4);
                row.add_css_class("tidy-move-row");

                let top = GtkBox::new(Orientation::Horizontal, 6);
                let name_lbl = Label::new(Some(&job.title));
                name_lbl.add_css_class("file-name-label");
                name_lbl.set_hexpand(true);
                name_lbl.set_halign(Align::Start);
                name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                top.append(&name_lbl);

                if snap.status == TransferStatus::Running {
                    let cancel_btn = Button::with_label("Cancel");
                    cancel_btn.add_css_class("context-menu-btn");
                    cancel_btn.add_css_class("danger");
                    let flag = job.cancel.clone();
                    cancel_btn.connect_clicked(move |_| {
                        flag.store(true, Ordering::Release);
                    });
                    top.append(&cancel_btn);
                } else {
                    let badge_txt = match snap.status {
                        TransferStatus::Done => "Done",
                        TransferStatus::Cancelled => "Cancelled",
                        TransferStatus::Failed => "Failed",
                        TransferStatus::Running => "",
                    };
                    let badge = Label::new(Some(badge_txt));
                    badge.add_css_class("pane-count-pill");
                    top.append(&badge);
                }
                row.append(&top);

                if snap.status == TransferStatus::Running {
                    let bar = ProgressBar::new();
                    bar.add_css_class("usage-bar");
                    if snap.indeterminate {
                        bar.pulse();
                    } else {
                        let pct = compute_transfer_percent(snap.transferred, snap.total);
                        bar.set_fraction((pct / 100.0).clamp(0.0, 1.0));
                    }
                    row.append(&bar);

                    let meta_text = if snap.indeterminate {
                        snap.current_item.clone()
                    } else {
                        let pct = compute_transfer_percent(snap.transferred, snap.total);
                        let speed = compute_transfer_speed(
                            snap.transferred,
                            job.started_at.elapsed().as_secs_f64(),
                        );
                        format!(
                            "{:.0}% • {} • {}",
                            pct,
                            format_transfer_speed(speed),
                            format_transfer_bytes(snap.transferred, snap.total)
                        )
                    };
                    let meta_lbl = Label::new(Some(&meta_text));
                    meta_lbl.add_css_class("file-meta-label");
                    meta_lbl.set_halign(Align::Start);
                    meta_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    row.append(&meta_lbl);
                } else if let Some(msg) = snap.result_message.or(snap.error) {
                    let msg_lbl = Label::new(Some(&msg));
                    msg_lbl.add_css_class("file-meta-label");
                    msg_lbl.set_halign(Align::Start);
                    msg_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    row.append(&msg_lbl);
                }

                box_v.append(&row);
            }
        }
        drop(jobs);
        pop.set_child(Some(&box_v));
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
        let dir = std::env::temp_dir().join(format!("gulf-files-xfer-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn computes_transfer_percent_speed_and_labels() {
        assert_eq!(compute_transfer_percent(0, 0), 0.0);
        assert_eq!(compute_transfer_percent(50, 100), 50.0);
        assert_eq!(compute_transfer_percent(150, 100), 100.0);

        assert_eq!(compute_transfer_speed(1024, 0.0), 0.0);
        assert_eq!(compute_transfer_speed(2048, 2.0), 1024.0);

        assert_eq!(format_transfer_speed(0.0), "0 B/s");
        assert_eq!(format_transfer_speed(512.0), "512 B/s");
        assert_eq!(format_transfer_speed(2048.0), "2.0 KB/s");
        assert_eq!(format_transfer_speed(5.0 * 1024.0 * 1024.0), "5.0 MB/s");

        assert_eq!(
            format_transfer_bytes(1024, 4096),
            "1.0 KB / 4.0 KB"
        );
        assert_eq!(
            format_transfer_pill_label(64.4, 2.0 * 1024.0 * 1024.0, false),
            "64% • 2.0 MB/s"
        );
        assert_eq!(format_transfer_pill_label(0.0, 0.0, true), "Working…");
    }

    #[test]
    fn chunked_copy_reports_exact_bytes_and_handles_cancel() {
        let dir = temp_dir("chunked");
        let src = dir.join("payload.bin");
        let dst = dir.join("copied.bin");
        let payload = vec![0x5Au8; CHUNK_SIZE * 3 + 123];
        fs::write(&src, &payload).expect("write payload");

        let cancel = AtomicBool::new(false);
        let mut seen = 0u64;
        let mut chunks = 0usize;
        copy_file_chunked(&src, &dst, &cancel, &mut |n| {
            seen += n;
            chunks += 1;
        })
        .expect("chunked copy");
        assert_eq!(seen, payload.len() as u64);
        assert!(chunks >= 4);
        assert_eq!(fs::read(&dst).expect("read copied"), payload);

        // Cancel on first chunk removes partial destination file.
        let dst_cancel = dir.join("cancelled.bin");
        let cancel_flag = AtomicBool::new(false);
        let res = copy_file_chunked(&src, &dst_cancel, &cancel_flag, &mut |_| {
            cancel_flag.store(true, Ordering::Release);
        });
        assert_eq!(res, Err(TransferError::Cancelled));
        assert!(!dst_cancel.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
