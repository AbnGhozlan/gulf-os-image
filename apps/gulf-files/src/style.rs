//! `gulf-files`-specific frosted-glass stylesheet layered over `gulf_ui::base_css()`.
//!
//! Design invariants enforced here:
//! - Crisp 100% solid text and icons — zero container alpha-masking rules.
//! - Explicit `background-image: none; box-shadow: none;` on styled controls.
//! - Smooth `160ms ease` transitions on interactive surfaces, pills, and cards.

use gtk4::{gdk, CssProvider};
use gulf_ui::tokens::{MIDNIGHT_CLEAR, MIDNIGHT_TINTED, TINTED_LIGHT};
use gulf_ui::AppearanceConfig;
use std::cell::RefCell;

pub const FILES_CSS: &str = r#"
window.files-window {
    background-color: transparent;
    background-image: none;
    color: #0f172a;
}

.files-sidebar {
    background-color: rgba(236, 243, 246, 0.56);
    border-right: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 14px 0 0 14px;
}

/* ── Unified Deepin-Inspired Header Bar ─────────────────────────────── */

.files-header {
    background-color: rgba(255, 255, 255, 0.28);
    border-bottom: 1px solid rgba(15, 23, 42, 0.08);
    padding: 8px 12px;
}

.nav-capsule,
.view-switcher {
    background-color: rgba(255, 255, 255, 0.52);
    border: 1px solid rgba(255, 255, 255, 0.58);
    border-radius: 10px;
    padding: 2px;
}

button.capsule-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 8px;
    color: #0f172a;
    padding: 3px 6px;
    min-width: 26px;
    min-height: 26px;
    transition: all 160ms ease;
}

button.capsule-btn:hover {
    background-color: rgba(255, 255, 255, 0.80);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

button.capsule-btn.active {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.36);
    color: #0f172a;
}

button.capsule-btn:disabled {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: #94a3b8;
}

.address-bar {
    background-color: rgba(255, 255, 255, 0.56);
    border: 1px solid rgba(255, 255, 255, 0.62);
    border-radius: 10px;
    padding: 2px 6px 2px 8px;
    min-height: 32px;
    transition: all 160ms ease;
}

.address-bar:hover {
    background-color: rgba(255, 255, 255, 0.72);
    border-color: rgba(13, 148, 136, 0.30);
}

button.toolbar-btn {
    background-color: rgba(255, 255, 255, 0.58);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.58);
    border-radius: 10px;
    color: #0f172a;
    padding: 4px 10px;
    min-width: 30px;
    min-height: 30px;
    font-size: 12.5px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.toolbar-btn:hover {
    background-color: rgba(255, 255, 255, 0.86);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.45);
    color: #0f172a;
}

button.toolbar-btn.active {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
    color: #0f172a;
}

button.toolbar-btn:disabled {
    background-color: rgba(255, 255, 255, 0.28);
    background-image: none;
    box-shadow: none;
    border-color: rgba(15, 23, 42, 0.06);
    color: #94a3b8;
}

button.inline-search-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 7px;
    color: #475569;
    padding: 2px 5px;
    min-width: 24px;
    min-height: 24px;
    transition: all 160ms ease;
}

