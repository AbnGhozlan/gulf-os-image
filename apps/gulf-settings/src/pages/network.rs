use crate::state;
use crate::widgets::{
    make_divider, make_page_header, make_section_card, show_toast, HelpActionButton, QuickGuide,
    SettingRow, StatusBadge,
};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, DrawingArea, Entry, Label, Orientation,
    PolicyType, ScrolledWindow, Switch, Window,
};
use qrcode::{Color, QrCode};
use std::cell::Cell;
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone)]
struct ActiveNetworkInfo {
    connection_name: String,
    kind: String, // "wifi" | "ethernet" | "other" | "none"
    device: String,
    wifi_radio_on: Option<bool>,
    nmcli_available: bool,
}

#[derive(Debug, Clone)]
struct WifiNetwork {
    in_use: bool,
    ssid: String,
    signal: u8,
    security: String,
}

#[derive(Debug, Clone)]
struct BluetoothInfo {
    available: bool,
    powered: bool,
    note: String,
}

#[derive(Debug, Clone)]
struct WifiQrData {
    ssid: String,
    security: String,
    psk: String,
}

/// Splits an `nmcli -t` line honoring `\`-escaped colons (`\:`).
fn split_nmcli_terse(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(cur);
            cur = String::new();
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur);
    fields
}

fn query_active_network() -> ActiveNetworkInfo {
    let radio_out = Command::new("nmcli").args(["radio", "wifi"]).output();
    let Ok(radio_out) = radio_out else {
        return ActiveNetworkInfo {
            connection_name: String::new(),
            kind: "none".to_string(),
            device: String::new(),
            wifi_radio_on: None,
            nmcli_available: false,
        };
    };

    let wifi_radio_on = if radio_out.status.success() {
        let s = String::from_utf8_lossy(&radio_out.stdout)
            .trim()
            .to_ascii_lowercase();
        Some(s == "enabled")
    } else {
        None
    };

    let mut info = ActiveNetworkInfo {
        connection_name: String::new(),
        kind: "none".to_string(),
        device: String::new(),
        wifi_radio_on,
        nmcli_available: true,
    };

    if let Ok(out) = Command::new("nmcli")
        .args(["-t", "-f", "NAME,TYPE,DEVICE", "connection", "show", "--active"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut fallback: Option<(String, String, String)> = None;
            for line in text.lines() {
                let parts = split_nmcli_terse(line);
                if parts.len() < 3 {
                    continue;
                }
                let name = parts[0].trim().to_string();
                let kind = parts[1].trim().to_ascii_lowercase();
                let dev = parts[2].trim().to_string();
                if dev == "lo" || kind == "loopback" {
                    continue;
                }
                if kind.contains("wireless") || kind.contains("wifi") {
                    info.connection_name = name;
                    info.kind = "wifi".to_string();
                    info.device = dev;
                    return info;
                }
                if fallback.is_none() && (kind.contains("ethernet") || !dev.is_empty()) {
                    let mapped = if kind.contains("ethernet") {
                        "ethernet".to_string()
                    } else {
                        "other".to_string()
                    };
                    fallback = Some((name, mapped, dev));
                }
            }
            if let Some((n, k, d)) = fallback {
                info.connection_name = n;
                info.kind = k;
                info.device = d;
            }
        }
    }

    info
}

