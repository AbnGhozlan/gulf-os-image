use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static TOTAL_RAM_GB_CACHE: OnceLock<f64> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Wifi,
    Ethernet,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkStatus {
    pub kind: NetKind,
    pub iface: Option<String>,
    pub ip: Option<String>,
}

impl NetworkStatus {
    pub fn icon_name(&self) -> &'static str {
        match self.kind {
            NetKind::Wifi => "network-wireless-symbolic",
            NetKind::Ethernet => "network-wired-symbolic",
            NetKind::Disconnected => "network-offline-symbolic",
        }
    }

    pub fn tooltip(&self) -> String {
        match (&self.kind, &self.iface, &self.ip) {
            (NetKind::Wifi, Some(i), Some(ip)) => format!("Wi-Fi ({}): {}", i, ip),
            (NetKind::Wifi, Some(i), None) => format!("Wi-Fi ({})", i),
            (NetKind::Ethernet, Some(i), Some(ip)) => format!("Ethernet ({}): {}", i, ip),
            (NetKind::Ethernet, Some(i), None) => format!("Ethernet ({})", i),
            _ => "Disconnected".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryStatus {
    pub capacity: u8,
    pub charging: bool,
    pub full: bool,
    pub status_text: String,
}

impl BatteryStatus {
    pub fn icon_name(&self) -> &'static str {
        if self.full {
            return "battery-level-100-charged-symbolic";
        }
        let rounded = ((self.capacity + 5) / 10).min(10) * 10;
        match (self.charging, rounded) {
            (true, 0) => "battery-level-0-charging-symbolic",
            (true, 10) => "battery-level-10-charging-symbolic",
            (true, 20) => "battery-level-20-charging-symbolic",
            (true, 30) => "battery-level-30-charging-symbolic",
            (true, 40) => "battery-level-40-charging-symbolic",
            (true, 50) => "battery-level-50-charging-symbolic",
            (true, 60) => "battery-level-60-charging-symbolic",
            (true, 70) => "battery-level-70-charging-symbolic",
            (true, 80) => "battery-level-80-charging-symbolic",
            (true, 90) => "battery-level-90-charging-symbolic",
            (true, _) => "battery-level-100-charged-symbolic",
            (false, 0) => "battery-level-0-symbolic",
            (false, 10) => "battery-level-10-symbolic",
            (false, 20) => "battery-level-20-symbolic",
            (false, 30) => "battery-level-30-symbolic",
            (false, 40) => "battery-level-40-symbolic",
            (false, 50) => "battery-level-50-symbolic",
            (false, 60) => "battery-level-60-symbolic",
            (false, 70) => "battery-level-70-symbolic",
            (false, 80) => "battery-level-80-symbolic",
            (false, 90) => "battery-level-90-symbolic",
            (false, _) => "battery-level-100-symbolic",
        }
    }
}

fn is_ignored_virtual_iface(name: &str) -> bool {
    name == "lo"
        || name.starts_with("docker")
        || name.starts_with("veth")
        || name.starts_with("virbr")
        || name.starts_with("br-")
        || name.starts_with("podman")
        || name.starts_with("cni-")
}

fn read_ipv4_for_iface(iface: &str) -> Option<String> {
    let out = Command::new("ip")
        .args(["-4", "-o", "addr", "show", "dev", iface])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        while let Some(tok) = parts.next() {
            if tok == "inet" {
                return parts.next().map(|s| s.to_string());
            }
        }
    }
    None
}

pub fn read_network_status() -> NetworkStatus {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return NetworkStatus {
            kind: NetKind::Disconnected,
            iface: None,
            ip: None,
        };
    };

    let mut fallback_eth: Option<String> = None;

    for entry in entries.flatten() {
        let iface = entry.file_name().to_string_lossy().to_string();
        if is_ignored_virtual_iface(&iface) {
            continue;
        }
        let path = entry.path();
        let operstate = fs::read_to_string(path.join("operstate"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let carrier = fs::read_to_string(path.join("carrier"))
            .unwrap_or_default()
            .trim()
            .to_string();

        if operstate == "up" || (operstate == "unknown" && carrier == "1") {
            let is_wifi = path.join("wireless").exists() || path.join("phy80211").exists();
            if is_wifi {
                let ip = read_ipv4_for_iface(&iface);
                return NetworkStatus {
                    kind: NetKind::Wifi,
                    iface: Some(iface),
                    ip,
                };
            } else if fallback_eth.is_none() {
                fallback_eth = Some(iface);
            }
        }
    }

    if let Some(iface) = fallback_eth {
        let ip = read_ipv4_for_iface(&iface);
        NetworkStatus {
            kind: NetKind::Ethernet,
            iface: Some(iface),
            ip,
        }
    } else {
        NetworkStatus {
            kind: NetKind::Disconnected,
            iface: None,
            ip: None,
        }
    }
}

pub fn read_battery_status() -> Option<BatteryStatus> {
    let entries = fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("BAT") {
            continue;
        }
        let path = entry.path();
        let cap_str = fs::read_to_string(path.join("capacity")).ok()?;
        let capacity = cap_str.trim().parse::<u8>().ok()?.min(100);
        let status = fs::read_to_string(path.join("status"))
            .unwrap_or_else(|_| "Unknown".to_string())
            .trim()
            .to_string();
        let lower = status.to_ascii_lowercase();
        let charging = lower == "charging";
        let full = lower == "full" || (lower == "not charging" && capacity >= 99);
        return Some(BatteryStatus {
            capacity,
            charging,
            full,
            status_text: status,
        });
    }
    None
}

