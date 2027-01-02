//! Cohesive built-in Gulf OS vector icon set for Grid & List views.
//!
//! Renders embedded SVGs via `gdk_pixbuf::PixbufLoader` into cached
//! `gdk::MemoryTexture` instances (zero deprecated `Texture::for_pixbuf`).

use gtk4::gdk_pixbuf::prelude::PixbufLoaderExt;
use gtk4::glib;
use gtk4::{gdk, gdk_pixbuf, Image};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    // Folders
    FolderGeneric,
    FolderDownloads,
    FolderDocuments,
    FolderPictures,
    FolderMusic,
    FolderVideos,
    FolderCode,
    // Files
    FileCode,
    FilePdf,
    FileDocument,
    FileSpreadsheet,
    FileText,
    FileArchive,
    FileImage,
    FileAudio,
    FileVideo,
    FileGeneric,
}

impl IconKind {
    #[cfg(test)]
    pub const ALL: [IconKind; 17] = [
        IconKind::FolderGeneric,
        IconKind::FolderDownloads,
        IconKind::FolderDocuments,
        IconKind::FolderPictures,
        IconKind::FolderMusic,
        IconKind::FolderVideos,
        IconKind::FolderCode,
        IconKind::FileCode,
        IconKind::FilePdf,
        IconKind::FileDocument,
        IconKind::FileSpreadsheet,
        IconKind::FileText,
        IconKind::FileArchive,
        IconKind::FileImage,
        IconKind::FileAudio,
        IconKind::FileVideo,
        IconKind::FileGeneric,
    ];

    pub const fn fallback_symbolic(self) -> &'static str {
        match self {
            IconKind::FolderDownloads => "folder-download-symbolic",
            IconKind::FolderDocuments => "folder-documents-symbolic",
            IconKind::FolderPictures => "folder-pictures-symbolic",
            IconKind::FolderMusic => "folder-music-symbolic",
            IconKind::FolderVideos => "folder-videos-symbolic",
            IconKind::FolderCode | IconKind::FolderGeneric => "folder-symbolic",
            IconKind::FileArchive => "package-x-generic-symbolic",
            IconKind::FileImage => "image-x-generic-symbolic",
            IconKind::FileAudio => "audio-x-generic-symbolic",
            IconKind::FileVideo => "video-x-generic-symbolic",
            IconKind::FileCode => "text-x-script-symbolic",
            IconKind::FilePdf
            | IconKind::FileDocument
            | IconKind::FileSpreadsheet
            | IconKind::FileText
            | IconKind::FileGeneric => "text-x-generic-symbolic",
        }
    }
}

pub fn classify_icon(path: &Path, is_dir: bool) -> IconKind {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if is_dir {
        return match name.as_str() {
            "downloads" => IconKind::FolderDownloads,
            "documents" | "docs" => IconKind::FolderDocuments,
            "pictures" | "photos" => IconKind::FolderPictures,
            "music" | "audio" => IconKind::FolderMusic,
            "videos" | "movies" => IconKind::FolderVideos,
            "code" | "projects" | "gulfos" | "src" | "repos" | "dev" => IconKind::FolderCode,
            _ => IconKind::FolderGeneric,
        };
    }

    if name.ends_with(".tar.gz")
        || name.ends_with(".tar.xz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tar.zst")
        || name.ends_with(".tgz")
    {
        return IconKind::FileArchive;
    }

    if matches!(
        name.as_str(),
        "readme" | "license" | "makefile" | "containerfile" | "dockerfile"
    ) {
        return IconKind::FileText;
    }

    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    match ext {
        "rs" | "sh" | "bash" | "zsh" | "py" | "lua" | "js" | "ts" | "jsx" | "tsx" | "json"
        | "kdl" | "toml" | "yaml" | "yml" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "kt"
        | "html" | "htm" | "css" | "xml" | "sql" => IconKind::FileCode,
        "pdf" => IconKind::FilePdf,
        "doc" | "docx" | "odt" | "rtf" | "ppt" | "pptx" | "odp" | "epub" => IconKind::FileDocument,
        "xlsx" | "xls" | "csv" | "ods" => IconKind::FileSpreadsheet,
        "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "desktop" | "service" => {
            IconKind::FileText
        }
        "zip" | "tar" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" => IconKind::FileArchive,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" | "heic" => {
            IconKind::FileImage
        }
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => IconKind::FileAudio,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "flv" => IconKind::FileVideo,
        _ => IconKind::FileGeneric,
    }
}

