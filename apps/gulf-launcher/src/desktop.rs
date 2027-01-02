//! Freedesktop `.desktop` scanner, parser, GTK4 icon resolver, and detached process launcher.

use gtk4::{gdk, IconTheme, Image};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopApp {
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

impl DesktopApp {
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
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push("-e".to_string());
            full_args.extend(args);
            launch_detached("foot", &full_args);
        } else {
            launch_detached(&args[0], &args[1..]);
        }
    }
}

/// Spawns a command completely detached into its own process group so it survives
/// `gulf-launcher` exiting immediately.
pub fn launch_detached(program: &str, args: &[String]) {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    let _ = cmd.spawn();
}

/// Scans system and user desktop directories, with user overrides taking precedence.
pub fn scan_desktop_apps() -> Vec<DesktopApp> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
    ];
    if let Ok(home) = env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }

    let mut by_id: BTreeMap<String, Option<DesktopApp>> = BTreeMap::new();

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
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            by_id.insert(stem.to_string(), parse_desktop_content(&content, stem));
        }
    }

    let mut apps: Vec<DesktopApp> = by_id.into_values().flatten().collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

/// Parses `[Desktop Entry]` fields from `.desktop` file contents.
pub fn parse_desktop_content(content: &str, id: &str) -> Option<DesktopApp> {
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

    // Filter auxiliary Foot utility entries while keeping main Foot terminal visible.
    let id_lower = id.to_ascii_lowercase();
    let name_lower = name.trim().to_ascii_lowercase();
    if id_lower == "footclient"
        || id_lower == "foot-server"
        || name_lower == "foot client"
        || name_lower == "foot server"
    {
        return None;
    }

    Some(DesktopApp {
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

/// Splits a desktop `Exec` string into argv tokens, handling quotes, escapes, and field codes.
pub fn split_exec_args(exec: &str) -> Vec<String> {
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

/// Resolves a desktop entry icon via GTK4 `IconTheme` with a clean fallback icon.
pub fn resolve_app_icon(icon: Option<&str>, pixel_size: i32) -> Image {
    let img = if let Some(name) = icon {
        let p = Path::new(name);
        if p.is_absolute() && p.exists() {
            Image::from_file(p)
        } else if !name.is_empty() {
            if let Some(display) = gdk::Display::default() {
                let theme = IconTheme::for_display(&display);
                if theme.has_icon(name) {
                    Image::from_icon_name(name)
                } else if theme.has_icon("application-x-executable") {
                    Image::from_icon_name("application-x-executable")
                } else {
                    Image::from_icon_name("applications-other-symbolic")
                }
            } else {
                Image::from_icon_name(name)
            }
        } else {
            Image::from_icon_name("application-x-executable")
        }
    } else {
        Image::from_icon_name("application-x-executable")
    };
    img.set_pixel_size(pixel_size);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_desktop_entry_and_ignores_actions() {
        let raw = r#"
# Comment line
[Desktop Entry]
Type=Application
Name=Brave Web Browser
GenericName=Web Browser
Comment=Browse the fast, private web
Keywords=internet;web;browser;
Icon=brave-browser
Exec=/usr/bin/brave-browser-stable %U
Terminal=false
StartupWMClass=brave-browser

[Desktop Action new-window]
Name=New Window
Exec=/usr/bin/brave-browser-stable --new-window
"#;
        let app = parse_desktop_content(raw, "brave-browser").expect("should parse");
        assert_eq!(app.id, "brave-browser");
        assert_eq!(app.name, "Brave Web Browser");
        assert_eq!(app.generic_name, "Web Browser");
        assert_eq!(app.comment, "Browse the fast, private web");
        assert_eq!(app.keywords, "internet;web;browser;");
        assert_eq!(app.icon.as_deref(), Some("brave-browser"));
        assert_eq!(app.exec, "/usr/bin/brave-browser-stable %U");
        assert!(!app.terminal);
        assert_eq!(app.startup_wm_class.as_deref(), Some("brave-browser"));
    }

    #[test]
    fn skips_hidden_nodisplay_and_foot_helpers() {
        let hidden = "[Desktop Entry]\nType=Application\nName=Foo\nExec=foo\nHidden=true\n";
        let nodisplay = "[Desktop Entry]\nType=Application\nName=Bar\nExec=bar\nNoDisplay=true\n";
        let foot_client = "[Desktop Entry]\nType=Application\nName=Foot Client\nExec=footclient\n";
        let foot_server = "[Desktop Entry]\nType=Application\nName=Foot Server\nExec=foot --server\n";
        let foot_main = "[Desktop Entry]\nType=Application\nName=Foot\nExec=foot\n";

        assert!(parse_desktop_content(hidden, "foo").is_none());
        assert!(parse_desktop_content(nodisplay, "bar").is_none());
        assert!(parse_desktop_content(foot_client, "footclient").is_none());
        assert!(parse_desktop_content(foot_server, "foot-server").is_none());
        assert!(parse_desktop_content(foot_main, "foot").is_some());
    }

    #[test]
    fn strips_exec_field_codes_and_preserves_quotes() {
        assert_eq!(
            split_exec_args("/usr/bin/app --flag=\"hello world\" %U %f %F %u %%literal"),
            vec!["/usr/bin/app", "--flag=hello world", "%literal"]
        );
        assert_eq!(
            split_exec_args("sh -c 'echo hi' %k"),
            vec!["sh", "-c", "echo hi"]
        );
    }
}
