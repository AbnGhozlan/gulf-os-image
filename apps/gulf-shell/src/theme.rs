use crate::config::{self, AppearanceConfig};
use gtk4 as gtk;
use gtk4::{gdk, glib, CssProvider};
use std::cell::RefCell;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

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
            "rgba(37, 99, 235, 0.16)",
            "rgba(37, 99, 235, 0.48)",
        ),
        "gold" => (
            "#d97706",
            "#b45309",
            "rgba(217, 119, 6, 0.16)",
            "rgba(217, 119, 6, 0.48)",
        ),
        "graphite" => (
            "#475569",
            "#334155",
            "rgba(71, 85, 105, 0.18)",
            "rgba(71, 85, 105, 0.48)",
        ),
        _ => (
            "#0d9488",
            "#0f766e",
            "rgba(13, 148, 136, 0.16)",
            "rgba(13, 148, 136, 0.48)",
        ),
    }
}

fn dock_metrics(dock_size: &str) -> (i32, i32, i32, &'static str) {
    // (pill_min_h, btn_min, icon_pad_v, padding_css)
    match dock_size {
        "compact" => (36, 30, 2, "3px 8px"),
        "large" => (50, 42, 4, "6px 12px"),
        _ => (40, 34, 3, "4px 10px"),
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
    let (dock_h, btn_min, pad_v, dock_pad) = dock_metrics(&cfg.dock_size);

    let outer_bg = if is_dark {
        if is_tinted {
            "rgba(18, 26, 36, 0.84)"
        } else {
            "rgba(18, 26, 36, 0.68)"
        }
    } else if is_tinted {
        "rgba(236, 243, 246, 0.80)"
    } else {
        "rgba(236, 243, 246, 0.62)"
    };

    let card_bg = if is_dark {
        if is_tinted {
            "rgba(30, 41, 59, 0.72)"
        } else {
            "rgba(30, 41, 59, 0.56)"
        }
    } else if is_tinted {
        "rgba(255, 255, 255, 0.72)"
    } else {
        "rgba(255, 255, 255, 0.50)"
    };

    let hover_bg = if is_dark {
        "rgba(51, 65, 85, 0.68)"
    } else {
        "rgba(255, 255, 255, 0.68)"
    };

    let border_col = if is_dark {
        "rgba(255, 255, 255, 0.14)"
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
        "rgba(255, 255, 255, 0.16)"
    } else {
        "rgba(15, 23, 42, 0.16)"
    };

    let mut css = format!(
        r#"
/* Outer bars / popups / pills */
#shortcuts-pill,
#gulf-ai-pill,
#dock-pill,
#status-pill,
.glass-card,
.glass-pill-card,
.followalong-pill-card,
.companion-speech-bubble,
popover.companion-popover > contents,
tooltip {{
    background-color: {outer_bg};
    border: 1px solid {border_col};
    color: {fg_primary};
}}

/* Cards & desktop widgets */
.widget-card,
.doctor-card,
.ai-msg-assistant,
.qs-row,
.ai-history-row,
.shortcut-action-btn,
.shortcut-sub-btn,
.clip-item-btn,
.qs-power-btn,
.followalong-action-btn {{
    background-color: {card_bg};
    border-color: {border_col};
    color: {fg_primary};
}}

/* Primary opaque text */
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
.status-segment-btn,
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

/* Secondary opaque text */
.panel-header-sub,
.widget-weather-cond,
.ai-empty-sub,
.doctor-row-sub,
.launcher-empty-label,
.ai-history-sub,
.widget-task-check.task-done label {{
    color: {fg_secondary};
}}

/* Hover states */
#shortcuts-pill:hover,
#gulf-ai-pill:hover,
#status-pill:hover,
.dock-item-btn:hover,
.shortcut-action-btn:hover,
.shortcut-sub-btn:hover,
.clip-item-btn:hover,
.qs-power-btn:hover,
.launcher-app-btn:hover,
.launcher-app-btn:focus,
.ai-history-row:hover,
.followalong-action-btn:hover,
.companion-speech-bubble.companion-bubble-clickable:hover {{
    background-color: {hover_bg};
    border-color: {accent_border};
    color: {fg_primary};
}}

/* Inputs */
.launcher-search-box,
.ai-input-row {{
    background-color: {input_bg};
    border-color: {border_col};
    color: {fg_primary};
}}
.launcher-search-box:focus-within,
.ai-input-row:focus-within {{
    border-color: {accent};
}}

.dock-separator {{
    background-color: {sep_col};
}}

/* Active & accent highlights */
#shortcuts-pill.pill-active,
#gulf-ai-pill.pill-active,
#status-pill.pill-active,
.dock-item-btn.dock-focused,
.ai-tab-btn.active,
.ai-provider-pill.active,
.ai-msg-user,
.launcher-app-btn.top-match {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: {fg_primary};
}}

.dock-dot-running {{
    background-color: {accent};
}}
.dock-dot-focused {{
    background-color: {accent};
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
.ai-new-chat-btn,
.status-lang-btn {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: {fg_primary};
}}
.ai-send-btn {{
    background-color: {accent};
    background-image: none;
    color: #ffffff;
}}
.ai-send-btn:hover {{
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

/* Dock sizing */
#dock-pill {{
    min-height: {dock_h}px;
    padding: {dock_pad};
}}
.dock-launcher-btn {{
    min-width: {btn_min}px;
    min-height: {btn_min}px;
}}
.dock-item-btn {{
    min-width: {btn_min}px;
    min-height: {btn_min}px;
    padding: {pad_v}px 4px 2px 4px;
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
        let _ = Command::new("swaybg")
            .args(["-i", &target, "-m", "fill"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    });
}
