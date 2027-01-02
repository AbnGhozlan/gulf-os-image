//! Ranked Spotlight search providers: Calculator, Desktop Apps, Gulf Settings, System Actions, and Ask Gulf AI.

use crate::desktop::{launch_detached, DesktopApp};
use crate::freq::{self, FreqMap};
use crate::math;
use std::collections::HashSet;

const MAX_RESULTS: usize = 12;
const MAX_EMPTY_RESULTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    Calculator,
    App,
    Settings,
    SystemAction,
    AskAi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultIcon {
    Desktop(Option<String>),
    PastelBadge {
        icon_name: &'static str,
        badge_class: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchAction {
    CopyText(String),
    LaunchApp(DesktopApp),
    OpenSettings(&'static str),
    RunSystem {
        program: &'static str,
        args: &'static [&'static str],
    },
    AskGulfAi(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
    pub freq_key: Option<String>,
    pub kind: ResultKind,
    pub title: String,
    pub subtitle: String,
    pub category: &'static str,
    pub icon: ResultIcon,
    pub score: i32,
    pub action: LaunchAction,
}

struct SettingsShortcut {
    tab: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon_name: &'static str,
    badge_class: &'static str,
    keywords: &'static [&'static str],
}

const SETTINGS_SHORTCUTS: &[SettingsShortcut] = &[
    SettingsShortcut {
        tab: "ai",
        title: "AI & Providers",
        subtitle: "Configure online and local AI models",
        icon_name: "starred-symbolic",
        badge_class: "nav-badge-teal",
        keywords: &["ai", "gulf ai", "provider", "gemini", "groq", "ollama", "model", "api"],
    },
    SettingsShortcut {
        tab: "studio",
        title: "Companion Studio",
        subtitle: "Customize your desktop companion",
        icon_name: "avatar-default-symbolic",
        badge_class: "nav-badge-amber",
        keywords: &["companion", "studio", "avatar", "noor", "persona"],
    },
    SettingsShortcut {
        tab: "modes",
        title: "Entry Modes",
        subtitle: "Work, Focus, and Chill startup profiles",
        icon_name: "view-grid-symbolic",
        badge_class: "nav-badge-indigo",
        keywords: &["modes", "entry", "work", "focus", "chill", "dnd"],
    },
    SettingsShortcut {
        tab: "appearance",
        title: "Appearance & Desktop",
        subtitle: "Wallpaper, theme, glass style, and dock",
        icon_name: "preferences-desktop-appearance-symbolic",
        badge_class: "nav-badge-purple",
        keywords: &[
            "appearance", "wallpaper", "dark", "midnight", "light", "glass", "clear", "tinted",
            "dock", "theme", "accent", "widgets",
        ],
    },
    SettingsShortcut {
        tab: "network",
        title: "Network & Bluetooth",
        subtitle: "Wi-Fi networks, sharing, and Bluetooth",
        icon_name: "network-wireless-symbolic",
        badge_class: "nav-badge-emerald",
        keywords: &["wifi", "wi-fi", "network", "bluetooth", "bt", "internet", "qr"],
    },
    SettingsShortcut {
        tab: "device",
        title: "Sound, Display & Power",
        subtitle: "Audio, brightness, resolution, and battery",
        icon_name: "audio-volume-high-symbolic",
        badge_class: "nav-badge-blue",
        keywords: &[
            "audio", "sound", "volume", "display", "monitor", "brightness", "power", "battery",
            "night",
        ],
    },
    SettingsShortcut {
        tab: "language",
        title: "Language & Apps",
        subtitle: "Arabic, English, keyboard, and defaults",
        icon_name: "preferences-desktop-locale-symbolic",
        badge_class: "nav-badge-sky",
        keywords: &[
            "arabic", "english", "language", "keyboard", "locale", "layout", "clock", "24h",
            "default apps",
        ],
    },
    SettingsShortcut {
        tab: "privacy",
        title: "Privacy & Backup",
        subtitle: "Screen-share shield and profile backups",
        icon_name: "security-high-symbolic",
        badge_class: "nav-badge-gold",
        keywords: &["privacy", "backup", "shield", "screencast", "export", "import"],
    },
    SettingsShortcut {
        tab: "maintenance",
        title: "Maintenance",
        subtitle: "Health checks, cache cleaner, and alerts",
        icon_name: "emblem-system-symbolic",
        badge_class: "nav-badge-slate",
        keywords: &["maintenance", "cleaner", "cache", "health", "diagnostics", "alerts", "trash"],
    },
    SettingsShortcut {
        tab: "timemachine",
        title: "Time Machine",
        subtitle: "Atomic upgrades and system rollback",
        icon_name: "document-open-recent-symbolic",
        badge_class: "nav-badge-indigo",
        keywords: &["time machine", "rollback", "snapshot", "restore"],
    },
    SettingsShortcut {
        tab: "about",
        title: "About Gulf OS",
        subtitle: "Version, hardware details, and updates",
        icon_name: "help-about-symbolic",
        badge_class: "nav-badge-neutral",
        keywords: &["about", "system", "updates", "specs", "version", "kernel"],
    },
];

struct SystemActionEntry {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon_name: &'static str,
    badge_class: &'static str,
    keywords: &'static [&'static str],
    program: &'static str,
    args: &'static [&'static str],
}

