use crate::niri_kdl;
use crate::state;
use crate::style;
use crate::widgets::{
    make_page_header, make_page_scroll, make_section_card, show_confirm_dialog, ToastController,
    HelpActionButton, QuickGuide, StatusBadge,
};
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Grid, Label, Orientation, PolicyType,
    ScrolledWindow,
};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone)]
struct HealthItem {
    title: &'static str,
    ok: bool,
    detail: String,
}

#[derive(Debug, Clone)]
struct CleanerSizes {
    cache_bytes: u64,
    trash_bytes: u64,
    logs_text: String,
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        "0 MB".to_string()
    }
}

fn dir_size_bytes(path: &Path, depth: u32) -> u64 {
    if depth > 6 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path(), depth + 1));
        }
    }
    total
}

fn clear_dir_contents(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut removed = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.is_dir() && !meta.file_type().is_symlink() {
                removed = removed.saturating_add(dir_size_bytes(&p, 0));
                let _ = fs::remove_dir_all(&p);
            } else {
                removed = removed.saturating_add(meta.len());
                let _ = fs::remove_file(&p);
            }
        }
    }
    removed
}

fn home_path(sub: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(sub)
}

fn run_health_checks() -> Vec<HealthItem> {
    // 1. System Services
    let svc_item = match Command::new("systemctl")
        .args(["--failed", "--no-legend", "--plain"])
        .output()
    {
        Ok(out) => {
            let count = String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count();
            if count == 0 {
                HealthItem {
                    title: "System Services",
                    ok: true,
                    detail: "All healthy".to_string(),
                }
            } else {
                HealthItem {
                    title: "System Services",
                    ok: false,
                    detail: format!("{} service(s) need attention", count),
                }
            }
        }
        Err(_) => HealthItem {
            title: "System Services",
            ok: false,
            detail: "Unavailable".to_string(),
        },
    };

    // 2. Audio Engine
    let audio_ok = Command::new("pgrep")
        .args(["-x", "pipewire"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let audio_item = HealthItem {
        title: "Audio Engine",
        ok: audio_ok,
        detail: if audio_ok {
            "Running smoothly".to_string()
        } else {
            "Not running".to_string()
        },
    };

    // 3. Storage Health
    let storage_item = {
        let mut ok = true;
        let mut detail = "Plenty of space".to_string();
        for mount in ["/var", "/sysroot", "/"] {
            if let Ok(out) = Command::new("df").args(["-P", mount]).output() {
                if out.status.success() {
                    let txt = String::from_utf8_lossy(&out.stdout);
                    if let Some(line) = txt.lines().nth(1) {
                        let cols: Vec<&str> = line.split_whitespace().collect();
                        if cols.len() >= 5 {
                            let pct = cols[4]
                                .trim_end_matches('%')
                                .parse::<u32>()
                                .unwrap_or(0);
                            ok = pct < 90;
                            detail = if ok {
                                format!("{}% used — healthy", pct)
                            } else {
                                format!("{}% used — running low", pct)
                            };
                            break;
                        }
                    }
                }
            }
        }
        HealthItem {
            title: "Storage Health",
            ok,
            detail,
        }
    };

    // 4. Network
    let net_ok = Command::new("nmcli")
        .args(["-t", "-f", "STATE", "general"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout).to_ascii_lowercase();
            s.contains("connected")
        })
        .unwrap_or(false);
    let net_item = HealthItem {
        title: "Network",
        ok: net_ok,
        detail: if net_ok {
            "Connected".to_string()
        } else {
            "Offline".to_string()
        },
    };

    vec![svc_item, audio_item, storage_item, net_item]
}

fn parse_journal_usage(raw: &str) -> String {
    let after = raw.split("take up").nth(1).unwrap_or(raw).trim();
    let token = after
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches('.');
    if token.is_empty() {
        return "Ready to trim".to_string();
    }
    // Convert short systemd units ("253.5M", "1.2G", "512.0K", "0B") to clean labels.
    let split_idx = token
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(token.len());
    let (num, unit) = token.split_at(split_idx);
    if num.is_empty() {
        return "Ready to trim".to_string();
    }
    match unit.to_ascii_uppercase().as_str() {
        "G" | "GB" | "GIB" => format!("{} GB", num),
        "M" | "MB" | "MIB" => format!("{} MB", num),
        "K" | "KB" | "KIB" => format!("{} KB", num),
        "B" => {
            if num == "0" || num == "0.0" {
                "0 MB".to_string()
            } else {
                format!("{} B", num)
            }
        }
        "" => format!("{} MB", num),
        other => format!("{} {}", num, other),
    }
}

fn scan_cleaner_sizes() -> CleanerSizes {
    let cache_bytes = dir_size_bytes(&home_path(".cache"), 0);
    let trash_bytes = dir_size_bytes(&home_path(".local/share/Trash"), 0);
    let logs_text = Command::new("journalctl")
        .arg("--disk-usage")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_journal_usage(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_else(|| "Unavailable".to_string());

    CleanerSizes {
        cache_bytes,
        trash_bytes,
        logs_text,
    }
}

fn read_recent_alerts() -> String {
    match Command::new("journalctl")
        .args(["-b", "-p", "warning..emerg", "-n", "25", "--no-pager"])
        .output()
    {
        Ok(out) if out.status.success() => {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if txt.is_empty() || txt == "-- No entries --" {
                "No warnings or errors reported during this session.".to_string()
            } else {
                txt
            }
        }
        _ => "No recent system alerts available.".to_string(),
    }
}

fn render_health_grid(grid: &Grid, items: Vec<HealthItem>) {
    while let Some(child) = grid.first_child() {
        grid.remove(&child);
    }

    for (idx, item) in items.into_iter().enumerate() {
        let card = GtkBox::new(Orientation::Vertical, 4);
        card.add_css_class("health-card");
        card.set_hexpand(true);

        let top = GtkBox::new(Orientation::Horizontal, 8);
        top.set_valign(Align::Center);
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class(if item.ok {
            "health-dot-ok"
        } else {
            "health-dot-warn"
        });
        dot.set_valign(Align::Center);

        let title = Label::new(Some(item.title));
        title.add_css_class("setting-title");
        title.set_halign(Align::Start);
        title.set_xalign(0.0);
        title.set_hexpand(true);

        let status = Label::new(Some(if item.ok { "Healthy" } else { "Check" }));
        status.add_css_class(if item.ok {
            "health-label-ok"
        } else {
            "health-label-warn"
        });

        top.append(&dot);
        top.append(&title);
        top.append(&status);

        let detail = Label::new(Some(&item.detail));
        detail.add_css_class("setting-subtitle");
        detail.set_halign(Align::Start);
        detail.set_xalign(0.0);
        detail.set_wrap(true);

        card.append(&top);
        card.append(&detail);

        let col = (idx % 2) as i32;
        let row = (idx / 2) as i32;
        grid.attach(&card, col, row, 1, 1);
    }
}

pub fn build_page(
    parent: &ApplicationWindow,
    guide: &QuickGuide,
    toast: &ToastController,
) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "Maintenance",
        "Check system health, reclaim storage, recover desktop components, and review alerts.",
    ));

    // ── 1. System Health Check ───────────────────────────────────────────────
    let health_card = make_section_card("", None);
    let h_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let h_titles = GtkBox::new(Orientation::Vertical, 2);
    h_titles.set_hexpand(true);
    let h_t = Label::new(Some("System Health Check"));
    h_t.add_css_class("section-title");
    h_t.set_halign(Align::Start);
    h_t.set_xalign(0.0);
    let h_s = Label::new(Some("Live status across core services, audio, storage, and network."));
    h_s.add_css_class("section-subtitle");
    h_s.set_halign(Align::Start);
    h_s.set_xalign(0.0);
    h_s.set_wrap(true);
    h_titles.append(&h_t);
    h_titles.append(&h_s);

    let recheck_btn = Button::with_label("Re-check");
    recheck_btn.add_css_class("action-btn");
    recheck_btn.set_valign(Align::Center);
    h_hdr.append(&h_titles);
    h_hdr.append(&recheck_btn);
    health_card.append(&h_hdr);

    let health_grid = Grid::new();
    health_grid.set_column_spacing(10);
    health_grid.set_row_spacing(10);
    health_grid.set_column_homogeneous(true);
    let h_loading = Label::new(Some("Checking system health…"));
    h_loading.add_css_class("muted-label");
    h_loading.set_halign(Align::Start);
    health_grid.attach(&h_loading, 0, 0, 2, 1);
    health_card.append(&health_grid);
    body.append(&health_card);

    let run_health = {
        let grid_c = health_grid.clone();
        let btn_c = recheck_btn.clone();
        Rc::new(move || {
            btn_c.set_sensitive(false);
            let g_done = grid_c.clone();
            let b_done = btn_c.clone();
            state::spawn_bg(run_health_checks, move |items| {
                b_done.set_sensitive(true);
                render_health_grid(&g_done, items);
            });
        })
    };
    run_health();
    {
        let r_c = run_health.clone();
        recheck_btn.connect_clicked(move |_| r_c());
    }

    // ── 2. Smart Storage Cleaner ─────────────────────────────────────────────
    let clean_card = make_section_card("", None);
    let c_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let c_titles = GtkBox::new(Orientation::Vertical, 2);
    c_titles.set_hexpand(true);
    let c_t = Label::new(Some("Smart Storage Cleaner"));
    c_t.add_css_class("section-title");
    c_t.set_halign(Align::Start);
    c_t.set_xalign(0.0);
    let c_s = Label::new(Some("Safely remove temporary files, trash, and old system logs."));
    c_s.add_css_class("section-subtitle");
    c_s.set_halign(Align::Start);
    c_s.set_xalign(0.0);
    c_s.set_wrap(true);
    c_titles.append(&c_t);
    c_titles.append(&c_s);

    let clean_all_btn = Button::with_label("Quick Clean All");
    clean_all_btn.add_css_class("primary-btn");
    clean_all_btn.set_valign(Align::Center);
    c_hdr.append(&c_titles);
    c_hdr.append(&clean_all_btn);
    clean_card.append(&c_hdr);

    let cache_lbl = Label::new(Some("Calculating…"));
    cache_lbl.add_css_class("mem-pill");
    let trash_lbl = Label::new(Some("Calculating…"));
    trash_lbl.add_css_class("mem-pill");
    let logs_lbl = Label::new(Some("Calculating…"));
    logs_lbl.add_css_class("mem-pill");

    let make_clean_row = |title: &str, sub: &str, pill: &Label, btn: &Button| -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.add_css_class("proc-row");
        row.set_valign(Align::Center);
        let col = GtkBox::new(Orientation::Vertical, 1);
        col.set_hexpand(true);
        let t = Label::new(Some(title));
        t.add_css_class("setting-title");
        t.set_halign(Align::Start);
        t.set_xalign(0.0);
        let s = Label::new(Some(sub));
        s.add_css_class("setting-subtitle");
        s.set_halign(Align::Start);
        s.set_xalign(0.0);
        s.set_wrap(true);
        col.append(&t);
        col.append(&s);
        row.append(&col);
        row.append(pill);
        row.append(btn);
        row
    };

    let clean_cache_btn = Button::with_label("Clean");
    clean_cache_btn.add_css_class("action-btn");
    let clean_trash_btn = Button::with_label("Clean");
    clean_trash_btn.add_css_class("action-btn");
    let clean_logs_btn = Button::with_label("Clean");
    clean_logs_btn.add_css_class("action-btn");

    clean_card.append(&make_clean_row(
        "User App Cache",
        "Temporary files stored by your apps.",
        &cache_lbl,
        &clean_cache_btn,
    ));
    clean_card.append(&make_clean_row(
        "Trash",
        "Files waiting to be permanently deleted.",
        &trash_lbl,
        &clean_trash_btn,
    ));
    clean_card.append(&make_clean_row(
        "System Logs",
        "Older diagnostic logs (opens an admin prompt).",
        &logs_lbl,
        &clean_logs_btn,
    ));
    body.append(&clean_card);

    let refresh_cleaner = {
        let c_l = cache_lbl.clone();
        let t_l = trash_lbl.clone();
        let l_l = logs_lbl.clone();
        Rc::new(move || {
            let c_done = c_l.clone();
            let t_done = t_l.clone();
            let l_done = l_l.clone();
            state::spawn_bg(scan_cleaner_sizes, move |sz| {
                c_done.set_text(&format_bytes(sz.cache_bytes));
                t_done.set_text(&format_bytes(sz.trash_bytes));
                l_done.set_text(&sz.logs_text);
            });
        })
    };
    refresh_cleaner();

    {
        let r_c = refresh_cleaner.clone();
        let t_c = toast.clone();
        clean_cache_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let b_done = btn.clone();
            let r_done = r_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(
                || clear_dir_contents(&home_path(".cache")),
                move |freed| {
                    b_done.set_sensitive(true);
                    t_done.show(&format!("Cleaned app cache ({})", format_bytes(freed)));
                    r_done();
                },
            );
        });
    }

    {
        let r_c = refresh_cleaner.clone();
        let t_c = toast.clone();
        clean_trash_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let b_done = btn.clone();
            let r_done = r_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(
                || clear_dir_contents(&home_path(".local/share/Trash")),
                move |freed| {
                    b_done.set_sensitive(true);
                    t_done.show(&format!("Emptied Trash ({})", format_bytes(freed)));
                    r_done();
                },
            );
        });
    }

    {
        let t_c = toast.clone();
        clean_logs_btn.connect_clicked(move |_| {
            let res = state::spawn_detached(
                "foot",
                &[
                    "-e",
                    "sh",
                    "-c",
                    "sudo journalctl --vacuum-time=7d && echo '\\nDone. Press Enter...' && read",
                ],
            );
            if let Err(err) = res {
                t_c.show_error(&err);
            }
        });
    }

    {
        let r_c = refresh_cleaner.clone();
        let t_c = toast.clone();
        clean_all_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let b_done = btn.clone();
            let r_done = r_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(
                || {
                    let c = clear_dir_contents(&home_path(".cache"));
                    let t = clear_dir_contents(&home_path(".local/share/Trash"));
                    c.saturating_add(t)
                },
                move |freed| {
                    b_done.set_sensitive(true);
                    t_done.show(&format!("Freed {} from cache and trash", format_bytes(freed)));
                    r_done();
                },
            );
        });
    }

    // ── 3. Quick Recovery Actions ────────────────────────────────────────────
    let rec_card = make_section_card(
        "Quick Recovery Actions",
        Some("Refresh desktop components without rebooting your computer."),
    );
    let rec_grid = Grid::new();
    rec_grid.set_column_spacing(10);
    rec_grid.set_row_spacing(10);
    rec_grid.set_column_homogeneous(true);

    let restart_shell_btn = HelpActionButton::with_subtitle(
        guide,
        "Restart Desktop Shell",
        "Reload dock, widgets, and top overlays",
        "Useful if a widget or panel looks stuck.",
        None,
        "action-btn",
    );
    {
        let t_c = toast.clone();
        restart_shell_btn.button().connect_clicked(move |_| {
            match state::spawn_detached("gulf-shell", &["--replace"]) {
                Ok(()) => t_c.show("Desktop shell restarting…"),
                Err(err) => t_c.show_error(&err),
            }
        });
    }

    let restart_audio_btn = HelpActionButton::with_subtitle(
        guide,
        "Restart Audio Engine",
        "Reconnect speakers and microphones",
        "Resets sound services cleanly without closing your apps.",
        None,
        "action-btn",
    );
    {
        let t_c = toast.clone();
        restart_audio_btn.button().connect_clicked(move |_| {
            let t_done = t_c.clone();
            state::spawn_bg(
                || {
                    Command::new("systemctl")
                        .args(["--user", "restart", "pipewire", "wireplumber"])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if ok {
                        t_done.show("Audio engine restarted");
                    } else {
                        t_done.show_error("Could not restart audio engine.");
                    }
                },
            );
        });
    }

    let reload_wm_btn = HelpActionButton::with_subtitle(
        guide,
        "Reload Window Manager",
        "Re-apply layout, gaps, and keyboard settings",
        "",
        None,
        "action-btn",
    );
    {
        let t_c = toast.clone();
        reload_wm_btn.button().connect_clicked(move |_| {
            niri_kdl::reload_niri_live();
            t_c.show("Window manager reloaded");
        });
    }

    let reset_ui_btn = HelpActionButton::with_subtitle(
        guide,
        "Reset UI Appearance",
        "Restore default glass, theme, and layout",
        "Keeps your AI keys, companion, and personal files untouched.",
        None,
        "danger-btn",
    );
    {
        let parent_c = parent.clone();
        let t_c = toast.clone();
        reset_ui_btn.button().connect_clicked(move |_| {
            let t_ok = t_c.clone();
            show_confirm_dialog(
                &parent_c,
                "Reset UI Appearance?",
                "This restores default glass style, theme, dock size, widgets, and window layout. Your AI keys and personal files will stay safe.",
                "Reset Appearance",
                true,
                move || {
                    let def_app = state::AppearanceConfig::default();
                    let _ = state::save_appearance_config(&def_app);
                    style::apply_appearance(&def_app);

                    let def_niri = state::NiriPrefs::default();
                    let _ = niri_kdl::save_and_write_niri_prefs(&def_niri);
                    t_ok.show("Appearance reset to defaults");
                },
            );
        });
    }

    rec_grid.attach(restart_shell_btn.button(), 0, 0, 1, 1);
    rec_grid.attach(restart_audio_btn.button(), 1, 0, 1, 1);
    rec_grid.attach(reload_wm_btn.button(), 0, 1, 1, 1);
    rec_grid.attach(reset_ui_btn.button(), 1, 1, 1, 1);
    rec_card.append(&rec_grid);
    body.append(&rec_card);

    // ── 4. Recent System Alerts ──────────────────────────────────────────────
    let alerts_card = make_section_card("", None);
    let a_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let a_titles = GtkBox::new(Orientation::Vertical, 2);
    a_titles.set_hexpand(true);
    let a_t = Label::new(Some("Recent System Alerts"));
    a_t.add_css_class("section-title");
    a_t.set_halign(Align::Start);
    a_t.set_xalign(0.0);
    let a_s = Label::new(Some("Latest warnings and errors from this boot."));
    a_s.add_css_class("section-subtitle");
    a_s.set_halign(Align::Start);
    a_s.set_xalign(0.0);
    a_titles.append(&a_t);
    a_titles.append(&a_s);

    let a_refresh_btn = Button::with_label("Refresh");
    a_refresh_btn.add_css_class("action-btn");
    let a_copy_btn = Button::with_label("Copy Diagnostic Report");
    a_copy_btn.add_css_class("action-btn");
    a_hdr.append(&a_titles);
    a_hdr.append(&a_refresh_btn);
    a_hdr.append(&a_copy_btn);
    alerts_card.append(&a_hdr);

    let alerts_scroll = ScrolledWindow::new();
    alerts_scroll.set_policy(PolicyType::Automatic, PolicyType::Automatic);
    alerts_scroll.set_min_content_height(150);
    alerts_scroll.set_max_content_height(210);
    alerts_scroll.add_css_class("diag-log-box");

    let alerts_lbl = Label::new(Some("Loading recent system alerts…"));
    alerts_lbl.add_css_class("diag-log-text");
    alerts_lbl.set_halign(Align::Start);
    alerts_lbl.set_valign(Align::Start);
    alerts_lbl.set_xalign(0.0);
    alerts_lbl.set_selectable(true);
    alerts_lbl.set_wrap(true);
    alerts_scroll.set_child(Some(&alerts_lbl));
    alerts_card.append(&alerts_scroll);
    body.append(&alerts_card);

    let alerts_slot: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let load_alerts = {
        let lbl_c = alerts_lbl.clone();
        let slot_c = alerts_slot.clone();
        let btn_c = a_refresh_btn.clone();
        Rc::new(move || {
            btn_c.set_sensitive(false);
            let l_done = lbl_c.clone();
            let s_done = slot_c.clone();
            let b_done = btn_c.clone();
            state::spawn_bg(read_recent_alerts, move |txt| {
                b_done.set_sensitive(true);
                l_done.set_text(&txt);
                *s_done.borrow_mut() = txt;
            });
        })
    };
    load_alerts();
    {
        let l_c = load_alerts.clone();
        a_refresh_btn.connect_clicked(move |_| l_c());
    }
    {
        let slot_c = alerts_slot.clone();
        let t_c = toast.clone();
        a_copy_btn.connect_clicked(move |_| {
            let text = slot_c.borrow().clone();
            let report = format!(
                "Gulf OS Diagnostic Report\nOS: Gulf OS\nRAM: {:.1} GB\n\nRecent Alerts:\n{}\n",
                state::total_ram_gb(),
                text
            );
            let t_done = t_c.clone();
            state::spawn_bg(
                move || state::copy_to_clipboard(&report),
                move |res| match res {
                    Ok(()) => t_done.show("Copied diagnostic report"),
                    Err(err) => t_done.show_error(&err),
                },
            );
        });
    }

    // ── 5. Power & Firmware ──────────────────────────────────────────────────
    let pwr_card = make_section_card(
        "Power & Firmware",
        Some("Restart your computer quickly or enter firmware setup."),
    );
    let pwr_grid = Grid::new();
    pwr_grid.set_column_spacing(10);
    pwr_grid.set_row_spacing(10);
    pwr_grid.set_column_homogeneous(true);

    let soft_btn = HelpActionButton::with_subtitle(
        guide,
        "Soft Reboot",
        "Fast restart of the system session",
        "Attempts a fast user-space reboot, falling back to a normal restart if needed.",
        Some(StatusBadge::Reboot),
        "action-btn",
    );
    {
        let parent_c = parent.clone();
        let t_c = toast.clone();
        soft_btn.button().connect_clicked(move |_| {
            let t_ok = t_c.clone();
            show_confirm_dialog(
                &parent_c,
                "Soft Reboot?",
                "Your session will restart quickly. Please save any open work first.",
                "Soft Reboot",
                true,
                move || {
                    let t_done = t_ok.clone();
                    state::spawn_bg(
                        || {
                            let ok = Command::new("systemctl")
                                .arg("soft-reboot")
                                .output()
                                .map(|o| o.status.success())
                                .unwrap_or(false);
                            if ok {
                                Ok(())
                            } else {
                                state::spawn_detached("systemctl", &["reboot"])
                            }
                        },
                        move |res| {
                            if let Err(err) = res {
                                t_done.show_error(&err);
                            }
                        },
                    );
                },
            );
        });
    }

    let bios_btn = HelpActionButton::with_subtitle(
        guide,
        "Reboot to BIOS / UEFI",
        "Restart straight into firmware setup",
        "Saves you from pressing function keys during startup.",
        Some(StatusBadge::Reboot),
        "danger-btn",
    );
    {
        let parent_c = parent.clone();
        let t_c = toast.clone();
        bios_btn.button().connect_clicked(move |_| {
            let t_ok = t_c.clone();
            show_confirm_dialog(
                &parent_c,
                "Reboot to BIOS / UEFI?",
                "Your computer will restart immediately into firmware setup. Save all open work first.",
                "Reboot Now",
                true,
                move || {
                    if let Err(err) =
                        state::spawn_detached("systemctl", &["reboot", "--firmware-setup"])
                    {
                        t_ok.show_error(&err);
                    }
                },
            );
        });
    }

    pwr_grid.attach(soft_btn.button(), 0, 0, 1, 1);
    pwr_grid.attach(bios_btn.button(), 1, 0, 1, 1);
    pwr_card.append(&pwr_grid);
    body.append(&pwr_card);

    scroll.set_child(Some(&body));
    scroll
}
