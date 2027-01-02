use crate::niri_kdl;
use crate::state::{self, AppearanceConfig};
use crate::style;
use crate::widgets::{
    make_divider, make_page_header, make_page_scroll, make_section_card, pass_scroll_to_parent,
    set_css_flag, show_toast, QuickGuide, SettingRow,
};
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Align, ApplicationWindow, Box as GtkBox, Button, ContentFit, FileDialog,
    FileFilter, FlowBox, Label, Orientation, Picture, Scale, ScrolledWindow, SelectionMode, Switch,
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

    // If a non-blur image exists alongside `*-blur.<ext>`, prefer showing only crisp originals.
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

fn list_wallpapers() -> Vec<PathBuf> {
    let primary = Path::new("/usr/share/gulf-os/wallpapers");
    let items = scan_wallpapers_in(primary);
    if !items.is_empty() {
        return items;
    }
    scan_wallpapers_in(Path::new("/usr/share/backgrounds/gulf-os"))
}

fn apply_wallpaper_live(path: &str) -> Result<(), String> {
    if !Path::new(path).is_file() {
        return Err(format!("Wallpaper file not found: {}", path));
    }
    let _ = Command::new("pkill")
        .args(["-x", "swaybg"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Command::new("swaybg")
        .args(["-i", path, "-m", "fill"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not launch swaybg: {}", e))
}

fn make_pill_row<F>(options: &[(&'static str, &'static str)], active_id: &str, on_pick: F) -> GtkBox
where
    F: Fn(&str) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_valign(Align::Center);
    row.set_halign(Align::End);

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

fn persist_appearance_and_apply(cfg: &AppearanceConfig, toast: &Label, msg: &str) {
    style::apply_appearance(cfg);
    match state::save_appearance_config(cfg) {
        Ok(()) => show_toast(toast, msg, false),
        Err(err) => show_toast(toast, &err, true),
    }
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

pub fn build_page(parent: &ApplicationWindow, guide: &QuickGuide) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "Appearance & Glass",
        "Personalize glass opacity, theme schedule, wallpaper, login clock font, and Niri layout.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let appearance = Rc::new(RefCell::new(state::load_appearance_config()));
    let niri_prefs = Rc::new(RefCell::new(state::load_niri_prefs()));

    // ── Card 1: Glass & Theme ────────────────────────────────────────────────
    let glass_card = make_section_card(
        "Glass & Theme",
        Some("Live-updates Gulf Settings surfaces and syncs with the login screen."),
    );

    let glass_init = appearance.borrow().glass_style.clone();
    let app_g = appearance.clone();
    let toast_g = toast.clone();
    let glass_pills = make_pill_row(
        &[("clear", "Clear Glass"), ("tinted", "Tinted Glass")],
        glass_init.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.glass_style = val.to_string();
            *app_g.borrow_mut() = cfg.clone();
            persist_appearance_and_apply(&cfg, &toast_g, "Updated glass style.");
        },
    );
    glass_card.append(
        SettingRow::new(
            guide,
            "Glass Style",
            "Choose lighter translucent frosted glass or deeper tinted surfaces.",
            "Changes panel opacity and frosted contrast immediately across Gulf Settings.",
            None,
            &glass_pills,
        )
        .widget(),
    );
    glass_card.append(&make_divider());

    let effects_init = appearance.borrow().effects_level.clone();
    let app_e = appearance.clone();
    let toast_e = toast.clone();
    let effects_pills = make_pill_row(
        &[("smooth", "Smooth"), ("reduced", "Reduced")],
        effects_init.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.effects_level = val.to_string();
            *app_e.borrow_mut() = cfg.clone();
            persist_appearance_and_apply(&cfg, &toast_e, "Updated visual effects level.");
        },
    );
    glass_card.append(
        SettingRow::new(
            guide,
            "Effects Level",
            "Keep full fluid transitions or reduce transparency for clarity and battery.",
            "Reduced mode minimizes animation durations and raises surface legibility.",
            None,
            &effects_pills,
        )
        .widget(),
    );
    glass_card.append(&make_divider());

    let theme_init = appearance.borrow().theme_mode.clone();
    let app_t = appearance.clone();
    let toast_t = toast.clone();
    let theme_pills = make_pill_row(
        &[
            ("light", "Morning Light"),
            ("dark", "Midnight Glass"),
            ("auto", "Auto (Day/Night)"),
        ],
        theme_init.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.theme_mode = val.to_string();
            *app_t.borrow_mut() = cfg.clone();
            persist_appearance_and_apply(&cfg, &toast_t, "Updated theme preference.");
        },
    );
    glass_card.append(
        SettingRow::new(
            guide,
            "Theme & Schedule",
            "Switch between light, dark, or automatic day/night switching (7 PM – 6 AM).",
            "Applies immediately to Gulf Settings and saves for Gulf OS surfaces.",
            None,
            &theme_pills,
        )
        .widget(),
    );
    body.append(&glass_card);

    // ── Card 2: Wallpaper Picker ─────────────────────────────────────────────
    let wp_card = make_section_card("", None);
    let wp_hdr = GtkBox::new(Orientation::Horizontal, 10);
    let wp_titles = GtkBox::new(Orientation::Vertical, 2);
    wp_titles.set_hexpand(true);
    let wp_t = Label::new(Some("Wallpaper"));
    wp_t.add_css_class("section-title");
    wp_t.set_halign(Align::Start);
    wp_t.set_xalign(0.0);
    let wp_s = Label::new(Some(
        "Pick a bundled Gulf OS wallpaper or choose your own image.",
    ));
    wp_s.add_css_class("section-subtitle");
    wp_s.set_halign(Align::Start);
    wp_s.set_xalign(0.0);
    wp_s.set_wrap(true);
    wp_titles.append(&wp_t);
    wp_titles.append(&wp_s);

    let custom_wp_btn = Button::with_label("Choose Custom Image…");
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
    wp_grid.set_min_children_per_line(1);
    wp_grid.set_max_children_per_line(3);

    let wp_empty = Label::new(Some("Scanning bundled wallpapers…"));
    wp_empty.add_css_class("muted-label");
    wp_empty.set_halign(Align::Start);
    wp_empty.set_xalign(0.0);
    wp_empty.set_wrap(true);

    let wp_selected_lbl = Label::new(None);
    wp_selected_lbl.add_css_class("setting-subtitle");
    wp_selected_lbl.set_halign(Align::Start);
    wp_selected_lbl.set_xalign(0.0);
    wp_selected_lbl.set_wrap(true);
    let init_wp = appearance.borrow().wallpaper_path.clone();
    if !init_wp.is_empty() {
        wp_selected_lbl.set_text(&format!("Current: {}", init_wp));
    } else {
        wp_selected_lbl.set_visible(false);
    }

    wp_card.append(&wp_empty);
    wp_card.append(&wp_grid);
    wp_card.append(&wp_selected_lbl);
    body.append(&wp_card);

    let wp_buttons: Rc<RefCell<Vec<(String, Button)>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let grid_c = wp_grid.clone();
        let empty_c = wp_empty.clone();
        let sel_lbl_c = wp_selected_lbl.clone();
        let app_c = appearance.clone();
        let toast_c = toast.clone();
        let btns_c = wp_buttons.clone();

        state::spawn_bg(list_wallpapers, move |paths| {
            if paths.is_empty() {
                empty_c.set_text(
                    "No wallpapers found in /usr/share/gulf-os/wallpapers/. Use \"Choose Custom Image…\" to pick one.",
                );
                empty_c.set_visible(true);
                return;
            }
            empty_c.set_visible(false);
            let current_wp = app_c.borrow().wallpaper_path.clone();

            for path in paths {
                let path_str = path.to_string_lossy().to_string();
                let name = prettify_wallpaper_name(&path);

                let btn = Button::new();
                btn.add_css_class("wallpaper-tile");
                set_css_flag(&btn, "selected", current_wp == path_str);

                let tile_box = GtkBox::new(Orientation::Vertical, 6);
                let pic = Picture::for_filename(&path);
                pic.set_content_fit(ContentFit::Cover);
                pic.set_can_shrink(true);
                pic.set_size_request(148, 86);
                pic.add_css_class("wallpaper-thumb");

                let cap = Label::new(Some(&name));
                cap.add_css_class("setting-subtitle");
                cap.set_halign(Align::Center);
                cap.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                cap.set_max_width_chars(20);

                tile_box.append(&pic);
                tile_box.append(&cap);
                btn.set_child(Some(&tile_box));

                let app_click = app_c.clone();
                let btns_click = btns_c.clone();
                let sel_click = sel_lbl_c.clone();
                let toast_click = toast_c.clone();
                let chosen = path_str.clone();
                let chosen_name = name.clone();
                btn.connect_clicked(move |_| {
                    let mut cfg = state::load_appearance_config();
                    cfg.wallpaper_path = chosen.clone();
                    *app_click.borrow_mut() = cfg.clone();

                    for (bp, b) in btns_click.borrow().iter() {
                        set_css_flag(b, "selected", *bp == chosen);
                    }
                    sel_click.set_text(&format!("Current: {}", chosen));
                    sel_click.set_visible(true);

                    if let Err(err) = state::save_appearance_config(&cfg) {
                        show_toast(&toast_click, &err, true);
                        return;
                    }
                    let chosen_bg = chosen.clone();
                    let label_bg = chosen_name.clone();
                    let t_bg = toast_click.clone();
                    state::spawn_bg(
                        move || apply_wallpaper_live(&chosen_bg),
                        move |res| match res {
                            Ok(()) => show_toast(
                                &t_bg,
                                &format!("Applied wallpaper \"{}\".", label_bg),
                                false,
                            ),
                            Err(err) => show_toast(&t_bg, &err, true),
                        },
                    );
                });

                grid_c.insert(&btn, -1);
                btns_c.borrow_mut().push((path_str, btn));
            }
        });
    }

    {
        let parent_c = parent.clone();
        let app_c = appearance.clone();
        let btns_c = wp_buttons.clone();
        let sel_c = wp_selected_lbl.clone();
        let toast_c = toast.clone();
        custom_wp_btn.connect_clicked(move |_| {
            let filter = FileFilter::new();
            filter.set_name(Some("Images (PNG, JPEG, WebP)"));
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

            let app_ok = app_c.clone();
            let btns_ok = btns_c.clone();
            let sel_ok = sel_c.clone();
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
                cfg.wallpaper_path = path_str.clone();
                *app_ok.borrow_mut() = cfg.clone();

                for (bp, b) in btns_ok.borrow().iter() {
                    set_css_flag(b, "selected", *bp == path_str);
                }
                sel_ok.set_text(&format!("Current: {}", path_str));
                sel_ok.set_visible(true);

                if let Err(err) = state::save_appearance_config(&cfg) {
                    show_toast(&toast_ok, &err, true);
                    return;
                }
                let bg_path = path_str.clone();
                let t_bg = toast_ok.clone();
                state::spawn_bg(
                    move || apply_wallpaper_live(&bg_path),
                    move |res| match res {
                        Ok(()) => show_toast(&t_bg, "Applied custom wallpaper.", false),
                        Err(err) => show_toast(&t_bg, &err, true),
                    },
                );
            });
        });
    }

    // ── Card 3: Login Clock Font ─────────────────────────────────────────────
    let font_card = make_section_card(
        "Login Clock Font",
        Some("Synced to /var/lib/gulf-os/greeter-state/appearance.json for the lock & login screen."),
    );
    let font_init = appearance.borrow().login_clock_font.clone();
    let app_f = appearance.clone();
    let toast_f = toast.clone();
    let font_pills = make_pill_row(
        &[
            ("Inter", "Inter"),
            ("Montserrat", "Montserrat"),
            ("JetBrains Mono", "JetBrains Mono"),
            ("Serif", "Serif"),
        ],
        font_init.as_str(),
        move |val| {
            let mut cfg = state::load_appearance_config();
            cfg.login_clock_font = val.to_string();
            *app_f.borrow_mut() = cfg.clone();
            match state::save_appearance_config(&cfg) {
                Ok(()) => show_toast(
                    &toast_f,
                    &format!("Login clock font set to {}.", val),
                    false,
                ),
                Err(err) => show_toast(&toast_f, &err, true),
            }
        },
    );
    font_card.append(
        SettingRow::new(
            guide,
            "Clock Typeface",
            "Select the font family shown on the Gulf OS login clock.",
            "Takes effect on the next login or lock screen session.",
            None,
            &font_pills,
        )
        .widget(),
    );
    body.append(&font_card);

    // ── Card 4: Safe Niri Layout & Touchpad Controls ─────────────────────────
    let niri_card = make_section_card(
        "Workspace Layout & Touchpad",
        Some("Writes safe overrides to ~/.config/niri/gulf-user.kdl while preserving tap-to-click and two-finger scrolling."),
    );

    let debounce_gen = Rc::new(Cell::new(0u64));

    let save_layout_now = {
        let prefs_state = niri_prefs.clone();
        let toast_c = toast.clone();
        Rc::new(move |quiet: bool| {
            let local = prefs_state.borrow().clone();
            let mut merged = state::load_niri_prefs();
            merged.window_gaps = local.window_gaps;
            merged.corner_radius = local.corner_radius;
            merged.accent_preset = local.accent_preset;
            merged.natural_scroll = local.natural_scroll;
            *prefs_state.borrow_mut() = merged.clone();
            match niri_kdl::save_and_write_niri_prefs(&merged) {
                Ok(()) => {
                    if !quiet {
                        show_toast(&toast_c, "Saved Niri layout to gulf-user.kdl.", false);
                    }
                }
                Err(err) => show_toast(&toast_c, &err, true),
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
    gaps_scale.set_size_request(150, -1);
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
            glib::timeout_add_local_once(Duration::from_millis(250), move || {
                if g_chk.get() == next {
                    s_chk(false);
                }
            });
        });
    }

    niri_card.append(
        SettingRow::new(
            guide,
            "Window Gaps",
            "Space between tiled windows on your workspace (4–24 px).",
            "Niri automatically reloads ~/.config/niri/gulf-user.kdl when saved.",
            None,
            &gaps_wrap,
        )
        .widget(),
    );
    niri_card.append(&make_divider());

    // Corner Radius slider (0..=24 px)
    let rad_wrap = GtkBox::new(Orientation::Horizontal, 8);
    rad_wrap.set_valign(Align::Center);
    let rad_init = niri_prefs.borrow().corner_radius as f64;
    let rad_adj = Adjustment::new(rad_init, 0.0, 24.0, 1.0, 2.0, 0.0);
    let rad_scale = Scale::new(Orientation::Horizontal, Some(&rad_adj));
    rad_scale.set_draw_value(false);
    rad_scale.set_digits(0);
    rad_scale.set_size_request(150, -1);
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
            glib::timeout_add_local_once(Duration::from_millis(250), move || {
                if g_chk.get() == next {
                    s_chk(false);
                }
            });
        });
    }

    niri_card.append(
        SettingRow::new(
            guide,
            "Corner Radius",
            "Roundness of window corners across the desktop (0–24 px).",
            "Applies globally via window-rule geometry-corner-radius.",
            None,
            &rad_wrap,
        )
        .widget(),
    );
    niri_card.append(&make_divider());

    // Active Focus Ring Color presets
    let accent_row = GtkBox::new(Orientation::Horizontal, 6);
    accent_row.set_valign(Align::Center);
    accent_row.set_halign(Align::End);
    let accent_presets: &[(&str, &str, &str)] = &[
        ("gulf-teal", "Gulf Teal", "accent-teal"),
        ("ocean-blue", "Ocean Blue", "accent-blue"),
        ("sand-gold", "Sand Gold", "accent-gold"),
        ("graphite", "Graphite", "accent-graphite"),
    ];
    let accent_btns: Rc<RefCell<Vec<(&'static str, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let accent_init = niri_prefs.borrow().accent_preset.clone();
    for &(id, label, dot_cls) in accent_presets {
        let btn = Button::new();
        btn.add_css_class("pill-btn");
        set_css_flag(&btn, "selected", accent_init == id);
        let inner = GtkBox::new(Orientation::Horizontal, 6);
        let dot = GtkBox::new(Orientation::Horizontal, 0);
        dot.add_css_class("accent-dot");
        dot.add_css_class(dot_cls);
        dot.set_valign(Align::Center);
        let lbl = Label::new(Some(label));
        inner.append(&dot);
        inner.append(&lbl);
        btn.set_child(Some(&inner));

        let btns_c = accent_btns.clone();
        let prefs_c = niri_prefs.clone();
        let save_c = save_layout_now.clone();
        btn.connect_clicked(move |_| {
            for &(bid, ref b) in btns_c.borrow().iter() {
                set_css_flag(b, "selected", bid == id);
            }
            prefs_c.borrow_mut().accent_preset = id.to_string();
            save_c(false);
        });

        accent_row.append(&btn);
        accent_btns.borrow_mut().push((id, btn));
    }
    niri_card.append(
        SettingRow::new(
            guide,
            "Active Focus Ring Color",
            "Accent border color highlighting the currently focused window.",
            "",
            None,
            &accent_row,
        )
        .widget(),
    );
    niri_card.append(&make_divider());

    // Touchpad Natural Scroll toggle
    let nat_sw = Switch::new();
    nat_sw.set_active(niri_prefs.borrow().natural_scroll);
    {
        let prefs_c = niri_prefs.clone();
        let save_c = save_layout_now.clone();
        nat_sw.connect_state_set(move |_, active| {
            prefs_c.borrow_mut().natural_scroll = active;
            save_c(false);
            glib::Propagation::Proceed
        });
    }
    niri_card.append(
        SettingRow::new(
            guide,
            "Touchpad Natural Scroll",
            "Reverse vertical and horizontal scrolling direction on touchpads.",
            "Always preserves tap-to-click and two-finger scrolling in gulf-user.kdl.",
            None,
            &nat_sw,
        )
        .widget(),
    );

    body.append(&niri_card);
    scroll.set_child(Some(&body));
    scroll
}
