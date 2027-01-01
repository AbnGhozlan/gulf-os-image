use crate::sysinfo::{self, NetKind};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HealthLevel {
    Ok,
    Warn,
    Alert,
}

impl HealthLevel {
    pub fn css_class(self) -> &'static str {
        match self {
            HealthLevel::Ok => "doctor-status-ok",
            HealthLevel::Warn => "doctor-status-warn",
            HealthLevel::Alert => "doctor-status-alert",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HealthLevel::Ok => "Healthy",
            HealthLevel::Warn => "Warning",
            HealthLevel::Alert => "Issue",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopProcess {
    pub pid: u32,
    pub name: String,
    pub rss_mb: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub ram_percent: u32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub ram_level: HealthLevel,
    #[serde(default)]
    pub top_processes: Vec<TopProcess>,
    pub pipewire_state: String,
    pub wireplumber_state: String,
    pub audio_summary: String,
    pub audio_level: HealthLevel,
    pub network_iface_summary: String,
    pub nmcli_state: String,
    pub network_level: HealthLevel,
}

impl DoctorReport {
    pub fn overall_level(&self) -> HealthLevel {
        let levels = [self.ram_level, self.audio_level, self.network_level];
        if levels.contains(&HealthLevel::Alert) {
            HealthLevel::Alert
        } else if levels.contains(&HealthLevel::Warn) {
            HealthLevel::Warn
        } else {
            HealthLevel::Ok
        }
    }

    pub fn top_processes_line(&self) -> String {
        if self.top_processes.is_empty() {
            return "Top processes: unavailable".to_string();
        }
        let items: Vec<String> = self
            .top_processes
            .iter()
            .map(|p| format!("{} ({} MB)", p.name, p.rss_mb))
            .collect();
        format!("Top RAM: {}", items.join(" • "))
    }

    pub fn summary_text(&self) -> String {
        format!(
            "Gulf OS Doctor ({})\nRAM: {}% ({} / {} MB) — {}\nAudio: PipeWire {}, WirePlumber {} ({})\nNetwork: {} (NM: {})",
            self.overall_level().label(),
            self.ram_percent,
            self.ram_used_mb,
            self.ram_total_mb,
            self.top_processes_line(),
            self.pipewire_state,
            self.wireplumber_state,
            self.audio_summary,
            self.network_iface_summary,
            self.nmcli_state,
        )
    }
}

/// Detects English & Arabic diagnostic phrases for Gulf OS Doctor before calling an LLM.
pub fn is_doctor_query(raw: &str) -> bool {
    let cleaned = raw.trim().trim_start_matches('/').trim();
    if cleaned.is_empty() {
        return false;
    }
    let word_count = cleaned.split_whitespace().count();
    if word_count > 12 {
        return false;
    }

    let lower = cleaned.to_lowercase();

    const EXACT_OR_PHRASE_TRIGGERS: &[&str] = &[
        "doctor",
        "gulf doctor",
        "gulf os doctor",
        "system doctor",
        "check system",
        "system check",
        "system health",
        "health check",
        "check health",
        "diagnose",
        "diagnostics",
        "ram high",
        "high ram",
        "memory high",
        "high memory",
        "eating ram",
        "using ram",
        "no sound",
        "no audio",
        "audio broken",
        "sound broken",
        "audio not working",
        "sound not working",
        "fix audio",
        "fix sound",
        "wifi issue",
        "wi-fi issue",
        "wifi broken",
        "wifi not working",
        "no wifi",
        "no internet",
        "network issue",
        "network broken",
        "fix wifi",
        "fix network",
        // Arabic triggers
        "فحص النظام",
        "فحص الجهاز",
        "تشخيص النظام",
        "تشخيص",
        "صحة النظام",
        "دكتور",
        "الدكتور",
        "الصوت مش شغال",
        "الصوت لا يعمل",
        "مافي صوت",
        "ما في صوت",
        "مفيش صوت",
        "لا يوجد صوت",
        "مشكلة الصوت",
        "مشكله الصوت",
        "الصوت واقف",
        "الصوت مقطوع",
        "ايه اللي واكل الرام",
        "إيه اللي واكل الرام",
        "ايش واكل الرام",
        "ايه واكل الرام",
        "الرام عالي",
        "الرام مليان",
        "الرام ممتلئ",
        "الذاكرة ممتلئة",
        "الذاكره ممتلئه",
        "مشكلة الواي فاي",
        "الواي فاي مش شغال",
        "مشكلة النت",
        "النت مش شغال",
        "مشكلة الشبكة",
        "مشكله الشبكه",
        "مافي نت",
        "مفيش نت",
    ];

    if EXACT_OR_PHRASE_TRIGGERS
        .iter()
        .any(|phrase| lower == *phrase || lower.contains(phrase))
    {
        return true;
    }

    false
}

fn read_top_ram_processes(limit: usize) -> Vec<TopProcess> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };

