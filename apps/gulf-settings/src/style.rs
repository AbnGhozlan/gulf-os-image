use crate::state::{self, AppearanceConfig};
use gtk4 as gtk;
use gtk4::{gdk, glib, CssProvider};
use std::cell::RefCell;

/// Unified Gulf OS Frosted-Glass stylesheet for Gulf Settings.
/// Default palette: Clear Glass (Morning Light).
/// - Outer/bar surfaces: rgba(236, 243, 246, 0.62)
/// - Cards/widgets:      rgba(255, 255, 255, 0.50)
/// - Borders:            1px solid rgba(255, 255, 255, 0.55)
/// - Hover:              rgba(255, 255, 255, 0.68)
/// - Text:               #0f172a (primary), #475569 (secondary)
/// NEVER sets `opacity` on containers, text, or icons.
pub const STYLE_CSS: &str = r#"
* {
    font-family: "Montserrat", "IBM Plex Sans Arabic", "Inter", "Cantarell", "Noto Sans", "Noto Sans Arabic", "Noto Color Emoji", "Noto Sans Symbols 2", sans-serif;
    font-size: 13px;
    font-weight: 500;
}

window.settings-window {
    background-color: transparent;
    background-image: none;
    color: #0f172a;
}

window.modal-window {
    background-color: #ecf3f6;
    background-image: none;
    color: #0f172a;
}

.glass-root {
    background-color: rgba(236, 243, 246, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 14px;
}

/* ── Root 2-Pane Layout ─────────────────────────────────────────────── */

.sidebar-pane {
    background-color: rgba(236, 243, 246, 0.62);
    border-right: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 14px 0 0 14px;
}

.content-pane {
    background-color: transparent;
}

.app-title {
    font-size: 17px;
    font-weight: 700;
    color: #0f172a;
}

/* ── Smart Search Entry & Form Fields ───────────────────────────────── */

entry.sidebar-search,
entry.field-entry {
    background-color: rgba(255, 255, 255, 0.86);
    background-image: none;
    color: #0f172a;
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 10px;
    padding: 6px 10px;
    min-height: 32px;
    box-shadow: none;
}

entry.sidebar-search:focus-within,
entry.field-entry:focus-within {
    background-color: #ffffff;
    border-color: #0d9488;
}

entry.sidebar-search placeholder,
entry.field-entry placeholder {
    color: #475569;
}

entry.icon-entry {
    font-size: 16px;
    min-width: 48px;
    padding: 4px 6px;
}

/* ── Sidebar Navigation & Larger Pastel-Squircle Icons ──────────────── */

.nav-section-header {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.8px;
    color: #475569;
    padding: 8px 10px 2px 10px;
}

button.nav-item {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 11px;
    color: #0f172a;
    padding: 5px 10px;
    min-height: 40px;
    font-size: 13px;
    font-weight: 500;
}

button.nav-item:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.55);
    color: #0f172a;
}

button.nav-item.active {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.36);
    color: #0f172a;
}

.nav-icon-badge {
    min-width: 30px;
    min-height: 30px;
    border-radius: 9px;
}

.nav-badge-teal {
    background-color: rgba(13, 148, 136, 0.14);
    color: #0d9488;
}

.nav-badge-amber {
    background-color: rgba(217, 119, 6, 0.14);
    color: #d97706;
}

.nav-badge-indigo {
    background-color: rgba(79, 70, 229, 0.14);
    color: #4f46e5;
}

.nav-badge-purple {
    background-color: rgba(124, 58, 237, 0.14);
    color: #7c3aed;
}

.nav-badge-emerald {
    background-color: rgba(5, 150, 105, 0.14);
    color: #059669;
}

.nav-badge-blue {
    background-color: rgba(37, 99, 235, 0.14);
    color: #2563eb;
}

.nav-badge-sky {
    background-color: rgba(2, 132, 199, 0.14);
    color: #0284c7;
}

.nav-badge-gold {
    background-color: rgba(217, 119, 6, 0.14);
    color: #d97706;
}

.nav-badge-slate {
    background-color: rgba(71, 85, 105, 0.14);
    color: #475569;
}

.nav-badge-neutral {
    background-color: rgba(100, 116, 139, 0.14);
    color: #334155;
}

.nav-label {
    font-size: 13px;
    font-weight: 600;
    color: #0f172a;
}

