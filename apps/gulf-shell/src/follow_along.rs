use crate::ai_engine::FollowAlongAction;
use gtk::prelude::*;
use gtk::{
    glib, Align, Application, ApplicationWindow, Box as GtkBox, Button, EventControllerMotion,
    Label, Orientation, Revealer, RevealerTransitionType,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

const PILL_REVEAL_MS: u32 = 170;
const PILL_AUTO_HIDE_MS: u64 = 4000;
const PILL_LEAVE_HIDE_MS: u64 = 1800;

#[derive(Clone)]
pub struct FollowAlongPill {
    window: ApplicationWindow,
    revealer: Revealer,
    selected_text: Rc<RefCell<String>>,
    hovered: Rc<Cell<bool>>,
    gen: Rc<Cell<u64>>,
}

impl FollowAlongPill {
    pub fn new<F>(app: &Application, on_action: F) -> Self
    where
        F: Fn(String, FollowAlongAction) + 'static,
    {
        let on_action = Rc::new(on_action);

        let window = ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        window.add_css_class("transparent-window");

        window.init_layer_shell();
        window.set_namespace(Some("gulf-shell-followalong-pill"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, 68);
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        let pill = GtkBox::new(Orientation::Horizontal, 6);
        pill.add_css_class("glass-pill-card");
        pill.add_css_class("followalong-pill-card");
        pill.set_valign(Align::Center);

        let sparkle = Label::new(Some("✦"));
        sparkle.add_css_class("followalong-sparkle");
        sparkle.set_margin_end(2);
        pill.append(&sparkle);

        let selected_text = Rc::new(RefCell::new(String::new()));
        let hovered = Rc::new(Cell::new(false));
        let gen = Rc::new(Cell::new(0));

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideUp);
        revealer.set_transition_duration(PILL_REVEAL_MS);
        revealer.set_reveal_child(false);

        let instance = Self {
            window: window.clone(),
            revealer: revealer.clone(),
            selected_text: selected_text.clone(),
            hovered: hovered.clone(),
            gen: gen.clone(),
        };

        for (label, action) in [
            ("Translate", FollowAlongAction::Translate),
            ("Summarize", FollowAlongAction::Summarize),
            ("Explain", FollowAlongAction::Explain),
            ("Rewrite", FollowAlongAction::Rewrite),
        ] {
            let btn = Button::with_label(label);
            btn.add_css_class("followalong-action-btn");
            let inst = instance.clone();
            let cb = on_action.clone();
            btn.connect_clicked(move |_| {
                let text = inst.selected_text.borrow().clone();
                inst.hide_immediate();
                if !text.trim().is_empty() {
                    cb(text, action);
                }
            });
            pill.append(&btn);
        }

        let dismiss_btn = Button::with_label("×");
        dismiss_btn.add_css_class("followalong-dismiss-btn");
        dismiss_btn.set_tooltip_text(Some("Dismiss"));
        {
            let inst = instance.clone();
            dismiss_btn.connect_clicked(move |_| inst.hide());
        }
        pill.append(&dismiss_btn);

        // Cancel auto-hide while pointer hovers over the pill
        let motion = EventControllerMotion::new();
        {
            let inst = instance.clone();
            motion.connect_enter(move |_, _, _| {
                inst.hovered.set(true);
                inst.gen.set(inst.gen.get().wrapping_add(1));
            });
        }
        {
            let inst = instance.clone();
            motion.connect_leave(move |_| {
                inst.hovered.set(false);
                if inst.window.is_visible() {
                    inst.schedule_auto_hide(PILL_LEAVE_HIDE_MS);
                }
            });
        }
        pill.add_controller(motion);

        revealer.set_child(Some(&pill));
        window.set_child(Some(&revealer));
        window.set_visible(false);

        instance
    }

    pub fn show_for_selection(&self, text: String) {
        *self.selected_text.borrow_mut() = text;

        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);

        let was_visible = self.window.is_visible();
        self.window.set_visible(true);
        self.window.present();

        if !was_visible {
            self.revealer.set_reveal_child(false);
            let rev = self.revealer.clone();
            let gen_c = self.gen.clone();
            glib::idle_add_local_once(move || {
                if gen_c.get() == next_gen {
                    rev.set_reveal_child(true);
                }
            });
        } else {
            self.revealer.set_reveal_child(true);
        }

        if !self.hovered.get() {
            self.schedule_auto_hide_with_gen(next_gen, PILL_AUTO_HIDE_MS);
        }
    }

    pub fn hide(&self) {
        if !self.window.is_visible() {
            return;
        }
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.hovered.set(false);
        self.revealer.set_reveal_child(false);

        let win = self.window.clone();
        let gen_c = self.gen.clone();
        glib::timeout_add_local_once(
            Duration::from_millis((PILL_REVEAL_MS + 15) as u64),
            move || {
                if gen_c.get() == next_gen {
                    win.set_visible(false);
                }
            },
        );
    }

    pub fn hide_immediate(&self) {
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.hovered.set(false);
        self.revealer.set_reveal_child(false);
        self.window.set_visible(false);
    }

    fn schedule_auto_hide(&self, delay_ms: u64) {
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.schedule_auto_hide_with_gen(next_gen, delay_ms);
    }

    fn schedule_auto_hide_with_gen(&self, expected_gen: u64, delay_ms: u64) {
        let inst = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
            if inst.gen.get() == expected_gen && !inst.hovered.get() {
                inst.hide();
            }
        });
    }
}