    let mut procs: Vec<(u64, u32, String)> = Vec::new();

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(pid_str) = fname.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };

        let status_path = entry.path().join("status");
        let Ok(status) = fs::read_to_string(&status_path) else {
            continue;
        };

        let mut name: Option<String> = None;
        let mut rss_kb: u64 = 0;

        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Name:") {
                name = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("VmRSS:") {
                if let Some(kb) = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    rss_kb = kb;
                }
                break;
            }
        }

        if rss_kb > 0 {
            if let Some(proc_name) = name {
                procs.push((rss_kb, pid, proc_name));
            }
        }
    }

    procs.sort_by(|a, b| b.0.cmp(&a.0));
    procs
        .into_iter()
        .take(limit)
        .map(|(rss_kb, pid, name)| TopProcess {
            pid,
            name,
            rss_mb: (rss_kb + 512) / 1024,
        })
        .collect()
}

fn check_audio() -> (String, String, String, HealthLevel) {
    let (pw_state, wp_state) = match Command::new("systemctl")
        .args(["--user", "is-active", "pipewire", "wireplumber"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut lines = text.lines().map(|l| l.trim().to_string());
            let pw = lines
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "unknown".to_string());
            let wp = lines
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "unknown".to_string());
            (pw, wp)
        }
        Err(_) => ("unavailable".to_string(), "unavailable".to_string()),
    };

    let wpctl_summary = match Command::new("wpctl")
        .arg("status")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            extract_wpctl_default_sink(&text).unwrap_or_else(|| "No default sink found".to_string())
        }
        _ => "wpctl unavailable".to_string(),
    };

    let active_ok = pw_state == "active" && wp_state == "active";
    let sink_ok =
        !wpctl_summary.contains("No default sink") && !wpctl_summary.contains("unavailable");
    let level = if active_ok && sink_ok {
        HealthLevel::Ok
    } else if active_ok {
        HealthLevel::Warn
    } else {
        HealthLevel::Alert
    };

    (pw_state, wp_state, wpctl_summary, level)
}

fn extract_wpctl_default_sink(output: &str) -> Option<String> {
    let mut in_audio = false;
    let mut in_sinks = false;
    let mut first_sink: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed == "Audio" {
            in_audio = true;
            continue;
        }
        if in_audio && (trimmed == "Video" || trimmed == "Settings") {
            break;
        }
        if !in_audio {
            continue;
        }

        if trimmed.contains("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks {
            if trimmed.contains("Sources:")
                || trimmed.contains("Filters:")
                || trimmed.contains("Streams:")
                || trimmed.ends_with(':')
            {
                break;
            }
            let cleaned = line
                .trim_start_matches(|c: char| {
                    matches!(c, ' ' | '\t' | '│' | '├' | '└' | '─' | '┴' | '┬')
                })
                .trim();
            if cleaned.is_empty() {
                continue;
            }
            if let Some(rest) = cleaned.strip_prefix('*') {
                let compact = compact_line(rest.trim(), 54);
                if !compact.is_empty() {
                    return Some(compact);
                }
            } else if first_sink.is_none()
                && cleaned.chars().next().is_some_and(|c| c.is_ascii_digit())
            {
                first_sink = Some(compact_line(cleaned, 54));
            }
        }
    }

    first_sink
}

fn compact_line(s: &str, max_chars: usize) -> String {
    let single: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() > max_chars {
        let short: String = single.chars().take(max_chars).collect();
        format!("{}…", short.trim_end())
    } else {
        single
    }
}

