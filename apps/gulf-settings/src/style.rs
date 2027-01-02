use crate::state::AppearanceConfig;
use gtk4 as gtk;
use gtk4::{gdk, glib, CssProvider};
use std::cell::RefCell;

/// Light Frosted-Glass Deepin/macOS stylesheet for Gulf Settings.
/// Uses Montserrat + IBM Plex Sans Arabic and the Gulf OS palette:
/// deep navy (#060d19 / #0b1930), emerald (#10b981 / #0f766e), gold (#d4af37).
/// Every custom button/pill sets `background-image: none; box-shadow: none;`
/// to guarantee crisp GTK4 contrast across all states.
pub const STYLE_CSS: &str = r#"
* {
    font-family: "Montserrat", "IBM Plex Sans Arabic", "Noto Sans", "Noto Sans Arabic", "Noto Color Emoji", "Noto Sans Symbols 2", sans-serif;
    font-size: 13px;
    font-weight: 500;
}

window.settings-window {
    background-color: transparent;
    background-image: none;
    color: #0f172a;
}

window.modal-window {
    background-color: #f1f6f9;
    background-image: none;
    color: #0f172a;
}

/* Outer frosted-glass container (window itself stays transparent). */
.glass-root {
    background-color: rgba(236, 243, 246, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 12px;
}

/* ── Root 2-Pane Layout ─────────────────────────────────────────────── */

.sidebar-pane {
    background-color: rgba(228, 237, 241, 0.56);
    border-right: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 12px 0 0 12px;
}

.content-pane {
    background-color: transparent;
}

.app-title {
    font-size: 17px;
    font-weight: 700;
    color: #0f172a;
}

/* ── Smart Search Entry ─────────────────────────────────────────────── */

entry.sidebar-search,
entry.field-entry {
    background-color: rgba(255, 255, 255, 0.92);
    background-image: none;
    color: #0f172a;
    border: 1px solid rgba(11, 25, 48, 0.14);
    border-radius: 10px;
    padding: 6px 10px;
    min-height: 32px;
    box-shadow: none;
}

entry.sidebar-search:focus-within,
entry.field-entry:focus-within {
    background-color: #ffffff;
    border-color: #10b981;
}

entry.sidebar-search placeholder,
entry.field-entry placeholder {
    color: #334155;
}

entry.icon-entry {
    font-size: 16px;
    min-width: 48px;
    padding: 4px 6px;
}

textview.snippet-textview,
textview.snippet-textview text {
    background-color: rgba(255, 255, 255, 0.92);
    color: #0f172a;
}

.textview-frame {
    background-color: rgba(255, 255, 255, 0.92);
    border: 1px solid rgba(11, 25, 48, 0.14);
    border-radius: 10px;
    padding: 4px 6px;
}

.textview-frame:focus-within {
    border-color: #10b981;
}

/* ── Sidebar Navigation ─────────────────────────────────────────────── */

.nav-section-header {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.8px;
    color: #334155;
    padding: 10px 10px 3px 10px;
}

button.nav-item {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 10px;
    color: #0f172a;
    padding: 8px 10px;
    min-height: 34px;
    font-size: 12.8px;
    font-weight: 600;
}

button.nav-item:hover {
    background-color: rgba(16, 185, 129, 0.12);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.22);
    color: #0f172a;
}

button.nav-item.active {
    background-color: rgba(16, 185, 129, 0.18);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.50);
    color: #0f172a;
}

.nav-icon {
    font-size: 14px;
    min-width: 22px;
}

.nav-label {
    font-size: 12.8px;
    font-weight: 600;
    color: inherit;
}

.nav-empty-hint {
    font-size: 12px;
    color: #334155;
    padding: 10px 8px;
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
    font-size: 11.5px;
    font-weight: 500;
    color: #334155;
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
    font-weight: 700;
}

button.guide-toggle:hover,
button.guide-toggle.open {
    background-color: rgba(16, 185, 129, 0.18);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.50);
    color: #0f172a;
}

/* ── Page Headers & Frosted Cards ───────────────────────────────────── */

.page-title {
    font-size: 21px;
    font-weight: 700;
    color: #0f172a;
}

