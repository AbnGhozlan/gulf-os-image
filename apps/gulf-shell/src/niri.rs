use serde::Deserialize;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const MINIMIZED_WORKSPACE_NAME: &str = "gulf-minimized";

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct NiriWindow {
    pub id: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<u64>,
    #[serde(default)]
    pub is_focused: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct NiriWorkspace {
    pub id: u64,
    #[serde(default)]
    pub idx: u8,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub is_active: bool,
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
    pub workspaces: Vec<NiriWorkspace>,
    pub layouts: Option<KeyboardLayouts>,
}

pub fn parse_windows_json(raw: &[u8]) -> Vec<NiriWindow> {
    serde_json::from_slice::<Vec<NiriWindow>>(raw).unwrap_or_default()
}

pub fn parse_workspaces_json(raw: &[u8]) -> Vec<NiriWorkspace> {
    serde_json::from_slice::<Vec<NiriWorkspace>>(raw).unwrap_or_default()
}

pub fn query_windows() -> Vec<NiriWindow> {
    let output = match Command::new("niri").args(["msg", "-j", "windows"]).output() {
        Ok(out) if out.status.success() => out.stdout,
        _ => return Vec::new(),
    };
    parse_windows_json(&output)
}

pub fn query_workspaces() -> Vec<NiriWorkspace> {
    let output = match Command::new("niri").args(["msg", "-j", "workspaces"]).output() {
        Ok(out) if out.status.success() => out.stdout,
        _ => return Vec::new(),
    };
    parse_workspaces_json(&output)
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
        workspaces: query_workspaces(),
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

fn run_action_reaped(args: Vec<String>) {
    thread::spawn(move || {
        let _ = Command::new("niri")
            .args(["msg", "action"])
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

pub fn focus_window(id: u64) {
    run_action_reaped(vec![
        "focus-window".to_string(),
        "--id".to_string(),
        id.to_string(),
    ]);
}

pub fn close_window(id: u64) {
    run_action_reaped(vec![
        "close-window".to_string(),
        "--id".to_string(),
        id.to_string(),
    ]);
}

pub fn minimize_window(id: u64) {
    run_action_reaped(vec![
        "move-window-to-workspace".to_string(),
        "--window-id".to_string(),
        id.to_string(),
        "--focus".to_string(),
        "false".to_string(),
        MINIMIZED_WORKSPACE_NAME.to_string(),
    ]);
}

pub fn restore_and_focus_window(id: u64, target_ws_ref: String) {
    thread::spawn(move || {
        let id_str = id.to_string();
        let _ = Command::new("niri")
            .args([
                "msg",
                "action",
                "move-window-to-workspace",
                "--window-id",
                &id_str,
                "--focus",
                "true",
                &target_ws_ref,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("niri")
            .args(["msg", "action", "focus-window", "--id", &id_str])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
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
    let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    run_action_reaped(owned);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_niri_windows_and_workspaces_json() {
        let windows_raw = br#"[
            {"id": 10, "title": "Brave", "app_id": "brave-browser", "workspace_id": 1, "is_focused": true},
            {"id": 11, "title": "Foot", "app_id": "foot", "workspace_id": 2, "is_focused": false}
        ]"#;
        let wins = parse_windows_json(windows_raw);
        assert_eq!(wins.len(), 2);
        assert_eq!(wins[0].id, 10);
        assert_eq!(wins[0].workspace_id, Some(1));
        assert!(wins[0].is_focused);
        assert_eq!(wins[1].app_id.as_deref(), Some("foot"));
        assert_eq!(wins[1].workspace_id, Some(2));
        assert!(!wins[1].is_focused);

        let workspaces_raw = br#"[
            {"id": 1, "idx": 1, "name": "main", "is_active": true, "is_focused": true},
            {"id": 2, "idx": 2, "name": "gulf-minimized", "is_active": false, "is_focused": false}
        ]"#;
        let wss = parse_workspaces_json(workspaces_raw);
        assert_eq!(wss.len(), 2);
        assert_eq!(wss[0].name.as_deref(), Some("main"));
        assert!(wss[0].is_active && wss[0].is_focused);
        assert_eq!(wss[1].name.as_deref(), Some(MINIMIZED_WORKSPACE_NAME));
        assert!(!wss[1].is_active);
    }
}
