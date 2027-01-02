use crate::state::AppearanceConfig;
use gtk4 as gtk;
use gtk4::{gdk, CssProvider};
use gulf_ui::tokens::{MIDNIGHT_CLEAR, MIDNIGHT_TINTED, TINTED_LIGHT};
use std::cell::RefCell;

/// `gulf-settings`-specific styles layered on top of `gulf_ui::base_css()`.
/// Shared glass surfaces, typography, sidebar badges, buttons, scrollbars, and
/// floating toast styling live in `crates/gulf-ui/src/css.rs`.
pub const SETTINGS_CSS: &str = r#"
entry.icon-entry {
    font-size: 16px;
    min-width: 48px;
    padding: 4px 6px;
}

/* ── Quick Guide (collapsible, bottom of left sidebar) ─────────────── */

.quick-guide-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 14px;
    padding: 10px 12px;
}

.quick-guide-title {
    font-size: 12.5px;
    font-weight: 700;
    color: #0f172a;
}

.quick-guide-body {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

button.guide-toggle {
    background-color: rgba(255, 255, 255, 0.50);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 999px;
    color: #0f172a;
    padding: 5px 12px;
    min-height: 28px;
    font-size: 12px;
    font-weight: 600;
}

button.guide-toggle:hover,
button.guide-toggle.open {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.45);
    color: #0f172a;
}

/* ── Settings-Specific Cards ────────────────────────────────────────── */

.mode-card,
.deploy-card,
.net-row,
.health-card,
.mixer-row,
.proc-row {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 13px;
    padding: 11px 13px;
}

.deploy-card-active {
    background-color: rgba(13, 148, 136, 0.10);
    border: 1px solid rgba(13, 148, 136, 0.45);
    border-radius: 13px;
    padding: 12px 14px;
}

.net-summary-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(13, 148, 136, 0.30);
    border-radius: 16px;
    padding: 14px 16px;
}

.about-tile {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 12px;
    padding: 10px 12px;
}

.about-key {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.5px;
    color: #475569;
}

.about-val {
    font-size: 13.5px;
    font-weight: 600;
    color: #0f172a;
}

/* ── Warning Badge (Reboot only) ─────────────────────────────────────── */

.status-badge {
    font-size: 10px;
    font-weight: 700;
    border-radius: 999px;
    padding: 1px 7px;
    letter-spacing: 0.3px;
}

.badge-reboot {
    background-color: rgba(220, 38, 38, 0.14);
    color: #991b1b;
    border: 1px solid rgba(220, 38, 38, 0.36);
}

button.danger-btn .badge-reboot {
    background-color: rgba(220, 38, 38, 0.86);
    color: #ffffff;
    border-color: transparent;
}

button.danger-btn:hover .badge-reboot {
    background-color: rgba(255, 255, 255, 0.22);
    color: #ffffff;
    border-color: rgba(255, 255, 255, 0.35);
}

.ram-lock-badge {
    font-size: 10.5px;
    font-weight: 700;
    border-radius: 999px;
    padding: 2px 8px;
    background-color: rgba(217, 119, 6, 0.14);
    color: #92400e;
    border: 1px solid rgba(217, 119, 6, 0.38);
}

/* ── Login Clock Font Live Previews ─────────────────────────────────── */

button.font-preview-inter label {
    font-family: "Inter", "Cantarell", sans-serif;
}
button.font-preview-montserrat label {
    font-family: "Montserrat", "Inter", sans-serif;
}
button.font-preview-mono label {
    font-family: "JetBrains Mono", monospace;
}
button.font-preview-serif label {
    font-family: "Noto Serif", Georgia, serif;
}

/* ── Specialized Settings Controls ──────────────────────────────────── */

button.eye-btn {
    background-color: rgba(255, 255, 255, 0.80);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 10px;
    padding: 4px 10px;
    min-height: 32px;
    min-width: 40px;
    font-size: 12.5px;
    font-weight: 600;
}

button.eye-btn:hover {
    background-color: rgba(255, 255, 255, 0.94);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

button.swatch-btn {
    background-color: rgba(255, 255, 255, 0.86);
    background-image: none;
    box-shadow: none;
    border: 2px solid rgba(15, 23, 42, 0.14);
    border-radius: 999px;
    padding: 3px;
    min-width: 28px;
    min-height: 28px;
}

button.swatch-btn:hover {
    border-color: #0d9488;
}

button.swatch-btn.selected {
    border-color: #0d9488;
    border-width: 2.5px;
}

button.provider-card {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1.5px solid rgba(255, 255, 255, 0.55);
    border-radius: 14px;
    padding: 12px 14px;
}

button.provider-card:hover {
    background-color: rgba(255, 255, 255, 0.88);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.50);
}

