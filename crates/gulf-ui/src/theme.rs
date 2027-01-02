//! Shared appearance configuration, persistence, live CSS providers, and file watcher.

use crate::css;
use crate::tokens::{AccentPreset, SurfaceMode};
use gtk4::{gdk, glib, CssProvider};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const GREETER_STATE_DIR: &str = "/var/lib/gulf-os/greeter-state";
const WATCH_INTERVAL_MS: u64 = 500;

fn default_glass_style() -> String {
    "clear".to_string()
}
fn default_theme_mode() -> String {
    "light".to_string()
}
fn default_accent_color() -> String {
    "teal".to_string()
}
fn default_dock_size() -> String {
    "normal".to_string()
}
fn default_clock_font() -> String {
    "Montserrat".to_string()
}
fn default_true() -> bool {
    true
}

pub fn normalize_accent(raw: &str) -> &'static str {
    AccentPreset::from_str_lossy(raw).as_str()
}

pub fn normalize_theme_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "midnight" | "dark" => "midnight",
        "auto" => "auto",
        _ => "light",
    }
}

pub fn normalize_glass_style(raw: &str) -> &'static str {
    if raw.trim().eq_ignore_ascii_case("tinted") {
        "tinted"
    } else {
        "clear"
    }
}

pub fn normalize_dock_size(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "compact" => "compact",
        "large" => "large",
        _ => "normal",
    }
}

/// Shared Gulf OS appearance configuration backed by `~/.config/gulf-os/appearance.json`.
///
/// Every field uses `#[serde(default)]` for 100% backwards compatibility with
/// partial or older user configuration files.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppearanceConfig {
    #[serde(default = "default_glass_style")]
    pub glass_style: String,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default)]
    pub wallpaper_path: Option<String>,
    #[serde(default = "default_dock_size")]
    pub dock_size: String,
    #[serde(default = "default_true")]
    pub show_widget_clock: bool,
    #[serde(default = "default_true")]
    pub show_widget_weather: bool,
    #[serde(default = "default_true")]
    pub show_widget_stats: bool,
    #[serde(default = "default_true")]
    pub show_widget_tasks: bool,
    #[serde(default = "default_true")]
    pub clock_24h: bool,
    #[serde(default)]
    pub reduced_motion: bool,
    #[serde(default = "default_clock_font", alias = "login_clock_font")]
    pub clock_font: String,
    #[serde(default)]
    pub eye_break_reminder: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            glass_style: default_glass_style(),
            theme_mode: default_theme_mode(),
            accent_color: default_accent_color(),
            wallpaper_path: None,
            dock_size: default_dock_size(),
            show_widget_clock: true,
            show_widget_weather: true,
            show_widget_stats: true,
            show_widget_tasks: true,
            clock_24h: true,
            reduced_motion: false,
            clock_font: default_clock_font(),
            eye_break_reminder: false,
        }
    }
}

impl AppearanceConfig {
    /// Normalizes string fields to their canonical Gulf OS values.
    pub fn normalize(&mut self) {
        self.theme_mode = normalize_theme_mode(&self.theme_mode).to_string();
        self.accent_color = normalize_accent(&self.accent_color).to_string();
        self.glass_style = normalize_glass_style(&self.glass_style).to_string();
        self.dock_size = normalize_dock_size(&self.dock_size).to_string();
        if self
            .wallpaper_path
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(false)
        {
            self.wallpaper_path = None;
        }
    }

    pub fn is_dark_at_hour(&self, hour: i32) -> bool {
        match normalize_theme_mode(&self.theme_mode) {
            "midnight" => true,
            "auto" => hour >= 19 || hour < 6,
            _ => false,
        }
    }

    pub fn is_dark(&self) -> bool {
        let hour = glib::DateTime::now_local()
            .map(|dt| dt.hour())
            .unwrap_or(12);
        self.is_dark_at_hour(hour)
    }

    pub fn accent(&self) -> AccentPreset {
        AccentPreset::from_str_lossy(&self.accent_color)
    }

    pub fn surface_mode_at_hour(&self, hour: i32) -> SurfaceMode {
        let is_dark = self.is_dark_at_hour(hour);
        let is_tinted = normalize_glass_style(&self.glass_style) == "tinted";
        match (is_dark, is_tinted) {
            (false, false) => SurfaceMode::Clear,
            (false, true) => SurfaceMode::Tinted,
            (true, false) => SurfaceMode::Midnight,
            (true, true) => SurfaceMode::MidnightTinted,
        }
    }

    pub fn surface_mode(&self) -> SurfaceMode {
        let hour = glib::DateTime::now_local()
            .map(|dt| dt.hour())
            .unwrap_or(12);
        self.surface_mode_at_hour(hour)
    }
}

pub fn config_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config/gulf-os")
}

