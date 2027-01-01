use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, Request, Response};
use gtk::glib;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, ContentFit, CssProvider, Image,
    Label, Orientation, Overlay, PasswordEntry, Picture,
};
use gtk4 as gtk;
use std::cell::Cell;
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
const WALLPAPER_BLUR_PATH: &str = "/usr/share/backgrounds/gulf-os/wallpaper-blur.png";
const PIN_HINT_TEXT: &str = "No PIN set yet — run: sudo gulf-set-pin";

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthMode {
    Password,
    Pin,
}

fn user_has_pin(username: &str) -> bool {
    Path::new(&format!("/var/lib/gulf-os/pins/{}.enabled", username)).exists()
}

fn is_valid_pin(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

fn make_icon_label_button(icon_name: &str, label_text: &str) -> Button {
    let content = GtkBox::new(Orientation::Horizontal, 8);
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.add_css_class("btn-icon");

    let label = Label::new(Some(label_text));
    content.append(&icon);
    content.append(&label);

    let btn = Button::new();
    btn.set_child(Some(&content));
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

    let users = Rc::new(get_login_users());
    let user_idx = Rc::new(Cell::new(0usize));
    let auth_mode = Rc::new(Cell::new(AuthMode::Password));
    let is_busy = Rc::new(Cell::new(false));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Gulf OS Login")
        .decorated(false)
        .build();
    window.add_css_class("gulf-window");

    let overlay = Overlay::new();

    // Pre-blurred deep-blur Gulf OS wallpaper, with gradient fallback if missing
    let wallpaper_path = Path::new(WALLPAPER_BLUR_PATH);
    if wallpaper_path.exists() {
        let pic = Picture::for_filename(wallpaper_path);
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

    // Floating root container (no opaque card containers)
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.add_css_class("gulf-scrim");

    // 1) Top-center clock & date
    let clock_box = GtkBox::new(Orientation::Vertical, 4);
    clock_box.set_halign(Align::Center);
    clock_box.set_margin_top(56);

    let time_label = Label::new(None);
    time_label.add_css_class("clock-time");
    let date_label = Label::new(None);
    date_label.add_css_class("clock-date");

    clock_box.append(&time_label);
    clock_box.append(&date_label);

    let update_clock = {
        let t_lbl = time_label.clone();
        let d_lbl = date_label.clone();
        move || {
            if let Ok(now) = glib::DateTime::now_local() {
                if let Ok(t) = now.format("%H:%M") {
                    t_lbl.set_text(&t);
                }
                if let Ok(d) = now.format("%A, %d %B") {
                    d_lbl.set_text(&d);
                }
            }
            glib::ControlFlow::Continue
        }
    };
    let _ = update_clock();
    glib::timeout_add_seconds_local(1, update_clock);

    // 2) Center login cluster (avatar + username + Password/PIN pill + glass input capsule)
    let center_box = GtkBox::new(Orientation::Vertical, 14);
    center_box.set_halign(Align::Center);
    center_box.set_valign(Align::Center);
    center_box.set_vexpand(true);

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

    let username_label = Label::new(Some(&users[0].1));
    username_label.add_css_class("user-name");

    // Floating frosted-glass Password / PIN segmented pill switcher
    let switcher_box = GtkBox::new(Orientation::Horizontal, 4);
    switcher_box.set_halign(Align::Center);
    switcher_box.add_css_class("mode-switcher");

    let pass_mode_btn = make_icon_label_button("dialog-password-symbolic", "Password");
    pass_mode_btn.add_css_class("mode-btn");

    let pin_mode_btn = make_icon_label_button("input-dialpad-symbolic", "PIN");
    pin_mode_btn.add_css_class("mode-btn");

    switcher_box.append(&pass_mode_btn);
    switcher_box.append(&pin_mode_btn);

    // Floating glass input capsule
    let pill_box = GtkBox::new(Orientation::Horizontal, 8);
    pill_box.set_halign(Align::Center);
    pill_box.add_css_class("glass-pill");

    let password_entry = PasswordEntry::new();
    password_entry.set_show_peek_icon(true);
    password_entry.set_placeholder_text(Some("Enter password"));
    password_entry.set_hexpand(true);
    password_entry.add_css_class("gulf-password-input");

    let submit_btn = Button::from_icon_name("go-next-symbolic");
    submit_btn.add_css_class("submit-btn");
    submit_btn.set_tooltip_text(Some("Unlock"));

    pill_box.append(&password_entry);
    pill_box.append(&submit_btn);

    let status_label = Label::new(Some(""));
    status_label.add_css_class("status-label");

    center_box.append(&avatar_btn);
    center_box.append(&username_label);
    center_box.append(&switcher_box);
    center_box.append(&pill_box);
    center_box.append(&status_label);

    // Shared mode application logic
    let apply_mode: Rc<dyn Fn(AuthMode)> = {
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let mode_c = auth_mode.clone();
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

            match mode {
                AuthMode::Password => {
                    pass_btn_c.add_css_class("mode-btn-active");
                    pin_btn_c.remove_css_class("mode-btn-active");
                    pill_c.remove_css_class("pin-mode");
                    entry_c.remove_css_class("pin-input");
                    entry_c.set_placeholder_text(Some("Enter password"));
                    status_c.set_text("");
                }
                AuthMode::Pin => {
                    pin_btn_c.add_css_class("mode-btn-active");
                    pass_btn_c.remove_css_class("mode-btn-active");
                    pill_c.add_css_class("pin-mode");
                    entry_c.add_css_class("pin-input");
                    entry_c.set_placeholder_text(Some("Enter PIN"));

                    let username = &users_c[idx_c.get()].0;
                    if user_has_pin(username) {
                        status_c.set_text("");
                    } else {
                        status_c.add_css_class("hint-text");
                        status_c.set_text(PIN_HINT_TEXT);
                    }
                }
            }

            entry_c.grab_focus();
        })
    };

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
                apply(next_mode);
            }
        });
    }

    // 3) Floating bottom power & brand capsule
    let bottom_bar = GtkBox::new(Orientation::Horizontal, 12);
    bottom_bar.set_halign(Align::Center);
    bottom_bar.set_margin_bottom(36);
    bottom_bar.add_css_class("bottom-capsule");

    let brand_label = Label::new(Some("Gulf OS"));
    brand_label.add_css_class("brand-badge");

    let reboot_btn = make_icon_label_button("system-reboot-symbolic", "Restart");
    reboot_btn.add_css_class("action-btn");
    reboot_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("reboot").spawn();
    });

    let power_btn = make_icon_label_button("system-shutdown-symbolic", "Power Off");
    power_btn.add_css_class("action-btn");
    power_btn.add_css_class("power-btn");
    power_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("poweroff").spawn();
    });

    bottom_bar.append(&brand_label);
    bottom_bar.append(&reboot_btn);
    bottom_bar.append(&power_btn);

    root.append(&clock_box);
    root.append(&center_box);
    root.append(&bottom_bar);
    overlay.add_overlay(&root);
    window.set_child(Some(&overlay));

    // Authentication & smooth unlock fade-out logic
    let trigger_login: Rc<dyn Fn()> = {
        let app_c = app.clone();
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let mode_c = auth_mode.clone();
        let busy_c = is_busy.clone();
        let entry_c = password_entry.clone();
        let btn_c = submit_btn.clone();
        let pass_btn_c = pass_mode_btn.clone();
        let pin_btn_c = pin_mode_btn.clone();
        let status_c = status_label.clone();
        let root_c = root.clone();

        Rc::new(move || {
            if busy_c.get() {
                return;
            }

            let mode = mode_c.get();
            let secret = entry_c.text().to_string();
            let username = users_c[idx_c.get()].0.clone();

            if secret.is_empty() {
                status_c.remove_css_class("success-text");
                status_c.remove_css_class("hint-text");
                status_c.add_css_class("error-text");
                status_c.set_text(match mode {
                    AuthMode::Pin => "Please enter your PIN",
                    AuthMode::Password => "Please enter your password",
                });
                entry_c.grab_focus();
                return;
            }

            if mode == AuthMode::Pin {
                if !is_valid_pin(&secret) {
                    status_c.remove_css_class("success-text");
                    status_c.remove_css_class("hint-text");
                    status_c.add_css_class("error-text");
                    status_c.set_text("PIN must be 4–8 digits");
                    entry_c.grab_focus();
                    return;
                }
                if !user_has_pin(&username) {
                    status_c.remove_css_class("success-text");
                    status_c.remove_css_class("hint-text");
                    status_c.add_css_class("error-text");
                    status_c.set_text(PIN_HINT_TEXT);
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
            status_c.set_text("Unlocking...");

            let (tx, rx) = mpsc::channel::<Result<(), String>>();
            thread::spawn(move || {
                let res = authenticate_and_start(username, secret, mode);
                let _ = tx.send(res);
            });

            let app_inner = app_c.clone();
            let busy_inner = busy_c.clone();
            let entry_inner = entry_c.clone();
            let btn_inner = btn_c.clone();
            let pass_btn_inner = pass_btn_c.clone();
            let pin_btn_inner = pin_btn_c.clone();
            let status_inner = status_c.clone();
            let root_inner = root_c.clone();

            glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
                Ok(Ok(())) => {
                    status_inner.add_css_class("success-text");
                    status_inner.set_text("Welcome back");
                    root_inner.add_css_class("unlocking");
                    let app_quit = app_inner.clone();
                    glib::timeout_add_local_once(Duration::from_millis(320), move || {
                        app_quit.quit();
                    });
                    glib::ControlFlow::Break
                }
                Ok(Err(err)) => {
                    busy_inner.set(false);
                    entry_inner.set_sensitive(true);
                    btn_inner.set_sensitive(true);
                    pass_btn_inner.set_sensitive(true);
                    pin_btn_inner.set_sensitive(true);
                    entry_inner.set_text("");
                    entry_inner.grab_focus();
                    status_inner.add_css_class("error-text");
                    status_inner.set_text(&err);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    busy_inner.set(false);
                    entry_inner.set_sensitive(true);
                    btn_inner.set_sensitive(true);
                    pass_btn_inner.set_sensitive(true);
                    pin_btn_inner.set_sensitive(true);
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
