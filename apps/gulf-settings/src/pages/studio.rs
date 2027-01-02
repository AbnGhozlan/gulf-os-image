use crate::state::{self, CompanionConfig};
use crate::widgets::{
    make_divider, make_page_header, make_section_card, set_css_flag, show_toast, HelpActionButton,
    QuickGuide, SettingRow, StatusBadge,
};
use gtk4 as gtk;
use gtk4::cairo::{self, LineCap, LineJoin};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DrawingArea, Entry, EventControllerMotion, Label, Orientation,
    PolicyType, ScrolledWindow, Switch,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

const HAIR_COLOR_PRESETS: &[(&str, &str)] = &[
    ("Slate", "#22303c"),
    ("Jet", "#111827"),
    ("Chestnut", "#5c3a21"),
    ("Amber", "#a16207"),
    ("Emerald", "#0f766e"),
    ("Gold", "#d4af37"),
];

fn parse_hex_rgb(hex: &str, fallback: (f64, f64, f64)) -> (f64, f64, f64) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let r = u8::from_str_radix(&s[0..2], 16);
    let g = u8::from_str_radix(&s[2..4], 16);
    let b = u8::from_str_radix(&s[4..6], 16);
    match (r, g, b) {
        (Ok(r), Ok(g), Ok(b)) => (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0),
        _ => fallback,
    }
}

fn darken(c: (f64, f64, f64), factor: f64) -> (f64, f64, f64) {
    (
        (c.0 * factor).clamp(0.0, 1.0),
        (c.1 * factor).clamp(0.0, 1.0),
        (c.2 * factor).clamp(0.0, 1.0),
    )
}

fn lighten(c: (f64, f64, f64), amount: f64) -> (f64, f64, f64) {
    (
        (c.0 + (1.0 - c.0) * amount).clamp(0.0, 1.0),
        (c.1 + (1.0 - c.1) * amount).clamp(0.0, 1.0),
        (c.2 + (1.0 - c.2) * amount).clamp(0.0, 1.0),
    )
}

fn skin_palette(tone: &str) -> ((f64, f64, f64), (f64, f64, f64)) {
    match tone.trim().to_ascii_lowercase().as_str() {
        "light" => ((0.988, 0.878, 0.800), (0.96, 0.62, 0.62)),
        "tan" => ((0.788, 0.557, 0.388), (0.80, 0.42, 0.36)),
        "deep" => ((0.553, 0.341, 0.220), (0.68, 0.34, 0.28)),
        _ => ((0.918, 0.722, 0.573), (0.90, 0.53, 0.48)),
    }
}

fn draw_rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

fn draw_sparkle(cr: &cairo::Context, cx: f64, cy: f64, r: f64) {
    let inner = r * 0.32;
    cr.move_to(cx, cy - r);
    cr.line_to(cx + inner, cy - inner);
    cr.line_to(cx + r, cy);
    cr.line_to(cx + inner, cy + inner);
    cr.line_to(cx, cy + r);
    cr.line_to(cx - inner, cy + inner);
    cr.line_to(cx - r, cy);
    cr.line_to(cx - inner, cy - inner);
    cr.close_path();
}

