mod companion;
mod state;

use companion::{GatekeeperFrame, GatekeeperMood};
use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, Request, Response};
use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox, ContentFit,
    CssProvider, DrawingArea, Entry, Image, Label, Orientation, Overlay, PasswordEntry, Picture,
    PolicyType, Revealer, RevealerTransitionType, ScrolledWindow, Separator, TextDirection,
};
use gtk4 as gtk;
use state::{CompanionDisplayConfig, EntryMode, WeatherData};
use std::cell::{Cell, RefCell};
use std::env;
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const STYLE_CSS: &str = include_str!("style.css");
const PIN_HINT_EN: &str = "No PIN set yet — run: sudo gulf-set-pin";
const PIN_HINT_AR: &str = "لم يتم تعيين رمز PIN — نفّذ: sudo gulf-set-pin";

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthMode {
    Password,
    Pin,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimeOfDay {
    Morning,
    Day,
    Sunset,
    Night,
}

impl TimeOfDay {
    fn from_hour(hour: i32) -> Self {
        match hour {
            5..=11 => TimeOfDay::Morning,
            12..=16 => TimeOfDay::Day,
            17..=19 => TimeOfDay::Sunset,
            _ => TimeOfDay::Night,
        }
    }

    fn css_class(self) -> &'static str {
        match self {
            TimeOfDay::Morning => "tint-morning",
            TimeOfDay::Day => "tint-day",
            TimeOfDay::Sunset => "tint-sunset",
            TimeOfDay::Night => "tint-night",
        }
    }

    fn greeting(self, name: &str, arabic: bool) -> String {
        if arabic {
            match self {
                TimeOfDay::Morning => format!("صباح الخير، {}! ☀", name),
                TimeOfDay::Day => format!("أهلاً بك، {}! 🌊", name),
                TimeOfDay::Sunset => format!("مساء الخير، {}! 🌅", name),
                TimeOfDay::Night => format!("ليلة هادئة، {}! 🌙", name),
            }
        } else {
            match self {
                TimeOfDay::Morning => format!("Good morning, {}! ☀", name),
                TimeOfDay::Day => format!("Good afternoon, {}! 🌊", name),
                TimeOfDay::Sunset => format!("Good evening, {}! 🌅", name),
                TimeOfDay::Night => format!("Calm night, {}! 🌙", name),
            }
        }
    }
}

fn user_has_pin(username: &str) -> bool {
    Path::new(&format!("/var/lib/gulf-os/pins/{}.enabled", username)).exists()
}

