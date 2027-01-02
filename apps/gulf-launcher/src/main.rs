mod desktop;
mod freq;
mod math;
mod providers;
mod style;

use desktop::{resolve_app_icon, scan_desktop_apps, DesktopApp};
use freq::FreqMap;
use gtk4::prelude::*;
use gtk4::{
    gdk, gio, glib, pango, Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry,
    EventControllerKey, Image, Label, Orientation, Overflow, PropagationPhase,
};
use providers::{execute_action, search_results, ResultIcon, ResultKind, SearchResult};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs;
use std::process::{Command, ExitCode, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const LAUNCHER_WIDTH_PX: i32 = 620;
const SCROLL_MAX_HEIGHT_PX: i32 = 352;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
}

extern "C" fn handle_termination_signal(_sig: i32) {
    QUIT_REQUESTED.store(true, Ordering::Release);
}

fn install_signal_handlers() {
    let handler = handle_termination_signal as *const () as usize;
    unsafe {
        signal(SIGTERM, handler);
        signal(SIGINT, handler);
    }
}

/// Extracts the single-character process state from a `/proc/<pid>/stat` line.
/// Splits on the last `')'` so process names containing spaces or parentheses parse cleanly.
pub fn parse_proc_stat_state(stat_line: &str) -> Option<char> {
    let (_, after_comm) = stat_line.rsplit_once(')')?;
    after_comm.chars().find(|c| !c.is_whitespace())
}

/// Returns `true` for live process states (excludes zombies `Z` and dead `X`/`x` entries).
pub fn is_live_proc_state(state: char) -> bool {
    !matches!(state, 'Z' | 'X' | 'x')
}

fn find_live_other_pids(comm_name: &str) -> Vec<u32> {
    let self_pid = std::process::id();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = file_name.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        let dir = entry.path();
        let Ok(comm) = fs::read_to_string(dir.join("comm")) else {
            continue;
        };
        if comm.trim() != comm_name {
            continue;
        }
        let Ok(stat) = fs::read_to_string(dir.join("stat")) else {
            continue;
        };
        if parse_proc_stat_state(&stat).is_some_and(is_live_proc_state) {
            pids.push(pid);
        }
    }
    pids
}

struct LauncherState {
    apps: Vec<DesktopApp>,
    freqs: FreqMap,
    results: Vec<SearchResult>,
    row_buttons: Vec<Button>,
    selected_idx: usize,
}

fn build_row_button(item: &SearchResult, is_selected: bool) -> Button {
    let btn = Button::new();
    btn.add_css_class("launcher-row");
    btn.set_halign(Align::Fill);
    btn.set_hexpand(true);
    btn.set_focusable(false);
    if item.kind == ResultKind::Calculator {
        btn.add_css_class("launcher-calc-row");
    }
    if is_selected {
        btn.add_css_class("selected");
    }

    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.set_halign(Align::Fill);
    row.set_hexpand(true);
    row.set_valign(Align::Center);

    match &item.icon {
        ResultIcon::Desktop(icon_name) => {
            let img = resolve_app_icon(icon_name.as_deref(), 32);
            img.set_halign(Align::Center);
            img.set_valign(Align::Center);
            row.append(&img);
        }
        ResultIcon::PastelBadge {
            icon_name,
            badge_class,
        } => {
            let badge = gulf_ui::pastel_icon_badge(icon_name, badge_class);
            row.append(&badge);
        }
    }

    let text_col = GtkBox::new(Orientation::Vertical, 1);
    text_col.set_hexpand(true);
    text_col.set_halign(Align::Fill);
    text_col.set_valign(Align::Center);

    let title_lbl = Label::new(Some(&item.title));
    title_lbl.add_css_class(if item.kind == ResultKind::Calculator {
        "launcher-calc-value"
    } else {
        "launcher-row-title"
    });
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);
    title_lbl.set_ellipsize(pango::EllipsizeMode::End);

    let sub_lbl = Label::new(Some(&item.subtitle));
    sub_lbl.add_css_class("launcher-row-subtitle");
    sub_lbl.set_halign(Align::Start);
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_ellipsize(pango::EllipsizeMode::End);

    text_col.append(&title_lbl);
    text_col.append(&sub_lbl);

    let cat_pill = Label::new(Some(item.category));
    cat_pill.add_css_class("launcher-category-pill");
    cat_pill.set_halign(Align::End);
    cat_pill.set_valign(Align::Center);

    row.append(&text_col);
    row.append(&cat_pill);
    btn.set_child(Some(&row));
    btn
}

