use serde::Deserialize;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct NiriWindow {
    pub id: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub is_focused: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct KeyboardLayouts {
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub current_idx: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NiriSnapshot {
    pub windows: Vec<NiriWindow>,
    pub layouts: Option<KeyboardLayouts>,
}

pub fn query_windows() -> Vec<NiriWindow> {
    let output = match Command::new("niri").args(["msg", "-j", "windows"]).output() {
        Ok(out) if out.status.success() => out.stdout,
        _ => return Vec::new(),
    };
    serde_json::from_slice::<Vec<NiriWindow>>(&output).unwrap_or_default()
}

pub fn query_keyboard_layouts() -> Option<KeyboardLayouts> {
    let output = Command::new("niri")
        .args(["msg", "-j", "keyboard-layouts"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice::<KeyboardLayouts>(&output.stdout).ok()
}

pub fn query_snapshot() -> NiriSnapshot {
    NiriSnapshot {
        windows: query_windows(),
        layouts: query_keyboard_layouts(),
    }
}

pub fn short_layout_code(layouts: &KeyboardLayouts) -> (&'static str, String) {
    let full = layouts
        .names
        .get(layouts.current_idx)
        .cloned()
        .unwrap_or_else(|| "English (US)".to_string());
    let lower = full.to_ascii_lowercase();
    if lower.contains("arab") || lower.contains("ara") || full.contains("العربية") {
        ("AR", full)
    } else {
        ("EN", full)
    }
}

pub fn focus_window(id: u64) {
    let id_str = id.to_string();
    let _ = Command::new("niri")
        .args(["msg", "action", "focus-window", "--id", &id_str])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn switch_layout_next() {
    let _ = Command::new("niri")
        .args(["msg", "action", "switch-layout", "next"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn run_action(args: &[&str]) {
    let mut cmd = Command::new("niri");
    cmd.args(["msg", "action"]).args(args);
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Spawns a single lightweight background thread listening to `niri msg -j event-stream`
/// (zero polling when idle). Falls back to gentle polling only if event-stream is unavailable.
pub fn start_event_watcher<F>(on_snapshot: F)
where
    F: Fn(NiriSnapshot) + Send + 'static,
{
    thread::spawn(move || {
        // Send initial state immediately.
        on_snapshot(query_snapshot());

        loop {
            let child = Command::new("niri")
                .args(["msg", "-j", "event-stream"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            match child {
                Ok(mut child) => {
                    if let Some(stdout) = child.stdout.take() {
                        let reader = BufReader::new(stdout);
                        let mut last_emit = Instant::now() - Duration::from_secs(1);
                        for line in reader.lines().map_while(Result::ok) {
                            let relevant = line.contains("Window")
                                || line.contains("KeyboardLayout")
                                || line.contains("Workspace");
                            if relevant && last_emit.elapsed() >= Duration::from_millis(60) {
                                last_emit = Instant::now();
                                on_snapshot(query_snapshot());
                            }
                        }
                    }
                    let _ = child.wait();
                }
                Err(_) => {
                    // Fallback when Niri IPC is not yet ready or unavailable.
                    thread::sleep(Duration::from_secs(2));
                    on_snapshot(query_snapshot());
                    continue;
                }
            }

            thread::sleep(Duration::from_secs(1));
        }
    });
}
