//! "Open With..." desktop application scanner, MIME matcher, launcher, and modal UI.

use crate::fs_ops::encode_trash_path;
use crate::icons::{classify_icon, icon_image};
use crate::tags::home_dir;
use gtk4::prelude::*;
use gtk4::{
    gio, pango, Align, Box as GtkBox, Button, CheckButton, Entry, GestureClick, Image, Label,
    Orientation, PolicyType, ScrolledWindow,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopApp {
    pub desktop_id: String,
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub mime_types: Vec<String>,
}

pub fn parse_desktop_entry(desktop_id: &str, content: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let mut entry_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut mime_types: Vec<String> = Vec::new();
    let mut no_display = false;
    let mut hidden = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = Some(val.to_string()),
            "Name" if name.is_none() => name = Some(val.to_string()),
            "Exec" => exec = Some(val.to_string()),
            "Icon" if !val.is_empty() => icon = Some(val.to_string()),
            "NoDisplay" => no_display = val.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "MimeType" => {
                mime_types = val
                    .split(';')
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .map(ToString::to_string)
                    .collect();
            }
            _ => {}
        }
    }

    if no_display || hidden {
        return None;
    }
    if entry_type.as_deref() != Some("Application") {
        return None;
    }
    let name = name.filter(|s| !s.is_empty())?;
    let exec = exec.filter(|s| !s.is_empty())?;

    Some(DesktopApp {
        desktop_id: desktop_id.to_string(),
        name,
        exec,
        icon,
        mime_types,
    })
}

fn tokenize_exec_line(exec_line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in exec_line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_single {
            escaped = true;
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
                tokens.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

pub fn build_exec_argv(exec_line: &str, file_path: &Path) -> Vec<String> {
    let path_str = file_path.to_string_lossy().to_string();
    let file_uri = format!("file://{}", encode_trash_path(&path_str));
    let raw_tokens = tokenize_exec_line(exec_line);
    let mut out = Vec::with_capacity(raw_tokens.len() + 1);
    let mut inserted_target = false;

    for token in raw_tokens {
        match token.as_str() {
            "%f" | "%F" => {
                out.push(path_str.clone());
                inserted_target = true;
            }
            "%u" | "%U" => {
                out.push(file_uri.clone());
                inserted_target = true;
            }
            "%i" | "%c" | "%k" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            other => {
                if other.contains("%f")
                    || other.contains("%F")
                    || other.contains("%u")
                    || other.contains("%U")
                {
                    let replaced = other
                        .replace("%f", &path_str)
                        .replace("%F", &path_str)
                        .replace("%u", &file_uri)
                        .replace("%U", &file_uri);
                    out.push(replaced);
                    inserted_target = true;
                } else {
                    out.push(other.to_string());
                }
            }
        }
    }

    if !out.is_empty() && !inserted_target {
        out.push(path_str);
    }
    out
}

pub fn detect_mime_type(path: &Path) -> String {
    gio::content_type_guess(Some(path), None).0.to_string()
}

pub fn mime_matches(app_mime: &str, target_mime: &str) -> bool {
    let a = app_mime.trim().to_ascii_lowercase();
    let t = target_mime.trim().to_ascii_lowercase();
    if a.is_empty() || t.is_empty() {
        return false;
    }
    if a == t {
        return true;
    }
    if let Some(prefix) = a.strip_suffix("/*") {
        if let Some((t_prefix, _)) = t.split_once('/') {
            return prefix == t_prefix;
        }
    }
    false
}

pub fn partition_apps_for_mime(
    apps: Vec<DesktopApp>,
    mime: &str,
) -> (Vec<DesktopApp>, Vec<DesktopApp>) {
    let mut recommended = Vec::new();
    let mut others = Vec::new();
    for app in apps {
        if app.mime_types.iter().any(|m| mime_matches(m, mime)) {
            recommended.push(app);
        } else {
            others.push(app);
        }
    }
    recommended.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    others.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    (recommended, others)
}

pub fn scan_installed_apps() -> Vec<DesktopApp> {
    let dirs = [
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        home_dir().join(".local/share/applications"),
    ];
    let mut map: BTreeMap<String, DesktopApp> = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(desktop_id) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry(desktop_id, &content) {
                map.insert(desktop_id.to_string(), app);
            }
        }
    }
    let mut out: Vec<DesktopApp> = map.into_values().collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn launch_desktop_app(app: &DesktopApp, file_path: &Path) -> Result<(), String> {
    let argv = build_exec_argv(&app.exec, file_path);
    let Some((prog, args)) = argv.split_first() else {
        return Err(format!("Could not launch {}.", app.name));
    };
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|_| format!("Could not launch {}.", app.name))
}

pub fn set_default_app_for_mime(desktop_id: &str, mime: &str) -> Result<(), String> {
    if mime.trim().is_empty() {
        return Err("Unknown file type.".to_string());
    }
    let status = Command::new("xdg-mime")
        .args(["default", desktop_id, mime])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "Could not update default app.".to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not update default app.".to_string())
    }
}

