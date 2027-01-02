//! Spotlight frosted-glass styles layered on top of `gulf_ui::base_css()`.
//!
//! Enforces Gulf UI Design System invariants:
//! - Zero CSS `opacity:` rules (translucency via `rgba(...)` only).
//! - Explicit `background-image: none; box-shadow: none;` on styled controls.

use gtk4::{gdk, CssProvider};
use gulf_ui::tokens::{MIDNIGHT_CLEAR, MIDNIGHT_TINTED, TINTED_LIGHT};
use gulf_ui::AppearanceConfig;
use std::cell::RefCell;

pub const LAUNCHER_CSS: &str = r#"
window.gulf-window.launcher-window {
    background-color: transparent;
    background-image: none;
}

.launcher-root {
    background-color: rgba(236, 243, 246, 0.72);
    border: 1px solid rgba(255, 255, 255, 0.62);
    border-radius: 20px;
}

.launcher-search-bar {
    padding: 14px 18px;
    background-color: transparent;
}

.launcher-search-icon {
    color: #475569;
}

entry.launcher-search-entry {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: none;
    padding: 2px 4px;
    min-height: 30px;
    font-size: 18px;
    font-weight: 500;
    color: #0f172a;
}

entry.launcher-search-entry:focus-within {
    background-color: transparent;
    border: none;
    box-shadow: none;
}

entry.launcher-search-entry placeholder {
    color: #64748b;
}

.launcher-section-label {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.7px;
    color: #475569;
    padding: 8px 18px 4px 18px;
}

button.launcher-row {
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    border: 1px solid transparent;
    border-radius: 12px;
    padding: 8px 12px;
    color: #0f172a;
}

button.launcher-row:hover {
    background-color: rgba(255, 255, 255, 0.68);
    background-image: none;
    box-shadow: none;
    border-color: rgba(255, 255, 255, 0.55);
}

button.launcher-row.selected {
    background-color: rgba(13, 148, 136, 0.14);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.44);
}

button.launcher-row.launcher-calc-row {
    background-color: rgba(255, 255, 255, 0.56);
    background-image: none;
    box-shadow: none;
    border-color: rgba(13, 148, 136, 0.44);
    padding: 11px 14px;
}

.launcher-row-title {
    font-size: 13.5px;
    font-weight: 600;
    color: #0f172a;
}

.launcher-calc-value {
    font-size: 20px;
    font-weight: 700;
    color: #0d9488;
}

.launcher-row-subtitle {
    font-size: 12px;
    font-weight: 500;
    color: #475569;
}

.launcher-category-pill {
    font-size: 10.5px;
    font-weight: 600;
    color: #475569;
    background-color: rgba(15, 23, 42, 0.06);
    border: 1px solid rgba(15, 23, 42, 0.08);
    border-radius: 999px;
    padding: 2px 8px;
}

.launcher-empty-label {
    font-size: 13px;
    font-weight: 500;
    color: #475569;
    padding: 20px 18px;
}

.launcher-footer {
    padding: 7px 18px;
    background-color: transparent;
}

.launcher-footer-hint {
    font-size: 11px;
    font-weight: 600;
    color: #64748b;
}
"#;

thread_local! {
    static LAUNCHER_THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
}

pub fn load_css() {
    gulf_ui::install_base_css();
    let provider = CssProvider::new();
    provider.load_from_string(LAUNCHER_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub fn build_launcher_override_css(cfg: &AppearanceConfig, is_dark: bool) -> String {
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
.launcher-root {{
    background-color: {outer_bg};
    border-color: {border};
}}
.launcher-search-icon, .launcher-section-label, .launcher-row-subtitle, .launcher-empty-label, .launcher-footer-hint {{
    color: {text_secondary};
}}
entry.launcher-search-entry {{
    color: {text_primary};
    background-color: transparent;
    background-image: none;
    box-shadow: none;
}}
entry.launcher-search-entry placeholder {{
    color: {placeholder};
}}
button.launcher-row {{
    background-color: transparent;
    background-image: none;
    box-shadow: none;
    color: {text_primary};
}}
button.launcher-row:hover {{
    background-color: {hover_bg};
    background-image: none;
    box-shadow: none;
    border-color: {border};
}}
button.launcher-row.launcher-calc-row {{
    background-color: {card_bg};
    background-image: none;
    box-shadow: none;
}}
.launcher-row-title {{
    color: {text_primary};
}}
.launcher-category-pill {{
    color: {text_secondary};
    background-color: rgba(255, 255, 255, 0.08);
    border-color: {border};
}}
"#,
            outer_bg = t.outer_bg,
            card_bg = t.card_bg,
            hover_bg = t.hover_bg,
            border = t.border,
            text_primary = t.text_primary,
            text_secondary = t.text_secondary,
            placeholder = t.placeholder,
        ));
    } else if is_tinted {
        css.push_str(&format!(
            r#"
.launcher-root {{
    background-color: {outer_bg};
}}
button.launcher-row.launcher-calc-row {{
    background-color: {card_bg};
}}
"#,
            outer_bg = TINTED_LIGHT.outer_bg,
            card_bg = TINTED_LIGHT.card_bg,
        ));
    }

    css.push_str(&format!(
        r#"
button.launcher-row.selected {{
    background-color: {accent_soft};
    background-image: none;
    box-shadow: none;
    border-color: {accent_border};
}}
button.launcher-row.launcher-calc-row {{
    border-color: {accent_border};
}}
.launcher-calc-value {{
    color: {accent_hex};
}}
"#,
        accent_hex = accent.hex,
        accent_soft = accent.soft_bg,
        accent_border = accent.border_rgba,
    ));

    css
}

pub fn apply_launcher_overrides(cfg: &AppearanceConfig) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let css = build_launcher_override_css(cfg, cfg.is_dark());
    LAUNCHER_THEME_PROVIDER.with(|slot| {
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
    apply_launcher_overrides(cfg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_enforces_no_opacity_and_no_white_button_bleed() {
        assert!(!LAUNCHER_CSS.contains("opacity:"));
        assert!(LAUNCHER_CSS.contains("background-image: none;"));
        assert!(LAUNCHER_CSS.contains("box-shadow: none;"));
        assert!(LAUNCHER_CSS.contains("border-radius: 20px;"));

        let cfg = AppearanceConfig {
            theme_mode: "midnight".to_string(),
            glass_style: "tinted".to_string(),
            accent_color: "gold".to_string(),
            ..AppearanceConfig::default()
        };
        let dark_css = build_launcher_override_css(&cfg, true);
        assert!(!dark_css.contains("opacity:"));
        assert!(dark_css.contains("rgba(18, 26, 36, 0.84)"));
        assert!(dark_css.contains("#d97706"));
    }
}
