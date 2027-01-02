use crate::state;
use crate::widgets::{
    make_page_header, make_page_scroll, make_section_card, ToastController, QuickGuide, SettingRow,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Grid, Label, Orientation, ProgressBar, ScrolledWindow, Switch,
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
        .unwrap_or_else(|| "Unknown Processor".to_string());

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
            if txt == "enabled" || txt == "enabled-runtime" {
                AutoUpdateState {
                    available: true,
                    enabled: true,
                    status_text: "Enabled — checks and prepares updates automatically.".to_string(),
                }
            } else if txt == "disabled" || txt == "static" || txt == "indirect" {
                AutoUpdateState {
                    available: true,
                    enabled: false,
                    status_text: "Off — updates run only when you start them from Time Machine."
                        .to_string(),
                }
            } else {
                AutoUpdateState {
                    available: false,
                    enabled: false,
                    status_text: "Automatic updates are not available on this device.".to_string(),
                }
            }
        }
        Err(_) => AutoUpdateState {
            available: false,
            enabled: false,
            status_text: "Automatic updates are not available on this device.".to_string(),
        },
    }
}

fn make_about_tile(key: &str, value: &str, fraction: Option<f64>) -> GtkBox {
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

pub fn build_page(guide: &QuickGuide, toast: &ToastController) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "About",
        "View hardware specifications and manage automatic Gulf OS updates.",
    ));

    // ── About Gulf OS Card ───────────────────────────────────────────────────
    let about_card = make_section_card("", None);
    let about_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let about_titles = GtkBox::new(Orientation::Vertical, 2);
    about_titles.set_hexpand(true);
    let about_t = Label::new(Some("About Gulf OS"));
    about_t.add_css_class("section-title");
    about_t.set_halign(Align::Start);
    about_t.set_xalign(0.0);
    let about_s = Label::new(Some("Hardware and system overview."));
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
            about_grid.attach(&make_about_tile("OS VERSION", &info.os_name, None), 0, 0, 1, 1);
            about_grid.attach(&make_about_tile("KERNEL", &info.kernel, None), 1, 0, 1, 1);
            about_grid.attach(&make_about_tile("PROCESSOR", &info.cpu, None), 0, 1, 2, 1);
            about_grid.attach(
                &make_about_tile("MEMORY", &info.ram, info.ram_fraction),
                0,
                2,
                1,
                1,
            );
            about_grid.attach(
                &make_about_tile("STORAGE", &info.disk, info.disk_fraction),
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
                    Ok(()) => t_done.show("Copied system specs"),
                    Err(err) => t_done.show_error(&err),
                },
            );
        });
    }

    // ── Automatic Updates Card ───────────────────────────────────────────────
    let auto_card = make_section_card(
        "Automatic Updates",
        Some("Keep Gulf OS up to date quietly in the background."),
    );

    let auto_guard = Rc::new(Cell::new(false));
    let auto_sw = Switch::new();
    let auto_status_lbl = Label::new(Some("Checking update status…"));
    auto_status_lbl.add_css_class("setting-subtitle");
    auto_status_lbl.set_halign(Align::Start);
    auto_status_lbl.set_xalign(0.0);
    auto_status_lbl.set_wrap(true);

    auto_card.append(
        SettingRow::new(
            guide,
            "Automatic Updates",
            "Download updates in the background so they are ready on your next restart.",
            "Updates never interrupt your work and apply safely after restarting.",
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
                        _ => match Command::new("pkexec")
                            .args([
                                "systemctl",
                                action,
                                "--now",
                                "bootc-fetch-apply-updates.timer",
                            ])
                            .output()
                        {
                            Ok(out) if out.status.success() => Ok(()),
                            _ => Err("Could not change automatic update setting.".to_string()),
                        },
                    }
                },
                move |res| match res {
                    Ok(()) => {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                        l_done.set_text(if active {
                            "Enabled — checks and prepares updates automatically."
                        } else {
                            "Off — updates run only when you start them from Time Machine."
                        });
                    }
                    Err(err) => {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        t_done.show_error(&err);
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
