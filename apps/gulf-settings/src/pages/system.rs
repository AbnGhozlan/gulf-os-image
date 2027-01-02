use crate::state;
use crate::widgets::{
    make_divider, make_page_header, make_section_card, show_confirm_dialog, show_toast,
    HelpActionButton, QuickGuide, SettingRow, StatusBadge,
};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Grid, Label, Orientation, PolicyType, ScrolledWindow,
    Switch,
};
use std::cell::Cell;
use std::fs;
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone)]
struct AboutInfo {
    os_name: String,
    kernel: String,
    cpu: String,
    ram: String,
    disk: String,
}

#[derive(Debug, Clone)]
struct DeploymentItem {
    role: String,
    image: String,
    version: String,
    active: bool,
}

#[derive(Debug, Clone)]
struct BootcStatus {
    available: bool,
    deployments: Vec<DeploymentItem>,
    note: String,
}

#[derive(Debug, Clone)]
struct AutoUpdateState {
    available: bool,
    enabled: bool,
    status_text: String,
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

    let ram = {
        let gb = state::total_ram_gb();
        if gb > 0.0 {
            format!("{:.1} GB", gb)
        } else {
            "Unknown".to_string()
        }
    };

    let disk = Command::new("df")
        .args(["-h", "/"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let txt = String::from_utf8_lossy(&o.stdout);
            let line = txt.lines().nth(1)?;
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                Some(format!("{} used of {} ({} free)", cols[2], cols[1], cols[3]))
            } else {
                None
            }
        })
        .unwrap_or_else(|| "Unknown".to_string());

    AboutInfo {
        os_name,
        kernel,
        cpu,
        ram,
        disk,
    }
}

fn parse_bootc_json_entry(role: &str, obj: &serde_json::Value, active: bool) -> Option<DeploymentItem> {
    let img_obj = obj.get("image")?;
    let image = img_obj
        .get("image")
        .and_then(|i| i.get("image"))
        .and_then(|v| v.as_str())
        .or_else(|| img_obj.get("image").and_then(|v| v.as_str()))
        .unwrap_or("Unknown image")
        .to_string();

    let version = img_obj
        .get("version")
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("version").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    Some(DeploymentItem {
        role: role.to_string(),
        image,
        version,
        active,
    })
}

fn query_bootc_status() -> BootcStatus {
    // Prefer structured JSON when supported.
    if let Ok(out) = Command::new("bootc")
        .args(["status", "--json"])
        .output()
    {
        if out.status.success() {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                let mut deployments = Vec::new();
                if let Some(status) = val.get("status") {
                    if let Some(staged) = status.get("staged").filter(|v| !v.is_null()) {
                        if let Some(item) = parse_bootc_json_entry("Staged (next reboot)", staged, false) {
                            deployments.push(item);
                        }
                    }
                    if let Some(booted) = status.get("booted").filter(|v| !v.is_null()) {
                        if let Some(item) = parse_bootc_json_entry("Current (booted)", booted, true) {
                            deployments.push(item);
                        }
                    }
                    if let Some(rollback) = status.get("rollback").filter(|v| !v.is_null()) {
                        if let Some(item) = parse_bootc_json_entry("Previous (rollback)", rollback, false) {
                            deployments.push(item);
                        }
                    }
                }
                if !deployments.is_empty() {
                    return BootcStatus {
                        available: true,
                        deployments,
                        note: "Atomic bootc deployments are healthy. You can roll back at any time.".to_string(),
                    };
                }
            }
        }
    }

    // Fallback to plain text `bootc status`.
    match Command::new("bootc").arg("status").output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut deployments = Vec::new();
            let mut cur_role = String::new();
            let mut cur_active = false;
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with("● Booted") || trimmed.starts_with("Booted image:") {
                    cur_role = "Current (booted)".to_string();
                    cur_active = true;
                } else if trimmed.starts_with("Rollback") {
                    cur_role = "Previous (rollback)".to_string();
                    cur_active = false;
                } else if trimmed.starts_with("Staged") {
                    cur_role = "Staged (next reboot)".to_string();
                    cur_active = false;
                }
                if let Some(rest) = trimmed
                    .strip_prefix("Image:")
                    .or_else(|| trimmed.strip_prefix("Booted image:"))
                {
                    let img = rest.trim().to_string();
                    if !img.is_empty() {
                        deployments.push(DeploymentItem {
                            role: if cur_role.is_empty() {
                                "Deployment".to_string()
                            } else {
                                cur_role.clone()
                            },
                            image: img,
                            version: String::new(),
                            active: cur_active,
                        });
                    }
                }
            }
            if deployments.is_empty() {
                BootcStatus {
                    available: true,
                    deployments,
                    note: "bootc is installed, but no image deployment metadata was returned (may require root)."
                        .to_string(),
                }
            } else {
                BootcStatus {
                    available: true,
                    deployments,
                    note: "Parsed from bootc status.".to_string(),
                }
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            BootcStatus {
                available: false,
                deployments: Vec::new(),
                note: if err.is_empty() {
                    "This system does not appear to be booted via bootc (normal in a dev host or container)."
                        .to_string()
                } else {
                    format!("bootc status unavailable: {}", err)
                },
            }
        }
        Err(_) => BootcStatus {
            available: false,
            deployments: Vec::new(),
            note: "bootc CLI not found (normal outside an atomic Gulf OS install).".to_string(),
        },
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
    let tile = GtkBox::new(Orientation::Vertical, 2);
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
    tile
}

