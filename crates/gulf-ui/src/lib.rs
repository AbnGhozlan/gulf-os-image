//! `gulf-ui` — Shared lightweight Rust + GTK4 frosted-glass design system for Gulf OS.
//!
//! Zero `tokio` runtime: uses pure GTK4/glib timers and standard library primitives.

pub mod css;
pub mod theme;
pub mod toast;
pub mod tokens;
pub mod widgets;

pub use css::{base_css, full_css, theme_css, theme_css_with_dark};
pub use theme::{
    appearance_config_path, apply_appearance, config_dir, install_base_css, load_appearance,
    load_appearance_from, normalize_accent, normalize_dock_size, normalize_glass_style,
    normalize_theme_mode, save_appearance, save_appearance_to, watch_appearance, AppearanceConfig,
};
pub use toast::ToastController;
pub use tokens::{AccentPreset, AccentTokens, GlassSurfaceTokens, SurfaceMode};
pub use widgets::{
    advanced_expander, attach_window_resize_handles, close_button, divider, glass_card,
    hit_test_resize_edge, page_header, page_scroll, pastel_icon_badge, resize_cursor_name,
    set_css_flag, setting_row, setting_row_stacked, sidebar_nav_button, window_controls,
    RESIZE_CORNER_PX, RESIZE_EDGE_PX,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn appearance_config_defaults_match_contract() {
        let cfg = AppearanceConfig::default();
        assert_eq!(cfg.glass_style, "clear");
        assert_eq!(cfg.theme_mode, "light");
        assert_eq!(cfg.accent_color, "teal");
        assert_eq!(cfg.wallpaper_path, None);
        assert_eq!(cfg.dock_size, "normal");
        assert!(cfg.show_widget_clock);
        assert!(cfg.show_widget_weather);
        assert!(cfg.show_widget_stats);
        assert!(cfg.show_widget_tasks);
        assert!(cfg.clock_24h);
        assert!(!cfg.reduced_motion);
        assert_eq!(cfg.clock_font, "Montserrat");
        assert!(!cfg.eye_break_reminder);
    }

    #[test]
    fn deserializes_empty_and_legacy_json() {
        let empty: AppearanceConfig = serde_json::from_str("{}").expect("empty JSON");
        assert_eq!(empty, AppearanceConfig::default());

        let legacy_raw = r#"{
            "theme_mode": "dark",
            "accent_color": "ocean-blue",
            "glass_style": "TINTED",
            "wallpaper_path": "   ",
            "dock_size": "Compact",
            "login_clock_font": "Inter"
        }"#;
        let mut legacy: AppearanceConfig =
            serde_json::from_str(legacy_raw).expect("legacy JSON");
        legacy.normalize();

        assert_eq!(legacy.theme_mode, "midnight");
        assert_eq!(legacy.accent_color, "blue");
        assert_eq!(legacy.glass_style, "tinted");
        assert_eq!(legacy.wallpaper_path, None);
        assert_eq!(legacy.dock_size, "compact");
        assert_eq!(legacy.clock_font, "Inter");
        assert!(legacy.show_widget_clock);
        assert!(legacy.clock_24h);
    }

    #[test]
    fn save_and_reload_roundtrip_temp_file() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-ui-test-{}", nonce));
        let path = dir.join("appearance.json");

        let mut cfg = AppearanceConfig::default();
        cfg.theme_mode = "midnight".to_string();
        cfg.glass_style = "tinted".to_string();
        cfg.accent_color = "gold".to_string();
        cfg.wallpaper_path = Some("/usr/share/backgrounds/gulf-os/wallpaper.png".to_string());
        cfg.reduced_motion = true;

        save_appearance_to(&path, &cfg).expect("save temp appearance");
        let loaded = load_appearance_from(&path);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_theme_mode_hour_boundaries() {
        let mut cfg = AppearanceConfig::default();
        cfg.theme_mode = "auto".to_string();

        assert!(!cfg.is_dark_at_hour(6));
        assert!(!cfg.is_dark_at_hour(12));
        assert!(!cfg.is_dark_at_hour(18));
        assert!(cfg.is_dark_at_hour(19));
        assert!(cfg.is_dark_at_hour(23));
        assert!(cfg.is_dark_at_hour(0));
        assert!(cfg.is_dark_at_hour(5));

        assert_eq!(cfg.surface_mode_at_hour(12), SurfaceMode::Clear);
        assert_eq!(cfg.surface_mode_at_hour(22), SurfaceMode::Midnight);
        cfg.glass_style = "tinted".to_string();
        assert_eq!(cfg.surface_mode_at_hour(12), SurfaceMode::Tinted);
        assert_eq!(cfg.surface_mode_at_hour(22), SurfaceMode::MidnightTinted);
    }

    #[test]
    fn base_and_theme_css_enforce_design_system_invariants() {
        let base = base_css();
        assert!(base.contains("Montserrat"));
        assert!(base.contains("IBM Plex Sans Arabic"));
        assert!(base.contains("rgba(236, 243, 246, 0.62)"));
        assert!(base.contains("rgba(255, 255, 255, 0.50)"));
        assert!(base.contains("min-width: 4px;"));
        assert!(base.contains("background-image: none;"));
        assert!(base.contains("box-shadow: none;"));
        assert!(!base.contains("opacity:"));

        let modes = [
            ("clear", "light", false, "rgba(236, 243, 246, 0.62)"),
            ("tinted", "light", false, "rgba(236, 243, 246, 0.80)"),
            ("clear", "midnight", true, "rgba(18, 26, 36, 0.68)"),
            ("tinted", "midnight", true, "rgba(18, 26, 36, 0.84)"),
        ];

        for (glass, mode, is_dark, expected_bg) in modes {
            for accent in AccentPreset::ALL {
                let mut cfg = AppearanceConfig::default();
                cfg.glass_style = glass.to_string();
                cfg.theme_mode = mode.to_string();
                cfg.accent_color = accent.as_str().to_string();
                cfg.reduced_motion = true;

                let full = format!("{}\n{}", base, theme_css_with_dark(&cfg, is_dark));
                assert!(
                    full.contains(expected_bg),
                    "missing {} for {}/{}",
                    expected_bg,
                    glass,
                    mode
                );
                assert!(
                    full.contains(accent.tokens().hex),
                    "missing accent {} for {}/{}",
                    accent.tokens().hex,
                    glass,
                    mode
                );
                assert!(full.contains("transition-duration: 0ms;"));
                assert!(
                    !full.contains("opacity:"),
                    "forbidden opacity rule found in {}/{}/{}",
                    glass,
                    mode,
                    accent.as_str()
                );
            }
        }
    }

    #[test]
    fn resize_edge_hit_testing_and_cursor_mapping() {
        use gtk4::gdk::SurfaceEdge;

        let (w, h) = (1000.0, 600.0);

        // Corners (within 14px zone take precedence over edges)
        assert_eq!(hit_test_resize_edge(0.0, 0.0, w, h), Some(SurfaceEdge::NorthWest));
        assert_eq!(hit_test_resize_edge(12.0, 12.0, w, h), Some(SurfaceEdge::NorthWest));
        assert_eq!(hit_test_resize_edge(990.0, 10.0, w, h), Some(SurfaceEdge::NorthEast));
        assert_eq!(hit_test_resize_edge(10.0, 590.0, w, h), Some(SurfaceEdge::SouthWest));
        assert_eq!(hit_test_resize_edge(995.0, 595.0, w, h), Some(SurfaceEdge::SouthEast));

        // Edges (within 8px zone)
        assert_eq!(hit_test_resize_edge(6.0, 300.0, w, h), Some(SurfaceEdge::West));
        assert_eq!(hit_test_resize_edge(994.0, 300.0, w, h), Some(SurfaceEdge::East));
        assert_eq!(hit_test_resize_edge(500.0, 5.0, w, h), Some(SurfaceEdge::North));
        assert_eq!(hit_test_resize_edge(500.0, 595.0, w, h), Some(SurfaceEdge::South));

        // Boundary outside 8px edge zone but inside 14px away from corner
        assert_eq!(hit_test_resize_edge(12.0, 300.0, w, h), None);
        assert_eq!(hit_test_resize_edge(500.0, 300.0, w, h), None);

        // Out-of-bounds and zero-size windows
        assert_eq!(hit_test_resize_edge(-1.0, 100.0, w, h), None);
        assert_eq!(hit_test_resize_edge(1001.0, 100.0, w, h), None);
        assert_eq!(hit_test_resize_edge(0.0, 0.0, 0.0, 0.0), None);

        // Cursor names
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::West)), "ew-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::East)), "ew-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::North)), "ns-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::South)), "ns-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::NorthWest)), "nwse-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::SouthEast)), "nwse-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::NorthEast)), "nesw-resize");
        assert_eq!(resize_cursor_name(Some(SurfaceEdge::SouthWest)), "nesw-resize");
        assert_eq!(resize_cursor_name(None), "default");
    }
}
