use crate::state;
use crate::widgets::{
    make_page_scroll,
    make_page_header, make_section_card, show_confirm_dialog, show_toast,
    HelpActionButton, QuickGuide, SettingRow, StatusBadge,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Grid, Label, Orientation, ProgressBar,
    ScrolledWindow, Switch,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone)]
struct AboutInfo {
    os_name: String,
    kernel: String,
    cpu: String,
    ram: String,
    ram_fraction: Option<f64>,
    disk: String,
    disk_fraction: Option<f64>,
}

#[derive(Debug, Clone)]
struct AutoUpdateState {
    available: bool,
    enabled: bool,
    status_text: String,
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.1} TB", b / TB)
    } else if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn read_memory_usage() -> (String, Option<f64>) {
    if let Ok(raw) = fs::read_to_string("/proc/meminfo") {
        let mut total_kb: Option<u64> = None;
        let mut avail_kb: Option<u64> = None;
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
            }
        }
        if let Some(total) = total_kb {
            if total > 0 {
                if let Some(avail) = avail_kb {
                    let used = total.saturating_sub(avail);
                    let frac = (used as f64 / total as f64).clamp(0.0, 1.0);
                    return (
                        format!(
                            "{} used of {}",
                            format_bytes(used.saturating_mul(1024)),
                            format_bytes(total.saturating_mul(1024))
                        ),
                        Some(frac),
                    );
                }
                return (format_bytes(total.saturating_mul(1024)), None);
            }
        }
    }

    let gb = state::total_ram_gb();
    if gb > 0.0 {
        (format!("{:.1} GB", gb), None)
    } else {
        ("Unknown".to_string(), None)
    }
}

/// Reads writable storage from `/var` first (Fedora Atomic / bootc mounts `/` as
/// read-only composefs), falling back to `/sysroot` and then `/`.
fn read_storage_usage() -> (String, Option<f64>) {
    let mut fallback: Option<(String, Option<f64>)> = None;
    for mount in ["/var", "/sysroot", "/"] {
        let Ok(out) = Command::new("df").args(["-B1", "-P", mount]).output() else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        let Some(line) = txt.lines().nth(1) else {
            continue;
        };
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }
        let (Ok(total), Ok(used), Ok(avail)) = (
            cols[1].parse::<u64>(),
            cols[2].parse::<u64>(),
            cols[3].parse::<u64>(),
        ) else {
            continue;
        };
        if total == 0 {
            continue;
        }
        let frac = (used as f64 / total as f64).clamp(0.0, 1.0);
        let summary = format!(
            "{} used of {} ({} free)",
            format_bytes(used),
            format_bytes(total),
            format_bytes(avail)
        );
        if avail > 0 && total > 128 * 1024 * 1024 {
            return (summary, Some(frac));
        }
        if fallback.is_none() {
            fallback = Some((summary, Some(frac)));
        }
    }
    fallback.unwrap_or_else(|| ("Unknown".to_string(), None))
}

