use gtk4 as gtk;
use gtk4::{gdk, CssProvider};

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

window.settings-window,
window.modal-window {
    background-image: linear-gradient(145deg, #eef6f9 0%, #f4f8fb 52%, #e8f3f0 100%);
    background-color: #f0f6f8;
    color: #0b1930;
}

tooltip {
    background-color: rgba(11, 25, 48, 0.95);
    background-image: none;
    color: #f8fafc;
    border: 1px solid rgba(255, 255, 255, 0.16);
    border-radius: 10px;
    box-shadow: 0 6px 18px rgba(6, 13, 25, 0.22);
}

tooltip label {
    color: #f8fafc;
    font-size: 12px;
    padding: 4px 8px;
}

/* ── Root 2-Pane Layout ─────────────────────────────────────────────── */

.sidebar-pane {
    background-color: rgba(242, 248, 251, 0.84);
    border-right: 1px solid rgba(11, 25, 48, 0.08);
}

.content-pane {
    background-color: rgba(250, 252, 253, 0.62);
}

.app-title {
    font-size: 17px;
    font-weight: 700;
    color: #0b1930;
}

.app-subtitle {
    font-size: 11px;
    font-weight: 600;
    color: #0f766e;
    letter-spacing: 0.4px;
}

/* ── Smart Search Entry ─────────────────────────────────────────────── */

entry.sidebar-search,
entry.field-entry {
    background-color: rgba(255, 255, 255, 0.92);
    background-image: none;
    color: #0b1930;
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
    color: rgba(24, 38, 47, 0.50);
}

entry.icon-entry {
    font-size: 16px;
    min-width: 48px;
    padding: 4px 6px;
}

textview.snippet-textview,
textview.snippet-textview text {
    background-color: rgba(255, 255, 255, 0.92);
    color: #0b1930;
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
    color: rgba(11, 25, 48, 0.48);
    padding: 10px 10px 3px 10px;
}

button.nav-item {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 10px;
    color: #18262f;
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
    color: #0b1930;
}

button.nav-item.active {
    background-color: rgba(16, 185, 129, 0.18);
    background-image: none;
    box-shadow: none;
    border-color: rgba(16, 185, 129, 0.50);
    color: #0b1930;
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
    color: rgba(11, 25, 48, 0.54);
    padding: 10px 8px;
}

/* ── Live Quick Guide (Bottom of Left Sidebar) ──────────────────────── */

.quick-guide-card {
    background-color: rgba(255, 255, 255, 0.86);
    border: 1px solid rgba(16, 185, 129, 0.28);
    border-radius: 14px;
    padding: 10px 12px;
}

.quick-guide-header {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.7px;
    color: #0f766e;
}

.quick-guide-title {
    font-size: 12.5px;
    font-weight: 700;
    color: #0b1930;
}

.quick-guide-body {
    font-size: 11.5px;
    font-weight: 500;
    color: rgba(24, 38, 47, 0.82);
}

/* ── Page Headers & Frosted Cards ───────────────────────────────────── */

.page-title {
    font-size: 21px;
    font-weight: 700;
    color: #0b1930;
}

.page-subtitle {
    font-size: 12.5px;
    font-weight: 500;
    color: rgba(24, 38, 47, 0.68);
}

.section-card {
    background-color: rgba(248, 252, 253, 0.88);
    border: 1px solid rgba(255, 255, 255, 0.96);
    border-radius: 16px;
    padding: 14px 16px;
    box-shadow: 0 4px 14px rgba(11, 25, 48, 0.06);
}

.section-title {
    font-size: 13.5px;
    font-weight: 700;
    color: #0b1930;
}

.section-subtitle {
    font-size: 11.8px;
    color: rgba(24, 38, 47, 0.65);
}

.mode-card,
.snippet-card,
.deploy-card,
.net-row {
    background-color: rgba(255, 255, 255, 0.82);
    border: 1px solid rgba(11, 25, 48, 0.09);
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
    background-color: rgba(255, 255, 255, 0.90);
    border: 1px solid rgba(16, 185, 129, 0.30);
    border-radius: 14px;
    padding: 14px 16px;
}

.about-tile {
    background-color: rgba(255, 255, 255, 0.82);
    border: 1px solid rgba(11, 25, 48, 0.08);
    border-radius: 11px;
    padding: 10px 12px;
}

.about-key {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.5px;
    color: rgba(11, 25, 48, 0.55);
}

.about-val {
    font-size: 13px;
    font-weight: 700;
    color: #0b1930;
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
    color: #0b1930;
}

.setting-subtitle {
    font-size: 11.5px;
    font-weight: 500;
    color: rgba(24, 38, 47, 0.66);
}

.muted-label {
    font-size: 11.8px;
    color: rgba(24, 38, 47, 0.64);
}

.mono-label {
    font-family: monospace;
    font-size: 11.5px;
    color: #0b1930;
}

.field-label {
    font-size: 11.5px;
    font-weight: 700;
    color: rgba(11, 25, 48, 0.76);
}

/* ── Status Badges (Live / Safe / Reboot) ───────────────────────────── */

.status-badge {
    font-size: 10px;
    font-weight: 700;
    border-radius: 999px;
    padding: 2px 7px;
    letter-spacing: 0.3px;
}

.badge-live {
    background-color: rgba(16, 185, 129, 0.16);
    color: #0f766e;
    border: 1px solid rgba(16, 185, 129, 0.40);
}

.badge-safe {
    background-color: rgba(212, 175, 55, 0.16);
    color: #7c5c06;
    border: 1px solid rgba(212, 175, 55, 0.45);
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
    color: #0b1930;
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
    color: #0b1930;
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
    color: #18262f;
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
    color: #0b1930;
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
    color: #0b1930;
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
    color: #0b1930;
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
    color: #0b1930;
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
    color: rgba(24, 38, 47, 0.78);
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
"#;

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
