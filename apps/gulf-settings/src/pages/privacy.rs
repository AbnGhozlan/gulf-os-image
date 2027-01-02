use crate::niri_kdl;
use crate::state;
use crate::style;
use crate::widgets::{
    make_advanced_expander, make_divider, make_page_header, make_page_scroll, make_section_card,
    set_css_flag, show_confirm_dialog, ToastController, QuickGuide, SettingRow,
};
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Entry, EntryIconPosition, FileDialog,
    FileFilter, FlowBox, IconTheme, Image, Label, Orientation, PolicyType, ScrolledWindow,
    SelectionMode, Switch,
};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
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
    "Xwayland",
    "xwayland",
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
    "gvfsd-fuse",
    "at-spi-bus-launcher",
    "at-spi2-registryd",
    "spice-vdagent",
    "sh",
    "bash",
    "zsh",
];

#[derive(Debug, Clone)]
struct InstalledApp {
    app_id: String,
    name: String,
    icon_name: Option<String>,
}

#[derive(Debug, Clone)]
struct ProcessEntry {
    pid: u32,
    name: String,
    rss_mb: f64,
}

fn scan_installed_apps() -> Vec<InstalledApp> {
    let mut dirs = vec!["/usr/share/applications".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{}/.local/share/applications", home));
    }

    let mut seen = HashSet::new();
    let mut apps = Vec::new();

    for dir in dirs {
        let Ok(entries) = fs::read_dir(Path::new(&dir)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if stem.is_empty()
                || stem.eq_ignore_ascii_case("foot-server")
                || stem.eq_ignore_ascii_case("footclient")
            {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };

            let mut in_entry = false;
            let mut name = String::new();
            let mut icon = None;
            let mut wm_class = None;
            let mut hidden = false;

            for line in raw.lines() {
                let t = line.trim();
                if t.starts_with('[') {
                    in_entry = t == "[Desktop Entry]";
                    continue;
                }
                if !in_entry {
                    continue;
                }
                if let Some(v) = t.strip_prefix("Name=") {
                    if name.is_empty() {
                        name = v.trim().to_string();
                    }
                } else if let Some(v) = t.strip_prefix("Icon=") {
                    let s = v.trim();
                    if !s.is_empty() {
                        icon = Some(s.to_string());
                    }
                } else if let Some(v) = t.strip_prefix("StartupWMClass=") {
                    let s = v.trim();
                    if !s.is_empty() {
                        wm_class = Some(s.to_string());
                    }
                } else if let Some(v) = t.strip_prefix("NoDisplay=") {
                    if v.trim().eq_ignore_ascii_case("true") {
                        hidden = true;
                    }
                } else if let Some(v) = t.strip_prefix("Hidden=") {
                    if v.trim().eq_ignore_ascii_case("true") {
                        hidden = true;
                    }
                }
            }

            if hidden || name.is_empty() {
                continue;
            }
            let app_id = wm_class.unwrap_or(stem);
            if seen.insert(app_id.to_ascii_lowercase()) {
                apps.push(InstalledApp {
                    app_id,
                    name,
                    icon_name: icon,
                });
            }
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn friendly_proc_name(comm: &str, cmdline: &str) -> String {
    let base = cmdline
        .split('\0')
        .next()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim();
    let raw = if !base.is_empty() && base.len() < 36 && !base.starts_with('-') {
        base
    } else {
        comm
    };
    let clean = raw.trim();
    let mut chars = clean.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => comm.to_string(),
    }
}

/// Fast pure-Rust `/proc` scanner using `statm`, `comm`, and `cmdline` (<50ms).
fn scan_background_processes() -> Vec<ProcessEntry> {
    let my_pid = std::process::id();
    let Ok(self_meta) = fs::metadata("/proc/self") else {
        return Vec::new();
    };
    let uid = self_meta.uid();

    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };

    let page_bytes = 4096u64;
    let mut procs = Vec::new();

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Ok(pid) = fname.to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }
        let p = entry.path();
        let Ok(meta) = fs::metadata(&p) else {
            continue;
        };
        if meta.uid() != uid {
            continue;
        }
        let Ok(statm) = fs::read_to_string(p.join("statm")) else {
            continue;
        };
        let resident_pages = statm
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let rss_mb = (resident_pages.saturating_mul(page_bytes)) as f64 / (1024.0 * 1024.0);
        if rss_mb < 2.0 {
            continue;
        }

        let comm = fs::read_to_string(p.join("comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm.is_empty() {
            continue;
        }
        let cmdline = fs::read_to_string(p.join("cmdline")).unwrap_or_default();
        let exe_base = cmdline
            .split('\0')
            .next()
            .unwrap_or("")
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim();
        let is_protected = PROTECTED_PROCESSES.iter().any(|prot| {
            if prot.eq_ignore_ascii_case(&comm) || prot.eq_ignore_ascii_case(exe_base) {
                return true;
            }
            // Linux /proc/<pid>/comm truncates process names to 15 bytes.
            if comm.len() == 15 && prot.len() > 15 {
                let prefix: String = prot.chars().take(15).collect();
                if prefix.eq_ignore_ascii_case(&comm) {
                    return true;
                }
            }
            false
        });
        if is_protected {
            continue;
        }

        let display_name = friendly_proc_name(&comm, &cmdline);

        procs.push(ProcessEntry {
            pid,
            name: display_name,
            rss_mb,
        });
    }

    procs.sort_by(|a, b| {
        b.rss_mb
            .partial_cmp(&a.rss_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    procs.truncate(12);
    procs
}

fn is_id_protected(selected: &[String], app_id: &str) -> bool {
    selected.iter().any(|s| s.eq_ignore_ascii_case(app_id))
}

fn save_privacy_prefs(hide: bool, red: bool, ids: Vec<String>, toast: &ToastController) {
    let mut merged = state::load_niri_prefs();
    merged.hide_sensitive_apps_screencast = hide;
    merged.red_border_on_share = red;
    merged.sensitive_app_ids = ids;
    if let Err(err) = niri_kdl::save_and_write_niri_prefs(&merged) {
        toast.show_error(&err);
    }
}

fn render_custom_chips(
    container: &FlowBox,
    selected_ids: &Rc<RefCell<Vec<String>>>,
    installed_ids: &Rc<RefCell<HashSet<String>>>,
    hide_sw: &Switch,
    red_sw: &Switch,
    toast: &ToastController,
) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    let known = installed_ids.borrow();
    let custom: Vec<String> = selected_ids
        .borrow()
        .iter()
        .filter(|id| !known.contains(&id.to_ascii_lowercase()))
        .cloned()
        .collect();
    drop(known);

    for id in custom {
        let chip = GtkBox::new(Orientation::Horizontal, 4);
        chip.add_css_class("custom-id-chip");
        let lbl = Label::new(Some(&id));
        lbl.add_css_class("setting-subtitle");
        let rm_btn = Button::with_label("×");
        rm_btn.add_css_class("eye-btn");

        let sel_c = selected_ids.clone();
        let cont_c = container.clone();
        let inst_c = installed_ids.clone();
        let h_c = hide_sw.clone();
        let r_c = red_sw.clone();
        let t_c = toast.clone();
        let id_rm = id.clone();
        rm_btn.connect_clicked(move |_| {
            let next_ids = {
                let mut list = sel_c.borrow_mut();
                list.retain(|x| !x.eq_ignore_ascii_case(&id_rm));
                list.clone()
            };
            save_privacy_prefs(h_c.is_active(), r_c.is_active(), next_ids, &t_c);
            render_custom_chips(&cont_c, &sel_c, &inst_c, &h_c, &r_c, &t_c);
        });

        chip.append(&lbl);
        chip.append(&rm_btn);
        container.insert(&chip, -1);
    }
}

fn render_process_rows(
    container: &GtkBox,
    procs: Vec<ProcessEntry>,
    parent: &ApplicationWindow,
    toast: &ToastController,
    btn_refresh: &Button,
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
        let pid_lbl = Label::new(Some(&format!("Process {}", proc_item.pid)));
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
        let cont_c = container.clone();
        let btn_ref_c = btn_refresh.clone();
        let p_name = proc_item.name.clone();
        let pid = proc_item.pid;
        end_btn.connect_clicked(move |_| {
            let name_ok = p_name.clone();
            let t_ok = toast_c.clone();
            let p_ok = parent_c.clone();
            let c_ok = cont_c.clone();
            let br_ok = btn_ref_c.clone();
            show_confirm_dialog(
                &parent_c,
                "End Background App?",
                &format!("Ask \"{}\" to close now?", p_name),
                "End App",
                true,
                move || {
                    let pid_str = pid.to_string();
                    let name_bg = name_ok.clone();
                    let t_bg = t_ok.clone();
                    let p_bg = p_ok.clone();
                    let c_bg = c_ok.clone();
                    let br_bg = br_ok.clone();
                    state::spawn_bg(
                        move || {
                            Command::new("kill")
                                .args(["-TERM", &pid_str])
                                .output()
                                .map(|o| o.status.success())
                                .unwrap_or(false)
                        },
                        move |ok| {
                            if ok {
                                t_bg.show(&format!("Stopped {}", name_bg));
                                let p_re = p_bg.clone();
                                let c_re = c_bg.clone();
                                let t_re = t_bg.clone();
                                let br_re = br_bg.clone();
                                glib::timeout_add_local_once(
                                    Duration::from_millis(350),
                                    move || {
                                        state::spawn_bg(scan_background_processes, move |list| {
                                            render_process_rows(&c_re, list, &p_re, &t_re, &br_re);
                                        });
                                    },
                                );
                            } else {
                                t_bg.show_error(&format!("Could not stop {}.", name_bg));
                            }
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
        "Privacy & Backup",
        "Hide private apps during screen sharing, monitor running memory, and back up settings.",
    ));

    let initial_niri = state::load_niri_prefs();
    let selected_ids: Rc<RefCell<Vec<String>>> =
        Rc::new(RefCell::new(initial_niri.sensitive_app_ids.clone()));
    let installed_id_set: Rc<RefCell<HashSet<String>>> = Rc::new(RefCell::new(HashSet::new()));
    let niri_guard = Rc::new(Cell::new(false));

    // ── Card 1: Screencast Privacy Shield ────────────────────────────────────
    let shield_card = make_section_card(
        "Screencast Privacy Shield",
        Some("Hide sensitive windows and notifications whenever you share your screen."),
    );

    let hide_sw = Switch::new();
    hide_sw.set_active(initial_niri.hide_sensitive_apps_screencast);
    let red_sw = Switch::new();
    red_sw.set_active(initial_niri.red_border_on_share);

    {
        let red_c = red_sw.clone();
        let ids_c = selected_ids.clone();
        let t_c = toast.clone();
        let g_c = niri_guard.clone();
        hide_sw.connect_state_set(move |_, active| {
            if !g_c.get() {
                save_privacy_prefs(active, red_c.is_active(), ids_c.borrow().clone(), &t_c);
            }
            glib::Propagation::Proceed
        });
    }

    {
        let hide_c = hide_sw.clone();
        let ids_c = selected_ids.clone();
        let t_c = toast.clone();
        let g_c = niri_guard.clone();
        red_sw.connect_state_set(move |_, active| {
            if !g_c.get() {
                save_privacy_prefs(hide_c.is_active(), active, ids_c.borrow().clone(), &t_c);
            }
            glib::Propagation::Proceed
        });
    }

    shield_card.append(
        SettingRow::new(
            guide,
            "Hide Selected Apps During Screen Share",
            "Automatically black out chosen apps and notification popups.",
            "Protects private chats and passwords from appearing in meetings or recordings.",
            None,
            &hide_sw,
        )
        .widget(),
    );
    shield_card.append(&make_divider());
    shield_card.append(
        SettingRow::new(
            guide,
            "Red Border on Shared Window",
            "Highlight any actively shared window with a bright red frame.",
            "",
            None,
            &red_sw,
        )
        .widget(),
    );
    shield_card.append(&make_divider());

    // Searchable Visual Installed Apps Picker
    let app_search = Entry::new();
    app_search.add_css_class("field-entry");
    app_search.set_placeholder_text(Some("Filter installed apps…"));
    app_search.set_icon_from_icon_name(EntryIconPosition::Primary, Some("system-search-symbolic"));
    shield_card.append(&app_search);

    let apps_scroll = ScrolledWindow::new();
    apps_scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
    apps_scroll.set_min_content_height(150);
    apps_scroll.set_max_content_height(240);
    apps_scroll.set_kinetic_scrolling(true);

    let apps_flow = FlowBox::new();
    apps_flow.set_selection_mode(SelectionMode::None);
    apps_flow.set_homogeneous(true);
    apps_flow.set_row_spacing(8);
    apps_flow.set_column_spacing(8);
    apps_flow.set_min_children_per_line(1);
    apps_flow.set_max_children_per_line(2);

    let apps_loading = Label::new(Some("Loading installed apps…"));
    apps_loading.add_css_class("muted-label");
    apps_loading.set_halign(Align::Start);
    shield_card.append(&apps_loading);

    apps_scroll.set_child(Some(&apps_flow));
    shield_card.append(&apps_scroll);

    // Collapsible Advanced expander for custom App IDs
    let (adv_exp, adv_body) = make_advanced_expander("Advanced");
    let custom_row = GtkBox::new(Orientation::Horizontal, 8);
    let custom_entry = Entry::new();
    custom_entry.add_css_class("field-entry");
    custom_entry.set_hexpand(true);
    custom_entry.set_placeholder_text(Some("Custom app identifier"));
    let add_custom_btn = Button::with_label("Add");
    add_custom_btn.add_css_class("action-btn");
    custom_row.append(&custom_entry);
    custom_row.append(&add_custom_btn);

    let custom_chips = FlowBox::new();
    custom_chips.set_selection_mode(SelectionMode::None);
    custom_chips.set_row_spacing(6);
    custom_chips.set_column_spacing(6);
    adv_body.append(&custom_row);
    adv_body.append(&custom_chips);
    shield_card.append(&adv_exp);

    body.append(&shield_card);

    let app_tile_refs: Rc<RefCell<Vec<(String, String, Button, Label)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let load_apps_once = {
        let apps_loaded = Rc::new(Cell::new(false));
        let flow_c = apps_flow.clone();
        let loading_c = apps_loading.clone();
        let sel_c = selected_ids.clone();
        let inst_c = installed_id_set.clone();
        let tile_refs_c = app_tile_refs.clone();
        let chips_c = custom_chips.clone();
        let h_c = hide_sw.clone();
        let r_c = red_sw.clone();
        let t_c = toast.clone();

        Rc::new(move || {
            if apps_loaded.replace(true) {
                return;
            }
            let flow_c = flow_c.clone();
            let loading_c = loading_c.clone();
            let sel_c = sel_c.clone();
            let inst_c = inst_c.clone();
            let tile_refs_c = tile_refs_c.clone();
            let chips_c = chips_c.clone();
            let h_c = h_c.clone();
            let r_c = r_c.clone();
            let t_c = t_c.clone();

            state::spawn_bg(scan_installed_apps, move |apps| {
                loading_c.set_visible(false);
                let theme = gdk::Display::default().map(|d| IconTheme::for_display(&d));

                for app in apps {
                    inst_c
                        .borrow_mut()
                        .insert(app.app_id.to_ascii_lowercase());

                    let btn = Button::new();
                    btn.add_css_class("app-shield-tile");
                    btn.set_hexpand(true);

                    let row = GtkBox::new(Orientation::Horizontal, 10);
                    row.set_valign(Align::Center);

                    let icon_name = app
                        .icon_name
                        .as_deref()
                        .filter(|n| {
                            theme
                                .as_ref()
                                .map(|th| th.has_icon(n))
                                .unwrap_or(false)
                        })
                        .unwrap_or("application-x-executable");
                    let icon = Image::from_icon_name(icon_name);
                    icon.set_pixel_size(24);

                    let name_lbl = Label::new(Some(&app.name));
                    name_lbl.add_css_class("setting-title");
                    name_lbl.set_halign(Align::Start);
                    name_lbl.set_xalign(0.0);
                    name_lbl.set_hexpand(true);
                    name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);

                    let badge = Label::new(Some("✓"));
                    badge.add_css_class("shield-tag");
                    let is_on = is_id_protected(&sel_c.borrow(), &app.app_id);
                    set_css_flag(&btn, "selected", is_on);
                    badge.set_visible(is_on);

                    row.append(&icon);
                    row.append(&name_lbl);
                    row.append(&badge);
                    btn.set_child(Some(&row));

                    let app_id = app.app_id.clone();
                    let sel_click = sel_c.clone();
                    let h_click = h_c.clone();
                    let r_click = r_c.clone();
                    let t_click = t_c.clone();
                    let badge_click = badge.clone();
                    btn.connect_clicked(move |b| {
                        let (enabled, next_ids) = {
                            let mut list = sel_click.borrow_mut();
                            if is_id_protected(&list, &app_id) {
                                list.retain(|x| !x.eq_ignore_ascii_case(&app_id));
                                (false, list.clone())
                            } else {
                                list.push(app_id.clone());
                                (true, list.clone())
                            }
                        };
                        set_css_flag(b, "selected", enabled);
                        badge_click.set_visible(enabled);
                        save_privacy_prefs(
                            h_click.is_active(),
                            r_click.is_active(),
                            next_ids,
                            &t_click,
                        );
                    });

                    flow_c.insert(&btn, -1);
                    tile_refs_c.borrow_mut().push((
                        app.app_id,
                        app.name.to_lowercase(),
                        btn,
                        badge,
                    ));
                }

                render_custom_chips(&chips_c, &sel_c, &inst_c, &h_c, &r_c, &t_c);
            });
        })
    };

    {
        let refs_c = app_tile_refs.clone();
        app_search.connect_changed(move |entry| {
            let q = entry.text().trim().to_lowercase();
            for (app_id, name_low, btn, _) in refs_c.borrow().iter() {
                let show = q.is_empty()
                    || name_low.contains(&q)
                    || app_id.to_ascii_lowercase().contains(&q);
                if let Some(parent_child) = btn.parent() {
                    parent_child.set_visible(show);
                }
            }
        });
    }

    {
        let entry_c = custom_entry.clone();
        let sel_c = selected_ids.clone();
        let inst_c = installed_id_set.clone();
        let chips_c = custom_chips.clone();
        let h_c = hide_sw.clone();
        let r_c = red_sw.clone();
        let t_c = toast.clone();
        add_custom_btn.connect_clicked(move |_| {
            let val = entry_c.text().trim().to_string();
            if val.is_empty() {
                return;
            }
            entry_c.set_text("");
            let next_ids = {
                let mut list = sel_c.borrow_mut();
                if !is_id_protected(&list, &val) {
                    list.push(val);
                }
                list.clone()
            };
            save_privacy_prefs(h_c.is_active(), r_c.is_active(), next_ids, &t_c);
            render_custom_chips(&chips_c, &sel_c, &inst_c, &h_c, &r_c, &t_c);
        });
    }

    // ── Card 2: Background Apps Monitor (FIXED — no dropped Weak Rc) ─────────
    let mon_card = make_section_card("", None);
    let mon_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let mon_titles = GtkBox::new(Orientation::Vertical, 2);
    mon_titles.set_hexpand(true);
    let mon_t = Label::new(Some("Background Apps Monitor"));
    mon_t.add_css_class("section-title");
    mon_t.set_halign(Align::Start);
    mon_t.set_xalign(0.0);
    let mon_s = Label::new(Some(
        "Top user apps using memory. Essential system services stay protected.",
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

    let trigger_proc_scan = {
        let list_c = proc_list.clone();
        let parent_c = parent.clone();
        let toast_c = toast.clone();
        let btn_c = mon_refresh_btn.clone();
        Rc::new(move || {
            btn_c.set_sensitive(false);
            let l_done = list_c.clone();
            let p_done = parent_c.clone();
            let t_done = toast_c.clone();
            let b_done = btn_c.clone();
            state::spawn_bg(scan_background_processes, move |procs| {
                b_done.set_sensitive(true);
                render_process_rows(&l_done, procs, &p_done, &t_done, &b_done);
            });
        })
    };
    {
        let load_apps = load_apps_once.clone();
        let scan_procs = trigger_proc_scan.clone();
        scroll.connect_map(move |_| {
            load_apps();
            scan_procs();
        });
    }
    {
        let t_scan = trigger_proc_scan.clone();
        mon_refresh_btn.connect_clicked(move |_| t_scan());
    }

    // ── Card 3: Gulf Profile Backup ──────────────────────────────────────────
    let backup_card = make_section_card(
        "Gulf Profile Backup",
        Some("Save or restore your companion, modes, appearance, and layout. API keys are always excluded for security."),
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
                    Ok(_) => t_done.show("Profile backup saved to your home folder"),
                    Err(err) => t_done.show_error(&err),
                }
            });
        });
    }

    {
        let parent_c = parent.clone();
        let t_c = toast.clone();
        let hide_c = hide_sw.clone();
        let red_c = red_sw.clone();
        let sel_c = selected_ids.clone();
        let inst_c = installed_id_set.clone();
        let chips_c = custom_chips.clone();
        let refs_c = app_tile_refs.clone();
        let g_c = niri_guard.clone();
        import_btn.connect_clicked(move |_| {
            let filter = FileFilter::new();
            filter.set_name(Some("Gulf OS Backup"));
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
            let r_ok = red_c.clone();
            let s_ok = sel_c.clone();
            let i_ok = inst_c.clone();
            let c_ok = chips_c.clone();
            let ref_ok = refs_c.clone();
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
                let r_done = r_ok.clone();
                let s_done = s_ok.clone();
                let i_done = i_ok.clone();
                let c_done = c_ok.clone();
                let ref_done = ref_ok.clone();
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
                                *s_done.borrow_mut() = niri_cfg.sensitive_app_ids.clone();
                                h_done.set_active(niri_cfg.hide_sensitive_apps_screencast);
                                r_done.set_active(niri_cfg.red_border_on_share);
                                for (aid, _, btn, badge) in ref_done.borrow().iter() {
                                    let on = is_id_protected(&niri_cfg.sensitive_app_ids, aid);
                                    set_css_flag(btn, "selected", on);
                                    badge.set_visible(on);
                                }
                                render_custom_chips(&c_done, &s_done, &i_done, &h_done, &r_done, &t_done);
                                g_done.set(false);
                            }
                            t_done.show(&format!("Imported {} settings section(s)", count));
                        }
                        Err(err) => t_done.show_error(&err),
                    },
                );
            });
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
