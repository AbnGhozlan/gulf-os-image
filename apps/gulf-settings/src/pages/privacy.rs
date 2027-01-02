use crate::niri_kdl;
use crate::state;
use crate::style;
use crate::widgets::{
    make_divider, make_page_header, make_page_scroll, make_section_card, show_confirm_dialog,
    show_toast, QuickGuide, SettingRow,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Entry, FileDialog, FileFilter, Label,
    Orientation, ScrolledWindow, Switch,
};
use std::fs;
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

const PROTECTED_PROCESSES: &[&str] = &[
    "niri",
    "gulf-shell",
    "gulf-settings",
    "gulf-greeter",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "systemd",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-launch",
    "xwayland-satellite",
    "swaybg",
    "swayidle",
    "mako",
    "polkit-mate-authentication-agent-1",
    "cage",
    "greetd",
    "udiskie",
    "wl-paste",
    "cliphist",
    "xdg-desktop-portal",
    "xdg-desktop-portal-gtk",
    "xdg-desktop-portal-gnome",
    "gvfsd",
    "at-spi-bus-launcher",
    "spice-vdagent",
];

#[derive(Debug, Clone)]
struct ProcessEntry {
    pid: u32,
    name: String,
    rss_mb: f64,
}

fn read_uid_from_status(raw: &str) -> Option<u32> {
    raw.lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|s| s.parse::<u32>().ok())
}

