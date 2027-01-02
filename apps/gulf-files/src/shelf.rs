//! Floating Drop Shelf — completely hidden when empty, collects files across folders.

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Popover};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const MAX_VISIBLE_CHIPS: usize = 6;

pub struct ShelfCallbacks {
    pub on_move_all: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_copy_all: Rc<dyn Fn(Vec<PathBuf>)>,
    pub on_archive: Rc<dyn Fn(Vec<PathBuf>, bool)>,
}

#[derive(Clone)]
pub struct DropShelf {
    root: GtkBox,
    count_lbl: Label,
    chips_box: GtkBox,
    items: Rc<RefCell<Vec<PathBuf>>>,
}

impl DropShelf {
    pub fn new(callbacks: ShelfCallbacks) -> Self {
        let root = GtkBox::new(Orientation::Horizontal, 10);
        root.add_css_class("drop-shelf-bar");
        root.set_valign(Align::End);
        root.set_hexpand(true);
        root.set_visible(false);

        let count_lbl = Label::new(None);
        count_lbl.add_css_class("shelf-count-badge");
        count_lbl.set_valign(Align::Center);

        let chips_box = GtkBox::new(Orientation::Horizontal, 6);
        chips_box.set_hexpand(true);
        chips_box.set_valign(Align::Center);

        let actions = GtkBox::new(Orientation::Horizontal, 6);
        actions.set_halign(Align::End);
        actions.set_valign(Align::Center);

        let items: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(Vec::new()));

        let move_btn = Button::with_label("Move All Here");
        move_btn.add_css_class("shelf-action-btn");
        {
            let items_c = items.clone();
            let cb = callbacks.on_move_all.clone();
            move_btn.connect_clicked(move |_| {
                let list = items_c.borrow().clone();
                if !list.is_empty() {
                    cb(list);
                }
            });
        }

        let copy_btn = Button::with_label("Copy All Here");
        copy_btn.add_css_class("shelf-action-btn");
        {
            let items_c = items.clone();
            let cb = callbacks.on_copy_all.clone();
            copy_btn.connect_clicked(move |_| {
                let list = items_c.borrow().clone();
                if !list.is_empty() {
                    cb(list);
                }
            });
        }

        let archive_btn = Button::with_label("Archive ▾");
        archive_btn.add_css_class("shelf-action-btn");
        {
            let items_c = items.clone();
            let cb = callbacks.on_archive.clone();
            let popover_slot: Rc<RefCell<Option<Popover>>> = Rc::new(RefCell::new(None));
            archive_btn.connect_clicked(move |btn| {
                let old_pop = { popover_slot.borrow_mut().take() };
                if let Some(old) = old_pop {
                    old.popdown();
                    old.unparent();
                }
                let pop = Popover::new();
                pop.add_css_class("context-popover");
                pop.set_has_arrow(false);
                pop.set_parent(btn);

                let box_v = GtkBox::new(Orientation::Vertical, 2);

                let tar_btn = Button::with_label("Create .tar.gz here");
                tar_btn.add_css_class("context-menu-btn");
                {
                    let pop_c = pop.clone();
                    let items_t = items_c.clone();
                    let cb_t = cb.clone();
                    tar_btn.connect_clicked(move |_| {
                        pop_c.popdown();
                        let list = items_t.borrow().clone();
                        if !list.is_empty() {
                            cb_t(list, false);
                        }
                    });
                }

                let zip_btn = Button::with_label("Create .zip here");
                zip_btn.add_css_class("context-menu-btn");
                {
                    let pop_c = pop.clone();
                    let items_z = items_c.clone();
                    let cb_z = cb.clone();
                    zip_btn.connect_clicked(move |_| {
                        pop_c.popdown();
                        let list = items_z.borrow().clone();
                        if !list.is_empty() {
                            cb_z(list, true);
                        }
                    });
                }

                box_v.append(&tar_btn);
                box_v.append(&zip_btn);
                pop.set_child(Some(&box_v));
                *popover_slot.borrow_mut() = Some(pop.clone());
                pop.popup();
            });
        }

        let clear_btn = Button::with_label("Clear");
        clear_btn.add_css_class("shelf-action-btn");
        let shelf_for_clear = Self {
            root: root.clone(),
            count_lbl: count_lbl.clone(),
            chips_box: chips_box.clone(),
            items: items.clone(),
        };
        clear_btn.connect_clicked(move |_| {
            shelf_for_clear.clear();
        });

        actions.append(&move_btn);
        actions.append(&copy_btn);
        actions.append(&archive_btn);
        actions.append(&clear_btn);

        root.append(&count_lbl);
        root.append(&chips_box);
        root.append(&actions);

        Self {
            root,
            count_lbl,
            chips_box,
            items,
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }

    #[allow(dead_code)]
    pub fn items(&self) -> Vec<PathBuf> {
        self.items.borrow().clone()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.items.borrow().is_empty()
    }

    /// Adds paths to the Drop Shelf (deduplicating existing entries). Returns how many were added.
    pub fn pin_paths(&self, paths: &[PathBuf]) -> usize {
        let mut added = 0usize;
        {
            let mut guard = self.items.borrow_mut();
            for p in paths {
                if p.exists() && !guard.contains(p) {
                    guard.push(p.clone());
                    added += 1;
                }
            }
        }
        if added > 0 {
            self.rebuild();
        }
        added
    }

    pub fn remove_path(&self, target: &Path) {
        self.items.borrow_mut().retain(|p| p != target);
        self.rebuild();
    }

    pub fn clear(&self) {
        self.items.borrow_mut().clear();
        self.rebuild();
    }

    fn rebuild(&self) {
        while let Some(child) = self.chips_box.first_child() {
            self.chips_box.remove(&child);
        }

        let snapshot = self.items.borrow().clone();
        if snapshot.is_empty() {
            self.root.set_visible(false);
            return;
        }

        self.count_lbl.set_text(&format!("Shelf · {}", snapshot.len()));

        for path in snapshot.iter().take(MAX_VISIBLE_CHIPS) {
            let chip = GtkBox::new(Orientation::Horizontal, 4);
            chip.add_css_class("shelf-chip");
            chip.set_valign(Align::Center);

            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("item");
            let lbl = Label::new(Some(name));
            lbl.add_css_class("shelf-chip-label");
            lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
            lbl.set_max_width_chars(18);

            let rm = Button::with_label("×");
            rm.add_css_class("shelf-chip-remove");
            let shelf_c = self.clone();
            let p_c = path.clone();
            rm.connect_clicked(move |_| {
                shelf_c.remove_path(&p_c);
            });

            chip.append(&lbl);
            chip.append(&rm);
            self.chips_box.append(&chip);
        }

        if snapshot.len() > MAX_VISIBLE_CHIPS {
            let extra = Label::new(Some(&format!("+{} more", snapshot.len() - MAX_VISIBLE_CHIPS)));
            extra.add_css_class("file-meta-label");
            self.chips_box.append(&extra);
        }

        self.root.set_visible(true);
    }
}
