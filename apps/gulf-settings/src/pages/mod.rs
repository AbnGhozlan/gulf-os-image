pub mod about;
pub mod ai;
pub mod appearance;
pub mod device;
pub mod language;
pub mod maintenance;
pub mod modes;
pub mod network;
pub mod privacy;
pub mod studio;
pub mod timemachine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavGroup {
    GulfAi,
    Personalize,
    Device,
    System,
}

impl NavGroup {
    pub fn label(self) -> &'static str {
        match self {
            NavGroup::GulfAi => "GULF AI",
            NavGroup::Personalize => "PERSONALIZE",
            NavGroup::Device => "DEVICE",
            NavGroup::System => "SYSTEM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageId {
    Ai,
    Studio,
    Modes,
    Appearance,
    Network,
    Device,
    Language,
    Privacy,
    Maintenance,
    TimeMachine,
    About,
}

impl PageId {
    pub fn slug(self) -> &'static str {
        match self {
            PageId::Ai => "ai",
            PageId::Studio => "studio",
            PageId::Modes => "modes",
            PageId::Appearance => "appearance",
            PageId::Network => "network",
            PageId::Device => "device",
            PageId::Language => "language",
            PageId::Privacy => "privacy",
            PageId::Maintenance => "maintenance",
            PageId::TimeMachine => "timemachine",
            PageId::About => "about",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ai" | "providers" | "gulf-ai" => Some(PageId::Ai),
            "studio" | "companion" | "avatar" => Some(PageId::Studio),
            "modes" | "entry-modes" | "entry" => Some(PageId::Modes),
            "appearance" | "desktop" | "glass" | "theme" | "wallpaper" | "dock" | "layout" => {
                Some(PageId::Appearance)
            }
            "network" | "wifi" | "bluetooth" | "bt" => Some(PageId::Network),
            "device" | "sound" | "audio" | "display" | "power" | "battery" => Some(PageId::Device),
            "language" | "locale" | "keyboard" | "apps" | "defaults" => Some(PageId::Language),
            "privacy" | "backup" | "screencast" | "export" | "import" => Some(PageId::Privacy),
            "maintenance" | "health" | "cleaner" | "cache" | "diagnostics" | "recovery" => {
                Some(PageId::Maintenance)
            }
            "timemachine" | "time-machine" | "time_machine" | "rollback" => {
                Some(PageId::TimeMachine)
            }
            "about" | "system" | "updates" => Some(PageId::About),
            _ => None,
        }
    }
}

pub struct PageMeta {
    pub id: PageId,
    pub group: NavGroup,
    pub icon_name: &'static str,
    pub badge_class: &'static str,
    pub title: &'static str,
    pub keywords: &'static [&'static str],
}