fn ensure_row_visible(scroller: &gtk4::ScrolledWindow, list_box: &GtkBox, btn: &Button) {
    let Some(bounds) = btn.compute_bounds(list_box) else {
        return;
    };
    let vadj = scroller.vadjustment();
    let row_top = bounds.y() as f64;
    let row_bottom = (bounds.y() + bounds.height()) as f64;
    let view_top = vadj.value();
    let view_bottom = view_top + vadj.page_size();

    if row_top < view_top {
        vadj.set_value((row_top - 4.0).max(0.0));
    } else if row_bottom > view_bottom {
        let max_val = (vadj.upper() - vadj.page_size()).max(0.0);
        vadj.set_value((row_bottom - vadj.page_size() + 4.0).min(max_val));
    }
}

fn build_ui(app: &Application) {
    let appearance = gulf_ui::load_appearance();
    style::load_css();
    style::apply_appearance(&appearance);

    let watch_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(Some(
        gulf_ui::watch_appearance(|cfg| style::apply_launcher_overrides(cfg)),
    )));
    let sig_poll_id: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let closing = Rc::new(Cell::new(false));

    let win = ApplicationWindow::builder()
        .application(app)
        .title("Gulf Search")
        .decorated(false)
        .resizable(false)
        .default_width(LAUNCHER_WIDTH_PX)
        .build();
    win.set_size_request(LAUNCHER_WIDTH_PX, -1);
    win.add_css_class("gulf-window");
    win.add_css_class("launcher-window");

    // Idempotent clean shutdown shared by Esc, Enter, click, focus-loss, close-request, and SIGTERM.
    let quit_cleanly: Rc<dyn Fn()> = {
        let closing_c = closing.clone();
        let watch_c = watch_id.clone();
        let sig_c = sig_poll_id.clone();
        let win_c = win.clone();
        let app_c = app.clone();
        Rc::new(move || {
            if closing_c.replace(true) {
                return;
            }
            if let Some(id) = watch_c.borrow_mut().take() {
                id.remove();
            }
            if let Some(id) = sig_c.borrow_mut().take() {
                id.remove();
            }
            win_c.close();
            app_c.quit();
        })
    };

    {
        let quit_c = quit_cleanly.clone();
        win.connect_close_request(move |_| {
            quit_c();
            glib::Propagation::Proceed
        });
    }

    // Poll QUIT_REQUESTED flag set by SIGTERM / SIGINT handler.
    {
        let quit_c = quit_cleanly.clone();
        let sig_slot = sig_poll_id.clone();
        let id = glib::timeout_add_local(Duration::from_millis(50), move || {
            if QUIT_REQUESTED.swap(false, Ordering::AcqRel) {
                // Drop stored id first so `quit_cleanly` does not remove an active source twice.
                let _ = sig_slot.borrow_mut().take();
                quit_c();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        *sig_poll_id.borrow_mut() = Some(id);
    }

    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("launcher-root");
    root.set_overflow(Overflow::Hidden);
    root.set_hexpand(true);

    // ── Top Spotlight Search Bar ─────────────────────────────────────────────
    let search_bar = GtkBox::new(Orientation::Horizontal, 10);
    search_bar.add_css_class("launcher-search-bar");
    search_bar.set_valign(Align::Center);

    let search_icon = Image::from_icon_name("system-search-symbolic");
    search_icon.add_css_class("launcher-search-icon");
    search_icon.set_pixel_size(19);
    search_icon.set_margin_start(2);

    let search_entry = Entry::new();
    search_entry.add_css_class("launcher-search-entry");
    search_entry.set_placeholder_text(Some("Gulf Search — apps, settings, math, or AI..."));
    search_entry.set_hexpand(true);
    search_entry.set_margin_end(2);

    search_bar.append(&search_icon);
    search_bar.append(&search_entry);

    // ── Section Header + Thin-Scrollbar Results List ─────────────────────────
    let section_label = Label::new(Some("PINNED & FREQUENT"));
    section_label.add_css_class("launcher-section-label");
    section_label.set_halign(Align::Start);
    section_label.set_xalign(0.0);

    let scroller = gulf_ui::page_scroll();
    scroller.set_min_content_height(64);
    scroller.set_max_content_height(SCROLL_MAX_HEIGHT_PX);
    scroller.set_propagate_natural_height(true);

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    list_box.set_margin_start(10);
    list_box.set_margin_end(10);
    list_box.set_margin_top(2);
    list_box.set_margin_bottom(8);

    let empty_label = Label::new(Some("No matches found"));
    empty_label.add_css_class("launcher-empty-label");
    empty_label.set_halign(Align::Center);
    empty_label.set_visible(false);

    let list_wrap = GtkBox::new(Orientation::Vertical, 0);
    list_wrap.append(&list_box);
    list_wrap.append(&empty_label);
    scroller.set_child(Some(&list_wrap));

    // ── Bottom Hint Footer ───────────────────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 12);
    footer.add_css_class("launcher-footer");
    footer.set_valign(Align::Center);

    let hint_left = Label::new(Some("↑↓ Navigate   •   ↵ Open   •   Esc Close"));
    hint_left.add_css_class("launcher-footer-hint");
    hint_left.set_halign(Align::Start);
    hint_left.set_hexpand(true);

    let hint_right = Label::new(Some("? Ask Gulf AI"));
    hint_right.add_css_class("launcher-footer-hint");
    hint_right.set_halign(Align::End);

    footer.append(&hint_left);
    footer.append(&hint_right);

    root.append(&search_bar);
    root.append(&gulf_ui::divider());
    root.append(&section_label);
    root.append(&scroller);
    root.append(&gulf_ui::divider());
    root.append(&footer);

    win.set_child(Some(&root));

    let state = Rc::new(RefCell::new(LauncherState {
        apps: scan_desktop_apps(),
        freqs: freq::load_frequencies(),
        results: Vec::new(),
        row_buttons: Vec::new(),
        selected_idx: 0,
    }));

    let populate: Rc<dyn Fn(&str)> = {
        let state_c = state.clone();
        let list_c = list_box.clone();
        let empty_c = empty_label.clone();
        let section_c = section_label.clone();
        let scroller_c = scroller.clone();
        let quit_c = quit_cleanly.clone();

        Rc::new(move |query: &str| {
            while let Some(child) = list_c.first_child() {
                list_c.remove(&child);
            }

            let is_empty_query = query.trim().is_empty();
            section_c.set_text(if is_empty_query {
                "PINNED & FREQUENT"
            } else {
                "RESULTS"
            });

            let matched = {
                let st = state_c.borrow();
                search_results(query, &st.apps, &st.freqs)
            };

            empty_c.set_visible(matched.is_empty());
            section_c.set_visible(!matched.is_empty());

            let mut buttons = Vec::with_capacity(matched.len());
            for (idx, item) in matched.iter().enumerate() {
                let btn = build_row_button(item, idx == 0);
                let item_exec = item.clone();
                let quit_exec = quit_c.clone();
                btn.connect_clicked(move |_| {
                    execute_action(&item_exec);
                    quit_exec();
                });
                list_c.append(&btn);
                buttons.push(btn);
            }

            scroller_c.vadjustment().set_value(0.0);

            let mut st = state_c.borrow_mut();
            st.results = matched;
            st.row_buttons = buttons;
            st.selected_idx = 0;
        })
    };

    populate("");

    // Live search filtering
    {
        let pop_c = populate.clone();
        search_entry.connect_changed(move |entry| {
            pop_c(&entry.text());
        });
    }

    // Keyboard-first navigation (`Up`/`Down`, `Enter`, `Esc`)
    let key_ctrl = EventControllerKey::new();
    key_ctrl.set_propagation_phase(PropagationPhase::Capture);
    {
        let state_c = state.clone();
        let quit_c = quit_cleanly.clone();
        let scroller_c = scroller.clone();
        let list_c = list_box.clone();

        key_ctrl.connect_key_pressed(move |_, key, _, _| match key {
            gdk::Key::Escape => {
                quit_c();
                glib::Propagation::Stop
            }
            gdk::Key::Down | gdk::Key::KP_Down => {
                let scroll_target = {
                    let mut st = state_c.borrow_mut();
                    let len = st.row_buttons.len();
                    if len == 0 {
                        None
                    } else {
                        let old = st.selected_idx;
                        let next = (old + 1) % len;
                        gulf_ui::set_css_flag(&st.row_buttons[old], "selected", false);
                        gulf_ui::set_css_flag(&st.row_buttons[next], "selected", true);
                        st.selected_idx = next;
                        Some(st.row_buttons[next].clone())
                    }
                };
                if let Some(btn) = scroll_target {
                    ensure_row_visible(&scroller_c, &list_c, &btn);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Up | gdk::Key::KP_Up => {
                let scroll_target = {
                    let mut st = state_c.borrow_mut();
                    let len = st.row_buttons.len();
                    if len == 0 {
                        None
                    } else {
                        let old = st.selected_idx;
                        let prev = if old == 0 { len - 1 } else { old - 1 };
                        gulf_ui::set_css_flag(&st.row_buttons[old], "selected", false);
                        gulf_ui::set_css_flag(&st.row_buttons[prev], "selected", true);
                        st.selected_idx = prev;
                        Some(st.row_buttons[prev].clone())
                    }
                };
                if let Some(btn) = scroll_target {
                    ensure_row_visible(&scroller_c, &list_c, &btn);
                }
                glib::Propagation::Stop
            }
            gdk::Key::Return | gdk::Key::KP_Enter => {
                let selected = {
                    let st = state_c.borrow();
                    st.results.get(st.selected_idx).cloned()
                };
                if let Some(item) = selected {
                    execute_action(&item);
                    quit_c();
                }
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
    }
    win.add_controller(key_ctrl);

    // Close immediately when focus leaves Gulf Search (0 MB RAM when closed).
    // Guard with `was_active` because Wayland windows start inactive before first activation.
    let was_active = Rc::new(Cell::new(false));
    {
        let was_active_c = was_active.clone();
        let quit_c = quit_cleanly.clone();
        win.connect_is_active_notify(move |w| {
            if w.is_active() {
                was_active_c.set(true);
            } else if was_active_c.get() {
                quit_c();
            }
        });
    }

    win.present();
    search_entry.grab_focus();

    let entry_focus = search_entry.clone();
    glib::idle_add_local_once(move || {
        entry_focus.grab_focus();
    });
}

fn main() -> ExitCode {
    if env::args().skip(1).any(|a| a == "--toggle") {
        let live_pids = find_live_other_pids("gulf-launcher");
        if !live_pids.is_empty() {
            for pid in live_pids {
                let _ = Command::new("kill")
                    .args(["-TERM", &pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            return ExitCode::SUCCESS;
        }
    }

    install_signal_handlers();

    glib::set_prgname(Some("gulf-launcher"));
    glib::set_application_name("Gulf Search");

    let app = Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(build_ui);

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
    fn parses_proc_stat_state_and_rejects_zombies() {
        let zombie = "6040 (gulf-launcher) Z 1234 6040 6040 0 -1 4194560 0 0";
        let dead = "6041 (gulf-launcher) X 1234 6041 6041 0 -1 0 0 0";
        let sleeping = "6042 (gulf-launcher) S 1234 6042 6042 0 -1 4194304 0 0";
        let running = "6043 (gulf (search)) R 1234 6043 6043 0 -1 4194304 0 0";

        assert_eq!(parse_proc_stat_state(zombie), Some('Z'));
        assert!(!is_live_proc_state('Z'));
        assert_eq!(parse_proc_stat_state(dead), Some('X'));
        assert!(!is_live_proc_state('X'));
        assert!(!is_live_proc_state('x'));
        assert_eq!(parse_proc_stat_state(sleeping), Some('S'));
        assert!(is_live_proc_state('S'));
        assert_eq!(parse_proc_stat_state(running), Some('R'));
        assert!(is_live_proc_state('R'));
        assert_eq!(parse_proc_stat_state("malformed"), None);
    }
}
