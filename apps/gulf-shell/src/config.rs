use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const GREETER_STATE_DIR: &str = "/var/lib/gulf-os/greeter-state";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProvider {
    Gemini,
    Groq,
    Ollama,
}

impl AiProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            AiProvider::Gemini => "gemini",
            AiProvider::Groq => "groq",
            AiProvider::Ollama => "ollama",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            AiProvider::Gemini | AiProvider::Groq => "Gulf AI Online",
            AiProvider::Ollama => "Gulf AI Offline",
        }
    }

    pub fn is_online(self) -> bool {
        matches!(self, AiProvider::Gemini | AiProvider::Groq)
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "groq" => AiProvider::Groq,
            "ollama" | "local" | "offline" => AiProvider::Ollama,
            _ => AiProvider::Gemini,
        }
    }
}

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

impl AiConfig {
    pub fn active_provider(&self) -> AiProvider {
        AiProvider::parse(&self.provider)
    }

    pub fn set_provider(&mut self, provider: AiProvider) {
        self.provider = provider.as_str().to_string();
    }

    /// Preferred cloud fallback when Ollama is disabled on < 8 GB RAM machines.
    pub fn preferred_cloud_provider(&self) -> AiProvider {
        if self.gemini_api_key.trim().is_empty() && !self.groq_api_key.trim().is_empty() {
            AiProvider::Groq
        } else {
            AiProvider::Gemini
        }
    }
}

fn default_companion_name() -> String {
    "Noor".to_string()
}
fn default_visible() -> bool {
    true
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
    #[serde(default = "default_visible")]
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
            visible: default_visible(),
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

    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "Noor"
        } else {
            trimmed
        }
    }

    /// Dynamically constructs the AI system prompt from the companion's RPG persona.
    pub fn build_system_prompt(&self) -> String {
        let name = self.display_name();
        let role_desc = match self.education.trim().to_ascii_lowercase().as_str() {
            "developer" => {
                "You specialize in software engineering, Linux/Wayland systems, Rust, clean architecture, and practical debugging."
            }
            "business" => {
                "You specialize in business strategy, productivity, executive summaries, analysis, and polished workplace communication."
            }
            "translator" => {
                "You specialize in natural, accurate Arabic and English translation, localization, grammar, and cultural nuance."
            }
            _ => {
                "You are a knowledgeable, versatile everyday desktop assistant ready to help with research, writing, and quick answers."
            }
        };

        let tone_desc = match self.tone.trim().to_ascii_lowercase().as_str() {
            "concise" => "Keep answers brief, direct, and scannable with minimal filler.",
            "formal" => "Use a polite, structured, professional, and formal tone.",
            _ => "Use a warm, encouraging, friendly, and approachable tone.",
        };

        format!(
            "You are {}, the interactive desktop AI companion built into Gulf OS. {} {} Respond in the same language as the user (Arabic or English) unless explicitly asked to translate.",
            name, role_desc, tone_desc
        )
    }
}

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

/// Best-effort sync of non-sensitive display state to `/var/lib/gulf-os/greeter-state/<filename>`
/// (mode `0644`) so `gulf-greeter` can read it even after a full reboot. Errors are ignored gracefully.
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

/// Syncs non-sensitive companion display fields (appearance, name, education — no API keys).
pub fn sync_greeter_companion(cfg: &CompanionConfig) {
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        sync_greeter_state_json("companion.json", &format!("{}\n", json));
    }
}

/// Syncs privacy-safe metadata (`{"pending_tasks": <count>}` — count ONLY, never task text).
pub fn sync_greeter_meta(pending_tasks: usize) {
    let payload = format!("{{\"pending_tasks\": {}}}\n", pending_tasks);
    sync_greeter_state_json("meta.json", &payload);
}

pub fn ensure_default_configs() {
    let _ = load_ai_config();
    let comp = load_companion_config();
    sync_greeter_companion(&comp);
}

