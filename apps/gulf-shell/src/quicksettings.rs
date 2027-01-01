use crate::overlays::{CardAnchor, OverlayHost};
use crate::sysinfo;
use gtk::prelude::*;
use gtk::{Align, Application, Box as GtkBox, Button, Image, Label, Orientation, Scale};
use gtk4 as gtk;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
pub struct QuickSettingsOverlay {
    pub host: OverlayHost,
    vol_icon: Image,
    vol_scale: Scale,
    vol_label: Label,
    bright_row: GtkBox,
    bright_scale: Scale,
    bright_label: Label,
    syncing: Rc<Cell<bool>>,
}

impl QuickSettingsOverlay {
    pub fn new<F>(app: &Application, on_close_notify: F) -> Self
    where
        F: Fn() + 'static,
    {
        let syncing = Rc::new(Cell::new(false));

        let card = GtkBox::new(Orientation::Vertical, 12);
        card.add_css_class("glass-card");
        card.add_css_class("quicksettings-card");
        card.set_width_request(320);

        // Header
        let header_box = GtkBox::new(Orientation::Vertical, 2);
        let title = Label::new(Some("Quick Settings"));
        title.add_css_class("panel-header-title");
        title.set_halign(Align::Start);
        let subtitle = Label::new(Some("Audio, display, and power"));
        subtitle.add_css_class("panel-header-sub");
        subtitle.set_halign(Align::Start);
        header_box.append(&title);
        header_box.append(&subtitle);

        // Volume row
        let vol_row = GtkBox::new(Orientation::Horizontal, 8);
        vol_row.add_css_class("qs-row");

        let vol_icon = Image::from_icon_name("audio-volume-high-symbolic");
        vol_icon.set_pixel_size(18);
        let vol_mute_btn = Button::new();
        vol_mute_btn.add_css_class("qs-icon-btn");
        vol_mute_btn.set_tooltip_text(Some("Mute / Unmute"));
        vol_mute_btn.set_child(Some(&vol_icon));

        let vol_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        vol_scale.add_css_class("qs-scale");
        vol_scale.set_draw_value(false);
        vol_scale.set_hexpand(true);

        let vol_label = Label::new(Some("50%"));
        vol_label.add_css_class("qs-value-label");
        vol_label.set_xalign(1.0);

        vol_row.append(&vol_mute_btn);
        vol_row.append(&vol_scale);
        vol_row.append(&vol_label);

        // Brightness row
        let bright_row = GtkBox::new(Orientation::Horizontal, 8);
        bright_row.add_css_class("qs-row");

        let bright_icon = Image::from_icon_name("display-brightness-symbolic");
        bright_icon.set_pixel_size(18);
        let bright_icon_wrap = GtkBox::new(Orientation::Horizontal, 0);
        bright_icon_wrap.add_css_class("qs-icon-btn");
        bright_icon_wrap.set_halign(Align::Center);
        bright_icon_wrap.set_valign(Align::Center);
        bright_icon_wrap.append(&bright_icon);

        let bright_scale = Scale::with_range(Orientation::Horizontal, 5.0, 100.0, 1.0);
        bright_scale.add_css_class("qs-scale");
        bright_scale.set_draw_value(false);
        bright_scale.set_hexpand(true);

        let bright_label = Label::new(Some("100%"));
        bright_label.add_css_class("qs-value-label");
        bright_label.set_xalign(1.0);

        bright_row.append(&bright_icon_wrap);
        bright_row.append(&bright_scale);
        bright_row.append(&bright_label);

        // Power controls (Lock, Reboot, Shutdown)
        let power_row = GtkBox::new(Orientation::Horizontal, 8);
        power_row.set_homogeneous(true);

        let lock_btn = make_power_btn("system-lock-screen-symbolic", "Lock", false);
        let reboot_btn = make_power_btn("system-reboot-symbolic", "Reboot", false);
        let shutdown_btn = make_power_btn("system-shutdown-symbolic", "Shutdown", true);

        power_row.append(&lock_btn);
        power_row.append(&reboot_btn);
        power_row.append(&shutdown_btn);

        card.append(&header_box);
        card.append(&vol_row);
        card.append(&bright_row);
        card.append(&power_row);

        let host = OverlayHost::new(
            app,
            "gulf-shell-quicksettings",
            CardAnchor::BottomRight,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host: host.clone(),
            vol_icon: vol_icon.clone(),
            vol_scale: vol_scale.clone(),
            vol_label: vol_label.clone(),
            bright_row: bright_row.clone(),
            bright_scale: bright_scale.clone(),
            bright_label: bright_label.clone(),
            syncing: syncing.clone(),
        };

        // Volume slider change
        {
            let syncing_c = syncing.clone();
            let v_icon = vol_icon.clone();
            let v_lbl = vol_label.clone();
            vol_scale.connect_value_changed(move |scale| {
                if syncing_c.get() {
                    return;
                }
                let pct = scale.value().round();
                sysinfo::set_volume(pct);
                v_icon.set_icon_name(Some(sysinfo::volume_icon_name(pct, false)));
                v_lbl.set_text(&format!("{}%", pct as u32));
            });
        }

        // Mute button click
        {
            let ov = overlay.clone();
            vol_mute_btn.connect_clicked(move |_| {
                sysinfo::toggle_mute();
                ov.refresh_controls();
            });
        }

        // Brightness slider change
        {
            let syncing_c = syncing.clone();
            let b_lbl = bright_label.clone();
            bright_scale.connect_value_changed(move |scale| {
                if syncing_c.get() {
                    return;
                }
                let pct = scale.value().round();
                sysinfo::set_brightness(pct);
                b_lbl.set_text(&format!("{}%", pct as u32));
            });
        }

        // Power actions
        {
            let host_c = host.clone();
            lock_btn.connect_clicked(move |_| {
                host_c.close();
                sysinfo::lock_session();
            });
        }
        {
            let host_c = host.clone();
            reboot_btn.connect_clicked(move |_| {
                host_c.close();
                sysinfo::systemctl_action("reboot");
            });
        }
        {
            let host_c = host;
            shutdown_btn.connect_clicked(move |_| {
                host_c.close();
                sysinfo::systemctl_action("poweroff");
            });
        }

        overlay.refresh_controls();
        overlay
    }

