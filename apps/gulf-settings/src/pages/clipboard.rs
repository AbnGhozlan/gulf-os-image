use crate::state::{self, PinnedSnippet};
use crate::widgets::{
    make_page_header, make_section_card, show_toast, HelpActionButton, QuickGuide, StatusBadge,
};
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Entry, Label, Orientation, PolicyType, ScrolledWindow, TextView, WrapMode,
};
use std::cell::RefCell;
use std::rc::Rc;

fn render_snippets(
    list_box: &GtkBox,
    items: &Rc<RefCell<Vec<PinnedSnippet>>>,
    guide: &QuickGuide,
    toast: &Label,
) {
    while let Some(child) = list_box.first_child() {
        list_box.remove(&child);
    }

    let snapshot = items.borrow().clone();
    if snapshot.is_empty() {
        let empty = Label::new(Some(
            "No pinned snippets yet. Add your email, replies, or frequent commands above.",
        ));
        empty.add_css_class("muted-label");
        empty.set_halign(Align::Start);
        empty.set_xalign(0.0);
        empty.set_wrap(true);
        empty.set_margin_top(6);
        empty.set_margin_bottom(6);
        list_box.append(&empty);
        return;
    }

    for (idx, item) in snapshot.iter().enumerate() {
        let card = GtkBox::new(Orientation::Horizontal, 12);
        card.add_css_class("snippet-card");
        card.set_valign(Align::Center);

        let text_col = GtkBox::new(Orientation::Vertical, 3);
        text_col.set_hexpand(true);

        let title = Label::new(Some(&item.label));
        title.add_css_class("setting-title");
        title.set_halign(Align::Start);
        title.set_xalign(0.0);

        let compact: String = item.content.split_whitespace().collect::<Vec<_>>().join(" ");
        let preview_txt = if compact.chars().count() > 110 {
            let short: String = compact.chars().take(110).collect();
            format!("{}…", short.trim_end())
        } else {
            compact
        };

        let preview = Label::new(Some(&preview_txt));
        preview.add_css_class("snippet-preview");
        preview.set_halign(Align::Start);
        preview.set_xalign(0.0);
        preview.set_wrap(true);

        text_col.append(&title);
        text_col.append(&preview);

        let btn_col = GtkBox::new(Orientation::Horizontal, 6);
        btn_col.set_valign(Align::Center);

        let copy_btn = HelpActionButton::new(
            guide,
            "Copy",
            "Copy Snippet",
            "Copies this snippet directly to your Wayland clipboard via wl-copy.\nReady to paste immediately.",
            Some(StatusBadge::Live),
            "action-btn",
        );
        let content_c = item.content.clone();
        let label_c = item.label.clone();
        let toast_copy = toast.clone();
        copy_btn.button().connect_clicked(move |_| {
            let toast_done = toast_copy.clone();
            let lbl_done = label_c.clone();
            let value = content_c.clone();
            state::spawn_bg(
                move || state::copy_to_clipboard(&value),
                move |res| match res {
                    Ok(()) => show_toast(&toast_done, &format!("Copied \"{}\" to clipboard.", lbl_done), false),
                    Err(err) => show_toast(&toast_done, &err, true),
                },
            );
        });

        let del_btn = HelpActionButton::new(
            guide,
            "Delete",
            "Delete Snippet",
            "Removes this snippet from ~/.config/gulf-os/pinned_clipboard.json immediately.\nDoes not clear your active clipboard.",
            Some(StatusBadge::Safe),
            "danger-btn",
        );
        let items_del = items.clone();
        let list_del = list_box.clone();
        let guide_del = guide.clone();
        let toast_del = toast.clone();
        del_btn.button().connect_clicked(move |_| {
            let mut next = items_del.borrow().clone();
            if idx < next.len() {
                let removed = next.remove(idx);
                match state::save_pinned_clipboard(&next) {
                    Ok(()) => {
                        *items_del.borrow_mut() = next;
                        render_snippets(&list_del, &items_del, &guide_del, &toast_del);
                        show_toast(&toast_del, &format!("Deleted \"{}\".", removed.label), false);
                    }
                    Err(err) => show_toast(&toast_del, &err, true),
                }
            }
        });

        btn_col.append(copy_btn.button());
        btn_col.append(del_btn.button());

        card.append(&text_col);
        card.append(&btn_col);
        list_box.append(&card);
    }
}