const SYSTEM_ACTIONS: &[SystemActionEntry] = &[
    SystemActionEntry {
        id: "reboot",
        title: "Reboot System",
        subtitle: "Restart your computer",
        icon_name: "system-reboot-symbolic",
        badge_class: "nav-badge-amber",
        keywords: &["reboot", "restart", "restart computer"],
        program: "systemctl",
        args: &["reboot"],
    },
    SystemActionEntry {
        id: "shutdown",
        title: "Shut Down",
        subtitle: "Power off your computer",
        icon_name: "system-shutdown-symbolic",
        badge_class: "nav-badge-slate",
        keywords: &["shutdown", "shut down", "power off", "poweroff"],
        program: "systemctl",
        args: &["poweroff"],
    },
    SystemActionEntry {
        id: "suspend",
        title: "Sleep / Suspend",
        subtitle: "Put the system to sleep",
        icon_name: "weather-clear-night-symbolic",
        badge_class: "nav-badge-indigo",
        keywords: &["sleep", "suspend"],
        program: "systemctl",
        args: &["suspend"],
    },
    SystemActionEntry {
        id: "lock",
        title: "Lock Screen",
        subtitle: "Lock your desktop session",
        icon_name: "system-lock-screen-symbolic",
        badge_class: "nav-badge-blue",
        keywords: &["lock", "lock screen"],
        program: "swaylock",
        args: &["-f", "-c", "e8f2f5"],
    },
    SystemActionEntry {
        id: "reload-niri",
        title: "Reload Window Manager",
        subtitle: "Re-apply desktop layout and shortcuts",
        icon_name: "view-refresh-symbolic",
        badge_class: "nav-badge-teal",
        keywords: &["reload niri", "reload wm", "reload config", "niri"],
        program: "niri",
        args: &["msg", "action", "load-config-file"],
    },
    SystemActionEntry {
        id: "restart-shell",
        title: "Restart Desktop Shell",
        subtitle: "Reload dock, widgets, and overlays",
        icon_name: "view-refresh-symbolic",
        badge_class: "nav-badge-emerald",
        keywords: &["restart shell", "reload shell", "gulf-shell"],
        program: "gulf-shell",
        args: &["--replace"],
    },
];

