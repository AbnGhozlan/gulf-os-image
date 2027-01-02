use gtk4::glib;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const GREETER_STATE_DIR: &str = "/var/lib/gulf-os/greeter-state";
pub const MIN_OFFLINE_AI_RAM_GB: f64 = 7.5;

static TOTAL_RAM_GB_CACHE: OnceLock<f64> = OnceLock::new();

pub fn total_ram_gb() -> f64 {
    *TOTAL_RAM_GB_CACHE.get_or_init(|| {
        let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
            return 0.0;
        };
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                if let Some(kb_str) = rest.split_whitespace().next() {
                    if let Ok(kb) = kb_str.parse::<f64>() {
                        return kb / (1024.0 * 1024.0);
                    }
                }
            }
        }
        0.0
    })
}

pub fn can_use_offline_ai() -> bool {
    total_ram_gb() >= MIN_OFFLINE_AI_RAM_GB
}

// ── Config Paths ─────────────────────────────────────────────────────────────

pub fn config_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config/gulf-os")
}

pub fn ai_config_path() -> PathBuf {
    config_dir().join("ai.json")
}

pub fn companion_config_path() -> PathBuf {
    config_dir().join("companion.json")
}

pub fn chats_config_path() -> PathBuf {
    config_dir().join("chats.json")
}

pub fn modes_config_path() -> PathBuf {
    config_dir().join("modes.json")
}

pub fn pinned_clipboard_path() -> PathBuf {
    config_dir().join("pinned_clipboard.json")
}

pub fn appearance_config_path() -> PathBuf {
    config_dir().join("appearance.json")
}

pub fn niri_prefs_path() -> PathBuf {
    config_dir().join("niri_prefs.json")
}

pub fn niri_user_kdl_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config/niri/gulf-user.kdl")
}

/// Best-effort sync of non-sensitive JSON to `/var/lib/gulf-os/greeter-state/<filename>`
/// with mode `0644` so `gulf-greeter` can display it before login.
pub fn sync_greeter_state_json(filename: &str, json: &str) {
    let dir = Path::new(GREETER_STATE_DIR);
    if !dir.exists() && fs::create_dir_all(dir).is_err() {
        return;
    }

    let target = dir.join(filename);
    let tmp = dir.join(format!(".{}.{}.tmp", filename, std::process::id()));

    if fs::write(&tmp, json).is_ok() {
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
        if fs::rename(&tmp, &target).is_ok() {
            return;
        }
        let _ = fs::remove_file(&tmp);
    }

    if fs::write(&target, json).is_ok() {
        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o644));
    }
}

fn write_json_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Could not create directory: {}", e))?;
    }
    fs::write(path, content).map_err(|e| format!("Could not write {}: {}", path.display(), e))
}

// ── AI Config (`~/.config/gulf-os/ai.json`) ─────────────────────────────────

fn default_provider() -> String {
    "gemini".to_string()
}
fn default_gemini_model() -> String {
    "gemini-2.5-flash".to_string()
}
fn default_groq_model() -> String {
    "llama-3.3-70b-versatile".to_string()
}
fn default_ollama_url() -> String {
    "http://127.0.0.1:11434".to_string()
}
fn default_ollama_model() -> String {
    "qwen2.5:3b".to_string()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AiConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub gemini_api_key: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default)]
    pub groq_api_key: String,
    #[serde(default = "default_groq_model")]
    pub groq_model: String,
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    #[serde(default = "default_true")]
    pub smart_clipboard_bubbles: bool,
    #[serde(default = "default_true")]
    pub ai_follow_along: bool,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            gemini_api_key: String::new(),
            gemini_model: default_gemini_model(),
            groq_api_key: String::new(),
            groq_model: default_groq_model(),
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
            smart_clipboard_bubbles: true,
            ai_follow_along: true,
        }
    }
}

pub fn load_ai_config() -> AiConfig {
    let path = ai_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AiConfig>(&raw) {
            return cfg;
        }
    }
    AiConfig::default()
}

pub fn save_ai_config(cfg: &AiConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize AI config: {}", e))?;
    write_json_file(&ai_config_path(), &format!("{}\n", json))
}

pub fn clear_chat_history() -> Result<usize, String> {
    let path = chats_config_path();
    let count = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| {
            v.get("threads")
                .and_then(|t| t.as_array())
                .map(|a| a.len())
        })
        .unwrap_or(0);
    write_json_file(&path, "{\n  \"threads\": []\n}\n")?;
    Ok(count)
}