fn scan_background_processes() -> Vec<ProcessEntry> {
    let my_pid = std::process::id();
    let my_uid = fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|raw| read_uid_from_status(&raw));
    let Some(uid) = my_uid else {
        return Vec::new();
    };

    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };

    let mut procs = Vec::new();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Ok(pid) = fname.to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let status_path = entry.path().join("status");
        let Ok(status) = fs::read_to_string(&status_path) else {
            continue;
        };
        if read_uid_from_status(&status) != Some(uid) {
            continue;
        }

        let mut name = String::new();
        let mut rss_kb: u64 = 0;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Name:") {
                name = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("VmRSS:") {
                rss_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }

        if name.is_empty() || rss_kb < 1024 {
            continue;
        }
        if PROTECTED_PROCESSES
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&name))
        {
            continue;
        }

        procs.push(ProcessEntry {
            pid,
            name,
            rss_mb: rss_kb as f64 / 1024.0,
        });
    }

    procs.sort_by(|a, b| {
        b.rss_mb
            .partial_cmp(&a.rss_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    procs.truncate(10);
    procs
}

fn parse_app_ids(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn render_process_rows(
    container: &GtkBox,
    procs: Vec<ProcessEntry>,
    parent: &ApplicationWindow,
    toast: &Label,
    on_refresh: &Rc<dyn Fn()>,
) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    if procs.is_empty() {
        let empty = Label::new(Some("No high-memory user background apps detected."));
        empty.add_css_class("muted-label");
        empty.set_halign(Align::Start);
        empty.set_xalign(0.0);
        container.append(&empty);
        return;
    }

    for proc_item in procs {
        let row = GtkBox::new(Orientation::Horizontal, 10);
        row.add_css_class("proc-row");
        row.set_valign(Align::Center);

        let text_col = GtkBox::new(Orientation::Vertical, 1);
        text_col.set_hexpand(true);
        let name_lbl = Label::new(Some(&proc_item.name));
        name_lbl.add_css_class("setting-title");
        name_lbl.set_halign(Align::Start);
        name_lbl.set_xalign(0.0);
        let pid_lbl = Label::new(Some(&format!("PID {}", proc_item.pid)));
        pid_lbl.add_css_class("setting-subtitle");
        pid_lbl.set_halign(Align::Start);
        pid_lbl.set_xalign(0.0);
        text_col.append(&name_lbl);
        text_col.append(&pid_lbl);

        let mem_lbl = Label::new(Some(&format!("{:.0} MB", proc_item.rss_mb)));
        mem_lbl.add_css_class("mem-pill");
        mem_lbl.set_valign(Align::Center);

        let end_btn = Button::with_label("End");
        end_btn.add_css_class("danger-btn");
        end_btn.set_valign(Align::Center);

        let parent_c = parent.clone();
        let toast_c = toast.clone();
        let refresh_c = on_refresh.clone();
        let p_name = proc_item.name.clone();
        let pid = proc_item.pid;
        end_btn.connect_clicked(move |_| {
            let name_ok = p_name.clone();
            let t_ok = toast_c.clone();
            let r_ok = refresh_c.clone();
            show_confirm_dialog(
                &parent_c,
                "End Background App?",
                &format!(
                    "Send a graceful stop signal (SIGTERM) to \"{}\" (PID {})?",
                    p_name, pid
                ),
                "End Process",
                true,
                move || {
                    let pid_str = pid.to_string();
                    let name_bg = name_ok.clone();
                    let t_bg = t_ok.clone();
                    let r_bg = r_ok.clone();
                    state::spawn_bg(
                        move || {
                            Command::new("kill")
                                .args(["-TERM", &pid_str])
                                .output()
                                .map_err(|e| format!("Could not stop process: {}", e))
                                .and_then(|o| {
                                    if o.status.success() {
                                        Ok(())
                                    } else {
                                        Err(format!(
                                            "Could not stop {} (it may have already exited).",
                                            name_bg
                                        ))
                                    }
                                })
                        },
                        move |res| match res {
                            Ok(()) => {
                                show_toast(
                                    &t_bg,
                                    &format!("Sent stop signal to {}.", name_ok),
                                    false,
                                );
                                let r_later = r_bg.clone();
                                glib::timeout_add_local_once(
                                    Duration::from_millis(350),
                                    move || r_later(),
                                );
                            }
                            Err(err) => show_toast(&t_bg, &err, true),
                        },
                    );
                },
            );
        });

        row.append(&text_col);
        row.append(&mem_lbl);
        row.append(&end_btn);
        container.append(&row);
    }
}

pub fn build_page(parent: &ApplicationWindow, guide: &QuickGuide) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "Privacy & Backup",
        "Protect sensitive apps during screen sharing, monitor background memory, and back up your profile.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let initial_niri = state::load_niri_prefs();

    // ── Card 1: Niri Screencast Privacy Shield ───────────────────────────────
    let shield_card = make_section_card(
        "Screencast Privacy Shield",
        Some("Updates ~/.config/niri/gulf-user.kdl while keeping layout and touchpad rules intact."),
    );

    let niri_guard = std::rc::Rc::new(std::cell::Cell::new(false));
    let hide_sw = Switch::new();
    hide_sw.set_active(initial_niri.hide_sensitive_apps_screencast);

    let app_ids_entry = Entry::new();
    app_ids_entry.add_css_class("field-entry");
    app_ids_entry.set_hexpand(true);
    app_ids_entry.set_placeholder_text(Some("1password, bitwarden, org.telegram.desktop"));
    app_ids_entry.set_text(&initial_niri.sensitive_app_ids.join(", "));

    let apply_ids_btn = Button::with_label("Apply");
    apply_ids_btn.add_css_class("action-btn");

    let red_sw = Switch::new();
    red_sw.set_active(initial_niri.red_border_on_share);

    {
        let entry_c = app_ids_entry.clone();
        let red_c = red_sw.clone();
        let t_c = toast.clone();
        let g_c = niri_guard.clone();
        hide_sw.connect_state_set(move |_, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let mut merged = state::load_niri_prefs();
            merged.hide_sensitive_apps_screencast = active;
            merged.sensitive_app_ids = parse_app_ids(&entry_c.text());
            merged.red_border_on_share = red_c.is_active();
            match niri_kdl::save_and_write_niri_prefs(&merged) {
                Ok(()) => show_toast(
                    &t_c,
                    if active {
                        "Screencast privacy shield enabled."
                    } else {
                        "Screencast privacy shield disabled."
                    },
                    false,
                ),
                Err(err) => show_toast(&t_c, &err, true),
            }
            glib::Propagation::Proceed
        });
    }

    {
        let hide_c = hide_sw.clone();
        let entry_c = app_ids_entry.clone();
        let red_c = red_sw.clone();
        let t_c = toast.clone();
        apply_ids_btn.connect_clicked(move |_| {
            let mut merged = state::load_niri_prefs();
            merged.hide_sensitive_apps_screencast = hide_c.is_active();
            merged.sensitive_app_ids = parse_app_ids(&entry_c.text());
            merged.red_border_on_share = red_c.is_active();
            match niri_kdl::save_and_write_niri_prefs(&merged) {
                Ok(()) => show_toast(&t_c, "Saved protected app IDs to gulf-user.kdl.", false),
                Err(err) => show_toast(&t_c, &err, true),
            }
        });
    }

    {
        let hide_c = hide_sw.clone();
        let entry_c = app_ids_entry.clone();
        let t_c = toast.clone();
        let g_c = niri_guard.clone();
        red_sw.connect_state_set(move |_, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let mut merged = state::load_niri_prefs();
            merged.hide_sensitive_apps_screencast = hide_c.is_active();
            merged.sensitive_app_ids = parse_app_ids(&entry_c.text());
            merged.red_border_on_share = active;
            match niri_kdl::save_and_write_niri_prefs(&merged) {
                Ok(()) => show_toast(
                    &t_c,
                    if active {
                        "Red border on shared windows enabled."
                    } else {
                        "Red border on shared windows disabled."
                    },
                    false,
                ),
                Err(err) => show_toast(&t_c, &err, true),
            }
            glib::Propagation::Proceed
        });
    }

    shield_card.append(
        SettingRow::new(
            guide,
            "Hide Sensitive Apps During Screen Share",
            "Black out password managers, chat apps, and notification popups from screencasts.",
            "Adds Niri `block-out-from \"screencast\"` window-rule and notification layer-rule entries.",
            None,
            &hide_sw,
        )
        .widget(),
    );

    let ids_row = GtkBox::new(Orientation::Horizontal, 8);
    ids_row.set_margin_start(8);
    ids_row.set_margin_end(8);
    ids_row.append(&app_ids_entry);
    ids_row.append(&apply_ids_btn);
    let ids_lbl = Label::new(Some("Protected app IDs (comma-separated):"));
    ids_lbl.add_css_class("field-label");
    ids_lbl.set_halign(Align::Start);
    ids_lbl.set_xalign(0.0);
    ids_lbl.set_margin_start(8);
    shield_card.append(&ids_lbl);
    shield_card.append(&ids_row);
    shield_card.append(&make_divider());

    shield_card.append(
        SettingRow::new(
            guide,
            "Red Border on Shared Window",
            "Highlight any actively shared window with a bright red frame.",
            "Makes it unmistakably clear which window is visible to meeting attendees.",
            None,
            &red_sw,
        )
        .widget(),
    );
    body.append(&shield_card);

    // ── Card 2: Background Apps Monitor ──────────────────────────────────────
    let mon_card = make_section_card("", None);
    let mon_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let mon_titles = GtkBox::new(Orientation::Vertical, 2);
    mon_titles.set_hexpand(true);
    let mon_t = Label::new(Some("Background Apps Monitor"));
    mon_t.add_css_class("section-title");
    mon_t.set_halign(Align::Start);
    mon_t.set_xalign(0.0);
    let mon_s = Label::new(Some(
        "Top user apps consuming RAM (core OS services are hidden for safety).",
    ));
    mon_s.add_css_class("section-subtitle");
    mon_s.set_halign(Align::Start);
    mon_s.set_xalign(0.0);
    mon_s.set_wrap(true);
    mon_titles.append(&mon_t);
    mon_titles.append(&mon_s);

    let mon_refresh_btn = Button::with_label("Refresh");
    mon_refresh_btn.add_css_class("action-btn");
    mon_refresh_btn.set_valign(Align::Center);
    mon_hdr.append(&mon_titles);
    mon_hdr.append(&mon_refresh_btn);
    mon_card.append(&mon_hdr);

    let proc_list = GtkBox::new(Orientation::Vertical, 8);
    let proc_loading = Label::new(Some("Scanning running user apps…"));
    proc_loading.add_css_class("muted-label");
    proc_loading.set_halign(Align::Start);
    proc_list.append(&proc_loading);
    mon_card.append(&proc_list);
    body.append(&mon_card);

    let refresh_slot: Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>> =
        Rc::new(std::cell::RefCell::new(None));
    let refresh_fn: Rc<dyn Fn()> = {
        let list_c = proc_list.clone();
        let parent_c = parent.clone();
        let toast_c = toast.clone();
        let btn_c = mon_refresh_btn.clone();
        let weak_slot = Rc::downgrade(&refresh_slot);
        Rc::new(move || {
            btn_c.set_sensitive(false);
            let l_done = list_c.clone();
            let p_done = parent_c.clone();
            let t_done = toast_c.clone();
            let b_done = btn_c.clone();
            let w_done = weak_slot.clone();
            state::spawn_bg(scan_background_processes, move |procs| {
                b_done.set_sensitive(true);
                if let Some(strong) = w_done.upgrade() {
                    if let Some(cb) = strong.borrow().as_ref() {
                        render_process_rows(&l_done, procs, &p_done, &t_done, cb);
                    }
                }
            });
        })
    };
    *refresh_slot.borrow_mut() = Some(refresh_fn.clone());
    refresh_fn();
    {
        let r_c = refresh_fn.clone();
        mon_refresh_btn.connect_clicked(move |_| r_c());
    }

    // ── Card 3: Gulf Profile Backup ──────────────────────────────────────────
    let backup_card = make_section_card(
        "Gulf Profile Backup",
        Some("Portable JSON backup of Companion, Entry Modes, Pinned Clipboard, Appearance, and Niri settings. API keys (ai.json) are always excluded for security."),
    );

    let backup_btns = GtkBox::new(Orientation::Horizontal, 10);
    backup_btns.set_halign(Align::Start);

    let export_btn = Button::with_label("Export Profile");
    export_btn.add_css_class("primary-btn");

    let import_btn = Button::with_label("Import Profile…");
    import_btn.add_css_class("action-btn");

    backup_btns.append(&export_btn);
    backup_btns.append(&import_btn);
    backup_card.append(&backup_btns);

    let backup_note = Label::new(Some("Default export location: ~/Gulf-OS-Profile-Backup.json"));
    backup_note.add_css_class("setting-subtitle");
    backup_note.set_halign(Align::Start);
    backup_note.set_xalign(0.0);
    backup_card.append(&backup_note);
    body.append(&backup_card);

    {
        let btn_c = export_btn.clone();
        let t_c = toast.clone();
        export_btn.connect_clicked(move |_| {
            btn_c.set_sensitive(false);
            let b_done = btn_c.clone();
            let t_done = t_c.clone();
            state::spawn_bg(state::export_profile_backup, move |res| {
                b_done.set_sensitive(true);
                match res {
                    Ok(path) => show_toast(
                        &t_done,
                        &format!("Exported profile to {} (API keys excluded).", path.display()),
                        false,
                    ),
                    Err(err) => show_toast(&t_done, &err, true),
                }
            });
        });
    }

    {
        let parent_c = parent.clone();
        let t_c = toast.clone();
        let hide_c = hide_sw.clone();
        let ids_c = app_ids_entry.clone();
        let red_c = red_sw.clone();
        let g_c = niri_guard.clone();
        import_btn.connect_clicked(move |_| {
            let filter = FileFilter::new();
            filter.set_name(Some("JSON Backup Files"));
            filter.add_pattern("*.json");
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            let initial_folder = gio::File::for_path(&home);
            let dialog = FileDialog::builder()
                .title("Import Gulf OS Profile Backup")
                .filters(&filters)
                .initial_folder(&initial_folder)
                .build();

            let t_ok = t_c.clone();
            let h_ok = hide_c.clone();
            let i_ok = ids_c.clone();
            let r_ok = red_c.clone();
            let g_ok = g_c.clone();
            dialog.open(Some(&parent_c), gio::Cancellable::NONE, move |res| {
                let Ok(file) = res else {
                    return;
                };
                let Some(path) = file.path() else {
                    return;
                };
                let t_done = t_ok.clone();
                let h_done = h_ok.clone();
                let i_done = i_ok.clone();
                let r_done = r_ok.clone();
                let g_done = g_ok.clone();
                state::spawn_bg(
                    move || state::import_profile_backup(&path),
                    move |res| match res {
                        Ok((count, restored_appearance, restored_niri)) => {
                            if let Some(app_cfg) = restored_appearance {
                                style::apply_appearance(&app_cfg);
                            }
                            if let Some(niri_cfg) = restored_niri {
                                let _ = niri_kdl::write_user_kdl_only(&niri_cfg);
                                g_done.set(true);
                                i_done.set_text(&niri_cfg.sensitive_app_ids.join(", "));
                                h_done.set_active(niri_cfg.hide_sensitive_apps_screencast);
                                r_done.set_active(niri_cfg.red_border_on_share);
                                g_done.set(false);
                            }
                            show_toast(
                                &t_done,
                                &format!("Imported {} profile section(s) successfully.", count),
                                false,
                            );
                        }
                        Err(err) => show_toast(&t_done, &err, true),
                    },
                );
            });
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
