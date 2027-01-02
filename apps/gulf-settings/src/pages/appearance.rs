use crate::niri_kdl;
use crate::state;
use crate::style;
use crate::widgets::{
    make_advanced_expander, make_divider, make_page_header, make_page_scroll, make_section_card,
    pass_scroll_to_parent, set_css_flag, ToastController, QuickGuide, SettingRow,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Align, ApplicationWindow, Box as GtkBox, Button, ContentFit, FileDialog,
    FileFilter, FlowBox, Label, Orientation, Overflow, Picture, Scale, ScrolledWindow,
    SelectionMode, Switch,
};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

fn is_image_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
            .unwrap_or(false)
}

fn scan_wallpapers_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_image_file(p))
        .collect();
    all.sort();

    let mut filtered = Vec::new();
    for p in &all {
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if stem.ends_with("-blur") {
            let base_exists = all.iter().any(|other| {
                if other == p {
                    return false;
                }
                let other_stem = other
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                other_stem == stem.trim_end_matches("-blur")
            });
            if base_exists {
                continue;
            }
        }
        filtered.push(p.clone());
    }
    filtered
}

fn list_wallpapers() -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    let default_wp = PathBuf::from("/usr/share/backgrounds/gulf-os/wallpaper.png");
    if default_wp.is_file() {
        result.push(("Gulf Default".to_string(), default_wp));
    }

    for p in scan_wallpapers_in(Path::new("/usr/share/gulf-os/wallpapers")) {
        let name = prettify_wallpaper_name(&p);
        if !result.iter().any(|(_, existing)| existing == &p) {
            result.push((name, p));
        }
    }

    for p in scan_wallpapers_in(Path::new("/usr/share/backgrounds/gulf-os")) {
        if !result.iter().any(|(_, existing)| existing == &p) {
            result.push((prettify_wallpaper_name(&p), p));
        }
    }

    result
}

fn prettify_wallpaper_name(path: &Path) -> String {
    let raw = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Wallpaper");
    let words: Vec<String> = raw
        .split(|c: char| c == '-' || c == '_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        "Wallpaper".to_string()
    } else {
        words.join(" ")
    }
}

