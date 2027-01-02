use crate::state;
use crate::widgets::{
    make_divider, make_page_header, make_page_scroll, make_section_card, ToastController,
    HelpActionButton, QuickGuide, StatusBadge,
};
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Grid, Label, Orientation, ScrolledWindow};
use std::process::Command;

#[derive(Debug, Clone)]
struct DeploymentItem {
    role: String,
    image: String,
    version: String,
    active: bool,
}

#[derive(Debug, Clone)]
struct BootcStatus {
    deployments: Vec<DeploymentItem>,
    note: String,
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
                        deployments,
                        note: "System snapshots are healthy. You can roll back at any time.".to_string(),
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
                    deployments,
                    note: "Snapshot details require administrator access to inspect.".to_string(),
                }
            } else {
                BootcStatus {
                    deployments,
                    note: "System snapshots loaded.".to_string(),
                }
            }
        }
        Ok(_) => BootcStatus {
            deployments: Vec::new(),
            note: "System snapshots are unavailable on this environment.".to_string(),
        },
        Err(_) => BootcStatus {
            deployments: Vec::new(),
            note: "System snapshots are only available on installed Gulf OS systems.".to_string(),
        },
    }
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
        "Time Machine",
        "Review system snapshots, upgrade safely, and roll back when needed.",
    ));

    // ── Time Machine Card ────────────────────────────────────────────────────
    let tm_card = make_section_card(
        "System Snapshots",
        Some("Gulf OS keeps your previous version ready so every update stays reversible."),
    );

    let deploy_list = GtkBox::new(Orientation::Vertical, 8);
    let tm_loading = Label::new(Some("Checking system snapshots…"));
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
                        badge.add_css_class("active-tag");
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

    let act_grid = Grid::new();
    act_grid.set_column_spacing(10);
    act_grid.set_row_spacing(10);
    act_grid.set_column_homogeneous(true);

    let upgrade_btn = HelpActionButton::with_subtitle(
        guide,
        "Upgrade Gulf OS",
        "Download & prepare the newest version",
        "Your current system stays untouched until you restart.",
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
            toast_up.show_error(&err);
        }
    });

    let rollback_btn = HelpActionButton::with_subtitle(
        guide,
        "Rollback to Previous",
        "Restore the previous working snapshot",
        "Restart after rollback finishes to return to your previous version.",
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
            toast_rb.show_error(&err);
        }
    });

    act_grid.attach(upgrade_btn.button(), 0, 0, 1, 1);
    act_grid.attach(rollback_btn.button(), 1, 0, 1, 1);
    tm_card.append(&act_grid);
    body.append(&tm_card);

    scroll.set_child(Some(&body));
    scroll
}
