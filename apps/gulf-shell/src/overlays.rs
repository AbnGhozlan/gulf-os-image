use gtk::prelude::*;
use gtk::{
    gdk, glib, graphene, Align, Application, ApplicationWindow, Box as GtkBox, EventControllerKey,
    GestureClick, Orientation, PropagationPhase, Revealer, RevealerTransitionType, Widget,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const REVEAL_MS: u32 = 180;

#[derive(Clone, Copy)]
pub enum CardAnchor {
    BottomCenter,
    BottomLeft,
    BottomRight,
}

#[derive(Clone)]
pub struct OverlayHost {
    pub window: ApplicationWindow,
    pub revealer: Revealer,
    is_open: Rc<Cell<bool>>,
    gen: Rc<Cell<u64>>,
    on_close_notify: Rc<dyn Fn()>,
}

impl OverlayHost {
    pub fn new<W, F>(
        app: &Application,
        namespace: &str,
        anchor: CardAnchor,
        card: &W,
        on_close_notify: F,
    ) -> Self
    where
        W: IsA<Widget> + Clone + 'static,
        F: Fn() + 'static,
    {
        let window = ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        window.add_css_class("transparent-window");

        window.init_layer_shell();
        window.set_namespace(Some(namespace));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::Exclusive);

        let backdrop = GtkBox::new(Orientation::Vertical, 0);
        backdrop.set_hexpand(true);
        backdrop.set_vexpand(true);
        backdrop.add_css_class("overlay-backdrop");

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::SlideUp);
        revealer.set_transition_duration(REVEAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_vexpand(true);
        revealer.set_hexpand(true);
        revealer.set_valign(Align::End);
        revealer.set_margin_bottom(60);

        match anchor {
            CardAnchor::BottomCenter => {
                revealer.set_halign(Align::Center);
            }
            CardAnchor::BottomLeft => {
                revealer.set_halign(Align::Start);
                revealer.set_margin_start(12);
            }
            CardAnchor::BottomRight => {
                revealer.set_halign(Align::End);
                revealer.set_margin_end(12);
            }
        }

        revealer.set_child(Some(card));
        backdrop.append(&revealer);
        window.set_child(Some(&backdrop));
        window.set_visible(false);

        let host = Self {
            window: window.clone(),
            revealer,
            is_open: Rc::new(Cell::new(false)),
            gen: Rc::new(Cell::new(0)),
            on_close_notify: Rc::new(on_close_notify),
        };

        // Click-outside-to-close on transparent fullscreen backdrop
        let click = GestureClick::new();
        click.set_button(1);
        {
            let host_c = host.clone();
            let card_widget = card.clone().upcast::<Widget>();
            let backdrop_c = backdrop.clone();
            click.connect_released(move |_, _, x, y| {
                if !host_c.is_open() {
                    return;
                }
                if let Some(bounds) = card_widget.compute_bounds(&backdrop_c) {
                    let pt = graphene::Point::new(x as f32, y as f32);
                    if bounds.contains_point(&pt) {
                        return;
                    }
                }
                host_c.close();
            });
        }
        backdrop.add_controller(click);

        // Escape key handler (capture phase so it works even when an Entry is focused)
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);
        {
            let host_c = host.clone();
            key_ctrl.connect_key_pressed(move |_, keyval, _, _| {
                if keyval == gdk::Key::Escape && host_c.is_open() {
                    host_c.close();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        window.add_controller(key_ctrl);

        host
    }

    pub fn is_open(&self) -> bool {
        self.is_open.get()
    }

    pub fn open<F>(&self, after_show: F)
    where
        F: Fn() + 'static,
    {
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.is_open.set(true);

        self.revealer.set_reveal_child(false);
        self.window.set_visible(true);
        self.window.present();

        let rev = self.revealer.clone();
        let gen_cell = self.gen.clone();
        glib::idle_add_local_once(move || {
            if gen_cell.get() == next_gen {
                rev.set_reveal_child(true);
                after_show();
            }
        });
    }

    pub fn close(&self) {
        if !self.is_open.get() {
            return;
        }
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.is_open.set(false);
        self.revealer.set_reveal_child(false);
        (self.on_close_notify)();

        let win = self.window.clone();
        let gen_cell = self.gen.clone();
        glib::timeout_add_local_once(Duration::from_millis((REVEAL_MS + 15) as u64), move || {
            if gen_cell.get() == next_gen {
                win.set_visible(false);
            }
        });
    }

    pub fn close_immediate(&self) {
        if !self.is_open.get() && !self.window.is_visible() {
            return;
        }
        let next_gen = self.gen.get().wrapping_add(1);
        self.gen.set(next_gen);
        self.is_open.set(false);
        self.revealer.set_reveal_child(false);
        self.window.set_visible(false);
    }
}