.page-subtitle {
    font-size: 12.5px;
    font-weight: 500;
    color: #334155;
}

.section-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 16px;
    padding: 14px 16px;
    box-shadow: none;
}

.section-title {
    font-size: 13.5px;
    font-weight: 700;
    color: #0f172a;
}

.section-subtitle {
    font-size: 11.8px;
    color: #334155;
}

.mode-card,
.snippet-card,
.deploy-card,
.net-row {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 13px;
    padding: 12px 14px;
}

.deploy-card-active {
    background-color: rgba(16, 185, 129, 0.09);
    border: 1px solid rgba(16, 185, 129, 0.45);
    border-radius: 13px;
    padding: 12px 14px;
}

.net-summary-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(16, 185, 129, 0.30);
    border-radius: 14px;
    padding: 14px 16px;
}

.about-tile {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 11px;
    padding: 10px 12px;
}

.about-key {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.5px;
    color: #334155;
}

.about-val {
    font-size: 13px;
    font-weight: 700;
    color: #0f172a;
}

.row-divider {
    background-color: rgba(11, 25, 48, 0.07);
    min-height: 1px;
}

/* ── SettingRow ─────────────────────────────────────────────────────── */

.setting-row {
    background-color: transparent;
    border-radius: 10px;
    padding: 8px 8px;
}

.setting-row:hover {
    background-color: rgba(16, 185, 129, 0.07);
}

.setting-title {
    font-size: 13px;
    font-weight: 600;
    color: #0f172a;
}

.setting-subtitle {
    font-size: 11.5px;
    font-weight: 500;
    color: #334155;
}

.muted-label {
    font-size: 11.8px;
    color: #334155;
}

.mono-label {
    font-family: monospace;
    font-size: 11.5px;
    color: #0f172a;
}

.field-label {
    font-size: 11.5px;
    font-weight: 700;
    color: #334155;
}

/* ── Warning Badge (Reboot only) ─────────────────────────────────────── */

.status-badge {
    font-size: 10px;
    font-weight: 700;
    border-radius: 999px;
    padding: 1px 7px;
    letter-spacing: 0.3px;
}

.active-tag {
    font-size: 11px;
    font-weight: 700;
    color: #0f766e;
}

.badge-reboot {
    background-color: rgba(220, 38, 38, 0.12);
    color: #991b1b;
    border: 1px solid rgba(220, 38, 38, 0.36);
}

.ram-lock-badge {
    font-size: 10.5px;
    font-weight: 700;
    border-radius: 999px;
    padding: 2px 8px;
    background-color: rgba(212, 175, 55, 0.18);
    color: #7c5c06;
    border: 1px solid rgba(212, 175, 55, 0.45);
}

/* ── Custom Buttons & Pills (No GTK gradient / crisp contrast) ──────── */

button.action-btn {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(11, 25, 48, 0.16);
    border-radius: 10px;
    padding: 6px 14px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 600;
}

button.action-btn:hover {
    background-color: #f0faf6;
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
    color: #0f172a;
}

button.action-btn:disabled {
    background-color: rgba(226, 232, 240, 0.72);
    background-image: none;
    box-shadow: none;
    color: rgba(11, 25, 48, 0.40);
    border-color: rgba(11, 25, 48, 0.10);
}

button.primary-btn {
    background-color: #0f766e;
    background-image: none;
    box-shadow: none;
    color: #ffffff;
    border: 1px solid #0f766e;
    border-radius: 10px;
    padding: 6px 16px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 700;
}

button.primary-btn:hover {
    background-color: #10b981;
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
    color: #06211c;
}

button.primary-btn:disabled {
    background-color: rgba(15, 118, 110, 0.38);
    background-image: none;
    box-shadow: none;
    border-color: transparent;
    color: rgba(255, 255, 255, 0.80);
}

button.danger-btn {
    background-color: #fef2f2;
    background-image: none;
    box-shadow: none;
    color: #b91c1c;
    border: 1px solid rgba(220, 38, 38, 0.36);
    border-radius: 10px;
    padding: 6px 14px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 600;
}

