//! Reusable GTK4 widget builders adhering to the Gulf UI Design System.

use crate::tokens::{BADGE_ICON_PX, BADGE_SIZE_PX};
use gtk4::prelude::*;
use gtk4::{
    gdk, Align, Box as GtkBox, Button, EventControllerMotion, EventSequenceState, Expander,
    GestureClick, Image, Label, Orientation, PolicyType, PropagationPhase, ScrolledWindow, Widget,
};
use std::cell::Cell;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::rc::Rc;

pub fn set_css_flag<W: IsA<Widget>>(widget: &W, class_name: &str, enabled: bool) {
    if enabled {
        widget.add_css_class(class_name);
    } else {
        widget.remove_css_class(class_name);
    }
}

fn normalize_badge_class(color_class: &str) -> String {
    let trimmed = color_class.trim();
    if trimmed.starts_with("nav-badge-") {
        trimmed.to_string()
    } else {
        format!("nav-badge-{}", trimmed)
    }
}

/// Builds a `30×30px` rounded-square (`border-radius: 9px`) pastel icon badge
/// with a centered `17px` symbolic icon.
pub fn pastel_icon_badge(icon_name: &str, color_class: &str) -> GtkBox {
    let badge = GtkBox::new(Orientation::Horizontal, 0);
    badge.add_css_class("nav-icon-badge");
    badge.add_css_class(&normalize_badge_class(color_class));
    badge.set_halign(Align::Start);
    badge.set_hexpand(false);
    badge.set_valign(Align::Center);
    badge.set_size_request(BADGE_SIZE_PX, BADGE_SIZE_PX);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(BADGE_ICON_PX);
    icon.set_halign(Align::Center);
    icon.set_valign(Align::Center);
    icon.set_hexpand(true);
    icon.set_vexpand(true);
    badge.append(&icon);
    badge
}

/// Builds a strictly aligned sidebar navigation button with a `30×30px` pastel-squircle
/// icon badge and single-line ellipsized label (`Align::Fill`, `hexpand(true)`, `xalign(0.0)`).
pub fn sidebar_nav_button(icon_name: &str, color_class: &str, title: &str) -> Button {
    let btn = Button::new();
    btn.add_css_class("nav-item");
    btn.set_halign(Align::Fill);
    btn.set_hexpand(true);

    let row_box = GtkBox::new(Orientation::Horizontal, 10);
    row_box.set_halign(Align::Fill);
    row_box.set_hexpand(true);
    row_box.set_valign(Align::Center);

    let badge = pastel_icon_badge(icon_name, color_class);

    let text = Label::new(Some(title));
    text.add_css_class("nav-label");
    text.set_hexpand(true);
    text.set_halign(Align::Fill);
    text.set_xalign(0.0);
    text.set_wrap(false);
    text.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    row_box.append(&badge);
    row_box.append(&text);
    btn.set_child(Some(&row_box));
    btn
}

/// Builds a frosted-glass section card with optional wrapped title and subtitle.
pub fn glass_card(title: &str, subtitle: Option<&str>) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("section-card");
    card.add_css_class("glass-card");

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

