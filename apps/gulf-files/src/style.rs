//! `gulf-files`-specific frosted-glass stylesheet layered over `gulf_ui::base_css()`.
//!
//! Enforces zero CSS `opacity:` rules and explicit `background-image: none; box-shadow: none;`
//! on interactive controls so Adwaita gradients never bleed through in Midnight mode.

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

.files-toolbar {
    background-color: rgba(255, 255, 255, 0.28);
    border-bottom: 1px solid rgba(15, 23, 42, 0.08);
    padding: 8px 12px;
}

button.toolbar-btn {
    background-color: rgba(255, 255, 255, 0.58);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.58);
    border-radius: 10px;
    color: #0f172a;
    padding: 4px 8px;
    min-width: 30px;
    min-height: 30px;
    font-size: 12.5px;
    font-weight: 600;
}

button.toolbar-btn:hover {
    background-color: rgba(255, 255, 255, 0.84);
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

button.tidy-btn {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(13, 148, 136, 0.40);
    border-radius: 999px;
    color: #0f766e;
    padding: 4px 12px;
    min-height: 30px;
    font-size: 12px;
    font-weight: 700;
}

button.tidy-btn:hover {
    background-color: #0d9488;
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
    color: #ffffff;
}

entry.filter-entry,
entry.path-entry {
    background-color: rgba(255, 255, 255, 0.84);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: 10px;
    color: #0f172a;
    padding: 4px 10px;
    min-height: 30px;
    font-size: 12.5px;
    font-weight: 500;
}

entry.filter-entry:focus-within,
entry.path-entry:focus-within {
    background-color: #ffffff;
    border-color: #0d9488;
}

/* ── Subtle Git Pill ────────────────────────────────────────────────── */

.git-pill {
    background-color: rgba(13, 148, 136, 0.14);
    border: 1px solid rgba(13, 148, 136, 0.34);
    border-radius: 999px;
    padding: 3px 10px;
    color: #0f766e;
    font-size: 11.5px;
    font-weight: 700;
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
}

.pane-container.active-pane {
    border-color: rgba(13, 148, 136, 0.55);
    background-color: rgba(255, 255, 255, 0.14);
}

.pane-header {
    background-color: rgba(255, 255, 255, 0.36);
    border-bottom: 1px solid rgba(15, 23, 42, 0.07);
    border-radius: 11px 11px 0 0;
    padding: 6px 10px;
}

.breadcrumb-bar {
    background-color: transparent;
}

button.crumb-btn {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 8px;
    color: #475569;
    padding: 2px 7px;
    min-height: 26px;
    font-size: 12.5px;
    font-weight: 600;
}

button.crumb-btn:hover {
    background-color: rgba(255, 255, 255, 0.68);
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

paned > separator {
    background-color: rgba(15, 23, 42, 0.08);
    background-image: none;
    min-width: 1px;
    min-height: 1px;
}

/* ── Grid & List File Items ─────────────────────────────────────────── */

button.file-grid-tile {
    background-color: rgba(255, 255, 255, 0.34);
    background-image: none;
    box-shadow: none;
    border: 1.5px solid transparent;
    border-radius: 13px;
    padding: 10px 8px;
    color: #0f172a;
}

button.file-grid-tile:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.65);
}

button.file-grid-tile.selected {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

button.file-list-row {
    background-color: rgba(255, 255, 255, 0.28);
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 10px;
    padding: 6px 12px;
    min-height: 38px;
    color: #0f172a;
}

button.file-list-row:hover {
    background-color: rgba(255, 255, 255, 0.66);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.55);
}

button.file-list-row.selected {
    background-color: rgba(13, 148, 136, 0.16);
    background-image: none;
    box-shadow: none;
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
    font-size: 11px;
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
}

button.shelf-action-btn:hover {
    background-color: #ffffff;
    background-image: none;
    box-shadow: none;
    border-color: #0d9488;
}

/* ── Quick Look, Smart Tidy & Prompt Modals ─────────────────────────── */

.modal-backdrop {
    background-color: rgba(15, 23, 42, 0.36);
    border-radius: 14px;
}

.quick-look-card,
.tidy-dialog-card,
.prompt-dialog-card {
    background-color: rgba(248, 250, 252, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.72);
    border-radius: 18px;
    padding: 18px 20px;
    box-shadow: 0 18px 44px rgba(15, 23, 42, 0.28);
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

.tidy-move-row {
    background-color: rgba(255, 255, 255, 0.60);
    border: 1px solid rgba(15, 23, 42, 0.08);
    border-radius: 9px;
    padding: 5px 10px;
}

/* ── Context Menu Popovers ──────────────────────────────────────────── */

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
.files-toolbar {{
    background-color: rgba(15, 23, 42, 0.28);
    border-bottom-color: {divider};
}}
.pane-header {{
    background-color: rgba(15, 23, 42, 0.30);
    border-bottom-color: {divider};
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
button.tidy-btn {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {text_primary};
}}
button.tidy-btn:hover {{
    background-color: {accent_hex};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: #ffffff;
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
.tag-count-pill, .pane-count-pill {{
    background-color: rgba(255, 255, 255, 0.10);
    color: {text_secondary};
}}
.storage-card, .tidy-move-row {{
    background-color: {card_bg};
    border-color: {border};
}}
.storage-title, .file-name-label, .empty-state-title, .shelf-chip-label {{
    color: {text_primary};
}}
.storage-sub, .file-meta-label, .empty-state-sub, .quick-look-meta, .crumb-sep {{
    color: {text_secondary};
}}
button.file-grid-tile, button.file-list-row {{
    background-color: rgba(30, 41, 59, 0.34);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.file-grid-tile:hover, button.file-list-row:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
}}
button.file-grid-tile.selected, button.file-list-row.selected {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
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
.storage-card, .tidy-move-row {{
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
button.file-grid-tile.selected,
button.file-list-row.selected,
button.toolbar-btn.active,
button.tag-chip-toggle.active {{
    border-color: {accent_hex};
}}
button.file-grid-tile.selected,
button.file-list-row.selected,
button.toolbar-btn.active,
button.tag-nav-btn.active,
button.context-menu-btn:hover,
button.tag-chip-toggle.active {{
    background-color: {accent_soft};
}}
.shelf-count-badge {{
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
    fn files_css_enforces_no_opacity_and_no_gradient_bleed() {
        assert!(!FILES_CSS.contains("opacity:"));
        assert!(FILES_CSS.contains("background-image: none;"));
        assert!(FILES_CSS.contains("box-shadow: none;"));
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
