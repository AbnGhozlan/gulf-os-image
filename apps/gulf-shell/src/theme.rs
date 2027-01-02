use crate::config::{self, AppearanceConfig};
use gtk4 as gtk;
use gtk4::{gdk, glib, CssProvider};
use std::cell::RefCell;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

thread_local! {
    static THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
    static LAST_WALLPAPER: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn resolve_is_dark(theme_mode: &str) -> bool {
    match config::normalize_theme_mode(theme_mode) {
        "midnight" => true,
        "auto" => {
            let hour = glib::DateTime::now_local()
                .map(|dt| dt.hour())
                .unwrap_or(12);
            hour >= 19 || hour < 6
        }
        _ => false,
    }
}

pub fn accent_rgb(accent: &str) -> (f64, f64, f64) {
    match config::normalize_accent(accent) {
        "blue" => (0.145, 0.388, 0.922),     // #2563eb
        "gold" => (0.851, 0.467, 0.024),     // #d97706
        "graphite" => (0.278, 0.333, 0.412), // #475569
        _ => (0.051, 0.580, 0.533),          // #0d9488
    }
}

fn accent_palette(accent: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match config::normalize_accent(accent) {
        "blue" => (
            "#2563eb",
            "#1d4ed8",
            "rgba(37, 99, 235, 0.18)",
            "rgba(37, 99, 235, 0.52)",
        ),
        "gold" => (
            "#d97706",
            "#b45309",
            "rgba(217, 119, 6, 0.18)",
            "rgba(217, 119, 6, 0.52)",
        ),
        "graphite" => (
            "#475569",
            "#334155",
            "rgba(71, 85, 105, 0.20)",
            "rgba(71, 85, 105, 0.52)",
        ),
        _ => (
            "#0d9488",
            "#0f766e",
            "rgba(13, 148, 136, 0.18)",
            "rgba(13, 148, 136, 0.52)",
        ),
    }
}

fn dock_metrics(dock_size: &str) -> (i32, i32, i32, &'static str) {
    // (dock_min_h, hit_target, dock_radius, dock_pad)
    match dock_size {
        "compact" => (40, 34, 14, "3px 8px"),
        "large" => (56, 46, 18, "5px 12px"),
        _ => (48, 40, 16, "4px 10px"),
    }
}

/// Applies unified Clear/Tinted frosted glass, Morning Light / Midnight / Auto theme,
/// Accent color, Dock sizing, and Reduced Motion live across all `gulf-shell` surfaces.
pub fn apply_appearance_css(cfg: &AppearanceConfig) {
    let Some(display) = gdk::Display::default() else {
        return;
    };

    let is_dark = resolve_is_dark(&cfg.theme_mode);
    let is_tinted = cfg.glass_style.eq_ignore_ascii_case("tinted");
    let (accent, accent_hover, accent_soft, accent_border) = accent_palette(&cfg.accent_color);
    let (dock_h, hit_min, dock_r, dock_pad) = dock_metrics(&cfg.dock_size);

    let dock_bg = if is_dark {
        if is_tinted {
            "rgba(18, 26, 36, 0.88)"
        } else {
            "rgba(18, 26, 36, 0.72)"
        }
    } else if is_tinted {
        "rgba(236, 243, 246, 0.84)"
    } else {
        "rgba(236, 243, 246, 0.66)"
    };

    let outer_pill_hover = if is_dark {
        "rgba(30, 41, 59, 0.88)"
    } else {
        "rgba(255, 255, 255, 0.80)"
    };

    let inner_pill_bg = if is_dark {
        "rgba(255, 255, 255, 0.10)"
    } else {
        "rgba(15, 23, 42, 0.07)"
    };

    let inner_pill_hover = if is_dark {
        "rgba(255, 255, 255, 0.18)"
    } else {
        "rgba(15, 23, 42, 0.12)"
    };

    let inner_pill_border = if is_dark {
        "rgba(255, 255, 255, 0.15)"
    } else {
        "rgba(15, 23, 42, 0.10)"
    };

    let card_bg = if is_dark {
        if is_tinted {
            "rgba(30, 41, 59, 0.74)"
        } else {
            "rgba(30, 41, 59, 0.56)"
        }
    } else if is_tinted {
        "rgba(255, 255, 255, 0.72)"
    } else {
        "rgba(255, 255, 255, 0.50)"
    };

    let hover_bg = if is_dark {
        "rgba(255, 255, 255, 0.14)"
    } else {
        "rgba(15, 23, 42, 0.08)"
    };

    let border_col = if is_dark {
        "rgba(255, 255, 255, 0.15)"
    } else {
        "rgba(255, 255, 255, 0.55)"
    };

    let fg_primary = if is_dark { "#f8fafc" } else { "#0f172a" };
    let fg_secondary = if is_dark { "#cbd5e1" } else { "#475569" };
    let input_bg = if is_dark {
        "rgba(15, 23, 42, 0.72)"
    } else {
        "rgba(255, 255, 255, 0.74)"
    };
    let sep_col = if is_dark {
        "rgba(255, 255, 255, 0.18)"
    } else {
        "rgba(15, 23, 42, 0.16)"
    };

    let mut css = format!(
        r#"
/* Outer Frosted-Glass Shelf Pills, Slim Center Dock, Status Capsule & Popups */
button#shortcuts-pill,
button#gulf-ai-pill,
button#gulf-search-pill,
button.shelf-outer-pill,
#dock-pill,
#status-pill,
.glass-card,
.glass-pill-card,
.followalong-pill-card,
.companion-speech-bubble,
popover.companion-popover > contents,
tooltip {{
    background-color: {dock_bg};
    background-image: none;
    border: 1px solid {border_col};
    color: {fg_primary};
}}

button#shortcuts-pill:hover,
button#gulf-ai-pill:hover,
button#gulf-search-pill:hover,
button.shelf-outer-pill:hover,
#status-pill:hover {{
    background-color: {outer_pill_hover};
    background-image: none;
    border-color: {accent_border};
    color: {fg_primary};
}}

/* Inner Dock & Status Buttons (NO GTK default white background bleed) */
button.dock-launcher-btn,
button.status-lang-btn {{
    background-color: {inner_pill_bg};
    background-image: none;
    box-shadow: none;
    border: 1px solid {inner_pill_border};
    color: {fg_primary};
}}

button#shortcuts-pill label,
button#gulf-ai-pill label,
button#gulf-search-pill label,
button#gulf-search-pill image,
button.shelf-outer-pill label,
button.dock-launcher-btn label,
button.status-lang-btn label,
button.status-segment-btn label {{
    color: {fg_primary};
}}

button.dock-launcher-btn:hover,
button.status-lang-btn:hover {{
    background-color: {inner_pill_hover};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {fg_primary};
}}

button.status-segment-btn,
button.dock-item-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    color: {fg_primary};
}}

