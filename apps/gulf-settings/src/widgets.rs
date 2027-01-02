use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, EventControllerMotion, Label, Orientation,
    Widget, Window,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GUIDE_TITLE: &str = "Quick Guide";
const DEFAULT_GUIDE_BODY: &str = "Hover over any setting to see what it does.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBadge {
    Live,
    Safe,
    Reboot,
}

impl StatusBadge {
    pub fn label(self) -> &'static str {
        match self {
            StatusBadge::Live => "Live",
            StatusBadge::Safe => "Safe",
            StatusBadge::Reboot => "Reboot",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
            StatusBadge::Live => "badge-live",
            StatusBadge::Safe => "badge-safe",
            StatusBadge::Reboot => "badge-reboot",
        }
    }
}

pub fn make_badge(badge: StatusBadge) -> Label {
    let lbl = Label::new(Some(badge.label()));
    lbl.add_css_class("status-badge");
    lbl.add_css_class(badge.css_class());
    lbl.set_valign(Align::Center);
    lbl.set_halign(Align::Start);
    lbl
}

pub fn set_css_flag<W: IsA<Widget>>(widget: &W, class_name: &str, enabled: bool) {
    if enabled {
        widget.add_css_class(class_name);
    } else {
        widget.remove_css_class(class_name);
    }
}

/// Pinned frosted **Live Quick Guide** card at the bottom of the left sidebar.
/// Every `SettingRow` and `HelpActionButton` wires an `EventControllerMotion` listener
/// into this guide so hovering any control displays a friendly 2-line explanation.
#[derive(Clone)]
pub struct QuickGuide {
    root: GtkBox,
    title_label: Label,
    body_label: Label,
    badge_label: Label,
    hover_depth: Rc<Cell<u32>>,
}

impl QuickGuide {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("quick-guide-card");

        let top = GtkBox::new(Orientation::Horizontal, 6);
        top.set_valign(Align::Center);

        let kicker = Label::new(Some("✦ QUICK GUIDE"));
        kicker.add_css_class("quick-guide-header");
        kicker.set_halign(Align::Start);
        kicker.set_hexpand(true);
        top.append(&kicker);

        let badge_label = Label::new(None);
        badge_label.add_css_class("status-badge");
        badge_label.set_visible(false);
        top.append(&badge_label);

        let title_label = Label::new(Some(DEFAULT_GUIDE_TITLE));
        title_label.add_css_class("quick-guide-title");
        title_label.set_halign(Align::Start);
        title_label.set_wrap(true);
        title_label.set_xalign(0.0);

        let body_label = Label::new(Some(DEFAULT_GUIDE_BODY));
        body_label.add_css_class("quick-guide-body");
        body_label.set_halign(Align::Start);
        body_label.set_wrap(true);
        body_label.set_xalign(0.0);
        body_label.set_lines(3);

        root.append(&top);
        root.append(&title_label);
        root.append(&body_label);

        Self {
            root,
            title_label,
            body_label,
            badge_label,
            hover_depth: Rc::new(Cell::new(0)),
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }

    pub fn show(&self, title: &str, explanation: &str, badge: Option<StatusBadge>) {
        self.title_label.set_text(title);
        self.body_label.set_text(explanation);

        self.badge_label.remove_css_class("badge-live");
        self.badge_label.remove_css_class("badge-safe");
        self.badge_label.remove_css_class("badge-reboot");
        if let Some(b) = badge {
            self.badge_label.set_text(b.label());
            self.badge_label.add_css_class(b.css_class());
            self.badge_label.set_visible(true);
        } else {
            self.badge_label.set_visible(false);
        }
    }

    pub fn reset(&self) {
        self.title_label.set_text(DEFAULT_GUIDE_TITLE);
        self.body_label.set_text(DEFAULT_GUIDE_BODY);
        self.badge_label.set_visible(false);
    }

