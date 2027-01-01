use crate::config;
use crate::doctor::DoctorReport;
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static THREAD_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    #[serde(default)]
    pub role: String, // "user" | "assistant" | "system" | "doctor"
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub is_error: bool,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<DoctorReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatThread {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatStore {
    #[serde(default)]
    pub threads: Vec<ChatThread>,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn new_thread_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = THREAD_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("chat-{}-{}", millis, seq)
}

pub fn title_from_prompt(prompt: &str) -> String {
    let compact: String = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return "New Chat".to_string();
    }
    if compact.chars().count() > 42 {
        let short: String = compact.chars().take(42).collect();
        format!("{}…", short.trim_end())
    } else {
        compact
    }
}

pub fn format_relative_time(updated_at: u64) -> String {
    let now = now_unix_secs();
    if updated_at == 0 || updated_at > now {
        return "Just now".to_string();
    }
    let diff = now - updated_at;
    if diff < 60 {
        "Just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}

pub fn load_chats() -> ChatStore {
    let path = config::chats_config_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(mut store) = serde_json::from_str::<ChatStore>(&raw) {
            store
                .threads
                .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            return store;
        }
        // Fallback: support bare JSON array of threads if manually authored
        if let Ok(mut threads) = serde_json::from_str::<Vec<ChatThread>>(&raw) {
            threads.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
            return ChatStore { threads };
        }
    }
    ChatStore::default()
}

pub fn save_chats(store: &ChatStore) {
    let path = config::chats_config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let _ = fs::write(&path, format!("{}\n", json));
    }
}

impl ChatStore {
    pub fn upsert_thread(&mut self, mut thread: ChatThread) {
        thread.updated_at = now_unix_secs();
        if thread.title.trim().is_empty() {
            if let Some(first_user) = thread.messages.iter().find(|m| m.role == "user") {
                thread.title = title_from_prompt(&first_user.text);
            } else {
                thread.title = "New Chat".to_string();
            }
        }
        if let Some(pos) = self.threads.iter().position(|t| t.id == thread.id) {
            self.threads[pos] = thread;
        } else {
            self.threads.push(thread);
        }
        self.threads.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        // Keep storage tidy (cap at 100 most recent conversations)
        if self.threads.len() > 100 {
            self.threads.truncate(100);
        }
    }

    pub fn delete_thread(&mut self, id: &str) -> bool {
        let before = self.threads.len();
        self.threads.retain(|t| t.id != id);
        self.threads.len() != before
    }

    pub fn get_thread(&self, id: &str) -> Option<&ChatThread> {
        self.threads.iter().find(|t| t.id == id)
    }
}