pub const PAGES: &[PageMeta] = &[
    PageMeta {
        id: PageId::Ai,
        group: NavGroup::GulfAi,
        icon_name: "starred-symbolic",
        badge_class: "nav-badge-teal",
        title: "AI & Providers",
        keywords: &[
            "ai", "provider", "gemini", "groq", "ollama", "online", "offline", "local", "key",
            "api", "model", "chat", "history", "clear", "follow", "followalong", "smart",
            "bubbles", "ram", "privacy",
        ],
    },
    PageMeta {
        id: PageId::Studio,
        group: NavGroup::GulfAi,
        icon_name: "avatar-default-symbolic",
        badge_class: "nav-badge-amber",
        title: "Companion Studio",
        keywords: &[
            "companion", "studio", "avatar", "noor", "character", "skin", "hair", "outfit",
            "thobe", "hoodie", "blazer", "cyber", "accessories", "glasses", "crown", "coffee",
            "role", "education", "tone", "persona",
        ],
    },
    PageMeta {
        id: PageId::Modes,
        group: NavGroup::GulfAi,
        icon_name: "view-grid-symbolic",
        badge_class: "nav-badge-indigo",
        title: "Entry Modes",
        keywords: &[
            "mode", "modes", "entry", "login", "work", "chill", "focus", "timer", "dnd",
            "disturb", "brightness", "startup", "apps",
        ],
    },
    PageMeta {
        id: PageId::Appearance,
        group: NavGroup::Personalize,
        icon_name: "preferences-desktop-appearance-symbolic",
        badge_class: "nav-badge-purple",
        title: "Appearance & Desktop",
        keywords: &[
            "appearance", "desktop", "dock", "size", "compact", "normal", "large", "widget",
            "widgets", "clock", "weather", "stats", "tasks", "glass", "clear", "tinted", "motion",
            "reduced", "effects", "theme", "light", "dark", "midnight", "morning", "auto",
            "wallpaper", "background", "accent", "color", "teal", "blue", "gold", "graphite",
            "font", "inter", "montserrat", "serif", "gaps", "radius", "corners", "focus", "ring",
            "touchpad", "scroll", "natural",
        ],
    },
    PageMeta {
        id: PageId::Network,
        group: NavGroup::Device,
        icon_name: "network-wireless-symbolic",
        badge_class: "nav-badge-emerald",
        title: "Network & Bluetooth",
        keywords: &[
            "network", "wifi", "wi-fi", "wireless", "qr", "qrcode", "share", "password", "scan",
            "connect", "internet", "ethernet", "bluetooth", "bt", "radio",
        ],
    },
    PageMeta {
        id: PageId::Device,
        group: NavGroup::Device,
        icon_name: "audio-volume-high-symbolic",
        badge_class: "nav-badge-blue",
        title: "Sound, Display & Power",
        keywords: &[
            "sound", "audio", "volume", "mute", "mixer", "speaker", "output", "mic", "microphone",
            "input", "display", "monitor", "scale", "resolution", "brightness", "backlight",
            "night", "eye", "comfort", "power", "profile", "saver", "balanced", "performance",
            "battery", "charge", "80", "break", "reminder",
        ],
    },
    PageMeta {
        id: PageId::Language,
        group: NavGroup::Device,
        icon_name: "preferences-desktop-locale-symbolic",
        badge_class: "nav-badge-sky",
        title: "Language & Apps",
        keywords: &[
            "language", "locale", "arabic", "english", "keyboard", "layout", "shortcut", "alt",
            "shift", "super", "space", "24h", "12h", "time", "clock", "format", "default", "apps",
            "browser", "brave", "media", "player", "vlc", "video",
        ],
    },
    PageMeta {
        id: PageId::Privacy,
        group: NavGroup::System,
        icon_name: "security-high-symbolic",
        badge_class: "nav-badge-gold",
        title: "Privacy & Backup",
        keywords: &[
            "privacy", "shield", "screencast", "share", "screen", "hide", "sensitive", "red",
            "border", "notifications", "background", "apps", "processes", "monitor", "ram", "end",
            "backup", "export", "import", "profile",
        ],
    },
    PageMeta {
        id: PageId::Maintenance,
        group: NavGroup::System,
        icon_name: "emblem-system-symbolic",
        badge_class: "nav-badge-slate",
        title: "Maintenance",
        keywords: &[
            "maintenance", "health", "check", "services", "audio", "storage", "network", "clean",
            "cleaner", "cache", "trash", "logs", "restart", "shell", "reload", "reset", "alerts",
            "diagnostics", "report", "bios", "uefi", "firmware", "reboot", "soft",
        ],
    },
    PageMeta {
        id: PageId::TimeMachine,
        group: NavGroup::System,
        icon_name: "document-open-recent-symbolic",
        badge_class: "nav-badge-indigo",
        title: "Time Machine",
        keywords: &[
            "time", "machine", "upgrade", "rollback", "previous", "deployment", "snapshot",
            "restore", "atomic", "image",
        ],
    },
    PageMeta {
        id: PageId::About,
        group: NavGroup::System,
        icon_name: "help-about-symbolic",
        badge_class: "nav-badge-neutral",
        title: "About",
        keywords: &[
            "about", "system", "version", "kernel", "cpu", "processor", "ram", "memory", "disk",
            "storage", "specs", "copy", "update", "updates", "auto", "automatic",
        ],
    },
];

impl PageMeta {
    /// Scores how well a search query matches this page title, slug, or intent keywords.
    pub fn match_score(&self, query: &str) -> u32 {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return 1;
        }

        let title_lower = self.title.to_ascii_lowercase();
        let slug = self.id.slug();

        let mut best = 0u32;
        if title_lower == q || slug == q {
            best = best.max(100);
        } else if title_lower.contains(&q) {
            best = best.max(80);
        }

        for kw in self.keywords {
            if *kw == q {
                best = best.max(95);
            } else if kw.starts_with(&q) {
                best = best.max(75);
            } else if kw.contains(&q) {
                best = best.max(60);
            } else if q.len() >= 3 && fuzzy_subsequence(&q, kw) {
                best = best.max(35);
            }
        }

        if best == 0 && q.len() >= 3 && fuzzy_subsequence(&q, &title_lower) {
            best = 25;
        }

        let tokens: Vec<&str> = q.split_whitespace().collect();
        if tokens.len() > 1 {
            let mut hits = 0u32;
            for tok in &tokens {
                if title_lower.contains(tok) || self.keywords.iter().any(|k| k.contains(tok)) {
                    hits += 1;
                }
            }
            if hits > 0 {
                best = best.max(40 + hits * 15);
            }
        }

        best
    }
}

fn fuzzy_subsequence(needle: &str, haystack: &str) -> bool {
    let mut it = haystack.chars();
    for ch in needle.chars() {
        if !it.any(|h| h == ch) {
            return false;
        }
    }
    true
}
