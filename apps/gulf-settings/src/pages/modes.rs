use crate::state::{self, EntryMode};
use crate::widgets::{
    make_page_scroll, pass_scroll_to_parent,
    make_page_header, make_section_card, show_toast, HelpActionButton, QuickGuide,
};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Adjustment, Align, Box as GtkBox, Entry, Label, Orientation, Scale, ScrolledWindow,
    SpinButton, Switch,
};
use std::cell::RefCell;
use std::rc::Rc;

struct ModeDraft {
    id: String,
    icon_entry: Entry,
    name_entry: Entry,
    apps_entry: Entry,
    dnd_switch: Switch,
    brightness_switch: Switch,
    brightness_scale: Scale,
    focus_spin: SpinButton,
}

impl ModeDraft {
    fn to_entry_mode(&self, existing: &[EntryMode], idx: usize) -> EntryMode {
        let raw_name = self.name_entry.text().trim().to_string();
        let name = if raw_name.is_empty() {
            format!("Mode {}", idx + 1)
        } else {
            raw_name
        };

        let raw_icon = self.icon_entry.text().trim().to_string();
        let icon = if raw_icon.is_empty() {
            "🌊".to_string()
        } else {
            raw_icon
        };

        let apps: Vec<String> = self
            .apps_entry
            .text()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let brightness = if self.brightness_switch.is_active() {
            Some(self.brightness_scale.value().round().clamp(10.0, 100.0) as u8)
        } else {
            None
        };

        let id = if self.id.trim().is_empty() {
            state::slugify_mode_id(&name, existing, Some(idx))
        } else {
            self.id.clone()
        };

        EntryMode {
            id,
            name,
            icon,
            apps,
            dnd: self.dnd_switch.is_active(),
            brightness,
            focus_timer_mins: self.focus_spin.value_as_int().max(0) as u32,
        }
    }
}

fn collect_modes(drafts: &[ModeDraft]) -> Vec<EntryMode> {
    let mut result: Vec<EntryMode> = Vec::with_capacity(drafts.len());
    for (idx, d) in drafts.iter().enumerate() {
        let mode = d.to_entry_mode(&result, idx);
        result.push(mode);
    }
    result
}