fn gulf_shell_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "gulf-shell"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Applies wallpaper immediately when the desktop shell isn't running to watch settings.
fn apply_wallpaper_fallback(path: &str) {
    if gulf_shell_running() || !Path::new(path).is_file() {
        return;
    }
    let _ = Command::new("pkill")
        .args(["-x", "swaybg"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("swaybg")
        .args(["-i", path, "-m", "fill"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn make_pill_group<F>(
    options: &[(&'static str, &'static str, Option<&'static str>)],
    active_id: &str,
    on_pick: F,
) -> (GtkBox, Rc<RefCell<Vec<(&'static str, Button)>>>)
where
    F: Fn(&str) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_valign(Align::Center);

    let buttons: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let cb = Rc::new(on_pick);

    for &(id, label, extra_cls) in options {
        let btn = Button::with_label(label);
        btn.add_css_class("pill-btn");
        if let Some(cls) = extra_cls {
            btn.add_css_class(cls);
        }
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

    (row, buttons)
}

fn make_accent_row<F>(
    active_id: &str,
    on_pick: F,
) -> (GtkBox, Rc<RefCell<Vec<(&'static str, Button)>>>)
where
    F: Fn(&str) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_valign(Align::Center);

    let presets: &[(&str, &str, &str)] = &[
        ("teal", "Teal", "accent-teal"),
        ("blue", "Blue", "accent-blue"),
        ("gold", "Gold", "accent-gold"),
        ("graphite", "Graphite", "accent-graphite"),
    ];

    let btns: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let cb = Rc::new(on_pick);

    for &(id, label, dot_cls) in presets {
        let btn = Button::new();
        btn.add_css_class("pill-btn");
        set_css_flag(&btn, "selected", active_id == id);

        let inner = GtkBox::new(Orientation::Horizontal, 6);
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("accent-dot");
        dot.add_css_class(dot_cls);
        dot.set_valign(Align::Center);
        let lbl = Label::new(Some(label));
        inner.append(&dot);
        inner.append(&lbl);
        btn.set_child(Some(&inner));

        let btns_c = btns.clone();
        let cb_c = cb.clone();
        btn.connect_clicked(move |_| {
            for &(bid, ref b) in btns_c.borrow().iter() {
                set_css_flag(b, "selected", bid == id);
            }
            cb_c(id);
        });

        row.append(&btn);
        btns.borrow_mut().push((id, btn));
    }

    (row, btns)
}

fn save_appearance_silent(cfg: &state::AppearanceConfig, toast: &ToastController) {
    style::apply_appearance(cfg);
    if let Err(err) = state::save_appearance_config(cfg) {
        toast.show_error(&err);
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
        "Appearance & Desktop",
        "Personalize frosted glass, theme, accent colors, wallpaper, dock, and desktop widgets.",
    ));

    let appearance = state::load_appearance_config();
    let niri_prefs = Rc::new(RefCell::new(state::load_niri_prefs()));

    // ── Tier 1: Look & Feel Card ─────────────────────────────────────────────
    let look_card = make_section_card(
        "Look & Feel",
        Some("Changes apply silently across the desktop in real time."),
    );

    let toast_glass = toast.clone();
    let (glass_pills, _) = make_pill_group(
        &[("clear", "Clear Glass", None), ("tinted", "Tinted Glass", None)],
        appearance.glass_style.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.glass_style = val.to_string();
            save_appearance_silent(&cfg, &toast_glass);
        },
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Glass Style",
            "Lighter translucent frosted glass or denser tinted surfaces.",
            "Instantly updates panels, dock, widgets, and settings windows.",
            None,
            &glass_pills,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    let toast_theme = toast.clone();
    let (theme_pills, _) = make_pill_group(
        &[
            ("light", "Morning Light", None),
            ("midnight", "Midnight", None),
            ("auto", "Auto", None),
        ],
        appearance.theme_mode.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.theme_mode = val.to_string();
            save_appearance_silent(&cfg, &toast_theme);
        },
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Theme",
            "Switch between light, dark, or automatic day/night (7 PM – 6 AM).",
            "Auto switches to Midnight Glass in the evening and back at sunrise.",
            None,
            &theme_pills,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    let toast_acc = toast.clone();
    let (accent_row, _) = make_accent_row(appearance.accent_color.as_str(), move |val| {
        let mut cfg = state::load_appearance_config();
        cfg.accent_color = val.to_string();
        save_appearance_silent(&cfg, &toast_acc);
    });
    look_card.append(
        SettingRow::stacked(
            guide,
            "Accent Color",
            "Highlight color used for active buttons, switches, and focus indicators.",
            "",
            &accent_row,
        )
        .widget(),
    );
    body.append(&look_card);

    // ── Tier 2: 16:9 Wallpaper Gallery ───────────────────────────────────────
    let wp_card = make_section_card("", None);
    let wp_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let wp_titles = GtkBox::new(Orientation::Vertical, 2);
    wp_titles.set_hexpand(true);
    let wp_t = Label::new(Some("Wallpaper"));
    wp_t.add_css_class("section-title");
    wp_t.set_halign(Align::Start);
    wp_t.set_xalign(0.0);
    let wp_s = Label::new(Some("Pick a Gulf OS wallpaper or choose your own image."));
    wp_s.add_css_class("section-subtitle");
    wp_s.set_halign(Align::Start);
    wp_s.set_xalign(0.0);
    wp_s.set_wrap(true);
    wp_titles.append(&wp_t);
    wp_titles.append(&wp_s);

    let custom_wp_btn = Button::with_label("+ Custom Image");
    custom_wp_btn.add_css_class("action-btn");
    custom_wp_btn.set_valign(Align::Center);
    wp_hdr.append(&wp_titles);
    wp_hdr.append(&custom_wp_btn);
    wp_card.append(&wp_hdr);

    let wp_grid = FlowBox::new();
    wp_grid.set_selection_mode(SelectionMode::None);
    wp_grid.set_homogeneous(true);
    wp_grid.set_row_spacing(10);
    wp_grid.set_column_spacing(10);
    wp_grid.set_min_children_per_line(2);
    wp_grid.set_max_children_per_line(3);

    let wp_empty = Label::new(Some("Loading wallpapers…"));
    wp_empty.add_css_class("muted-label");
    wp_empty.set_halign(Align::Start);
    wp_empty.set_xalign(0.0);
    wp_empty.set_wrap(true);

    wp_card.append(&wp_empty);
    wp_card.append(&wp_grid);
    body.append(&wp_card);

    let wp_buttons: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let active_wp = Rc::new(RefCell::new(appearance.wallpaper_path.clone()));

    {
        let wp_loaded = Rc::new(Cell::new(false));
        let grid_c = wp_grid.clone();
        let empty_c = wp_empty.clone();
        let btns_c = wp_buttons.clone();
        let active_c = active_wp.clone();
        let toast_c = toast.clone();

        scroll.connect_map(move |_| {
            if wp_loaded.replace(true) {
                return;
            }
            let grid_c = grid_c.clone();
            let empty_c = empty_c.clone();
            let btns_c = btns_c.clone();
            let active_c = active_c.clone();
            let toast_c = toast_c.clone();

            state::spawn_bg(list_wallpapers, move |items| {
                if items.is_empty() {
                    empty_c.set_text("No built-in wallpapers found. Use + Custom Image to pick one.");
                    empty_c.set_visible(true);
                    return;
                }
                empty_c.set_visible(false);
                let current = active_c.borrow().clone();

                for (name, path) in items {
                    let path_str = path.to_string_lossy().to_string();
                    let btn = Button::new();
                    btn.add_css_class("wallpaper-tile");
                    let is_sel = current.as_deref() == Some(path_str.as_str())
                        || (current.is_none() && name == "Gulf Default");
                    set_css_flag(&btn, "selected", is_sel);

                    let tile_box = GtkBox::new(Orientation::Vertical, 5);
                    let frame = GtkBox::new(Orientation::Vertical, 0);
                    frame.add_css_class("wallpaper-thumb-frame");
                    frame.set_overflow(Overflow::Hidden);

                    let pic =
                        match gtk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 320, 180, true) {
                            Ok(pb) => {
                                let tex = gtk4::gdk::Texture::for_pixbuf(&pb);
                                Picture::for_paintable(&tex)
                            }
                            Err(_) => Picture::for_filename(&path),
                        };
                    pic.set_content_fit(ContentFit::Cover);
                    pic.set_can_shrink(true);
                    pic.set_size_request(160, 90);
                    frame.append(&pic);

                    let cap = Label::new(Some(&name));
                    cap.add_css_class("setting-subtitle");
                    cap.set_halign(Align::Center);
                    cap.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                    cap.set_max_width_chars(20);

                    tile_box.append(&frame);
                    tile_box.append(&cap);
                    btn.set_child(Some(&tile_box));

                    let btns_click = btns_c.clone();
                    let active_click = active_c.clone();
                    let toast_click = toast_c.clone();
                    let chosen = path_str.clone();
                    btn.connect_clicked(move |_| {
                        let mut cfg = state::load_appearance_config();
                        cfg.wallpaper_path = Some(chosen.clone());
                        *active_click.borrow_mut() = Some(chosen.clone());
                        for (bp, b) in btns_click.borrow().iter() {
                            set_css_flag(b, "selected", *bp == chosen);
                        }
                        if let Err(err) = state::save_appearance_config(&cfg) {
                            toast_click.show_error(&err);
                            return;
                        }
                        let chosen_bg = chosen.clone();
                        state::spawn_bg(move || apply_wallpaper_fallback(&chosen_bg), |_| {});
                    });

                    grid_c.insert(&btn, -1);
                    btns_c.borrow_mut().push((path_str, btn));
                }
            });
        });
    }

    {
        let parent_c = parent.clone();
        let btns_c = wp_buttons.clone();
        let active_c = active_wp.clone();
        let toast_c = toast.clone();
        custom_wp_btn.connect_clicked(move |_| {
            let filter = FileFilter::new();
            filter.set_name(Some("Images"));
            filter.add_pattern("*.png");
            filter.add_pattern("*.jpg");
            filter.add_pattern("*.jpeg");
            filter.add_pattern("*.webp");
            let filters = gio::ListStore::new::<FileFilter>();
            filters.append(&filter);

            let dialog = FileDialog::builder()
                .title("Choose Wallpaper Image")
                .filters(&filters)
                .build();

            let btns_ok = btns_c.clone();
            let active_ok = active_c.clone();
            let toast_ok = toast_c.clone();
            dialog.open(Some(&parent_c), gio::Cancellable::NONE, move |res| {
                let Ok(file) = res else {
                    return;
                };
                let Some(path) = file.path() else {
                    return;
                };
                let path_str = path.to_string_lossy().to_string();
                let mut cfg = state::load_appearance_config();
                cfg.wallpaper_path = Some(path_str.clone());
                *active_ok.borrow_mut() = Some(path_str.clone());
                for (bp, b) in btns_ok.borrow().iter() {
                    set_css_flag(b, "selected", *bp == path_str);
                }
                if let Err(err) = state::save_appearance_config(&cfg) {
                    toast_ok.show_error(&err);
                    return;
                }
                toast_ok.show("Wallpaper updated");
                let bg = path_str.clone();
                state::spawn_bg(move || apply_wallpaper_fallback(&bg), |_| {});
            });
        });
    }

    // ── Tier 2: Desktop & Dock Card ──────────────────────────────────────────
    let desktop_card = make_section_card(
        "Desktop & Dock",
        Some("Control dock sizing and which widgets appear on your desktop."),
    );

    let toast_dock = toast.clone();
    let (dock_pills, _) = make_pill_group(
        &[
            ("compact", "Compact", None),
            ("normal", "Normal", None),
            ("large", "Large", None),
        ],
        appearance.dock_size.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.dock_size = val.to_string();
            save_appearance_silent(&cfg, &toast_dock);
        },
    );
    desktop_card.append(
        SettingRow::new(
            guide,
            "Dock Size",
            "Adjust the height and icon scale of the bottom dock.",
            "",
            None,
            &dock_pills,
        )
        .widget(),
    );
    desktop_card.append(&make_divider());

    let widget_toggles: &[(&str, &str, bool, fn(&mut state::AppearanceConfig, bool))] = &[
        (
            "Clock Widget",
            "Show the floating date and time card on the desktop.",
            appearance.show_widget_clock,
            |c, v| c.show_widget_clock = v,
        ),
        (
            "Weather Widget",
            "Show live temperature and sky conditions.",
            appearance.show_widget_weather,
            |c, v| c.show_widget_weather = v,
        ),
        (
            "System Stats Widget",
            "Show memory, processor, and free storage rings.",
            appearance.show_widget_stats,
            |c, v| c.show_widget_stats = v,
        ),
        (
            "Tasks Widget",
            "Show your quick checklist card on the desktop.",
            appearance.show_widget_tasks,
            |c, v| c.show_widget_tasks = v,
        ),
    ];

    for (idx, &(title, sub, initial_val, setter)) in widget_toggles.iter().enumerate() {
        let sw = Switch::new();
        sw.set_active(initial_val);
        let t_c = toast.clone();
        sw.connect_state_set(move |_, active| {
            let mut cfg = state::load_appearance_config();
            setter(&mut cfg, active);
            save_appearance_silent(&cfg, &t_c);
            glib::Propagation::Proceed
        });
        desktop_card.append(SettingRow::new(guide, title, sub, "", None, &sw).widget());
        if idx + 1 < widget_toggles.len() {
            desktop_card.append(&make_divider());
        }
    }
    body.append(&desktop_card);

    // ── Tier 3: Collapsible Advanced Expander ────────────────────────────────
    let (adv_expander, adv_body) = make_advanced_expander("Advanced");
    let debounce_gen = Rc::new(Cell::new(0u64));

    let save_layout_now = {
        let prefs_state = niri_prefs.clone();
        let toast_c = toast.clone();
        Rc::new(move || {
            let local = prefs_state.borrow().clone();
            let mut merged = state::load_niri_prefs();
            merged.window_gaps = local.window_gaps;
            merged.corner_radius = local.corner_radius;
            merged.accent_preset = local.accent_preset;
            merged.natural_scroll = local.natural_scroll;
            *prefs_state.borrow_mut() = merged.clone();
            if let Err(err) = niri_kdl::save_and_write_niri_prefs(&merged) {
                toast_c.show_error(&err);
            }
        })
    };

    // Window Gaps slider (4..=24 px)
    let gaps_wrap = GtkBox::new(Orientation::Horizontal, 8);
    gaps_wrap.set_valign(Align::Center);
    let gaps_init = niri_prefs.borrow().window_gaps as f64;
    let gaps_adj = Adjustment::new(gaps_init, 4.0, 24.0, 1.0, 2.0, 0.0);
    let gaps_scale = Scale::new(Orientation::Horizontal, Some(&gaps_adj));
    gaps_scale.set_draw_value(false);
    gaps_scale.set_digits(0);
    gaps_scale.set_size_request(140, -1);
    pass_scroll_to_parent(&gaps_scale);
    let gaps_val_lbl = Label::new(Some(&format!("{} px", gaps_init.round() as u32)));
    gaps_val_lbl.add_css_class("value-pill");
    gaps_val_lbl.set_xalign(1.0);
    gaps_wrap.append(&gaps_scale);
    gaps_wrap.append(&gaps_val_lbl);

    {
        let prefs_c = niri_prefs.clone();
        let lbl_c = gaps_val_lbl.clone();
        let gen_c = debounce_gen.clone();
        let save_c = save_layout_now.clone();
        gaps_scale.connect_value_changed(move |sc| {
            let v = sc.value().round().clamp(4.0, 24.0) as u32;
            lbl_c.set_text(&format!("{} px", v));
            prefs_c.borrow_mut().window_gaps = v;
            let next = gen_c.get().wrapping_add(1);
            gen_c.set(next);
            let g_chk = gen_c.clone();
            let s_chk = save_c.clone();
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if g_chk.get() == next {
                    s_chk();
                }
            });
        });
    }
    adv_body.append(
        SettingRow::new(
            guide,
            "Window Gaps",
            "Spacing between open windows on the workspace.",
            "Updates window spacing live without restarting.",
            None,
            &gaps_wrap,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    // Corner Radius slider (0..=24 px)
    let rad_wrap = GtkBox::new(Orientation::Horizontal, 8);
    rad_wrap.set_valign(Align::Center);
    let rad_init = niri_prefs.borrow().corner_radius as f64;
    let rad_adj = Adjustment::new(rad_init, 0.0, 24.0, 1.0, 2.0, 0.0);
    let rad_scale = Scale::new(Orientation::Horizontal, Some(&rad_adj));
    rad_scale.set_draw_value(false);
    rad_scale.set_digits(0);
    rad_scale.set_size_request(140, -1);
    pass_scroll_to_parent(&rad_scale);
    let rad_val_lbl = Label::new(Some(&format!("{} px", rad_init.round() as u32)));
    rad_val_lbl.add_css_class("value-pill");
    rad_val_lbl.set_xalign(1.0);
    rad_wrap.append(&rad_scale);
    rad_wrap.append(&rad_val_lbl);

    {
        let prefs_c = niri_prefs.clone();
        let lbl_c = rad_val_lbl.clone();
        let gen_c = debounce_gen.clone();
        let save_c = save_layout_now.clone();
        rad_scale.connect_value_changed(move |sc| {
            let v = sc.value().round().clamp(0.0, 24.0) as u32;
            lbl_c.set_text(&format!("{} px", v));
            prefs_c.borrow_mut().corner_radius = v;
            let next = gen_c.get().wrapping_add(1);
            gen_c.set(next);
            let g_chk = gen_c.clone();
            let s_chk = save_c.clone();
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if g_chk.get() == next {
                    s_chk();
                }
            });
        });
    }
    adv_body.append(
        SettingRow::new(
            guide,
            "Corner Radius",
            "Roundness of window corners across the desktop.",
            "",
            None,
            &rad_wrap,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    // Focus Ring Color
    let prefs_ring = niri_prefs.clone();
    let save_ring = save_layout_now.clone();
    let (ring_row, _) = make_accent_row(&niri_prefs.borrow().accent_preset, move |id| {
        prefs_ring.borrow_mut().accent_preset = id.to_string();
        save_ring();
    });
    adv_body.append(
        SettingRow::stacked(
            guide,
            "Focus Ring Color",
            "Border color highlighting the active window.",
            "",
            &ring_row,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    // Natural Scroll
    let nat_sw = Switch::new();
    nat_sw.set_active(niri_prefs.borrow().natural_scroll);
    {
        let prefs_c = niri_prefs.clone();
        let save_c = save_layout_now.clone();
        nat_sw.connect_state_set(move |_, active| {
            prefs_c.borrow_mut().natural_scroll = active;
            save_c();
            glib::Propagation::Proceed
        });
    }
    adv_body.append(
        SettingRow::new(
            guide,
            "Natural Scroll",
            "Reverse touchpad scrolling direction while keeping two-finger scrolling.",
            "",
            None,
            &nat_sw,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    // Reduced Motion
    let motion_sw = Switch::new();
    motion_sw.set_active(appearance.reduced_motion);
    {
        let t_c = toast.clone();
        motion_sw.connect_state_set(move |_, active| {
            let mut cfg = state::load_appearance_config();
            cfg.reduced_motion = active;
            save_appearance_silent(&cfg, &t_c);
            glib::Propagation::Proceed
        });
    }
    adv_body.append(
        SettingRow::new(
            guide,
            "Reduced Motion",
            "Minimize animations for faster, calmer visual transitions.",
            "",
            None,
            &motion_sw,
        )
        .widget(),
    );
    adv_body.append(&make_divider());

    // Login Clock Font with live font-family preview on each pill
    let toast_font = toast.clone();
    let (font_pills, _) = make_pill_group(
        &[
            ("Inter", "Inter", Some("font-preview-inter")),
            ("Montserrat", "Montserrat", Some("font-preview-montserrat")),
            ("JetBrains Mono", "JetBrains Mono", Some("font-preview-mono")),
            ("Serif", "Serif", Some("font-preview-serif")),
        ],
        appearance.clock_font.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.clock_font = val.to_string();
            save_appearance_silent(&cfg, &toast_font);
        },
    );
    adv_body.append(
        SettingRow::stacked(
            guide,
            "Login Clock Font",
            "Choose the typeface shown on the lock and login clock.",
            "Each option previews its actual font family.",
            &font_pills,
        )
        .widget(),
    );

    body.append(&adv_expander);
    scroll.set_child(Some(&body));
    scroll
}