    /// Attaches both a native GTK4 hover tooltip (`set_tooltip_text`) and an
    /// `EventControllerMotion` listener that updates the Live Quick Guide card.
    pub fn attach_hover<W: IsA<Widget>>(
        &self,
        widget: &W,
        title: &str,
        explanation: &str,
        badge: Option<StatusBadge>,
    ) {
        let tooltip = match badge {
            Some(b) => format!("{} [{}]\n{}", title, b.label(), explanation),
            None => format!("{}\n{}", title, explanation),
        };
        widget.set_tooltip_text(Some(&tooltip));

        let motion = EventControllerMotion::new();
        let guide_enter = self.clone();
        let title_owned = title.to_string();
        let exp_owned = explanation.to_string();
        motion.connect_enter(move |_, _, _| {
            let d = guide_enter.hover_depth.get().saturating_add(1);
            guide_enter.hover_depth.set(d);
            guide_enter.show(&title_owned, &exp_owned, badge);
        });

        let guide_leave = self.clone();
        motion.connect_leave(move |_| {
            let d = guide_leave.hover_depth.get().saturating_sub(1);
            guide_leave.hover_depth.set(d);
            let guide_check = guide_leave.clone();
            glib::timeout_add_local_once(Duration::from_millis(80), move || {
                if guide_check.hover_depth.get() == 0 {
                    guide_check.reset();
                }
            });
        });

        widget.add_controller(motion);
    }
}

/// Shared setting row with a title, optional `StatusBadge`, 1-line subtitle,
/// right-side control widget, native tooltip, and Live Quick Guide hover listener.
pub struct SettingRow {
    root: GtkBox,
}

impl SettingRow {
    pub fn new<W: IsA<Widget>>(
        guide: &QuickGuide,
        title: &str,
        subtitle: &str,
        hover_help: &str,
        badge: Option<StatusBadge>,
        control: &W,
    ) -> Self {
        let root = GtkBox::new(Orientation::Horizontal, 14);
        root.add_css_class("setting-row");
        root.set_valign(Align::Center);

        let text_col = GtkBox::new(Orientation::Vertical, 2);
        text_col.set_hexpand(true);
        text_col.set_valign(Align::Center);

        let title_line = GtkBox::new(Orientation::Horizontal, 7);
        title_line.set_valign(Align::Center);

        let title_lbl = Label::new(Some(title));
        title_lbl.add_css_class("setting-title");
        title_lbl.set_halign(Align::Start);
        title_lbl.set_xalign(0.0);
        title_line.append(&title_lbl);

        if let Some(b) = badge {
            title_line.append(&make_badge(b));
        }

        let sub_lbl = Label::new(Some(subtitle));
        sub_lbl.add_css_class("setting-subtitle");
        sub_lbl.set_halign(Align::Start);
        sub_lbl.set_xalign(0.0);
        sub_lbl.set_wrap(true);

        text_col.append(&title_line);
        text_col.append(&sub_lbl);

        control.set_valign(Align::Center);
        root.append(&text_col);
        root.append(control);

        guide.attach_hover(&root, title, hover_help, badge);
        let tip = match badge {
            Some(b) => format!("{} [{}]\n{}", title, b.label(), hover_help),
            None => format!("{}\n{}", title, hover_help),
        };
        control.set_tooltip_text(Some(&tip));

        Self { root }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }
}

/// Shared action button wired to native tooltip + Live Quick Guide hover updates.
pub struct HelpActionButton {
    button: Button,
}

impl HelpActionButton {
    pub fn new(
        guide: &QuickGuide,
        label: &str,
        hover_title: &str,
        hover_help: &str,
        badge: Option<StatusBadge>,
        css_class: &str,
    ) -> Self {
        let button = Button::with_label(label);
        button.add_css_class(css_class);
        guide.attach_hover(&button, hover_title, hover_help, badge);
        Self { button }
    }

    pub fn with_subtitle(
        guide: &QuickGuide,
        title: &str,
        subtitle: &str,
        hover_help: &str,
        badge: Option<StatusBadge>,
        css_class: &str,
    ) -> Self {
        let button = Button::new();
        button.add_css_class(css_class);

        let col = GtkBox::new(Orientation::Vertical, 2);
        let top = GtkBox::new(Orientation::Horizontal, 6);
        top.set_halign(Align::Start);
        let title_lbl = Label::new(Some(title));
        title_lbl.set_halign(Align::Start);
        title_lbl.set_xalign(0.0);
        top.append(&title_lbl);
        if let Some(b) = badge {
            top.append(&make_badge(b));
        }

        let sub_lbl = Label::new(Some(subtitle));
        sub_lbl.add_css_class("setting-subtitle");
        sub_lbl.set_halign(Align::Start);
        sub_lbl.set_xalign(0.0);
        sub_lbl.set_wrap(true);

        col.append(&top);
        col.append(&sub_lbl);
        button.set_child(Some(&col));

        guide.attach_hover(&button, title, hover_help, badge);
        Self { button }
    }