fn is_valid_pin(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

fn make_icon_label_button(icon_name: &str, label_text: &str) -> (Button, Label) {
    let content = GtkBox::new(Orientation::Horizontal, 6);
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(14);
    icon.add_css_class("btn-icon");

    let label = Label::new(Some(label_text));
    content.append(&icon);
    content.append(&label);

    let btn = Button::new();
    btn.set_child(Some(&content));
    (btn, label)
}

fn make_circle_power_button(icon_name: &str, tooltip: &str, danger: bool) -> Button {
    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(18);
    icon.add_css_class("btn-icon");

    let btn = Button::new();
    btn.set_child(Some(&icon));
    btn.add_css_class("power-circle-btn");
    if danger {
        btn.add_css_class("power-danger-btn");
    }
    btn.set_tooltip_text(Some(tooltip));
    btn
}

fn get_login_users() -> Vec<(String, String)> {
    let mut users = Vec::new();
    if let Ok(content) = fs::read_to_string("/etc/passwd") {
        for line in content.lines() {
            let parts: Vec<&str> = line.split(':').collect();
            if parts.len() >= 7 {
                let username = parts[0];
                let uid: u32 = parts[2].parse().unwrap_or(0);
                let gecos = parts[4].split(',').next().unwrap_or("").trim();
                let shell = parts[6];
                if uid >= 1000
                    && uid < 65534
                    && !shell.ends_with("nologin")
                    && !shell.ends_with("false")
                {
                    let display = if gecos.is_empty() {
                        username.to_string()
                    } else {
                        gecos.to_string()
                    };
                    users.push((username.to_string(), display));
                }
            }
        }
    }
    if users.is_empty() {
        users.push(("gulf".to_string(), "Gulf".to_string()));
    }
    users
}

fn authenticate_and_start(username: String, secret: String, mode: AuthMode) -> Result<(), String> {
    let sock_path =
        env::var("GREETD_SOCK").map_err(|_| "GREETD_SOCK not found (preview mode)".to_string())?;
    let mut stream = UnixStream::connect(&sock_path).map_err(|e| format!("Socket error: {}", e))?;

    Request::CreateSession { username }
        .write_to(&mut stream)
        .map_err(|e| format!("Session error: {}", e))?;

    let mut starting = false;
    loop {
        let response = Response::read_from(&mut stream).map_err(|e| format!("IPC error: {}", e))?;

        match response {
            Response::AuthMessage {
                auth_message_type,
                auth_message: _,
            } => {
                let resp_text = match auth_message_type {
                    AuthMessageType::Secret | AuthMessageType::Visible => Some(secret.clone()),
                    AuthMessageType::Info | AuthMessageType::Error => None,
                };
                Request::PostAuthMessageResponse {
                    response: resp_text,
                }
                .write_to(&mut stream)
                .map_err(|e| format!("Auth error: {}", e))?;
            }
            Response::Success => {
                if starting {
                    return Ok(());
                }
                starting = true;
                Request::StartSession {
                    cmd: vec!["/usr/bin/gulf-session".to_string()],
                    env: vec![],
                }
                .write_to(&mut stream)
                .map_err(|e| format!("Launch error: {}", e))?;
            }
            Response::Error { description, .. } => {
                let _ = Request::CancelSession.write_to(&mut stream);
                return Err(if description.is_empty() {
                    match mode {
                        AuthMode::Pin => "Incorrect PIN".to_string(),
                        AuthMode::Password => "Incorrect password".to_string(),
                    }
                } else {
                    description
                });
            }
        }
    }
}

fn current_hour_and_doy() -> (i32, i32) {
    glib::DateTime::now_local()
        .map(|dt| (dt.hour(), dt.day_of_year()))
        .unwrap_or((12, 1))
}

fn format_tasks_counter(pending: Option<usize>, arabic: bool) -> String {
    match (pending, arabic) {
        (Some(0), false) => "All caught up today ✓".to_string(),
        (Some(1), false) => "1 task waiting today".to_string(),
        (Some(n), false) => format!("{} tasks waiting today", n),
        (None, false) => "Ready for a fresh day".to_string(),
        (Some(0), true) => "لا مهام معلّقة اليوم ✓".to_string(),
        (Some(1), true) => "مهمة واحدة بانتظارك اليوم".to_string(),
        (Some(2), true) => "مهمتان بانتظارك اليوم".to_string(),
        (Some(n), true) => format!("{} مهام بانتظارك اليوم", n),
        (None, true) => "مستعد ليوم جديد".to_string(),
    }
}

fn build_ui(app: &Application) {
    let provider = CssProvider::new();
    provider.load_from_string(STYLE_CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    // Load reboot-safe synced display state from /var/lib/gulf-os/greeter-state/
    let companion_cfg: Rc<CompanionDisplayConfig> = Rc::new(state::load_companion_config());
    let entry_modes: Rc<Vec<EntryMode>> = Rc::new(state::load_entry_modes());
    let pending_tasks: Option<usize> = state::load_pending_tasks_count();

    let users = Rc::new(get_login_users());
    let user_idx = Rc::new(Cell::new(0usize));
    let auth_mode = Rc::new(Cell::new(AuthMode::Password));
    let is_busy = Rc::new(Cell::new(false));
    let is_arabic = Rc::new(Cell::new(false));
    let weather_cache: Rc<RefCell<Option<WeatherData>>> = Rc::new(RefCell::new(None));

    // Gatekeeper companion animation state
    let gk_mood = Rc::new(Cell::new(GatekeeperMood::Idle));
    let gk_tick = Rc::new(Cell::new(0u64));
    let gk_cover = Rc::new(Cell::new(0.0_f64));
    let gk_shake = Rc::new(Cell::new(0u32));
    let error_gen = Rc::new(Cell::new(0u64));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Gulf OS Login")
        .decorated(false)
        .build();
    window.add_css_class("gulf-window");

    let overlay = Overlay::new();

    // Full-screen blurred Gulf coastal wallpaper, fallback to warm teal-to-sand gradient
    if let Some(wp_path) = state::find_wallpaper_path() {
        let pic = Picture::for_filename(&wp_path);
        pic.set_content_fit(ContentFit::Cover);
        pic.set_hexpand(true);
        pic.set_vexpand(true);
        pic.add_css_class("bg-wallpaper");
        overlay.set_child(Some(&pic));
    } else {
        let bg = GtkBox::new(Orientation::Vertical, 0);
        bg.set_hexpand(true);
        bg.set_vexpand(true);
        bg.add_css_class("bg-fallback");
        overlay.set_child(Some(&bg));
    }

    // Root container with subtle time-of-day ambient tinting
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.add_css_class("gulf-scrim");

    // ========================================================================
    // 3-Column Balanced Frosted-Glass Main Area (CenterBox guarantees symmetry)
    // ========================================================================
    let columns = CenterBox::new();
    columns.set_hexpand(true);
    columns.set_vexpand(true);
    columns.set_margin_start(36);
    columns.set_margin_end(36);
    columns.set_margin_top(20);
    columns.set_margin_bottom(12);

    // ------------------------------------------------------------------------
    // LEFT COLUMN: Privacy-Safe Ambient Gulf Strip (~240px frosted card)
    // ------------------------------------------------------------------------
    let left_card = GtkBox::new(Orientation::Vertical, 12);
    left_card.add_css_class("frosted-card");
    left_card.set_width_request(240);
    left_card.set_valign(Align::Center);

    let ambient_header = Label::new(Some("GULF AMBIENT"));
    ambient_header.add_css_class("card-kicker");
    ambient_header.set_halign(Align::Start);

    // Weather row
    let weather_row = GtkBox::new(Orientation::Horizontal, 10);
    weather_row.set_valign(Align::Center);

    let weather_glyph = Label::new(Some("⛅"));
    weather_glyph.add_css_class("weather-glyph");

    let weather_col = GtkBox::new(Orientation::Vertical, 1);
    weather_col.set_hexpand(true);

    let weather_temp = Label::new(Some("Manama • --°C"));
    weather_temp.add_css_class("weather-temp");
    weather_temp.set_halign(Align::Start);

    let weather_cond = Label::new(Some("Offline"));
    weather_cond.add_css_class("weather-cond");
    weather_cond.set_halign(Align::Start);

    weather_col.append(&weather_temp);
    weather_col.append(&weather_cond);
    weather_row.append(&weather_glyph);
    weather_row.append(&weather_col);

    let left_sep1 = Separator::new(Orientation::Horizontal);
    left_sep1.add_css_class("card-sep");

    // Privacy-safe task counter (count ONLY from meta.json)
    let tasks_row = GtkBox::new(Orientation::Horizontal, 8);
    tasks_row.set_valign(Align::Center);

    let tasks_dot = Label::new(Some("✦"));
    tasks_dot.add_css_class("accent-emerald");

    let tasks_lbl = Label::new(Some(&format_tasks_counter(pending_tasks, false)));
    tasks_lbl.add_css_class("ambient-tasks-label");
    tasks_lbl.set_halign(Align::Start);
    tasks_lbl.set_xalign(0.0);
    tasks_lbl.set_wrap(true);
    tasks_lbl.set_max_width_chars(24);

    tasks_row.append(&tasks_dot);
    tasks_row.append(&tasks_lbl);

    let left_sep2 = Separator::new(Orientation::Horizontal);
    left_sep2.add_css_class("card-sep");

    // 1-line daily tip tailored to companion.education
    let tip_box = GtkBox::new(Orientation::Vertical, 4);
    let (_, init_doy) = current_hour_and_doy();
    let (init_role, init_tip) = state::daily_tip(&companion_cfg.education, init_doy, false);

    let tip_role_lbl = Label::new(Some(&format!("✦ {}", init_role)));
    tip_role_lbl.add_css_class("tip-role-badge");
    tip_role_lbl.set_halign(Align::Start);

    let tip_text_lbl = Label::new(Some(init_tip));
    tip_text_lbl.add_css_class("tip-text");
    tip_text_lbl.set_halign(Align::Start);
    tip_text_lbl.set_xalign(0.0);
    tip_text_lbl.set_wrap(true);
    tip_text_lbl.set_wrap_mode(pango::WrapMode::WordChar);
    tip_text_lbl.set_max_width_chars(26);

    tip_box.append(&tip_role_lbl);
    tip_box.append(&tip_text_lbl);

    left_card.append(&ambient_header);
    left_card.append(&weather_row);
    left_card.append(&left_sep1);
    left_card.append(&tasks_row);
    left_card.append(&left_sep2);
    left_card.append(&tip_box);

    // ------------------------------------------------------------------------
    // CENTER COLUMN: Clock + Avatar + Interactive Gatekeeper + PIN/Password
    // ------------------------------------------------------------------------
    let center_col = GtkBox::new(Orientation::Vertical, 10);
    center_col.set_halign(Align::Center);
    center_col.set_valign(Align::Center);

    // Clock & Date
    let clock_box = GtkBox::new(Orientation::Vertical, 2);
    clock_box.set_halign(Align::Center);
    clock_box.set_margin_bottom(6);

    let time_label = Label::new(Some("00:00"));
    time_label.add_css_class("clock-time");

    let date_label = Label::new(Some(""));
    date_label.add_css_class("clock-date");

    clock_box.append(&time_label);
    clock_box.append(&date_label);

    // Identity: Avatar with subtle gold border + Username
    let avatar_btn = Button::new();
    avatar_btn.set_halign(Align::Center);
    avatar_btn.add_css_class("avatar-ring");
    let avatar_label = Label::new(Some(
        &users[0]
            .1
            .chars()
            .next()
            .unwrap_or('G')
            .to_uppercase()
            .to_string(),
    ));
    avatar_label.add_css_class("avatar-initial");
    avatar_btn.set_child(Some(&avatar_label));
    if users.len() > 1 {
        avatar_btn.set_tooltip_text(Some("Click to switch user"));
    }

    let username_label = Label::new(Some(&users[0].1));
    username_label.add_css_class("user-name");

    // Interactive 2D Cairo Gatekeeper Companion + Speech Bubble
    let gatekeeper_row = GtkBox::new(Orientation::Horizontal, 10);
    gatekeeper_row.set_halign(Align::Center);
    gatekeeper_row.set_valign(Align::Center);
    gatekeeper_row.set_margin_top(2);
    gatekeeper_row.set_margin_bottom(2);

    let companion_area = DrawingArea::new();
    companion_area.set_content_width(86);
    companion_area.set_content_height(92);
    {
        let cfg_c = companion_cfg.clone();
        let tick_c = gk_tick.clone();
        let mood_c = gk_mood.clone();
        let cover_c = gk_cover.clone();
        let shake_c = gk_shake.clone();
        companion_area.set_draw_func(move |_, cr, w, h| {
            let frame = GatekeeperFrame {
                tick: tick_c.get(),
                mood: mood_c.get(),
                cover_progress: cover_c.get(),
                shake_ticks: shake_c.get(),
            };
            companion::draw_gatekeeper(cr, w as f64, h as f64, &cfg_c, frame);
        });
    }

    let bubble_col = GtkBox::new(Orientation::Vertical, 2);
    bubble_col.set_valign(Align::Center);
    bubble_col.add_css_class("gatekeeper-bubble");

    let comp_name_lbl = Label::new(Some(&format!("✦ {}", companion_cfg.display_name())));
    comp_name_lbl.add_css_class("gatekeeper-name");
    comp_name_lbl.set_halign(Align::Start);

    let (init_hour, _) = current_hour_and_doy();
    let bubble_text = Label::new(Some(
        &TimeOfDay::from_hour(init_hour).greeting(&users[0].1, false),
    ));
    bubble_text.add_css_class("gatekeeper-speech");
    bubble_text.set_halign(Align::Start);
    bubble_text.set_xalign(0.0);
    bubble_text.set_wrap(true);
    bubble_text.set_max_width_chars(24);

    bubble_col.append(&comp_name_lbl);
    bubble_col.append(&bubble_text);

    gatekeeper_row.append(&companion_area);
    gatekeeper_row.append(&bubble_col);

    // Frosted-Glass Input Pill (Lock icon + Masked PasswordEntry + Submit button)
    let pill_box = GtkBox::new(Orientation::Horizontal, 8);
    pill_box.set_halign(Align::Center);
    pill_box.add_css_class("glass-pill");

    let lock_icon = Image::from_icon_name("system-lock-screen-symbolic");
    lock_icon.set_pixel_size(16);
    lock_icon.add_css_class("lock-icon");
    lock_icon.set_margin_start(6);

    let password_entry = PasswordEntry::new();
    password_entry.set_show_peek_icon(true);
    password_entry.set_placeholder_text(Some("Enter password"));
    password_entry.set_hexpand(true);
    password_entry.add_css_class("gulf-password-input");

    let submit_btn = Button::from_icon_name("go-next-symbolic");
    submit_btn.add_css_class("submit-btn");
    submit_btn.set_tooltip_text(Some("Unlock"));

    pill_box.append(&lock_icon);
    pill_box.append(&password_entry);
    pill_box.append(&submit_btn);

    // Subtle segmented toggle underneath: PIN | Password
    let switcher_box = GtkBox::new(Orientation::Horizontal, 4);
    switcher_box.set_halign(Align::Center);
    switcher_box.add_css_class("mode-switcher");

    let (pin_mode_btn, pin_mode_lbl) = make_icon_label_button("input-dialpad-symbolic", "PIN");
    pin_mode_btn.add_css_class("mode-btn");

    let (pass_mode_btn, pass_mode_lbl) =
        make_icon_label_button("dialog-password-symbolic", "Password");
    pass_mode_btn.add_css_class("mode-btn");

    switcher_box.append(&pin_mode_btn);
    switcher_box.append(&pass_mode_btn);

    let status_label = Label::new(Some(""));
    status_label.add_css_class("status-label");

    center_col.append(&clock_box);
    center_col.append(&avatar_btn);
    center_col.append(&username_label);
    center_col.append(&gatekeeper_row);
    center_col.append(&pill_box);
    center_col.append(&switcher_box);
    center_col.append(&status_label);

    // ------------------------------------------------------------------------
    // RIGHT COLUMN: Customizable Entry Mode Selector + Quick Capture (~240px)
    // ------------------------------------------------------------------------
    let right_card = GtkBox::new(Orientation::Vertical, 10);
    right_card.add_css_class("frosted-card");
    right_card.set_width_request(240);
    right_card.set_valign(Align::Center);

    let modes_header_row = GtkBox::new(Orientation::Horizontal, 6);
    modes_header_row.set_valign(Align::Center);

    let modes_kicker = Label::new(Some("ENTRY MODE"));
    modes_kicker.add_css_class("card-kicker");
    modes_kicker.set_halign(Align::Start);
    modes_kicker.set_hexpand(true);

    let modes_sub = Label::new(Some("On login"));
    modes_sub.add_css_class("card-sub-badge");
    modes_sub.set_halign(Align::End);

    modes_header_row.append(&modes_kicker);
    modes_header_row.append(&modes_sub);

    let modes_list_box = GtkBox::new(Orientation::Vertical, 6);
    let mut mode_buttons: Vec<(String, Button)> = Vec::new();

    for (i, mode) in entry_modes.iter().enumerate() {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_valign(Align::Center);

        let icon_lbl = Label::new(Some(if mode.icon.trim().is_empty() {
            "🌊"
        } else {
            mode.icon.trim()
        }));
        icon_lbl.add_css_class("entry-mode-icon");

        let name_lbl = Label::new(Some(&mode.name));
        name_lbl.add_css_class("entry-mode-name");
        name_lbl.set_halign(Align::Start);
        name_lbl.set_xalign(0.0);
        name_lbl.set_hexpand(true);
        name_lbl.set_ellipsize(pango::EllipsizeMode::End);

        row.append(&icon_lbl);
        row.append(&name_lbl);

        // Compact optional tags for DND / focus timer
        let mut tags = Vec::new();
        if mode.dnd {
            tags.push("DND".to_string());
        }
        if mode.focus_timer_mins > 0 {
            tags.push(format!("{}m", mode.focus_timer_mins));
        }
        if !tags.is_empty() {
            let tag_lbl = Label::new(Some(&tags.join(" · ")));
            tag_lbl.add_css_class("entry-mode-meta");
            row.append(&tag_lbl);
        }

        let btn = Button::new();
        btn.add_css_class("entry-mode-pill");
        if i == 0 {
            btn.add_css_class("active");
        }
        btn.set_child(Some(&row));

        modes_list_box.append(&btn);
        mode_buttons.push((mode.id.clone(), btn));
    }

    let mode_btns_rc = Rc::new(mode_buttons);
    for (mode_id, btn) in mode_btns_rc.iter() {
        let id_c = mode_id.clone();
        let all_btns = mode_btns_rc.clone();
        btn.connect_clicked(move |_| {
            for (other_id, other_btn) in all_btns.iter() {
                if other_id == &id_c {
                    other_btn.add_css_class("active");
                } else {
                    other_btn.remove_css_class("active");
                }
            }
            state::write_entry_mode(&id_c);
        });
    }

    let right_sep = Separator::new(Orientation::Horizontal);
    right_sep.add_css_class("card-sep");

    // Compact "✎ Quick Note" toggle button + expandable frosted input
    let quick_note_toggle = Button::with_label("✎ Quick Note");
    quick_note_toggle.add_css_class("quick-note-toggle");
    quick_note_toggle.set_halign(Align::Fill);

    let quick_note_revealer = Revealer::new();
    quick_note_revealer.set_transition_type(RevealerTransitionType::SlideDown);
    quick_note_revealer.set_transition_duration(180);
    quick_note_revealer.set_reveal_child(false);

    let quick_note_box = GtkBox::new(Orientation::Vertical, 6);
    quick_note_box.set_margin_top(4);

    let quick_note_entry = Entry::new();
    quick_note_entry.add_css_class("quick-note-entry");
    quick_note_entry.set_placeholder_text(Some("Capture a quick task..."));

    let quick_note_feedback = Label::new(Some(""));
    quick_note_feedback.add_css_class("quick-note-feedback");
    quick_note_feedback.set_halign(Align::Start);
    quick_note_feedback.set_visible(false);

    quick_note_box.append(&quick_note_entry);
    quick_note_box.append(&quick_note_feedback);
    quick_note_revealer.set_child(Some(&quick_note_box));

    {
        let rev = quick_note_revealer.clone();
        let entry_c = quick_note_entry.clone();
        quick_note_toggle.connect_clicked(move |_| {
            let next = !rev.reveals_child();
            rev.set_reveal_child(next);
            if next {
                entry_c.grab_focus();
            }
        });
    }

    let note_feedback_gen = Rc::new(Cell::new(0u64));
    {
        let fb_lbl = quick_note_feedback.clone();
        let fb_gen = note_feedback_gen.clone();
        let ar_c = is_arabic.clone();
        quick_note_entry.connect_activate(move |entry| {
            let text = entry.text().trim().to_string();
            if text.is_empty() {
                return;
            }
            if state::append_quick_note(&text) {
                entry.set_text("");
                let next_gen = fb_gen.get().wrapping_add(1);
                fb_gen.set(next_gen);
                fb_lbl.set_text(if ar_c.get() {
                    "تم الحفظ في المهام ✓"
                } else {
                    "Saved to Tasks ✓"
                });
                fb_lbl.set_visible(true);

                let fb_hide = fb_lbl.clone();
                let gen_hide = fb_gen.clone();
                glib::timeout_add_local_once(Duration::from_millis(2400), move || {
                    if gen_hide.get() == next_gen {
                        fb_hide.set_visible(false);
                    }
                });
            }
        });
    }

    let modes_scroll = ScrolledWindow::new();
    modes_scroll.set_hscrollbar_policy(PolicyType::Never);
    modes_scroll.set_vscrollbar_policy(PolicyType::Automatic);
    modes_scroll.set_propagate_natural_height(true);
    modes_scroll.set_max_content_height(210);
    modes_scroll.set_child(Some(&modes_list_box));

    right_card.append(&modes_header_row);
    right_card.append(&modes_scroll);
    right_card.append(&right_sep);
    right_card.append(&quick_note_toggle);
    right_card.append(&quick_note_revealer);

    columns.set_start_widget(Some(&left_card));
    columns.set_center_widget(Some(&center_col));
    columns.set_end_widget(Some(&right_card));

    // ========================================================================
    // BOTTOM BAR: 3 Circular Power Buttons (Left) + Compact Status Pill (Right)
    // ========================================================================
    let bottom_bar = CenterBox::new();
    bottom_bar.set_margin_start(28);
    bottom_bar.set_margin_end(28);
    bottom_bar.set_margin_bottom(22);

    // Bottom-left: Shutdown, Reboot, Suspend
    let power_box = GtkBox::new(Orientation::Horizontal, 10);
    power_box.set_valign(Align::Center);

    let shutdown_btn = make_circle_power_button("system-shutdown-symbolic", "Shutdown", true);
    shutdown_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("poweroff").spawn();
    });

    let reboot_btn = make_circle_power_button("system-reboot-symbolic", "Reboot", false);
    reboot_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("reboot").spawn();
    });

    let suspend_btn = make_circle_power_button("weather-clear-night-symbolic", "Suspend", false);
    suspend_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("suspend").spawn();
    });

    power_box.append(&shutdown_btn);
    power_box.append(&reboot_btn);
    power_box.append(&suspend_btn);

    // Bottom-center: Subtle Gulf OS wordmark
    let brand_label = Label::new(Some("GULF OS"));
    brand_label.add_css_class("brand-badge");

    // Bottom-right: Compact frosted status pill (Network, Battery %, EN/AR, HH:MM)
    let status_pill = GtkBox::new(Orientation::Horizontal, 10);
    status_pill.add_css_class("status-pill");
    status_pill.set_valign(Align::Center);

    let net_icon = Image::from_icon_name(state::read_network_kind().icon_name());
    net_icon.set_pixel_size(15);
    net_icon.add_css_class("status-icon");

    let battery_box = GtkBox::new(Orientation::Horizontal, 4);
    battery_box.set_valign(Align::Center);
    let bat_icon = Image::from_icon_name("battery-level-100-symbolic");
    bat_icon.set_pixel_size(15);
    bat_icon.add_css_class("status-icon");
    let bat_label = Label::new(Some(""));
    bat_label.add_css_class("status-text");
    battery_box.append(&bat_icon);
    battery_box.append(&bat_label);

    let lang_btn = Button::with_label("EN");
    lang_btn.add_css_class("lang-switch-btn");
    lang_btn.set_tooltip_text(Some("Switch display language (EN / AR)"));

    let pill_time_label = Label::new(Some("00:00"));
    pill_time_label.add_css_class("status-time");

    status_pill.append(&net_icon);
    status_pill.append(&battery_box);
    status_pill.append(&lang_btn);
    status_pill.append(&pill_time_label);

    bottom_bar.set_start_widget(Some(&power_box));
    bottom_bar.set_center_widget(Some(&brand_label));
    bottom_bar.set_end_widget(Some(&status_pill));

    root.append(&columns);
    root.append(&bottom_bar);
    overlay.add_overlay(&root);
    window.set_child(Some(&overlay));

    // ========================================================================
    // Helpers for Companion Greeting, Localization, Weather, Clock & Status
    // ========================================================================
    let refresh_idle_greeting: Rc<dyn Fn()> = {
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let ar_c = is_arabic.clone();
        let bubble_c = bubble_text.clone();
        let bubble_box_c = bubble_col.clone();
        Rc::new(move || {
            let (hour, _) = current_hour_and_doy();
            let display = &users_c[idx_c.get()].1;
            bubble_box_c.remove_css_class("bubble-error");
            bubble_box_c.remove_css_class("bubble-success");
            bubble_c.set_text(&TimeOfDay::from_hour(hour).greeting(display, ar_c.get()));
        })
    };

    let refresh_weather_labels: Rc<dyn Fn()> = {
        let cache_c = weather_cache.clone();
        let ar_c = is_arabic.clone();
        let glyph_c = weather_glyph.clone();
        let temp_c = weather_temp.clone();
        let cond_c = weather_cond.clone();
        Rc::new(move || {
            let ar = ar_c.get();
            let city = if ar { "المنامة" } else { "Manama" };
            if let Some(ref w) = *cache_c.borrow() {
                let (glyph, cond) = state::weather_code_info(w.weather_code, w.is_day, ar);
                glyph_c.set_text(glyph);
                temp_c.set_text(&format!("{} • {}°C", city, w.temp_c.round() as i32));
                cond_c.set_text(cond);
            } else {
                glyph_c.set_text("☁");
                temp_c.set_text(&format!("{} • --°C", city));
                cond_c.set_text(if ar { "غير متصل" } else { "Offline" });
            }
        })
    };

    // Fetch Manama weather once on a lightweight std::thread (NO tokio)
    {
        let (tx, rx) = mpsc::channel::<Option<WeatherData>>();
        thread::spawn(move || {
            let _ = tx.send(state::fetch_manama_weather());
        });

        let cache_c = weather_cache.clone();
        let refresh_w = refresh_weather_labels.clone();
        glib::timeout_add_local(Duration::from_millis(120), move || match rx.try_recv() {
            Ok(data) => {
                *cache_c.borrow_mut() = data;
                refresh_w();
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        });
    }

    // Clock, date, and subtle time-of-day ambient tinting
    let update_clock = {
        let t_lbl = time_label.clone();
        let d_lbl = date_label.clone();
        let pt_lbl = pill_time_label.clone();
        let root_c = root.clone();
        move || {
            if let Ok(now) = glib::DateTime::now_local() {
                if let Ok(t) = now.format("%H:%M") {
                    t_lbl.set_text(&t);
                    pt_lbl.set_text(&t);
                }
                if let Ok(d) = now.format("%A, %d %B") {
                    d_lbl.set_text(&d);
                }
                let tod = TimeOfDay::from_hour(now.hour());
                for cls in ["tint-morning", "tint-day", "tint-sunset", "tint-night"] {
                    root_c.remove_css_class(cls);
                }
                root_c.add_css_class(tod.css_class());
            }
            glib::ControlFlow::Continue
        }
    };
    let _ = update_clock();
    glib::timeout_add_seconds_local(1, update_clock);

    // Lightweight /sys network + battery refresh every 5 seconds
    let update_sys_status = {
        let n_icon = net_icon.clone();
        let b_box = battery_box.clone();
        let b_icon = bat_icon.clone();
        let b_lbl = bat_label.clone();
        move || {
            n_icon.set_icon_name(Some(state::read_network_kind().icon_name()));
            if let Some(bat) = state::read_battery_info() {
                b_box.set_visible(true);
                b_icon.set_icon_name(Some(bat.icon_name()));
                b_lbl.set_text(&format!("{}%", bat.capacity));
            } else {
                b_box.set_visible(false);
            }
            glib::ControlFlow::Continue
        }
    };
    let _ = update_sys_status();
    glib::timeout_add_seconds_local(5, update_sys_status);

    // Smooth ~16 FPS (60ms) Gatekeeper companion animation ticker
    {
        let area = companion_area.clone();
        let tick_c = gk_tick.clone();
        let mood_c = gk_mood.clone();
        let cover_c = gk_cover.clone();
        let shake_c = gk_shake.clone();
        glib::timeout_add_local(Duration::from_millis(60), move || {
            tick_c.set(tick_c.get().wrapping_add(1));

            let target_cover = if mood_c.get() == GatekeeperMood::CoveringEyes {
                1.0
            } else {
                0.0
            };
            let cur_cover = cover_c.get();
            if (cur_cover - target_cover).abs() > 0.01 {
                let next = cur_cover + (target_cover - cur_cover) * 0.34;
                cover_c.set(next.clamp(0.0, 1.0));
            } else {
                cover_c.set(target_cover);
            }

            let cur_shake = shake_c.get();
            if cur_shake > 0 {
                shake_c.set(cur_shake - 1);
            }

            area.queue_draw();
            glib::ControlFlow::Continue
        });
    }

    // Privacy Reaction: cover companion's eyes whenever typing in PIN/Password!
    {
        let mood_c = gk_mood.clone();
        let busy_c = is_busy.clone();
        let ar_c = is_arabic.clone();
        let bubble_c = bubble_text.clone();
        let bubble_box_c = bubble_col.clone();
        let refresh_greet = refresh_idle_greeting.clone();
        password_entry.connect_changed(move |entry| {
            if busy_c.get() || mood_c.get() == GatekeeperMood::Success {
                return;
            }
            if !entry.text().is_empty() {
                if mood_c.get() != GatekeeperMood::CoveringEyes {
                    mood_c.set(GatekeeperMood::CoveringEyes);
                    bubble_box_c.remove_css_class("bubble-error");
                    bubble_box_c.remove_css_class("bubble-success");
                    bubble_c.set_text(if ar_c.get() {
                        "لا أنظر! 🙈"
                    } else {
                        "Not peeking! 🙈"
                    });
                }
            } else if mood_c.get() == GatekeeperMood::CoveringEyes {
                mood_c.set(GatekeeperMood::Idle);
                refresh_greet();
            }
        });
    }

    // Shared PIN / Password mode switcher logic
    let apply_mode: Rc<dyn Fn(AuthMode)> = {
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let mode_c = auth_mode.clone();
        let ar_c = is_arabic.clone();
        let pass_btn_c = pass_mode_btn.clone();
        let pin_btn_c = pin_mode_btn.clone();
        let pill_c = pill_box.clone();
        let entry_c = password_entry.clone();
        let status_c = status_label.clone();

        Rc::new(move |mode: AuthMode| {
            mode_c.set(mode);
            entry_c.set_text("");
            status_c.remove_css_class("error-text");
            status_c.remove_css_class("success-text");
            status_c.remove_css_class("hint-text");

            let ar = ar_c.get();
            match mode {
                AuthMode::Password => {
                    pass_btn_c.add_css_class("mode-btn-active");
                    pin_btn_c.remove_css_class("mode-btn-active");
                    pill_c.remove_css_class("pin-mode");
                    entry_c.remove_css_class("pin-input");
                    entry_c.set_show_peek_icon(true);
                    entry_c.set_placeholder_text(Some(if ar {
                        "أدخل كلمة المرور"
                    } else {
                        "Enter password"
                    }));
                    status_c.set_text("");
                }
                AuthMode::Pin => {
                    pin_btn_c.add_css_class("mode-btn-active");
                    pass_btn_c.remove_css_class("mode-btn-active");
                    pill_c.add_css_class("pin-mode");
                    entry_c.add_css_class("pin-input");
                    entry_c.set_show_peek_icon(false);
                    entry_c.set_placeholder_text(Some(if ar {
                        "أدخل رمز PIN"
                    } else {
                        "Enter PIN"
                    }));

                    let username = &users_c[idx_c.get()].0;
                    if user_has_pin(username) {
                        status_c.set_text("");
                    } else {
                        status_c.add_css_class("hint-text");
                        status_c.set_text(if ar { PIN_HINT_AR } else { PIN_HINT_EN });
                    }
                }
            }

            entry_c.grab_focus();
        })
    };

    // EN / AR RTL-First layout switcher in bottom-right status pill
    {
        let ar_c = is_arabic.clone();
        let win_c = window.clone();
        let lang_b = lang_btn.clone();
        let amb_h = ambient_header.clone();
        let t_lbl = tasks_lbl.clone();
        let tip_r = tip_role_lbl.clone();
        let tip_t = tip_text_lbl.clone();
        let m_kicker = modes_kicker.clone();
        let m_sub = modes_sub.clone();
        let qn_btn = quick_note_toggle.clone();
        let qn_entry = quick_note_entry.clone();
        let pin_l = pin_mode_lbl.clone();
        let pass_l = pass_mode_lbl.clone();
        let comp_edu = companion_cfg.education.clone();
        let mode_c = auth_mode.clone();
        let apply_c = apply_mode.clone();
        let refresh_w = refresh_weather_labels.clone();
        let refresh_g = refresh_idle_greeting.clone();
        let mood_c = gk_mood.clone();

        lang_btn.connect_clicked(move |_| {
            let next_ar = !ar_c.get();
            ar_c.set(next_ar);

            win_c.set_direction(if next_ar {
                TextDirection::Rtl
            } else {
                TextDirection::Ltr
            });
            lang_b.set_label(if next_ar { "AR" } else { "EN" });

            amb_h.set_text(if next_ar {
                "أجواء الخليج"
            } else {
                "GULF AMBIENT"
            });
            t_lbl.set_text(&format_tasks_counter(pending_tasks, next_ar));

            let (_, doy) = current_hour_and_doy();
            let (role, tip) = state::daily_tip(&comp_edu, doy, next_ar);
            tip_r.set_text(&format!("✦ {}", role));
            tip_t.set_text(tip);

            m_kicker.set_text(if next_ar {
                "وضع الدخول"
            } else {
                "ENTRY MODE"
            });
            m_sub.set_text(if next_ar {
                "عند الدخول"
            } else {
                "On login"
            });
            qn_btn.set_label(if next_ar {
                "✎ ملاحظة سريعة"
            } else {
                "✎ Quick Note"
            });
            qn_entry.set_placeholder_text(Some(if next_ar {
                "اكتب مهمة سريعة..."
            } else {
                "Capture a quick task..."
            }));
            pin_l.set_text(if next_ar { "رمز PIN" } else { "PIN" });
            pass_l.set_text(if next_ar {
                "كلمة المرور"
            } else {
                "Password"
            });

            refresh_w();
            if mood_c.get() == GatekeeperMood::Idle {
                refresh_g();
            }
            apply_c(mode_c.get());
        });
    }

    // Wire mode switcher buttons
    {
        let apply = apply_mode.clone();
        let busy_c = is_busy.clone();
        pass_mode_btn.connect_clicked(move |_| {
            if !busy_c.get() {
                apply(AuthMode::Password);
            }
        });
    }
    {
        let apply = apply_mode.clone();
        let busy_c = is_busy.clone();
        pin_mode_btn.connect_clicked(move |_| {
            if !busy_c.get() {
                apply(AuthMode::Pin);
            }
        });
    }

    // Cycle login users when clicking avatar (if multiple users exist)
    {
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let busy_c = is_busy.clone();
        let av_lbl = avatar_label.clone();
        let un_lbl = username_label.clone();
        let apply = apply_mode.clone();
        let refresh_g = refresh_idle_greeting.clone();
        avatar_btn.connect_clicked(move |_| {
            if !busy_c.get() && users_c.len() > 1 {
                let next = (idx_c.get() + 1) % users_c.len();
                idx_c.set(next);
                let (username, display) = &users_c[next];
                un_lbl.set_text(display);
                av_lbl.set_text(
                    &display
                        .chars()
                        .next()
                        .unwrap_or('G')
                        .to_uppercase()
                        .to_string(),
                );
                let next_mode = if user_has_pin(username) {
                    AuthMode::Pin
                } else {
                    AuthMode::Password
                };
                refresh_g();
                apply(next_mode);
            }
        });
    }

    // Authentication & Gatekeeper Feedback (intact greetd IPC flow, zero PAM modifications)
    let trigger_login: Rc<dyn Fn()> = {
        let app_c = app.clone();
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let mode_c = auth_mode.clone();
        let busy_c = is_busy.clone();
        let ar_c = is_arabic.clone();
        let entry_c = password_entry.clone();
        let btn_c = submit_btn.clone();
        let pass_btn_c = pass_mode_btn.clone();
        let pin_btn_c = pin_mode_btn.clone();
        let status_c = status_label.clone();
        let root_c = root.clone();
        let mood_c = gk_mood.clone();
        let shake_c = gk_shake.clone();
        let err_gen_c = error_gen.clone();
        let bubble_c = bubble_text.clone();
        let bubble_box_c = bubble_col.clone();
        let refresh_greet = refresh_idle_greeting.clone();

        Rc::new(move || {
            if busy_c.get() {
                return;
            }

            let mode = mode_c.get();
            let ar = ar_c.get();
            let secret = entry_c.text().to_string();
            let username = users_c[idx_c.get()].0.clone();

            if secret.is_empty() {
                status_c.remove_css_class("success-text");
                status_c.remove_css_class("hint-text");
                status_c.add_css_class("error-text");
                status_c.set_text(match (mode, ar) {
                    (AuthMode::Pin, false) => "Please enter your PIN",
                    (AuthMode::Password, false) => "Please enter your password",
                    (AuthMode::Pin, true) => "يرجى إدخال رمز PIN",
                    (AuthMode::Password, true) => "يرجى إدخال كلمة المرور",
                });
                entry_c.grab_focus();
                return;
            }

            if mode == AuthMode::Pin {
                if !is_valid_pin(&secret) {
                    status_c.remove_css_class("success-text");
                    status_c.remove_css_class("hint-text");
                    status_c.add_css_class("error-text");
                    status_c.set_text(if ar {
                        "يجب أن يكون رمز PIN من 4 إلى 8 أرقام"
                    } else {
                        "PIN must be 4–8 digits"
                    });
                    entry_c.grab_focus();
                    return;
                }
                if !user_has_pin(&username) {
                    status_c.remove_css_class("success-text");
                    status_c.remove_css_class("hint-text");
                    status_c.add_css_class("error-text");
                    status_c.set_text(if ar { PIN_HINT_AR } else { PIN_HINT_EN });
                    entry_c.grab_focus();
                    return;
                }
            }

            busy_c.set(true);
            entry_c.set_sensitive(false);
            btn_c.set_sensitive(false);
            pass_btn_c.set_sensitive(false);
            pin_btn_c.set_sensitive(false);
            status_c.remove_css_class("error-text");
            status_c.remove_css_class("hint-text");
            status_c.remove_css_class("success-text");
            status_c.set_text(if ar {
                "جارٍ فتح الجلسة..."
            } else {
                "Unlocking..."
            });

            let (tx, rx) = mpsc::channel::<Result<(), String>>();
            thread::spawn(move || {
                let res = authenticate_and_start(username, secret, mode);
                let _ = tx.send(res);
            });

            let app_inner = app_c.clone();
            let busy_inner = busy_c.clone();
            let ar_inner = ar_c.clone();
            let entry_inner = entry_c.clone();
            let btn_inner = btn_c.clone();
            let pass_btn_inner = pass_btn_c.clone();
            let pin_btn_inner = pin_btn_c.clone();
            let status_inner = status_c.clone();
            let root_inner = root_c.clone();
            let mood_inner = mood_c.clone();
            let shake_inner = shake_c.clone();
            let err_gen_inner = err_gen_c.clone();
            let bubble_inner = bubble_c.clone();
            let bubble_box_inner = bubble_box_c.clone();
            let refresh_greet_inner = refresh_greet.clone();

            glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
                Ok(Ok(())) => {
                    let ar_now = ar_inner.get();
                    mood_inner.set(GatekeeperMood::Success);
                    bubble_box_inner.remove_css_class("bubble-error");
                    bubble_box_inner.add_css_class("bubble-success");
                    bubble_inner.set_text(if ar_now {
                        "أهلاً بعودتك! ✨"
                    } else {
                        "Welcome back! ✨"
                    });
                    status_inner.add_css_class("success-text");
                    status_inner.set_text(if ar_now {
                        "مرحباً بك"
                    } else {
                        "Welcome back"
                    });
                    root_inner.add_css_class("unlocking");
                    let app_quit = app_inner.clone();
                    glib::timeout_add_local_once(Duration::from_millis(380), move || {
                        app_quit.quit();
                    });
                    glib::ControlFlow::Break
                }
                Ok(Err(err)) => {
                    let ar_now = ar_inner.get();
                    busy_inner.set(false);
                    entry_inner.set_sensitive(true);
                    btn_inner.set_sensitive(true);
                    pass_btn_inner.set_sensitive(true);
                    pin_btn_inner.set_sensitive(true);

                    // Head-shake + gentle error bubble ("Try again!") + clear input
                    mood_inner.set(GatekeeperMood::WrongCreds);
                    shake_inner.set(18);
                    bubble_box_inner.remove_css_class("bubble-success");
                    bubble_box_inner.add_css_class("bubble-error");
                    bubble_inner.set_text(if ar_now {
                        "حاول مجدداً!"
                    } else {
                        "Try again!"
                    });

                    entry_inner.set_text("");
                    entry_inner.grab_focus();
                    status_inner.add_css_class("error-text");
                    status_inner.set_text(&err);

                    let next_err_gen = err_gen_inner.get().wrapping_add(1);
                    err_gen_inner.set(next_err_gen);
                    let mood_reset = mood_inner.clone();
                    let gen_reset = err_gen_inner.clone();
                    let greet_reset = refresh_greet_inner.clone();
                    glib::timeout_add_local_once(Duration::from_millis(2400), move || {
                        if gen_reset.get() == next_err_gen
                            && mood_reset.get() == GatekeeperMood::WrongCreds
                        {
                            mood_reset.set(GatekeeperMood::Idle);
                            greet_reset();
                        }
                    });
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    busy_inner.set(false);
                    entry_inner.set_sensitive(true);
                    btn_inner.set_sensitive(true);
                    pass_btn_inner.set_sensitive(true);
                    pin_btn_inner.set_sensitive(true);
                    mood_inner.set(GatekeeperMood::Idle);
                    glib::ControlFlow::Break
                }
            });
        })
    };

    {
        let login = trigger_login.clone();
        submit_btn.connect_clicked(move |_| login());
    }
    {
        let login = trigger_login.clone();
        password_entry.connect_activate(move |_| login());
    }

    // Default to PIN mode if the initial user has a PIN configured, else Password mode
    let initial_mode = if user_has_pin(&users[0].0) {
        AuthMode::Pin
    } else {
        AuthMode::Password
    };
    apply_mode(initial_mode);

    window.fullscreen();
    window.present();
    password_entry.grab_focus();
}

fn main() {
    let app = Application::builder()
        .application_id("org.gulfos.greeter")
        .build();
    app.connect_activate(build_ui);
    app.run();
}