// ── Companion Config (`~/.config/gulf-os/companion.json`) ────────────────────

fn default_companion_name() -> String {
    "Noor".to_string()
}
fn default_skin_tone() -> String {
    "warm".to_string()
}
fn default_hair_style() -> String {
    "modern".to_string()
}
fn default_hair_color() -> String {
    "#22303c".to_string()
}
fn default_outfit() -> String {
    "hoodie".to_string()
}
fn default_accessory() -> String {
    "none".to_string()
}
fn default_education() -> String {
    "developer".to_string()
}
fn default_tone() -> String {
    "friendly".to_string()
}
fn default_level() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompanionConfig {
    #[serde(default = "default_companion_name")]
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_skin_tone")]
    pub skin_tone: String,
    #[serde(default = "default_hair_style")]
    pub hair_style: String,
    #[serde(default = "default_hair_color")]
    pub hair_color: String,
    #[serde(default = "default_outfit")]
    pub outfit: String,
    #[serde(default = "default_accessory")]
    pub accessory: String,
    #[serde(default = "default_education")]
    pub education: String,
    #[serde(default = "default_tone")]
    pub tone: String,
    #[serde(default)]
    pub xp: u32,
    #[serde(default = "default_level")]
    pub level: u32,
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self {
            name: default_companion_name(),
            visible: true,
            skin_tone: default_skin_tone(),
            hair_style: default_hair_style(),
            hair_color: default_hair_color(),
            outfit: default_outfit(),
            accessory: default_accessory(),
            education: default_education(),
            tone: default_tone(),
            xp: 0,
            level: default_level(),
        }
    }
}

impl CompanionConfig {
    pub fn effective_level(&self) -> u32 {
        self.level.max((self.xp / 50) + 1)
    }

    pub fn xp_in_current_level(&self) -> u32 {
        self.xp % 50
    }

    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "Noor"
        } else {
            trimmed
        }
    }
}

pub fn load_companion_config() -> CompanionConfig {
    let path = companion_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<CompanionConfig>(&raw) {
            return cfg;
        }
    }
    CompanionConfig::default()
}

pub fn save_companion_config(cfg: &CompanionConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize companion config: {}", e))?;
    let content = format!("{}\n", json);
    write_json_file(&companion_config_path(), &content)?;
    sync_greeter_state_json("companion.json", &content);
    Ok(())
}

// ── Entry Modes (`~/.config/gulf-os/modes.json`) ─────────────────────────────

fn default_mode_icon() -> String {
    "🌊".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntryMode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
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
    let path = modes_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(modes) = serde_json::from_str::<Vec<EntryMode>>(&raw) {
            if !modes.is_empty() {
                return modes;
            }
        }
    }
    default_modes()
}

pub fn save_modes(modes: &[EntryMode]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(modes)
        .map_err(|e| format!("Failed to serialize modes: {}", e))?;
    let content = format!("{}\n", json);
    write_json_file(&modes_config_path(), &content)?;
    sync_greeter_state_json("modes.json", &content);
    Ok(())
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

// ── Pinned Clipboard (`~/.config/gulf-os/pinned_clipboard.json`) ─────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinnedSnippet {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub content: String,
}

impl PinnedSnippet {
    pub fn new(label: String, content: String) -> Self {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        Self {
            id: format!("pin-{}", ts),
            label,
            content,
        }
    }
}

pub fn load_pinned_clipboard() -> Vec<PinnedSnippet> {
    let path = pinned_clipboard_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    if let Ok(items) = serde_json::from_str::<Vec<PinnedSnippet>>(&raw) {
        return items;
    }
    // Support simple string array format if created externally.
    if let Ok(lines) = serde_json::from_str::<Vec<String>>(&raw) {
        return lines
            .into_iter()
            .enumerate()
            .map(|(i, content)| {
                let first_line = content.lines().next().unwrap_or("Snippet");
                let label: String = first_line.chars().take(36).collect();
                PinnedSnippet {
                    id: format!("pin-import-{}", i + 1),
                    label: if label.trim().is_empty() {
                        format!("Snippet {}", i + 1)
                    } else {
                        label
                    },
                    content,
                }
            })
            .collect();
    }
    Vec::new()
}

pub fn save_pinned_clipboard(items: &[PinnedSnippet]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(items)
        .map_err(|e| format!("Failed to serialize snippets: {}", e))?;
    write_json_file(&pinned_clipboard_path(), &format!("{}\n", json))
}