button.provider-card.selected {
    background-color: rgba(13, 148, 136, 0.13);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

button.provider-card:disabled {
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    border-color: rgba(15, 23, 42, 0.08);
    color: #64748b;
}

/* ── Companion Studio Preview Stage ─────────────────────────────────── */

.studio-preview-stage {
    background-image: radial-gradient(circle at 50% 42%, rgba(13, 148, 136, 0.16), rgba(217, 119, 6, 0.08) 55%, rgba(255, 255, 255, 0.72) 100%);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 16px;
    padding: 12px;
}

.studio-name-tag {
    font-size: 15px;
    font-weight: 700;
    color: #0f172a;
}

.studio-xp-pill {
    font-size: 11px;
    font-weight: 700;
    color: #0d9488;
    background-color: rgba(13, 148, 136, 0.14);
    border: 1px solid rgba(13, 148, 136, 0.35);
    border-radius: 999px;
    padding: 2px 9px;
}

/* ── Wi-Fi QR Popup & Signal ───────────────────────────────────────── */

.qr-popup-card {
    background-color: #ffffff;
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 16px;
    padding: 14px;
}

.signal-bars {
    font-size: 12px;
    font-weight: 700;
    color: #0d9488;
}

/* ── AI Connection Status ───────────────────────────────────────────── */

.conn-status-ok {
    color: #0d9488;
    font-size: 12px;
    font-weight: 700;
}

.conn-status-err {
    color: #b91c1c;
    font-size: 12px;
    font-weight: 600;
}

.conn-status-pending {
    color: #475569;
    font-size: 12px;
    font-weight: 600;
}

/* ── Wallpaper Gallery ──────────────────────────────────────────────── */

button.wallpaper-tile {
    background-color: rgba(255, 255, 255, 0.50);
    background-image: none;
    box-shadow: none;
    border: 2px solid rgba(255, 255, 255, 0.55);
    border-radius: 13px;
    padding: 5px;
    color: #0f172a;
}

button.wallpaper-tile:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.55);
}

button.wallpaper-tile.selected {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

.wallpaper-thumb-frame {
    border-radius: 9px;
}

/* ── Privacy Shield Installed App Tiles ─────────────────────────────── */

button.app-shield-tile {
    background-color: rgba(255, 255, 255, 0.50);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 12px;
    padding: 8px 10px;
    color: #0f172a;
}

button.app-shield-tile:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.45);
}

