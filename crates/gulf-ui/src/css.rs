//! Unified Gulf OS GTK4 frosted-glass stylesheet generator.
//!
//! Design invariants enforced here:
//! - Crisp 100% solid text and icons — ZERO container alpha-masking rules.
//! - Explicit `background-image: none; box-shadow: none;` preventing GTK white-button bleed.
//! - Thin 4px translucent overlay scrollbars.

use crate::theme::AppearanceConfig;
use crate::tokens::{
    BADGE_ICON_PX, BADGE_SIZE_PX, CLEAR_LIGHT, FONT_SIZE_APP_TITLE_PX, FONT_SIZE_BODY_PX,
    FONT_SIZE_CAPTION_PX, FONT_SIZE_PAGE_TITLE_PX, FONT_SIZE_ROW_TITLE_PX,
    FONT_SIZE_SECTION_TITLE_PX, FONT_SIZE_SUBTITLE_PX, FONT_STACK, MIDNIGHT_CLEAR, MIDNIGHT_TINTED,
    MONO_FONT_STACK, RADIUS_BADGE_PX, RADIUS_CARD_PX, RADIUS_CONTROL_PX, RADIUS_INNER_CARD_PX,
    RADIUS_NAV_ITEM_PX, RADIUS_PILL_PX, RADIUS_WINDOW_PX, SCROLLBAR_SLIDER_BG,
    SCROLLBAR_SLIDER_HOVER_BG, SCROLLBAR_WIDTH_PX, TINTED_LIGHT,
};

/// Base Gulf OS stylesheet (default: Clear Light glass + Teal accent).
pub fn base_css() -> String {
    let t = &CLEAR_LIGHT;
    let teal = crate::tokens::ACCENT_TEAL;
    let blue = crate::tokens::ACCENT_BLUE;
    let gold = crate::tokens::ACCENT_GOLD;
    let graphite = crate::tokens::ACCENT_GRAPHITE;

    let _ = BADGE_ICON_PX;

    format!(
        r#"
* {{
    font-family: {FONT_STACK};
    font-size: {FONT_SIZE_BODY_PX}px;
    font-weight: 500;
}}

window.gulf-window,
window.settings-window {{
    background-color: transparent;
    background-image: none;
    color: {text_primary};
}}

window.modal-window {{
    background-color: {modal_window_bg};
    background-image: none;
    color: {text_primary};
}}

.glass-root {{
    background-color: {outer_bg};
    border: 1px solid {border};
    border-radius: {RADIUS_WINDOW_PX}px;
}}

/* ── Root 2-Pane Layout ─────────────────────────────────────────────── */

.sidebar-pane {{
    background-color: {outer_bg};
    border-right: 1px solid {border};
    border-radius: {RADIUS_WINDOW_PX}px 0 0 {RADIUS_WINDOW_PX}px;
}}

.content-pane {{
    background-color: transparent;
}}

.app-title {{
    font-size: {FONT_SIZE_APP_TITLE_PX}px;
    font-weight: 700;
    color: {text_primary};
}}

/* ── Smart Search Entry & Form Fields ───────────────────────────────── */

entry.sidebar-search,
entry.field-entry,
entry.gulf-entry {{
    background-color: {entry_bg};
    background-image: none;
    color: {text_primary};
    border: 1px solid {subtle_border};
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 6px 10px;
    min-height: 32px;
    box-shadow: none;
}}

entry.sidebar-search:focus-within,
entry.field-entry:focus-within,
entry.gulf-entry:focus-within {{
    background-color: {entry_focus_bg};
    border-color: {accent};
}}

entry.sidebar-search placeholder,
entry.field-entry placeholder,
entry.gulf-entry placeholder {{
    color: {placeholder};
}}

/* ── Sidebar Navigation & Pastel-Squircle Icons ─────────────────────── */

.nav-section-header {{
    font-size: {FONT_SIZE_CAPTION_PX}px;
    font-weight: 700;
    letter-spacing: 0.8px;
    color: {text_secondary};
    padding: 8px 10px 2px 10px;
}}

button.nav-item {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: {RADIUS_NAV_ITEM_PX}px;
    color: {text_primary};
    padding: 5px 10px;
    min-height: 40px;
    font-size: {FONT_SIZE_BODY_PX}px;
    font-weight: 500;
}}

button.nav-item:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}