pub fn build_page(guide: &QuickGuide) -> ScrolledWindow {
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);

    body.append(&make_page_header(
        "Pinned Clipboard",
        "Keep emails, templates, and favorite commands one click away in your Wayland clipboard.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let items = Rc::new(RefCell::new(state::load_pinned_clipboard()));

    // ── Add Snippet Card ─────────────────────────────────────────────────────
    let add_card = make_section_card(
        "Add Snippet",
        Some("Saved locally in ~/.config/gulf-os/pinned_clipboard.json."),
    );

    let label_entry = Entry::new();
    label_entry.set_placeholder_text(Some("Label (e.g. Work Email, Git Reset, Greeting)"));
    label_entry.add_css_class("field-entry");
    guide.attach_hover(
        &label_entry,
        "Snippet Label",
        "Short title so you can spot the right snippet quickly.\nIf left blank, the first line of the snippet is used.",
        Some(StatusBadge::Live),
    );

    let tv_frame = GtkBox::new(Orientation::Vertical, 0);
    tv_frame.add_css_class("textview-frame");
    let text_view = TextView::new();
    text_view.add_css_class("snippet-textview");
    text_view.set_wrap_mode(WrapMode::WordChar);
    text_view.set_height_request(76);
    tv_frame.append(&text_view);
    guide.attach_hover(
        &text_view,
        "Snippet Content",
        "Paste any reusable text, template, or terminal command here.\nStored privately in your home directory.",
        Some(StatusBadge::Safe),
    );

    let add_row = GtkBox::new(Orientation::Horizontal, 8);
    add_row.set_halign(Align::End);
    let add_btn = HelpActionButton::new(
        guide,
        "+ Add Snippet",
        "Add Snippet",
        "Saves this snippet immediately to ~/.config/gulf-os/pinned_clipboard.json.\nAvailable for one-click copying right away.",
        Some(StatusBadge::Live),
        "primary-btn",
    );
    add_row.append(add_btn.button());

    add_card.append(&label_entry);
    add_card.append(&tv_frame);
    add_card.append(&add_row);
    body.append(&add_card);

    // ── Saved Snippets Card ──────────────────────────────────────────────────
    let saved_card = make_section_card(
        "Saved Snippets",
        Some("Click Copy to send a snippet straight to your clipboard via wl-copy."),
    );
    let list_box = GtkBox::new(Orientation::Vertical, 8);
    render_snippets(&list_box, &items, guide, &toast);
    saved_card.append(&list_box);
    body.append(&saved_card);

    // Wire Add button
    {
        let label_c = label_entry.clone();
        let tv_c = text_view.clone();
        let items_c = items.clone();
        let list_c = list_box.clone();
        let guide_c = guide.clone();
        let toast_c = toast.clone();
        add_btn.button().connect_clicked(move |_| {
            let buf = tv_c.buffer();
            let (start, end) = buf.bounds();
            let content = buf.text(&start, &end, false).trim().to_string();
            if content.is_empty() {
                show_toast(&toast_c, "Type or paste some snippet text first.", true);
                return;
            }
            let raw_lbl = label_c.text().trim().to_string();
            let label = if raw_lbl.is_empty() {
                let first_line = content.lines().next().unwrap_or("Snippet");
                let short: String = first_line.chars().take(36).collect();
                short.trim().to_string()
            } else {
                raw_lbl
            };

            let mut next = items_c.borrow().clone();
            next.insert(0, PinnedSnippet::new(label.clone(), content));
            match state::save_pinned_clipboard(&next) {
                Ok(()) => {
                    *items_c.borrow_mut() = next;
                    label_c.set_text("");
                    buf.set_text("");
                    render_snippets(&list_c, &items_c, &guide_c, &toast_c);
                    show_toast(&toast_c, &format!("Pinned \"{}\".", label), false);
                }
                Err(err) => show_toast(&toast_c, &err, true),
            }
        });
    }

    scroll.set_child(Some(&body));
    scroll
}