    pub fn open(&self) {
        self.refresh_controls();
        self.host.open(|| {});
    }

    fn refresh_controls(&self) {
        self.syncing.set(true);

        let (vol, muted) = sysinfo::get_volume();
        self.vol_scale.set_value(vol);
        self.vol_icon
            .set_icon_name(Some(sysinfo::volume_icon_name(vol, muted)));
        if muted {
            self.vol_label.set_text("Mute");
        } else {
            self.vol_label.set_text(&format!("{}%", vol.round() as u32));
        }

        if let Some(bright) = sysinfo::get_brightness() {
            self.bright_row.set_visible(true);
            self.bright_scale.set_sensitive(true);
            self.bright_scale.set_value(bright);
            self.bright_label
                .set_text(&format!("{}%", bright.round() as u32));
        } else {
            self.bright_row.set_visible(true);
            self.bright_scale.set_sensitive(false);
            self.bright_scale.set_value(100.0);
            self.bright_label.set_text("N/A");
        }

        self.syncing.set(false);
    }
}

fn make_power_btn(icon_name: &str, text: &str, danger: bool) -> Button {
    let inner = GtkBox::new(Orientation::Vertical, 4);
    inner.set_halign(Align::Center);
    inner.set_valign(Align::Center);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(18);
    let label = Label::new(Some(text));

    inner.append(&icon);
    inner.append(&label);

    let btn = Button::new();
    btn.add_css_class("qs-power-btn");
    if danger {
        btn.add_css_class("power-danger");
    }
    btn.set_child(Some(&inner));
    btn
}
