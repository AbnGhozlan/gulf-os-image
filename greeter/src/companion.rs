use crate::state::CompanionDisplayConfig;
use gtk::cairo::{self, LineCap, LineJoin};
use gtk4 as gtk;
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatekeeperMood {
    Idle,
    CoveringEyes,
    WrongCreds,
    Success,
}

#[derive(Debug, Clone, Copy)]
pub struct GatekeeperFrame {
    pub tick: u64,
    pub mood: GatekeeperMood,
    /// Smooth 0.0..=1.0 hand-raise progress for the privacy eye-cover animation.
    pub cover_progress: f64,
    /// Remaining ticks of head-shake animation on wrong credentials (0 = settled).
    pub shake_ticks: u32,
}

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

/// Renders the interactive 2D Cairo Gatekeeper Companion for `gulf-greeter`.
/// Mirrors the Gulf OS RPG companion art from `gulf-shell`, adding:
/// - Smooth dual-hand eye-covering privacy reaction while typing credentials
/// - Head-shake + gentle error expression on failed login
/// - Cheerful wave + sparkles on successful authentication
pub fn draw_gatekeeper(
    cr: &cairo::Context,
    width: f64,
    height: f64,
    cfg: &CompanionDisplayConfig,
    frame: GatekeeperFrame,
) {
    if width <= 2.0 || height <= 2.0 {
        return;
    }

    let vw = 48.0;
    let vh = 48.0;
    let scale = (width / vw).min(height / vh);
    let ox = (width - vw * scale) / 2.0;
    let oy = (height - vh * scale) / 2.0;

    let t = frame.tick as f64;
    let phase = t * 0.24;

    let bob = match frame.mood {
        GatekeeperMood::Success => -(t * 0.55).sin().abs() * 2.6,
        GatekeeperMood::WrongCreds => (t * 0.45).sin() * 0.6,
        GatekeeperMood::CoveringEyes => (t * 0.12).sin() * 0.75,
        GatekeeperMood::Idle => (t * 0.14).sin() * 1.15,
    };

    // Head-shake horizontal offset on wrong credential
    let head_shake_x = if frame.shake_ticks > 0 {
        let decay = (frame.shake_ticks as f64 / 16.0).min(1.0);
        (t * 2.1).sin() * 3.6 * decay
    } else {
        0.0
    };

    let blinking = frame.mood == GatekeeperMood::Idle
        && frame.cover_progress < 0.15
        && (frame.tick % 52 >= 50);

    let _ = cr.save();
    cr.translate(ox, oy);
    cr.scale(scale, scale);
    cr.set_line_cap(LineCap::Round);
    cr.set_line_join(LineJoin::Round);

    let (skin, blush) = skin_palette(&cfg.skin_tone);
    let skin_outline = darken(skin, 0.76);
    let hair = parse_hex_rgb(&cfg.hair_color, (0.133, 0.188, 0.235));
    let hair_dark = darken(hair, 0.72);
    let hair_hi = lighten(hair, 0.24);

    let outfit = cfg.outfit.trim().to_ascii_lowercase();
    let hair_style = cfg.hair_style.trim().to_ascii_lowercase();
    let accessory = cfg.accessory.trim().to_ascii_lowercase();

    let cx = 24.0;
    let head_cx = cx + head_shake_x;
    let head_y = 22.0 + bob;
    let body_y = 32.2 + bob * 0.55;

    // 1. Soft grounding shadow
    let _ = cr.save();
    cr.translate(cx, 46.0);
    cr.scale(1.0, 0.24);
    cr.set_source_rgba(0.02, 0.06, 0.14, 0.34);
    cr.arc(0.0, 0.0, 11.0 - bob.abs() * 0.4, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    // 2. Back hair or back ghutra drape
    if outfit == "thobe" {
        cr.set_source_rgb(0.955, 0.968, 0.985);
        cr.move_to(head_cx - 12.2, head_y - 2.0);
        cr.curve_to(
            head_cx - 14.5,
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
            head_cx + 14.5,
            head_y + 8.0,
            head_cx + 12.2,
            head_y - 2.0,
        );
        cr.close_path();
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.09, 0.15, 0.22, 0.22);
        cr.set_line_width(0.8);
        let _ = cr.stroke();
    } else if hair_style == "long" {
        cr.set_source_rgb(hair.0, hair.1, hair.2);
        cr.move_to(head_cx - 11.8, head_y - 2.5);
        cr.curve_to(
            head_cx - 14.2,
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
            head_cx + 14.2,
            head_y + 9.0,
            head_cx + 11.8,
            head_y - 2.5,
        );
        cr.close_path();
        let _ = cr.fill_preserve();
        cr.set_source_rgb(hair_dark.0, hair_dark.1, hair_dark.2);
        cr.set_line_width(0.8);
        let _ = cr.stroke();
    }

    // 3. Cute seated feet
    cr.set_source_rgb(0.11, 0.16, 0.23);
    draw_rounded_rect(cr, cx - 7.8, 41.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();
    draw_rounded_rect(cr, cx + 2.4, 41.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();

    // 4. Chibi torso & outfit
    draw_outfit(cr, cx, body_y, &outfit);

    // 5. Resting / waving hands (drawn behind head unless covering eyes)
    if frame.cover_progress <= 0.05 {
        cr.set_source_rgb(skin.0, skin.1, skin.2);
        cr.arc(cx - 7.8, body_y + 8.0, 2.2, 0.0, 2.0 * PI);
        let _ = cr.fill();

        if frame.mood == GatekeeperMood::Success {
            // Cheerful wave on successful unlock!
            let wave = (phase * 3.4).sin();
            let wx = cx + 12.6 + wave * 2.0;
            let wy = body_y - 0.8 + wave.abs() * 1.2;
            cr.set_line_width(2.9);
            cr.move_to(cx + 8.2, body_y + 4.8);
            cr.line_to(wx, wy);
            let _ = cr.stroke();
            cr.arc(wx, wy, 2.35, 0.0, 2.0 * PI);
            let _ = cr.fill();
        } else {
            cr.arc(cx + 7.8, body_y + 8.0, 2.2, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
    }

    // 6. Ears
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    cr.arc(head_cx - 10.6, head_y + 1.0, 2.3, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.arc(head_cx + 10.6, head_y + 1.0, 2.3, 0.0, 2.0 * PI);
    let _ = cr.fill();

    // 7. Head (soft chibi oval)
    let _ = cr.save();
    cr.translate(head_cx, head_y);
    cr.scale(1.04, 0.96);
    cr.arc(0.0, 0.0, 10.8, 0.0, 2.0 * PI);
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.09, 0.15, 0.22, 0.24);
    cr.set_line_width(0.85);
    let _ = cr.stroke();
    let _ = cr.restore();

    // 8. Rosy cheeks
    let blush_alpha = if frame.mood == GatekeeperMood::Success || frame.cover_progress > 0.3 {
        0.52
    } else if frame.mood == GatekeeperMood::WrongCreds {
        0.18
    } else {
        0.30
    };
    cr.set_source_rgba(blush.0, blush.1, blush.2, blush_alpha);
    let _ = cr.save();
    cr.translate(head_cx - 6.2, head_y + 3.2);
    cr.scale(1.3, 0.75);
    cr.arc(0.0, 0.0, 1.9, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    let _ = cr.save();
    cr.translate(head_cx + 6.2, head_y + 3.2);
    cr.scale(1.3, 0.75);
    cr.arc(0.0, 0.0, 1.9, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    // 9. Eyes & Mouth
    draw_face(cr, head_cx, head_y, frame.mood, blinking);

    // 10. Front Hair + optional Thobe Ghutra & Agal
    draw_hair(
        cr,
        head_cx,
        head_y,
        &hair_style,
        hair,
        hair_dark,
        hair_hi,
        outfit == "thobe",
    );

    // 11. Accessory (glasses, headphones, visor, coffee, crown)
    draw_accessory(cr, head_cx, head_y, body_y, &accessory, phase);

    // 12. PRIVACY REACTION: Raise BOTH hands smoothly over the eyes while typing PIN/Password!
    if frame.cover_progress > 0.05 {
        let p = frame.cover_progress.clamp(0.0, 1.0);
        // Smooth ease-out curve
        let ease = 1.0 - (1.0 - p) * (1.0 - p);

        let eye_y = head_y + 0.6;
        let left_rest = (cx - 7.8, body_y + 7.4);
        let right_rest = (cx + 7.8, body_y + 7.4);
        let left_target = (head_cx - 4.3, eye_y);
        let right_target = (head_cx + 4.3, eye_y);

        let lx = left_rest.0 + (left_target.0 - left_rest.0) * ease;
        let ly = left_rest.1 + (left_target.1 - left_rest.1) * ease;
        let rx = right_rest.0 + (right_target.0 - right_rest.0) * ease;
        let ry = right_rest.1 + (right_target.1 - right_rest.1) * ease;

        // Sleeved / skin forearms curving gracefully from shoulders to eyes
        let arm_color = outfit_sleeve_color(&outfit);
        cr.set_source_rgb(arm_color.0, arm_color.1, arm_color.2);
        cr.set_line_width(3.4);

        // Left arm
        cr.move_to(cx - 8.4, body_y + 4.2);
        cr.curve_to(
            cx - 11.2,
            body_y + 0.6,
            lx - 3.6,
            ly + 4.2,
            lx - 0.6,
            ly + 1.4,
        );
        let _ = cr.stroke();

        // Right arm
        cr.move_to(cx + 8.4, body_y + 4.2);
        cr.curve_to(
            cx + 11.2,
            body_y + 0.6,
            rx + 3.6,
            ry + 4.2,
            rx + 0.6,
            ry + 1.4,
        );
        let _ = cr.stroke();

        // Left & right cute chibi palms covering the eyes
        for (hx, hy) in [(lx, ly), (rx, ry)] {
            cr.set_source_rgb(skin.0, skin.1, skin.2);
            draw_rounded_rect(cr, hx - 3.4, hy - 2.6, 6.8, 5.2, 2.4);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(skin_outline.0, skin_outline.1, skin_outline.2, 0.55);
            cr.set_line_width(0.75);
            let _ = cr.stroke();

            // Subtle finger crease lines
            cr.set_source_rgba(skin_outline.0, skin_outline.1, skin_outline.2, 0.35);
            cr.set_line_width(0.6);
            cr.move_to(hx - 1.1, hy - 2.0);
            cr.line_to(hx - 1.1, hy - 0.3);
            cr.move_to(hx + 1.1, hy - 2.0);
            cr.line_to(hx + 1.1, hy - 0.3);
            let _ = cr.stroke();
        }
    }

    // 13. Mood FX (Success sparkles / WrongCreds sweat drop)
    match frame.mood {
        GatekeeperMood::Success => {
            let pulse = 2.6 + (phase * 2.4).sin() * 0.7;
            cr.set_source_rgba(0.831, 0.686, 0.216, 0.96);
            draw_sparkle(cr, head_cx + 13.0, 6.5 + bob * 0.4, pulse);
            let _ = cr.fill();

            cr.set_source_rgba(0.063, 0.725, 0.506, 0.92);
            draw_sparkle(cr, head_cx - 12.6, 8.0 - bob * 0.3, pulse * 0.65);
            let _ = cr.fill();
        }
        GatekeeperMood::WrongCreds => {
            let drop_y = head_y - 3.0 + (phase * 1.6).sin().abs() * 1.4;
            cr.set_source_rgba(0.32, 0.74, 0.98, 0.92);
            cr.move_to(head_cx + 11.6, drop_y - 2.4);
            cr.curve_to(
                head_cx + 13.2,
                drop_y + 0.2,
                head_cx + 13.0,
                drop_y + 2.0,
                head_cx + 11.6,
                drop_y + 2.0,
            );
            cr.curve_to(
                head_cx + 10.2,
                drop_y + 2.0,
                head_cx + 10.0,
                drop_y + 0.2,
                head_cx + 11.6,
                drop_y - 2.4,
            );
            cr.close_path();
            let _ = cr.fill();
        }
        _ => {}
    }

    let _ = cr.restore();
}

fn outfit_sleeve_color(outfit: &str) -> (f64, f64, f64) {
    match outfit {
        "thobe" => (0.972, 0.980, 0.992),
        "blazer" => (0.043, 0.098, 0.188),
        "cyber" => (0.086, 0.133, 0.208),
        _ => (0.059, 0.463, 0.431),
    }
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

fn draw_face(cr: &cairo::Context, cx: f64, head_y: f64, mood: GatekeeperMood, blinking: bool) {
    let eye_y = head_y + 0.8;
    let lx = cx - 4.1;
    let rx = cx + 4.1;

    match mood {
        GatekeeperMood::Success => {
            cr.set_source_rgb(0.09, 0.14, 0.20);
            cr.set_line_width(1.55);
            cr.arc(lx, eye_y + 0.8, 2.0, PI * 1.15, PI * 1.85);
            let _ = cr.stroke();
            cr.arc(rx, eye_y + 0.8, 2.0, PI * 1.15, PI * 1.85);
            let _ = cr.stroke();
        }
        GatekeeperMood::WrongCreds => {
            cr.set_source_rgb(0.08, 0.12, 0.18);
            cr.arc(lx, eye_y + 0.3, 1.9, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.arc(rx, eye_y + 0.3, 1.9, 0.0, 2.0 * PI);
            let _ = cr.fill();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
            cr.arc(lx - 0.5, eye_y - 0.2, 0.65, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.arc(rx - 0.5, eye_y - 0.2, 0.65, 0.0, 2.0 * PI);
            let _ = cr.fill();

            cr.set_source_rgb(0.12, 0.16, 0.22);
            cr.set_line_width(1.15);
            cr.move_to(lx - 2.2, eye_y - 2.2);
            cr.line_to(lx + 1.6, eye_y - 3.3);
            cr.move_to(rx + 2.2, eye_y - 2.2);
            cr.line_to(rx - 1.6, eye_y - 3.3);
            let _ = cr.stroke();
        }
        _ if blinking => {
            cr.set_source_rgb(0.09, 0.14, 0.20);
            cr.set_line_width(1.45);
            cr.arc(lx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
            let _ = cr.stroke();
            cr.arc(rx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
            let _ = cr.stroke();
        }
        _ => {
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
    }

    // Mouth
    cr.set_source_rgb(0.18, 0.16, 0.20);
    cr.set_line_width(1.25);
    match mood {
        GatekeeperMood::WrongCreds => {
            cr.arc(cx, head_y + 6.4, 2.0, PI * 1.20, PI * 1.80);
            let _ = cr.stroke();
        }
        GatekeeperMood::Success => {
            cr.arc(cx, head_y + 4.3, 2.7, PI * 0.12, PI * 0.88);
            let _ = cr.stroke();
        }
        GatekeeperMood::CoveringEyes => {
            // Polite little smile while not peeking
            cr.arc(cx, head_y + 4.5, 1.8, PI * 0.18, PI * 0.82);
            let _ = cr.stroke();
        }
        GatekeeperMood::Idle => {
            cr.arc(cx, head_y + 4.1, 2.2, PI * 0.18, PI * 0.82);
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

        // Iconic black double-ring Agal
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
