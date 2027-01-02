use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, DropDown, EventControllerMotion,
    EventControllerScroll, EventControllerScrollFlags, Expander, Label, Orientation, PolicyType,
    ScrolledWindow, SpinButton, Widget, Window,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GUIDE_TITLE: &str = "Quick Guide";
const DEFAULT_GUIDE_BODY: &str = "Hover over a key setting to see what it does.";

/// Only warning-style badges remain: actions that actually reboot the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusBadge {
    Reboot,
}

impl StatusBadge {
    pub fn label(self) -> &'static str {
        match self {
            StatusBadge::Reboot => "Reboot",
        }
    }

    pub fn css_class(self) -> &'static str {
        match self {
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

/// Floating bottom-center toast pill inside `gtk4::Overlay`.
/// Never shifts page geometry and auto-fades after 2 seconds.
#[derive(Clone)]
pub struct FloatingToast {
    label: Label,
    gen: Rc<Cell<u64>>,
}

impl FloatingToast {
    pub fn new() -> Self {
        let label = Label::new(None);
        label.add_css_class("floating-toast");
        label.set_halign(Align::Center);
        label.set_valign(Align::End);
        label.set_margin_bottom(20);
        label.set_can_target(false);
        label.set_visible(false);
        label.set_wrap(true);
        label.set_max_width_chars(56);
        Self {
            label,
            gen: Rc::new(Cell::new(0)),
        }
    }

    pub fn widget(&self) -> &Label {
        &self.label
    }

    pub fn show(&self, message: &str) {
        self.display(message, false);
    }

    pub fn show_error(&self, message: &str) {
        self.display(message, true);
    }

    fn display(&self, message: &str, is_error: bool) {
        self.label.set_text(message);
        set_css_flag(&self.label, "toast-error", is_error);
        self.label.set_visible(true);

        let next = self.gen.get().wrapping_add(1);
        self.gen.set(next);
        let gen_c = self.gen.clone();
        let lbl_c = self.label.clone();
        glib::timeout_add_local_once(Duration::from_millis(2000), move || {
            if gen_c.get() == next {
                lbl_c.set_visible(false);
            }
        });
    }
}

/// Main right-pane scroller: vertical-only, kinetic, never overflows horizontally.
pub fn make_page_scroll() -> ScrolledWindow {
    let scroll = ScrolledWindow::new();
    scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroll.set_overlay_scrolling(true);
    scroll.set_propagate_natural_height(false);
    scroll.set_propagate_natural_width(false);
    scroll.set_min_content_width(0);
    scroll.set_kinetic_scrolling(true);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll
}

/// Forwards vertical scroll (touchpad two-finger / wheel) to the enclosing
/// `ScrolledWindow` while `widget` is not focused, so sliders/spinners/dropdowns
/// never hijack page scrolling.
pub fn pass_scroll_to_parent<W: IsA<Widget>>(widget: &W) {
    let ctrl = EventControllerScroll::new(EventControllerScrollFlags::VERTICAL);
    ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let w = widget.clone().upcast::<Widget>();
    ctrl.connect_scroll(move |_, _, dy| {
        let focused = w.has_focus()
            || w.focus_child().is_some()
            || w.downcast_ref::<SpinButton>()
                .map(|s| s.has_focus())
                .unwrap_or(false)
            || w.downcast_ref::<DropDown>()
                .map(|d| d.has_focus())
                .unwrap_or(false);
        if focused {
            return glib::Propagation::Proceed;
        }
        if let Some(anc) = w.ancestor(ScrolledWindow::static_type()) {
            if let Ok(sw) = anc.downcast::<ScrolledWindow>() {
                let adj = sw.vadjustment();
                let step = adj.page_size().powf(2.0 / 3.0);
                let max = (adj.upper() - adj.page_size()).max(adj.lower());
                adj.set_value((adj.value() + dy * step).clamp(adj.lower(), max));
            }
        }
        glib::Propagation::Stop
    });
    widget.add_controller(ctrl);
}

/// Collapsible frosted **Quick Guide** card (collapsed by default).
#[derive(Clone)]
pub struct QuickGuide {
    root: GtkBox,
    title_label: Label,
    body_label: Label,
    hover_depth: Rc<Cell<u32>>,
}

impl QuickGuide {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("quick-guide-card");
        root.set_visible(false);

        let title_label = Label::new(Some(DEFAULT_GUIDE_TITLE));
        title_label.add_css_class("quick-guide-title");
        title_label.set_halign(Align::Start);
        title_label.set_wrap(true);
        title_label.set_xalign(0.0);
        title_label.set_max_width_chars(26);

        let body_label = Label::new(Some(DEFAULT_GUIDE_BODY));
        body_label.add_css_class("quick-guide-body");
        body_label.set_halign(Align::Start);
        body_label.set_wrap(true);
        body_label.set_xalign(0.0);
        body_label.set_max_width_chars(26);

        root.append(&title_label);
        root.append(&body_label);

        Self {
            root,
            title_label,
            body_label,
            hover_depth: Rc::new(Cell::new(0)),
        }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }

    pub fn make_toggle(&self) -> Button {
        let btn = Button::with_label("? Quick Guide");
        btn.add_css_class("guide-toggle");
        btn.set_halign(Align::Fill);
        let root = self.root.clone();
        btn.connect_clicked(move |b| {
            let show = !root.is_visible();
            root.set_visible(show);
            set_css_flag(b, "open", show);
        });
        btn
    }

    pub fn show(&self, title: &str, explanation: &str) {
        self.title_label.set_text(title);
        self.body_label.set_text(explanation);
    }

    pub fn reset(&self) {
        self.title_label.set_text(DEFAULT_GUIDE_TITLE);
        self.body_label.set_text(DEFAULT_GUIDE_BODY);
    }

    pub fn attach_hover<W: IsA<Widget>>(&self, widget: &W, title: &str, explanation: &str) {
        let motion = EventControllerMotion::new();
        motion.set_propagation_phase(gtk4::PropagationPhase::Bubble);
        let guide_enter = self.clone();
        let title_owned = title.to_string();
        let exp_owned = explanation.to_string();
        motion.connect_enter(move |_, _, _| {
            let d = guide_enter.hover_depth.get().saturating_add(1);
            guide_enter.hover_depth.set(d);
            guide_enter.show(&title_owned, &exp_owned);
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

/// Shared horizontal setting row with wrapped text and zero right-edge clipping.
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
        root.set_hexpand(true);

        let text_col = GtkBox::new(Orientation::Vertical, 2);
        text_col.set_hexpand(true);
        text_col.set_valign(Align::Center);

        let title_line = GtkBox::new(Orientation::Horizontal, 7);
        title_line.set_valign(Align::Center);

        let title_lbl = Label::new(Some(title));
        title_lbl.add_css_class("setting-title");
        title_lbl.set_halign(Align::Start);
        title_lbl.set_xalign(0.0);
        title_lbl.set_hexpand(true);
        title_lbl.set_wrap(true);
        title_line.append(&title_lbl);

        if let Some(b) = badge {
            title_line.append(&make_badge(b));
        }

        let sub_lbl = Label::new(Some(subtitle));
        sub_lbl.add_css_class("setting-subtitle");
        sub_lbl.set_halign(Align::Start);
        sub_lbl.set_xalign(0.0);
        sub_lbl.set_hexpand(true);
        sub_lbl.set_wrap(true);

        text_col.append(&title_line);
        text_col.append(&sub_lbl);

        control.set_valign(Align::Center);
        control.set_halign(Align::End);
        control.set_hexpand(false);
        root.append(&text_col);
        root.append(control);

        if !hover_help.is_empty() {
            guide.attach_hover(&root, title, hover_help);
        }

        Self { root }
    }

    /// Vertical setting row for multi-pill groups or wide controls so nothing ever clips.
    pub fn stacked<W: IsA<Widget>>(
        guide: &QuickGuide,
        title: &str,
        subtitle: &str,
        hover_help: &str,
        control: &W,
    ) -> Self {
        let root = GtkBox::new(Orientation::Vertical, 8);
        root.add_css_class("setting-row");
        root.set_hexpand(true);

        let text_col = GtkBox::new(Orientation::Vertical, 2);
        text_col.set_hexpand(true);

        let title_lbl = Label::new(Some(title));
        title_lbl.add_css_class("setting-title");
        title_lbl.set_halign(Align::Start);
        title_lbl.set_xalign(0.0);
        title_lbl.set_wrap(true);

        let sub_lbl = Label::new(Some(subtitle));
        sub_lbl.add_css_class("setting-subtitle");
        sub_lbl.set_halign(Align::Start);
        sub_lbl.set_xalign(0.0);
        sub_lbl.set_wrap(true);

        text_col.append(&title_lbl);
        text_col.append(&sub_lbl);

        control.set_halign(Align::Start);
        control.set_hexpand(true);

        root.append(&text_col);
        root.append(control);

        if !hover_help.is_empty() {
            guide.attach_hover(&root, title, hover_help);
        }

        Self { root }
    }

    pub fn widget(&self) -> &GtkBox {
        &self.root
    }
}

/// Shared action button.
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
        let button = Button::new();
        button.add_css_class(css_class);
        let row = GtkBox::new(Orientation::Horizontal, 6);
        row.set_halign(Align::Center);
        let lbl = Label::new(Some(label));
        row.append(&lbl);
        if let Some(b) = badge {
            row.append(&make_badge(b));
        }
        button.set_child(Some(&row));
        if !hover_help.is_empty() {
            guide.attach_hover(&button, hover_title, hover_help);
        }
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
        button.set_hexpand(true);

        let col = GtkBox::new(Orientation::Vertical, 2);
        col.set_hexpand(true);
        let top = GtkBox::new(Orientation::Horizontal, 6);
        top.set_halign(Align::Start);
        let title_lbl = Label::new(Some(title));
        title_lbl.set_halign(Align::Start);
        title_lbl.set_xalign(0.0);
        title_lbl.set_wrap(true);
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

        if !hover_help.is_empty() {
            guide.attach_hover(&button, title, hover_help);
        }
        Self { button }
    }

    pub fn button(&self) -> &Button {
        &self.button
    }
}

pub fn make_page_header(title: &str, subtitle: &str) -> GtkBox {
    let header = GtkBox::new(Orientation::Vertical, 3);
    header.set_margin_bottom(4);
    header.set_margin_end(42);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("page-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);
    title_lbl.set_wrap(true);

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
            t.set_wrap(true);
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

/// Collapsible 3-tier `Advanced` expander (collapsed by default).
pub fn make_advanced_expander(title: &str) -> (Expander, GtkBox) {
    let expander = Expander::new(Some(title));
    expander.add_css_class("advanced-expander");
    expander.set_expanded(false);

    let inner = GtkBox::new(Orientation::Vertical, 10);
    inner.set_margin_top(6);
    inner.set_margin_bottom(8);
    inner.set_margin_start(6);
    inner.set_margin_end(6);
    expander.set_child(Some(&inner));
    (expander, inner)
}

pub fn make_divider() -> GtkBox {
    let line = GtkBox::new(Orientation::Horizontal, 0);
    line.add_css_class("row-divider");
    line
}

/// Modern GTK4 modal confirmation dialog.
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