button.nav-item.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.36);
    color: {text_primary};
}}

.nav-icon-badge {{
    min-width: {BADGE_SIZE_PX}px;
    min-height: {BADGE_SIZE_PX}px;
    border-radius: {RADIUS_BADGE_PX}px;
}}

.nav-badge-teal {{
    background-color: rgba(13, 148, 136, 0.14);
    color: #0d9488;
}}

.nav-badge-amber {{
    background-color: rgba(217, 119, 6, 0.14);
    color: #d97706;
}}

.nav-badge-indigo {{
    background-color: rgba(79, 70, 229, 0.14);
    color: #4f46e5;
}}

.nav-badge-purple {{
    background-color: rgba(124, 58, 237, 0.14);
    color: #7c3aed;
}}

.nav-badge-emerald {{
    background-color: rgba(5, 150, 105, 0.14);
    color: #059669;
}}

.nav-badge-blue {{
    background-color: rgba(37, 99, 235, 0.14);
    color: #2563eb;
}}

.nav-badge-sky {{
    background-color: rgba(2, 132, 199, 0.14);
    color: #0284c7;
}}

.nav-badge-gold {{
    background-color: rgba(217, 119, 6, 0.14);
    color: #d97706;
}}

.nav-badge-slate {{
    background-color: rgba(71, 85, 105, 0.14);
    color: #475569;
}}

.nav-badge-neutral {{
    background-color: rgba(100, 116, 139, 0.14);
    color: #334155;
}}

.nav-label {{
    font-size: {FONT_SIZE_BODY_PX}px;
    font-weight: 600;
    color: {text_primary};
}}

.nav-empty-hint {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    color: {text_secondary};
    padding: 10px 8px;
}}

/* ── Page Headers & Frosted Cards ───────────────────────────────────── */

.page-title {{
    font-size: {FONT_SIZE_PAGE_TITLE_PX}px;
    font-weight: 700;
    color: {text_primary};
}}

.page-subtitle {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 500;
    color: {text_secondary};
}}

.section-card,
.glass-card {{
    background-color: {card_bg};
    border: 1px solid {border};
    border-radius: {RADIUS_CARD_PX}px;
    padding: 14px 16px;
    box-shadow: none;
}}

.section-title {{
    font-size: {FONT_SIZE_SECTION_TITLE_PX}px;
    font-weight: 600;
    color: {text_primary};
}}

.section-subtitle {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 500;
    color: {text_secondary};
}}

.inner-card {{
    background-color: {card_bg};
    border: 1px solid {border};
    border-radius: {RADIUS_INNER_CARD_PX}px;
    padding: 11px 13px;
}}

.row-divider {{
    background-color: {divider};
    min-height: 1px;
}}

/* ── Setting Rows ───────────────────────────────────────────────────── */

.setting-row {{
    background-color: transparent;
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 8px 8px;
}}

.setting-row:hover {{
    background-color: {hover_bg};
}}

.setting-title {{
    font-size: {FONT_SIZE_ROW_TITLE_PX}px;
    font-weight: 500;
    color: {text_primary};
}}

.setting-subtitle {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 500;
    color: {text_secondary};
}}

.muted-label {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    color: {text_secondary};
}}

.mono-label {{
    font-family: {MONO_FONT_STACK};
    font-size: 11.5px;
    color: {text_primary};
}}

.field-label {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 600;
    color: {text_secondary};
}}

.active-tag {{
    font-size: 11.5px;
    font-weight: 700;
    color: {accent};
}}

.value-pill {{
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 700;
    color: {text_primary};
    min-width: 44px;
}}

/* ── Collapsible Advanced Expander (3-Tier Pages) ───────────────────── */

expander.advanced-expander {{
    background-color: {card_bg};
    border: 1px solid {border};
    border-radius: {RADIUS_CARD_PX}px;
    padding: 4px 8px;
}}

expander.advanced-expander > title {{
    padding: 10px 8px;
    border-radius: {RADIUS_CONTROL_PX}px;
    font-size: 14px;
    font-weight: 600;
    color: {text_primary};
}}

