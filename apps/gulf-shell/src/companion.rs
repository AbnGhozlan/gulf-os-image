use crate::config::{self, CompanionConfig};
use gtk::cairo::{self, LineCap, LineJoin};
use gtk::glib;
use gtk4 as gtk;
use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionMood {
    Idle,
    Thinking,
    Happy,
    Worried,
}

#[derive(Debug, Clone, Copy)]
pub struct AnimFrame {
    pub bob_y: f64,
    pub blinking: bool,
    pub mood: CompanionMood,
    pub hovered: bool,
    pub sleepy: bool,
    pub phase: f64,
}

struct CompanionInner {
    config: CompanionConfig,
    last_mtime: Option<SystemTime>,
    mood: CompanionMood,
    mood_until: Option<Instant>,
    hovered: bool,
    is_sleepy_night: bool,
    tick: u64,
    listeners: Vec<Rc<dyn Fn()>>,
    speech_listeners: Vec<Rc<dyn Fn(&str)>>,
}

#[derive(Clone)]
pub struct CompanionState {
    inner: Rc<RefCell<CompanionInner>>,
}

fn check_sleepy_hour() -> bool {
    glib::DateTime::now_local()
        .map(|dt| {
            let h = dt.hour();
            (0..5).contains(&h)
        })
        .unwrap_or(false)
}

impl CompanionState {
    pub fn new() -> Self {
        let mut cfg = config::load_companion_config();
        let eff_lvl = cfg.effective_level();
        if cfg.level != eff_lvl {
            cfg.level = eff_lvl;
            config::save_companion_config(&cfg);
        }
        let mtime = config::companion_config_mtime();
        Self {
            inner: Rc::new(RefCell::new(CompanionInner {
                config: cfg,
                last_mtime: mtime,
                mood: CompanionMood::Idle,
                mood_until: None,
                hovered: false,
                is_sleepy_night: check_sleepy_hour(),
                tick: 0,
                listeners: Vec::new(),
                speech_listeners: Vec::new(),
            })),
        }
    }

    pub fn config(&self) -> CompanionConfig {
        self.inner.borrow().config.clone()
    }

    pub fn is_visible(&self) -> bool {
        self.inner.borrow().config.visible
    }

    pub fn set_config(&self, cfg: CompanionConfig, persist: bool) {
        if persist {
            config::save_companion_config(&cfg);
        }
        let mtime = config::companion_config_mtime();
        {
            let mut inner = self.inner.borrow_mut();
            inner.config = cfg;
            inner.last_mtime = mtime;
        }
        self.notify();
    }

    pub fn reload_if_changed(&self) -> bool {
        let mtime = config::companion_config_mtime();
        let changed = {
            let inner = self.inner.borrow();
            mtime.is_some() && mtime != inner.last_mtime
        };
        if !changed {
            return false;
        }
        let cfg = config::load_companion_config();
        config::sync_greeter_companion(&cfg);
        {
            let mut inner = self.inner.borrow_mut();
            inner.config = cfg;
            inner.last_mtime = mtime;
        }
        self.notify();
        true
    }

    pub fn reload_force(&self) {
        let cfg = config::load_companion_config();
        config::sync_greeter_companion(&cfg);
        let mtime = config::companion_config_mtime();
        let changed = {
            let mut inner = self.inner.borrow_mut();
            let diff = inner.config != cfg;
            inner.config = cfg;
            inner.last_mtime = mtime;
            diff
        };
        if changed {
            self.notify();
        }
    }

    pub fn set_hovered(&self, hovered: bool) {
        let changed = {
            let mut inner = self.inner.borrow_mut();
            let diff = inner.hovered != hovered;
            inner.hovered = hovered;
            diff
        };
        if changed {
            self.notify();
        }
    }

