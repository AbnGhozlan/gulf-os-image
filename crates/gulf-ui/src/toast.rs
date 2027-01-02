//! Floating bottom-center toast notification overlay with zero layout shift.

use crate::widgets::set_css_flag;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Label, Overlay, Widget};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_TOAST_DURATION_MS: u64 = 2000;

/// Wraps page content inside a `gtk4::Overlay` and shows a subtle bottom-center
/// floating pill that auto-hides after 2 seconds without shifting layout geometry.
#[derive(Clone)]
pub struct ToastController {
    overlay: Overlay,
    label: Label,
    gen: Rc<Cell<u64>>,
}

impl ToastController {
    pub fn new<W: IsA<Widget>>(content: &W) -> Self {
        let overlay = Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        overlay.set_child(Some(content));

        let label = Label::new(None);
        label.add_css_class("floating-toast");
        label.set_halign(Align::Center);
        label.set_valign(Align::End);
        label.set_margin_bottom(20);
        label.set_can_target(false);
        label.set_visible(false);
        label.set_wrap(true);
        label.set_max_width_chars(56);
        overlay.add_overlay(&label);

        Self {
            overlay,
            label,
            gen: Rc::new(Cell::new(0)),
        }
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    pub fn add_overlay<W: IsA<Widget>>(&self, widget: &W) {
        self.overlay.add_overlay(widget);
    }

    pub fn show(&self, message: &str) {
        self.show_for(
            message,
            Duration::from_millis(DEFAULT_TOAST_DURATION_MS),
            false,
        );
    }

    pub fn show_error(&self, message: &str) {
        self.show_for(
            message,
            Duration::from_millis(DEFAULT_TOAST_DURATION_MS),
            true,
        );
    }

    pub fn show_for(&self, message: &str, duration: Duration, is_error: bool) {
        self.label.set_text(message);
        set_css_flag(&self.label, "toast-error", is_error);
        self.label.set_visible(true);

        let next = self.gen.get().wrapping_add(1);
        self.gen.set(next);
        let gen_c = self.gen.clone();
        let lbl_c = self.label.clone();
        glib::timeout_add_local_once(duration, move || {
            if gen_c.get() == next {
                lbl_c.set_visible(false);
            }
        });
    }
}
