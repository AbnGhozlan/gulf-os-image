use crate::ipc::OsdKind;
use crate::sysinfo;
use gtk::prelude::*;
use gtk::{
    glib, Align, Application, ApplicationWindow, Box as GtkBox, Image, Label, Orientation,
    ProgressBar, Revealer, RevealerTransitionType,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const OSD_REVEAL_MS: u32 = 180;
const OSD_TIMEOUT_MS: u64 = 1500;

#[derive(Clone)]
pub struct OsdPill {
    window: ApplicationWindow,
    revealer: Revealer,
    icon: Image,
    bar: ProgressBar,
    label: Label,
    gen: Rc<Cell<u64>>,
}

impl OsdPill {
    pub fn new(app: &Application) -> Self {
        let window = ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();
        window.add_css_class("transparent-window");

        window.init_layer_shell();
        window.set_namespace(Some("gulf-shell-osd"));
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Bottom, true);
        window.set_margin(Edge::Bottom, 64);
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        let pill = GtkBox::new(Orientation::Horizontal, 12);
        pill.add_css_class("glass-pill-card");
        pill.add_css_class("osd-pill-card");
        pill.set_valign(Align::Center);

        let icon = Image::from_icon_name("audio-volume-high-symbolic");
        icon.set_pixel_size(18);
        icon.add_css_class("osd-icon");

        let bar = ProgressBar::new();
        bar.add_css_class("osd-progress");
        bar.set_valign(Align::Center);

        let label = Label::new(Some("50%"));
        label.add_css_class("osd-label");
        label.set_xalign(1.0);

        pill.append(&icon);
        pill.append(&bar);
        pill.append(&label);

        let revealer = Revealer::new();
        revealer.set_transition_type(RevealerTransitionType::Crossfade);
        revealer.set_transition_duration(OSD_REVEAL_MS);
        revealer.set_reveal_child(false);
        revealer.set_child(Some(&pill));

        window.set_child(Some(&revealer));
        window.set_visible(false);

        Self {
            window,
            revealer,
            icon,
            bar,
            label,
            gen: Rc::new(Cell::new(0)),
        }
    }

    pub fn show(&self, kind: OsdKind) {
        match kind {
            OsdKind::Volume => {
                let (vol, muted) = sysinfo::get_volume();
                self.icon
                    .set_icon_name(Some(sysinfo::volume_icon_name(vol, muted)));
                if muted {
                    self.bar.set_fraction(0.0);
                    self.label.set_text("Muted");
                } else {
                    self.bar.set_fraction((vol / 100.0).clamp(0.0, 1.0));
                    self.label.set_text(&format!("{}%", vol.round() as u32));
                }
            }
            OsdKind::Brightness => {
                self.icon.set_icon_name(Some("display-brightness-symbolic"));
                if let Some(bright) = sysinfo::get_brightness() {
                    self.bar.set_fraction((bright / 100.0).clamp(0.0, 1.0));
                    self.label.set_text(&format!("{}%", bright.round() as u32));
                } else {
                    self.bar.set_fraction(1.0);
                    self.label.set_text("N/A");
                }
            }
        }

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
        glib::timeout_add_local_once(Duration::from_millis(OSD_TIMEOUT_MS), move || {
            if gen_hide.get() != next_gen {
                return;
            }
            rev_hide.set_reveal_child(false);
            let win_final = win_hide.clone();
            let gen_final = gen_hide.clone();
            glib::timeout_add_local_once(
                Duration::from_millis((OSD_REVEAL_MS + 15) as u64),
                move || {
                    if gen_final.get() == next_gen {
                        win_final.set_visible(false);
                    }
                },
            );
        });
    }
}