    pub fn button(&self) -> &Button {
        &self.button
    }
}

pub fn make_page_header(title: &str, subtitle: &str) -> GtkBox {
    let header = GtkBox::new(Orientation::Vertical, 3);
    header.set_margin_bottom(6);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("page-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);

    let sub_lbl = Label::new(Some(subtitle));
    sub_lbl.add_css_class("page-subtitle");
    sub_lbl.set_halign(Align::Start);
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_wrap(true);

    header.append(&title_lbl);
    header.append(&sub_lbl);
    header
}

pub fn make_section_card(title: &str, subtitle: Option<&str>) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("section-card");

    if !title.is_empty() || subtitle.is_some() {
        let hdr = GtkBox::new(Orientation::Vertical, 2);
        if !title.is_empty() {
            let t = Label::new(Some(title));
            t.add_css_class("section-title");
            t.set_halign(Align::Start);
            t.set_xalign(0.0);
            hdr.append(&t);
        }
        if let Some(sub) = subtitle {
            let s = Label::new(Some(sub));
            s.add_css_class("section-subtitle");
            s.set_halign(Align::Start);
            s.set_xalign(0.0);
            s.set_wrap(true);
            hdr.append(&s);
        }
        card.append(&hdr);
    }

    card
}

pub fn make_divider() -> GtkBox {
    let line = GtkBox::new(Orientation::Horizontal, 0);
    line.add_css_class("row-divider");
    line
}

pub fn show_toast(toast: &Label, message: &str, is_error: bool) {
    toast.set_text(message);
    if is_error {
        toast.add_css_class("toast-error");
    } else {
        toast.remove_css_class("toast-error");
    }
    toast.set_visible(true);

    let toast_clone = toast.clone();
    let expected = message.to_string();
    glib::timeout_add_local_once(Duration::from_millis(3200), move || {
        if toast_clone.text().as_str() == expected.as_str() {
            toast_clone.set_visible(false);
        }
    });
}

/// Modern GTK4 modal confirmation dialog (avoids deprecated `MessageDialog`).
pub fn show_confirm_dialog<F>(
    parent: &ApplicationWindow,
    title: &str,
    message: &str,
    confirm_label: &str,
    is_danger: bool,
    on_confirm: F,
) where
    F: FnOnce() + 'static,
{
    let win = Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(390)
        .build();
    win.add_css_class("modal-window");

    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("modal-card");
    card.set_margin_top(16);
    card.set_margin_bottom(16);
    card.set_margin_start(16);
    card.set_margin_end(16);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("section-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);

    let msg_lbl = Label::new(Some(message));
    msg_lbl.add_css_class("setting-subtitle");
    msg_lbl.set_halign(Align::Start);
    msg_lbl.set_xalign(0.0);
    msg_lbl.set_wrap(true);
    msg_lbl.set_max_width_chars(44);

    let btn_row = GtkBox::new(Orientation::Horizontal, 8);
    btn_row.set_halign(Align::End);
    btn_row.set_margin_top(6);

    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("action-btn");
    let win_cancel = win.clone();
    cancel_btn.connect_clicked(move |_| {
        win_cancel.close();
    });

    let confirm_btn = Button::with_label(confirm_label);
    confirm_btn.add_css_class(if is_danger {
        "danger-btn"
    } else {
        "primary-btn"
    });
    let cb_slot = Rc::new(std::cell::RefCell::new(Some(on_confirm)));
    let win_ok = win.clone();
    confirm_btn.connect_clicked(move |_| {
        win_ok.close();
        if let Some(cb) = cb_slot.borrow_mut().take() {
            cb();
        }
    });

    btn_row.append(&cancel_btn);
    btn_row.append(&confirm_btn);

    card.append(&title_lbl);
    card.append(&msg_lbl);
    card.append(&btn_row);

    win.set_child(Some(&card));
    win.present();
}