fn query_wifi_qr() -> Result<WifiQrData, String> {
    let active = query_active_network();
    if !active.nmcli_available {
        return Err("NetworkManager (nmcli) is not available in this environment.".to_string());
    }
    if active.kind != "wifi" || active.connection_name.is_empty() {
        return Err(
            "No active Wi-Fi connection found. Connect to a Wi-Fi network first (virtual machines often use wired Ethernet)."
                .to_string(),
        );
    }

    let psk = Command::new("nmcli")
        .args([
            "-s",
            "-g",
            "802-11-wireless-security.psk",
            "connection",
            "show",
            &active.connection_name,
        ])
        .output()
        .map_err(|e| format!("Failed to read Wi-Fi credentials: {}", e))?;

    let psk_text = String::from_utf8_lossy(&psk.stdout).trim().to_string();

    let key_mgmt = Command::new("nmcli")
        .args([
            "-g",
            "802-11-wireless-security.key-mgmt",
            "connection",
            "show",
            &active.connection_name,
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_ascii_lowercase())
        .unwrap_or_default();

    let ssid = Command::new("nmcli")
        .args([
            "-g",
            "802-11-wireless.ssid",
            "connection",
            "show",
            &active.connection_name,
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| active.connection_name.clone());

    let security = if psk_text.is_empty() && (key_mgmt.is_empty() || key_mgmt == "none") {
        "nopass".to_string()
    } else if key_mgmt.contains("wep") {
        "WEP".to_string()
    } else {
        "WPA".to_string()
    };

    Ok(WifiQrData {
        ssid,
        security,
        psk: psk_text,
    })
}

fn scan_wifi_networks() -> Result<Vec<WifiNetwork>, String> {
    let out = Command::new("nmcli")
        .args([
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
            "--rescan",
            "yes",
        ])
        .output()
        .map_err(|e| format!("nmcli scan unavailable: {}", e))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "No Wi-Fi adapter available or radio is turned off.".to_string()
        } else {
            stderr
        });
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut list: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let parts = split_nmcli_terse(line);
        if parts.len() < 4 {
            continue;
        }
        let ssid = parts[1].trim().to_string();
        if ssid.is_empty() {
            continue;
        }
        let in_use = parts[0].trim() == "*";
        let signal = parts[2].trim().parse::<u8>().unwrap_or(0);
        let security = parts[3].trim().to_string();

        if let Some(existing) = list.iter_mut().find(|n| n.ssid == ssid) {
            existing.in_use |= in_use;
            if signal > existing.signal {
                existing.signal = signal;
            }
            continue;
        }
        list.push(WifiNetwork {
            in_use,
            ssid,
            signal,
            security,
        });
    }

    list.sort_by(|a, b| b.in_use.cmp(&a.in_use).then_with(|| b.signal.cmp(&a.signal)));
    Ok(list)
}

fn query_bluetooth_info() -> BluetoothInfo {
    let Ok(out) = Command::new("bluetoothctl").arg("show").output() else {
        return BluetoothInfo {
            available: false,
            powered: false,
            note: "bluetoothctl not installed (or running inside a VM without Bluetooth)."
                .to_string(),
        };
    };

    let stdout = String::from_utf8_lossy(&out.stdout);
    let lower = stdout.to_ascii_lowercase();
    if !out.status.success() || lower.contains("no default controller") || stdout.trim().is_empty()
    {
        return BluetoothInfo {
            available: false,
            powered: false,
            note: "No Bluetooth adapter detected (expected in VMs).".to_string(),
        };
    }

    let powered = stdout
        .lines()
        .any(|l| l.trim().eq_ignore_ascii_case("Powered: yes"));

    BluetoothInfo {
        available: true,
        powered,
        note: if powered {
            "Bluetooth radio is powered on and ready to pair.".to_string()
        } else {
            "Bluetooth radio is turned off to save power.".to_string()
        },
    }
}

fn escape_wifi_qr(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(':', "\\:")
}

fn signal_bars(sig: u8) -> &'static str {
    if sig >= 75 {
        "▂▄▆█"
    } else if sig >= 50 {
        "▂▄▆_"
    } else if sig >= 25 {
        "▂▄__"
    } else {
        "▂___"
    }
}