/// 2D Cairo chibi preview matching `apps/gulf-shell/src/companion.rs` (42x46 space).
fn draw_companion(
    cr: &cairo::Context,
    width: f64,
    height: f64,
    cfg: &CompanionConfig,
    tick: u64,
    hovered: bool,
) {
    if width <= 2.0 || height <= 2.0 {
        return;
    }

    let vw = 42.0;
    let vh = 46.0;
    let scale = (width / vw).min(height / vh);
    let ox = (width - vw * scale) / 2.0;
    let oy = height - vh * scale;

    let t = tick as f64;
    let bob = if hovered {
        (t * 0.24).sin() * 1.4
    } else {
        (t * 0.14).sin() * 1.15
    };
    let blinking = !hovered && (tick % 50 >= 48);
    let phase = t * 0.24;

    let _ = cr.save();
    cr.translate(ox, oy);
    cr.scale(scale, scale);
    cr.set_line_cap(LineCap::Round);
    cr.set_line_join(LineJoin::Round);

    let (skin, blush) = skin_palette(&cfg.skin_tone);
    let hair = parse_hex_rgb(&cfg.hair_color, (0.133, 0.188, 0.235));
    let hair_dark = darken(hair, 0.72);
    let hair_hi = lighten(hair, 0.24);

    let outfit = cfg.outfit.trim().to_ascii_lowercase();
    let hair_style = cfg.hair_style.trim().to_ascii_lowercase();
    let accessory = cfg.accessory.trim().to_ascii_lowercase();

    let cx = 21.0;
    let head_y = 20.0 + bob;
    let body_y = 30.2 + bob * 0.55;

    // 1. Soft perched shadow
    let _ = cr.save();
    cr.translate(cx, 44.0);
    cr.scale(1.0, 0.24);
    cr.set_source_rgba(0.043, 0.098, 0.188, 0.22);
    cr.arc(0.0, 0.0, 10.5 - bob.abs() * 0.5, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    // 2. Back hair / ghutra drape
    if outfit == "thobe" {
        cr.set_source_rgb(0.955, 0.968, 0.985);
        cr.move_to(cx - 12.2, head_y - 2.0);
        cr.curve_to(
            cx - 14.5,
            head_y + 8.0,
            cx - 13.0,
            body_y + 7.5,
            cx - 9.0,
            body_y + 9.0,
        );
        cr.line_to(cx + 9.0, body_y + 9.0);
        cr.curve_to(
            cx + 13.0,
            body_y + 7.5,
            cx + 14.5,
            head_y + 8.0,
            cx + 12.2,
            head_y - 2.0,
        );
        cr.close_path();
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.09, 0.15, 0.22, 0.22);
        cr.set_line_width(0.8);
        let _ = cr.stroke();
    } else if hair_style == "long" {
        cr.set_source_rgb(hair.0, hair.1, hair.2);
        cr.move_to(cx - 11.8, head_y - 2.5);
        cr.curve_to(
            cx - 14.2,
            head_y + 9.0,
            cx - 13.0,
            body_y + 8.5,
            cx - 8.5,
            body_y + 9.8,
        );
        cr.line_to(cx + 8.5, body_y + 9.8);
        cr.curve_to(
            cx + 13.0,
            body_y + 8.5,
            cx + 14.2,
            head_y + 9.0,
            cx + 11.8,
            head_y - 2.5,
        );
        cr.close_path();
        let _ = cr.fill_preserve();
        cr.set_source_rgb(hair_dark.0, hair_dark.1, hair_dark.2);
        cr.set_line_width(0.8);
        let _ = cr.stroke();
    }

    // 3. Tucked seated feet
    cr.set_source_rgb(0.11, 0.16, 0.23);
    draw_rounded_rect(cr, cx - 7.8, 40.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();
    draw_rounded_rect(cr, cx + 2.4, 40.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();

    // 4. Outfit torso
    draw_outfit(cr, cx, body_y, &outfit);

    // Hands
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    cr.arc(cx - 7.8, body_y + 8.0, 2.2, 0.0, 2.0 * PI);
    let _ = cr.fill();
    if hovered {
        let wave = (phase * 2.8).sin();
        let wx = cx + 11.4 + wave * 1.7;
        let wy = body_y + 0.5 + wave.abs() * 1.1;
        cr.set_line_width(2.8);
        cr.move_to(cx + 8.2, body_y + 5.2);
        cr.line_to(wx, wy);
        let _ = cr.stroke();
        cr.arc(wx, wy, 2.25, 0.0, 2.0 * PI);
        let _ = cr.fill();
    } else {
        cr.arc(cx + 7.8, body_y + 8.0, 2.2, 0.0, 2.0 * PI);
        let _ = cr.fill();
    }

    // 5. Ears
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    cr.arc(cx - 10.6, head_y + 1.0, 2.3, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.arc(cx + 10.6, head_y + 1.0, 2.3, 0.0, 2.0 * PI);
    let _ = cr.fill();

    // 6. Head
    let _ = cr.save();
    cr.translate(cx, head_y);
    cr.scale(1.04, 0.96);
    cr.arc(0.0, 0.0, 10.8, 0.0, 2.0 * PI);
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.09, 0.15, 0.22, 0.20);
    cr.set_line_width(0.85);
    let _ = cr.stroke();
    let _ = cr.restore();

    // 7. Rosy cheeks
    cr.set_source_rgba(blush.0, blush.1, blush.2, if hovered { 0.52 } else { 0.30 });
    let _ = cr.save();
    cr.translate(cx - 6.2, head_y + 3.2);
    cr.scale(1.3, 0.75);
    cr.arc(0.0, 0.0, 1.9, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();
    let _ = cr.save();
    cr.translate(cx + 6.2, head_y + 3.2);
    cr.scale(1.3, 0.75);
    cr.arc(0.0, 0.0, 1.9, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    // 8. Eyes & mouth
    let eye_y = head_y + 0.8;
    let lx = cx - 4.1;
    let rx = cx + 4.1;
    if blinking {
        cr.set_source_rgb(0.09, 0.14, 0.20);
        cr.set_line_width(1.45);
        cr.arc(lx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
        let _ = cr.stroke();
        cr.arc(rx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
        let _ = cr.stroke();
    } else {
        cr.set_source_rgb(0.08, 0.12, 0.18);
        cr.arc(lx, eye_y, 2.05, 0.0, 2.0 * PI);
        let _ = cr.fill();
        cr.arc(rx, eye_y, 2.05, 0.0, 2.0 * PI);
        let _ = cr.fill();

        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        cr.arc(lx - 0.65, eye_y - 0.7, 0.72, 0.0, 2.0 * PI);
        let _ = cr.fill();
        cr.arc(rx - 0.65, eye_y - 0.7, 0.72, 0.0, 2.0 * PI);
        let _ = cr.fill();
    }

    cr.set_source_rgb(0.18, 0.16, 0.20);
    cr.set_line_width(1.25);
    if hovered {
        cr.arc(cx, head_y + 4.1, 2.8, PI * 0.10, PI * 0.90);
    } else {
        cr.arc(cx, head_y + 4.1, 2.2, PI * 0.18, PI * 0.82);
    }
    let _ = cr.stroke();

    // 9. Hair & optional ghutra/agal
    draw_hair(
        cr,
        cx,
        head_y,
        &hair_style,
        hair,
        hair_dark,
        hair_hi,
        outfit == "thobe",
    );

    // 10. Accessory
    draw_accessory(cr, cx, head_y, body_y, &accessory, phase);

    let _ = cr.restore();
}

fn draw_outfit(cr: &cairo::Context, cx: f64, body_y: f64, outfit: &str) {
    match outfit {
        "thobe" => {
            cr.set_source_rgb(0.972, 0.980, 0.992);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.4, 5.5);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.09, 0.15, 0.22, 0.22);
            cr.set_line_width(0.85);
            let _ = cr.stroke();

            cr.set_source_rgb(0.88, 0.91, 0.94);
            draw_rounded_rect(cr, cx - 3.6, body_y - 0.6, 7.2, 2.6, 1.2);
            let _ = cr.fill();

            cr.set_source_rgb(0.831, 0.686, 0.216);
            cr.set_line_width(1.1);
            cr.move_to(cx, body_y + 1.6);
            cr.line_to(cx, body_y + 6.4);
            let _ = cr.stroke();
            cr.arc(cx, body_y + 3.8, 0.85, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "blazer" => {
            cr.set_source_rgb(0.043, 0.098, 0.188);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.2, 5.2);
            let _ = cr.fill();

            cr.set_source_rgb(0.97, 0.98, 0.99);
            cr.move_to(cx - 3.5, body_y);
            cr.line_to(cx + 3.5, body_y);
            cr.line_to(cx, body_y + 6.2);
            cr.close_path();
            let _ = cr.fill();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.move_to(cx - 1.1, body_y + 1.0);
            cr.line_to(cx + 1.1, body_y + 1.0);
            cr.line_to(cx + 1.4, body_y + 6.4);
            cr.line_to(cx, body_y + 7.8);
            cr.line_to(cx - 1.4, body_y + 6.4);
            cr.close_path();
            let _ = cr.fill();

            cr.set_source_rgb(0.831, 0.686, 0.216);
            cr.arc(cx + 4.4, body_y + 4.2, 1.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "cyber" => {
            cr.set_source_rgb(0.086, 0.133, 0.208);
            draw_rounded_rect(cr, cx - 9.4, body_y, 18.8, 12.2, 5.0);
            let _ = cr.fill();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.set_line_width(1.3);
            cr.move_to(cx - 7.6, body_y + 2.2);
            cr.line_to(cx - 3.4, body_y + 4.2);
            cr.line_to(cx + 3.4, body_y + 4.2);
            cr.line_to(cx + 7.6, body_y + 2.2);
            let _ = cr.stroke();

            cr.set_source_rgb(0.831, 0.686, 0.216);
            draw_sparkle(cr, cx, body_y + 7.8, 2.1);
            let _ = cr.fill();
        }
        _ => {
            cr.set_source_rgb(0.059, 0.463, 0.431);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.2, 5.4);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.043, 0.098, 0.188, 0.24);
            cr.set_line_width(0.8);
            let _ = cr.stroke();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cx - 5.8, body_y - 0.5, 11.6, 3.0, 1.5);
            let _ = cr.fill();

            cr.set_source_rgba(0.96, 0.98, 0.99, 0.92);
            cr.set_line_width(1.0);
            cr.move_to(cx - 2.3, body_y + 2.2);
            cr.line_to(cx - 2.3, body_y + 6.4);
            cr.move_to(cx + 2.3, body_y + 2.2);
            cr.line_to(cx + 2.3, body_y + 6.4);
            let _ = cr.stroke();

            cr.set_source_rgba(0.043, 0.098, 0.188, 0.20);
            cr.set_line_width(0.85);
            draw_rounded_rect(cr, cx - 4.8, body_y + 7.4, 9.6, 3.6, 1.5);
            let _ = cr.stroke();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hair(
    cr: &cairo::Context,
    cx: f64,
    head_y: f64,
    style: &str,
    hair: (f64, f64, f64),
    hair_dark: (f64, f64, f64),
    hair_hi: (f64, f64, f64),
    with_ghutra: bool,
) {
    cr.set_source_rgb(hair.0, hair.1, hair.2);

    match style {
        "curly" => {
            let puffs = [
                (cx - 8.5, head_y - 4.8, 3.8),
                (cx - 5.2, head_y - 8.8, 4.3),
                (cx, head_y - 10.0, 4.6),
                (cx + 5.2, head_y - 8.8, 4.3),
                (cx + 8.5, head_y - 4.8, 3.8),
                (cx - 2.6, head_y - 6.6, 3.2),
                (cx + 2.8, head_y - 6.4, 3.2),
            ];
            for (px, py, pr) in puffs {
                cr.arc(px, py, pr, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
            cr.set_source_rgba(hair_hi.0, hair_hi.1, hair_hi.2, 0.45);
            cr.arc(cx - 2.0, head_y - 9.4, 2.1, PI * 1.1, PI * 1.85);
            cr.set_line_width(1.1);
            let _ = cr.stroke();
        }
        "spiky" => {
            cr.move_to(cx - 10.6, head_y - 1.5);
            cr.line_to(cx - 12.2, head_y - 7.8);
            cr.line_to(cx - 7.5, head_y - 8.0);
            cr.line_to(cx - 6.2, head_y - 13.6);
            cr.line_to(cx - 1.4, head_y - 10.2);
            cr.line_to(cx + 1.8, head_y - 14.5);
            cr.line_to(cx + 5.2, head_y - 9.8);
            cr.line_to(cx + 10.6, head_y - 11.4);
            cr.line_to(cx + 9.8, head_y - 5.5);
            cr.line_to(cx + 11.0, head_y - 1.5);
            cr.curve_to(
                cx + 6.5,
                head_y - 5.2,
                cx + 1.5,
                head_y - 5.6,
                cx - 2.5,
                head_y - 4.4,
            );
            cr.curve_to(
                cx - 6.0,
                head_y - 3.6,
                cx - 8.8,
                head_y - 4.0,
                cx - 10.6,
                head_y - 1.5,
            );
            cr.close_path();
            let _ = cr.fill_preserve();
            cr.set_source_rgb(hair_dark.0, hair_dark.1, hair_dark.2);
            cr.set_line_width(0.8);
            let _ = cr.stroke();
        }
        "long" => {
            cr.arc(cx, head_y - 1.2, 11.4, PI * 0.96, PI * 2.04);
            cr.curve_to(
                cx + 9.5,
                head_y - 3.5,
                cx + 4.5,
                head_y - 5.2,
                cx,
                head_y - 4.0,
            );
            cr.curve_to(
                cx - 4.5,
                head_y - 5.2,
                cx - 9.5,
                head_y - 3.5,
                cx - 11.3,
                head_y - 0.5,
            );
            cr.close_path();
            let _ = cr.fill();

            draw_rounded_rect(cr, cx - 12.0, head_y - 2.0, 3.0, 10.5, 1.5);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 9.0, head_y - 2.0, 3.0, 10.5, 1.5);
            let _ = cr.fill();

            cr.set_source_rgba(hair_hi.0, hair_hi.1, hair_hi.2, 0.50);
            cr.set_line_width(1.2);
            cr.arc(cx, head_y - 2.0, 7.6, PI * 1.22, PI * 1.55);
            let _ = cr.stroke();
        }
        _ => {
            cr.arc(cx, head_y - 1.2, 11.4, PI * 0.95, PI * 2.05);
            cr.curve_to(
                cx + 10.0,
                head_y - 3.0,
                cx + 6.0,
                head_y - 5.6,
                cx + 1.0,
                head_y - 4.2,
            );
            cr.curve_to(
                cx - 3.5,
                head_y - 3.2,
                cx - 8.2,
                head_y - 3.6,
                cx - 11.3,
                head_y - 0.4,
            );
            cr.close_path();
            let _ = cr.fill_preserve();
            cr.set_source_rgb(hair_dark.0, hair_dark.1, hair_dark.2);
            cr.set_line_width(0.8);
            let _ = cr.stroke();

            cr.set_source_rgba(hair_hi.0, hair_hi.1, hair_hi.2, 0.48);
            cr.set_line_width(1.2);
            cr.arc(cx - 1.0, head_y - 2.2, 7.4, PI * 1.20, PI * 1.62);
            let _ = cr.stroke();
        }
    }

    if with_ghutra {
        cr.set_source_rgb(0.980, 0.988, 0.996);
        cr.arc(cx, head_y - 1.4, 11.8, PI * 1.02, PI * 1.98);
        cr.curve_to(
            cx + 9.0,
            head_y - 5.6,
            cx - 9.0,
            head_y - 5.6,
            cx - 11.8,
            head_y - 1.0,
        );
        cr.close_path();
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.09, 0.15, 0.22, 0.20);
        cr.set_line_width(0.8);
        let _ = cr.stroke();

        cr.set_source_rgba(0.831, 0.686, 0.216, 0.65);
        cr.set_line_width(0.9);
        cr.move_to(cx - 10.6, head_y - 3.6);
        cr.curve_to(
            cx - 4.0,
            head_y - 6.0,
            cx + 4.0,
            head_y - 6.0,
            cx + 10.6,
            head_y - 3.6,
        );
        let _ = cr.stroke();

        cr.set_source_rgb(0.08, 0.10, 0.14);
        cr.set_line_width(2.0);
        cr.move_to(cx - 9.4, head_y - 7.8);
        cr.curve_to(
            cx - 4.5,
            head_y - 10.2,
            cx + 4.5,
            head_y - 10.2,
            cx + 9.4,
            head_y - 7.8,
        );
        let _ = cr.stroke();

        cr.set_source_rgba(0.32, 0.36, 0.42, 0.55);
        cr.set_line_width(0.7);
        cr.move_to(cx - 8.4, head_y - 8.6);
        cr.curve_to(
            cx - 4.0,
            head_y - 10.7,
            cx + 4.0,
            head_y - 10.7,
            cx + 8.4,
            head_y - 8.6,
        );
        let _ = cr.stroke();
    }
}

fn draw_accessory(
    cr: &cairo::Context,
    cx: f64,
    head_y: f64,
    body_y: f64,
    accessory: &str,
    phase: f64,
) {
    match accessory {
        "glasses" => {
            let eye_y = head_y + 0.8;
            cr.set_source_rgba(0.85, 0.96, 0.98, 0.28);
            draw_rounded_rect(cr, cx - 8.2, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 1.4, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.fill();

            cr.set_source_rgb(0.11, 0.17, 0.24);
            cr.set_line_width(1.15);
            draw_rounded_rect(cr, cx - 8.2, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.stroke();
            draw_rounded_rect(cr, cx + 1.4, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.stroke();

            cr.move_to(cx - 1.4, eye_y - 0.3);
            cr.line_to(cx + 1.4, eye_y - 0.3);
            let _ = cr.stroke();
        }
        "headphones" => {
            cr.set_source_rgb(0.06, 0.12, 0.21);
            cr.set_line_width(2.2);
            cr.arc(cx, head_y - 0.4, 12.2, PI * 1.03, PI * 1.97);
            let _ = cr.stroke();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cx - 13.6, head_y - 2.4, 3.3, 6.8, 1.5);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 10.3, head_y - 2.4, 3.3, 6.8, 1.5);
            let _ = cr.fill();

            cr.set_source_rgb(0.09, 0.15, 0.24);
            draw_rounded_rect(cr, cx - 14.0, head_y - 1.6, 2.0, 5.2, 1.0);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 12.0, head_y - 1.6, 2.0, 5.2, 1.0);
            let _ = cr.fill();

            cr.set_source_rgb(0.831, 0.686, 0.216);
            cr.arc(cx + 13.0, head_y + 1.0, 0.7, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "visor" => {
            let eye_y = head_y + 0.6;
            let glow = 0.72 + 0.14 * (phase * 0.9).sin();
            cr.set_source_rgba(0.063, 0.725, 0.506, glow);
            draw_rounded_rect(cr, cx - 9.4, eye_y - 2.8, 18.8, 5.6, 2.4);
            let _ = cr.fill_preserve();

            cr.set_source_rgb(0.043, 0.098, 0.188);
            cr.set_line_width(1.1);
            let _ = cr.stroke();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.68);
            cr.set_line_width(1.2);
            cr.move_to(cx - 6.2, eye_y - 1.4);
            cr.line_to(cx - 3.6, eye_y + 1.4);
            cr.move_to(cx - 2.2, eye_y - 1.4);
            cr.line_to(cx - 0.6, eye_y + 0.4);
            let _ = cr.stroke();
        }
        "coffee" => {
            let cup_x = cx - 15.2;
            let cup_y = body_y + 3.4;

            cr.set_source_rgb(0.95, 0.97, 0.98);
            cr.set_line_width(1.2);
            cr.arc(cup_x + 0.2, cup_y + 3.0, 1.6, PI * 0.5, PI * 1.5);
            let _ = cr.stroke();

            cr.set_source_rgb(0.98, 0.98, 0.99);
            draw_rounded_rect(cr, cup_x, cup_y, 6.2, 6.2, 1.5);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.09, 0.15, 0.22, 0.28);
            cr.set_line_width(0.75);
            let _ = cr.stroke();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cup_x + 0.4, cup_y + 2.1, 5.4, 2.2, 0.6);
            let _ = cr.fill();

            let sway = (phase * 1.3).sin() * 0.8;
            cr.set_source_rgba(0.96, 0.99, 1.0, 0.75);
            cr.set_line_width(0.9);
            cr.move_to(cup_x + 2.0, cup_y - 0.8);
            cr.curve_to(
                cup_x + 1.2 + sway,
                cup_y - 2.6,
                cup_x + 2.8 - sway,
                cup_y - 3.8,
                cup_x + 2.1,
                cup_y - 5.2,
            );
            cr.move_to(cup_x + 4.3, cup_y - 0.8);
            cr.curve_to(
                cup_x + 3.6 - sway,
                cup_y - 2.4,
                cup_x + 5.0 + sway,
                cup_y - 3.6,
                cup_x + 4.2,
                cup_y - 4.9,
            );
            let _ = cr.stroke();
        }
        "crown" => {
            let cy = head_y - 11.4;
            cr.set_source_rgb(0.831, 0.686, 0.216);
            cr.move_to(cx - 5.6, cy + 2.6);
            cr.line_to(cx - 6.2, cy - 2.4);
            cr.line_to(cx - 2.6, cy + 0.2);
            cr.line_to(cx, cy - 3.6);
            cr.line_to(cx + 2.6, cy + 0.2);
            cr.line_to(cx + 6.2, cy - 2.4);
            cr.line_to(cx + 5.6, cy + 2.6);
            cr.close_path();
            let _ = cr.fill_preserve();

            cr.set_source_rgb(0.58, 0.44, 0.08);
            cr.set_line_width(0.8);
            let _ = cr.stroke();

            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.arc(cx, cy + 0.7, 1.15, 0.0, 2.0 * PI);
            let _ = cr.fill();

            cr.set_source_rgb(1.0, 0.96, 0.78);
            cr.arc(cx, cy - 3.7, 0.85, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.arc(cx - 6.2, cy - 2.5, 0.75, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.arc(cx + 6.2, cy - 2.5, 0.75, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        _ => {}
    }
}

fn build_pill_group<G, S>(
    guide: &QuickGuide,
    draft: &Rc<RefCell<CompanionConfig>>,
    preview: &DrawingArea,
    options: &[(&str, &str)],
    hover_title: &str,
    hover_help: &str,
    get_val: G,
    set_val: S,
) -> GtkBox
where
    G: Fn(&CompanionConfig) -> &str,
    S: Fn(&mut CompanionConfig, String) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_valign(Align::Center);
    row.set_halign(Align::End);

    let current = get_val(&draft.borrow()).to_ascii_lowercase();
    let mut buttons: Vec<(String, Button)> = Vec::new();
    for &(id, label) in options {
        let btn = Button::with_label(label);
        btn.add_css_class("pill-btn");
        set_css_flag(&btn, "selected", current == id);
        guide.attach_hover(&btn, hover_title, hover_help, Some(StatusBadge::Live));
        row.append(&btn);
        buttons.push((id.to_string(), btn));
    }

    let grp = Rc::new(buttons);
    let setter = Rc::new(set_val);
    for (id, btn) in grp.iter() {
        let id_c = id.clone();
        let grp_c = grp.clone();
        let draft_c = draft.clone();
        let preview_c = preview.clone();
        let setter_c = setter.clone();
        btn.connect_clicked(move |_| {
            {
                let mut cfg = draft_c.borrow_mut();
                setter_c(&mut cfg, id_c.clone());
            }
            for (k, b) in grp_c.iter() {
                set_css_flag(b, "selected", k == &id_c);
            }
            preview_c.queue_draw();
        });
    }

    row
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
        "Companion Studio",
        "Customize your live desktop & login companion. Changes sync safely to the greeter.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let draft = Rc::new(RefCell::new(state::load_companion_config()));
    let tick = Rc::new(Cell::new(0u64));
    let hovered = Rc::new(Cell::new(false));

    // ── Live Preview Card ────────────────────────────────────────────────────
    let preview_card = make_section_card("", None);
    let preview_row = GtkBox::new(Orientation::Horizontal, 16);
    preview_row.set_valign(Align::Center);

    let stage = GtkBox::new(Orientation::Vertical, 4);
    stage.add_css_class("studio-preview-stage");
    stage.set_halign(Align::Center);
    stage.set_valign(Align::Center);

    let preview_area = DrawingArea::new();
    preview_area.set_content_width(142);
    preview_area.set_content_height(152);

    let draft_draw = draft.clone();
    let tick_draw = tick.clone();
    let hov_draw = hovered.clone();
    preview_area.set_draw_func(move |_, cr, w, h| {
        draw_companion(
            cr,
            w as f64,
            h as f64,
            &draft_draw.borrow(),
            tick_draw.get(),
            hov_draw.get(),
        );
    });

    let motion = EventControllerMotion::new();
    let hov_enter = hovered.clone();
    let area_enter = preview_area.clone();
    motion.connect_enter(move |_, _, _| {
        hov_enter.set(true);
        area_enter.queue_draw();
    });
    let hov_leave = hovered.clone();
    let area_leave = preview_area.clone();
    motion.connect_leave(move |_| {
        hov_leave.set(false);
        area_leave.queue_draw();
    });
    preview_area.add_controller(motion);
    guide.attach_hover(
        &preview_area,
        "Live 2D Companion Preview",
        "Hover over your companion to see it wave! Matches the exact Cairo artwork shown in Gulf Shell.\nClick Save to apply everywhere.",
        Some(StatusBadge::Live),
    );

    stage.append(&preview_area);

    let info_col = GtkBox::new(Orientation::Vertical, 6);
    info_col.set_hexpand(true);
    info_col.set_valign(Align::Center);

    let name_tag = Label::new(Some(draft.borrow().display_name()));
    name_tag.add_css_class("studio-name-tag");
    name_tag.set_halign(Align::Start);
    name_tag.set_xalign(0.0);

    let eff_lvl = draft.borrow().effective_level();
    let xp_cur = draft.borrow().xp_in_current_level();
    let xp_pill = Label::new(Some(&format!("Lv. {}  •  {}/50 XP", eff_lvl, xp_cur)));
    xp_pill.add_css_class("studio-xp-pill");
    xp_pill.set_halign(Align::Start);

    let sync_note = Label::new(Some(
        "Saving writes ~/.config/gulf-os/companion.json and automatically syncs a read-only (0644) copy for the login greeter.",
    ));
    sync_note.add_css_class("setting-subtitle");
    sync_note.set_halign(Align::Start);
    sync_note.set_xalign(0.0);
    sync_note.set_wrap(true);

    info_col.append(&name_tag);
    info_col.append(&xp_pill);
    info_col.append(&sync_note);

    preview_row.append(&stage);
    preview_row.append(&info_col);
    preview_card.append(&preview_row);
    body.append(&preview_card);

    // Gentle idle animation timer (stops automatically if page widget is destroyed).
    let area_weak = preview_area.downgrade();
    let tick_anim = tick.clone();
    glib::timeout_add_local(Duration::from_millis(80), move || {
        let Some(area) = area_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        tick_anim.set(tick_anim.get().wrapping_add(1));
        if area.is_mapped() {
            area.queue_draw();
        }
        glib::ControlFlow::Continue
    });

    // ── Identity & Persona Card ──────────────────────────────────────────────
    let persona_card = make_section_card(
        "Identity & Persona",
        Some("Set your companion's name, visibility, specialty, and tone."),
    );

    let visible_sw = Switch::new();
    visible_sw.set_active(draft.borrow().visible);
    {
        let draft_c = draft.clone();
        visible_sw.connect_state_set(move |_, active| {
            draft_c.borrow_mut().visible = active;
            glib::Propagation::Proceed
        });
    }
    persona_card.append(
        SettingRow::new(
            guide,
            "Show on Desktop Shelf",
            "Display your companion perched on the Gulf AI pill.",
            "Hiding only conceals the character artwork; Gulf AI stays ready whenever you press the shortcut.\nApplies after saving.",
            Some(StatusBadge::Live),
            &visible_sw,
        )
        .widget(),
    );
    persona_card.append(&make_divider());

    let name_entry = Entry::new();
    name_entry.set_text(&draft.borrow().name);
    name_entry.set_placeholder_text(Some("Noor"));
    name_entry.set_width_chars(20);
    name_entry.add_css_class("field-entry");
    gtk4::prelude::EntryExt::set_alignment(&name_entry, 0.0);
    {
        let draft_c = draft.clone();
        let name_tag_c = name_tag.clone();
        name_entry.connect_changed(move |e| {
            let txt = e.text().to_string();
            let display = if txt.trim().is_empty() {
                "Noor".to_string()
            } else {
                txt.trim().to_string()
            };
            draft_c.borrow_mut().name = txt;
            name_tag_c.set_text(&display);
        });
    }
    persona_card.append(
        SettingRow::new(
            guide,
            "Companion Name",
            "Shown in Studio, greetings, and the AI system prompt.",
            "Pick any Arabic or English name for your assistant.\nApplies to both desktop and login screen after saving.",
            Some(StatusBadge::Live),
            &name_entry,
        )
        .widget(),
    );
    persona_card.append(&make_divider());

    let role_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("developer", "Dev"),
            ("business", "Business"),
            ("translator", "Translate"),
            ("general", "General"),
        ],
        "Education / Role",
        "Shapes your companion's expertise when answering questions in Gulf AI.\nUpdates immediately after saving.",
        |c| c.education.as_str(),
        |c, v| c.education = v,
    );
    persona_card.append(
        SettingRow::new(
            guide,
            "Education / Role",
            "Tailors Gulf AI's specialty and explanation style.",
            "Choose Dev, Business, Translate, or General assistant expertise.\nSaved inside companion.json and synced to the greeter.",
            Some(StatusBadge::Live),
            &role_pills,
        )
        .widget(),
    );
    persona_card.append(&make_divider());

    let tone_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("friendly", "Friendly"),
            ("concise", "Concise"),
            ("formal", "Formal"),
        ],
        "Speaking Tone",
        "Controls whether Gulf AI replies warmly, concisely, or formally.\nUpdates on your next chat after saving.",
        |c| c.tone.as_str(),
        |c, v| c.tone = v,
    );
    persona_card.append(
        SettingRow::new(
            guide,
            "Speaking Tone",
            "Choose how Gulf AI phrases its replies.",
            "Switch between Friendly, Concise, or Formal responses.\nApplies live after saving.",
            Some(StatusBadge::Live),
            &tone_pills,
        )
        .widget(),
    );
    body.append(&persona_card);

    // ── Appearance Card ──────────────────────────────────────────────────────
    let look_card = make_section_card(
        "Appearance & Gear",
        Some("Style skin tone, hair, outfit, and accessories with live preview."),
    );

    let skin_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("light", "Light"),
            ("warm", "Warm"),
            ("tan", "Tan"),
            ("deep", "Deep"),
        ],
        "Skin Tone",
        "Updates the preview right away.\nClick Save Companion to sync to Gulf Shell and the login screen.",
        |c| c.skin_tone.as_str(),
        |c, v| c.skin_tone = v,
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Skin Tone",
            "Choose your companion's complexion palette.",
            "Updates the live preview instantly.\nClick Save Companion to apply everywhere.",
            Some(StatusBadge::Live),
            &skin_pills,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    let hair_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("modern", "Modern"),
            ("curly", "Curly"),
            ("spiky", "Spiky"),
            ("long", "Long"),
        ],
        "Hair Style",
        "Switch between Modern, Curly, Spiky, and Long silhouettes.\nNote: Thobe outfit layers a traditional ghutra & agal on top.",
        |c| c.hair_style.as_str(),
        |c, v| c.hair_style = v,
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Hair Style",
            "Select the hairstyle silhouette.",
            "Previews instantaneously in the stage above.\nClick Save Companion to persist.",
            Some(StatusBadge::Live),
            &hair_pills,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    // Hair color swatches
    let swatch_row = GtkBox::new(Orientation::Horizontal, 6);
    swatch_row.set_valign(Align::Center);
    swatch_row.set_halign(Align::End);
    let mut swatch_btns: Vec<(String, Button)> = Vec::new();
    for &(name, hex) in HAIR_COLOR_PRESETS {
        let dot = DrawingArea::new();
        dot.set_content_width(16);
        dot.set_content_height(16);
        let rgb = parse_hex_rgb(hex, (0.133, 0.188, 0.235));
        dot.set_draw_func(move |_, cr, w, h| {
            let r = (w.min(h) as f64) / 2.0 - 1.0;
            cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, r, 0.0, 2.0 * PI);
            let _ = cr.fill();
        });
        let b = Button::new();
        b.add_css_class("swatch-btn");
        b.set_child(Some(&dot));
        let is_sel = draft.borrow().hair_color.trim().eq_ignore_ascii_case(hex);
        set_css_flag(&b, "selected", is_sel);
        guide.attach_hover(
            &b,
            &format!("Hair Color: {}", name),
            "Changes the preview hair tint immediately.\nClick Save Companion to keep your selection.",
            Some(StatusBadge::Live),
        );
        swatch_row.append(&b);
        swatch_btns.push((hex.to_string(), b));
    }
    let swatch_grp = Rc::new(swatch_btns);
    for (hex, b) in swatch_grp.iter() {
        let hex_c = hex.clone();
        let grp_c = swatch_grp.clone();
        let draft_c = draft.clone();
        let preview_c = preview_area.clone();
        b.connect_clicked(move |_| {
            draft_c.borrow_mut().hair_color = hex_c.clone();
            for (h, btn) in grp_c.iter() {
                set_css_flag(btn, "selected", h.eq_ignore_ascii_case(&hex_c));
            }
            preview_c.queue_draw();
        });
    }
    look_card.append(
        SettingRow::new(
            guide,
            "Hair Color",
            "Pick a Gulf-curated hair palette swatch.",
            "Choose from Slate, Jet, Chestnut, Amber, Emerald, or Gold.\nApplies immediately in the preview.",
            Some(StatusBadge::Live),
            &swatch_row,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    let outfit_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("hoodie", "Hoodie"),
            ("thobe", "Thobe"),
            ("blazer", "Blazer"),
            ("cyber", "Cyber"),
        ],
        "Outfit",
        "Try the cozy Gulf Hoodie, traditional Thobe with ghutra & agal, Executive Blazer, or Cyber jacket.\nClick Save Companion to sync everywhere.",
        |c| c.outfit.as_str(),
        |c, v| c.outfit = v,
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Outfit",
            "Switch attire including the traditional Gulf Thobe.",
            "Updates the live Cairo preview right away.\nSyncs cleanly to the login greeter on save.",
            Some(StatusBadge::Live),
            &outfit_pills,
        )
        .widget(),
    );
    look_card.append(&make_divider());

    let acc_pills = build_pill_group(
        guide,
        &draft,
        &preview_area,
        &[
            ("none", "None"),
            ("glasses", "Glasses"),
            ("headphones", "Audio"),
            ("visor", "Visor"),
            ("coffee", "Coffee"),
            ("crown", "Crown"),
        ],
        "Accessory",
        "Equip glasses, emerald headphones, AR visor, Gulf coffee cup, or gold crown.\nPreviews immediately and saves on click.",
        |c| c.accessory.as_str(),
        |c, v| c.accessory = v,
    );
    look_card.append(
        SettingRow::new(
            guide,
            "Accessories",
            "Add optional headwear, glasses, coffee, or a gold crown.",
            "Customize extra flair for your companion.\nClick Save Companion to update Gulf Shell and the greeter.",
            Some(StatusBadge::Live),
            &acc_pills,
        )
        .widget(),
    );

    body.append(&look_card);

    // ── Save Footer ──────────────────────────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.set_halign(Align::End);
    footer.set_margin_top(4);

    let save_btn = HelpActionButton::new(
        guide,
        "Save Companion",
        "Save Companion",
        "Saves ~/.config/gulf-os/companion.json and syncs a 0644 copy to /var/lib/gulf-os/greeter-state/companion.json.\nApplies live with no reboot required.",
        Some(StatusBadge::Live),
        "primary-btn",
    );

    let draft_save = draft.clone();
    let toast_save = toast.clone();
    save_btn.button().connect_clicked(move |_| {
        let mut cfg = draft_save.borrow().clone();
        if cfg.name.trim().is_empty() {
            cfg.name = "Noor".to_string();
        } else {
            cfg.name = cfg.name.trim().to_string();
        }
        match state::save_companion_config(&cfg) {
            Ok(()) => show_toast(
                &toast_save,
                "Saved companion & synced 0644 copy to greeter state.",
                false,
            ),
            Err(err) => show_toast(&toast_save, &err, true),
        }
    });

    footer.append(save_btn.button());
    body.append(&footer);

    scroll.set_child(Some(&body));
    scroll
}
