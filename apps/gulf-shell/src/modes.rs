use crate::ai_bar::AiBarOverlay;
use crate::companion::{CompanionMood, CompanionState};
use crate::config;
use crate::sysinfo;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::process::{Command, Stdio};

pub const ENTRY_MODE_TMP_PATH: &str = "/tmp/gulf-entry-mode";
pub const QUICK_NOTE_TMP_PATH: &str = "/tmp/gulf-quick-note";

fn default_mode_icon() -> String {
    "🌊".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryMode {
    pub id: String,
    pub name: String,
    #[serde(default = "default_mode_icon")]
    pub icon: String,
    #[serde(default)]
    pub apps: Vec<String>,
    #[serde(default)]
    pub dnd: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    #[serde(default)]
    pub focus_timer_mins: u32,
}

pub fn default_modes() -> Vec<EntryMode> {
    vec![
        EntryMode {
            id: "normal".to_string(),
            name: "Normal".to_string(),
            icon: "🌊".to_string(),
            apps: Vec::new(),
            dnd: false,
            brightness: None,
            focus_timer_mins: 0,
        },
        EntryMode {
            id: "work".to_string(),
            name: "Work Mode".to_string(),
            icon: "💼".to_string(),
            apps: vec!["brave-browser".to_string(), "foot".to_string()],
            dnd: true,
            brightness: None,
            focus_timer_mins: 25,
        },
        EntryMode {
            id: "chill".to_string(),
            name: "Chill Mode".to_string(),
            icon: "🌙".to_string(),
            apps: Vec::new(),
            dnd: true,
            brightness: Some(45),
            focus_timer_mins: 0,
        },
    ]
}

pub fn load_or_seed_modes() -> Vec<EntryMode> {
    let path = config::modes_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(modes) = serde_json::from_str::<Vec<EntryMode>>(&raw) {
            if !modes.is_empty() {
                sync_greeter_modes(&modes);
                return modes;
            }
        }
    }
    let seeded = default_modes();
    save_modes(&seeded);
    seeded
}

pub fn save_modes(modes: &[EntryMode]) {
    let path = config::modes_config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(modes) {
        let content = format!("{}\n", json);
        let _ = fs::write(&path, &content);
        config::sync_greeter_state_json("modes.json", &content);
    }
}

pub fn sync_greeter_modes(modes: &[EntryMode]) {
    if let Ok(json) = serde_json::to_string_pretty(modes) {
        config::sync_greeter_state_json("modes.json", &format!("{}\n", json));
    }
}

pub fn slugify_mode_id(name: &str, existing: &[EntryMode], skip_idx: Option<usize>) -> String {
    let mut base = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !base.is_empty() {
            base.push('-');
            prev_dash = true;
        }
    }
    let base = base.trim_matches('-').to_string();
    let base = if base.is_empty() {
        "mode".to_string()
    } else {
        base
    };

    let is_taken = |candidate: &str| {
        existing
            .iter()
            .enumerate()
            .any(|(i, m)| Some(i) != skip_idx && m.id.eq_ignore_ascii_case(candidate))
    };

    if !is_taken(&base) {
        return base;
    }

    for n in 2..=999 {
        let candidate = format!("{}-{}", base, n);
        if !is_taken(&candidate) {
            return candidate;
        }
    }
    format!("{}-custom", base)
}

/// Reads and consumes a greeter handoff temp file in `/tmp`.
/// Attempts `remove_file` first; if `/tmp`'s sticky bit prevents unlinking a file owned by `greetd`,
/// truncates the world-writable file in place (without `O_CREAT`) so it is never re-consumed.
pub fn consume_temp_file(path: &str) -> Option<String> {
    let content = fs::read_to_string(path).ok()?;
    if fs::remove_file(path).is_err() {
        let _ = OpenOptions::new().write(true).truncate(true).open(path);
    }
    if content.trim().is_empty() {
        None
    } else {
        Some(content)
    }
}

fn spawn_mode_app(cmd_str: &str) {
    let parts: Vec<&str> = cmd_str.split_whitespace().collect();
    let Some((&prog, args)) = parts.split_first() else {
        return;
    };

    let mut cmd = Command::new(prog);
    if prog == "brave-browser" && !args.iter().any(|a| a.starts_with("--ozone-platform")) {
        cmd.arg("--ozone-platform=wayland");
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
}

fn set_mako_dnd(enabled: bool) {
    let flag = if enabled { "-a" } else { "-r" };
    let _ = Command::new("makoctl")
        .args(["mode", flag, "do-not-disturb"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn apply_entry_mode(mode: &EntryMode, companion: &CompanionState, ai_bar: &AiBarOverlay) {
    for app_cmd in &mode.apps {
        let trimmed = app_cmd.trim();
        if !trimmed.is_empty() {
            spawn_mode_app(trimmed);
        }
    }

    set_mako_dnd(mode.dnd);

    if let Some(brightness) = mode.brightness {
        sysinfo::set_brightness((brightness.clamp(5, 100)) as f64);
    }

    if mode.focus_timer_mins > 0 {
        ai_bar.start_focus_timer_quiet(mode.focus_timer_mins, Some(mode.name.clone()));
    }

    let icon = if mode.icon.trim().is_empty() {
        "✦"
    } else {
        mode.icon.trim()
    };

    let welcome = if mode.focus_timer_mins > 0 {
        format!(
            "{} {} • {}m focus started!",
            icon, mode.name, mode.focus_timer_mins
        )
    } else if mode.dnd {
        format!("{} {} active • DND on", icon, mode.name)
    } else {
        format!("{} Welcome! {} ready", icon, mode.name)
    };

    companion.say_with_mood(&welcome, CompanionMood::Happy);
}