pub fn build_page(parent: &ApplicationWindow, guide: &QuickGuide) -> ScrolledWindow {
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);

    body.append(&make_page_header(
        "System & Time Machine",
        "Inspect hardware details, manage atomic Gulf OS upgrades/rollbacks, and control updates.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    // ── About Gulf OS Card ───────────────────────────────────────────────────
    let about_card = make_section_card("About Gulf OS", Some("Live system & hardware snapshot."));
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

    state::spawn_bg(read_about_info, move |info| {
        while let Some(child) = about_grid.first_child() {
            about_grid.remove(&child);
        }
        about_grid.attach(&make_about_tile("OS VERSION", &info.os_name), 0, 0, 1, 1);
        about_grid.attach(&make_about_tile("KERNEL", &info.kernel), 1, 0, 1, 1);
        about_grid.attach(&make_about_tile("PROCESSOR", &info.cpu), 0, 1, 2, 1);
        about_grid.attach(&make_about_tile("MEMORY", &info.ram), 0, 2, 1, 1);
        about_grid.attach(&make_about_tile("DISK (/)", &info.disk), 1, 2, 1, 1);
    });

    // ── Time Machine (`bootc status`) Card ───────────────────────────────────
    let tm_card = make_section_card(
        "Time Machine (Atomic OS)",
        Some("Gulf OS keeps your previous OS snapshot ready so upgrades stay safe and reversible."),
    );

    let deploy_list = GtkBox::new(Orientation::Vertical, 8);
    let tm_loading = Label::new(Some("Inspecting bootc deployments…"));
    tm_loading.add_css_class("muted-label");
    tm_loading.set_halign(Align::Start);
    deploy_list.append(&tm_loading);
    tm_card.append(&deploy_list);

    let tm_note = Label::new(None);
    tm_note.add_css_class("setting-subtitle");
    tm_note.set_halign(Align::Start);
    tm_note.set_xalign(0.0);
    tm_note.set_wrap(true);
    tm_note.set_visible(false);
    tm_card.append(&tm_note);

    {
        let list_c = deploy_list.clone();
        let note_c = tm_note.clone();
        state::spawn_bg(query_bootc_status, move |status| {
            while let Some(child) = list_c.first_child() {
                list_c.remove(&child);
            }
            if status.deployments.is_empty() {
                let msg = Label::new(Some(&status.note));
                msg.add_css_class("muted-label");
                msg.set_halign(Align::Start);
                msg.set_xalign(0.0);
                msg.set_wrap(true);
                list_c.append(&msg);
            } else {
                for dep in status.deployments {
                    let row = GtkBox::new(Orientation::Vertical, 3);
                    row.add_css_class(if dep.active {
                        "deploy-card-active"
                    } else {
                        "deploy-card"
                    });

                    let top = GtkBox::new(Orientation::Horizontal, 8);
                    let role = Label::new(Some(&dep.role));
                    role.add_css_class("setting-title");
                    role.set_halign(Align::Start);
                    top.append(&role);

                    if dep.active {
                        let badge = Label::new(Some("Active"));
                        badge.add_css_class("status-badge");
                        badge.add_css_class("badge-live");
                        top.append(&badge);
                    }
                    if !dep.version.is_empty() {
                        let ver = Label::new(Some(&format!("v{}", dep.version)));
                        ver.add_css_class("muted-label");
                        top.append(&ver);
                    }

                    let img = Label::new(Some(&dep.image));
                    img.add_css_class("mono-label");
                    img.set_halign(Align::Start);
                    img.set_xalign(0.0);
                    img.set_wrap(true);

                    row.append(&top);
                    row.append(&img);
                    list_c.append(&row);
                }
                note_c.set_text(&status.note);
                note_c.set_visible(true);
            }
        });
    }

    tm_card.append(&make_divider());

    // Action buttons grid
    let act_grid = Grid::new();
    act_grid.set_column_spacing(10);
    act_grid.set_row_spacing(10);
    act_grid.set_column_homogeneous(true);

    let upgrade_btn = HelpActionButton::with_subtitle(
        guide,
        "Upgrade Gulf OS",
        "Download & stage the newest atomic OS image",
        "Opens a terminal running `sudo bootc upgrade`. Your current system stays safe until you reboot.",
        Some(StatusBadge::Reboot),
        "action-btn",
    );
    let toast_up = toast.clone();
    upgrade_btn.button().connect_clicked(move |_| {
        let res = state::spawn_detached(
            "foot",
            &[
                "-e",
                "sh",
                "-c",
                "sudo bootc upgrade && echo '\\nDone. Press Enter...' && read",
            ],
        );
        if let Err(err) = res {
            show_toast(&toast_up, &err, true);
        }
    });

    let rollback_btn = HelpActionButton::with_subtitle(
        guide,
        "Rollback to Previous",
        "Stage the previous known-good OS snapshot",
        "Opens a terminal running `sudo bootc rollback`. Reboot afterwards to boot cleanly into the previous deployment.",
        Some(StatusBadge::Reboot),
        "action-btn",
    );
    let toast_rb = toast.clone();
    rollback_btn.button().connect_clicked(move |_| {
        let res = state::spawn_detached(
            "foot",
            &[
                "-e",
                "sh",
                "-c",
                "sudo bootc rollback && echo '\\nRollback staged. Reboot to apply. Press Enter...' && read",
            ],
        );
        if let Err(err) = res {
            show_toast(&toast_rb, &err, true);
        }
    });

    let clean_btn = HelpActionButton::with_subtitle(
        guide,
        "Clean System Cache",
        "Trim systemd journal logs older than 7 days",
        "Opens a terminal running `sudo journalctl --vacuum-time=7d` to reclaim disk space safely without removing apps.",
        Some(StatusBadge::Safe),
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

    act_grid.attach(upgrade_btn.button(), 0, 0, 1, 1);
    act_grid.attach(rollback_btn.button(), 1, 0, 1, 1);
    act_grid.attach(clean_btn.button(), 0, 1, 1, 1);
    act_grid.attach(bios_btn.button(), 1, 1, 1, 1);
    tm_card.append(&act_grid);

    body.append(&tm_card);

    // ── Auto-Updates Toggle Card ─────────────────────────────────────────────
    let auto_card = make_section_card(
        "Automatic Updates",
        Some("Manage the background systemd timer (`bootc-fetch-apply-updates.timer`)."),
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
            "Automatically fetch and stage Gulf OS updates in the background.",
            "Toggles `bootc-fetch-apply-updates.timer` via systemctl. Updates apply only on your next reboot.",
            Some(StatusBadge::Safe),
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