pub fn file_type_label(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return "Folder".to_string();
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".tar.gz")
        || name.ends_with(".tar.xz")
        || name.ends_with(".tar.bz2")
        || name.ends_with(".tar.zst")
    {
        return "TAR Archive".to_string();
    }
    let ext = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    match ext {
        "rs" => "Rust Source",
        "py" => "Python Script",
        "sh" | "bash" | "zsh" => "Shell Script",
        "lua" => "Lua Script",
        "js" => "JavaScript",
        "ts" => "TypeScript",
        "json" => "JSON Data",
        "toml" => "TOML Config",
        "kdl" => "KDL Config",
        "yaml" | "yml" => "YAML Config",
        "html" | "htm" => "HTML Page",
        "css" => "Stylesheet",
        "pdf" => "PDF Document",
        "doc" | "docx" | "odt" => "Document",
        "ppt" | "pptx" | "odp" => "Presentation",
        "xlsx" | "xls" | "ods" => "Spreadsheet",
        "csv" => "CSV Table",
        "md" => "Markdown",
        "txt" => "Text File",
        "log" => "Log File",
        "zip" => "ZIP Archive",
        "tgz" | "tar" => "TAR Archive",
        "7z" => "7-Zip Archive",
        "rar" => "RAR Archive",
        "png" => "PNG Image",
        "jpg" | "jpeg" => "JPEG Image",
        "webp" => "WebP Image",
        "gif" => "GIF Image",
        "svg" => "SVG Vector",
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" => "Audio",
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => "Video",
        "rpm" | "deb" | "flatpak" | "appimage" => "Installer",
        "iso" => "Disk Image",
        _ => match classify_icon(path, false) {
            IconKind::FileCode => "Code",
            IconKind::FileDocument => "Document",
            IconKind::FileSpreadsheet => "Spreadsheet",
            IconKind::FileArchive => "Archive",
            IconKind::FileImage => "Image",
            IconKind::FileText => "Text File",
            _ => "File",
        },
    }
    .to_string()
}

fn folder_svg(emblem: &str, top_color: &str, bot_color: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
  <defs>
    <linearGradient id="fb" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="{top}"/>
      <stop offset="1" stop-color="{bot}"/>
    </linearGradient>
    <linearGradient id="ff" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#38bdf8"/>
      <stop offset="0.45" stop-color="#0ea5e9"/>
      <stop offset="1" stop-color="#0d9488"/>
    </linearGradient>
    <linearGradient id="sh" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff" stop-opacity="0.42"/>
      <stop offset="1" stop-color="#ffffff" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <path d="M8 17c0-3.3 2.7-6 6-6h12.2c1.9 0 3.7.9 4.8 2.4L33.5 17H50c3.3 0 6 2.7 6 6v8H8V17z" fill="url(#fb)"/>
  <rect x="6" y="21" width="52" height="33" rx="7" fill="url(#ff)"/>
  <path d="M13 21h38c3.9 0 7 3.1 7 7v4c-16 6-36 6-52 0v-4c0-3.9 3.1-7 7-7z" fill="url(#sh)"/>
  <rect x="6.6" y="21.6" width="50.8" height="31.8" rx="6.5" fill="none" stroke="#ffffff" stroke-opacity="0.45" stroke-width="1.2"/>
  {emblem}
</svg>"##,
        top = top_color,
        bot = bot_color,
        emblem = emblem,
    )
}

fn doc_svg(badge_bg: &str, badge_label: &str, accent_fold: &str) -> String {
    let badge = if badge_label.is_empty() {
        r##"<rect x="20" y="30" width="24" height="3.2" rx="1.6" fill="#cbd5e1"/>
  <rect x="20" y="37" width="19" height="3.2" rx="1.6" fill="#cbd5e1"/>
  <rect x="20" y="44" width="15" height="3.2" rx="1.6" fill="#e2e8f0"/>"##
            .to_string()
    } else {
        format!(
            r##"<rect x="17" y="33" width="30" height="15" rx="4.5" fill="{bg}"/>
  <text x="32" y="43.8" text-anchor="middle" font-family="sans-serif" font-size="9.5" font-weight="700" fill="#ffffff">{lbl}</text>"##,
            bg = badge_bg,
            lbl = badge_label,
        )
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
  <defs>
    <linearGradient id="pg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="1" stop-color="#eef2f6"/>
    </linearGradient>
  </defs>
  <path d="M16 7h22l12 12v34c0 3.3-2.7 6-6 6H16c-3.3 0-6-2.7-6-6V13c0-3.3 2.7-6 6-6z" transform="translate(2 -1)" fill="url(#pg)" stroke="#cbd5e1" stroke-width="1.3"/>
  <path d="M40 6l12 12h-8c-2.2 0-4-1.8-4-4V6z" fill="{fold}"/>
  <rect x="20" y="21" width="18" height="2.8" rx="1.4" fill="#cbd5e1"/>
  <rect x="20" y="26.5" width="24" height="2.8" rx="1.4" fill="#e2e8f0"/>
  {badge}
</svg>"##,
        fold = accent_fold,
        badge = badge,
    )
}