button.inline-search-btn:hover,
button.inline-search-btn.active {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

entry.filter-entry,
entry.path-entry {
    background-color: rgba(255, 255, 255, 0.86);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 8px;
    color: #0f172a;
    padding: 2px 8px;
    min-height: 26px;
    font-size: 12.5px;
    font-weight: 500;
    transition: all 160ms ease;
}

entry.filter-entry:focus-within,
entry.path-entry:focus-within {
    background-color: #ffffff;
    border-color: #0d9488;
}

/* ── Animated Live Transfer Pill ────────────────────────────────────── */

button.transfer-pill {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(13, 148, 136, 0.36);
    border-radius: 999px;
    color: #0f766e;
    padding: 3px 10px;
    min-height: 30px;
    transition: all 160ms ease;
}

button.transfer-pill:hover {
    background-color: rgba(13, 148, 136, 0.22);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

.transfer-pill-label {
    font-size: 11.5px;
    font-weight: 700;
    color: #0f766e;
}

progressbar.transfer-pill-bar trough {
    min-height: 5px;
    border-radius: 999px;
    background-color: rgba(15, 23, 42, 0.12);
    border: none;
}

progressbar.transfer-pill-bar progress {
    min-height: 5px;
    border-radius: 999px;
    background-color: #0d9488;
    border: none;
    transition: all 160ms ease;
}

/* ── Subtle Git Pill ────────────────────────────────────────────────── */

.git-pill {
    background-color: rgba(13, 148, 136, 0.14);
    border: 1px solid rgba(13, 148, 136, 0.34);
    border-radius: 999px;
    padding: 2px 9px;
    color: #0f766e;
    font-size: 11px;
    font-weight: 700;
    transition: all 160ms ease;
}

.git-pill.git-pill-dirty {
    background-color: rgba(217, 119, 6, 0.14);
    border-color: rgba(217, 119, 6, 0.38);
    color: #b45309;
}

/* ── Sidebar Tags & Storage Card ────────────────────────────────────── */

.tag-dot {
    min-width: 9px;
    min-height: 9px;
    border-radius: 999px;
    border: 1px solid rgba(15, 23, 42, 0.12);
}

.tag-dot-work {
    background-color: #2563eb;
}

.tag-dot-urgent {
    background-color: #e11d48;
}

.tag-dot-personal {
    background-color: #0d9488;
}

.tag-dot-archive {
    background-color: #d97706;
}

button.tag-nav-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 10px;
    color: #0f172a;
    padding: 5px 10px;
    min-height: 30px;
    font-size: 12.5px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.tag-nav-btn:hover {
    background-color: rgba(255, 255, 255, 0.62);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.55);
}

button.tag-nav-btn.active {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.40);
}

.tag-count-pill {
    font-size: 11px;
    font-weight: 700;
    color: #475569;
    background-color: rgba(15, 23, 42, 0.06);
    border-radius: 999px;
    padding: 1px 7px;
}

.storage-card {
    background-color: rgba(255, 255, 255, 0.50);
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-radius: 13px;
    padding: 10px 12px;
}

.storage-title {
    font-size: 12px;
    font-weight: 700;
    color: #0f172a;
}

.storage-sub {
    font-size: 11px;
    font-weight: 500;
    color: #475569;
}

button.drive-btn {
    background-color: rgba(255, 255, 255, 0.42);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.45);
    border-radius: 9px;
    color: #0f172a;
    padding: 4px 8px;
    min-height: 26px;
    font-size: 11.5px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.drive-btn:hover {
    background-color: rgba(255, 255, 255, 0.72);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.40);
}

/* ── Pane Container, Header & Breadcrumbs ───────────────────────────── */

.pane-container {
    background-color: transparent;
    border: 1.5px solid transparent;
    border-radius: 12px;
    margin: 4px;
    transition: all 160ms ease;
}

.pane-container.active-pane {
    border-color: rgba(13, 148, 136, 0.55);
    background-color: rgba(255, 255, 255, 0.14);
}

.pane-header {
    background-color: rgba(255, 255, 255, 0.32);
    border-bottom: 1px solid rgba(15, 23, 42, 0.07);
    border-radius: 11px 11px 0 0;
    padding: 5px 10px;
}

.breadcrumb-bar {
    background-color: transparent;
}

button.crumb-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 7px;
    color: #475569;
    padding: 2px 6px;
    min-height: 24px;
    font-size: 12.5px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.crumb-btn:hover {
    background-color: rgba(255, 255, 255, 0.72);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.55);
    color: #0f172a;
}

button.crumb-btn.crumb-current {
    color: #0f172a;
    font-weight: 700;
}

.crumb-sep {
    color: #94a3b8;
    font-size: 12px;
    font-weight: 600;
}

.pane-count-pill {
    font-size: 11px;
    font-weight: 600;
    color: #475569;
    background-color: rgba(15, 23, 42, 0.06);
    border-radius: 999px;
    padding: 2px 8px;
}