button.status-segment-btn:hover,
button.dock-item-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border_col};
    color: {fg_primary};
}}

/* Cards & Desktop Widgets */
.widget-card,
.doctor-card,
.ai-msg-assistant,
.qs-row,
.ai-history-row,
button.shortcut-action-btn,
button.shortcut-sub-btn,
button.clip-item-btn,
button.qs-power-btn,
button.followalong-action-btn {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border_col};
    color: {fg_primary};
}}

/* Primary Opaque Text */
tooltip label,
.panel-header-title,
.widget-clock-time,
.widget-clock-date,
.widget-weather-title,
.widget-ring-pct,
.widget-stat-line,
.widget-tasks-title,
.widget-task-check,
.status-clock-label,
.ai-empty-title,
.ai-msg-text,
.ai-entry,
.launcher-search-entry,
.launcher-app-label,
.qs-value-label,
.osd-label,
.doctor-title,
.doctor-row-title,
.companion-speech-text,
.companion-menu-btn,
.ai-history-title,
.followalong-dismiss-btn {{
    color: {fg_primary};
}}

/* Secondary Opaque Text */
.panel-header-sub,
.widget-weather-cond,
.ai-empty-sub,
.doctor-row-sub,
.launcher-empty-label,
.ai-history-sub,
.widget-task-check.task-done label {{
    color: {fg_secondary};
}}

/* Hover states on cards/overlays */
button.shortcut-action-btn:hover,
button.shortcut-sub-btn:hover,
button.clip-item-btn:hover,
button.qs-power-btn:hover,
button.launcher-app-btn:hover,
button.launcher-app-btn:focus,
.ai-history-row:hover,
button.followalong-action-btn:hover,
.companion-speech-bubble.companion-bubble-clickable:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {fg_primary};
}}

button.launcher-app-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {fg_primary};
}}

/* Inputs */
.launcher-search-box,
.ai-input-row {{
    background-color: {input_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border_col};
    color: {fg_primary};
}}
entry.launcher-search-entry {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {fg_primary};
}}
entry.launcher-search-entry placeholder {{
    color: {fg_secondary};
}}
.launcher-search-box:focus-within,
.ai-input-row:focus-within {{
    border-color: {accent};
}}