fn app_icon_widget(icon_opt: Option<&str>) -> Image {
    let img = if let Some(name) = icon_opt {
        if Path::new(name).is_absolute() && Path::new(name).is_file() {
            Image::from_file(name)
        } else {
            Image::from_icon_name(name)
        }
    } else {
        Image::from_icon_name("application-x-executable-symbolic")
    };
    img.set_pixel_size(22);
    img.set_valign(Align::Center);
    img
}

pub fn build_open_with_card<FC, FL>(
    file_path: &Path,
    mime: &str,
    apps: Vec<DesktopApp>,
    on_close: FC,
    on_launch: FL,
) -> GtkBox
where
    FC: Fn() + 'static,
    FL: Fn(DesktopApp, bool) + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("prompt-dialog-card");
    card.set_size_request(440, -1);

    let on_close = Rc::new(on_close);
    let on_launch = Rc::new(on_launch);

    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    let hdr = GtkBox::new(Orientation::Horizontal, 10);
    let ico = icon_image(classify_icon(file_path, file_path.is_dir()), 36);
    ico.set_valign(Align::Center);

    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);
    let t_lbl = Label::new(Some("Open With"));
    t_lbl.add_css_class("section-title");
    t_lbl.set_halign(Align::Start);
    let s_lbl = Label::new(Some(&format!("{}  •  {}", file_name, mime)));
    s_lbl.add_css_class("section-subtitle");
    s_lbl.set_halign(Align::Start);
    s_lbl.set_ellipsize(pango::EllipsizeMode::Middle);
    s_lbl.set_max_width_chars(38);
    titles.append(&t_lbl);
    titles.append(&s_lbl);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    close_x.set_valign(Align::Start);
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&ico);
    hdr.append(&titles);
    hdr.append(&close_x);

    let search = Entry::new();
    search.add_css_class("gulf-entry");
    search.set_placeholder_text(Some("Filter applications…"));

    let scroll = ScrolledWindow::new();
    scroll.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroll.set_overlay_scrolling(true);
    scroll.set_propagate_natural_height(true);
    scroll.set_min_content_height(160);
    scroll.set_max_content_height(280);
    scroll.add_css_class("quick-look-scroll");

    let list_box = GtkBox::new(Orientation::Vertical, 3);
    list_box.set_margin_top(6);
    list_box.set_margin_bottom(6);
    list_box.set_margin_start(6);
    list_box.set_margin_end(6);
    scroll.set_child(Some(&list_box));

    let set_default_chk = CheckButton::with_label("Always use for this file type");
    set_default_chk.set_halign(Align::Start);

    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_halign(Align::End);
    let cancel_btn = Button::with_label("Cancel");
    cancel_btn.add_css_class("action-btn");
    {
        let cb = on_close.clone();
        cancel_btn.connect_clicked(move |_| cb());
    }
    let open_btn = Button::with_label("Open");
    open_btn.add_css_class("primary-btn");
    open_btn.set_sensitive(false);
    footer.append(&cancel_btn);
    footer.append(&open_btn);

    let (recommended, others) = partition_apps_for_mime(apps, mime);
    let initial_selected = recommended.first().cloned();
    let selected_app: Rc<RefCell<Option<DesktopApp>>> = Rc::new(RefCell::new(initial_selected));
    let rendered_rows: Rc<RefCell<Vec<(String, GtkBox)>>> = Rc::new(RefCell::new(Vec::new()));

    let rebuild_list: Rc<dyn Fn(&str)> = {
        let lb = list_box.clone();
        let rec = recommended.clone();
        let oth = others.clone();
        let sel = selected_app.clone();
        let rows_rc = rendered_rows.clone();
        let ob = open_btn.clone();
        let chk = set_default_chk.clone();
        let launch_cb = on_launch.clone();

        Rc::new(move |query: &str| {
            while let Some(child) = lb.first_child() {
                lb.remove(&child);
            }
            rows_rc.borrow_mut().clear();

            let q = query.trim().to_ascii_lowercase();
            let rec_f: Vec<&DesktopApp> = rec
                .iter()
                .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                .collect();
            let oth_f: Vec<&DesktopApp> = oth
                .iter()
                .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
                .collect();

            let current_id = sel.borrow().as_ref().map(|a| a.desktop_id.clone());
            ob.set_sensitive(current_id.is_some());

            let add_section = |title: &str, items: &[&DesktopApp]| {
                if items.is_empty() {
                    return;
                }
                let hdr_lbl = Label::new(Some(title));
                hdr_lbl.add_css_class("nav-section-header");
                hdr_lbl.set_halign(Align::Start);
                hdr_lbl.set_margin_start(6);
                hdr_lbl.set_margin_top(4);
                lb.append(&hdr_lbl);

                for app in items {
                    let row = GtkBox::new(Orientation::Horizontal, 10);
                    row.add_css_class("open-with-row");
                    row.set_hexpand(true);
                    row.set_valign(Align::Center);
                    gulf_ui::set_css_flag(
                        &row,
                        "selected",
                        current_id.as_deref() == Some(app.desktop_id.as_str()),
                    );

                    let icon = app_icon_widget(app.icon.as_deref());
                    let lbl = Label::new(Some(&app.name));
                    lbl.add_css_class("file-name-label");
                    lbl.set_halign(Align::Start);
                    lbl.set_xalign(0.0);
                    lbl.set_hexpand(true);
                    lbl.set_ellipsize(pango::EllipsizeMode::End);

                    row.append(&icon);
                    row.append(&lbl);

                    let app_c = (*app).clone();
                    let sel_c = sel.clone();
                    let rows_c = rows_rc.clone();
                    let ob_c = ob.clone();
                    let chk_c = chk.clone();
                    let launch_c = launch_cb.clone();
                    let click = GestureClick::new();
                    click.set_button(1);
                    click.connect_pressed(move |_, n_press, _, _| {
                        *sel_c.borrow_mut() = Some(app_c.clone());
                        for (id, w) in rows_c.borrow().iter() {
                            gulf_ui::set_css_flag(w, "selected", id == &app_c.desktop_id);
                        }
                        ob_c.set_sensitive(true);
                        if n_press == 2 {
                            launch_c(app_c.clone(), chk_c.is_active());
                        }
                    });
                    row.add_controller(click);

                    rows_rc.borrow_mut().push((app.desktop_id.clone(), row.clone()));
                    lb.append(&row);
                }
            };

            add_section("RECOMMENDED", &rec_f);
            add_section("ALL APPLICATIONS", &oth_f);

            if rec_f.is_empty() && oth_f.is_empty() {
                let empty = Label::new(Some("No matching applications found."));
                empty.add_css_class("empty-state-sub");
                empty.set_margin_top(28);
                empty.set_halign(Align::Center);
                lb.append(&empty);
            }
        })
    };

    rebuild_list("");

    {
        let rb = rebuild_list.clone();
        search.connect_changed(move |entry| {
            rb(&entry.text());
        });
    }
    {
        let sel = selected_app;
        let chk = set_default_chk.clone();
        let launch_c = on_launch;
        open_btn.connect_clicked(move |_| {
            let chosen = sel.borrow().clone();
            if let Some(app) = chosen {
                launch_c(app, chk.is_active());
            }
        });
    }

    card.append(&hdr);
    card.append(&search);
    card.append(&scroll);
    card.append(&set_default_chk);
    card.append(&footer);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entries_and_skips_hidden_or_non_apps() {
        let valid = "\
[Desktop Entry]
Type=Application
Name=Text Editor
Exec=gnome-text-editor %U
Icon=org.gnome.TextEditor
MimeType=text/plain;text/markdown;
";
        let app = parse_desktop_entry("text.desktop", valid).expect("valid desktop");
        assert_eq!(app.name, "Text Editor");
        assert_eq!(app.exec, "gnome-text-editor %U");
        assert_eq!(app.mime_types, vec!["text/plain", "text/markdown"]);

        let hidden = "\
[Desktop Entry]
Type=Application
Name=Hidden Tool
Exec=hidden-tool
NoDisplay=true
";
        assert!(parse_desktop_entry("hidden.desktop", hidden).is_none());

        let link = "\
[Desktop Entry]
Type=Link
Name=Docs
URL=https://example.com
";
        assert!(parse_desktop_entry("link.desktop", link).is_none());
    }

    #[test]
    fn builds_exec_argv_with_field_codes_and_quotes() {
        let file = Path::new("/home/ali/My Docs/report.pdf");
        assert_eq!(
            build_exec_argv("evince %f", file),
            vec!["evince", "/home/ali/My Docs/report.pdf"]
        );
        assert_eq!(
            build_exec_argv("app --open %U", file),
            vec!["app", "--open", "file:///home/ali/My%20Docs/report.pdf"]
        );
        assert_eq!(
            build_exec_argv("\"my editor\" -w %i", file),
            vec!["my editor", "-w", "/home/ali/My Docs/report.pdf"]
        );
    }

    #[test]
    fn partitions_apps_into_recommended_and_others() {
        let apps = vec![
            DesktopApp {
                desktop_id: "b.desktop".into(),
                name: "Zulu Viewer".into(),
                exec: "zulu %f".into(),
                icon: None,
                mime_types: vec!["image/*".into()],
            },
            DesktopApp {
                desktop_id: "a.desktop".into(),
                name: "Alpha Editor".into(),
                exec: "alpha %f".into(),
                icon: None,
                mime_types: vec!["text/plain".into()],
            },
            DesktopApp {
                desktop_id: "c.desktop".into(),
                name: "Beta Image".into(),
                exec: "beta %f".into(),
                icon: None,
                mime_types: vec!["image/png".into()],
            },
        ];

        let (rec, oth) = partition_apps_for_mime(apps, "image/png");
        assert_eq!(
            rec.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Beta Image", "Zulu Viewer"]
        );
        assert_eq!(
            oth.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Alpha Editor"]
        );
    }
}
