use crate::companion::CompanionState;
use gtk::prelude::*;
use gtk::{
    glib, pango, Align, Application, ApplicationWindow, Box as GtkBox, Label, Orientation,
    Revealer, RevealerTransitionType,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const BUBBLE_REVEAL_MS: u32 = 150;
const BUBBLE_TIMEOUT_MS: u64 = 2600;

#[derive(Clone)]
pub struct CompanionBubble {
    window: ApplicationWindow,
    revealer: Revealer,
    label: Label,
    gen: Rc<Cell<u64>>,
}

impl CompanionBubble {
    pub fn new(app: &Application, companion_state: &CompanionState) -> Self {
        let window = ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        window.add_css_class("transparent-window");

        window.init_layer_shell();
        window.set_namespace(Some("gulf-shell-companion-bubble"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        // Anchored directly above the perched 2D Companion on the left shelf
        window.set_margin(Edge::Bottom, 90);
        window.set_margin(Edge::Left, 114);
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        let bubble_box = GtkBox::new(Orientation::Horizontal, 6);
        bubble_box.add_css_class("companion-speech-bubble");
        bubble_box.set_valign(Align::End);
        bubble_box.set_halign(Align::Start);

        let label = Label::new(None);
        label.add_css_class("companion-speech-text");
        label.set_halign(Align::Start);
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(32);

        bubble_box.append(&label);

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideUp);
        revealer.set_transition_duration(BUBBLE_REVEAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_child(Some(&bubble_box));

        window.set_child(Some(&revealer));
        window.set_visible(false);

        let bubble = Self {
            window,
            revealer,
            label,
            gen: Rc::new(Cell::new(0)),
        };

        // Subscribe to companion speech events across the entire shell
        {
            let b = bubble.clone();
            companion_state.subscribe_speech(move |msg| {
                b.show(msg);
            });
        }

        bubble
    }

    pub fn show(&self, message: &str) {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return;
        }
        self.label.set_text(trimmed);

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

        let rev_hide = self.revealer.clone();
        let win_hide = self.window.clone();
        let gen_hide = self.gen.clone();
        glib::timeout_add_local_once(Duration::from_millis(BUBBLE_TIMEOUT_MS), move || {
            if gen_hide.get() != next_gen {
                return;
            }
            rev_hide.set_reveal_child(false);
            let win_final = win_hide.clone();
            let gen_final = gen_hide.clone();
            glib::timeout_add_local_once(
                Duration::from_millis((BUBBLE_REVEAL_MS + 15) as u64),
                move || {
                    if gen_final.get() == next_gen {
                        win_final.set_visible(false);
                    }
                },
            );
        });
    }
}
