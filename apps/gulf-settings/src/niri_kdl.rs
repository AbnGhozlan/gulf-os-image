use crate::state::{self, NiriPrefs};
use std::fs;
use std::process::{Command, Stdio};
use std::thread;

const NIRI_ENTRYPOINT_CONTENT: &str = "\
// gulf-os-managed
// Gulf OS User Niri Entrypoint — includes system defaults + Gulf Settings overrides.
include \"/usr/share/gulf-os/niri/config.kdl\"
include optional=true \"gulf-user.kdl\"
";

/// Sanitizes an app-id substring into a safe regex token for Niri KDL `r#"..."#`.
fn sanitize_app_id_pattern(raw: &str) -> Option<String> {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    if filtered.is_empty() {
        return None;
    }
    Some(filtered.replace('.', "\\."))
}

/// Ensures `~/.config/niri/config.kdl` includes the system base config and
/// optional `gulf-user.kdl` overrides (safe upgrade for already-running sessions).
pub fn ensure_user_niri_entrypoint() {
    let entry = state::niri_entrypoint_path();
    let needs_write = match fs::read_to_string(&entry) {
        Err(_) => true,
        Ok(raw) => {
            raw.contains("gulf-os-managed")
                && !raw.contains("include optional=true \"gulf-user.kdl\"")
        }
    };
    if !needs_write {
        return;
    }
    let Some(parent) = entry.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = parent.join(format!(".config.{}.tmp", std::process::id()));
    if fs::write(&tmp, NIRI_ENTRYPOINT_CONTENT).is_ok() {
        if fs::rename(&tmp, &entry).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Maps an accent preset name to its crisp hex value.
pub fn accent_hex(preset: &str) -> &'static str {
    match state::normalize_accent(preset) {
        "blue" => "#2563eb",
        "gold" => "#d97706",
        "graphite" => "#475569",
        _ => "#0d9488",
    }
}

/// Renders `~/.config/niri/gulf-user.kdl` combining Keyboard, Touchpad, Layout,
/// Window Rules, and Screencast Privacy Shield.
///
/// CRITICAL:
/// - `touchpad` ALWAYS preserves `tap`, `dwt`, and `scroll-method "two-finger"`.
/// - `natural-scroll` is emitted as a bare flag ONLY when enabled (never `true`/`false`).
/// - `geometry-corner-radius` is emitted as a float (`12.0`) inside `window-rule`.
pub fn render_user_kdl(prefs: &NiriPrefs) -> String {
    let gaps = prefs.window_gaps.clamp(4, 24);
    let radius = prefs.corner_radius.clamp(0, 24) as f64;
    let active_hex = accent_hex(&prefs.accent_preset);

    let kb_layout = if prefs.keyboard_layout.trim() == "us" {
        "us"
    } else {
        "us,ara"
    };
    let kb_options = if prefs.keyboard_toggle.trim() == "grp:win_space_toggle" {
        "grp:win_space_toggle"
    } else {
        "grp:alt_shift_toggle"
    };

    let mut out = String::new();
    out.push_str("// Managed by Gulf Settings — edits here may be overwritten.\n\n");

    // Input block: keyboard + touchpad (always preserves two-finger scroll & tap-to-click).
    out.push_str("input {\n");
    out.push_str("    keyboard {\n");
    out.push_str("        xkb {\n");
    out.push_str(&format!("            layout \"{}\"\n", kb_layout));
    if kb_layout.contains(',') {
        out.push_str(&format!("            options \"{}\"\n", kb_options));
    }
    out.push_str("        }\n");
    out.push_str("    }\n\n");
    out.push_str("    touchpad {\n");
    out.push_str("        tap\n");
    out.push_str("        dwt\n");
    out.push_str("        scroll-method \"two-finger\"\n");
    if prefs.natural_scroll {
        out.push_str("        natural-scroll\n");
    }
    out.push_str("    }\n");
    out.push_str("}\n\n");

    // Layout block: gaps + active focus-ring color.
    out.push_str("layout {\n");
    out.push_str(&format!("    gaps {}\n\n", gaps));
    out.push_str("    focus-ring {\n");
    out.push_str(&format!("        active-color \"{}\"\n", active_hex));
    out.push_str("    }\n");
    out.push_str("}\n\n");

    // Global rounded corners rule (float value inside window-rule).
    out.push_str("window-rule {\n");
    out.push_str(&format!("    geometry-corner-radius {:.1}\n", radius));
    out.push_str("    clip-to-geometry true\n");
    out.push_str("}\n");

    // Screencast Privacy Shield: hide sensitive app windows & notifications.
    if prefs.hide_sensitive_apps_screencast {
        let patterns: Vec<String> = prefs
            .sensitive_app_ids
            .iter()
            .filter_map(|s| sanitize_app_id_pattern(s))
            .collect();
        if !patterns.is_empty() {
            out.push_str("\nwindow-rule {\n");
            out.push_str(&format!(
                "    match app-id=r#\"(?i)({})\"#\n",
                patterns.join("|")
            ));
            out.push_str("    block-out-from \"screencast\"\n");
            out.push_str("}\n");
        }
        out.push_str("\nlayer-rule {\n");
        out.push_str("    match namespace=\"^(notifications|mako)$\"\n");
        out.push_str("    block-out-from \"screencast\"\n");
        out.push_str("}\n");
    }

    // Highlight actively shared window with a crisp red frame.
    if prefs.red_border_on_share {
        out.push_str("\nwindow-rule {\n");
        out.push_str("    match is-window-cast-target=true\n");
        out.push_str("    focus-ring {\n");
        out.push_str("        active-color \"#ef4444\"\n");
        out.push_str("        inactive-color \"#991b1b\"\n");
        out.push_str("    }\n");
        out.push_str("    border {\n");
        out.push_str("        active-color \"#ef4444\"\n");
        out.push_str("        inactive-color \"#991b1b\"\n");
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    out
}

/// Triggers a live Niri config reload on a lightweight background thread.
pub fn reload_niri_live() {
    thread::spawn(|| {
        let _ = Command::new("niri")
            .args(["msg", "action", "load-config-file"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

/// Persists preferences JSON, updates user overrides atomically, and reloads Niri live.
pub fn save_and_write_niri_prefs(prefs: &NiriPrefs) -> Result<(), String> {
    state::save_niri_prefs_json(prefs)?;
    write_user_kdl_only(prefs)
}

/// Atomically writes window manager overrides without rewriting JSON and reloads Niri live.
pub fn write_user_kdl_only(prefs: &NiriPrefs) -> Result<(), String> {
    ensure_user_niri_entrypoint();

    let target = state::niri_user_kdl_path();
    let Some(parent) = target.parent() else {
        return Err("Could not prepare display configuration.".to_string());
    };
    fs::create_dir_all(parent).map_err(|_| "Could not prepare display configuration.".to_string())?;

    let content = render_user_kdl(prefs);
    let tmp = parent.join(format!(".gulf-user.{}.tmp", std::process::id()));
    fs::write(&tmp, &content).map_err(|_| "Could not save window manager settings.".to_string())?;
    fs::rename(&tmp, &target).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        "Could not apply window manager settings.".to_string()
    })?;

    reload_niri_live();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_niri_kdl_without_natural_scroll_bools() {
        let mut prefs = NiriPrefs::default();
        prefs.natural_scroll = false;
        prefs.window_gaps = 16;
        prefs.corner_radius = 14;
        prefs.accent_preset = "blue".to_string();
        prefs.keyboard_layout = "us,ara".to_string();
        prefs.keyboard_toggle = "grp:win_space_toggle".to_string();
        let kdl = render_user_kdl(&prefs);

        assert!(kdl.contains("scroll-method \"two-finger\""));
        assert!(kdl.contains("tap"));
        assert!(!kdl.contains("natural-scroll"));
        assert!(kdl.contains("layout \"us,ara\""));
        assert!(kdl.contains("options \"grp:win_space_toggle\""));
        assert!(kdl.contains("gaps 16"));
        assert!(kdl.contains("active-color \"#2563eb\""));
        assert!(kdl.contains("geometry-corner-radius 14.0"));
        assert!(kdl.contains("clip-to-geometry true"));

        prefs.natural_scroll = true;
        prefs.keyboard_layout = "us".to_string();
        let kdl2 = render_user_kdl(&prefs);
        assert!(kdl2.contains("        natural-scroll\n"));
        assert!(!kdl2.contains("natural-scroll true"));
        assert!(!kdl2.contains("natural-scroll false"));
        assert!(kdl2.contains("layout \"us\""));
        assert!(!kdl2.contains("options \"grp:"));
    }

    #[test]
    fn renders_privacy_shield_rules() {
        let mut prefs = NiriPrefs::default();
        prefs.hide_sensitive_apps_screencast = true;
        prefs.sensitive_app_ids = vec!["org.telegram.desktop".to_string(), "bitwarden".to_string()];
        let kdl = render_user_kdl(&prefs);
        assert!(kdl.contains("block-out-from \"screencast\""));
        assert!(kdl.contains("org\\.telegram\\.desktop|bitwarden"));
        assert!(kdl.contains("match namespace=\"^(notifications|mako)$\""));
    }
}
