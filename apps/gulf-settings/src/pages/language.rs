use crate::niri_kdl;
use crate::state;
use crate::widgets::{
    make_divider, make_page_header, make_page_scroll, make_section_card, pass_scroll_to_parent,
    set_css_flag, ToastController, QuickGuide, SettingRow,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Orientation, ScrolledWindow, StringList, Switch,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone)]
struct DefaultAppOption {
    desktop_id: String,
    name: String,
}

#[derive(Debug, Clone)]
struct DefaultAppsState {
    browsers: Vec<DefaultAppOption>,
    current_browser: Option<String>,
    media_players: Vec<DefaultAppOption>,
    current_media: Option<String>,
}

fn scan_desktop_apps_for(is_browser_match: bool) -> Vec<DefaultAppOption> {
    let mut dirs = vec!["/usr/share/applications".to_string()];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(format!("{}/.local/share/applications", home));
    }

    let mut seen = std::collections::HashSet::new();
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
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let desktop_id = file_name.to_string();
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };

            let mut in_entry = false;
            let mut name = String::new();
            let mut mime = String::new();
            let mut categories = String::new();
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
                } else if let Some(v) = t.strip_prefix("MimeType=") {
                    mime = v.trim().to_string();
                } else if let Some(v) = t.strip_prefix("Categories=") {
                    categories = v.trim().to_string();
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

            let matches = if is_browser_match {
                mime.contains("x-scheme-handler/http") || categories.contains("WebBrowser")
            } else {
                mime.contains("video/") || categories.contains("AudioVideo")
            };

            if matches && seen.insert(desktop_id.clone()) {
                apps.push(DefaultAppOption { desktop_id, name });
            }
        }
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn query_cmd_line(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

fn load_default_apps_state() -> DefaultAppsState {
    DefaultAppsState {
        browsers: scan_desktop_apps_for(true),
        current_browser: query_cmd_line("xdg-settings", &["get", "default-web-browser"]),
        media_players: scan_desktop_apps_for(false),
        current_media: query_cmd_line("xdg-mime", &["query", "default", "video/mp4"]),
    }
}

fn make_pill_row<F>(options: &[(&'static str, &'static str)], active_id: &str, on_pick: F) -> GtkBox
where
    F: Fn(&str) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_valign(Align::Center);

    let buttons: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let cb = Rc::new(on_pick);

    for &(id, label) in options {
        let btn = Button::with_label(label);
        btn.add_css_class("pill-btn");
        set_css_flag(&btn, "selected", id == active_id);

        let btns_c = buttons.clone();
        let cb_c = cb.clone();
        btn.connect_clicked(move |_| {
            for &(bid, ref b) in btns_c.borrow().iter() {
                set_css_flag(b, "selected", bid == id);
            }
            cb_c(id);
        });

        row.append(&btn);
        buttons.borrow_mut().push((id, btn));
    }

    row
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
        "Language & Apps",
        "Configure keyboard languages, clock format, and default applications.",
    ));

    let prefs = state::load_niri_prefs();
    let appearance = state::load_appearance_config();

    // ── Keyboard & Language Card ─────────────────────────────────────────────
    let kb_card = make_section_card(
        "Keyboard & Language",
        Some("Applied live to your active session while keeping touchpad gestures intact."),
    );

    let kb_layout_init = if prefs.keyboard_layout.trim() == "us" {
        "us"
    } else {
        "us,ara"
    };
    let t_layout = toast.clone();
    let layout_pills = make_pill_row(
        &[("us,ara", "English + Arabic"), ("us", "English Only")],
        kb_layout_init,
        move |val| {
            let mut merged = state::load_niri_prefs();
            merged.keyboard_layout = val.to_string();
            if let Err(err) = niri_kdl::save_and_write_niri_prefs(&merged) {
                t_layout.show_error(&err);
            }
        },
    );
    kb_card.append(
        SettingRow::stacked(
            guide,
            "Keyboard Layouts",
            "Switch quickly between English and Arabic typing.",
            "Adds or removes the Arabic keyboard layout immediately.",
            &layout_pills,
        )
        .widget(),
    );
    kb_card.append(&make_divider());

    let kb_toggle_init = if prefs.keyboard_toggle.trim() == "grp:win_space_toggle" {
        "grp:win_space_toggle"
    } else {
        "grp:alt_shift_toggle"
    };
    let t_toggle = toast.clone();
    let toggle_pills = make_pill_row(
        &[
            ("grp:alt_shift_toggle", "Alt + Shift"),
            ("grp:win_space_toggle", "Super + Space"),
        ],
        kb_toggle_init,
        move |val| {
            let mut merged = state::load_niri_prefs();
            merged.keyboard_toggle = val.to_string();
            if let Err(err) = niri_kdl::save_and_write_niri_prefs(&merged) {
                t_toggle.show_error(&err);
            }
        },
    );
    kb_card.append(
        SettingRow::new(
            guide,
            "Layout Switch Shortcut",
            "Key combination used to switch typing language.",
            "",
            None,
            &toggle_pills,
        )
        .widget(),
    );
    body.append(&kb_card);

    // ── Time Format Card ─────────────────────────────────────────────────────
    let time_card = make_section_card(
        "Time Format",
        Some("Updates the desktop clock widget and status bar immediately."),
    );

    let clock_24h_sw = Switch::new();
    clock_24h_sw.set_active(appearance.clock_24h);
    let t_clock = toast.clone();
    clock_24h_sw.connect_state_set(move |_, active| {
        let mut cfg = state::load_appearance_config();
        cfg.clock_24h = active;
        if let Err(err) = state::save_appearance_config(&cfg) {
            t_clock.show_error(&err);
        }
        glib::Propagation::Proceed
    });

    time_card.append(
        SettingRow::new(
            guide,
            "24-Hour Clock",
            "Show times like 14:30 instead of 2:30 PM across the desktop.",
            "",
            None,
            &clock_24h_sw,
        )
        .widget(),
    );
    body.append(&time_card);

    // ── Default Applications Card ────────────────────────────────────────────
    let apps_card = make_section_card(
        "Default Applications",
        Some("Choose which apps open links and video files."),
    );

    let browser_list = StringList::new(&["Loading…"]);
    let browser_dd = DropDown::new(Some(browser_list), gtk4::Expression::NONE);
    browser_dd.set_sensitive(false);
    browser_dd.set_size_request(210, -1);
    pass_scroll_to_parent(&browser_dd);

    let media_list = StringList::new(&["Loading…"]);
    let media_dd = DropDown::new(Some(media_list), gtk4::Expression::NONE);
    media_dd.set_sensitive(false);
    media_dd.set_size_request(210, -1);
    pass_scroll_to_parent(&media_dd);

    apps_card.append(
        SettingRow::new(
            guide,
            "Web Browser",
            "App opened when you click web links.",
            "",
            None,
            &browser_dd,
        )
        .widget(),
    );
    apps_card.append(&make_divider());
    apps_card.append(
        SettingRow::new(
            guide,
            "Media Player",
            "App opened for video files.",
            "",
            None,
            &media_dd,
        )
        .widget(),
    );
    body.append(&apps_card);

    let browser_guard = Rc::new(Cell::new(true));
    let media_guard = Rc::new(Cell::new(true));
    let browser_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let media_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let b_dd = browser_dd.clone();
        let m_dd = media_dd.clone();
        let b_guard = browser_guard.clone();
        let m_guard = media_guard.clone();
        let b_ids = browser_ids.clone();
        let m_ids = media_ids.clone();

        state::spawn_bg(load_default_apps_state, move |st| {
            // Browsers
            if !st.browsers.is_empty() {
                let names: Vec<&str> = st.browsers.iter().map(|a| a.name.as_str()).collect();
                let model = StringList::new(&names);
                b_dd.set_model(Some(&model));
                let sel = st
                    .current_browser
                    .as_deref()
                    .and_then(|cur| st.browsers.iter().position(|a| a.desktop_id == cur))
                    .unwrap_or(0);
                b_dd.set_selected(sel as u32);
                *b_ids.borrow_mut() = st.browsers.into_iter().map(|a| a.desktop_id).collect();
                b_dd.set_sensitive(true);
            } else {
                b_dd.set_model(Some(&StringList::new(&["No browsers found"])));
            }
            b_guard.set(false);

            // Media players
            if !st.media_players.is_empty() {
                let names: Vec<&str> = st.media_players.iter().map(|a| a.name.as_str()).collect();
                let model = StringList::new(&names);
                m_dd.set_model(Some(&model));
                let sel = st
                    .current_media
                    .as_deref()
                    .and_then(|cur| st.media_players.iter().position(|a| a.desktop_id == cur))
                    .unwrap_or(0);
                m_dd.set_selected(sel as u32);
                *m_ids.borrow_mut() = st
                    .media_players
                    .into_iter()
                    .map(|a| a.desktop_id)
                    .collect();
                m_dd.set_sensitive(true);
            } else {
                m_dd.set_model(Some(&StringList::new(&["No media players found"])));
            }
            m_guard.set(false);
        });
    }

    {
        let g_c = browser_guard.clone();
        let ids_c = browser_ids.clone();
        let t_c = toast.clone();
        browser_dd.connect_selected_notify(move |dd| {
            if g_c.get() {
                return;
            }
            let idx = dd.selected() as usize;
            let Some(desktop_id) = ids_c.borrow().get(idx).cloned() else {
                return;
            };
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("xdg-settings")
                        .args(["set", "default-web-browser", &desktop_id])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not update default browser.");
                    }
                },
            );
        });
    }

    {
        let g_c = media_guard.clone();
        let ids_c = media_ids.clone();
        let t_c = toast.clone();
        media_dd.connect_selected_notify(move |dd| {
            if g_c.get() {
                return;
            }
            let idx = dd.selected() as usize;
            let Some(desktop_id) = ids_c.borrow().get(idx).cloned() else {
                return;
            };
            let t_done = t_c.clone();
            state::spawn_bg(
                move || {
                    Command::new("xdg-mime")
                        .args(["default", &desktop_id, "video/mp4"])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                },
                move |ok| {
                    if !ok {
                        t_done.show_error("Could not update default media player.");
                    }
                },
            );
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
