use gtk::Image;
use gtk4 as gtk;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

/// Spawns a command detached in its own session/process group via a short-lived `sh`
/// wrapper and reaps that wrapper immediately on a background thread so `gulf-shell`
/// never accumulates `<defunct>` zombie processes.
pub fn spawn_detached(args: &[String]) {
    if args.is_empty() {
        return;
    }
    let owned = args.to_vec();
    thread::spawn(move || {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", r#""$@" </dev/null >/dev/null 2>&1 &"#, "_"])
            .args(&owned)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let _ = cmd.status();
    });
}

#[derive(Debug, Clone)]
pub struct DesktopEntry {
    pub id: String,
    pub name: String,
    pub generic_name: String,
    pub comment: String,
    pub keywords: String,
    pub icon: Option<String>,
    pub exec: String,
    pub terminal: bool,
    pub startup_wm_class: Option<String>,
}

impl DesktopEntry {
    pub fn matches_query(&self, query_lower: &str) -> Option<u8> {
        if query_lower.is_empty() {
            return Some(0);
        }
        let name_l = self.name.to_ascii_lowercase();
        if name_l.starts_with(query_lower) {
            return Some(0);
        }
        if name_l.contains(query_lower) {
            return Some(1);
        }
        if self.id.to_ascii_lowercase().contains(query_lower)
            || self.generic_name.to_ascii_lowercase().contains(query_lower)
            || self.keywords.to_ascii_lowercase().contains(query_lower)
            || self.comment.to_ascii_lowercase().contains(query_lower)
            || self.exec.to_ascii_lowercase().contains(query_lower)
        {
            return Some(2);
        }
        None
    }

    pub fn launch(&self) {
        let mut args = split_exec_args(&self.exec);
        if args.is_empty() {
            return;
        }

        // Ensure Brave runs natively on Wayland in Gulf OS.
        if args[0].contains("brave-browser")
            && !args.iter().any(|a| a.starts_with("--ozone-platform"))
        {
            args.push("--ozone-platform=wayland".to_string());
        }

        if self.terminal {
            let mut full_args = Vec::with_capacity(args.len() + 2);
            full_args.push("foot".to_string());
            full_args.push("-e".to_string());
            full_args.extend(args);
            spawn_detached(&full_args);
        } else {
            spawn_detached(&args);
        }
    }
}

pub fn scan_desktop_entries() -> Vec<DesktopEntry> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }

    let mut by_id: BTreeMap<String, Option<DesktopEntry>> = BTreeMap::new();

    for dir in dirs {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let parsed = parse_desktop_file(&path, stem);
            by_id.insert(stem.to_string(), parsed);
        }
    }

    let mut items: Vec<DesktopEntry> = by_id.into_values().flatten().collect();
    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    items
}

fn parse_desktop_file(path: &Path, id: &str) -> Option<DesktopEntry> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;

    let mut entry_type = String::new();
    let mut name = String::new();
    let mut generic_name = String::new();
    let mut comment = String::new();
    let mut keywords = String::new();
    let mut icon: Option<String> = None;
    let mut exec = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;
    let mut startup_wm_class: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = val.to_string(),
            "Name" => name = val.to_string(),
            "GenericName" => generic_name = val.to_string(),
            "Comment" => comment = val.to_string(),
            "Keywords" => keywords = val.to_string(),
            "Icon" => {
                if !val.is_empty() {
                    icon = Some(val.to_string());
                }
            }
            "Exec" => exec = val.to_string(),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = val.eq_ignore_ascii_case("true"),
            "StartupWMClass" => {
                if !val.is_empty() {
                    startup_wm_class = Some(val.to_string());
                }
            }
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || name.is_empty() || exec.is_empty() {
        return None;
    }

    // Filter duplicate Foot utility entries while keeping main Foot terminal visible.
    let id_lower = id.to_ascii_lowercase();
    let name_lower = name.trim().to_ascii_lowercase();
    if id_lower == "footclient"
        || id_lower == "foot-server"
        || name_lower == "foot client"
        || name_lower == "foot server"
    {
        return None;
    }

    Some(DesktopEntry {
        id: id.to_string(),
        name,
        generic_name,
        comment,
        keywords,
        icon,
        exec,
        terminal,
        startup_wm_class,
    })
}

fn split_exec_args(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;

    for ch in exec.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escape = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if ch.is_whitespace() && !in_single && !in_double {
            if !cur.is_empty() {
                push_cleaned_arg(&mut args, &cur);
                cur.clear();
            }
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        push_cleaned_arg(&mut args, &cur);
    }
    args
}

fn push_cleaned_arg(args: &mut Vec<String>, raw: &str) {
    // Strip standard freedesktop Exec field codes (%f, %F, %u, %U, %i, %c, %k, etc.).
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if let Some(&next) = chars.peek() {
                if next == '%' {
                    out.push('%');
                    chars.next();
                } else if matches!(
                    next,
                    'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'i' | 'c' | 'k' | 'v' | 'm'
                ) {
                    chars.next();
                } else {
                    out.push(c);
                }
            }
        } else {
            out.push(c);
        }
    }
    if !out.is_empty() {
        args.push(out);
    }
}

pub fn build_icon_image(icon: Option<&str>, pixel_size: i32) -> Image {
    let img = if let Some(name) = icon {
        let p = Path::new(name);
        if p.is_absolute() && p.exists() {
            Image::from_file(p)
        } else if !name.is_empty() {
            Image::from_icon_name(name)
        } else {
            Image::from_icon_name("application-x-executable")
        }
    } else {
        Image::from_icon_name("application-x-executable")
    };
    img.set_pixel_size(pixel_size);
    img
}

pub fn find_entry_for_app_id<'a>(
    entries: &'a [DesktopEntry],
    app_id: &str,
) -> Option<&'a DesktopEntry> {
    let needle = app_id.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }

    // 1. Exact ID or StartupWMClass match.
    for e in entries {
        if e.id.eq_ignore_ascii_case(&needle) {
            return Some(e);
        }
        if let Some(wm) = &e.startup_wm_class {
            if wm.eq_ignore_ascii_case(&needle) {
                return Some(e);
            }
        }
    }

    // 2. Partial match against ID or Exec binary name.
    for e in entries {
        if e.id.to_ascii_lowercase().contains(&needle)
            || needle.contains(&e.id.to_ascii_lowercase())
        {
            return Some(e);
        }
        if let Some(bin) = e.exec.split_whitespace().next() {
            let base = Path::new(bin)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(bin)
                .to_ascii_lowercase();
            if base == needle || base.contains(&needle) || needle.contains(&base) {
                return Some(e);
            }
        }
    }
    None
}
