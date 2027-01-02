use crate::state::{self, NiriPrefs};
use std::fs;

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

/// Renders `~/.config/niri/gulf-user.kdl` combining Layout, Touchpad, and Privacy rules.
///
/// CRITICAL: Niri does NOT merge `input { touchpad { ... } }` blocks across includes,
/// so `tap`, `dwt`, and `scroll-method "two-finger"` MUST always be preserved whenever
/// the touchpad block is emitted.
pub fn render_user_kdl(prefs: &NiriPrefs) -> String {
    let gaps = prefs.window_gaps.clamp(4, 24);
    let radius = prefs.corner_radius.clamp(0, 24);

    let accent_directive = match prefs.accent_preset.as_str() {
        "ocean-blue" => "active-gradient from=\"#0284c7\" to=\"#38bdf8\" angle=45",
        "sand-gold" => "active-gradient from=\"#d4af37\" to=\"#f59e0b\" angle=45",
        "graphite" => "active-color \"#64748b\"",
        _ => "active-gradient from=\"#10b981\" to=\"#d4af37\" angle=45",
    };

    let mut out = String::new();
    out.push_str("// Managed by Gulf Settings — edits here may be overwritten.\n\n");

    // Touchpad block (always preserves tap, dwt, and scroll-method "two-finger").
    out.push_str("input {\n");
    out.push_str("    touchpad {\n");
    out.push_str("        tap\n");
    out.push_str("        dwt\n");
    out.push_str("        scroll-method \"two-finger\"\n");
    if prefs.natural_scroll {
        out.push_str("        natural-scroll\n");
    }
    out.push_str("    }\n");
    out.push_str("}\n\n");

    // Layout block (gaps + active border/focus-ring accent).
    out.push_str("layout {\n");
    out.push_str(&format!("    gaps {}\n\n", gaps));
    out.push_str("    focus-ring {\n");
    out.push_str("        off\n");
    out.push_str("    }\n\n");
    out.push_str("    border {\n");
    out.push_str("        width 2\n");
    out.push_str(&format!("        {}\n", accent_directive));
    out.push_str("        inactive-color \"#ffffff22\"\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    // Global rounded corners rule.
    out.push_str("window-rule {\n");
    out.push_str(&format!("    geometry-corner-radius {}\n", radius));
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

    // Highlight actively screencast window with a clear red border.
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

/// Persists `~/.config/gulf-os/niri_prefs.json` and atomically writes
/// `~/.config/niri/gulf-user.kdl`.
pub fn save_and_write_niri_prefs(prefs: &NiriPrefs) -> Result<(), String> {
    state::save_niri_prefs_json(prefs)?;
    write_user_kdl_only(prefs)
}

/// Atomically writes `~/.config/niri/gulf-user.kdl` without rewriting JSON.
pub fn write_user_kdl_only(prefs: &NiriPrefs) -> Result<(), String> {
    let target = state::niri_user_kdl_path();
    let Some(parent) = target.parent() else {
        return Err("Invalid Niri config path.".to_string());
    };
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create {}: {}", parent.display(), e))?;

    let content = render_user_kdl(prefs);
    let tmp = parent.join(format!(".gulf-user.{}.tmp", std::process::id()));
    fs::write(&tmp, &content)
        .map_err(|e| format!("Could not write temporary KDL file: {}", e))?;
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not update {}: {}", target.display(), e)
    })
}
