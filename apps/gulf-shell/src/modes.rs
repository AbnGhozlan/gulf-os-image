use crate::ai_bar::AiBarOverlay;
use crate::companion::{CompanionMood, CompanionState};
use crate::config;
use crate::sysinfo;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::path::Path;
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

fn strip_mode_words(s: &str) -> String {
    let mut out = s.trim().to_lowercase();
    for prefix in [
        "activate mode ",
        "switch to mode ",
        "enable mode ",
        "start mode ",
        "enter mode ",
        "set mode ",
        "run mode ",
        "mode ",
        "تفعيل وضع ",
        "فعل وضع ",
        "شغل وضع ",
        "افتح وضع ",
        "ابدأ وضع ",
        "ابدا وضع ",
        "الوضع ",
        "وضع ",
    ] {
        if let Some(rest) = out.strip_prefix(prefix) {
            out = rest.trim().to_string();
            break;
        }
    }
    if let Some(rest) = out.strip_suffix(" mode") {
        out = rest.trim().to_string();
    }
    out
}

fn arabic_mode_aliases(candidate: &str) -> &'static [&'static str] {
    match candidate {
        "الشغل" | "شغل" | "العمل" | "عمل" => &["work", "الشغل", "العمل"],
        "الراحة" | "راحة" | "الاسترخاء" | "استرخاء" | "الهدوء" | "هدوء" | "الاستراحة" => {
            &["chill", "relax", "الراحة", "هدوء"]
        }
        "العادي" | "عادي" | "الطبيعي" | "طبيعي" | "الافتراضي" | "افتراضي" => {
            &["normal", "default", "عادي"]
        }
        "اللعب" | "لعب" | "الالعاب" | "الألعاب" | "العاب" | "ألعاب" | "قيمنق" => {
            &["gaming", "game", "لعب", "ألعاب"]
        }
        "الدراسة" | "دراسة" | "المذاكرة" | "مذاكرة" | "التركيز" | "تركيز" => {
            &["study", "focus", "دراسة", "تركيز"]
        }
        _ => &[],
    }
}

/// Matches English & Arabic mode activation commands against configured modes in `modes.json`
/// (e.g., `work mode`, `chill mode`, `normal mode`, `وضع الشغل`, `وضع الراحة`, `mode <name>`).
pub fn match_mode_command(raw: &str, modes: &[EntryMode]) -> Option<EntryMode> {
    let cleaned = raw.trim().trim_start_matches('/').trim();
    if cleaned.is_empty() || cleaned.contains('?') || cleaned.contains('؟') {
        return None;
    }
    if cleaned.split_whitespace().count() > 6 {
        return None;
    }

    let lower = cleaned.to_lowercase();
    let mut explicit = false;
    let mut working = lower.as_str();

    for prefix in [
        "activate mode ",
        "switch to mode ",
        "enable mode ",
        "start mode ",
        "enter mode ",
        "set mode ",
        "run mode ",
        "mode ",
        "تفعيل وضع ",
        "فعل وضع ",
        "شغل وضع ",
        "افتح وضع ",
        "ابدأ وضع ",
        "ابدا وضع ",
        "الوضع ",
        "وضع ",
    ] {
        if let Some(rest) = working.strip_prefix(prefix) {
            working = rest.trim();
            explicit = true;
            break;
        }
    }

    if !explicit {
        for soft_prefix in ["activate ", "switch to ", "enable ", "enter ", "تفعيل "] {
            if let Some(rest) = working.strip_prefix(soft_prefix) {
                working = rest.trim();
                break;
            }
        }
    }

    if let Some(rest) = working.strip_suffix(" mode") {
        working = rest.trim();
        explicit = true;
    }

    let candidate = working
        .trim_matches(|c: char| matches!(c, ':' | '-' | '"' | '\'' | '«' | '»'))
        .trim();

    if candidate.is_empty() {
        return None;
    }

    // If user didn't include an explicit mode trigger word, only match if the entire input
    // exactly equals a configured mode's full name that already contains "mode" or "وضع".
    if !explicit {
        for m in modes {
            let name_l = m.name.trim().to_lowercase();
            if name_l == lower && (name_l.contains("mode") || name_l.contains("وضع")) {
                return Some(m.clone());
            }
        }
        return None;
    }

    let slug_candidate = candidate.replace([' ', '_'], "-");

    // Pass 1: Exact match against mode id, full name, or normalized name
    for m in modes {
        let id_l = m.id.trim().to_lowercase();
        let name_l = m.name.trim().to_lowercase();
        let norm_name = strip_mode_words(&name_l);
        if id_l == candidate
            || id_l == slug_candidate
            || name_l == candidate
            || norm_name == candidate
        {
            return Some(m.clone());
        }
    }

    // Pass 2: Arabic alias mapping (e.g. وضع الشغل -> work, وضع الراحة -> chill)
    let aliases = arabic_mode_aliases(candidate);
    if !aliases.is_empty() {
        for m in modes {
            let id_l = m.id.trim().to_lowercase();
            let name_l = m.name.trim().to_lowercase();
            let norm_name = strip_mode_words(&name_l);
            if aliases
                .iter()
                .any(|a| id_l == *a || norm_name == *a || id_l.contains(a) || name_l.contains(a))
            {
                return Some(m.clone());
            }
        }
    }

    // Pass 3: Substring / prefix match for custom modes (e.g. `mode focus` -> `Deep Focus`)
    if candidate.chars().count() >= 3 {
        for m in modes {
            let id_l = m.id.trim().to_lowercase();
            let name_l = m.name.trim().to_lowercase();
            let norm_name = strip_mode_words(&name_l);
            if norm_name.contains(candidate)
                || id_l.contains(&slug_candidate)
                || name_l.contains(candidate)
            {
                return Some(m.clone());
            }
        }
    }

    None
}