pub fn appearance_config_path() -> PathBuf {
    config_dir().join("appearance.json")
}

pub fn load_appearance_from(path: &Path) -> AppearanceConfig {
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(mut cfg) = serde_json::from_str::<AppearanceConfig>(&raw) {
            cfg.normalize();
            return cfg;
        }
    }
    AppearanceConfig::default()
}

pub fn load_appearance() -> AppearanceConfig {
    load_appearance_from(&appearance_config_path())
}

fn write_json_atomic(path: &Path, content: &str) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Could not prepare settings storage.".to_string());
    };
    fs::create_dir_all(parent).map_err(|_| "Could not prepare settings storage.".to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("appearance.json");
    let tmp = parent.join(format!(".{}.{}.tmp", name, std::process::id()));
    fs::write(&tmp, content).map_err(|_| "Could not save settings.".to_string())?;
    if fs::rename(&tmp, path).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp);
    fs::write(path, content).map_err(|_| "Could not save settings.".to_string())
}

fn sync_greeter_state_json(filename: &str, json: &str) {
    let dir = Path::new(GREETER_STATE_DIR);
    if !dir.exists() && fs::create_dir_all(dir).is_err() {
        return;
    }

    let target = dir.join(filename);
    let tmp = dir.join(format!(".{}.{}.tmp", filename, std::process::id()));

    if fs::write(&tmp, json).is_ok() {
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644));
        if fs::rename(&tmp, &target).is_ok() {
            return;
        }
        let _ = fs::remove_file(&tmp);
    }

    if fs::write(&target, json).is_ok() {
        let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o644));
    }
}

pub fn save_appearance_to(path: &Path, cfg: &AppearanceConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|_| "Could not serialize appearance settings.".to_string())?;
    let content = format!("{}\n", json);
    write_json_atomic(path, &content)
}

pub fn save_appearance(cfg: &AppearanceConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|_| "Could not serialize appearance settings.".to_string())?;
    let content = format!("{}\n", json);
    write_json_atomic(&appearance_config_path(), &content)?;
    sync_greeter_state_json("appearance.json", &content);
    Ok(())
}

// ── Live CSS Providers & File-mtime Watcher (zero tokio) ────────────────────

thread_local! {
    static BASE_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
    static THEME_PROVIDER: RefCell<Option<CssProvider>> = const { RefCell::new(None) };
    static LAST_APPLIED: RefCell<Option<(AppearanceConfig, bool)>> = const { RefCell::new(None) };
}

/// Installs the shared Gulf OS base GTK4 stylesheet once per display.
pub fn install_base_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    BASE_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.is_some() {
            return;
        }
        let provider = CssProvider::new();
        provider.load_from_string(&css::base_css());
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        *guard = Some(provider);
    });
}

/// Ensures base CSS is installed and updates the live theme override provider.
pub fn apply_appearance(cfg: &AppearanceConfig) {
    install_base_css();
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let is_dark = cfg.is_dark();
    let unchanged = LAST_APPLIED.with(|last| {
        last.borrow()
            .as_ref()
            .map(|(prev_cfg, prev_dark)| prev_cfg == cfg && *prev_dark == is_dark)
            .unwrap_or(false)
    });
    if unchanged {
        return;
    }

    let css_text = css::theme_css_with_dark(cfg, is_dark);
    THEME_PROVIDER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let provider = guard.get_or_insert_with(|| {
            let p = CssProvider::new();
            gtk4::style_context_add_provider_for_display(
                &display,
                &p,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            p
        });
        provider.load_from_string(&css_text);
    });

    LAST_APPLIED.with(|last| {
        *last.borrow_mut() = Some((cfg.clone(), is_dark));
    });
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Watches `~/.config/gulf-os/appearance.json` via lightweight `glib::timeout_add_local`
/// every 500ms. Also tracks `auto` mode light/dark hour transitions.
pub fn watch_appearance<F>(on_change: F) -> glib::SourceId
where
    F: Fn(&AppearanceConfig) + 'static,
{
    let path = appearance_config_path();
    let mut last_mtime = file_mtime(&path);
    let mut last_cfg = load_appearance_from(&path);
    let mut last_dark = last_cfg.is_dark();

    glib::timeout_add_local(Duration::from_millis(WATCH_INTERVAL_MS), move || {
        let current_mtime = file_mtime(&path);
        let file_changed = current_mtime != last_mtime;
        let current_cfg = if file_changed {
            last_mtime = current_mtime;
            load_appearance_from(&path)
        } else {
            last_cfg.clone()
        };
        let current_dark = current_cfg.is_dark();

        if (file_changed && current_cfg != last_cfg) || current_dark != last_dark {
            last_cfg = current_cfg.clone();
            last_dark = current_dark;
            apply_appearance(&current_cfg);
            on_change(&current_cfg);
        }

        glib::ControlFlow::Continue
    })
}
