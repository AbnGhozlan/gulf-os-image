use serde::Deserialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const GREETER_STATE_DIR: &str = "/var/lib/gulf-os/greeter-state";
pub const ENTRY_MODE_TMP_PATH: &str = "/tmp/gulf-entry-mode";
pub const QUICK_NOTE_TMP_PATH: &str = "/tmp/gulf-quick-note";

const OPEN_METEO_URL: &str =
    "https://api.open-meteo.com/v1/forecast?latitude=26.2285&longitude=50.5860&current_weather=true";

fn default_companion_name() -> String {
    "Noor".to_string()
}
fn default_skin_tone() -> String {
    "warm".to_string()
}
fn default_hair_style() -> String {
    "modern".to_string()
}
fn default_hair_color() -> String {
    "#22303c".to_string()
}
fn default_outfit() -> String {
    "hoodie".to_string()
}
fn default_accessory() -> String {
    "none".to_string()
}
fn default_education() -> String {
    "developer".to_string()
}
fn default_mode_icon() -> String {
    "🌊".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompanionDisplayConfig {
    #[serde(default = "default_companion_name")]
    pub name: String,
    #[serde(default = "default_skin_tone")]
    pub skin_tone: String,
    #[serde(default = "default_hair_style")]
    pub hair_style: String,
    #[serde(default = "default_hair_color")]
    pub hair_color: String,
    #[serde(default = "default_outfit")]
    pub outfit: String,
    #[serde(default = "default_accessory")]
    pub accessory: String,
    #[serde(default = "default_education")]
    pub education: String,
}

impl Default for CompanionDisplayConfig {
    fn default() -> Self {
        Self {
            name: default_companion_name(),
            skin_tone: default_skin_tone(),
            hair_style: default_hair_style(),
            hair_color: default_hair_color(),
            outfit: default_outfit(),
            accessory: default_accessory(),
            education: default_education(),
        }
    }
}

impl CompanionDisplayConfig {
    pub fn display_name(&self) -> &str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            "Noor"
        } else {
            trimmed
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct EntryMode {
    pub id: String,
    pub name: String,
    #[serde(default = "default_mode_icon")]
    pub icon: String,
    #[serde(default)]
    pub dnd: bool,
    #[serde(default)]
    pub focus_timer_mins: u32,
}

#[derive(Debug, Clone, Deserialize)]
struct GreeterMeta {
    pending_tasks: Option<usize>,
}

pub fn load_companion_config() -> CompanionDisplayConfig {
    let path = Path::new(GREETER_STATE_DIR).join("companion.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<CompanionDisplayConfig>(&raw) {
            return cfg;
        }
    }
    CompanionDisplayConfig::default()
}

pub fn default_entry_modes() -> Vec<EntryMode> {
    vec![
        EntryMode {
            id: "normal".to_string(),
            name: "Normal".to_string(),
            icon: "🌊".to_string(),
            dnd: false,
            focus_timer_mins: 0,
        },
        EntryMode {
            id: "work".to_string(),
            name: "Work Mode".to_string(),
            icon: "💼".to_string(),
            dnd: true,
            focus_timer_mins: 25,
        },
        EntryMode {
            id: "chill".to_string(),
            name: "Chill Mode".to_string(),
            icon: "🌙".to_string(),
            dnd: true,
            focus_timer_mins: 0,
        },
    ]
}

pub fn load_entry_modes() -> Vec<EntryMode> {
    let path = Path::new(GREETER_STATE_DIR).join("modes.json");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(modes) = serde_json::from_str::<Vec<EntryMode>>(&raw) {
            if !modes.is_empty() {
                return modes;
            }
        }
    }
    default_entry_modes()
}

pub fn load_pending_tasks_count() -> Option<usize> {
    let path = Path::new(GREETER_STATE_DIR).join("meta.json");
    let raw = fs::read_to_string(&path).ok()?;
    let meta = serde_json::from_str::<GreeterMeta>(&raw).ok()?;
    meta.pending_tasks
}

pub fn write_entry_mode(mode_id: &str) {
    let payload = format!("{}\n", mode_id.trim());
    if fs::write(ENTRY_MODE_TMP_PATH, &payload).is_ok() {
        let _ = fs::set_permissions(ENTRY_MODE_TMP_PATH, fs::Permissions::from_mode(0o666));
    }
}

pub fn append_quick_note(note: &str) -> bool {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return false;
    }
    let res = OpenOptions::new()
        .create(true)
        .append(true)
        .open(QUICK_NOTE_TMP_PATH)
        .and_then(|mut f| writeln!(f, "{}", trimmed));

    if res.is_ok() {
        let _ = fs::set_permissions(QUICK_NOTE_TMP_PATH, fs::Permissions::from_mode(0o666));
        true
    } else {
        false
    }
}