fn render_mode_cards(
    container: &GtkBox,
    modes_data: &Rc<RefCell<Vec<EntryMode>>>,
    drafts_slot: &Rc<RefCell<Vec<ModeDraft>>>,
    guide: &QuickGuide,
    toast: &Label,
) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    drafts_slot.borrow_mut().clear();

    let modes_snapshot = modes_data.borrow().clone();
    let total = modes_snapshot.len();

    for (idx, mode) in modes_snapshot.iter().enumerate() {
        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class("mode-card");

        // Top row: Icon + Name + Delete button
        let top_row = GtkBox::new(Orientation::Horizontal, 8);
        top_row.set_valign(Align::Center);

        let icon_entry = Entry::new();
        icon_entry.set_text(&mode.icon);
        icon_entry.set_width_chars(3);
        icon_entry.set_max_length(8);
        icon_entry.add_css_class("field-entry");
        icon_entry.add_css_class("icon-entry");
        gtk4::prelude::EntryExt::set_alignment(&icon_entry, 0.5);

        let name_entry = Entry::new();
        name_entry.set_text(&mode.name);
        name_entry.set_placeholder_text(Some("Mode name (e.g. Work Mode)"));
        name_entry.set_hexpand(true);
        name_entry.add_css_class("field-entry");

        let del_btn = HelpActionButton::new(
            guide,
            "Delete",
            "Delete Mode",
            "",
            None,
            "danger-btn",
        );
        del_btn.button().set_sensitive(total > 1);

        let container_del = container.clone();
        let data_del = modes_data.clone();
        let drafts_del = drafts_slot.clone();
        let guide_del = guide.clone();
        let toast_del = toast.clone();
        del_btn.button().connect_clicked(move |_| {
            let mut current = collect_modes(&drafts_del.borrow());
            if current.len() <= 1 || idx >= current.len() {
                show_toast(&toast_del, "Keep at least one entry mode.", true);
                return;
            }
            current.remove(idx);
            *data_del.borrow_mut() = current;
            render_mode_cards(&container_del, &data_del, &drafts_del, &guide_del, &toast_del);
        });

        top_row.append(&icon_entry);
        top_row.append(&name_entry);
        top_row.append(del_btn.button());
        card.append(&top_row);

        // Startup Apps row
        let apps_row = GtkBox::new(Orientation::Horizontal, 10);
        apps_row.set_valign(Align::Center);
        let apps_lbl = Label::new(Some("Startup Apps"));
        apps_lbl.add_css_class("field-label");
        apps_lbl.set_width_chars(14);
        apps_lbl.set_halign(Align::Start);
        apps_lbl.set_xalign(0.0);

        let apps_entry = Entry::new();
        apps_entry.set_text(&mode.apps.join(", "));
        apps_entry.set_placeholder_text(Some("brave-browser, foot (comma-separated)"));
        apps_entry.set_hexpand(true);
        apps_entry.add_css_class("field-entry");
        apps_row.append(&apps_lbl);
        apps_row.append(&apps_entry);
        card.append(&apps_row);

        // Bottom controls: DND + Focus Timer + Optional Brightness
        let opts_row = GtkBox::new(Orientation::Horizontal, 16);
        opts_row.set_valign(Align::Center);

        // DND toggle
        let dnd_box = GtkBox::new(Orientation::Horizontal, 6);
        dnd_box.set_valign(Align::Center);
        let dnd_lbl = Label::new(Some("Do Not Disturb"));
        dnd_lbl.add_css_class("setting-subtitle");
        let dnd_switch = Switch::new();
        dnd_switch.set_active(mode.dnd);
        dnd_box.append(&dnd_lbl);
        dnd_box.append(&dnd_switch);
        guide.attach_hover(
            &dnd_box,
            "Do Not Disturb",
            "Silences desktop notifications automatically while this mode is active.\nApplies when launching this mode.",
    );

        // Focus Timer
        let focus_box = GtkBox::new(Orientation::Horizontal, 6);
        focus_box.set_valign(Align::Center);
        let focus_lbl = Label::new(Some("Focus Timer (min)"));
        focus_lbl.add_css_class("setting-subtitle");
        let focus_adj = Adjustment::new(mode.focus_timer_mins as f64, 0.0, 240.0, 5.0, 15.0, 0.0);
        let focus_spin = SpinButton::new(Some(&focus_adj), 1.0, 0);
        focus_spin.set_width_chars(4);
        pass_scroll_to_parent(&focus_spin);
        focus_box.append(&focus_lbl);
        focus_box.append(&focus_spin);
        guide.attach_hover(
            &focus_box,
            "Focus Timer",
            "Starts a countdown timer in minutes upon entering this mode (0 disables it).\nUseful for Pomodoro work sprints.",
    );

        // Brightness override
        let bright_box = GtkBox::new(Orientation::Horizontal, 6);
        bright_box.set_valign(Align::Center);
        bright_box.set_hexpand(true);
        let bright_lbl = Label::new(Some("Brightness"));
        bright_lbl.add_css_class("setting-subtitle");
        let bright_switch = Switch::new();
        bright_switch.set_active(mode.brightness.is_some());
        let bright_adj = Adjustment::new(
            mode.brightness.unwrap_or(65) as f64,
            10.0,
            100.0,
            5.0,
            10.0,
            0.0,
        );
        let bright_scale = Scale::new(Orientation::Horizontal, Some(&bright_adj));
        bright_scale.set_draw_value(true);
        bright_scale.set_value_pos(gtk::PositionType::Right);
        bright_scale.set_hexpand(true);
        bright_scale.set_digits(0);
        bright_scale.set_sensitive(mode.brightness.is_some());
        pass_scroll_to_parent(&bright_scale);

        let scale_c = bright_scale.clone();
        bright_switch.connect_state_set(move |_, active| {
            scale_c.set_sensitive(active);
            glib::Propagation::Proceed
        });

        bright_box.append(&bright_lbl);
        bright_box.append(&bright_switch);
        bright_box.append(&bright_scale);

        opts_row.append(&dnd_box);
        opts_row.append(&focus_box);
        opts_row.append(&bright_box);
        card.append(&opts_row);

        container.append(&card);
        drafts_slot.borrow_mut().push(ModeDraft {
            id: mode.id.clone(),
            icon_entry,
            name_entry,
            apps_entry,
            dnd_switch,
            brightness_switch: bright_switch,
            brightness_scale: bright_scale,
            focus_spin,
        });
    }
}