fn list_inactive_interfaces() -> Vec<String> {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let iface = entry.file_name().to_string_lossy().to_string();
        if iface == "lo"
            || iface.starts_with("docker")
            || iface.starts_with("veth")
            || iface.starts_with("virbr")
            || iface.starts_with("br-")
            || iface.starts_with("podman")
            || iface.starts_with("cni-")
        {
            continue;
        }
        let state = fs::read_to_string(entry.path().join("operstate"))
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string();
        out.push(format!("{}: {}", iface, state));
        if out.len() >= 2 {
            break;
        }
    }
    out
}

fn check_network() -> (String, String, HealthLevel) {
    let net = sysinfo::read_network_status();
    let iface_summary = match net.kind {
        NetKind::Wifi | NetKind::Ethernet => net.tooltip(),
        NetKind::Disconnected => {
            let ifaces = list_inactive_interfaces();
            if ifaces.is_empty() {
                "Disconnected (no active interface)".to_string()
            } else {
                format!("Disconnected ({})", ifaces.join(", "))
            }
        }
    };

    let nmcli_state = match Command::new("nmcli")
        .args(["-t", "-f", "STATE", "general"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if s.is_empty() {
                "unknown".to_string()
            } else {
                s
            }
        }
        _ => "unavailable".to_string(),
    };

    let nm_lower = nmcli_state.to_ascii_lowercase();
    let level = match net.kind {
        NetKind::Wifi | NetKind::Ethernet => {
            if nm_lower.contains("disconnected") || nm_lower.contains("asleep") {
                HealthLevel::Warn
            } else if nm_lower.contains("connecting") || nm_lower.contains("local") {
                HealthLevel::Warn
            } else {
                HealthLevel::Ok
            }
        }
        NetKind::Disconnected => HealthLevel::Alert,
    };

    (iface_summary, nmcli_state, level)
}

/// Runs fast, read-only local diagnostics without sudo.
pub fn run_diagnostics() -> DoctorReport {
    let ram = sysinfo::read_ram_stats();
    let ram_percent = ram.percent.round().clamp(0.0, 100.0) as u32;
    let ram_level = if ram_percent >= 88 {
        HealthLevel::Alert
    } else if ram_percent >= 75 {
        HealthLevel::Warn
    } else {
        HealthLevel::Ok
    };
    let top_processes = read_top_ram_processes(3);

    let (pipewire_state, wireplumber_state, audio_summary, audio_level) = check_audio();
    let (network_iface_summary, nmcli_state, network_level) = check_network();

    DoctorReport {
        ram_percent,
        ram_used_mb: ram.used_mb,
        ram_total_mb: ram.total_mb,
        ram_level,
        top_processes,
        pipewire_state,
        wireplumber_state,
        audio_summary,
        audio_level,
        network_iface_summary,
        nmcli_state,
        network_level,
    }
}

/// Safe user-approved one-click fix: restart PipeWire & WirePlumber user services.
pub fn restart_audio() -> Result<String, String> {
    let out = Command::new("systemctl")
        .args([
            "--user",
            "restart",
            "pipewire",
            "pipewire-pulse",
            "wireplumber",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Failed to invoke systemctl: {}", e))?;

    if out.status.success() {
        Ok("Audio services restarted ✓".to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.is_empty() {
            Err("Audio restart returned non-zero status".to_string())
        } else {
            Err(compact_line(&err, 80))
        }
    }
}

/// Safe user-approved one-click fix: cycle NetworkManager networking off and on.
pub fn refresh_network() -> Result<String, String> {
    let off = Command::new("nmcli")
        .args(["networking", "off"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("nmcli unavailable: {}", e))?;

    if !off.status.success() {
        let err = String::from_utf8_lossy(&off.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Failed toggling networking off".to_string()
        } else {
            compact_line(&err, 80)
        });
    }

    thread::sleep(Duration::from_millis(350));

    let on = Command::new("nmcli")
        .args(["networking", "on"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Failed enabling networking: {}", e))?;

    if on.status.success() {
        Ok("Network refreshed ✓".to_string())
    } else {
        let err = String::from_utf8_lossy(&on.stderr).trim().to_string();
        Err(if err.is_empty() {
            "Failed toggling networking on".to_string()
        } else {
            compact_line(&err, 80)
        })
    }
}

/// Safe user-approved one-click fix: cleanly restart `gulf-shell` via `--replace`.
pub fn reload_shell() -> Result<(), String> {
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/gulf-shell"));
    Command::new(exe)
        .arg("--replace")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed restarting gulf-shell: {}", e))
}