.recent-parent-pill {
    font-size: 10.5px;
    font-weight: 600;
    color: #475569;
    background-color: rgba(15, 23, 42, 0.06);
    border: 1px solid rgba(15, 23, 42, 0.06);
    border-radius: 999px;
    padding: 1px 7px;
}

paned > separator {
    background-color: rgba(15, 23, 42, 0.08);
    background-image: none;
    min-width: 1px;
    min-height: 1px;
}

/* ── Sticky List View Column Header Bar ─────────────────────────────── */

.list-header-bar {
    background-color: rgba(255, 255, 255, 0.24);
    border-bottom: 1px solid rgba(15, 23, 42, 0.08);
    padding: 4px 24px 4px 24px;
}

button.list-col-hdr {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: none;
    border-radius: 6px;
    color: #475569;
    padding: 3px 4px;
    min-height: 24px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.4px;
    transition: all 160ms ease;
}

button.list-col-hdr:hover {
    background-color: rgba(255, 255, 255, 0.56);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

.active-sort-col {
    color: #0d9488;
    font-weight: 700;
}

/* ── Grid & List File Items ─────────────────────────────────────────── */

.file-grid-tile {
    background-color: rgba(255, 255, 255, 0.34);
    background-image: none;
    box-shadow: none;
    border: 1.5px solid transparent;
    border-radius: 14px;
    padding: 10px 8px 8px 8px;
    color: #0f172a;
    transition: all 160ms ease;
}

.file-grid-tile:hover {
    background-color: rgba(255, 255, 255, 0.72);
    background-image: none;
    box-shadow: 0 4px 14px rgba(15, 23, 42, 0.08);
    border-color: rgba(255, 255, 255, 0.75);
}

.file-grid-tile.selected {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

.file-list-row {
    background-color: rgba(255, 255, 255, 0.24);
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 10px;
    padding: 5px 12px;
    min-height: 36px;
    color: #0f172a;
    transition: all 160ms ease;
}

.file-list-row:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.60);
}

.file-list-row.selected {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

/* ── Tabs, Subfolders Chip, Drag-and-Drop & Eject ───────────────────── */

.tab-strip {
    background-color: rgba(255, 255, 255, 0.22);
    border-bottom: 1px solid rgba(15, 23, 42, 0.08);
    padding: 4px 10px;
}

.tab-pill {
    background-color: rgba(255, 255, 255, 0.42);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.50);
    border-radius: 9px;
    color: #475569;
    padding: 2px 6px 2px 9px;
    min-height: 26px;
    transition: all 160ms ease;
}

.tab-pill:hover {
    background-color: rgba(255, 255, 255, 0.72);
    color: #0f172a;
}

.tab-pill.active {
    background-color: rgba(13, 148, 136, 0.16);
    border-color: rgba(13, 148, 136, 0.44);
    color: #0f172a;
}

.tab-pill-label {
    font-size: 12px;
    font-weight: 600;
}

button.tab-close-btn,
button.tab-add-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 7px;
    color: #475569;
    padding: 1px 4px;
    min-width: 22px;
    min-height: 22px;
    font-size: 13px;
    font-weight: 700;
    transition: all 160ms ease;
}