pub fn load_ai_config() -> AiConfig {
    let path = ai_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AiConfig>(&raw) {
            return cfg;
        }
    }
    let default = AiConfig::default();
    if !path.exists() {
        save_ai_config(&default);
    }
    default
}

pub fn save_ai_config(cfg: &AiConfig) {
    let path = ai_config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(&path, format!("{}\n", json));
    }
}

pub fn load_companion_config() -> CompanionConfig {
    let path = companion_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<CompanionConfig>(&raw) {
            return cfg;
        }
    }
    let default = CompanionConfig::default();
    if !path.exists() {
        save_companion_config(&default);
    }
    default
}

pub fn save_companion_config(cfg: &CompanionConfig) {
    let path = companion_config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let content = format!("{}\n", json);
        let _ = fs::write(&path, &content);
        sync_greeter_state_json("companion.json", &content);
    }
}

pub fn companion_config_mtime() -> Option<SystemTime> {
    fs::metadata(companion_config_path()).ok()?.modified().ok()
}

pub fn ai_config_mtime() -> Option<SystemTime> {
    fs::metadata(ai_config_path()).ok()?.modified().ok()
}

// ── Live Appearance Config (`~/.config/gulf-os/appearance.json`) ─────────────

fn default_glass_style() -> String {
    "clear".to_string()
}
fn default_theme_mode() -> String {
    "light".to_string()
}
fn default_accent_color() -> String {
    "teal".to_string()
}
fn default_dock_size() -> String {
    "normal".to_string()
}
fn default_clock_font() -> String {
    "Montserrat".to_string()
}

pub fn normalize_accent(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "blue" | "ocean-blue" => "blue",
        "gold" | "sand-gold" => "gold",
        "graphite" | "slate" => "graphite",
        _ => "teal",
    }
}

pub fn normalize_theme_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "midnight" | "dark" => "midnight",
        "auto" => "auto",
        _ => "light",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppearanceConfig {
    #[serde(default = "default_glass_style")]
    pub glass_style: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default)]
    pub wallpaper_path: Option<String>,
    #[serde(default = "default_dock_size")]
    pub dock_size: String,
    #[serde(default = "default_true")]
    pub show_widget_clock: bool,
    #[serde(default = "default_true")]
    pub show_widget_weather: bool,
    #[serde(default = "default_true")]
    pub show_widget_stats: bool,
    #[serde(default = "default_true")]
    pub show_widget_tasks: bool,
    #[serde(default = "default_true")]
    pub clock_24h: bool,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default = "default_clock_font", alias = "login_clock_font")]
    pub clock_font: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            glass_style: default_glass_style(),
            theme_mode: default_theme_mode(),
            accent_color: default_accent_color(),
            wallpaper_path: None,
            dock_size: default_dock_size(),
            show_widget_clock: true,
            show_widget_weather: true,
            show_widget_stats: true,
            show_widget_tasks: true,
            clock_24h: true,
            reduced_motion: false,
            clock_font: default_clock_font(),
        }
    }
}

pub fn appearance_config_path() -> PathBuf {
    config_dir().join("appearance.json")
}

pub fn load_appearance_config() -> AppearanceConfig {
    let path = appearance_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppearanceConfig>(&raw) {
            cfg.theme_mode = normalize_theme_mode(&cfg.theme_mode).to_string();
            cfg.accent_color = normalize_accent(&cfg.accent_color).to_string();
            cfg.glass_style = if cfg.glass_style.eq_ignore_ascii_case("tinted") {
                "tinted".to_string()
            } else {
                "clear".to_string()
            };
            cfg.dock_size = match cfg.dock_size.trim().to_ascii_lowercase().as_str() {
                "compact" => "compact".to_string(),
                "large" => "large".to_string(),
                _ => "normal".to_string(),
            };
            if cfg
                .wallpaper_path
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(false)
            {
                cfg.wallpaper_path = None;
            }
            return cfg;
        }
    }
    AppearanceConfig::default()
}

pub fn appearance_config_mtime() -> Option<SystemTime> {
    fs::metadata(appearance_config_path()).ok()?.modified().ok()
}