button.app-shield-tile.selected {
    background-color: rgba(13, 148, 136, 0.15);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

.shield-tag {
    font-size: 10.5px;
    font-weight: 700;
    color: #0d9488;
    background-color: rgba(13, 148, 136, 0.14);
    border-radius: 999px;
    padding: 2px 7px;
}

.custom-id-chip {
    background-color: rgba(255, 255, 255, 0.68);
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 999px;
    padding: 2px 4px 2px 10px;
}

/* ── Maintenance Health & Diagnostics ───────────────────────────────── */

.health-dot-ok {
    min-width: 10px;
    min-height: 10px;
    border-radius: 999px;
    background-color: #059669;
}

.health-dot-warn {
    min-width: 10px;
    min-height: 10px;
    border-radius: 999px;
    background-color: #d97706;
}

.health-label-ok {
    font-size: 11.5px;
    font-weight: 700;
    color: #059669;
}

.health-label-warn {
    font-size: 11.5px;
    font-weight: 700;
    color: #b45309;
}

.diag-log-box {
    background-color: rgba(15, 23, 42, 0.06);
    border: 1px solid rgba(15, 23, 42, 0.10);
    border-radius: 12px;
    padding: 8px 10px;
}

.diag-log-text {
    font-family: "JetBrains Mono", monospace;
    font-size: 11.5px;
    color: #0f172a;
}

.mem-pill {
    font-size: 11px;
    font-weight: 700;
    color: #0d9488;
    background-color: rgba(13, 148, 136, 0.14);
    border: 1px solid rgba(13, 148, 136, 0.32);
    border-radius: 999px;
    padding: 2px 9px;
}
"#;

thread_local! {
    static SETTINGS_THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

pub fn load_css() {
    gulf_ui::install_base_css();
    let provider = CssProvider::new();
    provider.load_from_string(SETTINGS_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_settings_override_css(cfg: &AppearanceConfig) -> String {
    let is_dark = cfg.is_dark();
    let is_tinted = cfg.glass_style.eq_ignore_ascii_case("tinted");
    let accent = cfg.accent().tokens();
    let mut css = String::new();

    if is_dark {
        let t = if is_tinted {
            &MIDNIGHT_TINTED
        } else {
            &MIDNIGHT_CLEAR
        };

        css.push_str(&format!(
            r#"
.about-val, .quick-guide-title, .studio-name-tag, .diag-log-text {{
    color: {text_primary};
}}
.about-key, .quick-guide-body, .conn-status-pending {{
    color: {text_secondary};
}}
.mode-card, .deploy-card, .net-row, .health-card, .mixer-row, .proc-row, .about-tile, .quick-guide-card {{
    background-color: {card_bg};
    border-color: {border};
}}
.net-summary-card {{
    background-color: {card_bg};
    border-color: {accent_border};
}}
button.eye-btn, button.guide-toggle, button.provider-card, button.wallpaper-tile, button.app-shield-tile {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.eye-btn:hover, button.guide-toggle:hover, button.provider-card:hover, button.wallpaper-tile:hover, button.app-shield-tile:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.provider-card.selected, button.wallpaper-tile.selected, button.app-shield-tile.selected, button.guide-toggle.open {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
.diag-log-box {{
    background-color: rgba(15, 23, 42, 0.62);
    border-color: {border};
}}
.custom-id-chip {{
    background-color: {card_bg};
    border-color: {border};
}}
.health-label-ok {{
    color: #6ee7b7;
}}
.health-label-warn {{
    color: #fcd34d;
}}
.conn-status-err {{
    color: #fca5a5;
}}
button.danger-btn .badge-reboot {{
    background-color: rgba(255, 255, 255, 0.18);
    color: #ffffff;
    border-color: rgba(255, 255, 255, 0.28);
}}
"#,
            card_bg = t.card_bg,
            hover_bg = t.hover_bg,
            border = t.border,
            text_primary = t.text_primary,
            text_secondary = t.text_secondary,
            accent_hex = accent.hex,
            accent_soft = accent.soft_bg,
            accent_border = accent.border_rgba,
        ));
    } else if is_tinted {
        css.push_str(&format!(
            r#"
.mode-card, .deploy-card, .net-row, .health-card, .mixer-row, .proc-row, .about-tile, .quick-guide-card, button.wallpaper-tile, button.app-shield-tile {{
    background-color: {card_bg};
}}
"#,
            card_bg = TINTED_LIGHT.card_bg,
        ));
    }

    // Dynamic accent overrides for settings-specific widgets
    css.push_str(&format!(
        r#"
button.swatch-btn.selected, button.swatch-btn:hover, button.wallpaper-tile.selected, button.app-shield-tile.selected, button.provider-card.selected {{
    border-color: {accent_hex};
}}
.conn-status-ok, .signal-bars, .shield-tag, .mem-pill, .studio-xp-pill {{
    color: {accent_hex};
}}
.studio-xp-pill, .mem-pill, .shield-tag {{
    background-color: {accent_soft};
    border-color: {accent_border};
}}
"#,
        accent_hex = accent.hex,
        accent_soft = accent.soft_bg,
        accent_border = accent.border_rgba,
    ));

    css
}

/// Applies `gulf-settings`-specific theme/glass/accent overrides without modifying `gulf-ui`.
pub fn apply_settings_overrides(cfg: &AppearanceConfig) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let css = build_settings_override_css(cfg);
    SETTINGS_THEME_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let provider = guard.get_or_insert_with(|| {
            let p = CssProvider::new();
            gtk::style_context_add_provider_for_display(
                &display,
                &p,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
            );
            p
        });
        provider.load_from_string(&css);
    });
}

/// Applies live Clear/Tinted Glass, Light/Midnight/Auto theme, Accent color, and
/// Reduced Motion overrides across both `gulf-ui` and `gulf-settings`.
pub fn apply_appearance(cfg: &AppearanceConfig) {
    gulf_ui::apply_appearance(cfg);
    apply_settings_overrides(cfg);
}