/// Builds a horizontal setting row with wrapped text and zero right-edge clipping.
pub fn setting_row<W: IsA<Widget>>(title: &str, subtitle: &str, control_widget: &W) -> GtkBox {
    let root = GtkBox::new(Orientation::Horizontal, 14);
    root.add_css_class("setting-row");
    root.set_valign(Align::Center);
    root.set_hexpand(true);

    let text_col = GtkBox::new(Orientation::Vertical, 2);
    text_col.set_hexpand(true);
    text_col.set_valign(Align::Center);

    let title_lbl = Label::new(Some(title));
    title_lbl.add_css_class("setting-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);
    title_lbl.set_hexpand(true);
    title_lbl.set_wrap(true);

    let sub_lbl = Label::new(Some(subtitle));
    sub_lbl.add_css_class("setting-subtitle");
    sub_lbl.set_halign(Align::Start);
    sub_lbl.set_xalign(0.0);
    sub_lbl.set_hexpand(true);
    sub_lbl.set_wrap(true);

    text_col.append(&title_lbl);
    text_col.append(&sub_lbl);

    control_widget.set_valign(Align::Center);
    control_widget.set_halign(Align::End);
    control_widget.set_hexpand(false);

    root.append(&text_col);
    root.append(control_widget);
    root
}

/// Builds a vertical setting row for multi-pill groups or wide controls.
pub fn setting_row_stacked<W: IsA<Widget>>(
    title: &str,
    subtitle: &str,
    control_widget: &W,
) -> GtkBox {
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

    control_widget.set_halign(Align::Start);
    control_widget.set_hexpand(true);

    root.append(&text_col);
    root.append(control_widget);
    root
}

pub const RESIZE_EDGE_PX: f64 = 8.0;
pub const RESIZE_CORNER_PX: f64 = 14.0;

/// Hit-tests pointer coordinates against a frameless window's edges and corners.
pub fn hit_test_resize_edge(x: f64, y: f64, width: f64, height: f64) -> Option<gdk::SurfaceEdge> {
    if width <= 0.0 || height <= 0.0 || x < 0.0 || y < 0.0 || x > width || y > height {
        return None;
    }

    let left_corner = x <= RESIZE_CORNER_PX;
    let right_corner = x >= width - RESIZE_CORNER_PX;
    let top_corner = y <= RESIZE_CORNER_PX;
    let bottom_corner = y >= height - RESIZE_CORNER_PX;

    if left_corner && top_corner {
        return Some(gdk::SurfaceEdge::NorthWest);
    }
    if right_corner && top_corner {
        return Some(gdk::SurfaceEdge::NorthEast);
    }
    if left_corner && bottom_corner {
        return Some(gdk::SurfaceEdge::SouthWest);
    }
    if right_corner && bottom_corner {
        return Some(gdk::SurfaceEdge::SouthEast);
    }

    if x <= RESIZE_EDGE_PX {
        Some(gdk::SurfaceEdge::West)
    } else if x >= width - RESIZE_EDGE_PX {
        Some(gdk::SurfaceEdge::East)
    } else if y <= RESIZE_EDGE_PX {
        Some(gdk::SurfaceEdge::North)
    } else if y >= height - RESIZE_EDGE_PX {
        Some(gdk::SurfaceEdge::South)
    } else {
        None
    }
}

/// Maps a resize edge to the matching CSS/Wayland cursor name.
pub fn resize_cursor_name(edge: Option<gdk::SurfaceEdge>) -> &'static str {
    match edge {
        Some(gdk::SurfaceEdge::West | gdk::SurfaceEdge::East) => "ew-resize",
        Some(gdk::SurfaceEdge::North | gdk::SurfaceEdge::South) => "ns-resize",
        Some(gdk::SurfaceEdge::NorthWest | gdk::SurfaceEdge::SouthEast) => "nwse-resize",
        Some(gdk::SurfaceEdge::NorthEast | gdk::SurfaceEdge::SouthWest) => "nesw-resize",
        _ => "default",
    }
}

/// Attaches capture-phase edge hover cursors and left-drag interactive resize to a frameless window.
pub fn attach_window_resize_handles<W: IsA<gtk4::Window>, R: IsA<Widget>>(
    window: &W,
    root_widget: &R,
) {
    let win_motion = window.clone().upcast::<gtk4::Window>();
    let root_motion = root_widget.clone().upcast::<Widget>();
    let last_cursor = Rc::new(Cell::new("default"));

    let motion = EventControllerMotion::new();
    motion.set_propagation_phase(PropagationPhase::Capture);
    {
        let win_c = win_motion.clone();
        let root_c = root_motion.clone();
        let last_c = last_cursor.clone();
        motion.connect_motion(move |_, x, y| {
            let edge = if win_c.is_maximized() {
                None
            } else {
                hit_test_resize_edge(x, y, root_c.width() as f64, root_c.height() as f64)
            };
            let name = resize_cursor_name(edge);
            if name != last_c.get() {
                last_c.set(name);
                if edge.is_some() {
                    root_c.set_cursor_from_name(Some(name));
                } else {
                    root_c.set_cursor(None);
                }
            }
        });
    }
    {
        let root_c = root_motion.clone();
        let last_c = last_cursor;
        motion.connect_leave(move |_| {
            last_c.set("default");
            root_c.set_cursor(None);
        });
    }
    root_widget.add_controller(motion);

    let win_click = window.clone().upcast::<gtk4::Window>();
    let root_click = root_widget.clone().upcast::<Widget>();
    let press = GestureClick::new();
    press.set_button(1);
    press.set_propagation_phase(PropagationPhase::Capture);
    press.connect_pressed(move |gesture, n_press, x, y| {
        if n_press != 1 || win_click.is_maximized() {
            return;
        }
        let Some(edge) =
            hit_test_resize_edge(x, y, root_click.width() as f64, root_click.height() as f64)
        else {
            return;
        };
        let Some(surface) = NativeExt::surface(&win_click) else {
            return;
        };
        let Ok(toplevel) = surface.downcast::<gdk::Toplevel>() else {
            return;
        };
        let pt = gtk4::graphene::Point::new(x as f32, y as f32);
        let (sx, sy) = root_click
            .compute_point(&win_click, &pt)
            .map(|p| (p.x() as f64, p.y() as f64))
            .unwrap_or((x, y));
        gesture.set_state(EventSequenceState::Claimed);
        toplevel.begin_resize(
            edge,
            gesture.device().as_ref(),
            1,
            sx,
            sy,
            gesture.current_event_time(),
        );
    });
    root_widget.add_controller(press);
}