fn show_qr_popup(parent: &ApplicationWindow, data: &WifiQrData) {
    let payload = if data.security == "nopass" || data.psk.is_empty() {
        format!("WIFI:T:nopass;S:{};;", escape_wifi_qr(&data.ssid))
    } else {
        format!(
            "WIFI:T:{};S:{};P:{};;",
            data.security,
            escape_wifi_qr(&data.ssid),
            escape_wifi_qr(&data.psk)
        )
    };

    let code = match QrCode::new(payload.as_bytes()) {
        Ok(c) => c,
        Err(err) => {
            let win = Window::builder()
                .title("Wi-Fi QR Code")
                .transient_for(parent)
                .modal(true)
                .resizable(false)
                .default_width(340)
                .build();
            win.add_css_class("modal-window");
            let card = GtkBox::new(Orientation::Vertical, 10);
            card.add_css_class("modal-card");
            card.set_margin_top(16);
            card.set_margin_bottom(16);
            card.set_margin_start(16);
            card.set_margin_end(16);
            let msg = Label::new(Some(&format!("Could not generate QR code: {}", err)));
            msg.set_wrap(true);
            let close = Button::with_label("Close");
            close.add_css_class("action-btn");
            let w_c = win.clone();
            close.connect_clicked(move |_| w_c.close());
            card.append(&msg);
            card.append(&close);
            win.set_child(Some(&card));
            win.present();
            return;
        }
    };

    let qr_width = code.width();
    let colors = code.to_colors();

    let win = Window::builder()
        .title("Share Wi-Fi via QR")
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(320)
        .build();
    win.add_css_class("modal-window");

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("modal-card");
    card.set_margin_top(16);
    card.set_margin_bottom(16);
    card.set_margin_start(16);
    card.set_margin_end(16);
    card.set_halign(Align::Center);

    let title = Label::new(Some(&format!("Scan to join \"{}\"", data.ssid)));
    title.add_css_class("section-title");
    title.set_halign(Align::Center);

    let qr_frame = GtkBox::new(Orientation::Vertical, 0);
    qr_frame.add_css_class("qr-popup-card");
    qr_frame.set_halign(Align::Center);

    let area = DrawingArea::new();
    area.set_content_width(228);
    area.set_content_height(228);
    area.set_draw_func(move |_, cr, w, h| {
        let wf = w as f64;
        let hf = h as f64;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.rectangle(0.0, 0.0, wf, hf);
        let _ = cr.fill();

        let quiet = 3.0;
        let total = qr_width as f64 + quiet * 2.0;
        let cell = (wf.min(hf) / total).max(1.0);
        let ox = (wf - total * cell) / 2.0;
        let oy = (hf - total * cell) / 2.0;

        cr.set_source_rgb(0.043, 0.098, 0.188);
        for row in 0..qr_width {
            for col in 0..qr_width {
                if colors[row * qr_width + col] == Color::Dark {
                    cr.rectangle(
                        ox + (col as f64 + quiet) * cell,
                        oy + (row as f64 + quiet) * cell,
                        cell + 0.35,
                        cell + 0.35,
                    );
                }
            }
        }
        let _ = cr.fill();
    });
    qr_frame.append(&area);

    let pass_info = if data.psk.is_empty() {
        "Open network (no passphrase)".to_string()
    } else {
        format!("Security: {}  •  Passphrase embedded", data.security)
    };
    let sub = Label::new(Some(&pass_info));
    sub.add_css_class("setting-subtitle");
    sub.set_halign(Align::Center);

    let close_btn = Button::with_label("Done");
    close_btn.add_css_class("primary-btn");
    close_btn.set_halign(Align::Center);
    let win_c = win.clone();
    close_btn.connect_clicked(move |_| win_c.close());

    card.append(&title);
    card.append(&qr_frame);
    card.append(&sub);
    card.append(&close_btn);

    win.set_child(Some(&card));
    win.present();
}