expander.advanced-expander > title:hover {{
    background-color: {hover_bg};
}}

/* ── SpinButton ─────────────────────────────────────────────────────── */

spinbutton {{
    background-color: rgba(255, 255, 255, 0.80);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: {RADIUS_CONTROL_PX}px;
    color: {text_primary};
}}

spinbutton > text {{
    background-color: transparent;
    color: {text_primary};
}}

spinbutton > button {{
    background-color: rgba(15, 23, 42, 0.06);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border: none;
    border-left: 1px solid rgba(15, 23, 42, 0.10);
    min-width: 26px;
}}

spinbutton > button:hover {{
    background-color: rgba(15, 23, 42, 0.12);
    background-image: none;
    box-shadow: none;
}}

spinbutton > button:disabled {{
    background-color: rgba(15, 23, 42, 0.04);
    background-image: none;
    box-shadow: none;
    color: #64748b;
}}

/* ── Buttons & Pills (No White-Button Bleed) ────────────────────────── */

button.action-btn {{
    background-color: rgba(255, 255, 255, 0.78);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 6px 13px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 600;
}}

button.action-btn:hover {{
    background-color: rgba(255, 255, 255, 0.94);
    background-image: none;
    box-shadow: none;
    border-color: {accent};
    color: {text_primary};
}}

button.action-btn:disabled {{
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    color: #64748b;
    border-color: rgba(15, 23, 42, 0.08);
}}

button.primary-btn {{
    background-color: {accent};
    background-image: none;
    box-shadow: none;
    color: #ffffff;
    border: 1px solid {accent};
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 6px 15px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 700;
}}

button.primary-btn:hover {{
    background-color: {accent_hover};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hover};
    color: #ffffff;
}}

button.primary-btn:disabled {{
    background-color: rgba(13, 148, 136, 0.42);
    background-image: none;
    box-shadow: none;
    border-color: transparent;
    color: rgba(255, 255, 255, 0.85);
}}

button.danger-btn {{
    background-color: rgba(254, 242, 242, 0.90);
    background-image: none;
    box-shadow: none;
    color: #b91c1c;
    border: 1px solid rgba(220, 38, 38, 0.34);
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 6px 13px;
    min-height: 32px;
    font-size: 12.5px;
    font-weight: 600;
}}

button.danger-btn:hover {{
    background-color: #dc2626;
    background-image: none;
    box-shadow: none;
    border-color: #dc2626;
    color: #ffffff;
}}

button.danger-btn:disabled {{
    background-color: rgba(254, 242, 242, 0.55);
    background-image: none;
    box-shadow: none;
    color: #f87171;
}}

button.pill-btn {{
    background-color: rgba(255, 255, 255, 0.72);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border: 1px solid {subtle_border};
    border-radius: {RADIUS_PILL_PX}px;
    padding: 4px 11px;
    min-height: 28px;
    font-size: {FONT_SIZE_SUBTITLE_PX}px;
    font-weight: 600;
}}

button.pill-btn:hover {{
    background-color: rgba(255, 255, 255, 0.90);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.48);
    color: {text_primary};
}}

button.pill-btn.selected {{
    background-color: {accent};
    background-image: none;
    box-shadow: none;
    border-color: {accent};
    color: #ffffff;
}}

button.pill-btn:disabled {{
    background-color: rgba(226, 232, 240, 0.65);
    background-image: none;
    box-shadow: none;
    border-color: rgba(15, 23, 42, 0.08);
    color: #64748b;
}}

/* ── Window Controls ────────────────────────────────────────────────── */

.window-controls {{
    background-color: transparent;
}}

button.window-ctrl-btn,
button.window-close-btn {{
    background-color: rgba(255, 255, 255, 0.56);
    background-image: none;
    box-shadow: none;
    border: 1px solid {border};
    border-radius: {RADIUS_PILL_PX}px;
    color: {text_primary};
    min-width: {BADGE_SIZE_PX}px;
    min-height: {BADGE_SIZE_PX}px;
    padding: 0;
    font-size: 14px;
    font-weight: 700;
    transition: all 160ms ease;
}}

button.window-close-btn {{
    font-size: 16px;
}}

