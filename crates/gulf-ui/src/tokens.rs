//! Single source of truth for Gulf OS frosted-glass design tokens.

/// Frosted-glass surface modes supported across Gulf OS GTK4 apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceMode {
    Clear,
    Tinted,
    Midnight,
    MidnightTinted,
}

/// Complete RGBA / hex color token set for a single frosted-glass surface mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlassSurfaceTokens {
    pub outer_bg: &'static str,
    pub card_bg: &'static str,
    pub hover_bg: &'static str,
    pub border: &'static str,
    pub subtle_border: &'static str,
    pub divider: &'static str,
    pub text_primary: &'static str,
    pub text_secondary: &'static str,
    pub entry_bg: &'static str,
    pub entry_focus_bg: &'static str,
    pub placeholder: &'static str,
    pub modal_window_bg: &'static str,
    pub modal_card_bg: &'static str,
    pub toast_bg: &'static str,
    pub toast_fg: &'static str,
    pub toast_border: &'static str,
}

pub const CLEAR_LIGHT: GlassSurfaceTokens = GlassSurfaceTokens {
    outer_bg: "rgba(236, 243, 246, 0.62)",
    card_bg: "rgba(255, 255, 255, 0.50)",
    hover_bg: "rgba(255, 255, 255, 0.68)",
    border: "rgba(255, 255, 255, 0.55)",
    subtle_border: "rgba(15, 23, 42, 0.12)",
    divider: "rgba(15, 23, 42, 0.08)",
    text_primary: "#0f172a",
    text_secondary: "#475569",
    entry_bg: "rgba(255, 255, 255, 0.86)",
    entry_focus_bg: "#ffffff",
    placeholder: "#475569",
    modal_window_bg: "#ecf3f6",
    modal_card_bg: "rgba(255, 255, 255, 0.96)",
    toast_bg: "rgba(15, 23, 42, 0.88)",
    toast_fg: "#f8fafc",
    toast_border: "rgba(255, 255, 255, 0.18)",
};

pub const TINTED_LIGHT: GlassSurfaceTokens = GlassSurfaceTokens {
    outer_bg: "rgba(236, 243, 246, 0.80)",
    card_bg: "rgba(255, 255, 255, 0.72)",
    ..CLEAR_LIGHT
};

pub const MIDNIGHT_CLEAR: GlassSurfaceTokens = GlassSurfaceTokens {
    outer_bg: "rgba(18, 26, 36, 0.68)",
    card_bg: "rgba(30, 41, 59, 0.56)",
    hover_bg: "rgba(51, 65, 85, 0.68)",
    border: "rgba(255, 255, 255, 0.14)",
    subtle_border: "rgba(255, 255, 255, 0.14)",
    divider: "rgba(255, 255, 255, 0.12)",
    text_primary: "#f8fafc",
    text_secondary: "#cbd5e1",
    entry_bg: "rgba(15, 23, 42, 0.78)",
    entry_focus_bg: "rgba(15, 23, 42, 0.92)",
    placeholder: "#94a3b8",
    modal_window_bg: "#121a24",
    modal_card_bg: "rgba(30, 41, 59, 0.96)",
    toast_bg: "rgba(248, 250, 252, 0.95)",
    toast_fg: "#0f172a",
    toast_border: "rgba(255, 255, 255, 0.65)",
};

pub const MIDNIGHT_TINTED: GlassSurfaceTokens = GlassSurfaceTokens {
    outer_bg: "rgba(18, 26, 36, 0.84)",
    card_bg: "rgba(30, 41, 59, 0.72)",
    ..MIDNIGHT_CLEAR
};

impl SurfaceMode {
    pub const fn tokens(self) -> &'static GlassSurfaceTokens {
        match self {
            SurfaceMode::Clear => &CLEAR_LIGHT,
            SurfaceMode::Tinted => &TINTED_LIGHT,
            SurfaceMode::Midnight => &MIDNIGHT_CLEAR,
            SurfaceMode::MidnightTinted => &MIDNIGHT_TINTED,
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, SurfaceMode::Midnight | SurfaceMode::MidnightTinted)
    }

    pub const fn is_tinted(self) -> bool {
        matches!(self, SurfaceMode::Tinted | SurfaceMode::MidnightTinted)
    }
}

/// The four canonical Gulf OS accent presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccentPreset {
    Teal,
    Blue,
    Gold,
    Graphite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccentTokens {
    pub id: &'static str,
    pub label: &'static str,
    pub hex: &'static str,
    pub hover_hex: &'static str,
    pub soft_bg: &'static str,
    pub border_rgba: &'static str,
}