/// Returns `(volume_0_to_100, is_muted)` from WirePlumber `wpctl`.
pub fn get_volume() -> (f64, bool) {
    let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
    else {
        return (50.0, false);
    };
    if !out.status.success() {
        return (50.0, false);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let muted = text.contains("MUTED");
    let vol = text
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<f64>().ok())
        .map(|v| (v * 100.0).clamp(0.0, 100.0))
        .unwrap_or(50.0);
    (vol, muted)
}

pub fn set_volume(percent: f64) {
    let clamped = percent.clamp(0.0, 100.0);
    let scalar = format!("{:.2}", clamped / 100.0);
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &scalar])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if clamped > 0.0 {
        let _ = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

pub fn set_volume_sync(percent: f64) {
    let clamped = percent.clamp(0.0, 100.0);
    let scalar = format!("{:.2}", clamped / 100.0);
    let _ = Command::new("wpctl")
        .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &scalar])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if clamped > 0.0 {
        let _ = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub fn toggle_mute() {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn volume_icon_name(percent: f64, muted: bool) -> &'static str {
    if muted || percent <= 0.5 {
        "audio-volume-muted-symbolic"
    } else if percent < 34.0 {
        "audio-volume-low-symbolic"
    } else if percent < 68.0 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    }
}

/// Returns brightness `0.0..=100.0`, or `None` if no backlight device exists (e.g. VM).
pub fn get_brightness() -> Option<f64> {
    if let Ok(entries) = fs::read_dir("/sys/class/backlight") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let (Ok(cur), Ok(max)) = (
                fs::read_to_string(p.join("brightness")),
                fs::read_to_string(p.join("max_brightness")),
            ) {
                if let (Ok(c), Ok(m)) = (cur.trim().parse::<f64>(), max.trim().parse::<f64>()) {
                    if m > 0.0 {
                        return Some(((c / m) * 100.0).clamp(0.0, 100.0));
                    }
                }
            }
        }
    }

    let out = Command::new("brightnessctl").arg("-m").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let pct = text
        .lines()
        .next()?
        .split(',')
        .nth(3)?
        .trim()
        .trim_end_matches('%')
        .parse::<f64>()
        .ok()?;
    Some(pct.clamp(0.0, 100.0))
}