button.window-min-btn:hover,
button.window-max-btn:hover {{
    background-color: rgba(255, 255, 255, 0.86);
    background-image: none;
    box-shadow: none;
    border-color: {accent};
    color: {text_primary};
}}

button.window-close-btn:hover {{
    background-color: rgba(220, 38, 38, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(220, 38, 38, 0.40);
    color: #991b1b;
}}

/* ── DropDown ───────────────────────────────────────────────────────── */

dropdown > button {{
    background-color: rgba(255, 255, 255, 0.82);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border: 1px solid rgba(15, 23, 42, 0.14);
    border-radius: {RADIUS_CONTROL_PX}px;
    padding: 4px 10px;
    min-height: 32px;
}}

dropdown > button:hover {{
    background-color: rgba(255, 255, 255, 0.96);
    background-image: none;
    box-shadow: none;
    border-color: {accent};
}}

/* ── Switch, Scale, ProgressBar ─────────────────────────────────────── */

switch {{
    background-color: rgba(15, 23, 42, 0.18);
    background-image: none;
    box-shadow: none;
    border-radius: {RADIUS_PILL_PX}px;
}}

switch:checked {{
    background-color: {accent};
}}

switch slider {{
    background-color: #ffffff;
    border-radius: {RADIUS_PILL_PX}px;
}}

scale trough {{
    background-color: rgba(15, 23, 42, 0.14);
    border-radius: {RADIUS_PILL_PX}px;
    min-height: 6px;
}}

scale highlight {{
    background-color: {accent};
    border-radius: {RADIUS_PILL_PX}px;
}}

scale slider {{
    background-color: #ffffff;
    border: 2px solid {accent};
    border-radius: {RADIUS_PILL_PX}px;
    min-width: 16px;
    min-height: 16px;
}}

progressbar.usage-bar trough {{
    min-height: 6px;
    border-radius: {RADIUS_PILL_PX}px;
    background-color: rgba(15, 23, 42, 0.12);
    border: none;
}}

progressbar.usage-bar progress {{
    min-height: 6px;
    border-radius: {RADIUS_PILL_PX}px;
    background-color: {accent};
    border: none;
}}

progressbar.usage-bar.usage-warn progress {{
    background-color: {gold_hex};
}}

progressbar.usage-bar.usage-crit progress {{
    background-color: #dc2626;
}}

/* ── Accent Dots ────────────────────────────────────────────────────── */

.accent-dot {{
    min-width: 12px;
    min-height: 12px;
    border-radius: {RADIUS_PILL_PX}px;
    border: 1px solid rgba(15, 23, 42, 0.18);
}}

.accent-teal {{
    background-color: {teal_hex};
}}

.accent-blue {{
    background-color: {blue_hex};
}}

.accent-gold {{
    background-color: {gold_hex};
}}

.accent-graphite {{
    background-color: {graphite_hex};
}}

/* ── Thin 4px Translucent Scrollbars ────────────────────────────────── */

scrollbar,
scrollbar.overlay-indicator,
scrollbar contents,
scrollbar trough {{
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    padding: 0;
    margin: 0;
}}

scrollbar slider {{
    background-color: {SCROLLBAR_SLIDER_BG};
    background-image: none;
    border: none;
    border-radius: 99px;
    min-width: {SCROLLBAR_WIDTH_PX}px;
    min-height: 24px;
    margin: 2px;
}}

scrollbar slider:hover {{
    background-color: {SCROLLBAR_SLIDER_HOVER_BG};
}}

/* ── Floating Bottom-Center Toast Pill (Zero Layout Jitter) ─────────── */

.floating-toast {{
    background-color: {toast_bg};
    color: {toast_fg};
    border: 1px solid {toast_border};
    border-radius: {RADIUS_PILL_PX}px;
    padding: 7px 14px;
    font-size: 12.5px;
    font-weight: 600;
    box-shadow: 0 8px 24px rgba(15, 23, 42, 0.24);
    transition: all 160ms ease;
}}

.floating-toast-label {{
    color: {toast_fg};
    font-size: 12.5px;
    font-weight: 600;
}}

button.toast-action-btn {{
    background-color: rgba(255, 255, 255, 0.18);
    background-image: none;
    box-shadow: none;
    border: 1px solid rgba(255, 255, 255, 0.28);
    border-radius: {RADIUS_PILL_PX}px;
    color: {toast_fg};
    padding: 2px 10px;
    min-height: 24px;
    font-size: 12px;
    font-weight: 700;
    transition: all 160ms ease;
}}

button.toast-action-btn:hover {{
    background-color: {accent};
    background-image: none;
    box-shadow: none;
    border-color: {accent};
    color: #ffffff;
}}

.floating-toast.toast-error {{
    background-color: rgba(153, 27, 27, 0.94);
    color: #fee2e2;
    border-color: rgba(254, 202, 202, 0.35);
}}

.floating-toast.toast-error .floating-toast-label {{
    color: #fee2e2;
}}

/* ── Popups / Modals ────────────────────────────────────────────────── */

.modal-card {{
    background-color: {modal_card_bg};
    border: 1px solid rgba(15, 23, 42, 0.10);
    border-radius: {RADIUS_CARD_PX}px;
    padding: 18px 20px;
}}
"#,
        outer_bg = t.outer_bg,
        card_bg = t.card_bg,
        hover_bg = t.hover_bg,
        border = t.border,
        subtle_border = t.subtle_border,
        divider = t.divider,
        text_primary = t.text_primary,
        text_secondary = t.text_secondary,
        entry_bg = t.entry_bg,
        entry_focus_bg = t.entry_focus_bg,
        placeholder = t.placeholder,
        modal_window_bg = t.modal_window_bg,
        modal_card_bg = t.modal_card_bg,
        toast_bg = t.toast_bg,
        toast_fg = t.toast_fg,
        toast_border = t.toast_border,
        accent = teal.hex,
        accent_hover = teal.hover_hex,
        accent_soft = teal.soft_bg,
        teal_hex = teal.hex,
        blue_hex = blue.hex,
        gold_hex = gold.hex,
        graphite_hex = graphite.hex,
    )
}