/// Event-driven Wayland primary selection watcher (`wl-paste --primary --watch`).
/// Consumes 0% CPU while idle (blocks in kernel pipe read) and filters noise before
/// notifying the GTK main loop.
pub fn start_selection_watcher<F>(on_selection: F)
where
    F: Fn(String) + Send + 'static,
{
    thread::spawn(move || {
        let started_at = Instant::now();
        let mut last_selection: Option<String> = None;
        let mut consecutive_failures: u32 = 0;

        loop {
            let child_res = Command::new("wl-paste")
                .args([
                    "--primary",
                    "--no-newline",
                    "--watch",
                    "sh",
                    "-c",
                    "head -c 8192; printf '\\0'",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            let mut child = match child_res {
                Ok(c) => {
                    consecutive_failures = 0;
                    c
                }
                Err(_) => {
                    consecutive_failures += 1;
                    if consecutive_failures >= 5 {
                        // wl-paste not available; exit watcher cleanly
                        return;
                    }
                    thread::sleep(Duration::from_secs(3));
                    continue;
                }
            };

            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout);
                let mut buf: Vec<u8> = Vec::with_capacity(512);

                loop {
                    buf.clear();
                    match reader.read_until(b'\0', &mut buf) {
                        Ok(0) => break, // EOF
                        Ok(_) => {
                            if buf.last() == Some(&b'\0') {
                                buf.pop();
                            }
                            if buf.is_empty() {
                                continue;
                            }
                            let raw = String::from_utf8_lossy(&buf);
                            let trimmed = raw.trim();

                            // Filter noise: empty or fewer than 3 characters
                            if trimmed.chars().count() < 3 {
                                continue;
                            }

                            let candidate: String = trimmed.chars().take(4000).collect();

                            // Ignore initial selection fired immediately on login/startup
                            if started_at.elapsed() < Duration::from_millis(1200) {
                                last_selection = Some(candidate);
                                continue;
                            }

                            // Ignore unchanged duplicates
                            if last_selection.as_deref() == Some(candidate.as_str()) {
                                continue;
                            }

                            last_selection = Some(candidate.clone());
                            on_selection(candidate);
                        }
                        Err(_) => break,
                    }
                }
            }

            let _ = child.wait();
            thread::sleep(Duration::from_secs(2));
        }
    });
}