    pub fn set_mood(&self, mood: CompanionMood) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.mood = mood;
            inner.mood_until = match mood {
                CompanionMood::Happy => Some(Instant::now() + Duration::from_millis(2600)),
                CompanionMood::Worried => Some(Instant::now() + Duration::from_millis(3800)),
                _ => None,
            };
        }
        self.notify();
    }

    pub fn say(&self, message: &str) {
        if !self.is_visible() {
            return;
        }
        let listeners: Vec<Rc<dyn Fn(&str)>> = self.inner.borrow().speech_listeners.clone();
        for cb in listeners {
            cb(message);
        }
    }

    pub fn say_with_mood(&self, message: &str, mood: CompanionMood) {
        self.set_mood(mood);
        self.say(message);
    }

    /// Awards RPG XP and levels up every 50 XP, persisting to `companion.json`.
    /// Returns `Some(new_level)` if the companion leveled up.
    pub fn award_xp(&self, amount: u32) -> Option<u32> {
        if amount == 0 {
            return None;
        }
        let (cfg, leveled_up) = {
            let inner = self.inner.borrow();
            let mut cfg = inner.config.clone();
            let old_lvl = cfg.effective_level();
            cfg.xp = cfg.xp.saturating_add(amount);
            let new_lvl = cfg.level.max((cfg.xp / 50) + 1);
            cfg.level = new_lvl;
            let up = if new_lvl > old_lvl {
                Some(new_lvl)
            } else {
                None
            };
            (cfg, up)
        };
        self.set_config(cfg, true);
        if let Some(lvl) = leveled_up {
            self.say_with_mood(&format!("🎉 Level Up! Lv. {}", lvl), CompanionMood::Happy);
        }
        leveled_up
    }

    pub fn advance_tick(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.tick = inner.tick.wrapping_add(1);
        if inner.tick % 50 == 0 {
            inner.is_sleepy_night = check_sleepy_hour();
        }
        if matches!(inner.mood, CompanionMood::Happy | CompanionMood::Worried) {
            if let Some(until) = inner.mood_until {
                if Instant::now() >= until {
                    inner.mood = CompanionMood::Idle;
                    inner.mood_until = None;
                }
            }
        }
    }

    pub fn tick_count(&self) -> u64 {
        self.inner.borrow().tick
    }

    pub fn anim_frame(&self) -> AnimFrame {
        let inner = self.inner.borrow();
        let t = inner.tick as f64;
        let mood = inner.mood;
        let hovered = inner.hovered;
        let sleepy = mood == CompanionMood::Idle && !hovered && inner.is_sleepy_night;
        let bob_y = match mood {
            CompanionMood::Idle if sleepy => (t * 0.08).sin() * 0.85,
            CompanionMood::Idle if hovered => (t * 0.24).sin() * 1.4,
            CompanionMood::Idle => (t * 0.14).sin() * 1.15,
            CompanionMood::Thinking => (t * 0.28).sin() * 1.35,
            CompanionMood::Happy => -(t * 0.50).sin().abs() * 2.8,
            CompanionMood::Worried => (t * 0.65).sin() * 0.9,
        };
        // Natural blink every ~4 seconds (50 ticks @ 80ms = 4.0s, closed for 2 ticks = 160ms)
        let blinking =
            mood == CompanionMood::Idle && !sleepy && !hovered && (inner.tick % 50 >= 48);
        let phase = t * 0.24;
        AnimFrame {
            bob_y,
            blinking,
            mood,
            hovered,
            sleepy,
            phase,
        }
    }

    pub fn subscribe<F>(&self, cb: F)
    where
        F: Fn() + 'static,
    {
        self.inner.borrow_mut().listeners.push(Rc::new(cb));
    }

    pub fn subscribe_speech<F>(&self, cb: F)
    where
        F: Fn(&str) + 'static,
    {
        self.inner.borrow_mut().speech_listeners.push(Rc::new(cb));
    }

    fn notify(&self) {
        let listeners: Vec<Rc<dyn Fn()>> = self.inner.borrow().listeners.clone();
        for cb in listeners {
            cb();
        }
    }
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
        _ => ((0.918, 0.722, 0.573), (0.90, 0.53, 0.48)), // warm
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