/// Executes the selected launcher action cleanly and records usage frequency.
pub fn execute_action(result: &SearchResult) {
    if let Some(key) = &result.freq_key {
        freq::record_launch(key);
    }

    match &result.action {
        LaunchAction::CopyText(text) => {
            launch_detached("wl-copy", &["--".to_string(), text.clone()]);
        }
        LaunchAction::LaunchApp(app) => {
            app.launch();
        }
        LaunchAction::OpenSettings(tab) => {
            launch_detached(
                "gulf-settings",
                &["--tab".to_string(), (*tab).to_string()],
            );
        }
        LaunchAction::RunSystem { program, args } => {
            let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
            launch_detached(program, &owned);
        }
        LaunchAction::AskGulfAi(prompt) => {
            launch_detached(
                "sh",
                &[
                    "-c".to_string(),
                    "wl-copy -- \"$1\" 2>/dev/null; exec gulf-shell --toggle ai".to_string(),
                    "_".to_string(),
                    prompt.clone(),
                ],
            );
        }
    }
}

/// Computes ranked search results for the given query.
pub fn search_results(query: &str, apps: &[DesktopApp], freqs: &FreqMap) -> Vec<SearchResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return pinned_and_frequent(apps, freqs);
    }

    let query_lower = trimmed.to_lowercase();
    let mut results: Vec<SearchResult> = Vec::new();

    // 1. Instant Math Calculator
    let math_result = math::eval_math(trimmed);
    if let Some(val) = &math_result {
        results.push(SearchResult {
            freq_key: None,
            kind: ResultKind::Calculator,
            title: format!("= {}", val),
            subtitle: "Press Enter to copy result".to_string(),
            category: "Calculator",
            icon: ResultIcon::PastelBadge {
                icon_name: "accessories-calculator-symbolic",
                badge_class: "nav-badge-teal",
            },
            score: 10_000,
            action: LaunchAction::CopyText(val.clone()),
        });
    }

    // 2. Explicit Ask Gulf AI prefix (`? <prompt>`)
    let mut added_ask_ai = false;
    if let Some(rest) = trimmed
        .strip_prefix("? ")
        .or_else(|| trimmed.strip_prefix("?\t"))
    {
        let prompt = rest.trim();
        if !prompt.is_empty() {
            results.push(SearchResult {
                freq_key: None,
                kind: ResultKind::AskAi,
                title: format!("✦ Ask Gulf AI: \"{}\"", prompt),
                subtitle: "Copy prompt and open Gulf AI".to_string(),
                category: "Gulf AI",
                icon: ResultIcon::PastelBadge {
                    icon_name: "starred-symbolic",
                    badge_class: "nav-badge-teal",
                },
                score: 9_500,
                action: LaunchAction::AskGulfAi(prompt.to_string()),
            });
            added_ask_ai = true;
        }
    }

    // 3. Installed Desktop Apps
    let mut app_match_count = 0usize;
    for app in apps {
        if let Some(base_score) = score_app(app, &query_lower) {
            app_match_count += 1;
            let key = format!("app:{}", app.id);
            let boost = freq_boost(freqs, &key);
            let subtitle = if !app.comment.is_empty() {
                app.comment.clone()
            } else if !app.generic_name.is_empty() {
                app.generic_name.clone()
            } else {
                "Application".to_string()
            };
            results.push(SearchResult {
                freq_key: Some(key),
                kind: ResultKind::App,
                title: app.name.clone(),
                subtitle,
                category: "App",
                icon: ResultIcon::Desktop(app.icon.clone()),
                score: base_score + boost,
                action: LaunchAction::LaunchApp(app.clone()),
            });
        }
    }

    // 4. Direct Gulf Settings Jumps
    for sc in SETTINGS_SHORTCUTS {
        if let Some(base_score) = score_entry(sc.title, sc.keywords, &query_lower) {
            let key = format!("settings:{}", sc.tab);
            let boost = freq_boost(freqs, &key);
            results.push(SearchResult {
                freq_key: Some(key),
                kind: ResultKind::Settings,
                title: sc.title.to_string(),
                subtitle: sc.subtitle.to_string(),
                category: "Settings",
                icon: ResultIcon::PastelBadge {
                    icon_name: sc.icon_name,
                    badge_class: sc.badge_class,
                },
                score: base_score + boost,
                action: LaunchAction::OpenSettings(sc.tab),
            });
        }
    }

    // 5. Quick System Actions
    for act in SYSTEM_ACTIONS {
        if let Some(base_score) = score_entry(act.title, act.keywords, &query_lower) {
            let key = format!("action:{}", act.id);
            let boost = freq_boost(freqs, &key);
            results.push(SearchResult {
                freq_key: Some(key),
                kind: ResultKind::SystemAction,
                title: act.title.to_string(),
                subtitle: act.subtitle.to_string(),
                category: "System",
                icon: ResultIcon::PastelBadge {
                    icon_name: act.icon_name,
                    badge_class: act.badge_class,
                },
                score: base_score + boost,
                action: LaunchAction::RunSystem {
                    program: act.program,
                    args: act.args,
                },
            });
        }
    }

    // 6. Ask Gulf AI fallback when query has no app match and >= 3 chars
    if !added_ask_ai
        && math_result.is_none()
        && app_match_count == 0
        && trimmed.chars().count() >= 3
    {
        results.push(SearchResult {
            freq_key: None,
            kind: ResultKind::AskAi,
            title: format!("✦ Ask Gulf AI: \"{}\"", trimmed),
            subtitle: "Copy prompt and open Gulf AI".to_string(),
            category: "Gulf AI",
            icon: ResultIcon::PastelBadge {
                icon_name: "starred-symbolic",
                badge_class: "nav-badge-teal",
            },
            score: 50,
            action: LaunchAction::AskGulfAi(trimmed.to_string()),
        });
    }

    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    results.truncate(MAX_RESULTS);
    results
}

