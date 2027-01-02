//! Lightweight launch-frequency persistence in `~/.local/share/gulf-os/launcher-freq.json`.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub type FreqMap = HashMap<String, u32>;

pub fn freq_file_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".local/share/gulf-os/launcher-freq.json")
}

pub fn load_frequencies() -> FreqMap {
    load_frequencies_from(&freq_file_path())
}

pub fn load_frequencies_from(path: &Path) -> FreqMap {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<FreqMap>(&raw).unwrap_or_default()
}

pub fn record_launch(key: &str) {
    record_launch_at(&freq_file_path(), key);
}

pub fn record_launch_at(path: &Path, key: &str) {
    let mut map = load_frequencies_from(path);
    let count = map.entry(key.to_string()).or_insert(0);
    *count = count.saturating_add(1);

    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(json) = serde_json::to_string_pretty(&map) else {
        return;
    };
    let tmp = parent.join(format!(".launcher-freq.{}.tmp", std::process::id()));
    if fs::write(&tmp, format!("{}\n", json)).is_ok() {
        if fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn loads_empty_when_missing_and_persists_increments() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-launcher-freq-{}", nonce));
        let path = dir.join("launcher-freq.json");

        assert!(load_frequencies_from(&path).is_empty());

        record_launch_at(&path, "app:brave-browser");
        record_launch_at(&path, "app:brave-browser");
        record_launch_at(&path, "settings:network");

        let loaded = load_frequencies_from(&path);
        assert_eq!(loaded.get("app:brave-browser"), Some(&2));
        assert_eq!(loaded.get("settings:network"), Some(&1));

        let _ = fs::remove_dir_all(&dir);
    }
}
