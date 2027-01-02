//! Spacebar Quick Look + Archive Peek — instant frosted in-window preview with zero external apps.

use crate::fs_ops::{format_modified, format_size, is_archive, list_archive_entries, spawn_bg};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    gdk, gdk_pixbuf, Align, Box as GtkBox, Button, ContentFit, Image, Label, Orientation,
    Overflow, Picture, PolicyType, ScrolledWindow, TextView, WrapMode,
};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const TEXT_PREVIEW_MAX_BYTES: usize = 32 * 1024;
pub const ARCHIVE_PEEK_MAX_ENTRIES: usize = 200;
pub const IMAGE_PREVIEW_MAX_W: i32 = 760;
pub const IMAGE_PREVIEW_MAX_H: i32 = 480;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Image,
    Text,
    Archive,
    Other,
}

pub fn is_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif"
            )
        })
        .unwrap_or(false)
}

pub fn is_text_ext(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        return matches!(
            ext.to_ascii_lowercase().as_str(),
            "txt"
                | "md"
                | "rs"
                | "json"
                | "kdl"
                | "toml"
                | "py"
                | "sh"
                | "css"
                | "html"
                | "htm"
                | "yml"
                | "yaml"
                | "js"
                | "ts"
                | "c"
                | "h"
                | "cpp"
                | "hpp"
                | "go"
                | "ini"
                | "conf"
                | "cfg"
                | "log"
                | "xml"
                | "sql"
                | "csv"
                | "desktop"
                | "service"
        );
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "readme" | "license" | "makefile" | "containerfile" | "dockerfile" | "agents.md"
    )
}

pub fn classify_preview(path: &Path) -> PreviewKind {
    if path.is_dir() {
        return PreviewKind::Other;
    }
    if is_archive(path) {
        PreviewKind::Archive
    } else if is_image_ext(path) {
        PreviewKind::Image
    } else if is_text_ext(path) {
        PreviewKind::Text
    } else {
        PreviewKind::Other
    }
}

/// Reads up to `max_bytes` UTF-8 safely from `path`. Returns `(text, truncated)`.
pub fn read_text_preview(path: &Path, max_bytes: usize) -> Result<(String, bool), String> {
    let mut file = File::open(path).map_err(|_| "Could not open file for preview.".to_string())?;
    let mut buf = vec![0u8; max_bytes + 1];
    let n = file
        .read(&mut buf)
        .map_err(|_| "Could not read file contents.".to_string())?;
    let truncated = n > max_bytes;
    let slice = &buf[..n.min(max_bytes)];
    if slice.contains(&0u8) {
        return Err("Binary file — open externally to inspect.".to_string());
    }
    let text = String::from_utf8_lossy(slice).to_string();
    Ok((text, truncated))
}

/// Thread-safe raw image pixel buffer decoded off the GTK main thread.
#[derive(Debug)]
pub struct ThumbPixels {
    pub width: i32,
    pub height: i32,
    pub rowstride: i32,
    pub has_alpha: bool,
    pub data: Vec<u8>,
}

impl ThumbPixels {
    pub fn into_texture(self) -> gdk::MemoryTexture {
        let format = if self.has_alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        let bytes = glib::Bytes::from_owned(self.data);
        gdk::MemoryTexture::new(
            self.width,
            self.height,
            format,
            &bytes,
            self.rowstride as usize,
        )
    }
}

/// Decodes a scaled image thumbnail on a background worker thread using `Pixbuf::from_file_at_scale`.
/// Returns raw pixel bytes plus optional original `(width, height)`.
pub fn decode_scaled_image(
    path: &Path,
    max_w: i32,
    max_h: i32,
) -> Result<(ThumbPixels, Option<(i32, i32)>), String> {
    let orig_dims = gdk_pixbuf::Pixbuf::file_info(path).map(|(_, w, h)| (w, h));
    let pb = gdk_pixbuf::Pixbuf::from_file_at_scale(path, max_w, max_h, true)
        .map_err(|_| "Could not decode image preview.".to_string())?;
    let width = pb.width();
    let height = pb.height();
    let rowstride = pb.rowstride();
    let has_alpha = pb.has_alpha();
    let bpp: usize = if has_alpha { 4 } else { 3 };
    if width <= 0 || height <= 0 || rowstride <= 0 {
        return Err("Invalid image dimensions.".to_string());
    }
    let min_row = (width as usize).saturating_mul(bpp);
    if (rowstride as usize) < min_row {
        return Err("Invalid image rowstride.".to_string());
    }
    let required_len = ((height - 1) as usize)
        .saturating_mul(rowstride as usize)
        .saturating_add(min_row);
    let data = pb.read_pixel_bytes().to_vec();
    if data.len() < required_len {
        return Err("Truncated image pixel buffer.".to_string());
    }
    Ok((
        ThumbPixels {
            width,
            height,
            rowstride,
            has_alpha,
            data,
        },
        orig_dims,
    ))
}