pub fn icon_svg(kind: IconKind) -> String {
    match kind {
        IconKind::FolderGeneric => folder_svg("", "#0284c7", "#0f766e"),
        IconKind::FolderDownloads => folder_svg(
            r##"<path d="M32 30v13m0 0l-5.5-5.5M32 43l5.5-5.5M24 47h16" fill="none" stroke="#ffffff" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>"##,
            "#059669",
            "#047857",
        ),
        IconKind::FolderDocuments => folder_svg(
            r##"<rect x="25" y="30" width="14" height="17" rx="2.5" fill="none" stroke="#ffffff" stroke-width="2.4"/><path d="M28.5 36h7M28.5 40.5h5" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"/>"##,
            "#2563eb",
            "#1d4ed8",
        ),
        IconKind::FolderPictures => folder_svg(
            r##"<rect x="23" y="30" width="18" height="15" rx="2.5" fill="none" stroke="#ffffff" stroke-width="2.3"/><circle cx="28.5" cy="35" r="2" fill="#ffffff"/><path d="M24 43l4.5-4.5 3.5 3.5 3-3 5 4" fill="none" stroke="#ffffff" stroke-width="2.2" stroke-linejoin="round"/>"##,
            "#7c3aed",
            "#5b21b6",
        ),
        IconKind::FolderMusic => folder_svg(
            r##"<path d="M30 43V32l9-2v11" fill="none" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/><circle cx="27.5" cy="43.5" r="3" fill="#ffffff"/><circle cx="36.5" cy="41.5" r="3" fill="#ffffff"/>"##,
            "#d97706",
            "#b45309",
        ),
        IconKind::FolderVideos => folder_svg(
            r##"<rect x="22" y="30" width="20" height="15" rx="3" fill="none" stroke="#ffffff" stroke-width="2.4"/><path d="M30 34l6.5 3.5L30 41V34z" fill="#ffffff"/>"##,
            "#0284c7",
            "#0369a1",
        ),
        IconKind::FolderCode => folder_svg(
            r##"<path d="M28 33l-5 4.5 5 4.5M36 33l5 4.5-5 4.5M33.5 31.5l-3 12" fill="none" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>"##,
            "#4f46e5",
            "#3730a3",
        ),
        IconKind::FileCode => doc_svg("#4f46e5", "CODE", "#c7d2fe"),
        IconKind::FilePdf => doc_svg("#dc2626", "PDF", "#fecaca"),
        IconKind::FileDocument => doc_svg("#2563eb", "DOC", "#bfdbfe"),
        IconKind::FileSpreadsheet => doc_svg("#059669", "XLS", "#a7f3d0"),
        IconKind::FileText => doc_svg("#475569", "TXT", "#cbd5e1"),
        IconKind::FileArchive => doc_svg("#d97706", "ZIP", "#fde68a"),
        IconKind::FileImage => doc_svg("#7c3aed", "IMG", "#ddd6fe"),
        IconKind::FileAudio => doc_svg("#db2777", "AUD", "#fbcfe8"),
        IconKind::FileVideo => doc_svg("#0284c7", "VID", "#bae6fd"),
        IconKind::FileGeneric => doc_svg("#64748b", "", "#cbd5e1"),
    }
}

thread_local! {
    static ICON_CACHE: RefCell<HashMap<(IconKind, i32), gdk::MemoryTexture>> =
        RefCell::new(HashMap::new());
}