.nav-empty-hint {
    font-size: 12px;
    color: #475569;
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

/* ── Page Headers & Frosted Cards ───────────────────────────────────── */

.page-title {
    font-size: 22px;
    font-weight: 700;
    color: #0f172a;
}

.page-subtitle {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

.section-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 16px;
    padding: 14px 16px;
    box-shadow: none;
}

.section-title {
    font-size: 15px;
    font-weight: 600;
    color: #0f172a;
}

.section-subtitle {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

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

.row-divider {
    background-color: rgba(15, 23, 42, 0.08);
    min-height: 1px;
}

/* ── SettingRow ─────────────────────────────────────────────────────── */

.setting-row {
    background-color: transparent;
    border-radius: 10px;
    padding: 8px 8px;
}

.setting-row:hover {
    background-color: rgba(255, 255, 255, 0.68);
}

.setting-title {
    font-size: 13.5px;
    font-weight: 500;
    color: #0f172a;
}

.setting-subtitle {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

.muted-label {
    font-size: 12px;
    color: #475569;
}

.mono-label {
    font-family: "JetBrains Mono", monospace;
    font-size: 11.5px;
    color: #0f172a;
}

.field-label {
    font-size: 12px;
    font-weight: 600;
    color: #475569;
}

/* ── Collapsible Advanced Expander ──────────────────────────────────── */

expander.advanced-expander {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 16px;
    padding: 4px 8px;
}

expander.advanced-expander > title {
    padding: 10px 8px;
    border-radius: 10px;
    font-size: 14px;
    font-weight: 600;
    color: #0f172a;
}

expander.advanced-expander > title:hover {
    background-color: rgba(255, 255, 255, 0.68);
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
    font-size: 11.5px;
    font-weight: 700;
    color: #0d9488;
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

/* ── SpinButton (ensure +/- remain visible on frosted glass) ────────── */

spinbutton {
    background-color: rgba(255, 255, 255, 0.80);
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 10px;
    color: #0f172a;
}

spinbutton > text {
    background-color: transparent;
    color: #0f172a;
}

spinbutton > button {
    background-color: rgba(15, 23, 42, 0.06);
    background-image: none;
    color: #0f172a;
    border: none;
    border-left: 1px solid rgba(15, 23, 42, 0.10);
    min-width: 26px;
}

spinbutton > button:hover {
    background-color: rgba(15, 23, 42, 0.12);
}

spinbutton > button:disabled {
    background-color: rgba(15, 23, 42, 0.04);
    color: #64748b;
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

/* ── Buttons & Pills (Crisp GTK4 Contrast) ──────────────────────────── */

button.action-btn {
    background-color: rgba(255, 255, 255, 0.78);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 10px;
    padding: 6px 13px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 600;
}

button.action-btn:hover {
    background-color: rgba(255, 255, 255, 0.94);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
    color: #0f172a;
}

button.action-btn:disabled {
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    color: #64748b;
    border-color: rgba(15, 23, 42, 0.08);
}

button.primary-btn {
    background-color: #0d9488;
    background-image: none;
    box-shadow: none;
    color: #ffffff;
    border: 1px solid #0d9488;
    border-radius: 10px;
    padding: 6px 15px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 700;
}

button.primary-btn:hover {
    background-color: #0f766e;
    background-image: none;
    box-shadow: none;
    border-color: #0f766e;
    color: #ffffff;
}

button.primary-btn:disabled {
    background-color: rgba(13, 148, 136, 0.42);
    background-image: none;
    box-shadow: none;
    border-color: transparent;
    color: rgba(255, 255, 255, 0.85);
}

button.danger-btn {
    background-color: rgba(254, 242, 242, 0.90);
    background-image: none;
    box-shadow: none;
    color: #b91c1c;
    border: 1px solid rgba(220, 38, 38, 0.34);
    border-radius: 10px;
    padding: 6px 13px;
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
    background-color: rgba(254, 242, 242, 0.55);
    background-image: none;
    box-shadow: none;
    color: #f87171;
}

button.pill-btn {
    background-color: rgba(255, 255, 255, 0.72);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 999px;
    padding: 4px 11px;
    min-height: 28px;
    font-size: 12px;
    font-weight: 600;
}

button.pill-btn:hover {
    background-color: rgba(255, 255, 255, 0.90);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.48);
    color: #0f172a;
}

button.pill-btn.selected {
    background-color: #0d9488;
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
    color: #ffffff;
}

button.pill-btn:disabled {
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    border-color: rgba(15, 23, 42, 0.08);
    color: #64748b;
}

/* Login Clock Font Live Previews */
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

/* ── DropDown ───────────────────────────────────────────────────────── */

dropdown > button {
    background-color: rgba(255, 255, 255, 0.82);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 10px;
    padding: 4px 10px;
    min-height: 32px;
}

dropdown > button:hover {
    background-color: rgba(255, 255, 255, 0.96);
    border-color: #0d9488;
}

/* ── Switch, Scale, ProgressBar ─────────────────────────────────────── */

switch {
    background-color: rgba(15, 23, 42, 0.18);
    border-radius: 999px;
}

switch:checked {
    background-color: #0d9488;
}

switch slider {
    background-color: #ffffff;
    border-radius: 999px;
}

scale trough {
    background-color: rgba(15, 23, 42, 0.14);
    border-radius: 999px;
    min-height: 6px;
}

scale highlight {
    background-color: #0d9488;
    border-radius: 999px;
}

scale slider {
    background-color: #ffffff;
    border: 2px solid #0d9488;
    border-radius: 999px;
    min-width: 16px;
    min-height: 16px;
}

progressbar.usage-bar trough {
    min-height: 6px;
    border-radius: 999px;
    background-color: rgba(15, 23, 42, 0.12);
    border: none;
}

progressbar.usage-bar progress {
    min-height: 6px;
    border-radius: 999px;
    background-color: #0d9488;
    border: none;
}

progressbar.usage-bar.usage-warn progress {
    background-color: #d97706;
}

progressbar.usage-bar.usage-crit progress {
    background-color: #dc2626;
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

/* ── Floating Bottom-Center Toast Pill (Zero Layout Jitter) ─────────── */

.floating-toast {
    background-color: rgba(15, 23, 42, 0.88);
    color: #f8fafc;
    border: 1px solid rgba(255, 255, 255, 0.18);
    border-radius: 999px;
    padding: 7px 16px;
    font-size: 12.5px;
    font-weight: 600;
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.24);
}

.floating-toast.toast-error {
    background-color: rgba(153, 27, 27, 0.94);
    color: #fee2e2;
    border-color: rgba(254, 202, 202, 0.35);
}

/* ── Popups / Modals ────────────────────────────────────────────────── */

.modal-card {
    background-color: rgba(255, 255, 255, 0.96);
    border: 1px solid rgba(15, 23, 42, 0.10);
    border-radius: 16px;
    padding: 18px 20px;
}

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

scrollbar,
scrollbar.overlay-indicator,
scrollbar contents,
scrollbar trough {
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    padding: 0;
    margin: 0;
}

scrollbar slider {
    background-color: rgba(148, 163, 184, 0.35);
    background-image: none;
    border: none;
    border-radius: 99px;
    min-width: 4px;
    min-height: 24px;
    margin: 2px;
}

scrollbar slider:hover {
    background-color: rgba(148, 163, 184, 0.58);
}

/* ── Window Close Button ────────────────────────────────────────────── */

button.window-close-btn {
    background-color: rgba(255, 255, 255, 0.56);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.55);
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

/* ── Wallpaper Gallery & Accent Dots ────────────────────────────────── */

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

.accent-dot {
    min-width: 12px;
    min-height: 12px;
    border-radius: 999px;
    border: 1px solid rgba(15, 23, 42, 0.18);
}

.accent-teal {
    background-color: #0d9488;
}

.accent-blue {
    background-color: #2563eb;
}

.accent-gold {
    background-color: #d97706;
}

.accent-graphite {
    background-color: #475569;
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

.value-pill {
    font-size: 12px;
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

pub fn resolve_is_dark(theme_mode: &str) -> bool {
    match state::normalize_theme_mode(theme_mode) {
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

fn accent_palette(accent: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    // (solid, hover, soft_bg_rgba, border_rgba)
    match state::normalize_accent(accent) {
        "blue" => (
            "#2563eb",
            "#1d4ed8",
            "rgba(37, 99, 235, 0.14)",
            "rgba(37, 99, 235, 0.44)",
        ),
        "gold" => (
            "#d97706",
            "#b45309",
            "rgba(217, 119, 6, 0.14)",
            "rgba(217, 119, 6, 0.44)",
        ),
        "graphite" => (
            "#475569",
            "#334155",
            "rgba(71, 85, 105, 0.16)",
            "rgba(71, 85, 105, 0.44)",
        ),
        _ => (
            "#0d9488",
            "#0f766e",
            "rgba(13, 148, 136, 0.14)",
            "rgba(13, 148, 136, 0.44)",
        ),
    }
}

fn build_appearance_override_css(cfg: &AppearanceConfig) -> String {
    let is_dark = resolve_is_dark(cfg.theme_mode.as_str());
    let is_tinted = cfg.glass_style.eq_ignore_ascii_case("tinted");
    let (accent, accent_hover, accent_soft, accent_border) = accent_palette(&cfg.accent_color);

    let mut css = String::new();

    if is_dark {
        let outer_bg = if is_tinted {
            "rgba(18, 26, 36, 0.84)"
        } else {
            "rgba(18, 26, 36, 0.68)"
        };
        let card_bg = if is_tinted {
            "rgba(30, 41, 59, 0.72)"
        } else {
            "rgba(30, 41, 59, 0.56)"
        };
        let hover_bg = "rgba(51, 65, 85, 0.68)";
        let border = "rgba(255, 255, 255, 0.14)";

        css.push_str(&format!(
            r#"
window.settings-window {{
    color: #f8fafc;
}}
.glass-root {{
    background-color: {outer_bg};
    border-color: {border};
}}
.sidebar-pane {{
    background-color: {outer_bg};
    border-right-color: {border};
}}
.app-title, .page-title, .section-title, .setting-title, .about-val, .quick-guide-title, .studio-name-tag, .nav-label, .value-pill, .diag-log-text, .mono-label {{
    color: #f8fafc;
}}
.page-subtitle, .section-subtitle, .setting-subtitle, .muted-label, .about-key, .nav-section-header, .nav-empty-hint, .quick-guide-body, .field-label, .conn-status-pending {{
    color: #cbd5e1;
}}
.section-card, .mode-card, .deploy-card, .net-row, .health-card, .mixer-row, .proc-row, .about-tile, .quick-guide-card, expander.advanced-expander {{
    background-color: {card_bg};
    border-color: {border};
}}
.net-summary-card {{
    background-color: {card_bg};
    border-color: {accent_border};
}}
.setting-row:hover, expander.advanced-expander > title:hover {{
    background-color: {hover_bg};
}}
expander.advanced-expander > title {{
    color: #f8fafc;
}}
.row-divider {{
    background-color: rgba(255, 255, 255, 0.12);
}}
button.nav-item {{
    color: #f8fafc;
}}
button.nav-item:hover {{
    background-color: {hover_bg};
    border-color: {border};
    color: #f8fafc;
}}
button.nav-item.active {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: #f8fafc;
}}
.nav-badge-teal {{ background-color: rgba(13, 148, 136, 0.24); color: #5eead4; }}
.nav-badge-amber {{ background-color: rgba(217, 119, 6, 0.24); color: #fcd34d; }}
.nav-badge-indigo {{ background-color: rgba(79, 70, 229, 0.26); color: #a5b4fc; }}
.nav-badge-purple {{ background-color: rgba(124, 58, 237, 0.26); color: #c4b5fd; }}
.nav-badge-emerald {{ background-color: rgba(5, 150, 105, 0.24); color: #6ee7b7; }}
.nav-badge-blue {{ background-color: rgba(37, 99, 235, 0.26); color: #93c5fd; }}
.nav-badge-sky {{ background-color: rgba(2, 132, 199, 0.26); color: #7dd3fc; }}
.nav-badge-gold {{ background-color: rgba(217, 119, 6, 0.24); color: #fcd34d; }}
.nav-badge-slate {{ background-color: rgba(100, 116, 139, 0.28); color: #cbd5e1; }}
.nav-badge-neutral {{ background-color: rgba(148, 163, 184, 0.24); color: #e2e8f0; }}
button.action-btn, button.pill-btn, button.eye-btn, button.guide-toggle, button.provider-card, button.wallpaper-tile, button.app-shield-tile, dropdown > button {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: #f8fafc;
}}
button.action-btn:hover, button.pill-btn:hover, button.eye-btn:hover, button.guide-toggle:hover, button.provider-card:hover, button.wallpaper-tile:hover, button.app-shield-tile:hover, dropdown > button:hover {{
    background-color: {hover_bg};
    border-color: {accent};
    color: #f8fafc;
}}
button.provider-card.selected, button.wallpaper-tile.selected, button.app-shield-tile.selected, button.guide-toggle.open {{
    background-color: {accent_soft};
    border-color: {accent};
    color: #f8fafc;
}}
button.window-close-btn {{
    background-color: {card_bg};
    border-color: {border};
    color: #f8fafc;
}}
button.window-close-btn:hover {{
    background-color: rgba(220, 38, 38, 0.34);
    border-color: rgba(248, 113, 113, 0.55);
    color: #fee2e2;
}}
entry.sidebar-search, entry.field-entry {{
    background-color: rgba(15, 23, 42, 0.78);
    color: #f8fafc;
    border-color: {border};
}}
entry.sidebar-search placeholder, entry.field-entry placeholder {{
    color: #94a3b8;
}}
.diag-log-box {{
    background-color: rgba(15, 23, 42, 0.62);
    border-color: {border};
}}
.custom-id-chip {{
    background-color: {card_bg};
    border-color: {border};
}}
progressbar.usage-bar trough, scale trough {{
    background-color: rgba(255, 255, 255, 0.16);
}}
switch {{
    background-color: rgba(255, 255, 255, 0.22);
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
button.danger-btn {{
    background-color: rgba(127, 29, 29, 0.52);
    color: #fecaca;
    border-color: rgba(248, 113, 113, 0.45);
}}
button.danger-btn .badge-reboot {{
    background-color: rgba(255, 255, 255, 0.18);
    color: #ffffff;
    border-color: rgba(255, 255, 255, 0.28);
}}
button.danger-btn:hover {{
    background-color: #dc2626;
    color: #ffffff;
}}
spinbutton {{
    background-color: rgba(15, 23, 42, 0.72);
    border-color: {border};
    color: #f8fafc;
}}
spinbutton > text {{
    color: #f8fafc;
}}
spinbutton > button {{
    background-color: rgba(255, 255, 255, 0.08);
    color: #f8fafc;
    border-left-color: {border};
}}
spinbutton > button:hover {{
    background-color: rgba(255, 255, 255, 0.16);
}}
spinbutton > button:disabled {{
    background-color: rgba(255, 255, 255, 0.04);
    color: #94a3b8;
}}
window.modal-window {{
    background-color: #121a24;
    color: #f8fafc;
}}
.modal-card {{
    background-color: rgba(30, 41, 59, 0.96);
    border-color: {border};
}}
.floating-toast {{
    background-color: rgba(248, 250, 252, 0.95);
    color: #0f172a;
    border-color: rgba(255, 255, 255, 0.65);
}}
scrollbar,
scrollbar.overlay-indicator,
scrollbar contents,
scrollbar trough {{
    background-color: transparent;
    background-image: none;
    border: none;
}}
scrollbar slider {{
    background-color: rgba(148, 163, 184, 0.35);
}}
scrollbar slider:hover {{
    background-color: rgba(148, 163, 184, 0.58);
}}
"#
        ));
    } else if is_tinted {
        css.push_str(
            r#"
.glass-root, .sidebar-pane {
    background-color: rgba(236, 243, 246, 0.80);
}
.section-card, .mode-card, .deploy-card, .net-row, .health-card, .mixer-row, .proc-row, .about-tile, .quick-guide-card, expander.advanced-expander, button.wallpaper-tile, button.app-shield-tile {
    background-color: rgba(255, 255, 255, 0.72);
}
"#,
        );
    }

    // Dynamic accent overrides across both light and midnight themes
    css.push_str(&format!(
        r#"
entry.sidebar-search:focus-within, entry.field-entry:focus-within, button.swatch-btn.selected, button.swatch-btn:hover, button.wallpaper-tile.selected, button.app-shield-tile.selected, button.provider-card.selected {{
    border-color: {accent};
}}
button.nav-item.active {{
    background-color: {accent_soft};
    border-color: {accent_border};
}}
button.primary-btn, button.pill-btn.selected {{
    background-color: {accent};
    border-color: {accent};
    color: #ffffff;
}}
button.primary-btn:hover {{
    background-color: {accent_hover};
    border-color: {accent_hover};
    color: #ffffff;
}}
switch:checked, scale highlight, progressbar.usage-bar progress {{
    background-color: {accent};
}}
scale slider {{
    border-color: {accent};
}}
.active-tag, .conn-status-ok, .signal-bars, .shield-tag, .mem-pill, .studio-xp-pill {{
    color: {accent};
}}
.studio-xp-pill, .mem-pill, .shield-tag {{
    background-color: {accent_soft};
    border-color: {accent_border};
}}
"#
    ));

    if cfg.reduced_motion {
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

/// Applies live Clear/Tinted Glass, Light/Midnight/Auto theme, Accent color, and
/// Reduced Motion overrides without restarting `gulf-settings`.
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