fn read_about_info() -> AboutInfo {
    let os_name = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|raw| {
            raw.lines().find_map(|l| {
                l.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "Gulf OS".to_string());

    let kernel = Command::new("uname")
        .args(["-sr"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Linux".to_string());

    let cpu = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|raw| {
            raw.lines().find_map(|l| {
                l.strip_prefix("model name")
                    .and_then(|r| r.split_once(':').map(|(_, v)| v.trim().to_string()))
            })
        })
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let (ram, ram_fraction) = read_memory_usage();
    let (disk, disk_fraction) = read_storage_usage();

    AboutInfo {
        os_name,
        kernel,
        cpu,
        ram,
        ram_fraction,
        disk,
        disk_fraction,
    }
}

fn query_auto_updates() -> AutoUpdateState {
    match Command::new("systemctl")
        .args(["is-enabled", "bootc-fetch-apply-updates.timer"])
        .output()
    {
        Ok(out) => {
            let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if txt == "enabled" || txt == "enabled-runtime" {
                AutoUpdateState {
                    available: true,
                    enabled: true,
                    status_text: "Enabled — checks and stages updates automatically.".to_string(),
                }
            } else if txt == "disabled" || txt == "static" || txt == "indirect" {
                AutoUpdateState {
                    available: true,
                    enabled: false,
                    status_text: "Disabled — updates run only when you click Upgrade Gulf OS."
                        .to_string(),
                }
            } else {
                let reason = if !txt.is_empty() {
                    txt
                } else if !err.is_empty() {
                    err
                } else {
                    "timer not installed".to_string()
                };
                AutoUpdateState {
                    available: false,
                    enabled: false,
                    status_text: format!("Unavailable ({})", reason),
                }
            }
        }
        Err(_) => AutoUpdateState {
            available: false,
            enabled: false,
            status_text: "systemctl not available in this environment.".to_string(),
        },
    }
}

fn make_about_tile(key: &str, value: &str) -> GtkBox {
    make_about_tile_with_bar(key, value, None)
}

fn make_about_tile_with_bar(key: &str, value: &str, fraction: Option<f64>) -> GtkBox {
    let tile = GtkBox::new(Orientation::Vertical, 4);
    tile.add_css_class("about-tile");
    tile.set_hexpand(true);

    let k = Label::new(Some(key));
    k.add_css_class("about-key");
    k.set_halign(Align::Start);
    k.set_xalign(0.0);

    let v = Label::new(Some(value));
    v.add_css_class("about-val");
    v.set_halign(Align::Start);
    v.set_xalign(0.0);
    v.set_wrap(true);

    tile.append(&k);
    tile.append(&v);

    if let Some(frac) = fraction {
        let clamped = frac.clamp(0.0, 1.0);
        let bar = ProgressBar::new();
        bar.set_fraction(clamped);
        bar.set_margin_top(4);
        bar.add_css_class("usage-bar");
        if clamped >= 0.92 {
            bar.add_css_class("usage-crit");
        } else if clamped >= 0.80 {
            bar.add_css_class("usage-warn");
        }
        tile.append(&bar);
    }

    tile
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
        "System",
        "Inspect hardware details, clean up disk space, and control automatic updates.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    // ── About Gulf OS Card ───────────────────────────────────────────────────
    let about_card = make_section_card("", None);
    let about_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let about_titles = GtkBox::new(Orientation::Vertical, 2);
    about_titles.set_hexpand(true);
    let about_t = Label::new(Some("About Gulf OS"));
    about_t.add_css_class("section-title");
    about_t.set_halign(Align::Start);
    about_t.set_xalign(0.0);
    let about_s = Label::new(Some("System & hardware snapshot."));
    about_s.add_css_class("section-subtitle");
    about_s.set_halign(Align::Start);
    about_s.set_xalign(0.0);
    about_titles.append(&about_t);
    about_titles.append(&about_s);

    let copy_specs_btn = Button::with_label("Copy Specs");
    copy_specs_btn.add_css_class("action-btn");
    copy_specs_btn.set_valign(Align::Center);
    copy_specs_btn.set_sensitive(false);

    about_hdr.append(&about_titles);
    about_hdr.append(&copy_specs_btn);
    about_card.append(&about_hdr);

    let about_grid = Grid::new();
    about_grid.set_column_spacing(10);
    about_grid.set_row_spacing(10);
    about_grid.set_column_homogeneous(true);
    let loading_about = Label::new(Some("Reading system specs…"));
    loading_about.add_css_class("muted-label");
    loading_about.set_halign(Align::Start);
    about_grid.attach(&loading_about, 0, 0, 2, 1);
    about_card.append(&about_grid);
    body.append(&about_card);

    let specs_slot: Rc<RefCell<Option<AboutInfo>>> = Rc::new(RefCell::new(None));
    {
        let specs_c = specs_slot.clone();
        let copy_btn_c = copy_specs_btn.clone();
        state::spawn_bg(read_about_info, move |info| {
            while let Some(child) = about_grid.first_child() {
                about_grid.remove(&child);
            }
            about_grid.attach(&make_about_tile("OS VERSION", &info.os_name), 0, 0, 1, 1);
            about_grid.attach(&make_about_tile("KERNEL", &info.kernel), 1, 0, 1, 1);
            about_grid.attach(&make_about_tile("PROCESSOR", &info.cpu), 0, 1, 2, 1);
            about_grid.attach(
                &make_about_tile_with_bar("MEMORY", &info.ram, info.ram_fraction),
                0,
                2,
                1,
                1,
            );
            about_grid.attach(
                &make_about_tile_with_bar("STORAGE", &info.disk, info.disk_fraction),
                1,
                2,
                1,
                1,
            );
            *specs_c.borrow_mut() = Some(info);
            copy_btn_c.set_sensitive(true);
        });
    }

    {
        let specs_c = specs_slot.clone();
        let toast_c = toast.clone();
        copy_specs_btn.connect_clicked(move |_| {
            let Some(info) = specs_c.borrow().clone() else {
                return;
            };
            let summary = format!(
                "OS: {}\nKernel: {}\nCPU: {}\nMemory: {}\nStorage: {}\n",
                info.os_name, info.kernel, info.cpu, info.ram, info.disk
            );
            let t_done = toast_c.clone();
            state::spawn_bg(
                move || state::copy_to_clipboard(&summary),
                move |res| match res {
                    Ok(()) => show_toast(&t_done, "Copied system specs to clipboard.", false),
                    Err(err) => show_toast(&t_done, &err, true),
                },
            );
        });
    }


    let maint_card = make_section_card(
        "Maintenance",
        Some("Free disk space or restart into firmware setup."),
    );

    // Maintenance actions
    let act_grid = Grid::new();
    act_grid.set_column_spacing(10);
    act_grid.set_row_spacing(10);
    act_grid.set_column_homogeneous(true);

    let clean_btn = HelpActionButton::with_subtitle(
        guide,
        "Clean System Cache",
        "Trim systemd journal logs older than 7 days",
        "Opens a terminal running `sudo journalctl --vacuum-time=7d` to reclaim disk space safely without removing apps.",
        None,
        "action-btn",
    );
    let toast_cl = toast.clone();
    clean_btn.button().connect_clicked(move |_| {
        let res = state::spawn_detached(
            "foot",
            &[
                "-e",
                "sh",
                "-c",
                "sudo journalctl --vacuum-time=7d && echo '\\nCleaned. Press Enter...' && read",
            ],
        );
        if let Err(err) = res {
            show_toast(&toast_cl, &err, true);
        }
    });

    let bios_btn = HelpActionButton::with_subtitle(
        guide,
        "Reboot to BIOS / UEFI",
        "Restart straight into firmware setup screen",
        "Warning: immediately restarts your computer into BIOS / UEFI settings after confirmation. Save open work first.",
        Some(StatusBadge::Reboot),
        "danger-btn",
    );
    let parent_bios = parent.clone();
    let toast_bios = toast.clone();
    bios_btn.button().connect_clicked(move |_| {
        let t_ok = toast_bios.clone();
        show_confirm_dialog(
            &parent_bios,
            "Reboot to BIOS / UEFI?",
            "Your computer will restart immediately into firmware setup (`systemctl reboot --firmware-setup`). Please save all open work before continuing.",
            "Reboot Now",
            true,
            move || {
                if let Err(err) = state::spawn_detached("systemctl", &["reboot", "--firmware-setup"])
                {
                    show_toast(&t_ok, &err, true);
                }
            },
        );
    });

    act_grid.attach(clean_btn.button(), 0, 0, 1, 1);
    act_grid.attach(bios_btn.button(), 1, 0, 1, 1);
    maint_card.append(&act_grid);

    body.append(&maint_card);

    // ── Auto-Updates Toggle Card ─────────────────────────────────────────────
    let auto_card = make_section_card(
        "Automatic Updates",
        Some("Checks for and stages Gulf OS updates automatically in the background."),
    );

    let auto_guard = Rc::new(Cell::new(false));
    let auto_sw = Switch::new();
    let auto_status_lbl = Label::new(Some("Checking timer status…"));
    auto_status_lbl.add_css_class("setting-subtitle");
    auto_status_lbl.set_halign(Align::Start);
    auto_status_lbl.set_xalign(0.0);
    auto_status_lbl.set_wrap(true);

    auto_card.append(
        SettingRow::new(
            guide,
            "Auto-Updates Timer",
            "Downloads updates automatically so they are ready on your next reboot.",
            "Enables or disables automatic background update checks. Updates apply only when you restart.",
            None,
            &auto_sw,
        )
        .widget(),
    );
    auto_card.append(&auto_status_lbl);
    body.append(&auto_card);

    {
        let sw_c = auto_sw.clone();
        let g_c = auto_guard.clone();
        let lbl_c = auto_status_lbl.clone();
        state::spawn_bg(query_auto_updates, move |st| {
            lbl_c.set_text(&st.status_text);
            sw_c.set_sensitive(st.available);
            if st.available {
                g_c.set(true);
                sw_c.set_active(st.enabled);
                sw_c.set_state(st.enabled);
                g_c.set(false);
            }
        });
    }

    {
        let g_c = auto_guard.clone();
        let lbl_c = auto_status_lbl.clone();
        let toast_c = toast.clone();
        auto_sw.connect_state_set(move |sw, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let action = if active { "enable" } else { "disable" };
            let sw_done = sw.clone();
            let g_done = g_c.clone();
            let l_done = lbl_c.clone();
            let t_done = toast_c.clone();

            state::spawn_bg(
                move || {
                    let direct = Command::new("systemctl")
                        .args([action, "--now", "bootc-fetch-apply-updates.timer"])
                        .output();
                    match direct {
                        Ok(out) if out.status.success() => Ok(()),
                        _ => {
                            // Try graphical polkit elevation if unprivileged.
                            match Command::new("pkexec")
                                .args([
                                    "systemctl",
                                    action,
                                    "--now",
                                    "bootc-fetch-apply-updates.timer",
                                ])
                                .output()
                            {
                                Ok(out) if out.status.success() => Ok(()),
                                Ok(out) => {
                                    let err =
                                        String::from_utf8_lossy(&out.stderr).trim().to_string();
                                    Err(if err.is_empty() {
                                        "Authorization cancelled or systemctl failed.".to_string()
                                    } else {
                                        err
                                    })
                                }
                                Err(e) => Err(format!("Could not change timer: {}", e)),
                            }
                        }
                    }
                },
                move |res| match res {
                    Ok(()) => {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                        l_done.set_text(if active {
                            "Enabled — checks and stages updates automatically."
                        } else {
                            "Disabled — updates run only when you click Upgrade Gulf OS."
                        });
                        show_toast(
                            &t_done,
                            if active {
                                "Automatic updates enabled."
                            } else {
                                "Automatic updates disabled."
                            },
                            false,
                        );
                    }
                    Err(err) => {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        show_toast(&t_done, &err, true);
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
