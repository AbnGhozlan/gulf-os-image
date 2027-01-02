pub mod ai;
pub mod appearance;
pub mod clipboard;
pub mod device;
pub mod modes;
pub mod network;
pub mod privacy;
pub mod studio;
pub mod system;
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
    Clipboard,
    Appearance,
    Network,
    Device,
    Privacy,
    System,
    TimeMachine,
}

impl PageId {
    pub fn slug(self) -> &'static str {
        match self {
            PageId::Ai => "ai",
            PageId::Studio => "studio",
            PageId::Modes => "modes",
            PageId::Clipboard => "clipboard",
            PageId::Appearance => "appearance",
            PageId::Network => "network",
            PageId::Device => "device",
            PageId::Privacy => "privacy",
            PageId::System => "system",
            PageId::TimeMachine => "timemachine",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ai" | "providers" | "gulf-ai" => Some(PageId::Ai),
            "studio" | "companion" | "avatar" => Some(PageId::Studio),
            "modes" | "entry-modes" | "entry" => Some(PageId::Modes),
            "clipboard" | "pinned" | "snippets" => Some(PageId::Clipboard),
            "appearance" | "glass" | "theme" | "wallpaper" | "layout" => Some(PageId::Appearance),
            "network" | "wifi" | "bluetooth" | "bt" => Some(PageId::Network),
            "device" | "sound" | "audio" | "display" | "power" | "battery" => Some(PageId::Device),
            "privacy" | "backup" | "screencast" | "export" | "import" => Some(PageId::Privacy),
            "system" | "updates" | "about" => Some(PageId::System),
            "timemachine" | "time-machine" | "time_machine" | "bootc" | "rollback" => {
                Some(PageId::TimeMachine)
            }
            _ => None,
        }
    }
}

pub struct PageMeta {
    pub id: PageId,
    pub group: NavGroup,
    pub icon: &'static str,
    pub title: &'static str,
    pub keywords: &'static [&'static str],
}

pub const PAGES: &[PageMeta] = &[
    PageMeta {
        id: PageId::Ai,
        group: NavGroup::GulfAi,
        icon: "✦",
        title: "AI & Providers",
        keywords: &[
            "ai",
            "provider",
            "gemini",
            "groq",
            "ollama",
            "online",
            "offline",
            "local",
            "key",
            "api",
            "model",
            "chat",
            "history",
            "clear",
            "follow",
            "followalong",
            "smart",
            "bubbles",
            "privacy",
            "ram",
        ],
    },
    PageMeta {
        id: PageId::Studio,
        group: NavGroup::GulfAi,
        icon: "🧑‍🚀",
        title: "Companion Studio",
        keywords: &[
            "companion",
            "studio",
            "avatar",
            "noor",
            "character",
            "skin",
            "hair",
            "outfit",
            "thobe",
            "hoodie",
            "blazer",
            "cyber",
            "accessories",
            "glasses",
            "crown",
            "coffee",
            "role",
            "education",
            "tone",
            "persona",
        ],
    },
    PageMeta {
        id: PageId::Modes,
        group: NavGroup::GulfAi,
        icon: "🌊",
        title: "Entry Modes",
        keywords: &[
            "mode",
            "modes",
            "entry",
            "login",
            "greeter",
            "work",
            "chill",
            "focus",
            "timer",
            "dnd",
            "disturb",
            "brightness",
            "startup",
            "apps",
        ],
    },
    PageMeta {
        id: PageId::Clipboard,
        group: NavGroup::GulfAi,
        icon: "📋",
        title: "Pinned Clipboard",
        keywords: &[
            "clipboard",
            "pinned",
            "pin",
            "snippet",
            "snippets",
            "template",
            "copy",
            "email",
            "commands",
            "text",
            "paste",
        ],
    },
    PageMeta {
        id: PageId::Appearance,
        group: NavGroup::Personalize,
        icon: "✨",
        title: "Appearance & Glass",
        keywords: &[
            "appearance",
            "glass",
            "clear",
            "tinted",
            "effects",
            "smooth",
            "reduced",
            "theme",
            "light",
            "dark",
            "midnight",
            "morning",
            "auto",
            "schedule",
            "wallpaper",
            "background",
            "font",
            "clock",
            "greeter",
            "inter",
            "montserrat",
            "jetbrains",
            "serif",
            "gaps",
            "radius",
            "corners",
            "border",
            "accent",
            "touchpad",
            "scroll",
            "natural",
            "niri",
        ],
    },
    PageMeta {
        id: PageId::Network,
        group: NavGroup::Device,
        icon: "📶",
        title: "Network & Bluetooth",
        keywords: &[
            "network",
            "wifi",
            "wi-fi",
            "wireless",
            "qr",
            "qrcode",
            "share",
            "password",
            "psk",
            "ssid",
            "scan",
            "connect",
            "internet",
            "ethernet",
            "bluetooth",
            "bt",
            "radio",
            "nmcli",
        ],
    },
    PageMeta {
        id: PageId::Device,
        group: NavGroup::Device,
        icon: "🎛",
        title: "Sound, Display & Power",
        keywords: &[
            "sound",
            "audio",
            "volume",
            "mute",
            "mixer",
            "pipewire",
            "wpctl",
            "pactl",
            "display",
            "monitor",
            "scale",
            "resolution",
            "brightness",
            "backlight",
            "night",
            "wlsunset",
            "eye",
            "comfort",
            "power",
            "profile",
            "saver",
            "balanced",
            "performance",
            "battery",
            "charge",
            "80",
            "break",
            "reminder",
        ],
    },
    PageMeta {
        id: PageId::Privacy,
        group: NavGroup::System,
        icon: "🛡",
        title: "Privacy & Backup",
        keywords: &[
            "privacy",
            "shield",
            "screencast",
            "share",
            "screen",
            "hide",
            "sensitive",
            "red",
            "border",
            "notifications",
            "background",
            "apps",
            "processes",
            "monitor",
            "ram",
            "kill",
            "end",
            "backup",
            "export",
            "import",
            "profile",
            "json",
        ],
    },
    PageMeta {
        id: PageId::System,
        group: NavGroup::System,
        icon: "⚙",
        title: "System",
        keywords: &[
            "system", "update", "updates", "auto", "bios", "uefi", "firmware", "reboot", "cache",
            "journal", "clean", "about", "version", "kernel", "cpu", "ram", "disk",
        ],
    },
    PageMeta {
        id: PageId::TimeMachine,
        group: NavGroup::System,
        icon: "🛟",
        title: "Time Machine",
        keywords: &[
            "time", "machine", "bootc", "upgrade", "rollback", "previous", "deployment",
            "snapshot", "restore", "atomic", "image",
        ],
    },
];

impl PageMeta {
    /// Scores how well a search query matches this page title, slug, or intent keywords.
    /// Returns `0` when there is no match.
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

        // Token-by-token check for multi-word queries like "wifi qr" or "api key".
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
