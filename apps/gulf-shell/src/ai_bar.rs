use crate::overlays::{CardAnchor, OverlayHost};
use gtk::prelude::*;
use gtk::{Align, Application, Box as GtkBox, Button, Entry, Label, Orientation};
use gtk4 as gtk;

#[derive(Clone)]
pub struct AiBarOverlay {
    pub host: OverlayHost,
    card: GtkBox,
    entry: Entry,
    status_label: Label,
}

impl AiBarOverlay {
    pub fn new<F>(app: &Application, on_close_notify: F) -> Self
    where
        F: Fn() + 'static,
    {
        let card = GtkBox::new(Orientation::Vertical, 0);
        card.add_css_class("glass-pill-card");
        card.add_css_class("ai-pill-card");
        card.set_width_request(520);

        let input_row = GtkBox::new(Orientation::Horizontal, 10);
        input_row.set_hexpand(true);
        input_row.set_valign(Align::Center);

        let sparkle = Label::new(Some("✦"));
        sparkle.add_css_class("ai-sparkle");

        let entry = Entry::new();
        entry.set_placeholder_text(Some("Ask Gulf AI..."));
        entry.set_hexpand(true);
        entry.add_css_class("ai-entry");

        let send_btn = Button::from_icon_name("go-next-symbolic");
        send_btn.add_css_class("ai-send-btn");
        send_btn.set_tooltip_text(Some("Ask Gulf AI"));

        input_row.append(&sparkle);
        input_row.append(&entry);
        input_row.append(&send_btn);

        let status_label = Label::new(None);
        status_label.add_css_class("ai-status-label");
        status_label.set_halign(Align::Start);
        status_label.set_wrap(true);
        status_label.set_max_width_chars(58);
        status_label.set_visible(false);

        card.append(&input_row);
        card.append(&status_label);

        let host = OverlayHost::new(
            app,
            "gulf-shell-ai",
            CardAnchor::BottomCenter,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host,
            card: card.clone(),
            entry: entry.clone(),
            status_label: status_label.clone(),
        };

        let submit = {
            let ov = overlay.clone();
            move || {
                let prompt = ov.entry.text().trim().to_string();
                if prompt.is_empty() {
                    return;
                }
                ov.card.add_css_class("ai-expanded");
                ov.status_label.set_text(&format!(
                    "✦ \"{}\" — Gulf AI engine (Ollama / Gemini) connects in the next release.",
                    prompt
                ));
                ov.status_label.set_visible(true);
                ov.entry.set_text("");
            }
        };

        {
            let submit_c = submit.clone();
            entry.connect_activate(move |_| submit_c());
        }
        {
            send_btn.connect_clicked(move |_| submit());
        }

        overlay
    }

    pub fn open(&self) {
        self.entry.set_text("");
        self.status_label.set_visible(false);
        self.card.remove_css_class("ai-expanded");

        let entry = self.entry.clone();
        self.host.open(move || {
            entry.grab_focus();
        });
    }
}