fn render_svg_texture(kind: IconKind, render_px: i32) -> Option<gdk::MemoryTexture> {
    if render_px <= 0 {
        return None;
    }
    let svg = icon_svg(kind);
    let loader = gdk_pixbuf::PixbufLoader::with_mime_type("image/svg+xml").ok()?;
    loader.set_size(render_px, render_px);
    let write_ok = loader.write(svg.as_bytes()).is_ok();
    let close_ok = loader.close().is_ok();
    if !write_ok || !close_ok {
        return None;
    }
    let pb = loader.pixbuf()?;
    let width = pb.width();
    let height = pb.height();
    let rowstride = pb.rowstride();
    let has_alpha = pb.has_alpha();
    let bpp: usize = if has_alpha { 4 } else { 3 };
    if width <= 0 || height <= 0 || rowstride <= 0 {
        return None;
    }
    let min_row = (width as usize).saturating_mul(bpp);
    if (rowstride as usize) < min_row {
        return None;
    }
    let required_len = ((height - 1) as usize)
        .saturating_mul(rowstride as usize)
        .saturating_add(min_row);
    let raw = pb.read_pixel_bytes();
    if raw.len() < required_len {
        return None;
    }
    let format = if has_alpha {
        gdk::MemoryFormat::R8g8b8a8
    } else {
        gdk::MemoryFormat::R8g8b8
    };
    let bytes = glib::Bytes::from_owned(raw.to_vec());
    Some(gdk::MemoryTexture::new(
        width,
        height,
        format,
        &bytes,
        rowstride as usize,
    ))
}

/// Returns a crisp cached vector `gtk4::Image` at `display_px` (rendered at 2× for sharpness).
pub fn icon_image(kind: IconKind, display_px: i32) -> Image {
    let tex_opt = ICON_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(existing) = map.get(&(kind, display_px)) {
            return Some(existing.clone());
        }
        let tex = render_svg_texture(kind, (display_px * 2).max(24))?;
        map.insert((kind, display_px), tex.clone());
        Some(tex)
    });

    let img = if let Some(tex) = tex_opt {
        Image::from_paintable(Some(&tex))
    } else {
        Image::from_icon_name(kind.fallback_symbolic())
    };
    img.set_pixel_size(display_px);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_folders_and_file_categories() {
        assert_eq!(classify_icon(Path::new("/home/u/Downloads"), true), IconKind::FolderDownloads);
        assert_eq!(classify_icon(Path::new("/home/u/Documents"), true), IconKind::FolderDocuments);
        assert_eq!(classify_icon(Path::new("/home/u/Pictures"), true), IconKind::FolderPictures);
        assert_eq!(classify_icon(Path::new("/home/u/Music"), true), IconKind::FolderMusic);
        assert_eq!(classify_icon(Path::new("/home/u/Videos"), true), IconKind::FolderVideos);
        assert_eq!(classify_icon(Path::new("/home/u/Projects"), true), IconKind::FolderCode);
        assert_eq!(classify_icon(Path::new("/home/u/Misc"), true), IconKind::FolderGeneric);

        assert_eq!(classify_icon(Path::new("main.rs"), false), IconKind::FileCode);
        assert_eq!(classify_icon(Path::new("script.lua"), false), IconKind::FileCode);
        assert_eq!(classify_icon(Path::new("config.kdl"), false), IconKind::FileCode);
        assert_eq!(classify_icon(Path::new("REPORT.PDF"), false), IconKind::FilePdf);
        assert_eq!(classify_icon(Path::new("letter.docx"), false), IconKind::FileDocument);
        assert_eq!(classify_icon(Path::new("budget.xlsx"), false), IconKind::FileSpreadsheet);
        assert_eq!(classify_icon(Path::new("data.csv"), false), IconKind::FileSpreadsheet);
        assert_eq!(classify_icon(Path::new("app.log"), false), IconKind::FileText);
        assert_eq!(classify_icon(Path::new("backup.tar.gz"), false), IconKind::FileArchive);
        assert_eq!(classify_icon(Path::new("archive.7z"), false), IconKind::FileArchive);
        assert_eq!(classify_icon(Path::new("shot.webp"), false), IconKind::FileImage);
        assert_eq!(classify_icon(Path::new("song.opus"), false), IconKind::FileAudio);
        assert_eq!(classify_icon(Path::new("movie.mp4"), false), IconKind::FileVideo);
        assert_eq!(classify_icon(Path::new("blob.bin"), false), IconKind::FileGeneric);
    }

    #[test]
    fn generates_valid_svg_for_every_icon_kind() {
        for kind in IconKind::ALL {
            let svg = icon_svg(kind);
            assert!(svg.contains("<svg"), "missing <svg for {:?}", kind);
            assert!(svg.contains("</svg>"), "missing </svg> for {:?}", kind);
        }
        assert_eq!(file_type_label(Path::new("any"), true), "Folder");
        assert_eq!(file_type_label(Path::new("a.pdf"), false), "PDF Document");
        assert_eq!(file_type_label(Path::new("a.rs"), false), "Rust Source");
        assert_eq!(file_type_label(Path::new("a.tar.gz"), false), "TAR Archive");
    }
}