fn pinned_and_frequent(apps: &[DesktopApp], freqs: &FreqMap) -> Vec<SearchResult> {
    let mut results: Vec<SearchResult> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // 1. Most frequently launched apps first
    let mut frequent_apps: Vec<(u32, &DesktopApp)> = apps
        .iter()
        .filter_map(|app| {
            let count = freqs.get(&format!("app:{}", app.id)).copied().unwrap_or(0);
            if count > 0 {
                Some((count, app))
            } else {
                None
            }
        })
        .collect();
    frequent_apps.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
    });

    for (count, app) in frequent_apps {
        if results.len() >= MAX_EMPTY_RESULTS {
            break;
        }
        seen_ids.insert(app.id.clone());
        results.push(app_to_result(app, count as i32));
    }

    // 2. Core pinned fallback apps: Brave, Gulf Settings, Terminal, Files
    let core_matchers: &[&[&str]] = &[
        &["brave"],
        &["gulf-settings", "org.gulfos.settings"],
        &["foot"],
        &["nautilus", "thunar", "dolphin", "nemo", "pcmanfm", "files"],
    ];

    for tokens in core_matchers {
        if results.len() >= MAX_EMPTY_RESULTS {
            break;
        }
        if let Some(app) = apps.iter().find(|a| {
            if seen_ids.contains(&a.id) {
                return false;
            }
            let id_l = a.id.to_ascii_lowercase();
            let name_l = a.name.to_ascii_lowercase();
            tokens
                .iter()
                .any(|t| id_l.contains(t) || name_l.contains(t))
        }) {
            seen_ids.insert(app.id.clone());
            results.push(app_to_result(app, 0));
        }
    }

    // 3. Fill remaining slots with installed apps up to 8 total
    for app in apps {
        if results.len() >= MAX_EMPTY_RESULTS {
            break;
        }
        if seen_ids.insert(app.id.clone()) {
            results.push(app_to_result(app, 0));
        }
    }

    // 4. If fewer than 6 items total, add core Gulf Settings shortcuts
    if results.len() < 6 {
        for tab in ["appearance", "network", "device", "ai"] {
            if results.len() >= 6 {
                break;
            }
            if let Some(sc) = SETTINGS_SHORTCUTS.iter().find(|s| s.tab == tab) {
                results.push(SearchResult {
                    freq_key: Some(format!("settings:{}", sc.tab)),
                    kind: ResultKind::Settings,
                    title: sc.title.to_string(),
                    subtitle: sc.subtitle.to_string(),
                    category: "Settings",
                    icon: ResultIcon::PastelBadge {
                        icon_name: sc.icon_name,
                        badge_class: sc.badge_class,
                    },
                    score: 0,
                    action: LaunchAction::OpenSettings(sc.tab),
                });
            }
        }
    }

    results
}