pub fn set_brightness(percent: f64) {
    let pct = format!("{}%", percent.round().clamp(5.0, 100.0) as u32);
    let _ = Command::new("brightnessctl")
        .args(["set", &pct])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn set_brightness_sync(percent: f64) {
    let pct = format!("{}%", percent.round().clamp(10.0, 100.0) as u32);
    let _ = Command::new("brightnessctl")
        .args(["set", &pct])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn lock_session() {
    if Path::new("/usr/bin/swaylock").exists() {
        let _ = Command::new("swaylock")
            .args(["-f", "-c", "e8f2f5"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let _ = Command::new("loginctl")
            .arg("lock-session")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RamStats {
    pub used_mb: u64,
    pub total_mb: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct CpuSample {
    pub idle: u64,
    pub total: u64,
}

pub fn read_ram_stats() -> RamStats {
    let Ok(text) = fs::read_to_string("/proc/meminfo") else {
        return RamStats {
            used_mb: 0,
            total_mb: 0,
            percent: 0.0,
        };
    };

    let mut mem_total_kb: u64 = 0;
    let mut mem_available_kb: Option<u64> = None;
    let mut mem_free_kb: u64 = 0;
    let mut buffers_kb: u64 = 0;
    let mut cached_kb: u64 = 0;

    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(val_str) = parts.next() else {
            continue;
        };
        let Ok(val) = val_str.parse::<u64>() else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total_kb = val,
            "MemAvailable:" => mem_available_kb = Some(val),
            "MemFree:" => mem_free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            _ => {}
        }
    }

    let avail_kb = mem_available_kb.unwrap_or(mem_free_kb + buffers_kb + cached_kb);
    let used_kb = mem_total_kb.saturating_sub(avail_kb);
    let used_mb = used_kb / 1024;
    let total_mb = mem_total_kb / 1024;
    let percent = if mem_total_kb > 0 {
        ((used_kb as f64 / mem_total_kb as f64) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    RamStats {
        used_mb,
        total_mb,
        percent,
    }
}

pub fn read_cpu_sample() -> Option<CpuSample> {
    let text = fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    if !line.starts_with("cpu ") {
        return None;
    }
    let vals: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok())
        .collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(*vals.get(4).unwrap_or(&0));
    let total: u64 = vals.iter().copied().sum();
    Some(CpuSample { idle, total })
}

pub fn cpu_usage_percent(prev: CpuSample, cur: CpuSample) -> f64 {
    let delta_total = cur.total.saturating_sub(prev.total);
    let delta_idle = cur.idle.saturating_sub(prev.idle);
    if delta_total == 0 {
        return 0.0;
    }
    let busy = delta_total.saturating_sub(delta_idle);
    ((busy as f64 / delta_total as f64) * 100.0).clamp(0.0, 100.0)
}

/// Returns total physical RAM in GiB from `/proc/meminfo` (`MemTotal`), cached once at startup.
pub fn total_ram_gb() -> f64 {
    *TOTAL_RAM_GB_CACHE.get_or_init(|| {
        let Ok(text) = fs::read_to_string("/proc/meminfo") else {
            return 0.0;
        };
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if parts.next() == Some("MemTotal:") {
                if let Some(val) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                    return val as f64 / (1024.0 * 1024.0);
                }
            }
        }
        0.0
    })
}

/// Gulf AI Offline requires ≥ 8 GB physical RAM (≥ 7.5 GiB reported in `MemTotal`).
pub fn can_run_local_ollama() -> bool {
    total_ram_gb() >= 7.5
}

/// Sends a lightweight desktop notification via `notify-send` (non-blocking).
pub fn send_notification(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Gulf AI", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn statvfs_avail_gb(path: &std::ffi::CStr) -> Option<f64> {
    let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(path.as_ptr(), &mut vfs) };
    if rc != 0 {
        return None;
    }
    let block_size = if vfs.f_frsize > 0 {
        vfs.f_frsize as u128
    } else {
        vfs.f_bsize as u128
    };
    let avail_bytes = (vfs.f_bavail as u128).saturating_mul(block_size);
    Some(avail_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
}

/// Queries `/var` first (since Fedora Atomic / bootc mounts `/` as read-only composefs
/// reporting 0.0 GB free), falling back to `/var/home` and then `/`.
pub fn read_storage_free_gb() -> f64 {
    let candidates = [c"/var", c"/var/home", c"/"];
    let mut fallback: Option<f64> = None;
    for path in candidates {
        if let Some(gb) = statvfs_avail_gb(path) {
            if gb > 0.0 {
                return gb;
            }
            if fallback.is_none() {
                fallback = Some(gb);
            }
        }
    }
    fallback.unwrap_or(0.0)
}

/// Grabs the current Wayland primary selection (`wl-paste -p --no-newline`),
/// falling back to the regular clipboard (`wl-paste --no-newline`).
pub fn grab_selected_text() -> Option<String> {
    let attempts: &[&[&str]] = &[&["-p", "--no-newline"], &["--no-newline"]];
    for args in attempts {
        if let Ok(out) = Command::new("wl-paste")
            .args(*args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !text.is_empty() {
                    let clamped: String = text.chars().take(8000).collect();
                    return Some(clamped);
                }
            }
        }
    }
    None
}

/// Copies UTF-8 text to the Wayland clipboard via `wl-copy`.
pub fn copy_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

pub fn systemctl_action(arg: &str) {
    let _ = Command::new("systemctl")
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn list_clipboard_history(limit: usize) -> Vec<(String, String)> {
    let Ok(out) = Command::new("cliphist").arg("list").output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .take(limit)
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let preview = trimmed
                .split_once('\t')
                .map(|(_, body)| body.trim())
                .unwrap_or(trimmed);
            let display = if preview.chars().count() > 48 {
                let short: String = preview.chars().take(48).collect();
                format!("{}…", short)
            } else {
                preview.to_string()
            };
            Some((line.to_string(), display))
        })
        .collect()
}

pub fn select_clipboard_entry(raw_line: &str) {
    let Ok(mut decode) = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };

    if let Some(mut stdin) = decode.stdin.take() {
        let _ = stdin.write_all(raw_line.as_bytes());
        let _ = stdin.write_all(b"\n");
    }

    let Ok(output) = decode.wait_with_output() else {
        return;
    };
    if !output.status.success() {
        return;
    }

    if let Ok(mut copy) = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = copy.stdin.take() {
            let _ = stdin.write_all(&output.stdout);
        }
        let _ = copy.wait();
    }
}

pub fn wipe_clipboard_history() {
    let _ = Command::new("cliphist")
        .arg("wipe")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}
