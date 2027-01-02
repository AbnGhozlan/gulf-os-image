//! Floating bottom-center toast notification overlay with zero layout shift.

use crate::widgets::set_css_flag;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Overlay, Widget};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_TOAST_DURATION_MS: u64 = 2000;

/// Wraps page content inside a `gtk4::Overlay` and shows a subtle bottom-center
/// floating pill that auto-hides after a duration without shifting layout geometry.
#[derive(Clone)]
pub struct ToastController {
    overlay: Overlay,
    pill: GtkBox,
    label: Label,
    action_btn: Button,
    action_cb: Rc<RefCell<Option<Box<dyn Fn()>>>>,
    gen: Rc<Cell<u64>>,
}

impl ToastController {
    pub fn new<W: IsA<Widget>>(content: &W) -> Self {
        let overlay = Overlay::new();
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        overlay.set_child(Some(content));

        let pill = GtkBox::new(Orientation::Horizontal, 10);
        pill.add_css_class("floating-toast");
        pill.set_halign(Align::Center);
        pill.set_valign(Align::End);
        pill.set_margin_bottom(20);
        pill.set_can_target(false);
        pill.set_visible(false);

        let label = Label::new(None);
        label.add_css_class("floating-toast-label");
        label.set_wrap(true);
        label.set_max_width_chars(56);
        label.set_valign(Align::Center);

        let action_btn = Button::new();
        action_btn.add_css_class("toast-action-btn");
        action_btn.set_valign(Align::Center);
        action_btn.set_visible(false);

        pill.append(&label);
        pill.append(&action_btn);
        overlay.add_overlay(&pill);

        let action_cb: Rc<RefCell<Option<Box<dyn Fn()>>>> = Rc::new(RefCell::new(None));
        let gen: Rc<Cell<u64>> = Rc::new(Cell::new(0));

        {
            let pill_c = pill.clone();
            let btn_c = action_btn.clone();
            let cb_c = action_cb.clone();
            let gen_c = gen.clone();
            action_btn.connect_clicked(move |_| {
                gen_c.set(gen_c.get().wrapping_add(1));
                pill_c.set_visible(false);
                pill_c.set_can_target(false);
                btn_c.set_visible(false);
                let cb_opt = { cb_c.borrow_mut().take() };
                if let Some(cb) = cb_opt {
                    cb();
                }
            });
        }

        Self {
            overlay,
            pill,
            label,
            action_btn,
            action_cb,
            gen,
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
        *self.action_cb.borrow_mut() = None;
        self.action_btn.set_visible(false);
        self.pill.set_can_target(false);
        self.label.set_text(message);
        set_css_flag(&self.pill, "toast-error", is_error);
        self.pill.set_visible(true);

        self.schedule_hide(duration);
    }

    /// Shows a toast with an inline interactive action button (e.g. "Undo").
    pub fn show_with_action<F: Fn() + 'static>(
        &self,
        message: &str,
        action_label: &str,
        duration: Duration,
        on_action: F,
    ) {
        *self.action_cb.borrow_mut() = Some(Box::new(on_action));
        self.label.set_text(message);
        self.action_btn.set_label(action_label);
        self.action_btn.set_visible(true);
        self.pill.remove_css_class("toast-error");
        self.pill.set_can_target(true);
        self.pill.set_visible(true);

        self.schedule_hide(duration);
    }

    fn schedule_hide(&self, duration: Duration) {
        let next = self.gen.get().wrapping_add(1);
        self.gen.set(next);
        let gen_c = self.gen.clone();
        let pill_c = self.pill.clone();
        let btn_c = self.action_btn.clone();
        let cb_c = self.action_cb.clone();
        glib::timeout_add_local_once(duration, move || {
            if gen_c.get() == next {
                pill_c.set_visible(false);
                pill_c.set_can_target(false);
                btn_c.set_visible(false);
                *cb_c.borrow_mut() = None;
            }
        });
    }
}