// ── Appearance Config (`~/.config/gulf-os/appearance.json`) ──────────────────

fn default_glass_style() -> String {
    "clear".to_string()
}
fn default_effects_level() -> String {
    "smooth".to_string()
}
fn default_theme_mode() -> String {
    "light".to_string()
}
fn default_login_clock_font() -> String {
    "Montserrat".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppearanceConfig {
    #[serde(default = "default_glass_style")]
    pub glass_style: String,
    #[serde(default = "default_effects_level")]
    pub effects_level: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default)]
    pub wallpaper_path: String,
    #[serde(default = "default_login_clock_font")]
    pub login_clock_font: String,
    #[serde(default)]
    pub eye_break_reminder: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            glass_style: default_glass_style(),
            effects_level: default_effects_level(),
            theme_mode: default_theme_mode(),
            wallpaper_path: String::new(),
            login_clock_font: default_login_clock_font(),
            eye_break_reminder: false,
        }
    }
}

pub fn load_appearance_config() -> AppearanceConfig {
    let path = appearance_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppearanceConfig>(&raw) {
            return cfg;
        }
    }
    AppearanceConfig::default()
}

pub fn save_appearance_config(cfg: &AppearanceConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize appearance config: {}", e))?;
    let content = format!("{}\n", json);
    write_json_file(&appearance_config_path(), &content)?;
    sync_greeter_state_json("appearance.json", &content);
    Ok(())
}

// ── Niri Layout & Privacy Prefs (`~/.config/gulf-os/niri_prefs.json`) ────────

fn default_window_gaps() -> u32 {
    12
}
fn default_corner_radius() -> u32 {
    12
}
fn default_accent_preset() -> String {
    "gulf-teal".to_string()
}
pub fn default_sensitive_app_ids() -> Vec<String> {
    vec![
        "1password",
        "bitwarden",
        "keepassxc",
        "org.keepassxc.KeePassXC",
        "org.telegram.desktop",
        "signal",
        "whatsapp",
        "element",
        "com.discordapp.Discord",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NiriPrefs {
    #[serde(default = "default_window_gaps")]
    pub window_gaps: u32,
    #[serde(default = "default_corner_radius")]
    pub corner_radius: u32,
    #[serde(default = "default_accent_preset")]
    pub accent_preset: String,
    #[serde(default)]
    pub natural_scroll: bool,
    #[serde(default)]
    pub hide_sensitive_apps_screencast: bool,
    #[serde(default = "default_sensitive_app_ids")]
    pub sensitive_app_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub red_border_on_share: bool,
}

impl Default for NiriPrefs {
    fn default() -> Self {
        Self {
            window_gaps: default_window_gaps(),
            corner_radius: default_corner_radius(),
            accent_preset: default_accent_preset(),
            natural_scroll: false,
            hide_sensitive_apps_screencast: false,
            sensitive_app_ids: default_sensitive_app_ids(),
            red_border_on_share: true,
        }
    }
}

pub fn load_niri_prefs() -> NiriPrefs {
    let path = niri_prefs_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut prefs) = serde_json::from_str::<NiriPrefs>(&raw) {
            prefs.window_gaps = prefs.window_gaps.clamp(4, 24);
            prefs.corner_radius = prefs.corner_radius.clamp(0, 24);
            return prefs;
        }
    }
    NiriPrefs::default()
}

pub fn save_niri_prefs_json(prefs: &NiriPrefs) -> Result<(), String> {
    let mut normalized = prefs.clone();
    normalized.window_gaps = normalized.window_gaps.clamp(4, 24);
    normalized.corner_radius = normalized.corner_radius.clamp(0, 24);
    let json = serde_json::to_string_pretty(&normalized)
        .map_err(|e| format!("Failed to serialize Niri preferences: {}", e))?;
    write_json_file(&niri_prefs_path(), &format!("{}\n", json))
}

// ── Gulf Profile Backup (`~/Gulf-OS-Profile-Backup.json`) ────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GulfProfileBackup {
    pub format_version: u32,
    pub exported_at_unix: u64,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modes: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_clipboard: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub niri_prefs: Option<serde_json::Value>,
}

fn read_optional_json(path: &Path) -> Option<serde_json::Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<serde_json::Value>(&raw).ok()
}