/// Generates dynamic theme + glass + accent + reduced-motion override CSS.
pub fn theme_css(cfg: &AppearanceConfig) -> String {
    theme_css_with_dark(cfg, cfg.is_dark())
}

/// Deterministic variant of [`theme_css`] for testing and explicit hour resolution.
pub fn theme_css_with_dark(cfg: &AppearanceConfig, is_dark: bool) -> String {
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
window.gulf-window,
window.settings-window {{
    color: {text_primary};
}}
.glass-root {{
    background-color: {outer_bg};
    border-color: {border};
}}
.sidebar-pane {{
    background-color: {outer_bg};
    border-right-color: {border};
}}
.app-title, .page-title, .section-title, .setting-title, .nav-label, .value-pill, .mono-label {{
    color: {text_primary};
}}
.page-subtitle, .section-subtitle, .setting-subtitle, .muted-label, .nav-section-header, .nav-empty-hint, .field-label {{
    color: {text_secondary};
}}
.section-card, .glass-card, .inner-card, expander.advanced-expander {{
    background-color: {card_bg};
    border-color: {border};
}}
.setting-row:hover, expander.advanced-expander > title:hover {{
    background-color: {hover_bg};
}}
expander.advanced-expander > title {{
    color: {text_primary};
}}
.row-divider {{
    background-color: {divider};
}}
button.nav-item {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.nav-item:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.nav-item.active {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
    color: {text_primary};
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
button.action-btn, button.pill-btn, dropdown > button {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.action-btn:hover, button.pill-btn:hover, dropdown > button:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.window-ctrl-btn,
button.window-close-btn {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
button.window-min-btn:hover,
button.window-max-btn:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: {text_primary};
}}
button.window-close-btn:hover {{
    background-color: rgba(220, 38, 38, 0.34);
    background-image: none;
    box-shadow: none;
    border-color: rgba(248, 113, 113, 0.55);
    color: #fee2e2;
}}
entry.sidebar-search, entry.field-entry, entry.gulf-entry {{
    background-color: {entry_bg};
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border-color: {border};
}}
entry.sidebar-search:focus-within, entry.field-entry:focus-within, entry.gulf-entry:focus-within {{
    background-color: {entry_focus_bg};
}}
entry.sidebar-search placeholder, entry.field-entry placeholder, entry.gulf-entry placeholder {{
    color: {placeholder};
}}
progressbar.usage-bar trough, scale trough {{
    background-color: rgba(255, 255, 255, 0.16);
}}
switch {{
    background-color: rgba(255, 255, 255, 0.22);
}}
button.danger-btn {{
    background-color: rgba(127, 29, 29, 0.52);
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
spinbutton {{
    background-color: rgba(15, 23, 42, 0.72);
    background-image: none;
    box-shadow: none;
    border-color: {border};
    color: {text_primary};
}}
spinbutton > text {{
    color: {text_primary};
}}
spinbutton > button {{
    background-color: rgba(255, 255, 255, 0.08);
    background-image: none;
    box-shadow: none;
    color: {text_primary};
    border-left-color: {border};
}}
spinbutton > button:hover {{
    background-color: rgba(255, 255, 255, 0.16);
    background-image: none;
    box-shadow: none;
}}
spinbutton > button:disabled {{
    background-color: rgba(255, 255, 255, 0.04);
    background-image: none;
    box-shadow: none;
    color: #94a3b8;
}}
window.modal-window {{
    background-color: {modal_window_bg};
    color: {text_primary};
}}
.modal-card {{
    background-color: {modal_card_bg};
    border-color: {border};
}}
.floating-toast {{
    background-color: {toast_bg};
    color: {toast_fg};
    border-color: {toast_border};
}}
.floating-toast-label {{
    color: {toast_fg};
}}
button.toast-action-btn {{
    background-color: rgba(15, 23, 42, 0.12);
    background-image: none;
    box-shadow: none;
    border-color: rgba(15, 23, 42, 0.20);
    color: {toast_fg};
}}
button.toast-action-btn:hover {{
    background-color: {accent_hex};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: #ffffff;
}}
scrollbar,
scrollbar.overlay-indicator,
scrollbar contents,
scrollbar trough {{
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
}}
scrollbar slider {{
    background-color: {SCROLLBAR_SLIDER_BG};
    background-image: none;
}}
scrollbar slider:hover {{
    background-color: {SCROLLBAR_SLIDER_HOVER_BG};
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
            placeholder = t.placeholder,
            modal_window_bg = t.modal_window_bg,
            modal_card_bg = t.modal_card_bg,
            toast_bg = t.toast_bg,
            toast_fg = t.toast_fg,
            toast_border = t.toast_border,
            accent_hex = accent.hex,
            accent_soft = accent.soft_bg,
            accent_border = accent.border_rgba,
        ));
    } else if is_tinted {
        css.push_str(&format!(
            r#"
.glass-root, .sidebar-pane {{
    background-color: {outer_bg};
}}
.section-card, .glass-card, .inner-card, expander.advanced-expander {{
    background-color: {card_bg};
}}
"#,
            outer_bg = TINTED_LIGHT.outer_bg,
            card_bg = TINTED_LIGHT.card_bg,
        ));
    }

    // Dynamic accent overrides across both light and midnight themes
    css.push_str(&format!(
        r#"
entry.sidebar-search:focus-within, entry.field-entry:focus-within, entry.gulf-entry:focus-within {{
    border-color: {accent_hex};
}}
button.nav-item.active {{
    background-color: {accent_soft};
    border-color: {accent_border};
}}
button.primary-btn, button.pill-btn.selected {{
    background-color: {accent_hex};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hex};
    color: #ffffff;
}}
button.primary-btn:hover {{
    background-color: {accent_hover};
    background-image: none;
    box-shadow: none;
    border-color: {accent_hover};
    color: #ffffff;
}}
switch:checked, scale highlight, progressbar.usage-bar progress {{
    background-color: {accent_hex};
}}
scale slider {{
    border-color: {accent_hex};
}}
.active-tag {{
    color: {accent_hex};
}}
"#,
        accent_hex = accent.hex,
        accent_hover = accent.hover_hex,
        accent_soft = accent.soft_bg,
        accent_border = accent.border_rgba,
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

/// Returns the combined base + theme stylesheet for the given appearance config.
pub fn full_css(cfg: &AppearanceConfig) -> String {
    let mut out = base_css();
    out.push('\n');
    out.push_str(&theme_css(cfg));
    out
}