button.danger-btn:hover {
    background-color: #dc2626;
    background-image: none;
    box-shadow: none;
    border-color: #dc2626;
    color: #ffffff;
}

button.danger-btn:disabled {
    background-color: rgba(254, 242, 242, 0.60);
    background-image: none;
    box-shadow: none;
    color: rgba(185, 28, 28, 0.42);
}

button.pill-btn {
    background-color: rgba(255, 255, 255, 0.88);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(11, 25, 48, 0.14);
    border-radius: 999px;
    padding: 5px 12px;
    min-height: 28px;
    font-size: 12px;
    font-weight: 600;
}

button.pill-btn:hover {
    background-color: rgba(16, 185, 129, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.50);
    color: #0f172a;
}

button.pill-btn.selected {
    background-color: #0f766e;
    background-image: none;
    box-shadow: none;
    border-color: #0f766e;
    color: #ffffff;
}

button.pill-btn:disabled {
    background-color: rgba(226, 232, 240, 0.72);
    background-image: none;
    box-shadow: none;
    border-color: rgba(11, 25, 48, 0.10);
    color: rgba(11, 25, 48, 0.42);
}

button.eye-btn {
    background-color: rgba(255, 255, 255, 0.90);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(11, 25, 48, 0.14);
    border-radius: 10px;
    padding: 4px 10px;
    min-height: 32px;
    min-width: 40px;
    font-size: 12.5px;
    font-weight: 600;
}

button.eye-btn:hover {
    background-color: rgba(16, 185, 129, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
}

button.swatch-btn {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    border: 2px solid rgba(11, 25, 48, 0.14);
    border-radius: 999px;
    padding: 3px;
    min-width: 26px;
    min-height: 26px;
}

button.swatch-btn:hover {
    background-color: #f0faf6;
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
}

button.swatch-btn.selected {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    border-color: #0f766e;
    border-width: 2.5px;
}

button.provider-card {
    background-color: rgba(255, 255, 255, 0.88);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1.5px solid rgba(11, 25, 48, 0.12);
    border-radius: 14px;
    padding: 12px 14px;
}

button.provider-card:hover {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.55);
}

button.provider-card.selected {
    background-color: rgba(16, 185, 129, 0.13);
    background-image: none;
    box-shadow: none;
    border-color: #0f766e;
}

button.provider-card:disabled {
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    border-color: rgba(11, 25, 48, 0.10);
    color: rgba(11, 25, 48, 0.45);
}

/* ── Switch, Scale, SpinButton ──────────────────────────────────────── */

switch {
    background-color: rgba(11, 25, 48, 0.18);
    border-radius: 999px;
}

switch:checked {
    background-color: #10b981;
}

switch slider {
    background-color: #ffffff;
    border-radius: 999px;
}

scale trough {
    background-color: rgba(11, 25, 48, 0.14);
    border-radius: 999px;
    min-height: 6px;
}

scale highlight {
    background-color: #10b981;
    border-radius: 999px;
}

scale slider {
    background-color: #ffffff;
    border: 2px solid #0f766e;
    border-radius: 999px;
    min-width: 16px;
    min-height: 16px;
}

/* ── Companion Studio Preview Stage ─────────────────────────────────── */

.studio-preview-stage {
    background-image: radial-gradient(circle at 50% 42%, rgba(16, 185, 129, 0.18), rgba(212, 175, 55, 0.08) 55%, rgba(255, 255, 255, 0.80) 100%);
    border: 1px solid rgba(16, 185, 129, 0.28);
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
    color: #0f766e;
    background-color: rgba(16, 185, 129, 0.14);
    border: 1px solid rgba(16, 185, 129, 0.35);
    border-radius: 999px;
    padding: 2px 9px;
}

/* ── Popups / Modals / Inline Status Toast ──────────────────────────── */

.modal-card {
    background-color: rgba(255, 255, 255, 0.96);
    border: 1px solid rgba(11, 25, 48, 0.10);
    border-radius: 16px;
    padding: 18px 20px;
}

.qr-popup-card {
    background-color: #ffffff;
    border: 1px solid rgba(11, 25, 48, 0.12);
    border-radius: 16px;
    padding: 14px;
}