button.tab-close-btn:hover,
button.tab-add-btn:hover {
    background-color: rgba(255, 255, 255, 0.78);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

button.subfolders-chip {
    background-color: rgba(15, 23, 42, 0.06);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(15, 23, 42, 0.10);
    border-radius: 999px;
    color: #475569;
    padding: 2px 9px;
    min-height: 24px;
    font-size: 11px;
    font-weight: 700;
    transition: all 160ms ease;
}

button.subfolders-chip:hover {
    background-color: rgba(255, 255, 255, 0.80);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

button.subfolders-chip.active {
    background-color: rgba(13, 148, 136, 0.18);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
    color: #0f172a;
}

.drop-target-hover {
    border: 2px solid #0d9488;
    background-color: rgba(13, 148, 136, 0.16);
}

.drive-row {
    background-color: transparent;
}

button.drive-eject-btn {
    background-color: rgba(255, 255, 255, 0.42);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.45);
    border-radius: 9px;
    color: #475569;
    padding: 3px 6px;
    min-width: 26px;
    min-height: 26px;
    transition: all 160ms ease;
}

button.drive-eject-btn:hover {
    background-color: rgba(220, 38, 38, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(220, 38, 38, 0.36);
    color: #b91c1c;
}

.submenu-box {
    background-color: rgba(15, 23, 42, 0.04);
    border-left: 2px solid rgba(13, 148, 136, 0.36);
    border-radius: 8px;
    padding: 2px 4px 2px 6px;
    margin: 2px 4px 4px 10px;
}

.open-with-row {
    background-color: transparent;
    border: 1px solid transparent;
    border-radius: 9px;
    padding: 6px 10px;
    transition: all 160ms ease;
}

.open-with-row:hover {
    background-color: rgba(255, 255, 255, 0.72);
    border-color: rgba(15, 23, 42, 0.08);
}

.open-with-row.selected {
    background-color: rgba(13, 148, 136, 0.16);
    border-color: #0d9488;
}

.file-thumb-frame {
    border-radius: 9px;
    background-color: rgba(15, 23, 42, 0.05);
}

.file-name-label {
    font-size: 12.5px;
    font-weight: 600;
    color: #0f172a;
}

.file-meta-label {
    font-size: 11.5px;
    font-weight: 500;
    color: #475569;
}

.empty-state-title {
    font-size: 16px;
    font-weight: 700;
    color: #0f172a;
}

.empty-state-sub {
    font-size: 12.5px;
    font-weight: 500;
    color: #475569;
}

/* ── Floating Drop Shelf ────────────────────────────────────────────── */

.drop-shelf-bar {
    background-color: rgba(255, 255, 255, 0.72);
    border-top: 1px solid rgba(13, 148, 136, 0.30);
    border-radius: 0 0 14px 0;
    padding: 8px 14px;
    transition: all 160ms ease;
}

.shelf-count-badge {
    font-size: 11.5px;
    font-weight: 700;
    color: #ffffff;
    background-color: #0d9488;
    border-radius: 999px;
    padding: 2px 9px;
}

.shelf-chip {
    background-color: rgba(255, 255, 255, 0.80);
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 999px;
    padding: 2px 4px 2px 9px;
}

.shelf-chip-label {
    font-size: 11.5px;
    font-weight: 600;
    color: #0f172a;
}

button.shelf-chip-remove {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: none;
    border-radius: 999px;
    color: #64748b;
    padding: 0 4px;
    min-width: 18px;
    min-height: 18px;
    font-size: 12px;
    font-weight: 700;
    transition: all 160ms ease;
}

button.shelf-chip-remove:hover {
    background-color: rgba(220, 38, 38, 0.14);
    background-image: none;
    box-shadow: none;
    color: #b91c1c;
}

button.shelf-action-btn {
    background-color: rgba(255, 255, 255, 0.84);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 9px;
    color: #0f172a;
    padding: 4px 10px;
    min-height: 28px;
    font-size: 12px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.shelf-action-btn:hover {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

/* ── Quick Look, Organize, Properties & Confirm Modals ──────────────── */

.modal-backdrop {
    background-color: rgba(15, 23, 42, 0.36);
    border-radius: 14px;
    transition: all 160ms ease;
}

.quick-look-card,
.tidy-dialog-card,
.prompt-dialog-card {
    background-color: rgba(248, 250, 252, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.72);
    border-radius: 18px;
    padding: 18px 20px;
    box-shadow: 0 18px 44px rgba(15, 23, 42, 0.28);
    transition: all 160ms ease;
}

.quick-look-code,
.quick-look-code text {
    font-family: "JetBrains Mono", monospace;
    font-size: 12px;
    color: #0f172a;
    background-color: rgba(15, 23, 42, 0.05);
}

.quick-look-scroll {
    background-color: rgba(15, 23, 42, 0.05);
    border: 1px solid rgba(15, 23, 42, 0.10);
    border-radius: 12px;
}

.quick-look-meta {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

.tidy-stat-pill {
    font-size: 12px;
    font-weight: 700;
    color: #0f766e;
    background-color: rgba(13, 148, 136, 0.14);
    border: 1px solid rgba(13, 148, 136, 0.34);
    border-radius: 999px;
    padding: 3px 10px;
}

.tidy-move-row,
.organize-check-row {
    background-color: rgba(255, 255, 255, 0.60);
    border: 1px solid rgba(15, 23, 42, 0.08);
    border-radius: 9px;
    padding: 5px 10px;
    transition: all 160ms ease;
}

.props-grid {
    background-color: rgba(255, 255, 255, 0.56);
    border: 1px solid rgba(15, 23, 42, 0.08);
    border-radius: 12px;
    padding: 12px 14px;
}

/* ── Context & Overflow Menu Popovers ───────────────────────────────── */

popover.context-popover > contents {
    background-color: rgba(248, 250, 252, 0.96);
    background-image: none;
    border: 1px solid rgba(15, 23, 42, 0.12);
    border-radius: 13px;
    padding: 6px;
    box-shadow: 0 12px 32px rgba(15, 23, 42, 0.20);
}

button.context-menu-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 8px;
    color: #0f172a;
    padding: 5px 10px;
    min-height: 28px;
    font-size: 12.5px;
    font-weight: 500;
    transition: all 160ms ease;
}

button.context-menu-btn:hover {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    color: #0f172a;
}

button.context-menu-btn.danger:hover {
    background-color: rgba(220, 38, 38, 0.14);
    background-image: none;
    box-shadow: none;
    color: #b91c1c;
}

button.tag-chip-toggle {
    background-color: rgba(15, 23, 42, 0.05);
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 999px;
    color: #0f172a;
    padding: 3px 9px;
    min-height: 24px;
    font-size: 11px;
    font-weight: 600;
    transition: all 160ms ease;
}

button.tag-chip-toggle:hover {
    background-color: rgba(15, 23, 42, 0.10);
    background-image: none;
    box-shadow: none;
}

button.tag-chip-toggle.active {
    background-color: rgba(13, 148, 136, 0.18);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}
"#;

thread_local! {
    static FILES_THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

pub fn load_css() {
    gulf_ui::install_base_css();
    let provider = CssProvider::new();
    provider.load_from_string(FILES_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub fn build_files_override_css_with_dark(cfg: &AppearanceConfig, is_dark: bool) -> String {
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
window.files-window {{
    color: {text_primary};
}}
.files-sidebar {{
    background-color: {outer_bg};
    border-right-color: {border};
}}
.files-header {{
    background-color: rgba(15, 23, 42, 0.28);
    border-bottom-color: {divider};
}}
.nav-capsule, .view-switcher, .address-bar {{
    background-color: {card_bg};
    border-color: {border};
}}
.address-bar:hover {{
    background-color: {hover_bg};
    border-color: {accent_hex};
}}
button.capsule-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.capsule-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.capsule-btn.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {text_primary};
}}
button.capsule-btn:disabled {{
    background-color: transparent;
    color: #64748b;
}}
button.inline-search-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_secondary};
}}
button.inline-search-btn:hover, button.inline-search-btn.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
.pane-header, .list-header-bar {{
    background-color: rgba(15, 23, 42, 0.26);
    border-bottom-color: {divider};
}}
button.list-col-hdr {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_secondary};
}}
button.list-col-hdr:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
.pane-container.active-pane {{
    border-color: {accent_hex};
    background-color: rgba(15, 23, 42, 0.18);
}}
button.toolbar-btn, button.shelf-action-btn, button.drive-btn {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.toolbar-btn:hover, button.shelf-action-btn:hover, button.drive-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.toolbar-btn.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.toolbar-btn:disabled {{
    background-color: rgba(30, 41, 59, 0.30);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.06);
    color: #64748b;
}}
button.transfer-pill {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {text_primary};
}}
.transfer-pill-label {{
    color: {text_primary};
}}
entry.filter-entry, entry.path-entry {{
    background-color: {entry_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
entry.filter-entry:focus-within, entry.path-entry:focus-within {{
    background-color: {entry_focus_bg};
    border-color: {accent_hex};
}}
.git-pill {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: {text_primary};
}}
.git-pill.git-pill-dirty {{
    background-color: rgba(217, 119, 6, 0.22);
    border-color: rgba(251, 191, 36, 0.45);
    color: #fde68a;
}}
button.tag-nav-btn, button.crumb-btn, button.crumb-btn.crumb-current {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.tag-nav-btn:hover, button.crumb-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.tag-nav-btn.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {text_primary};
}}
.tag-count-pill, .pane-count-pill, .recent-parent-pill {{
    background-color: rgba(255, 255, 255, 0.10);
    border-color: rgba(255, 255, 255, 0.08);
    color: {text_secondary};
}}
.storage-card, .tidy-move-row, .organize-check-row, .props-grid {{
    background-color: {card_bg};
    border-color: {border};
}}
.storage-title, .file-name-label, .empty-state-title, .shelf-chip-label {{
    color: {text_primary};
}}
.storage-sub, .file-meta-label, .empty-state-sub, .quick-look-meta, .crumb-sep {{
    color: {text_secondary};
}}
.file-grid-tile, .file-list-row {{
    background-color: rgba(30, 41, 59, 0.34);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
.file-grid-tile:hover, .file-list-row:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
}}
.file-grid-tile.selected, .file-list-row.selected {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
}}
.tab-strip {{
    background-color: rgba(15, 23, 42, 0.22);
    border-bottom-color: {divider};
}}
.tab-pill {{
    background-color: {card_bg};
    border-color: {border};
    color: {text_secondary};
}}
.tab-pill:hover {{
    background-color: {hover_bg};
    color: {text_primary};
}}
.tab-pill.active {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: {text_primary};
}}
button.tab-close-btn, button.tab-add-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_secondary};
}}
button.tab-close-btn:hover, button.tab-add-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.subfolders-chip {{
    background-color: rgba(255, 255, 255, 0.08);
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_secondary};
}}
button.subfolders-chip:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.subfolders-chip.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.drive-eject-btn {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_secondary};
}}
button.drive-eject-btn:hover {{
    background-color: rgba(220, 38, 38, 0.22);
    background-image: none;
    box-shadow: none;
    border-color: rgba(248, 113, 113, 0.45);
    color: #fca5a5;
}}
.submenu-box {{
    background-color: rgba(255, 255, 255, 0.05);
    border-left-color: {accent_border};
}}
.open-with-row:hover {{
    background-color: {hover_bg};
    border-color: {border};
}}
.open-with-row.selected {{
    background-color: {accent_soft};
    border-color: {accent_hex};
}}
.file-thumb-frame {{
    background-color: rgba(255, 255, 255, 0.06);
}}
paned > separator {{
    background-color: {divider};
}}
.drop-shelf-bar {{
    background-color: {outer_bg};
    border-top-color: {accent_border};
}}
.shelf-chip {{
    background-color: {card_bg};
    border-color: {border};
}}
button.shelf-chip-remove {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_secondary};
}}
.quick-look-card, .tidy-dialog-card, .prompt-dialog-card {{
    background-color: {modal_card_bg};
    border-color: {border};
    color: {text_primary};
}}
.quick-look-code, .quick-look-code text {{
    color: {text_primary};
    background-color: rgba(15, 23, 42, 0.58);
}}
.quick-look-scroll {{
    background-color: rgba(15, 23, 42, 0.58);
    border-color: {border};
}}
.tidy-stat-pill {{
    background-color: {accent_soft};
    border-color: {accent_border};
    color: {text_primary};
}}
popover.context-popover > contents {{
    background-color: {modal_card_bg};
    border-color: {border};
}}
button.context-menu-btn {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.context-menu-btn:hover {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.context-menu-btn.danger:hover {{
    background-color: rgba(220, 38, 38, 0.24);
    color: #fca5a5;
}}
button.tag-chip-toggle {{
    background-color: rgba(255, 255, 255, 0.08);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.tag-chip-toggle.active {{
    background-color: {accent_soft};
    border-color: {accent_hex};
}}
"#,
            outer_bg = t.outer_bg,
            card_bg = t.card_bg,
            hover_bg = t.hover_bg,
            border = t.border,
            divider = t.divider,
            text_primary = t.text_primary,
            text_secondary = t.text_secondary,
            entry_bg = t.entry_bg,
            entry_focus_bg = t.entry_focus_bg,
            modal_card_bg = t.modal_card_bg,
            accent_hex = accent.hex,
            accent_soft = accent.soft_bg,
            accent_border = accent.border_rgba,
        ));
    } else if is_tinted {
        css.push_str(&format!(
            r#"
.files-sidebar {{
    background-color: {outer_bg};
}}
.storage-card, .tidy-move-row, .organize-check-row, .props-grid {{
    background-color: {card_bg};
}}
.drop-shelf-bar {{
    background-color: rgba(248, 250, 252, 0.88);
}}
"#,
            outer_bg = TINTED_LIGHT.outer_bg,
            card_bg = TINTED_LIGHT.card_bg,
        ));
    }

    // Dynamic accent overrides across both light and midnight modes.
    css.push_str(&format!(
        r#"
.pane-container.active-pane,
.file-grid-tile.selected,
.file-list-row.selected,
.tab-pill.active,
.open-with-row.selected,
.drop-target-hover,
button.subfolders-chip.active,
button.toolbar-btn.active,
button.tag-chip-toggle.active,
button.transfer-pill:hover {{
    border-color: {accent_hex};
}}
.file-grid-tile.selected,
.file-list-row.selected,
.tab-pill.active,
.open-with-row.selected,
.drop-target-hover,
button.subfolders-chip.active,
button.toolbar-btn.active,
button.capsule-btn.active,
button.tag-nav-btn.active,
button.context-menu-btn:hover,
button.tag-chip-toggle.active,
button.transfer-pill {{
    background-color: {accent_soft};
}}
.active-sort-col {{
    color: {accent_hex};
}}
.shelf-count-badge,
progressbar.transfer-pill-bar progress {{
    background-color: {accent_hex};
}}
.drop-shelf-bar {{
    border-top-color: {accent_border};
}}
entry.filter-entry:focus-within,
entry.path-entry:focus-within {{
    border-color: {accent_hex};
}}
"#,
        accent_hex = accent.hex,
        accent_soft = accent.soft_bg,
        accent_border = accent.border_rgba,
    ));

    css
}

