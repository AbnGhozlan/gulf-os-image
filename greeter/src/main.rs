use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, Request, Response};
use gtk4 as gtk;
use gtk::glib;
use gtk::prelude::*;
use gtk::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, Label, Orientation,
    Overlay, PasswordEntry, Picture,
};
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

fn authenticate_and_start(username: String, password: String) -> Result<(), String> {
    let sock_path = env::var("GREETD_SOCK")
        .map_err(|_| "GREETD_SOCK not found (preview mode)".to_string())?;
    let mut stream =
        UnixStream::connect(&sock_path).map_err(|e| format!("Socket error: {}", e))?;

    Request::CreateSession { username }
        .write_to(&mut stream)
        .map_err(|e| format!("Session error: {}", e))?;

    let mut starting = false;
    loop {
        let response =
            Response::read_from(&mut stream).map_err(|e| format!("IPC error: {}", e))?;

        match response {
            Response::AuthMessage {
                auth_message_type,
                auth_message: _,
            } => {
                let resp_text = match auth_message_type {
                    AuthMessageType::Secret | AuthMessageType::Visible => Some(password.clone()),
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
                    cmd: vec!["start-hyprland".to_string()],
                    env: vec![],
                }
                .write_to(&mut stream)
                .map_err(|e| format!("Launch error: {}", e))?;
            }
            Response::Error { description, .. } => {
                let _ = Request::CancelSession.write_to(&mut stream);
                return Err(if description.is_empty() {
                    "Incorrect password".to_string()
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
    let is_busy = Rc::new(Cell::new(false));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Gulf OS Login")
        .decorated(false)
        .build();
    window.add_css_class("gulf-window");

    let overlay = Overlay::new();

    // خلفية Deep Blur (تستخدم صورة النظام إن وجدت، أو تدرج كحلي زمردي افتراضي)
    let wallpaper_path = Path::new("/usr/share/backgrounds/gulf-os/wallpaper.jpg");
    if wallpaper_path.exists() {
        let pic = Picture::for_filename(wallpaper_path);
        pic.set_content_fit(gtk::ContentFit::Cover);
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

    // الحاوية الرئيسية الطافية بدون أي كارت
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.add_css_class("gulf-scrim");

    // 1) الساعة والتاريخ أعلى المنتصف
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

    // 2) المنتصف (أسلوب Deepin: أفاتار دائري + اسم + كبسولة دخول زجاجية طافية)
    let center_box = GtkBox::new(Orientation::Vertical, 16);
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

    // التبديل بين المستخدمين عند الضغط على الأفاتار لو فيه أكثر من مستخدم
    {
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let av_lbl = avatar_label.clone();
        let un_lbl = username_label.clone();
        avatar_btn.connect_clicked(move |_| {
            if users_c.len() > 1 {
                let next = (idx_c.get() + 1) % users_c.len();
                idx_c.set(next);
                let display = &users_c[next].1;
                un_lbl.set_text(display);
                av_lbl.set_text(
                    &display
                        .chars()
                        .next()
                        .unwrap_or('G')
                        .to_uppercase()
                        .to_string(),
                );
            }
        });
    }

    // كبسولة الباسورد الزجاجية الطافية
    let pill_box = GtkBox::new(Orientation::Horizontal, 8);
    pill_box.set_halign(Align::Center);
    pill_box.add_css_class("glass-pill");

    let password_entry = PasswordEntry::new();
    password_entry.set_show_peek_icon(true);
    password_entry.set_placeholder_text(Some("Enter password"));
    password_entry.set_hexpand(true);
    password_entry.add_css_class("gulf-password-input");

    let submit_btn = Button::with_label("→");
    submit_btn.add_css_class("submit-btn");

    pill_box.append(&password_entry);
    pill_box.append(&submit_btn);

    let status_label = Label::new(Some(""));
    status_label.add_css_class("status-label");

    center_box.append(&avatar_btn);
    center_box.append(&username_label);
    center_box.append(&pill_box);
    center_box.append(&status_label);

    // 3) الكبسولة السفلية الطافية (إعادة تشغيل + إيقاف التشغيل + هوية Gulf OS)
    let bottom_bar = GtkBox::new(Orientation::Horizontal, 12);
    bottom_bar.set_halign(Align::Center);
    bottom_bar.set_margin_bottom(36);
    bottom_bar.add_css_class("bottom-capsule");

    let brand_label = Label::new(Some("Gulf OS"));
    brand_label.add_css_class("brand-badge");

    let reboot_btn = Button::with_label("↻  Restart");
    reboot_btn.add_css_class("action-btn");
    reboot_btn.connect_clicked(|_| {
        let _ = Command::new("systemctl").arg("reboot").spawn();
    });

    let power_btn = Button::with_label("⏻  Power Off");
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

    // منطق تسجيل الدخول وأنيميشن الفتح
    let trigger_login: Rc<dyn Fn()> = {
        let app_c = app.clone();
        let users_c = users.clone();
        let idx_c = user_idx.clone();
        let busy_c = is_busy.clone();
        let entry_c = password_entry.clone();
        let btn_c = submit_btn.clone();
        let status_c = status_label.clone();
        let root_c = root.clone();

        Rc::new(move || {
            if busy_c.get() {
                return;
            }
            let password = entry_c.text().to_string();
            if password.is_empty() {
                status_c.remove_css_class("success-text");
                status_c.add_css_class("error-text");
                status_c.set_text("Please enter your password");
                return;
            }

            let username = users_c[idx_c.get()].0.clone();
            busy_c.set(true);
            entry_c.set_sensitive(false);
            btn_c.set_sensitive(false);
            status_c.remove_css_class("error-text");
            status_c.set_text("Unlocking...");

            let (tx, rx) = mpsc::channel::<Result<(), String>>();
            thread::spawn(move || {
                let res = authenticate_and_start(username, password);
                let _ = tx.send(res);
            });

            let app_inner = app_c.clone();
            let busy_inner = busy_c.clone();
            let entry_inner = entry_c.clone();
            let btn_inner = btn_c.clone();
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