.toast-bar {
    font-size: 12px;
    font-weight: 600;
    color: #0f766e;
    background-color: rgba(16, 185, 129, 0.13);
    border: 1px solid rgba(16, 185, 129, 0.35);
    border-radius: 10px;
    padding: 5px 12px;
}

.toast-bar.toast-error {
    color: #991b1b;
    background-color: rgba(220, 38, 38, 0.11);
    border-color: rgba(220, 38, 38, 0.35);
}

.signal-bars {
    font-size: 12px;
    font-weight: 700;
    color: #0f766e;
}

.snippet-preview {
    font-size: 12px;
    color: #334155;
}

scrollbar slider {
    background-color: rgba(11, 25, 48, 0.20);
    border-radius: 999px;
    min-width: 6px;
    min-height: 6px;
}

scrollbar slider:hover {
    background-color: rgba(15, 118, 110, 0.45);
}

/* ── Window Close Button (Top-right frosted circle) ─────────────────── */

button.window-close-btn {
    background-color: rgba(255, 255, 255, 0.52);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(11, 25, 48, 0.14);
    border-radius: 999px;
    color: #0f172a;
    min-width: 30px;
    min-height: 30px;
    padding: 0;
    font-size: 16px;
    font-weight: 700;
}

button.window-close-btn:hover {
    background-color: rgba(220, 38, 38, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(220, 38, 38, 0.40);
    color: #991b1b;
}

/* ── Resource Usage Progress Bars (Memory / Storage) ────────────────── */

progressbar.usage-bar trough {
    min-height: 6px;
    border-radius: 999px;
    background-color: rgba(11, 25, 48, 0.12);
    border: none;
}

progressbar.usage-bar progress {
    min-height: 6px;
    border-radius: 999px;
    background-color: #10b981;
    border: none;
}

progressbar.usage-bar.usage-warn progress {
    background-color: #d97706;
}

progressbar.usage-bar.usage-crit progress {
    background-color: #dc2626;
}

/* ── AI Connection Test Status ──────────────────────────────────────── */

.conn-status-ok {
    color: #0f766e;
    font-size: 12px;
    font-weight: 700;
}

.conn-status-err {
    color: #b91c1c;
    font-size: 12px;
    font-weight: 600;
}

.conn-status-pending {
    color: #334155;
    font-size: 12px;
    font-weight: 600;
}

/* ── Wallpaper Picker & Accent Dots ─────────────────────────────────── */

button.wallpaper-tile {
    background-color: rgba(255, 255, 255, 0.56);
    background-image: none;
    box-shadow: none;
    border: 2px solid rgba(255, 255, 255, 0.55);
    border-radius: 12px;
    padding: 6px;
    color: #0f172a;
}

button.wallpaper-tile:hover {
    background-color: rgba(255, 255, 255, 0.78);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.55);
}