pub fn apply_files_overrides(cfg: &AppearanceConfig) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let css = build_files_override_css_with_dark(cfg, cfg.is_dark());
    FILES_THEME_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let provider = guard.get_or_insert_with(|| {
            let p = CssProvider::new();
            gtk4::style_context_add_provider_for_display(
                &display,
                &p,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
            );
            p
        });
        provider.load_from_string(&css);
    });
}

pub fn apply_appearance(cfg: &AppearanceConfig) {
    gulf_ui::apply_appearance(cfg);
    apply_files_overrides(cfg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gulf_ui::AccentPreset;

    #[test]
    fn files_css_enforces_no_opacity_transitions_and_no_gradient_bleed() {
        assert!(!FILES_CSS.contains("opacity:"));
        assert!(FILES_CSS.contains("background-image: none;"));
        assert!(FILES_CSS.contains("box-shadow: none;"));
        assert!(FILES_CSS.contains("transition: all 160ms ease;"));
        assert!(!FILES_CSS.contains("tidy-btn"));
        assert!(FILES_CSS.contains("#2563eb"));
        assert!(FILES_CSS.contains("#e11d48"));
        assert!(FILES_CSS.contains("#0d9488"));
        assert!(FILES_CSS.contains("#d97706"));

        let modes = [
            ("clear", "light", false),
            ("tinted", "light", false),
            ("clear", "midnight", true),
            ("tinted", "midnight", true),
        ];

        for (glass, mode, is_dark) in modes {
            for accent in AccentPreset::ALL {
                let mut cfg = AppearanceConfig::default();
                cfg.glass_style = glass.to_string();
                cfg.theme_mode = mode.to_string();
                cfg.accent_color = accent.as_str().to_string();
                let override_css = build_files_override_css_with_dark(&cfg, is_dark);
                assert!(
                    !override_css.contains("opacity:"),
                    "forbidden opacity rule in {}/{}/{}",
                    glass,
                    mode,
                    accent.as_str()
                );
                assert!(override_css.contains(accent.tokens().hex));
            }
        }
    }
}