fn is_app_running(prog: &str) -> bool {
    let base = Path::new(prog)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(prog)
        .trim()
        .to_ascii_lowercase();
    if base.is_empty() {
        return false;
    }

    // Handle wrapper binaries such as `brave-browser` -> process comm `brave`
    let short_alias = base.strip_suffix("-browser");
    let my_pid = std::process::id();

    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(pid_str) = fname.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == my_pid {
            continue;
        }

        let proc_dir = entry.path();
        if let Ok(comm) = fs::read_to_string(proc_dir.join("comm")) {
            let comm_l = comm.trim().to_ascii_lowercase();
            if comm_l == base || short_alias == Some(comm_l.as_str()) {
                return true;
            }
        }

        if let Ok(cmdline) = fs::read(proc_dir.join("cmdline")) {
            if let Some(first_arg) = cmdline.split(|&b| b == 0).next() {
                if !first_arg.is_empty() {
                    let arg0 = String::from_utf8_lossy(first_arg);
                    let arg0_base = Path::new(arg0.as_ref())
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(arg0.as_ref())
                        .trim()
                        .to_ascii_lowercase();
                    if arg0_base == base || short_alias == Some(arg0_base.as_str()) {
                        return true;
                    }
                }
            }
        }
    }

    false
}

fn spawn_mode_app(cmd_str: &str) -> bool {
    let parts: Vec<&str> = cmd_str.split_whitespace().collect();
    let Some((&prog, args)) = parts.split_first() else {
        return false;
    };

    if is_app_running(prog) {
        return false;
    }

    let mut cmd = Command::new(prog);
    if prog == "brave-browser" && !args.iter().any(|a| a.starts_with("--ozone-platform")) {
        cmd.arg("--ozone-platform=wayland");
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().is_ok()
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

pub fn apply_entry_mode(
    mode: &EntryMode,
    companion: &CompanionState,
    ai_bar: &AiBarOverlay,
) -> String {
    let mut launched_apps = 0usize;
    let mut already_running_apps = 0usize;
    for app_cmd in &mode.apps {
        let trimmed = app_cmd.trim();
        if !trimmed.is_empty() {
            if spawn_mode_app(trimmed) {
                launched_apps += 1;
            } else {
                already_running_apps += 1;
            }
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
        format!("{} {} active", icon, mode.name)
    };

    companion.say_with_mood(&welcome, CompanionMood::Happy);

    let mut details: Vec<String> = Vec::new();
    if launched_apps > 0 {
        details.push(format!(
            "launched {} {}",
            launched_apps,
            if launched_apps == 1 { "app" } else { "apps" }
        ));
    } else if already_running_apps > 0 {
        details.push("apps already running".to_string());
    }
    details.push(if mode.dnd {
        "DND on".to_string()
    } else {
        "DND off".to_string()
    });
    if let Some(b) = mode.brightness {
        details.push(format!("brightness {}%", b.clamp(5, 100)));
    }
    if mode.focus_timer_mins > 0 {
        details.push(format!("{}m focus timer", mode.focus_timer_mins));
    }

    format!(
        "✓ Activated {} {} ({})",
        icon,
        mode.name,
        details.join(" • ")
    )
}
