use crate::desktop_entries::{build_icon_image, scan_desktop_entries, DesktopEntry};
use crate::overlays::{CardAnchor, OverlayHost};
use gtk::prelude::*;
use gtk::{
    pango, Align, Application, Box as GtkBox, Button, Entry, FlowBox, Image, Justification, Label,
    Orientation, PolicyType, ScrolledWindow, SelectionMode,
};
use gtk4 as gtk;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub struct LauncherOverlay {
    pub host: OverlayHost,
    search_entry: Entry,
    grid: FlowBox,
    empty_label: Label,
    all_entries: Rc<RefCell<Vec<DesktopEntry>>>,
    filtered_entries: Rc<RefCell<Vec<DesktopEntry>>>,
}

impl LauncherOverlay {
    pub fn new<F>(
        app: &Application,
        shared_entries: Rc<RefCell<Vec<DesktopEntry>>>,
        on_close_notify: F,
    ) -> Self
    where
        F: Fn() + 'static,
    {
        let card = GtkBox::new(Orientation::Vertical, 14);
        card.add_css_class("glass-card");
        card.add_css_class("launcher-card");
        card.set_width_request(680);

        // Search pill bar
        let search_box = GtkBox::new(Orientation::Horizontal, 10);
        search_box.add_css_class("launcher-search-box");
        search_box.set_hexpand(true);

        let search_icon = Image::from_icon_name("system-search-symbolic");
        search_icon.set_pixel_size(16);
        search_icon.add_css_class("launcher-search-icon");

        let search_entry = Entry::new();
        search_entry.set_placeholder_text(Some("Search apps..."));
        search_entry.set_hexpand(true);
        search_entry.add_css_class("launcher-search-entry");

        search_box.append(&search_icon);
        search_box.append(&search_entry);

        // 5-column scrollable icon grid
        let grid = FlowBox::new();
        grid.add_css_class("launcher-grid");
        grid.set_min_children_per_line(5);
        grid.set_max_children_per_line(5);
        grid.set_homogeneous(true);
        grid.set_column_spacing(8);
        grid.set_row_spacing(10);
        grid.set_selection_mode(SelectionMode::None);
        grid.set_valign(Align::Start);

        let empty_label = Label::new(Some("No matching applications"));
        empty_label.add_css_class("launcher-empty-label");
        empty_label.set_visible(false);

        let grid_holder = GtkBox::new(Orientation::Vertical, 0);
        grid_holder.append(&grid);
        grid_holder.append(&empty_label);

        let scroller = ScrolledWindow::new();
        scroller.add_css_class("launcher-scroll");
        scroller.set_hscrollbar_policy(PolicyType::Never);
        scroller.set_vscrollbar_policy(PolicyType::Automatic);
        scroller.set_min_content_height(340);
        scroller.set_max_content_height(420);
        scroller.set_propagate_natural_height(true);
        scroller.set_child(Some(&grid_holder));

        card.append(&search_box);
        card.append(&scroller);

        let host = OverlayHost::new(
            app,
            "gulf-shell-launcher",
            CardAnchor::BottomCenter,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host,
            search_entry: search_entry.clone(),
            grid,
            empty_label,
            all_entries: shared_entries,
            filtered_entries: Rc::new(RefCell::new(Vec::new())),
        };

        // Live search filtering
        {
            let ov = overlay.clone();
            search_entry.connect_changed(move |entry| {
                ov.populate(&entry.text());
            });
        }

        // Pressing Enter launches the top match
        {
            let ov = overlay.clone();
            search_entry.connect_activate(move |_| {
                let top = ov.filtered_entries.borrow().first().cloned();
                if let Some(app_entry) = top {
                    ov.host.close();
                    app_entry.launch();
                }
            });
        }

        overlay.populate("");
        overlay
    }

    pub fn open(&self) {
        // Refresh desktop entries cleanly on open so newly installed apps appear immediately.
        let fresh = scan_desktop_entries();
        if !fresh.is_empty() {
            *self.all_entries.borrow_mut() = fresh;
        }
        self.search_entry.set_text("");
        self.populate("");

        let entry = self.search_entry.clone();
        self.host.open(move || {
            entry.grab_focus();
        });
    }

    fn populate(&self, query: &str) {
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }

        let query_lower = query.trim().to_ascii_lowercase();
        let entries = self.all_entries.borrow();
        let mut ranked: Vec<(u8, DesktopEntry)> = entries
            .iter()
            .filter_map(|e| e.matches_query(&query_lower).map(|rank| (rank, e.clone())))
            .collect();

        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                a.1.name
                    .to_ascii_lowercase()
                    .cmp(&b.1.name.to_ascii_lowercase())
            })
        });

        let matched: Vec<DesktopEntry> = ranked.into_iter().map(|(_, e)| e).collect();
        self.empty_label.set_visible(matched.is_empty());

        for (idx, item) in matched.iter().enumerate() {
            let btn = Button::new();
            btn.add_css_class("launcher-app-btn");
            if idx == 0 && !query_lower.is_empty() {
                btn.add_css_class("top-match");
            }
            if !item.comment.is_empty() {
                btn.set_tooltip_text(Some(&item.comment));
            } else {
                btn.set_tooltip_text(Some(&item.name));
            }

            let tile = GtkBox::new(Orientation::Vertical, 6);
            tile.set_halign(Align::Center);
            tile.set_valign(Align::Start);

            let icon = build_icon_image(item.icon.as_deref(), 44);
            icon.set_halign(Align::Center);

            let lbl = Label::new(Some(&item.name));
            lbl.add_css_class("launcher-app-label");
            lbl.set_justify(Justification::Center);
            lbl.set_halign(Align::Center);
            lbl.set_ellipsize(pango::EllipsizeMode::End);
            lbl.set_max_width_chars(12);
            lbl.set_lines(2);
            lbl.set_wrap(true);
            lbl.set_wrap_mode(pango::WrapMode::WordChar);

            tile.append(&icon);
            tile.append(&lbl);
            btn.set_child(Some(&tile));

            let app_clone = item.clone();
            let host_c = self.host.clone();
            btn.connect_clicked(move |_| {
                host_c.close();
                app_clone.launch();
            });

            self.grid.insert(&btn, -1);
        }

        *self.filtered_entries.borrow_mut() = matched;
    }
}
