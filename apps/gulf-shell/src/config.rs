use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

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

pub fn ensure_default_configs() {
    let _ = load_ai_config();
    let _ = load_companion_config();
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
        let _ = fs::write(&path, format!("{}\n", json));
    }
}

pub fn companion_config_mtime() -> Option<SystemTime> {
    fs::metadata(companion_config_path()).ok()?.modified().ok()
}
