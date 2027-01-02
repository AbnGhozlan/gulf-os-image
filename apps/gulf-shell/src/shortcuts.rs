use crate::companion::{CompanionMood, CompanionState};
use crate::niri;
use crate::overlays::{CardAnchor, OverlayHost};
use crate::sysinfo;
use gtk::prelude::*;
use gtk::{
    glib, pango, Align, Application, Box as GtkBox, Button, Image, Label, Orientation, PolicyType,
    ScrolledWindow, Stack, StackTransitionType,
};
use gtk4 as gtk;
use std::env;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
pub struct ShortcutsOverlay {
    pub host: OverlayHost,
    stack: Stack,
    clip_list_box: GtkBox,
}

impl ShortcutsOverlay {
    pub fn new<F, L>(
        app: &Application,
        companion: CompanionState,
        on_language_switched: L,
        on_close_notify: F,
    ) -> Self
    where
        F: Fn() + 'static,
        L: Fn() + 'static,
    {
        let on_lang = Rc::new(on_language_switched);

        let card = GtkBox::new(Orientation::Vertical, 0);
        card.add_css_class("glass-card");
        card.add_css_class("shortcuts-card");
        card.set_width_request(310);

        let stack = Stack::new();
        stack.set_transition_type(StackTransitionType::SlideLeftRight);
        stack.set_transition_duration(180);

        // Page 1: Quick Actions
        let main_page = GtkBox::new(Orientation::Vertical, 6);

        let header = Label::new(Some("Quick Shortcuts"));
        header.add_css_class("panel-header-title");
        header.set_halign(Align::Start);
        header.set_margin_start(4);
        header.set_margin_bottom(4);
        main_page.append(&header);

        let btn_screenshot = make_action_row("camera-photo-symbolic", "Screenshot", false);
        let btn_clipboard = make_action_row("edit-paste-symbolic", "Clipboard History", false);
        let btn_language = make_action_row(
            "preferences-desktop-locale-symbolic",
            "Switch Language",
            false,
        );
        let btn_update = make_action_row(
            "software-update-available-symbolic",
            "Update Gulf OS",
            false,
        );
        let btn_reload = make_action_row("view-refresh-symbolic", "Reload Shell", false);
        let btn_hotkeys = make_action_row("input-keyboard-symbolic", "Keyboard Hotkeys", false);
        let btn_logout = make_action_row("system-log-out-symbolic", "Log Out", true);

        main_page.append(&btn_screenshot);
        main_page.append(&btn_clipboard);
        main_page.append(&btn_language);
        main_page.append(&btn_update);
        main_page.append(&btn_reload);
        main_page.append(&btn_hotkeys);
        main_page.append(&btn_logout);

        // Page 2: Clipboard History
        let clip_page = GtkBox::new(Orientation::Vertical, 8);
        let clip_header = GtkBox::new(Orientation::Horizontal, 8);

        let btn_back = Button::with_label("← Back");
        btn_back.add_css_class("shortcut-sub-btn");

        let clip_title = Label::new(Some("Clipboard"));
        clip_title.add_css_class("panel-header-title");
        clip_title.set_hexpand(true);
        clip_title.set_halign(Align::Center);

        let btn_clear = Button::with_label("Clear");
        btn_clear.add_css_class("shortcut-sub-btn");

        clip_header.append(&btn_back);
        clip_header.append(&clip_title);
        clip_header.append(&btn_clear);

        let clip_list_box = GtkBox::new(Orientation::Vertical, 6);
        let clip_scroll = ScrolledWindow::new();
        clip_scroll.set_hscrollbar_policy(PolicyType::Never);
        clip_scroll.set_vscrollbar_policy(PolicyType::Automatic);
        clip_scroll.set_min_content_height(240);
        clip_scroll.set_max_content_height(300);
        clip_scroll.set_child(Some(&clip_list_box));

        clip_page.append(&clip_header);
        clip_page.append(&clip_scroll);

        stack.add_named(&main_page, Some("main"));
        stack.add_named(&clip_page, Some("clipboard"));
        stack.set_visible_child_name("main");

        card.append(&stack);

        let host = OverlayHost::new(
            app,
            "gulf-shell-shortcuts",
            CardAnchor::BottomCenter,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host: host.clone(),
            stack: stack.clone(),
            clip_list_box: clip_list_box.clone(),
        };

        // 1. Screenshot
        {
            let host_c = host.clone();
            let comp_c = companion.clone();
            btn_screenshot.connect_clicked(move |_| {
                host_c.close();
                let comp_done = comp_c.clone();
                glib::timeout_add_local_once(Duration::from_millis(210), move || {
                    niri::run_action(&["screenshot"]);
                    comp_done.say_with_mood("Screenshot saved!", CompanionMood::Happy);
                });
            });
        }

        // 2. Clipboard History
        {
            let ov = overlay.clone();
            btn_clipboard.connect_clicked(move |_| {
                ov.populate_clipboard();
                ov.stack.set_visible_child_name("clipboard");
            });
        }

        // Back & Clear inside Clipboard page
        {
            let stack_c = stack.clone();
            btn_back.connect_clicked(move |_| {
                stack_c.set_visible_child_name("main");
            });
        }
        {
            let ov = overlay.clone();
            btn_clear.connect_clicked(move |_| {
                sysinfo::wipe_clipboard_history();
                ov.populate_clipboard();
            });
        }

        // 3. Switch Language
        {
            let host_c = host.clone();
            let on_lang_c = on_lang.clone();
            let comp_c = companion.clone();
            btn_language.connect_clicked(move |_| {
                niri::switch_layout_next();
                on_lang_c();
                if let Some(layouts) = niri::query_keyboard_layouts() {
                    let (code, _) = niri::short_layout_code(&layouts);
                    comp_c.say(&format!("Switched to {}", code));
                }
                host_c.close();
            });
        }

        // 4. Update Gulf OS
        {
            let host_c = host.clone();
            btn_update.connect_clicked(move |_| {
                host_c.close();
                let _ = Command::new("foot")
                    .args([
                        "-T",
                        "Gulf OS Update",
                        "-e",
                        "bash",
                        "-lc",
                        "sudo bootc upgrade; echo ''; read -rp 'Press Enter to close...'",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            });
        }

        // 5. Reload Shell
        {
            let host_c = host.clone();
            btn_reload.connect_clicked(move |_| {
                host_c.close();
                let exe = env::current_exe()
                    .ok()
                    .and_then(|p| p.into_os_string().into_string().ok())
                    .unwrap_or_else(|| "/usr/bin/gulf-shell".to_string());
                let _ = Command::new(exe)
                    .arg("--replace")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            });
        }

        // 6. Keyboard Hotkeys
        {
            let host_c = host.clone();
            btn_hotkeys.connect_clicked(move |_| {
                host_c.close();
                glib::timeout_add_local_once(Duration::from_millis(120), || {
                    niri::run_action(&["show-hotkey-overlay"]);
                });
            });
        }

        // 7. Log Out
        {
            let host_c = host;
            btn_logout.connect_clicked(move |_| {
                host_c.close();
                niri::run_action(&["quit"]);
            });
        }

        overlay
    }

    pub fn open(&self) {
        self.stack.set_visible_child_name("main");
        self.host.open(|| {});
    }

    fn populate_clipboard(&self) {
        while let Some(child) = self.clip_list_box.first_child() {
            self.clip_list_box.remove(&child);
        }

        let items = sysinfo::list_clipboard_history(15);
        if items.is_empty() {
            let empty = Label::new(Some("Clipboard history is empty"));
            empty.add_css_class("launcher-empty-label");
            empty.set_halign(Align::Center);
            self.clip_list_box.append(&empty);
            return;
        }

        for (raw_line, preview) in items {
            let btn = Button::new();
            btn.add_css_class("clip-item-btn");

            let lbl = Label::new(Some(&preview));
            lbl.set_halign(Align::Start);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_max_width_chars(34);
            btn.set_child(Some(&lbl));

            let host_c = self.host.clone();
            btn.connect_clicked(move |_| {
                sysinfo::select_clipboard_entry(&raw_line);
                host_c.close();
            });

            self.clip_list_box.append(&btn);
        }
    }
}

fn make_action_row(icon_name: &str, text: &str, danger: bool) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.set_hexpand(true);
    row.set_halign(Align::Start);
    row.set_valign(Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.add_css_class("shortcut-icon");

    let lbl = Label::new(Some(text));
    lbl.set_hexpand(true);
    lbl.set_halign(Align::Start);

    row.append(&icon);
    row.append(&lbl);

    let btn = Button::new();
    btn.add_css_class("shortcut-action-btn");
    if danger {
        btn.add_css_class("action-danger");
    }
    btn.set_child(Some(&row));
    btn
}
