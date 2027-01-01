use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Launcher,
    Shortcuts,
    Ai,
    FollowAlong,
    QuickSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdKind {
    Volume,
    Brightness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellCommand {
    Toggle(OverlayKind),
    Osd(OsdKind),
    Quit,
}

pub fn socket_path() -> PathBuf {
    let runtime_dir = env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(runtime_dir).join("gulf-shell.sock")
}

pub fn parse_overlay(name: &str) -> Option<OverlayKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "launcher" | "apps" | "drawer" => Some(OverlayKind::Launcher),
        "shortcuts" | "actions" => Some(OverlayKind::Shortcuts),
        "ai" | "gulf-ai" => Some(OverlayKind::Ai),
        "followalong" | "follow-along" => Some(OverlayKind::FollowAlong),
        "quicksettings" | "quick-settings" | "settings" => Some(OverlayKind::QuickSettings),
        _ => None,
    }
}

pub fn parse_osd(name: &str) -> Option<OsdKind> {
    match name.trim().to_ascii_lowercase().as_str() {
        "volume" | "audio" => Some(OsdKind::Volume),
        "brightness" | "backlight" => Some(OsdKind::Brightness),
        _ => None,
    }
}

pub fn format_command(cmd: ShellCommand) -> &'static str {
    match cmd {
        ShellCommand::Toggle(OverlayKind::Launcher) => "toggle launcher\n",
        ShellCommand::Toggle(OverlayKind::Shortcuts) => "toggle shortcuts\n",
        ShellCommand::Toggle(OverlayKind::Ai) => "toggle ai\n",
        ShellCommand::Toggle(OverlayKind::FollowAlong) => "toggle followalong\n",
        ShellCommand::Toggle(OverlayKind::QuickSettings) => "toggle quicksettings\n",
        ShellCommand::Osd(OsdKind::Volume) => "osd volume\n",
        ShellCommand::Osd(OsdKind::Brightness) => "osd brightness\n",
        ShellCommand::Quit => "quit\n",
    }
}

fn parse_wire_line(line: &str) -> Option<ShellCommand> {
    let mut parts = line.split_whitespace();
    match (parts.next(), parts.next()) {
        (Some("toggle"), Some(arg)) => parse_overlay(arg).map(ShellCommand::Toggle),
        (Some("osd"), Some(arg)) => parse_osd(arg).map(ShellCommand::Osd),
        (Some("quit"), _) => Some(ShellCommand::Quit),
        _ => None,
    }
}

pub fn send_command(cmd: ShellCommand) -> Result<(), String> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path).map_err(|e| {
        format!(
            "Could not connect to gulf-shell at {}: {}",
            path.display(),
            e
        )
    })?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    stream
        .write_all(format_command(cmd).as_bytes())
        .map_err(|e| format!("Failed writing IPC command: {}", e))?;
    let _ = stream.flush();
    Ok(())
}

pub fn is_instance_running() -> bool {
    let path = socket_path();
    UnixStream::connect(&path).is_ok()
}

pub fn start_listener<F>(on_command: F)
where
    F: Fn(ShellCommand) + Send + 'static,
{
    let path = socket_path();
    if path.exists() {
        let _ = fs::remove_file(&path);
    }

    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(err) => {
            eprintln!("gulf-shell: failed to bind {}: {}", path.display(), err);
            return;
        }
    };

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                if let Some(cmd) = parse_wire_line(&line) {
                    on_command(cmd);
                }
            }
        }
    });
}