button.wallpaper-tile.selected {
    background-color: rgba(16, 185, 129, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: #0f766e;
}

.wallpaper-thumb {
    border-radius: 8px;
}

.accent-dot {
    min-width: 12px;
    min-height: 12px;
    border-radius: 999px;
    border: 1px solid rgba(11, 25, 48, 0.22);
}

.accent-teal {
    background-color: #10b981;
}

.accent-blue {
    background-color: #0284c7;
}

.accent-gold {
    background-color: #d4af37;
}

.accent-graphite {
    background-color: #64748b;
}

/* ── Audio Mixer & Process Monitor Rows ─────────────────────────────── */

.mixer-row,
.proc-row {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 13px;
    padding: 10px 12px;
}

.mem-pill {
    font-size: 11px;
    font-weight: 700;
    color: #0f766e;
    background-color: rgba(16, 185, 129, 0.13);
    border: 1px solid rgba(16, 185, 129, 0.32);
    border-radius: 999px;
    padding: 2px 9px;
}

.value-pill {
    font-size: 11.5px;
    font-weight: 700;
    color: #0f172a;
    min-width: 44px;
}
"#;

thread_local! {
    static THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

pub fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(STYLE_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn resolve_is_dark(theme_mode: &str) -> bool {
    match theme_mode {
        "dark" => true,
        "auto" => {
            let hour = glib::DateTime::now_local()
                .map(|dt| dt.hour())
                .unwrap_or(12);
            hour >= 19 || hour < 6
        }
        _ => false,
    }
}

fn build_appearance_override_css(cfg: &AppearanceConfig) -> String {
    let is_dark = resolve_is_dark(cfg.theme_mode.as_str());
    let is_tinted = cfg.glass_style.eq_ignore_ascii_case("tinted");
    let is_reduced = cfg.effects_level.eq_ignore_ascii_case("reduced");

    let mut css = String::new();

    if is_dark {
        let root_bg = if is_reduced {
            if is_tinted {
                "rgba(11, 25, 48, 0.94)"
            } else {
                "rgba(6, 13, 25, 0.92)"
            }
        } else if is_tinted {
            "rgba(11, 25, 48, 0.78)"
        } else {
            "rgba(6, 13, 25, 0.68)"
        };
        let sidebar_bg = if is_reduced {
            if is_tinted {
                "rgba(15, 31, 56, 0.96)"
            } else {
                "rgba(10, 20, 36, 0.94)"
            }
        } else if is_tinted {
            "rgba(15, 31, 56, 0.74)"
        } else {
            "rgba(10, 20, 36, 0.62)"
        };
        let card_bg = if is_tinted {
            "rgba(19, 39, 68, 0.66)"
        } else {
            "rgba(255, 255, 255, 0.08)"
        };
        let card_border = if is_tinted {
            "rgba(148, 163, 184, 0.24)"
        } else {
            "rgba(255, 255, 255, 0.14)"
        };

        css.push_str(&format!(
            r#"
window.settings-window {{
    color: #f1f5f9;
}}
.glass-root {{
    background-color: {root_bg};
    border-color: {card_border};
}}
.sidebar-pane {{
    background-color: {sidebar_bg};
    border-right-color: {card_border};
}}
.app-title, .page-title, .section-title, .setting-title, .about-val, .quick-guide-title, .studio-name-tag, .nav-label, .value-pill {{
    color: #f8fafc;
}}
.page-subtitle, .section-subtitle, .setting-subtitle, .muted-label, .about-key, .nav-section-header, .nav-empty-hint, .quick-guide-body, .field-label, .snippet-preview, .conn-status-pending {{
    color: #cbd5e1;
}}
.mono-label {{
    color: #e2e8f0;
}}
.section-card, .mode-card, .snippet-card, .deploy-card, .net-row, .mixer-row, .proc-row, .about-tile, .quick-guide-card {{
    background-color: {card_bg};
    border-color: {card_border};
}}
.net-summary-card {{
    background-color: {card_bg};
    border-color: rgba(16, 185, 129, 0.42);
}}
.row-divider {{
    background-color: rgba(255, 255, 255, 0.10);
}}
button.nav-item {{
    color: #e2e8f0;
}}
button.nav-item:hover {{
    background-color: rgba(16, 185, 129, 0.18);
    border-color: rgba(16, 185, 129, 0.35);
    color: #ffffff;
}}
button.nav-item.active {{
    background-color: rgba(16, 185, 129, 0.28);
    border-color: rgba(16, 185, 129, 0.60);
    color: #ffffff;
}}
button.action-btn, button.pill-btn, button.eye-btn, button.guide-toggle, button.provider-card, button.wallpaper-tile {{
    background-color: rgba(30, 48, 76, 0.85);
    background-image: none;
    box-shadow: none;
    border-color: rgba(148, 163, 184, 0.32);
    color: #f1f5f9;
}}
button.action-btn:hover, button.pill-btn:hover, button.eye-btn:hover, button.guide-toggle:hover, button.provider-card:hover, button.wallpaper-tile:hover {{
    background-color: rgba(16, 185, 129, 0.22);
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
    color: #ffffff;
}}
button.pill-btn.selected {{
    background-color: #10b981;
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
    color: #06211c;
}}
button.provider-card.selected, button.wallpaper-tile.selected, button.guide-toggle.open {{
    background-color: rgba(16, 185, 129, 0.22);
    background-image: none;
    box-shadow: none;
    border-color: #10b981;
    color: #ffffff;
}}
button.window-close-btn {{
    background-color: rgba(30, 48, 76, 0.72);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.22);
    color: #f8fafc;
}}
button.window-close-btn:hover {{
    background-color: rgba(220, 38, 38, 0.32);
    background-image: none;
    box-shadow: none;
    border-color: rgba(248, 113, 113, 0.55);
    color: #fee2e2;
}}
entry.sidebar-search, entry.field-entry, .textview-frame, textview.snippet-textview, textview.snippet-textview text {{
    background-color: rgba(15, 29, 51, 0.90);
    color: #f8fafc;
    border-color: rgba(148, 163, 184, 0.32);
}}
entry.sidebar-search placeholder, entry.field-entry placeholder {{
    color: #94a3b8;
}}
progressbar.usage-bar trough, scale trough {{
    background-color: rgba(255, 255, 255, 0.16);
}}
switch {{
    background-color: rgba(255, 255, 255, 0.22);
}}
.conn-status-ok, .active-tag, .mem-pill, .studio-xp-pill, .signal-bars {{
    color: #6ee7b7;
}}
.conn-status-err {{
    color: #fca5a5;
}}
.toast-bar {{
    color: #a7f3d0;
    background-color: rgba(16, 185, 129, 0.20);
    border-color: rgba(16, 185, 129, 0.45);
}}
.toast-bar.toast-error {{
    color: #fecaca;
    background-color: rgba(220, 38, 38, 0.24);
    border-color: rgba(248, 113, 113, 0.50);
}}
button.danger-btn {{
    background-color: rgba(127, 29, 29, 0.48);
    background-image: none;
    box-shadow: none;
    color: #fecaca;
    border-color: rgba(248, 113, 113, 0.45);
}}
button.danger-btn:hover {{
    background-color: #dc2626;
    background-image: none;
    box-shadow: none;
    color: #ffffff;
}}
window.modal-window {{
    background-color: #0b1930;
    color: #f8fafc;
}}
.modal-card {{
    background-color: rgba(19, 39, 68, 0.96);
    border-color: rgba(148, 163, 184, 0.28);
}}
scrollbar slider {{
    background-color: rgba(226, 232, 240, 0.26);
}}
"#
        ));
    } else if is_tinted {
        let root_bg = if is_reduced {
            "rgba(214, 232, 236, 0.93)"
        } else {
            "rgba(214, 232, 236, 0.78)"
        };
        let sidebar_bg = if is_reduced {
            "rgba(202, 224, 230, 0.95)"
        } else {
            "rgba(202, 224, 230, 0.74)"
        };
        css.push_str(&format!(
            r#"
.glass-root {{
    background-color: {root_bg};
    border-color: rgba(16, 185, 129, 0.28);
}}
.sidebar-pane {{
    background-color: {sidebar_bg};
    border-right-color: rgba(16, 185, 129, 0.24);
}}
.section-card, .mode-card, .snippet-card, .deploy-card, .net-row, .mixer-row, .proc-row, .about-tile, .quick-guide-card {{
    background-color: rgba(242, 249, 250, 0.70);
    border-color: rgba(255, 255, 255, 0.65);
}}
"#
        ));
    } else if is_reduced {
        css.push_str(
            r#"
.glass-root {
    background-color: rgba(236, 243, 246, 0.92);
}
.sidebar-pane {
    background-color: rgba(228, 237, 241, 0.94);
}
.section-card, .mode-card, .snippet-card, .deploy-card, .net-row, .mixer-row, .proc-row, .about-tile, .quick-guide-card {
    background-color: rgba(255, 255, 255, 0.80);
}
"#,
        );
    }

    if is_reduced {
        css.push_str(
            r#"
* {
    transition-duration: 0ms;
}
"#,
        );
    }

    css
}

/// Applies live Clear/Tinted Glass, Smooth/Reduced effects, and Morning Light /
/// Midnight Glass / Auto overrides without restarting `gulf-settings`.
pub fn apply_appearance(cfg: &AppearanceConfig) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let css = build_appearance_override_css(cfg);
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