fn app_to_result(app: &DesktopApp, score: i32) -> SearchResult {
    let subtitle = if !app.comment.is_empty() {
        app.comment.clone()
    } else if !app.generic_name.is_empty() {
        app.generic_name.clone()
    } else {
        "Application".to_string()
    };
    SearchResult {
        freq_key: Some(format!("app:{}", app.id)),
        kind: ResultKind::App,
        title: app.name.clone(),
        subtitle,
        category: "App",
        icon: ResultIcon::Desktop(app.icon.clone()),
        score,
        action: LaunchAction::LaunchApp(app.clone()),
    }
}

fn freq_boost(freqs: &FreqMap, key: &str) -> i32 {
    freqs.get(key).copied().unwrap_or(0).min(50) as i32 * 8
}

fn score_app(app: &DesktopApp, query_lower: &str) -> Option<i32> {
    let name_l = app.name.to_lowercase();
    if name_l == query_lower {
        return Some(1_000);
    }
    if name_l.starts_with(query_lower) {
        return Some(800);
    }
    if name_l
        .split_whitespace()
        .any(|word| word.starts_with(query_lower))
    {
        return Some(650);
    }
    if name_l.contains(query_lower) {
        return Some(500);
    }

    let id_l = app.id.to_lowercase();
    let generic_l = app.generic_name.to_lowercase();
    if id_l.starts_with(query_lower) || generic_l.starts_with(query_lower) {
        return Some(350);
    }
    if id_l.contains(query_lower) || generic_l.contains(query_lower) {
        return Some(280);
    }

    let keywords_l = app.keywords.to_lowercase();
    let comment_l = app.comment.to_lowercase();
    let exec_l = app.exec.to_lowercase();
    if keywords_l.contains(query_lower)
        || comment_l.contains(query_lower)
        || exec_l.contains(query_lower)
    {
        return Some(220);
    }

    // Multi-token match across combined searchable fields
    let tokens: Vec<&str> = query_lower.split_whitespace().collect();
    if tokens.len() > 1 {
        let haystack = format!("{} {} {} {}", name_l, id_l, generic_l, keywords_l);
        if tokens.iter().all(|tok| haystack.contains(tok)) {
            return Some(320);
        }
    }

    None
}