.dock-separator {{
    background-color: {sep_col};
}}

/* Active & Accent Highlights */
button#shortcuts-pill.pill-active,
button#gulf-ai-pill.pill-active,
button#gulf-search-pill.pill-active,
button.shelf-outer-pill.pill-active,
button.dock-launcher-btn.pill-active,
#status-pill.pill-active,
button.dock-item-btn.dock-focused,
button.ai-tab-btn.active,
button.ai-provider-pill.active,
.ai-msg-user,
button.launcher-app-btn.top-match {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {fg_primary};
}}

button.dock-item-btn.dock-running,
button.dock-item-btn.dock-minimized {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
}}

.dock-dot-running,
.dock-dot-focused {{
    background-color: {accent};
}}
.dock-dot-minimized {{
    background-color: transparent;
    border: 1px solid {accent};
    min-width: 6px;
    min-height: 3px;
}}
.widget-clock-loc,
.widget-weather-glyph,
.widget-tasks-count,
.ai-header-badge,
.ai-sparkle,
.followalong-sparkle,
.companion-speech-sparkle,
.shortcut-icon,
.qs-icon-btn,
.osd-icon,
.ai-msg-meta,
.launcher-search-icon {{
    color: {accent};
}}
.widget-tasks-count,
button.ai-new-chat-btn {{
    background-color: {accent_soft};
    background-image: none;
    border-color: {accent_border};
    color: {fg_primary};
}}
button.status-lang-btn.lang-ar {{
    background-color: rgba(217, 119, 6, 0.22);
    background-image: none;
    border-color: rgba(217, 119, 6, 0.48);
    color: {fg_primary};
}}
button.ai-send-btn {{
    background-color: {accent};
    background-image: none;
    color: #ffffff;
}}
button.ai-send-btn:hover {{
    background-color: {accent_hover};
    background-image: none;
}}
.qs-scale highlight,
.osd-progress progress {{
    background-color: {accent};
    background-image: none;
}}
.qs-scale slider {{
    border-color: {accent};
}}
.widget-task-check check:checked {{
    background-color: {accent};
    border-color: {accent};
}}
.ai-tab-bar,
.ai-provider-group {{
    background-color: {card_bg};
    border-color: {border_col};
}}

/* Slim Icon-Forward Dock Sizing */
#dock-pill {{
    min-height: {dock_h}px;
    padding: {dock_pad};
    border-radius: {dock_r}px;
}}
button.dock-launcher-btn,
button.dock-item-btn {{
    min-width: {hit_min}px;
    min-height: {hit_min}px;
}}
button#shortcuts-pill,
button#gulf-ai-pill,
button#gulf-search-pill,
button.shelf-outer-pill,
#status-pill {{
    min-height: 42px;
}}
"#
    );

    if cfg.reduced_motion {
        css.push_str(
            r#"
* {
    transition-duration: 0ms;
}
"#,
        );
    }

    THEME_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let provider = guard.get_or_insert_with(|| {
            let p = CssProvider::new();
            gtk::style_context_add_provider_for_display(
                &display,
                &p,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            p
        });
        provider.load_from_string(&css);
    });
}

/// Applies `wallpaper_path` live via `swaybg` if set and present on disk.
/// Cleanly terminates any previous `swaybg` process so duplicate buffers never accumulate in RAM.
pub fn apply_wallpaper_if_needed(wallpaper_path: Option<&str>, force: bool) {
    let Some(raw) = wallpaper_path.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return;
    };
    if !Path::new(raw).is_file() {
        return;
    }

    let should_apply = LAST_WALLPAPER.with(|slot| {
        let mut cur = slot.borrow_mut();
        if !force && cur.as_deref() == Some(raw) {
            return false;
        }
        *cur = Some(raw.to_string());
        true
    });

    if !should_apply {
        return;
    }

    let target = raw.to_string();
    thread::spawn(move || {
        let _ = Command::new("pkill")
            .args(["-x", "swaybg"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        thread::sleep(Duration::from_millis(40));
        let still_running = Command::new("pgrep")
            .args(["-x", "swaybg"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if still_running {
            let _ = Command::new("pkill")
                .args(["-9", "-x", "swaybg"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            thread::sleep(Duration::from_millis(20));
        }
        let _ = Command::new("swaybg")
            .args(["-i", &target, "-m", "fill"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    });
}