fn spawn_niri_action(args: &[&str]) {
    let _ = Command::new("niri")
        .arg("msg")
        .arg("action")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
}

/// Builds the frosted circular top-right window close (`×`) button.
pub fn close_button() -> Button {
    let btn = Button::with_label("×");
    btn.add_css_class("window-close-btn");
    btn.set_halign(Align::End);
    btn.set_valign(Align::Start);
    btn.set_margin_top(14);
    btn.set_margin_end(16);
    btn
}

/// Builds Windows-friendly frosted window controls (`−`, `□`, `×`):
/// - `−` moves the window cleanly to the `gulf-minimized` Dock workspace.
/// - `□` toggles `maximize-column` (Right-click or Shift+Click cycles preset widths).
/// - `×` invokes `on_close`.
pub fn window_controls<F: Fn() + 'static>(on_close: F) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 5);
    row.add_css_class("window-controls");
    row.set_halign(Align::End);
    row.set_valign(Align::Center);

    let min_btn = Button::with_label("−");
    min_btn.add_css_class("window-ctrl-btn");
    min_btn.add_css_class("window-min-btn");
    min_btn.set_valign(Align::Center);
    min_btn.set_focusable(false);
    min_btn.set_tooltip_text(Some("Minimize to Dock"));
    min_btn.connect_clicked(|_| {
        spawn_niri_action(&["move-window-to-workspace", "--focus", "false", "gulf-minimized"]);
    });

    let max_btn = Button::with_label("□");
    max_btn.add_css_class("window-ctrl-btn");
    max_btn.add_css_class("window-max-btn");
    max_btn.set_valign(Align::Center);
    max_btn.set_focusable(false);
    max_btn.set_tooltip_text(Some(
        "Maximize (Right-click: Float / Tile, Shift+Click: Cycle Width)",
    ));

    let shift_pressed = Rc::new(Cell::new(false));
    {
        let shift_c = shift_pressed.clone();
        let lclick = GestureClick::new();
        lclick.set_button(1);
        lclick.set_propagation_phase(PropagationPhase::Capture);
        lclick.connect_pressed(move |gesture, _, _, _| {
            let is_shift = gesture
                .current_event_state()
                .contains(gdk::ModifierType::SHIFT_MASK);
            shift_c.set(is_shift);
        });
        max_btn.add_controller(lclick);
    }
    {
        let shift_c = shift_pressed.clone();
        max_btn.connect_clicked(move |_| {
            if shift_c.replace(false) {
                spawn_niri_action(&["switch-preset-column-width"]);
            } else {
                spawn_niri_action(&["maximize-column"]);
            }
        });
    }
    {
        let rclick = GestureClick::new();
        rclick.set_button(3);
        rclick.connect_pressed(|_, _, _, _| {
            spawn_niri_action(&["toggle-window-floating"]);
        });
        max_btn.add_controller(rclick);
    }

    let close_btn = Button::with_label("×");
    close_btn.add_css_class("window-ctrl-btn");
    close_btn.add_css_class("window-close-btn");
    close_btn.set_valign(Align::Center);
    close_btn.set_focusable(false);
    close_btn.set_tooltip_text(Some("Close"));
    close_btn.connect_clicked(move |_| on_close());

    row.append(&min_btn);
    row.append(&max_btn);
    row.append(&close_btn);
    row
}

/// Builds a styled collapsible `gtk4::Expander` for 3-tier pages (collapsed by default).
pub fn advanced_expander(label: &str) -> (Expander, GtkBox) {
    let expander = Expander::new(Some(label));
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

/// Builds a subtle 1px horizontal divider inside frosted cards.
pub fn divider() -> GtkBox {
    let line = GtkBox::new(Orientation::Horizontal, 0);
    line.add_css_class("row-divider");
    line
}

/// Builds a standard Gulf OS page header (with end margin clearing the floating close button).
pub fn page_header(title: &str, subtitle: &str) -> GtkBox {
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

/// Builds a vertical-only kinetic overlay `ScrolledWindow` with zero horizontal overflow.
pub fn page_scroll() -> ScrolledWindow {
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