pub const ACCENT_TEAL: AccentTokens = AccentTokens {
    id: "teal",
    label: "Teal",
    hex: "#0d9488",
    hover_hex: "#0f766e",
    soft_bg: "rgba(13, 148, 136, 0.14)",
    border_rgba: "rgba(13, 148, 136, 0.44)",
};

pub const ACCENT_BLUE: AccentTokens = AccentTokens {
    id: "blue",
    label: "Blue",
    hex: "#2563eb",
    hover_hex: "#1d4ed8",
    soft_bg: "rgba(37, 99, 235, 0.14)",
    border_rgba: "rgba(37, 99, 235, 0.44)",
};

pub const ACCENT_GOLD: AccentTokens = AccentTokens {
    id: "gold",
    label: "Gold",
    hex: "#d97706",
    hover_hex: "#b45309",
    soft_bg: "rgba(217, 119, 6, 0.14)",
    border_rgba: "rgba(217, 119, 6, 0.44)",
};

pub const ACCENT_GRAPHITE: AccentTokens = AccentTokens {
    id: "graphite",
    label: "Graphite",
    hex: "#475569",
    hover_hex: "#334155",
    soft_bg: "rgba(71, 85, 105, 0.16)",
    border_rgba: "rgba(71, 85, 105, 0.44)",
};

impl AccentPreset {
    pub const ALL: [AccentPreset; 4] = [
        AccentPreset::Teal,
        AccentPreset::Blue,
        AccentPreset::Gold,
        AccentPreset::Graphite,
    ];

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "blue" | "ocean-blue" => AccentPreset::Blue,
            "gold" | "sand-gold" => AccentPreset::Gold,
            "graphite" | "slate" => AccentPreset::Graphite,
            _ => AccentPreset::Teal,
        }
    }

    pub const fn as_str(self) -> &'static str {
        self.tokens().id
    }

    pub const fn tokens(self) -> &'static AccentTokens {
        match self {
            AccentPreset::Teal => &ACCENT_TEAL,
            AccentPreset::Blue => &ACCENT_BLUE,
            AccentPreset::Gold => &ACCENT_GOLD,
            AccentPreset::Graphite => &ACCENT_GRAPHITE,
        }
    }
}

// ── Typography Scale ─────────────────────────────────────────────────────────

pub const FONT_STACK: &str = r#""Montserrat", "IBM Plex Sans Arabic", "Inter", "Cantarell", "Noto Sans", "Noto Sans Arabic", "Noto Color Emoji", "Noto Sans Symbols 2", sans-serif"#;
pub const MONO_FONT_STACK: &str = r#""JetBrains Mono", monospace"#;

pub const FONT_SIZE_PAGE_TITLE_PX: u32 = 22;
pub const FONT_SIZE_APP_TITLE_PX: u32 = 17;
pub const FONT_SIZE_SECTION_TITLE_PX: u32 = 15;
pub const FONT_SIZE_ROW_TITLE_PX: f32 = 13.5;
pub const FONT_SIZE_BODY_PX: u32 = 13;
pub const FONT_SIZE_SUBTITLE_PX: u32 = 12;
pub const FONT_SIZE_CAPTION_PX: f32 = 10.5;

// ── Radii & Spacing ──────────────────────────────────────────────────────────

pub const RADIUS_WINDOW_PX: u32 = 14;
pub const RADIUS_CARD_PX: u32 = 16;
pub const RADIUS_INNER_CARD_PX: u32 = 13;
pub const RADIUS_NAV_ITEM_PX: u32 = 11;
pub const RADIUS_CONTROL_PX: u32 = 10;
pub const RADIUS_BADGE_PX: u32 = 9;
pub const RADIUS_PILL_PX: u32 = 999;

pub const SPACING_XS: i32 = 4;
pub const SPACING_SM: i32 = 8;
pub const SPACING_MD: i32 = 12;
pub const SPACING_LG: i32 = 16;
pub const SPACING_XL: i32 = 22;

pub const SIDEBAR_WIDTH_PX: i32 = 250;
pub const BADGE_SIZE_PX: i32 = 30;
pub const BADGE_ICON_PX: i32 = 17;
pub const SCROLLBAR_WIDTH_PX: u32 = 4;

// ── Scrollbar Tokens ─────────────────────────────────────────────────────────

pub const SCROLLBAR_SLIDER_BG: &str = "rgba(148, 163, 184, 0.35)";
pub const SCROLLBAR_SLIDER_HOVER_BG: &str = "rgba(148, 163, 184, 0.58)";