pub fn export_profile_backup() -> Result<PathBuf, String> {
    let exported_at_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Intentionally excludes ai.json so API keys are never exported.
    let backup = GulfProfileBackup {
        format_version: 1,
        exported_at_unix,
        note: "Gulf OS portable profile backup (ai.json API keys excluded)".to_string(),
        companion: read_optional_json(&companion_config_path()),
        modes: read_optional_json(&modes_config_path()),
        pinned_clipboard: read_optional_json(&pinned_clipboard_path()),
        appearance: read_optional_json(&appearance_config_path()),
        niri_prefs: read_optional_json(&niri_prefs_path()),
    };

    let json = serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Failed to serialize profile backup: {}", e))?;

    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let dest = PathBuf::from(home).join("Gulf-OS-Profile-Backup.json");
    fs::write(&dest, format!("{}\n", json))
        .map_err(|e| format!("Could not write {}: {}", dest.display(), e))?;
    Ok(dest)
}

pub fn import_profile_backup(
    path: &Path,
) -> Result<(usize, Option<AppearanceConfig>, Option<NiriPrefs>), String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {}", path.display(), e))?;
    let backup = serde_json::from_str::<GulfProfileBackup>(&raw)
        .map_err(|e| format!("Invalid backup file format: {}", e))?;

    let mut restored = 0usize;
    let mut restored_appearance: Option<AppearanceConfig> = None;
    let mut restored_niri: Option<NiriPrefs> = None;

    if let Some(val) = backup.companion {
        let json = serde_json::to_string_pretty(&val)
            .map_err(|e| format!("Invalid companion data: {}", e))?;
        let content = format!("{}\n", json);
        write_json_file(&companion_config_path(), &content)?;
        sync_greeter_state_json("companion.json", &content);
        restored += 1;
    }

    if let Some(val) = backup.modes {
        let json =
            serde_json::to_string_pretty(&val).map_err(|e| format!("Invalid modes data: {}", e))?;
        let content = format!("{}\n", json);
        write_json_file(&modes_config_path(), &content)?;
        sync_greeter_state_json("modes.json", &content);
        restored += 1;
    }

    if let Some(val) = backup.pinned_clipboard {
        let json = serde_json::to_string_pretty(&val)
            .map_err(|e| format!("Invalid clipboard data: {}", e))?;
        write_json_file(&pinned_clipboard_path(), &format!("{}\n", json))?;
        restored += 1;
    }

    if let Some(val) = backup.appearance {
        let cfg = serde_json::from_value::<AppearanceConfig>(val)
            .map_err(|e| format!("Invalid appearance data: {}", e))?;
        save_appearance_config(&cfg)?;
        restored_appearance = Some(cfg);
        restored += 1;
    }

    if let Some(val) = backup.niri_prefs {
        let mut prefs = serde_json::from_value::<NiriPrefs>(val)
            .map_err(|e| format!("Invalid Niri preferences data: {}", e))?;
        prefs.window_gaps = prefs.window_gaps.clamp(4, 24);
        prefs.corner_radius = prefs.corner_radius.clamp(0, 24);
        save_niri_prefs_json(&prefs)?;
        restored_niri = Some(prefs);
        restored += 1;
    }

    if restored == 0 {
        return Err("Backup file did not contain any recognized Gulf OS settings.".to_string());
    }

    Ok((restored, restored_appearance, restored_niri))
}

// ── System & Thread Helpers (NO tokio runtime) ───────────────────────────────

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("wl-copy not available: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to wl-copy: {}", e))?;
    }
    // Wait briefly so clipboard transfer completes cleanly.
    let status = child
        .wait()
        .map_err(|e| format!("wl-copy failed: {}", e))?;
    if status.success() {
        Ok(())
    } else {
        Err("wl-copy exited with an error.".to_string())
    }
}

pub fn spawn_detached(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not launch {}: {}", program, e))
}

/// Runs blocking work on a lightweight `std::thread` and delivers the result back on
/// the GTK main thread via `mpsc::channel` + `glib::timeout_add_local`. Zero `tokio`.
pub fn spawn_bg<T, F, C>(work: F, on_done: C)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    C: FnOnce(T) + 'static,
{
    let (tx, rx) = mpsc::channel::<T>();
    thread::spawn(move || {
        let _ = tx.send(work());
    });

    let mut callback = Some(on_done);
    glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
        Ok(value) => {
            if let Some(cb) = callback.take() {
                cb(value);
            }
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}