/// Renders the layered minimalist chibi RPG companion into a Cairo context.
/// Scales cleanly from its virtual 42x46 coordinate space to any DrawingArea size.
pub fn draw_companion(
    cr: &cairo::Context,
    width: f64,
    height: f64,
    cfg: &CompanionConfig,
    frame: AnimFrame,
) {
    if width <= 2.0 || height <= 2.0 {
        return;
    }

    let vw = 42.0;
    let vh = 46.0;
    let scale = (width / vw).min(height / vh);
    let ox = (width - vw * scale) / 2.0;
    let oy = height - vh * scale;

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
    let bob = frame.bob_y;
    let head_y = 20.0 + bob;
    let body_y = 30.2 + bob * 0.55;

    // 1. Soft perched shadow on the pill edge
    let _ = cr.save();
    cr.translate(cx, 44.0);
    cr.scale(1.0, 0.24);
    cr.set_source_rgba(0.043, 0.098, 0.188, 0.22);
    cr.arc(0.0, 0.0, 10.5 - bob.abs() * 0.5, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();

    // 2. Back hair layer (for "long" hair) or back ghutra drape (for "thobe")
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

    // 3. Cute tucked seated feet
    cr.set_source_rgb(0.11, 0.16, 0.23);
    draw_rounded_rect(cr, cx - 7.8, 40.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();
    draw_rounded_rect(cr, cx + 2.4, 40.4 + bob * 0.25, 5.4, 3.2, 1.6);
    let _ = cr.fill();

    // 4. Chibi torso & outfit
    draw_outfit(cr, cx, body_y, &outfit);

    // Little hands: left rests on lap, right waves cheerfully when hovered!
    cr.set_source_rgb(skin.0, skin.1, skin.2);
    cr.arc(cx - 7.8, body_y + 8.0, 2.2, 0.0, 2.0 * PI);
    let _ = cr.fill();
    if frame.hovered && frame.mood != CompanionMood::Worried {
        let wave = (frame.phase * 2.8).sin();
        let wx = cx + 11.4 + wave * 1.7;
        let wy = body_y + 0.5 + wave.abs() * 1.1;
        // Little raised forearm stroke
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

    // 6. Head (soft chibi oval)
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
    let blush_alpha = if frame.mood == CompanionMood::Happy || frame.hovered {
        0.52
    } else if frame.mood == CompanionMood::Worried {
        0.16
    } else {
        0.30
    };
    cr.set_source_rgba(blush.0, blush.1, blush.2, blush_alpha);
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

    // 8. Eyes & Mouth
    draw_face(cr, cx, head_y, frame);

    // 9. Front Hair & optional Thobe Ghutra + Agal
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

    // 10. Accessory (glasses, headphones, visor, coffee, crown)
    draw_accessory(cr, cx, head_y, body_y, &accessory, frame.phase);

    // 11. Mood FX (Thinking sparkles / Happy star / Worried sweat-drop / Sleepy crescent)
    match frame.mood {
        CompanionMood::Thinking => {
            let colors = [
                (0.063, 0.725, 0.506), // emerald
                (0.204, 0.827, 0.600), // light emerald
                (0.831, 0.686, 0.216), // gold
            ];
            for (i, &(r, g, b)) in colors.iter().enumerate() {
                let offset = i as f64 * 1.1;
                let dy = (frame.phase * 1.7 + offset).sin() * 1.4;
                let alpha = 0.55 + 0.45 * ((frame.phase * 1.7 + offset).cos() * 0.5 + 0.5);
                cr.set_source_rgba(r, g, b, alpha);
                cr.arc(cx + 6.5 + i as f64 * 4.0, 5.2 + dy, 1.45, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        CompanionMood::Happy => {
            let pulse = 2.6 + (frame.phase * 2.2).sin() * 0.7;
            cr.set_source_rgba(0.831, 0.686, 0.216, 0.95);
            draw_sparkle(cr, cx + 12.2, 6.2 + bob * 0.4, pulse);
            let _ = cr.fill();

            cr.set_source_rgba(0.063, 0.725, 0.506, 0.90);
            draw_sparkle(cr, cx - 12.0, 7.6 - bob * 0.3, pulse * 0.62);
            let _ = cr.fill();
        }
        CompanionMood::Worried => {
            // Subtle blue sweat drop on temple
            let drop_y = head_y - 3.0 + (frame.phase * 1.6).sin().abs() * 1.5;
            cr.set_source_rgba(0.22, 0.64, 0.95, 0.92);
            cr.move_to(cx + 11.4, drop_y - 2.4);
            cr.curve_to(
                cx + 13.0,
                drop_y + 0.2,
                cx + 12.8,
                drop_y + 2.0,
                cx + 11.4,
                drop_y + 2.0,
            );
            cr.curve_to(
                cx + 10.0,
                drop_y + 2.0,
                cx + 9.8,
                drop_y + 0.2,
                cx + 11.4,
                drop_y - 2.4,
            );
            cr.close_path();
            let _ = cr.fill();
        }
        CompanionMood::Idle if frame.sleepy => {
            // Tiny serene gold crescent moon floating during 00:00-05:00
            let drift = (frame.phase * 0.5).sin() * 0.9;
            let mx = cx + 13.2;
            let my = 6.2 + drift;
            cr.set_source_rgba(0.831, 0.686, 0.216, 0.92);
            cr.arc(mx, my, 2.7, PI * 0.22, PI * 1.78);
            cr.arc_negative(mx + 1.35, my - 0.35, 2.25, PI * 1.62, PI * 0.38);
            cr.close_path();
            let _ = cr.fill();
        }
        CompanionMood::Idle => {}
    }

    let _ = cr.restore();
}

fn draw_outfit(cr: &cairo::Context, cx: f64, body_y: f64, outfit: &str) {
    match outfit {
        "thobe" => {
            // Crisp ivory Gulf thobe
            cr.set_source_rgb(0.972, 0.980, 0.992);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.4, 5.5);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.09, 0.15, 0.22, 0.22);
            cr.set_line_width(0.85);
            let _ = cr.stroke();

            // Mandarin collar & gold placket accent
            cr.set_source_rgb(0.88, 0.91, 0.94);
            draw_rounded_rect(cr, cx - 3.6, body_y - 0.6, 7.2, 2.6, 1.2);
            let _ = cr.fill();

            cr.set_source_rgb(0.831, 0.686, 0.216); // gold trim
            cr.set_line_width(1.1);
            cr.move_to(cx, body_y + 1.6);
            cr.line_to(cx, body_y + 6.4);
            let _ = cr.stroke();

            cr.arc(cx, body_y + 3.8, 0.85, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "blazer" => {
            // Deep navy executive blazer
            cr.set_source_rgb(0.043, 0.098, 0.188);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.2, 5.2);
            let _ = cr.fill();

            // White shirt V-neck
            cr.set_source_rgb(0.97, 0.98, 0.99);
            cr.move_to(cx - 3.5, body_y);
            cr.line_to(cx + 3.5, body_y);
            cr.line_to(cx, body_y + 6.2);
            cr.close_path();
            let _ = cr.fill();

            // Emerald tie
            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.move_to(cx - 1.1, body_y + 1.0);
            cr.line_to(cx + 1.1, body_y + 1.0);
            cr.line_to(cx + 1.4, body_y + 6.4);
            cr.line_to(cx, body_y + 7.8);
            cr.line_to(cx - 1.4, body_y + 6.4);
            cr.close_path();
            let _ = cr.fill();

            // Gold lapel pin
            cr.set_source_rgb(0.831, 0.686, 0.216);
            cr.arc(cx + 4.4, body_y + 4.2, 1.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "cyber" => {
            // Sleek dark tech jacket
            cr.set_source_rgb(0.086, 0.133, 0.208);
            draw_rounded_rect(cr, cx - 9.4, body_y, 18.8, 12.2, 5.0);
            let _ = cr.fill();

            // Neon emerald tech collar & shoulder accents
            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.set_line_width(1.3);
            cr.move_to(cx - 7.6, body_y + 2.2);
            cr.line_to(cx - 3.4, body_y + 4.2);
            cr.line_to(cx + 3.4, body_y + 4.2);
            cr.line_to(cx + 7.6, body_y + 2.2);
            let _ = cr.stroke();

            // Gold core badge
            cr.set_source_rgb(0.831, 0.686, 0.216);
            draw_sparkle(cr, cx, body_y + 7.8, 2.1);
            let _ = cr.fill();
        }
        _ => {
            // Cozy Gulf emerald/teal hoodie (default)
            cr.set_source_rgb(0.059, 0.463, 0.431);
            draw_rounded_rect(cr, cx - 9.2, body_y, 18.4, 12.2, 5.4);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.043, 0.098, 0.188, 0.24);
            cr.set_line_width(0.8);
            let _ = cr.stroke();

            // Hood collar fold
            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cx - 5.8, body_y - 0.5, 11.6, 3.0, 1.5);
            let _ = cr.fill();

            // Hoodie drawstrings
            cr.set_source_rgba(0.96, 0.98, 0.99, 0.92);
            cr.set_line_width(1.0);
            cr.move_to(cx - 2.3, body_y + 2.2);
            cr.line_to(cx - 2.3, body_y + 6.4);
            cr.move_to(cx + 2.3, body_y + 2.2);
            cr.line_to(cx + 2.3, body_y + 6.4);
            let _ = cr.stroke();

            // Front pocket line
            cr.set_source_rgba(0.043, 0.098, 0.188, 0.20);
            cr.set_line_width(0.85);
            draw_rounded_rect(cr, cx - 4.8, body_y + 7.4, 9.6, 3.6, 1.5);
            let _ = cr.stroke();
        }
    }
}

fn draw_face(cr: &cairo::Context, cx: f64, head_y: f64, frame: AnimFrame) {
    let eye_y = head_y + 0.8;
    let lx = cx - 4.1;
    let rx = cx + 4.1;

    match frame.mood {
        CompanionMood::Happy => {
            // Joyful ^ ^ curved eyes
            cr.set_source_rgb(0.09, 0.14, 0.20);
            cr.set_line_width(1.55);
            cr.arc(lx, eye_y + 0.8, 2.0, PI * 1.15, PI * 1.85);
            let _ = cr.stroke();
            cr.arc(rx, eye_y + 0.8, 2.0, PI * 1.15, PI * 1.85);
            let _ = cr.stroke();
        }
        CompanionMood::Worried => {
            // Wide worried eyes + tilted concerned brows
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
        _ if frame.sleepy => {
            // Relaxed half-closed sleepy eyes (00:00 - 05:00)
            cr.set_source_rgb(0.09, 0.14, 0.20);
            cr.set_line_width(1.45);
            cr.arc(lx, eye_y - 0.4, 2.0, PI * 0.12, PI * 0.88);
            let _ = cr.stroke();
            cr.arc(rx, eye_y - 0.4, 2.0, PI * 0.12, PI * 0.88);
            let _ = cr.stroke();
        }
        _ if frame.blinking => {
            // Gentle closed blink curves
            cr.set_source_rgb(0.09, 0.14, 0.20);
            cr.set_line_width(1.45);
            cr.arc(lx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
            let _ = cr.stroke();
            cr.arc(rx, eye_y - 0.3, 1.9, PI * 0.15, PI * 0.85);
            let _ = cr.stroke();
        }
        _ => {
            // Glossy chibi eyes
            let pupil_dy = if frame.mood == CompanionMood::Thinking {
                -0.65
            } else {
                0.0
            };
            let pupil_dx = if frame.mood == CompanionMood::Thinking {
                0.55
            } else {
                0.0
            };

            cr.set_source_rgb(0.08, 0.12, 0.18);
            cr.arc(lx, eye_y, 2.05, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.arc(rx, eye_y, 2.05, 0.0, 2.0 * PI);
            let _ = cr.fill();

            // Specular highlights
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
            cr.arc(
                lx - 0.65 + pupil_dx,
                eye_y - 0.7 + pupil_dy,
                0.72,
                0.0,
                2.0 * PI,
            );
            let _ = cr.fill();
            cr.arc(
                rx - 0.65 + pupil_dx,
                eye_y - 0.7 + pupil_dy,
                0.72,
                0.0,
                2.0 * PI,
            );
            let _ = cr.fill();
        }
    }

    // Mouth
    cr.set_source_rgb(0.18, 0.16, 0.20);
    cr.set_line_width(1.25);
    match frame.mood {
        CompanionMood::Thinking => {
            // Curious little 'o'
            cr.arc(cx + 0.5, head_y + 5.2, 1.1, 0.0, 2.0 * PI);
            let _ = cr.stroke();
        }
        CompanionMood::Worried => {
            // Small concerned frown
            cr.arc(cx, head_y + 6.4, 2.0, PI * 1.20, PI * 1.80);
            let _ = cr.stroke();
        }
        CompanionMood::Happy => {
            // Bright cheerful smile
            cr.arc(cx, head_y + 4.3, 2.7, PI * 0.12, PI * 0.88);
            let _ = cr.stroke();
        }
        CompanionMood::Idle if frame.hovered => {
            // Cheerful hover grin
            cr.arc(cx, head_y + 4.1, 2.8, PI * 0.10, PI * 0.90);
            let _ = cr.stroke();
        }
        CompanionMood::Idle if frame.sleepy => {
            // Peaceful tiny sleepy sigh
            cr.arc(cx, head_y + 5.2, 0.85, 0.0, 2.0 * PI);
            let _ = cr.stroke();
        }
        CompanionMood::Idle => {
            // Warm gentle smile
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
            // Top cap + parted bangs + side locks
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

            // Side framing locks
            draw_rounded_rect(cr, cx - 12.0, head_y - 2.0, 3.0, 10.5, 1.5);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 9.0, head_y - 2.0, 3.0, 10.5, 1.5);
            let _ = cr.fill();

            // Shine arc
            cr.set_source_rgba(hair_hi.0, hair_hi.1, hair_hi.2, 0.50);
            cr.set_line_width(1.2);
            cr.arc(cx, head_y - 2.0, 7.6, PI * 1.22, PI * 1.55);
            let _ = cr.stroke();
        }
        _ => {
            // "modern": clean side-swept fringe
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

            // Modern swept lock & shine
            cr.set_source_rgba(hair_hi.0, hair_hi.1, hair_hi.2, 0.48);
            cr.set_line_width(1.2);
            cr.arc(cx - 1.0, head_y - 2.2, 7.4, PI * 1.20, PI * 1.62);
            let _ = cr.stroke();
        }
    }

    // Traditional Gulf Ghutra & Agal layered cleanly on top when outfit == "thobe"
    if with_ghutra {
        // White ghutra crown drape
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

        // Subtle red-gold traditional trim band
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
            // Subtle lens fill
            cr.set_source_rgba(0.85, 0.96, 0.98, 0.28);
            draw_rounded_rect(cr, cx - 8.2, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 1.4, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.fill();

            // Crisp frames
            cr.set_source_rgb(0.11, 0.17, 0.24);
            cr.set_line_width(1.15);
            draw_rounded_rect(cr, cx - 8.2, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.stroke();
            draw_rounded_rect(cr, cx + 1.4, eye_y - 2.6, 6.8, 5.2, 2.0);
            let _ = cr.stroke();

            // Bridge
            cr.move_to(cx - 1.4, eye_y - 0.3);
            cr.line_to(cx + 1.4, eye_y - 0.3);
            let _ = cr.stroke();
        }
        "headphones" => {
            // Arching headband
            cr.set_source_rgb(0.06, 0.12, 0.21);
            cr.set_line_width(2.2);
            cr.arc(cx, head_y - 0.4, 12.2, PI * 1.03, PI * 1.97);
            let _ = cr.stroke();

            // Emerald cushioned earcups
            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cx - 13.6, head_y - 2.4, 3.3, 6.8, 1.5);
            let _ = cr.fill();
            draw_rounded_rect(cr, cx + 10.3, head_y - 2.4, 3.3, 6.8, 1.5);
            let _ = cr.fill();

            // Dark outer shells + tiny gold LED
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
            // Glowing emerald AR visor
            let glow = 0.72 + 0.14 * (phase * 0.9).sin();
            cr.set_source_rgba(0.063, 0.725, 0.506, glow);
            draw_rounded_rect(cr, cx - 9.4, eye_y - 2.8, 18.8, 5.6, 2.4);
            let _ = cr.fill_preserve();

            cr.set_source_rgb(0.043, 0.098, 0.188);
            cr.set_line_width(1.1);
            let _ = cr.stroke();

            // Specular cyan-white streak
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.68);
            cr.set_line_width(1.2);
            cr.move_to(cx - 6.2, eye_y - 1.4);
            cr.line_to(cx - 3.6, eye_y + 1.4);
            cr.move_to(cx - 2.2, eye_y - 1.4);
            cr.line_to(cx - 0.6, eye_y + 0.4);
            let _ = cr.stroke();
        }
        "coffee" => {
            // Warm Gulf coffee cup held at the companion's left side (unlocked at Lv. 2)
            let cup_x = cx - 15.2;
            let cup_y = body_y + 3.4;

            // Cup handle
            cr.set_source_rgb(0.95, 0.97, 0.98);
            cr.set_line_width(1.2);
            cr.arc(cup_x + 0.2, cup_y + 3.0, 1.6, PI * 0.5, PI * 1.5);
            let _ = cr.stroke();

            // Ceramic cup body
            cr.set_source_rgb(0.98, 0.98, 0.99);
            draw_rounded_rect(cr, cup_x, cup_y, 6.2, 6.2, 1.5);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.09, 0.15, 0.22, 0.28);
            cr.set_line_width(0.75);
            let _ = cr.stroke();

            // Emerald sleeve band
            cr.set_source_rgb(0.063, 0.725, 0.506);
            draw_rounded_rect(cr, cup_x + 0.4, cup_y + 2.1, 5.4, 2.2, 0.6);
            let _ = cr.fill();

            // Rising gentle steam wisps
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
            // Gleaming Gulf gold miniature crown perched atop the head (unlocked at Lv. 3)
            let cy = head_y - 11.4;
            cr.set_source_rgb(0.831, 0.686, 0.216); // Gulf gold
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

            // Center emerald jewel
            cr.set_source_rgb(0.063, 0.725, 0.506);
            cr.arc(cx, cy + 0.7, 1.15, 0.0, 2.0 * PI);
            let _ = cr.fill();

            // Crown tip pearls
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