fn score_entry(title: &str, keywords: &[&str], query_lower: &str) -> Option<i32> {
    let title_l = title.to_lowercase();
    let mut best: Option<i32> = None;

    let mut update = |val: i32| {
        best = Some(best.map_or(val, |cur| cur.max(val)));
    };

    if title_l == query_lower {
        update(950);
    } else if title_l.starts_with(query_lower) {
        update(760);
    } else if title_l.contains(query_lower) {
        update(480);
    }

    for kw in keywords {
        let kw_l = kw.to_lowercase();
        if kw_l == query_lower {
            update(920);
        } else if kw_l.starts_with(query_lower) {
            update(720);
        } else if kw_l.contains(query_lower) {
            update(420);
        }
    }

    // Token-level match: reward queries matching all tokens of a keyword or title
    let tokens: Vec<&str> = query_lower.split_whitespace().collect();
    if tokens.len() > 1 {
        let kw_joined = keywords.join(" ").to_lowercase();
        let combined = format!("{} {}", title_l, kw_joined);
        if tokens.iter().all(|tok| combined.contains(tok)) {
            update(520);
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_apps() -> Vec<DesktopApp> {
        vec![
            DesktopApp {
                id: "brave-browser".to_string(),
                name: "Brave Browser".to_string(),
                generic_name: "Web Browser".to_string(),
                comment: "Browse the web".to_string(),
                keywords: "internet;browser;".to_string(),
                icon: Some("brave-browser".to_string()),
                exec: "brave-browser %U".to_string(),
                terminal: false,
                startup_wm_class: Some("brave-browser".to_string()),
            },
            DesktopApp {
                id: "foot".to_string(),
                name: "Foot".to_string(),
                generic_name: "Terminal".to_string(),
                comment: "Fast Wayland terminal".to_string(),
                keywords: "shell;terminal;console;".to_string(),
                icon: Some("foot".to_string()),
                exec: "foot".to_string(),
                terminal: false,
                startup_wm_class: Some("foot".to_string()),
            },
        ]
    }

    #[test]
    fn calculator_ranks_first() {
        let apps = sample_apps();
        let freqs = FreqMap::new();
        let res = search_results("125 * 4", &apps, &freqs);
        assert_eq!(res[0].kind, ResultKind::Calculator);
        assert_eq!(res[0].title, "= 500");
        assert_eq!(res[0].action, LaunchAction::CopyText("500".to_string()));
    }

    #[test]
    fn settings_jumps_match_keywords() {
        let apps = sample_apps();
        let freqs = FreqMap::new();

        for (query, expected_tab) in [
            ("wifi", "network"),
            ("midnight", "appearance"),
            ("arabic", "language"),
            ("companion", "studio"),
            ("backup", "privacy"),
        ] {
            let res = search_results(query, &apps, &freqs);
            assert_eq!(
                res.first().map(|r| &r.action),
                Some(&LaunchAction::OpenSettings(expected_tab)),
                "expected '{}' to open tab '{}', got {:?}",
                query,
                expected_tab,
                res.first().map(|r| &r.title)
            );
        }
    }

    #[test]
    fn system_actions_rank_exact_phrase_first() {
        let apps = sample_apps();
        let freqs = FreqMap::new();

        let shell_res = search_results("restart shell", &apps, &freqs);
        assert_eq!(shell_res[0].kind, ResultKind::SystemAction);
        assert_eq!(shell_res[0].title, "Restart Desktop Shell");

        let niri_res = search_results("reload niri", &apps, &freqs);
        assert_eq!(niri_res[0].kind, ResultKind::SystemAction);
        assert_eq!(niri_res[0].title, "Reload Window Manager");

        let reboot_res = search_results("reboot", &apps, &freqs);
        assert_eq!(reboot_res[0].title, "Reboot System");
    }

    #[test]
    fn ask_gulf_ai_prefix_and_fallback() {
        let apps = sample_apps();
        let freqs = FreqMap::new();

        let explicit = search_results("? what is gulf os", &apps, &freqs);
        assert_eq!(explicit[0].kind, ResultKind::AskAi);
        assert_eq!(
            explicit[0].action,
            LaunchAction::AskGulfAi("what is gulf os".to_string())
        );

        let fallback = search_results("explain quantum", &apps, &freqs);
        assert!(fallback.iter().any(|r| r.kind == ResultKind::AskAi));

        let short = search_results("zz", &apps, &freqs);
        assert!(!short.iter().any(|r| r.kind == ResultKind::AskAi));
    }

    #[test]
    fn empty_query_orders_by_frequency_then_core_apps() {
        let apps = sample_apps();
        let mut freqs = FreqMap::new();
        freqs.insert("app:foot".to_string(), 7);
        let res = search_results("", &apps, &freqs);
        assert_eq!(res[0].title, "Foot");
        assert!(res.iter().any(|r| r.title == "Brave Browser"));
    }
}