pub fn build_page(guide: &QuickGuide) -> ScrolledWindow {
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

    body.append(&make_page_header(
        "Entry Modes",
        "Design pre-login & desktop modes that open your apps, silence alerts, and tune focus.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let modes_data = Rc::new(RefCell::new(state::load_or_seed_modes()));
    let drafts_slot: Rc<RefCell<Vec<ModeDraft>>> = Rc::new(RefCell::new(Vec::new()));

    let wrapper = make_section_card(
        "Configured Modes",
        Some("Synced automatically as 0644 to /var/lib/gulf-os/greeter-state/modes.json on save."),
    );

    let cards_box = GtkBox::new(Orientation::Vertical, 10);
    render_mode_cards(&cards_box, &modes_data, &drafts_slot, guide, &toast);
    wrapper.append(&cards_box);
    body.append(&wrapper);

    // Footer actions: Add Mode + Save Modes
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.set_margin_top(4);

    let add_btn = HelpActionButton::new(
        guide,
        "+ Add Mode",
        "Add Entry Mode",
        "",
        None,
        "action-btn",
    );

    let spacer = GtkBox::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    let save_btn = HelpActionButton::new(
        guide,
        "Save Modes",
        "Save Modes",
        "",
        None,
        "primary-btn",
    );

    {
        let cards_c = cards_box.clone();
        let data_c = modes_data.clone();
        let drafts_c = drafts_slot.clone();
        let guide_c = guide.clone();
        let toast_c = toast.clone();
        add_btn.button().connect_clicked(move |_| {
            let mut current = collect_modes(&drafts_c.borrow());
            let name = format!("Mode {}", current.len() + 1);
            let id = state::slugify_mode_id(&name, &current, None);
            current.push(EntryMode {
                id,
                name,
                icon: "✨".to_string(),
                apps: Vec::new(),
                dnd: false,
                brightness: None,
                focus_timer_mins: 0,
            });
            *data_c.borrow_mut() = current;
            render_mode_cards(&cards_c, &data_c, &drafts_c, &guide_c, &toast_c);
        });
    }

    {
        let drafts_c = drafts_slot.clone();
        let data_c = modes_data.clone();
        let toast_c = toast.clone();
        save_btn.button().connect_clicked(move |_| {
            let collected = collect_modes(&drafts_c.borrow());
            if collected.is_empty() {
                show_toast(&toast_c, "Add at least one mode before saving.", true);
                return;
            }
            match state::save_modes(&collected) {
                Ok(()) => {
                    *data_c.borrow_mut() = collected;
                    show_toast(
                        &toast_c,
                        "Saved modes & synced 0644 copy to greeter state.",
                        false,
                    );
                }
                Err(err) => show_toast(&toast_c, &err, true),
            }
        });
    }

    footer.append(add_btn.button());
    footer.append(&spacer);
    footer.append(save_btn.button());
    body.append(&footer);

    scroll.set_child(Some(&body));
    scroll
}