fn show_connect_dialog<F>(
    parent: &ApplicationWindow,
    net: &WifiNetwork,
    toast: &Label,
    on_success: F,
) where
    F: Fn() + 'static,
{
    let win = Window::builder()
        .title(&format!("Connect to {}", net.ssid))
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(360)
        .build();
    win.add_css_class("modal-window");

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("modal-card");
    card.set_margin_top(16);
    card.set_margin_bottom(16);
    card.set_margin_start(16);
    card.set_margin_end(16);

    let title = Label::new(Some(&format!("Join \"{}\"", net.ssid)));
    title.add_css_class("section-title");
    title.set_halign(Align::Start);

    let is_open = net.security.trim().is_empty() || net.security.trim() == "--";
    let pw_entry = Entry::new();
    pw_entry.set_visibility(false);
    pw_entry.set_invisible_char(Some('•'));
    pw_entry.set_placeholder_text(Some("Wi-Fi password"));
    pw_entry.add_css_class("field-entry");

    let info_lbl = Label::new(Some(if is_open {
        "This network has no password protection."
    } else {
        "Enter the network password to connect via NetworkManager."
    }));
    info_lbl.add_css_class("setting-subtitle");
    info_lbl.set_halign(Align::Start);
    info_lbl.set_wrap(true);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);

    let cancel = Button::with_label("Cancel");
    cancel.add_css_class("action-btn");
    let win_cancel = win.clone();
    cancel.connect_clicked(move |_| win_cancel.close());

    let connect = Button::with_label("Connect");
    connect.add_css_class("primary-btn");

    let ssid_c = net.ssid.clone();
    let pw_c = pw_entry.clone();
    let win_ok = win.clone();
    let toast_c = toast.clone();
    let cb = Rc::new(on_success);
    connect.connect_clicked(move |btn| {
        let pass = pw_c.text().to_string();
        let ssid_work = ssid_c.clone();
        btn.set_sensitive(false);
        btn.set_label("Connecting…");
        let btn_done = btn.clone();
        let win_done = win_ok.clone();
        let toast_done = toast_c.clone();
        let cb_done = cb.clone();
        state::spawn_bg(
            move || {
                let mut cmd = Command::new("nmcli");
                cmd.args(["device", "wifi", "connect", &ssid_work]);
                if !is_open && !pass.is_empty() {
                    cmd.args(["password", &pass]);
                }
                match cmd.output() {
                    Ok(out) if out.status.success() => Ok(()),
                    Ok(out) => {
                        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                        Err(if msg.is_empty() {
                            "Connection failed. Check the password and try again.".to_string()
                        } else {
                            msg
                        })
                    }
                    Err(e) => Err(format!("nmcli error: {}", e)),
                }
            },
            move |res| match res {
                Ok(()) => {
                    win_done.close();
                    show_toast(&toast_done, "Connected successfully.", false);
                    cb_done();
                }
                Err(err) => {
                    btn_done.set_sensitive(true);
                    btn_done.set_label("Connect");
                    show_toast(&toast_done, &err, true);
                }
            },
        );
    });

    btn_row.append(&cancel);
    btn_row.append(&connect);

    card.append(&title);
    card.append(&info_lbl);
    if !is_open {
        card.append(&pw_entry);
    }
    card.append(&btn_row);

    win.set_child(Some(&card));
    win.present();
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
        "Network & Bluetooth",
        "Manage Wi-Fi connections, share your network with a QR code, and toggle Bluetooth.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    // ── Active Network Summary Card + Show Wi-Fi QR ──────────────────────────
    let summary_card = GtkBox::new(Orientation::Horizontal, 14);
    summary_card.add_css_class("net-summary-card");
    summary_card.set_valign(Align::Center);

    let sum_col = GtkBox::new(Orientation::Vertical, 3);
    sum_col.set_hexpand(true);

    let active_title = Label::new(Some("Checking active connection…"));
    active_title.add_css_class("section-title");
    active_title.set_halign(Align::Start);
    active_title.set_xalign(0.0);

    let active_sub = Label::new(Some("Querying NetworkManager (nmcli)"));
    active_sub.add_css_class("setting-subtitle");
    active_sub.set_halign(Align::Start);
    active_sub.set_xalign(0.0);
    active_sub.set_wrap(true);

    sum_col.append(&active_title);
    sum_col.append(&active_sub);

    let qr_btn = HelpActionButton::new(
        guide,
        "Show Wi-Fi QR",
        "Show Wi-Fi QR Code",
        "Reads your active Wi-Fi SSID & passphrase from NetworkManager and draws a scannable QR code.\nGracefully falls back on wired Ethernet or VMs.",
        Some(StatusBadge::Safe),
        "primary-btn",
    );

    summary_card.append(&sum_col);
    summary_card.append(qr_btn.button());
    body.append(&summary_card);

    // ── Wi-Fi Radio & Nearby Networks Card ───────────────────────────────────
    let wifi_card = make_section_card(
        "Wi-Fi",
        Some("Toggle the wireless radio or scan for nearby access points."),
    );

    let wifi_guard = Rc::new(Cell::new(false));
    let wifi_sw = Switch::new();
    wifi_card.append(
        SettingRow::new(
            guide,
            "Wi-Fi Radio",
            "Turn wireless networking on or off via NetworkManager.",
            "Runs `nmcli radio wifi on/off` immediately with no reboot.\nUnavailable if your system has no Wi-Fi adapter.",
            Some(StatusBadge::Live),
            &wifi_sw,
        )
        .widget(),
    );
    wifi_card.append(&make_divider());

    let scan_hdr = GtkBox::new(Orientation::Horizontal, 10);
    scan_hdr.set_valign(Align::Center);
    let scan_lbl = Label::new(Some("Nearby Networks"));
    scan_lbl.add_css_class("field-label");
    scan_lbl.set_hexpand(true);
    scan_lbl.set_halign(Align::Start);

    let scan_btn = HelpActionButton::new(
        guide,
        "Scan",
        "Scan Wi-Fi Networks",
        "Searches for nearby Wi-Fi access points in the background without freezing the window.\nClick Connect next to any network to join.",
        Some(StatusBadge::Live),
        "action-btn",
    );
    scan_hdr.append(&scan_lbl);
    scan_hdr.append(scan_btn.button());
    wifi_card.append(&scan_hdr);

    let net_list_box = GtkBox::new(Orientation::Vertical, 6);
    let initial_hint = Label::new(Some("Click Scan to search for nearby Wi-Fi networks."));
    initial_hint.add_css_class("muted-label");
    initial_hint.set_halign(Align::Start);
    net_list_box.append(&initial_hint);
    wifi_card.append(&net_list_box);
    body.append(&wifi_card);

    // ── Bluetooth Card ───────────────────────────────────────────────────────
    let bt_card = make_section_card(
        "Bluetooth",
        Some("Control Bluetooth radio power via bluetoothctl (falls back gracefully in VMs)."),
    );

    let bt_guard = Rc::new(Cell::new(false));
    let bt_sw = Switch::new();
    let bt_status_lbl = Label::new(Some("Checking Bluetooth adapter…"));
    bt_status_lbl.add_css_class("setting-subtitle");
    bt_status_lbl.set_halign(Align::Start);
    bt_status_lbl.set_xalign(0.0);
    bt_status_lbl.set_wrap(true);

    bt_card.append(
        SettingRow::new(
            guide,
            "Bluetooth Power",
            "Enable or disable the Bluetooth controller.",
            "Runs `bluetoothctl power on/off` immediately.\nAutomatically disabled when no Bluetooth hardware is detected.",
            Some(StatusBadge::Live),
            &bt_sw,
        )
        .widget(),
    );
    bt_card.append(&bt_status_lbl);
    body.append(&bt_card);

    // ── Async Refresh Helpers ────────────────────────────────────────────────
    let refresh_summary = {
        let t_lbl = active_title.clone();
        let s_lbl = active_sub.clone();
        let w_sw = wifi_sw.clone();
        let w_guard = wifi_guard.clone();
        Rc::new(move || {
            let t_c = t_lbl.clone();
            let s_c = s_lbl.clone();
            let sw_c = w_sw.clone();
            let g_c = w_guard.clone();
            state::spawn_bg(query_active_network, move |info| {
                if !info.nmcli_available {
                    t_c.set_text("NetworkManager unavailable");
                    s_c.set_text("nmcli was not found in this environment.");
                    sw_c.set_sensitive(false);
                    return;
                }
                match info.kind.as_str() {
                    "wifi" => {
                        t_c.set_text(&format!("Wi-Fi: {}", info.connection_name));
                        s_c.set_text(&format!(
                            "Connected on device {} — tap Show Wi-Fi QR to share.",
                            info.device
                        ));
                    }
                    "ethernet" => {
                        t_c.set_text(&format!("Wired: {}", info.connection_name));
                        s_c.set_text(&format!(
                            "Connected over Ethernet ({}). QR sharing requires Wi-Fi.",
                            info.device
                        ));
                    }
                    "other" => {
                        t_c.set_text(&format!("Active: {}", info.connection_name));
                        s_c.set_text(&format!("Device {}", info.device));
                    }
                    _ => {
                        t_c.set_text("Not Connected");
                        s_c.set_text("No active NetworkManager connection detected.");
                    }
                }
                if let Some(on) = info.wifi_radio_on {
                    sw_c.set_sensitive(true);
                    g_c.set(true);
                    sw_c.set_active(on);
                    sw_c.set_state(on);
                    g_c.set(false);
                } else {
                    sw_c.set_sensitive(false);
                }
            });
        })
    };

    refresh_summary();

    // Load Bluetooth status asynchronously
    {
        let sw_c = bt_sw.clone();
        let g_c = bt_guard.clone();
        let lbl_c = bt_status_lbl.clone();
        state::spawn_bg(query_bluetooth_info, move |info| {
            lbl_c.set_text(&info.note);
            sw_c.set_sensitive(info.available);
            if info.available {
                g_c.set(true);
                sw_c.set_active(info.powered);
                sw_c.set_state(info.powered);
                g_c.set(false);
            }
        });
    }

    // Show Wi-Fi QR click handler
    {
        let parent_c = parent.clone();
        let toast_c = toast.clone();
        qr_btn.button().connect_clicked(move |btn| {
            btn.set_sensitive(false);
            btn.set_label("Loading QR…");
            let btn_done = btn.clone();
            let p_done = parent_c.clone();
            let t_done = toast_c.clone();
            state::spawn_bg(query_wifi_qr, move |res| {
                btn_done.set_sensitive(true);
                btn_done.set_label("Show Wi-Fi QR");
                match res {
                    Ok(data) => show_qr_popup(&p_done, &data),
                    Err(err) => show_toast(&t_done, &err, true),
                }
            });
        });
    }

    // Wi-Fi radio toggle
    {
        let g_c = wifi_guard.clone();
        let toast_c = toast.clone();
        let refresh_c = refresh_summary.clone();
        wifi_sw.connect_state_set(move |sw, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let arg = if active { "on" } else { "off" };
            let sw_done = sw.clone();
            let g_done = g_c.clone();
            let t_done = toast_c.clone();
            let r_done = refresh_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("nmcli")
                        .args(["radio", "wifi", arg])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if ok {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                        show_toast(
                            &t_done,
                            if active {
                                "Wi-Fi turned on."
                            } else {
                                "Wi-Fi turned off."
                            },
                            false,
                        );
                        r_done();
                    } else {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        show_toast(&t_done, "Could not toggle Wi-Fi radio.", true);
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    // Scan button
    {
        let list_c = net_list_box.clone();
        let parent_c = parent.clone();
        let toast_c = toast.clone();
        let guide_c = guide.clone();
        let refresh_c = refresh_summary.clone();
        scan_btn.button().connect_clicked(move |btn| {
            btn.set_sensitive(false);
            btn.set_label("Scanning…");
            while let Some(child) = list_c.first_child() {
                list_c.remove(&child);
            }
            let scanning = Label::new(Some("Scanning nearby wireless channels…"));
            scanning.add_css_class("muted-label");
            scanning.set_halign(Align::Start);
            list_c.append(&scanning);

            let btn_done = btn.clone();
            let list_done = list_c.clone();
            let p_done = parent_c.clone();
            let t_done = toast_c.clone();
            let g_done = guide_c.clone();
            let r_done = refresh_c.clone();

            state::spawn_bg(scan_wifi_networks, move |res| {
                btn_done.set_sensitive(true);
                btn_done.set_label("Scan");
                while let Some(child) = list_done.first_child() {
                    list_done.remove(&child);
                }

                match res {
                    Ok(nets) if nets.is_empty() => {
                        let empty = Label::new(Some(
                            "No Wi-Fi networks found nearby (or no wireless adapter is attached).",
                        ));
                        empty.add_css_class("muted-label");
                        empty.set_halign(Align::Start);
                        empty.set_wrap(true);
                        list_done.append(&empty);
                    }
                    Ok(nets) => {
                        for net in nets.into_iter().take(18) {
                            let row = GtkBox::new(Orientation::Horizontal, 10);
                            row.add_css_class("net-row");
                            row.set_valign(Align::Center);

                            let bars = Label::new(Some(signal_bars(net.signal)));
                            bars.add_css_class("signal-bars");
                            bars.set_width_chars(5);

                            let col = GtkBox::new(Orientation::Vertical, 1);
                            col.set_hexpand(true);
                            let name_lbl = Label::new(Some(&net.ssid));
                            name_lbl.add_css_class("setting-title");
                            name_lbl.set_halign(Align::Start);
                            name_lbl.set_xalign(0.0);

                            let sec = if net.security.is_empty() || net.security == "--" {
                                "Open"
                            } else {
                                net.security.as_str()
                            };
                            let status_txt = if net.in_use {
                                format!("Connected  •  {}%  •  {}", net.signal, sec)
                            } else {
                                format!("{}%  •  {}", net.signal, sec)
                            };
                            let sub_lbl = Label::new(Some(&status_txt));
                            sub_lbl.add_css_class("setting-subtitle");
                            sub_lbl.set_halign(Align::Start);
                            sub_lbl.set_xalign(0.0);

                            col.append(&name_lbl);
                            col.append(&sub_lbl);

                            row.append(&bars);
                            row.append(&col);

                            if net.in_use {
                                let conn_lbl = Label::new(Some("Active"));
                                conn_lbl.add_css_class("status-badge");
                                conn_lbl.add_css_class("badge-live");
                                row.append(&conn_lbl);
                            } else {
                                let c_btn = HelpActionButton::new(
                                    &g_done,
                                    "Connect",
                                    &format!("Connect to {}", net.ssid),
                                    "Opens a quick password prompt and joins this Wi-Fi network via NetworkManager.\nApplies live.",
                                    Some(StatusBadge::Live),
                                    "action-btn",
                                );
                                let net_clone = net.clone();
                                let p_click = p_done.clone();
                                let t_click = t_done.clone();
                                let r_click = r_done.clone();
                                c_btn.button().connect_clicked(move |_| {
                                    let r_inner = r_click.clone();
                                    show_connect_dialog(&p_click, &net_clone, &t_click, move || {
                                        r_inner();
                                    });
                                });
                                row.append(c_btn.button());
                            }

                            list_done.append(&row);
                        }
                    }
                    Err(err) => {
                        let e_lbl = Label::new(Some(&err));
                        e_lbl.add_css_class("muted-label");
                        e_lbl.set_halign(Align::Start);
                        e_lbl.set_wrap(true);
                        list_done.append(&e_lbl);
                    }
                }
            });
        });
    }

    // Bluetooth toggle
    {
        let g_c = bt_guard.clone();
        let lbl_c = bt_status_lbl.clone();
        let toast_c = toast.clone();
        bt_sw.connect_state_set(move |sw, active| {
            if g_c.get() {
                return glib::Propagation::Proceed;
            }
            let arg = if active { "on" } else { "off" };
            let sw_done = sw.clone();
            let g_done = g_c.clone();
            let l_done = lbl_c.clone();
            let t_done = toast_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("bluetoothctl")
                        .args(["power", arg])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if ok {
                        g_done.set(true);
                        sw_done.set_state(active);
                        g_done.set(false);
                        l_done.set_text(if active {
                            "Bluetooth radio is powered on and ready to pair."
                        } else {
                            "Bluetooth radio is turned off to save power."
                        });
                        show_toast(
                            &t_done,
                            if active {
                                "Bluetooth enabled."
                            } else {
                                "Bluetooth disabled."
                            },
                            false,
                        );
                    } else {
                        g_done.set(true);
                        sw_done.set_active(!active);
                        sw_done.set_state(!active);
                        g_done.set(false);
                        show_toast(&t_done, "Could not toggle Bluetooth adapter.", true);
                    }
                },
            );
            glib::Propagation::Stop
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