pub fn build_quick_look_card<FC, FO, FE>(
    path: &Path,
    on_close: FC,
    on_open: FO,
    on_extract: FE,
) -> GtkBox
where
    FC: Fn() + 'static,
    FO: Fn(PathBuf) + 'static,
    FE: Fn(PathBuf) + 'static,
{
    let card = GtkBox::new(Orientation::Vertical, 12);
    card.add_css_class("quick-look-card");
    card.set_halign(Align::Center);
    card.set_valign(Align::Center);
    card.set_size_request(520, -1);

    let on_close = Rc::new(on_close);
    let kind = classify_preview(path);
    let meta = fs::metadata(path).ok();
    let size_text = meta
        .as_ref()
        .map(|m| {
            if m.is_dir() {
                "Folder".to_string()
            } else {
                format_size(m.len())
            }
        })
        .unwrap_or_else(|| "—".to_string());
    let modified_text = format_modified(meta.as_ref().and_then(|m| m.modified().ok()));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Preview");

    // Header
    let hdr = GtkBox::new(Orientation::Horizontal, 10);
    let titles = GtkBox::new(Orientation::Vertical, 2);
    titles.set_hexpand(true);

    let title_lbl = Label::new(Some(file_name));
    title_lbl.add_css_class("section-title");
    title_lbl.set_halign(Align::Start);
    title_lbl.set_xalign(0.0);
    title_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
    title_lbl.set_max_width_chars(48);

    let meta_lbl = Label::new(Some(&format!("{}  •  Modified {}", size_text, modified_text)));
    meta_lbl.add_css_class("quick-look-meta");
    meta_lbl.set_halign(Align::Start);
    meta_lbl.set_xalign(0.0);

    titles.append(&title_lbl);
    titles.append(&meta_lbl);

    let close_x = Button::with_label("×");
    close_x.add_css_class("window-close-btn");
    close_x.set_valign(Align::Start);
    {
        let cb = on_close.clone();
        close_x.connect_clicked(move |_| cb());
    }
    hdr.append(&titles);
    hdr.append(&close_x);
    card.append(&hdr);

    // Body
    let body = GtkBox::new(Orientation::Vertical, 8);
    body.set_halign(Align::Fill);
    body.set_hexpand(true);
    card.append(&body);

    match kind {
        PreviewKind::Image => {
            let loading = Label::new(Some("Loading preview…"));
            loading.add_css_class("quick-look-meta");
            loading.set_margin_top(28);
            loading.set_margin_bottom(28);
            body.append(&loading);

            let path_bg = path.to_path_buf();
            let body_c = body.clone();
            let meta_c = meta_lbl.clone();
            let size_c = size_text.clone();
            let mod_c = modified_text.clone();
            spawn_bg(
                move || decode_scaled_image(&path_bg, IMAGE_PREVIEW_MAX_W, IMAGE_PREVIEW_MAX_H),
                move |res| {
                    while let Some(child) = body_c.first_child() {
                        body_c.remove(&child);
                    }
                    match res {
                        Ok((pixels, dims)) => {
                            if let Some((w, h)) = dims {
                                meta_c.set_text(&format!(
                                    "{} × {} px  •  {}  •  Modified {}",
                                    w, h, size_c, mod_c
                                ));
                            }
                            let tex = pixels.into_texture();
                            let frame = GtkBox::new(Orientation::Vertical, 0);
                            frame.add_css_class("file-thumb-frame");
                            frame.set_overflow(Overflow::Hidden);
                            frame.set_halign(Align::Center);
                            let pic = Picture::for_paintable(&tex);
                            pic.set_content_fit(ContentFit::Contain);
                            pic.set_can_shrink(true);
                            pic.set_size_request(
                                tex.width().min(IMAGE_PREVIEW_MAX_W),
                                tex.height().min(IMAGE_PREVIEW_MAX_H),
                            );
                            frame.append(&pic);
                            body_c.append(&frame);
                        }
                        Err(err) => {
                            let msg = Label::new(Some(&err));
                            msg.add_css_class("quick-look-meta");
                            msg.set_margin_top(20);
                            msg.set_margin_bottom(20);
                            body_c.append(&msg);
                        }
                    }
                },
            );
        }
        PreviewKind::Text => {
            let loading = Label::new(Some("Reading file…"));
            loading.add_css_class("quick-look-meta");
            loading.set_margin_top(20);
            loading.set_margin_bottom(20);
            body.append(&loading);

            let path_bg = path.to_path_buf();
            let body_c = body.clone();
            spawn_bg(
                move || read_text_preview(&path_bg, TEXT_PREVIEW_MAX_BYTES),
                move |res| {
                    while let Some(child) = body_c.first_child() {
                        body_c.remove(&child);
                    }
                    match res {
                        Ok((text, truncated)) => {
                            let scroll = ScrolledWindow::new();
                            scroll.add_css_class("quick-look-scroll");
                            scroll.set_policy(PolicyType::Automatic, PolicyType::Automatic);
                            scroll.set_overlay_scrolling(true);
                            scroll.set_size_request(640, 360);

                            let view = TextView::new();
                            view.add_css_class("quick-look-code");
                            view.set_editable(false);
                            view.set_cursor_visible(false);
                            view.set_monospace(true);
                            view.set_wrap_mode(WrapMode::None);
                            view.set_left_margin(12);
                            view.set_right_margin(12);
                            view.set_top_margin(10);
                            view.set_bottom_margin(10);
                            view.buffer().set_text(&text);

                            scroll.set_child(Some(&view));
                            body_c.append(&scroll);

                            if truncated {
                                let hint = Label::new(Some("Showing first 32 KB."));
                                hint.add_css_class("quick-look-meta");
                                hint.set_halign(Align::Start);
                                body_c.append(&hint);
                            }
                        }
                        Err(err) => {
                            let msg = Label::new(Some(&err));
                            msg.add_css_class("quick-look-meta");
                            msg.set_margin_top(20);
                            msg.set_margin_bottom(20);
                            body_c.append(&msg);
                        }
                    }
                },
            );
        }
        PreviewKind::Archive => {
            let loading = Label::new(Some("Inspecting archive contents…"));
            loading.add_css_class("quick-look-meta");
            loading.set_margin_top(20);
            loading.set_margin_bottom(20);
            body.append(&loading);

            let path_bg = path.to_path_buf();
            let body_c = body.clone();
            spawn_bg(
                move || list_archive_entries(&path_bg),
                move |res| {
                    while let Some(child) = body_c.first_child() {
                        body_c.remove(&child);
                    }
                    match res {
                        Ok(entries) => {
                            let total = entries.len();
                            let shown: Vec<&str> = entries
                                .iter()
                                .take(ARCHIVE_PEEK_MAX_ENTRIES)
                                .map(String::as_str)
                                .collect();
                            let summary = Label::new(Some(&if total > ARCHIVE_PEEK_MAX_ENTRIES {
                                format!(
                                    "Archive Peek — showing first {} of {} items",
                                    ARCHIVE_PEEK_MAX_ENTRIES, total
                                )
                            } else {
                                format!(
                                    "Archive Peek — {} {}",
                                    total,
                                    if total == 1 { "item" } else { "items" }
                                )
                            }));
                            summary.add_css_class("tidy-stat-pill");
                            summary.set_halign(Align::Start);
                            body_c.append(&summary);

                            let scroll = ScrolledWindow::new();
                            scroll.add_css_class("quick-look-scroll");
                            scroll.set_policy(PolicyType::Automatic, PolicyType::Automatic);
                            scroll.set_overlay_scrolling(true);
                            scroll.set_size_request(580, 310);

                            let view = TextView::new();
                            view.add_css_class("quick-look-code");
                            view.set_editable(false);
                            view.set_cursor_visible(false);
                            view.set_monospace(true);
                            view.set_left_margin(12);
                            view.set_right_margin(12);
                            view.set_top_margin(10);
                            view.set_bottom_margin(10);
                            view.buffer().set_text(&shown.join("\n"));

                            scroll.set_child(Some(&view));
                            body_c.append(&scroll);
                        }
                        Err(err) => {
                            let msg = Label::new(Some(&err));
                            msg.add_css_class("quick-look-meta");
                            body_c.append(&msg);
                        }
                    }
                },
            );
        }
        PreviewKind::Other => {
            let row = GtkBox::new(Orientation::Horizontal, 16);
            row.set_margin_top(10);
            row.set_margin_bottom(10);

            let icon_name = if path.is_dir() {
                "folder-symbolic"
            } else {
                "text-x-generic-symbolic"
            };
            let icon = Image::from_icon_name(icon_name);
            icon.set_pixel_size(56);
            icon.set_valign(Align::Center);

            let details = GtkBox::new(Orientation::Vertical, 4);
            details.set_hexpand(true);
            let kind_lbl = Label::new(Some(if path.is_dir() {
                "Type: Folder"
            } else {
                "Type: File"
            }));
            kind_lbl.add_css_class("file-name-label");
            kind_lbl.set_halign(Align::Start);

            let path_lbl = Label::new(Some(&path.to_string_lossy()));
            path_lbl.add_css_class("quick-look-meta");
            path_lbl.set_halign(Align::Start);
            path_lbl.set_wrap(true);
            path_lbl.set_max_width_chars(52);
            path_lbl.set_selectable(true);

            details.append(&kind_lbl);
            details.append(&path_lbl);
            row.append(&icon);
            row.append(&details);
            body.append(&row);
        }
    }

    // Footer
    let footer = GtkBox::new(Orientation::Horizontal, 8);
    footer.set_margin_top(4);

    let hint = Label::new(Some("Press Space or Esc to close"));
    hint.add_css_class("quick-look-meta");
    hint.set_hexpand(true);
    hint.set_halign(Align::Start);
    footer.append(&hint);

    if kind == PreviewKind::Archive {
        let extract_btn = Button::with_label("Smart Extract");
        extract_btn.add_css_class("action-btn");
        let p_ext = path.to_path_buf();
        let close_ext = on_close.clone();
        extract_btn.connect_clicked(move |_| {
            close_ext();
            on_extract(p_ext.clone());
        });
        footer.append(&extract_btn);
    }

    let open_btn = Button::with_label("Open");
    open_btn.add_css_class("primary-btn");
    let p_open = path.to_path_buf();
    let close_open = on_close.clone();
    open_btn.connect_clicked(move |_| {
        close_open();
        on_open(p_open.clone());
    });
    footer.append(&open_btn);

    card.append(&footer);
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn classifies_preview_kinds() {
        assert_eq!(classify_preview(Path::new("photo.webp")), PreviewKind::Image);
        assert_eq!(classify_preview(Path::new("main.rs")), PreviewKind::Text);
        assert_eq!(classify_preview(Path::new("config.kdl")), PreviewKind::Text);
        assert_eq!(classify_preview(Path::new("bundle.tar.gz")), PreviewKind::Archive);
        assert_eq!(classify_preview(Path::new("pack.zip")), PreviewKind::Archive);
        assert_eq!(classify_preview(Path::new("movie.mkv")), PreviewKind::Other);
    }

    #[test]
    fn reads_and_truncates_text_preview() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-files-ql-{}", nonce));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("sample.txt");
        fs::write(&file, "hello world!").expect("write sample");

        let (full, trunc) = read_text_preview(&file, 64).expect("read full");
        assert_eq!(full, "hello world!");
        assert!(!trunc);

        let (short, trunc2) = read_text_preview(&file, 5).expect("read short");
        assert_eq!(short, "hello");
        assert!(trunc2);

        let bin = dir.join("bin.dat");
        fs::write(&bin, [0u8, 1u8, 2u8]).expect("write bin");
        assert!(read_text_preview(&bin, 16).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