pub fn find_wallpaper_path() -> Option<PathBuf> {
    let primary_dir = Path::new("/usr/share/gulf-os/wallpapers");
    for candidate in ["wallpaper-blur.png", "wallpaper.png"] {
        let p = primary_dir.join(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(entries) = fs::read_dir(primary_dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| {
                            matches!(
                                ext.to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "webp"
                            )
                        })
                        .unwrap_or(false)
            })
            .collect();
        files.sort();
        if let Some(first) = files.into_iter().next() {
            return Some(first);
        }
    }

    let fallback_blur = Path::new("/usr/share/backgrounds/gulf-os/wallpaper-blur.png");
    if fallback_blur.is_file() {
        return Some(fallback_blur.to_path_buf());
    }

    None
}

// ============================================================================
// Live Manama Weather (lightweight curl via std::thread, clean offline fallback)
// ============================================================================

#[derive(Debug, Clone)]
pub struct WeatherData {
    pub temp_c: f64,
    pub weather_code: i32,
    pub is_day: bool,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoResponse {
    current_weather: Option<OpenMeteoCurrent>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoCurrent {
    temperature: f64,
    weathercode: i32,
    #[serde(default = "default_is_day")]
    is_day: i32,
}

fn default_is_day() -> i32 {
    1
}

pub fn fetch_manama_weather() -> Option<WeatherData> {
    let out = Command::new("curl")
        .args(["-s", "--max-time", "4", OPEN_METEO_URL])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let parsed: OpenMeteoResponse = serde_json::from_slice(&out.stdout).ok()?;
    let cw = parsed.current_weather?;
    Some(WeatherData {
        temp_c: cw.temperature,
        weather_code: cw.weathercode,
        is_day: cw.is_day != 0,
    })
}

pub fn weather_code_info(code: i32, is_day: bool, arabic: bool) -> (&'static str, &'static str) {
    match code {
        0 => (
            if is_day { "☀" } else { "🌙" },
            if arabic {
                "سماء صافية"
            } else {
                "Clear Sky"
            },
        ),
        1 => (
            if is_day { "🌤" } else { "🌙" },
            if arabic {
                "صحو غالباً"
            } else {
                "Mostly Clear"
            },
        ),
        2 => (
            "⛅",
            if arabic {
                "غائم جزئياً"
            } else {
                "Partly Cloudy"
            },
        ),
        3 => ("☁", if arabic { "غائم" } else { "Overcast" }),
        45 | 48 => ("🌫", if arabic { "ضبابي" } else { "Foggy" }),
        51 | 53 | 55 | 56 | 57 => ("🌦", if arabic { "رذاذ" } else { "Drizzle" }),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("🌧", if arabic { "مطر" } else { "Rain" }),
        71 | 73 | 75 | 77 | 85 | 86 => ("❄", if arabic { "ثلج" } else { "Snow" }),
        95 | 96 | 99 => (
            "⛈",
            if arabic {
                "عاصفة رعدية"
            } else {
                "Thunderstorm"
            },
        ),
        _ => ("⛅", if arabic { "معتدل" } else { "Fair" }),
    }
}

// ============================================================================
// Role-Tailored Daily Tip (1 line, deterministic per day of year)
// ============================================================================

pub fn daily_tip(education: &str, day_of_year: i32, arabic: bool) -> (&'static str, &'static str) {
    let idx = day_of_year.unsigned_abs() as usize;
    match education.trim().to_ascii_lowercase().as_str() {
        "developer" => {
            let role = if arabic { "تطوير" } else { "Dev Tip" };
            let tips_en = [
                "Small focused commits keep reviews fast and rollbacks painless.",
                "Measure before optimizing — clarity wins over cleverness.",
                "Press Mod+Shift+A anytime for instant FollowAlong code help.",
                "Write the error path first; happy paths take care of themselves.",
                "Keep functions short enough to reason about in one glance.",
            ];
            let tips_ar = [
                "التعديلات الصغيرة والمركّزة تجعل المراجعة أسرع وأكثر أماناً.",
                "قِس الأداء قبل التحسين — الوضوح أهم من التعقيد.",
                "اضغط Mod+Shift+A في أي وقت لمساعدة الكود السريعة.",
                "عالج الأخطاء أولاً لتبقى تطبيقاتك مستقرة دائماً.",
                "حافظ على بساطة الدوال ليسهل فهمها وصيانتها.",
            ];
            let list = if arabic { &tips_ar } else { &tips_en };
            (role, list[idx % list.len()])
        }
        "business" => {
            let role = if arabic { "أعمال" } else { "Business Tip" };
            let tips_en = [
                "Start the day with your highest-leverage decision first.",
                "A crisp 3-bullet summary saves ten minutes in every meeting.",
                "Protect a 25-minute focus block before checking notifications.",
                "Turn every meeting note into one clear owner and deadline.",
                "Clarity beats speed when aligning teams across priorities.",
            ];
            let tips_ar = [
                "ابدأ يومك بأهم قرار يحقق أعلى أثر.",
                "ملخص من 3 نقاط يختصر وقت الاجتماعات ويزيد الوضوح.",
                "احمِ 25 دقيقة للتركيز العميق قبل تصفح الإشعارات.",
                "حوّل كل ملاحظة اجتماع إلى مهمة واضحة وموعد محدد.",
                "الوضوح يسبق السرعة عند تنسيق أولويات الفريق.",
            ];
            let list = if arabic { &tips_ar } else { &tips_en };
            (role, list[idx % list.len()])
        }
        "translator" => {
            let role = if arabic { "ترجمة" } else { "Language Tip" };
            let tips_en = [
                "Translate meaning and tone first — natural flow beats literal phrasing.",
                "Select any text and use FollowAlong for instant AR ↔ EN polish.",
                "Read bilingual drafts aloud to catch awkward rhythm instantly.",
                "Keep a consistent glossary for product names and key terms.",
                "Good localization feels native in both Arabic and English.",
            ];
            let tips_ar = [
                "ترجم المعنى والأسلوب أولاً — السلاسة أجمل من الحرفية.",
                "حدّد أي نص واستخدم FollowAlong للترجمة الفورية بين العربية والإنجليزية.",
                "قراءة النص بصوت خافت تكشف عدم تناسق الصياغة فوراً.",
                "حافظ على مسرد موحد للمصطلحات الأساسية في مشروعك.",
                "التعريب المتقن يبدو طبيعياً في العربية والإنجليزية معاً.",
            ];
            let list = if arabic { &tips_ar } else { &tips_en };
            (role, list[idx % list.len()])
        }
        _ => {
            let role = if arabic {
                "نصيحة اليوم"
            } else {
                "Daily Tip"
            };
            let tips_en = [
                "Pick an Entry Mode on the right to set your workspace automatically.",
                "Use Quick Note before login so good ideas land straight in Tasks.",
                "Press Mod+Space to launch apps or Mod+Ctrl+Space for Gulf AI.",
                "Short breaks keep focus sharp through long creative sessions.",
                "Steady daily progress builds remarkable results over time.",
            ];
            let tips_ar = [
                "اختر وضع الدخول من اليمين لتجهيز مساحة عملك تلقائياً.",
                "سجّل ملاحظة سريعة قبل الدخول لتصل مباشرة إلى قائمة المهام.",
                "اضغط Mod+Space لتشغيل التطبيقات أو Mod+Ctrl+Space لـ Gulf AI.",
                "الاستراحات القصيرة تحافظ على صفاء التركيز طوال اليوم.",
                "التقدم الهادئ كل يوم يصنع نتائج رائعة مع الوقت.",
            ];
            let list = if arabic { &tips_ar } else { &tips_en };
            (role, list[idx % list.len()])
        }
    }
}

// ============================================================================
// Lightweight /sys Network & Battery Status (0 MB idle, no subprocesses)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Wifi,
    Ethernet,
    Disconnected,
}

impl NetKind {
    pub fn icon_name(self) -> &'static str {
        match self {
            NetKind::Wifi => "network-wireless-symbolic",
            NetKind::Ethernet => "network-wired-symbolic",
            NetKind::Disconnected => "network-offline-symbolic",
        }
    }
}

fn is_virtual_iface(name: &str) -> bool {
    name == "lo"
        || name.starts_with("docker")
        || name.starts_with("veth")
        || name.starts_with("virbr")
        || name.starts_with("br-")
        || name.starts_with("podman")
        || name.starts_with("cni-")
}

pub fn read_network_kind() -> NetKind {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return NetKind::Disconnected;
    };
    let mut found_eth = false;
    for entry in entries.flatten() {
        let iface = entry.file_name().to_string_lossy().to_string();
        if is_virtual_iface(&iface) {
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
            if path.join("wireless").exists() || path.join("phy80211").exists() {
                return NetKind::Wifi;
            }
            found_eth = true;
        }
    }
    if found_eth {
        NetKind::Ethernet
    } else {
        NetKind::Disconnected
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BatteryInfo {
    pub capacity: u8,
    pub charging: bool,
}

impl BatteryInfo {
    pub fn icon_name(self) -> &'static str {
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

pub fn read_battery_info() -> Option<BatteryInfo> {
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
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        return Some(BatteryInfo {
            capacity,
            charging: status == "charging",
        });
    }
    None
}
