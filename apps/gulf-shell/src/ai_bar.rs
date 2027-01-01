use crate::ai_engine::{self, AiResponse, DesktopCommand, FollowAlongAction};
use crate::companion::{self, CompanionMood, CompanionState};
use crate::config::{self, AiConfig, AiProvider, CompanionConfig};
use crate::ipc::OsdKind;
use crate::niri;
use crate::overlays::{CardAnchor, OverlayHost};
use crate::sysinfo;
use gtk::prelude::*;
use gtk::{
    glib, pango, Align, Application, Box as GtkBox, Button, CheckButton, DrawingArea, Entry, Label,
    Orientation, PolicyType, Revealer, RevealerTransitionType, ScrolledWindow,
};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

thread_local! {
    static AI_REPLY_DISPATCHER: RefCell<Option<Rc<dyn Fn(u64, AiResponse)>>> = const { RefCell::new(None) };
}

const HAIR_COLOR_PRESETS: &[(&str, &str)] = &[
    ("Slate", "#22303c"),
    ("Jet", "#111827"),
    ("Chestnut", "#5c3a21"),
    ("Amber", "#a16207"),
    ("Emerald", "#0f766e"),
    ("Gold", "#d4af37"),
];

#[derive(Clone)]
struct StudioControls {
    revealer: Revealer,
    preview_area: DrawingArea,
    preview_name: Label,
    name_entry: Entry,
    visible_check: CheckButton,
    syncing: Rc<Cell<bool>>,
    sync_buttons: Rc<dyn Fn(&CompanionConfig)>,
}

#[derive(Clone)]
pub struct AiBarOverlay {
    pub host: OverlayHost,
    card: GtkBox,
    entry: Entry,
    send_btn: Button,
    provider_btn: Button,
    customize_btn: Button,
    toast_revealer: Revealer,
    toast_label: Label,
    toast_gen: Rc<Cell<u64>>,
    selection_box: GtkBox,
    selection_label: Label,
    grabbed_text: Rc<RefCell<Option<String>>>,
    response_revealer: Revealer,
    response_header_label: Label,
    response_label: Label,
    copy_btn: Button,
    last_response_text: Rc<RefCell<String>>,
    request_gen: Rc<Cell<u64>>,
    ai_config: Rc<RefCell<AiConfig>>,
    companion: CompanionState,
    studio: StudioControls,
    on_osd: Rc<dyn Fn(OsdKind)>,
    on_language_switched: Rc<dyn Fn()>,
}

impl AiBarOverlay {
    pub fn new<F, O, L>(
        app: &Application,
        companion: CompanionState,
        on_osd: O,
        on_language_switched: L,
        on_close_notify: F,
    ) -> Self
    where
        F: Fn() + 'static,
        O: Fn(OsdKind) + 'static,
        L: Fn() + 'static,
    {
        let on_osd = Rc::new(on_osd);
        let on_language_switched = Rc::new(on_language_switched);

        let initial_ai_cfg = config::load_ai_config();
        let ai_config = Rc::new(RefCell::new(initial_ai_cfg));

        let card = GtkBox::new(Orientation::Vertical, 8);
        card.add_css_class("glass-pill-card");
        card.add_css_class("ai-pill-card");
        card.set_width_request(560);

        // ====================================================================
        // 1. Expandable Response Card (Revealer, SlideUp)
        // ====================================================================
        let response_revealer = Revealer::new();
        response_revealer.set_transition_type(RevealerTransitionType::SlideUp);
        response_revealer.set_transition_duration(180);
        response_revealer.set_reveal_child(false);

        let response_box = GtkBox::new(Orientation::Vertical, 6);
        response_box.add_css_class("ai-response-card");

        let resp_header = GtkBox::new(Orientation::Horizontal, 8);
        resp_header.set_valign(Align::Center);

        let response_header_label = Label::new(Some("✦ Noor • Gemini"));
        response_header_label.add_css_class("ai-response-header");
        response_header_label.set_halign(Align::Start);
        response_header_label.set_hexpand(true);

        let copy_btn = Button::with_label("Copy");
        copy_btn.add_css_class("ai-mini-btn");
        copy_btn.set_tooltip_text(Some("Copy reply to clipboard (wl-copy)"));

        let clear_btn = Button::with_label("Clear");
        clear_btn.add_css_class("ai-mini-btn");
        clear_btn.set_tooltip_text(Some("Clear response"));

        resp_header.append(&response_header_label);
        resp_header.append(&copy_btn);
        resp_header.append(&clear_btn);

        let response_label = Label::new(None);
        response_label.add_css_class("ai-response-text");
        response_label.set_selectable(true);
        response_label.set_wrap(true);
        response_label.set_wrap_mode(pango::WrapMode::WordChar);
        response_label.set_xalign(0.0);
        response_label.set_yalign(0.0);
        response_label.set_halign(Align::Fill);

        let response_scroll = ScrolledWindow::new();
        response_scroll.add_css_class("ai-response-scroll");
        response_scroll.set_hscrollbar_policy(PolicyType::Never);
        response_scroll.set_vscrollbar_policy(PolicyType::Automatic);
        response_scroll.set_propagate_natural_height(true);
        response_scroll.set_max_content_height(260);
        response_scroll.set_child(Some(&response_label));

        response_box.append(&resp_header);
        response_box.append(&response_scroll);
        response_revealer.set_child(Some(&response_box));

        // ====================================================================
        // 2. Inline Frosted-Glass Companion Studio (Revealer, SlideUp)
        // ====================================================================
        let studio = build_companion_studio(companion.clone());

        // ====================================================================
        // 3. Toast / 8 GB RAM Guard Hint Banner
        // ====================================================================
        let toast_revealer = Revealer::new();
        toast_revealer.set_transition_type(RevealerTransitionType::SlideUp);
        toast_revealer.set_transition_duration(150);
        toast_revealer.set_reveal_child(false);

        let toast_label = Label::new(None);
        toast_label.add_css_class("ai-toast-banner");
        toast_label.set_halign(Align::Fill);
        toast_label.set_xalign(0.0);
        toast_label.set_wrap(true);
        toast_revealer.set_child(Some(&toast_label));

        // ====================================================================
        // 4. FollowAlong Grabbed Selection Chip
        // ====================================================================
        let selection_box = GtkBox::new(Orientation::Horizontal, 6);
        selection_box.add_css_class("ai-selection-chip");
        selection_box.set_valign(Align::Center);
        selection_box.set_visible(false);

        let selection_label = Label::new(None);
        selection_label.add_css_class("ai-selection-text");
        selection_label.set_halign(Align::Start);
        selection_label.set_hexpand(true);
        selection_label.set_ellipsize(pango::EllipsizeMode::End);
        selection_label.set_max_width_chars(56);

        let selection_clear_btn = Button::with_label("×");
        selection_clear_btn.add_css_class("ai-selection-clear");
        selection_clear_btn.set_tooltip_text(Some("Clear selected text"));

        selection_box.append(&selection_label);
        selection_box.append(&selection_clear_btn);

        // ====================================================================
        // 5. Compact Control Bar: Provider Switcher + FollowAlong + Customize
        // ====================================================================
        let toolbar_row = GtkBox::new(Orientation::Horizontal, 6);
        toolbar_row.set_valign(Align::Center);
        toolbar_row.set_hexpand(true);

        let provider_btn = Button::with_label("✦ Gemini");
        provider_btn.add_css_class("ai-provider-pill");
        provider_btn.set_tooltip_text(Some("Click to switch AI provider (Gemini → Groq → Ollama)"));

        let follow_bar = GtkBox::new(Orientation::Horizontal, 4);
        follow_bar.set_hexpand(true);
        follow_bar.set_halign(Align::Center);

        let btn_translate = make_follow_btn("Translate");
        btn_translate.set_tooltip_text(Some("Translate selected/copied text (AR ↔ EN)"));
        let btn_summarize = make_follow_btn("Summarize");
        btn_summarize.set_tooltip_text(Some("Summarize selected/copied text"));
        let btn_explain = make_follow_btn("Explain");
        btn_explain.set_tooltip_text(Some("Explain selected/copied text"));
        let btn_rewrite = make_follow_btn("Rewrite");
        btn_rewrite.set_tooltip_text(Some("Rewrite & polish selected/copied text"));

        follow_bar.append(&btn_translate);
        follow_bar.append(&btn_summarize);
        follow_bar.append(&btn_explain);
        follow_bar.append(&btn_rewrite);

        let customize_btn = Button::with_label("🎭 Studio");
        customize_btn.add_css_class("ai-customize-btn");
        customize_btn.set_tooltip_text(Some("Customize Companion appearance & RPG persona"));

        toolbar_row.append(&provider_btn);
        toolbar_row.append(&follow_bar);
        toolbar_row.append(&customize_btn);

        // ====================================================================
        // 6. Bottom Prompt Input Row
        // ====================================================================
        let input_row = GtkBox::new(Orientation::Horizontal, 10);
        input_row.add_css_class("ai-input-row");
        input_row.set_hexpand(true);
        input_row.set_valign(Align::Center);

        let sparkle = Label::new(Some("✦"));
        sparkle.add_css_class("ai-sparkle");

        let entry = Entry::new();
        entry.set_hexpand(true);
        entry.add_css_class("ai-entry");

        let send_btn = Button::from_icon_name("go-next-symbolic");
        send_btn.add_css_class("ai-send-btn");
        send_btn.set_tooltip_text(Some("Ask Gulf AI or run a desktop command"));

        input_row.append(&sparkle);
        input_row.append(&entry);
        input_row.append(&send_btn);

        card.append(&response_revealer);
        card.append(&studio.revealer);
        card.append(&toast_revealer);
        card.append(&selection_box);
        card.append(&toolbar_row);
        card.append(&input_row);

        let host = OverlayHost::new(
            app,
            "gulf-shell-ai",
            CardAnchor::BottomCenter,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host,
            card: card.clone(),
            entry: entry.clone(),
            send_btn: send_btn.clone(),
            provider_btn: provider_btn.clone(),
            customize_btn: customize_btn.clone(),
            toast_revealer,
            toast_label,
            toast_gen: Rc::new(Cell::new(0)),
            selection_box,
            selection_label,
            grabbed_text: Rc::new(RefCell::new(None)),
            response_revealer,
            response_header_label,
            response_label,
            copy_btn: copy_btn.clone(),
            last_response_text: Rc::new(RefCell::new(String::new())),
            request_gen: Rc::new(Cell::new(0)),
            ai_config,
            companion: companion.clone(),
            studio: studio.clone(),
            on_osd,
            on_language_switched,
        };

        overlay.refresh_provider_badge();
        overlay.refresh_placeholder();

        // Register safe main-thread dispatcher for async std::thread AI replies
        AI_REPLY_DISPATCHER.with(|slot| {
            let ov = overlay.clone();
            *slot.borrow_mut() = Some(Rc::new(move |req_id: u64, reply: AiResponse| {
                ov.handle_ai_reply(req_id, reply);
            }));
        });

        // Keep Studio preview & placeholder synced when companion changes
        {
            let ov = overlay.clone();
            companion.subscribe(move || {
                ov.refresh_placeholder();
                if ov.studio.revealer.reveals_child() {
                    ov.studio.preview_area.queue_draw();
                }
            });
        }

        // Animate Studio preview gently while Studio panel is revealed
        {
            let studio_rev = studio.revealer.clone();
            let studio_area = studio.preview_area.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || {
                if studio_rev.reveals_child() {
                    studio_area.queue_draw();
                }
                glib::ControlFlow::Continue
            });
        }

        // Submit prompt on Enter or Send click
        {
            let ov = overlay.clone();
            entry.connect_activate(move |_| ov.submit_entry());
        }
        {
            let ov = overlay.clone();
            send_btn.connect_clicked(move |_| ov.submit_entry());
        }

        // Cycle AI provider on Provider Pill click
        {
            let ov = overlay.clone();
            provider_btn.connect_clicked(move |_| ov.cycle_provider());
        }

        // Toggle Companion Studio
        {
            let ov = overlay.clone();
            customize_btn.connect_clicked(move |_| ov.toggle_studio());
        }

        // FollowAlong buttons
        for (btn, action) in [
            (btn_translate, FollowAlongAction::Translate),
            (btn_summarize, FollowAlongAction::Summarize),
            (btn_explain, FollowAlongAction::Explain),
            (btn_rewrite, FollowAlongAction::Rewrite),
        ] {
            let ov = overlay.clone();
            btn.connect_clicked(move |_| ov.trigger_follow_along_action(action));
        }

        // Clear grabbed FollowAlong text chip
        {
            let ov = overlay.clone();
            selection_clear_btn.connect_clicked(move |_| ov.set_grabbed_text(None));
        }

        // Copy reply via wl-copy
        {
            let ov = overlay.clone();
            copy_btn.connect_clicked(move |_| {
                let text = ov.last_response_text.borrow().clone();
                if text.is_empty() {
                    return;
                }
                sysinfo::copy_to_clipboard(&text);
                ov.copy_btn.set_label("Copied ✓");
                let btn_c = ov.copy_btn.clone();
                glib::timeout_add_local_once(Duration::from_millis(1400), move || {
                    btn_c.set_label("Copy");
                });
            });
        }

        // Clear response card
        {
            let ov = overlay.clone();
            clear_btn.connect_clicked(move |_| ov.clear_response());
        }

        overlay
    }

    pub fn open(&self) {
        self.reload_configs_on_demand();
        self.studio.revealer.set_reveal_child(false);
        self.customize_btn.remove_css_class("active");
        self.entry.set_text("");

        let entry = self.entry.clone();
        self.host.open(move || {
            entry.grab_focus();
        });
    }

    /// Deepin-style AI FollowAlong entry point (`Mod+Shift+A` / `gulf-shell --toggle followalong`).
    pub fn open_follow_along(&self) {
        self.reload_configs_on_demand();
        self.studio.revealer.set_reveal_child(false);
        self.customize_btn.remove_css_class("active");

        let grabbed = sysinfo::grab_selected_text();
        let had_text = grabbed.is_some();
        self.set_grabbed_text(grabbed);

        if had_text {
            self.show_toast(
                "FollowAlong ready — choose Translate, Summarize, Explain, or Rewrite.",
            );
        } else {
            self.show_toast(
                "No selected or copied text found. Select text or type below, then pick an action.",
            );
        }

        let entry = self.entry.clone();
        if self.host.is_open() {
            entry.grab_focus();
        } else {
            self.host.open(move || {
                entry.grab_focus();
            });
        }
    }

    fn reload_configs_on_demand(&self) {
        let mut cfg = config::load_ai_config();
        // Enforce 8 GB RAM guard if ai.json was manually edited to "ollama" on a low-RAM machine
        if cfg.active_provider() == AiProvider::Ollama && !sysinfo::can_run_local_ollama() {
            let fallback = cfg.preferred_cloud_provider();
            cfg.set_provider(fallback);
            config::save_ai_config(&cfg);
            self.show_toast(&format!(
                "Local Ollama requires ≥8 GB RAM ({:.1} GB detected); using Cloud provider ({}).",
                sysinfo::total_ram_gb(),
                fallback.display_name()
            ));
        }
        *self.ai_config.borrow_mut() = cfg;
        self.refresh_provider_badge();

        self.companion.reload_force();
        self.sync_studio_from_config();
        self.refresh_placeholder();
    }

    fn refresh_placeholder(&self) {
        let cfg = self.companion.config();
        self.entry.set_placeholder_text(Some(&format!(
            "Ask {} or run a command (volume, brightness, lock, screenshot)...",
            cfg.display_name()
        )));
    }

    fn refresh_provider_badge(&self) {
        let active = self.ai_config.borrow().active_provider();
        self.provider_btn.set_label(active.badge_label());
        self.provider_btn.remove_css_class("provider-gemini");
        self.provider_btn.remove_css_class("provider-groq");
        self.provider_btn.remove_css_class("provider-ollama");
        match active {
            AiProvider::Gemini => self.provider_btn.add_css_class("provider-gemini"),
            AiProvider::Groq => self.provider_btn.add_css_class("provider-groq"),
            AiProvider::Ollama => self.provider_btn.add_css_class("provider-ollama"),
        }
    }

    fn cycle_provider(&self) {
        // Reload fresh from disk first so manual API key edits aren't overwritten
        let mut cfg = config::load_ai_config();
        let mut next = cfg.active_provider().next();

        if next == AiProvider::Ollama && !sysinfo::can_run_local_ollama() {
            let total = sysinfo::total_ram_gb();
            let fallback = cfg.preferred_cloud_provider();
            next = if fallback == cfg.active_provider() {
                if fallback == AiProvider::Gemini {
                    AiProvider::Groq
                } else {
                    AiProvider::Gemini
                }
            } else {
                fallback
            };
            self.show_toast(&format!(
                "Local Ollama requires ≥8 GB RAM ({:.1} GB detected); using Cloud provider ({}).",
                total,
                next.display_name()
            ));
        }

        cfg.set_provider(next);
        config::save_ai_config(&cfg);
        *self.ai_config.borrow_mut() = cfg;
        self.refresh_provider_badge();
    }

    fn toggle_studio(&self) {
        let opening = !self.studio.revealer.reveals_child();
        if opening {
            self.companion.reload_force();
            self.sync_studio_from_config();
            self.studio.revealer.set_reveal_child(true);
            self.customize_btn.add_css_class("active");
            self.card.add_css_class("ai-expanded");
            self.studio.preview_area.queue_draw();
        } else {
            self.studio.revealer.set_reveal_child(false);
            self.customize_btn.remove_css_class("active");
            if !self.response_revealer.reveals_child() {
                self.card.remove_css_class("ai-expanded");
            }
        }
    }

    fn sync_studio_from_config(&self) {
        let cfg = self.companion.config();
        self.studio.syncing.set(true);
        if self.studio.name_entry.text().as_str() != cfg.name.as_str() {
            self.studio.name_entry.set_text(&cfg.name);
        }
        self.studio.preview_name.set_text(&format!(
            "{} • {}",
            cfg.display_name(),
            capitalize(&cfg.education)
        ));
        self.studio.visible_check.set_active(cfg.visible);
        (self.studio.sync_buttons)(&cfg);
        self.studio.syncing.set(false);
        self.studio.preview_area.queue_draw();
    }

    fn show_toast(&self, message: &str) {
        let next = self.toast_gen.get().wrapping_add(1);
        self.toast_gen.set(next);
        self.toast_label.set_text(message);
        self.toast_revealer.set_reveal_child(true);

        let rev = self.toast_revealer.clone();
        let gen_c = self.toast_gen.clone();
        glib::timeout_add_local_once(Duration::from_millis(4500), move || {
            if gen_c.get() == next {
                rev.set_reveal_child(false);
            }
        });
    }

    fn set_grabbed_text(&self, text: Option<String>) {
        match text {
            Some(raw) if !raw.trim().is_empty() => {
                let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
                let preview = if compact.chars().count() > 54 {
                    let short: String = compact.chars().take(54).collect();
                    format!("✂ Selected: \"{}…\"", short)
                } else {
                    format!("✂ Selected: \"{}\"", compact)
                };
                self.selection_label.set_text(&preview);
                self.selection_box.set_visible(true);
                *self.grabbed_text.borrow_mut() = Some(raw);
            }
            _ => {
                self.selection_box.set_visible(false);
                *self.grabbed_text.borrow_mut() = None;
            }
        }
    }

    fn trigger_follow_along_action(&self, action: FollowAlongAction) {
        let existing = self.grabbed_text.borrow().clone();
        let target_text = if let Some(t) = existing {
            Some(t)
        } else if let Some(fresh) = sysinfo::grab_selected_text() {
            self.set_grabbed_text(Some(fresh.clone()));
            Some(fresh)
        } else {
            let typed = self.entry.text().trim().to_string();
            if !typed.is_empty() {
                self.entry.set_text("");
                self.set_grabbed_text(Some(typed.clone()));
                Some(typed)
            } else {
                None
            }
        };

        let Some(text) = target_text else {
            self.show_toast(
                "Select or copy any text first (or type below), then click Translate / Summarize / Explain / Rewrite.",
            );
            return;
        };

        let prompt = action.build_prompt(&text);
        self.dispatch_llm_prompt(prompt, Some(action.label()));
    }

    fn submit_entry(&self) {
        let prompt = self.entry.text().trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.entry.set_text("");

        // Instant Yura-style desktop commands before calling LLM
        if let Some(cmd) = ai_engine::parse_desktop_command(&prompt) {
            self.execute_desktop_command(cmd);
            return;
        }

        // If FollowAlong text is attached and the user typed an instruction, include it
        let combined = if let Some(selected) = self.grabbed_text.borrow().clone() {
            format!("{}\n\nReference text:\n{}", prompt, selected)
        } else {
            prompt
        };

        self.dispatch_llm_prompt(combined, None);
    }

    fn execute_desktop_command(&self, cmd: DesktopCommand) {
        let comp_name = self.companion.config().display_name().to_string();
        match cmd {
            DesktopCommand::SetVolume(pct) => {
                sysinfo::set_volume_sync(pct as f64);
                (self.on_osd)(OsdKind::Volume);
                self.companion.set_mood(CompanionMood::Happy);
                self.show_response(
                    &format!("✦ {} • System", comp_name),
                    &format!("✓ Volume set to {}%", pct),
                    false,
                );
            }
            DesktopCommand::AdjustVolume(delta) => {
                let (cur, _) = sysinfo::get_volume();
                let next = (cur + delta as f64).clamp(0.0, 100.0).round() as u32;
                sysinfo::set_volume_sync(next as f64);
                (self.on_osd)(OsdKind::Volume);
                self.companion.set_mood(CompanionMood::Happy);
                self.show_response(
                    &format!("✦ {} • System", comp_name),
                    &format!("✓ Volume set to {}%", next),
                    false,
                );
            }
            DesktopCommand::ToggleMute => {
                sysinfo::toggle_mute();
                let (_, muted) = sysinfo::get_volume();
                (self.on_osd)(OsdKind::Volume);
                self.companion.set_mood(CompanionMood::Happy);
                let msg = if muted {
                    "✓ Audio muted"
                } else {
                    "✓ Audio unmuted"
                };
                self.show_response(&format!("✦ {} • System", comp_name), msg, false);
            }
            DesktopCommand::SetBrightness(pct) => {
                sysinfo::set_brightness_sync(pct as f64);
                (self.on_osd)(OsdKind::Brightness);
                self.companion.set_mood(CompanionMood::Happy);
                let msg = if sysinfo::get_brightness().is_some() {
                    format!("✓ Brightness set to {}%", pct)
                } else {
                    format!(
                        "✓ Brightness command sent ({}%; no backlight device detected)",
                        pct
                    )
                };
                self.show_response(&format!("✦ {} • System", comp_name), &msg, false);
            }
            DesktopCommand::Screenshot => {
                self.companion.set_mood(CompanionMood::Happy);
                self.host.close();
                glib::timeout_add_local_once(Duration::from_millis(220), || {
                    niri::run_action(&["screenshot"]);
                });
            }
            DesktopCommand::SwitchLanguage => {
                niri::switch_layout_next();
                (self.on_language_switched)();
                self.companion.set_mood(CompanionMood::Happy);
                let code = niri::query_keyboard_layouts()
                    .map(|l| niri::short_layout_code(&l).1)
                    .unwrap_or_else(|| "next layout".to_string());
                self.show_response(
                    &format!("✦ {} • System", comp_name),
                    &format!("✓ Switched keyboard language to {}", code),
                    false,
                );
            }
            DesktopCommand::Lock => {
                self.host.close();
                glib::timeout_add_local_once(Duration::from_millis(120), || {
                    sysinfo::lock_session();
                });
            }
        }
    }

    fn dispatch_llm_prompt(&self, prompt: String, action_tag: Option<&str>) {
        // Reload both JSON configs fresh so manual edits apply immediately without restarting
        let mut cfg = config::load_ai_config();
        if cfg.active_provider() == AiProvider::Ollama && !sysinfo::can_run_local_ollama() {
            let fallback = cfg.preferred_cloud_provider();
            cfg.set_provider(fallback);
            config::save_ai_config(&cfg);
            self.show_toast(&format!(
                "Local Ollama requires ≥8 GB RAM ({:.1} GB detected); using Cloud provider ({}).",
                sysinfo::total_ram_gb(),
                fallback.display_name()
            ));
        }
        *self.ai_config.borrow_mut() = cfg.clone();
        self.refresh_provider_badge();

        self.companion.reload_force();
        let comp_cfg = self.companion.config();

        let next_req = self.request_gen.get().wrapping_add(1);
        self.request_gen.set(next_req);

        let provider_label = cfg.active_provider().display_name();
        let header = match action_tag {
            Some(tag) => format!(
                "✦ {} • {} • {}",
                comp_cfg.display_name(),
                provider_label,
                tag
            ),
            None => format!("✦ {} • {}", comp_cfg.display_name(), provider_label),
        };

        self.companion.set_mood(CompanionMood::Thinking);
        self.send_btn.set_sensitive(false);
        self.show_response(
            &header,
            &format!(
                "{} is thinking via {}…",
                comp_cfg.display_name(),
                provider_label
            ),
            false,
        );

        // Run curl HTTP call on lightweight std::thread (NO tokio runtime)
        thread::spawn(move || {
            let reply = ai_engine::execute_query(cfg, &comp_cfg, &prompt);
            glib::MainContext::default().invoke(move || {
                AI_REPLY_DISPATCHER.with(|slot| {
                    if let Some(cb) = slot.borrow().as_ref() {
                        cb(next_req, reply);
                    }
                });
            });
        });
    }

    fn handle_ai_reply(&self, req_id: u64, reply: AiResponse) {
        if req_id != self.request_gen.get() {
            return;
        }
        self.send_btn.set_sensitive(true);

        if let Some(notice) = reply.ram_guard_notice {
            self.show_toast(&notice);
        }

        let comp_name = self.companion.config().display_name().to_string();
        let header = format!("✦ {} • {}", comp_name, reply.provider_name);
        self.show_response(&header, &reply.text, reply.is_error);

        if reply.is_error {
            self.companion.set_mood(CompanionMood::Idle);
        } else {
            self.companion.set_mood(CompanionMood::Happy);
        }
    }

    fn show_response(&self, header: &str, text: &str, is_error: bool) {
        self.response_header_label.set_text(header);
        self.response_label.set_text(text);
        if is_error {
            self.response_label.add_css_class("ai-response-error");
        } else {
            self.response_label.remove_css_class("ai-response-error");
        }
        *self.last_response_text.borrow_mut() = text.to_string();
        self.copy_btn.set_label("Copy");
        self.card.add_css_class("ai-expanded");
        self.response_revealer.set_reveal_child(true);
    }

    fn clear_response(&self) {
        self.request_gen.set(self.request_gen.get().wrapping_add(1));
        self.send_btn.set_sensitive(true);
        self.companion.set_mood(CompanionMood::Idle);
        *self.last_response_text.borrow_mut() = String::new();
        self.response_revealer.set_reveal_child(false);
        if !self.studio.revealer.reveals_child() {
            self.card.remove_css_class("ai-expanded");
        }
    }
}

fn make_follow_btn(label: &str) -> Button {
    let btn = Button::with_label(label);
    btn.add_css_class("ai-follow-chip");
    btn
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn parse_hex_preview(hex: &str) -> (f64, f64, f64) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        }
    }
    (0.133, 0.188, 0.235)
}

fn build_companion_studio(companion: CompanionState) -> StudioControls {
    let revealer = Revealer::new();
    revealer.set_transition_type(RevealerTransitionType::SlideUp);
    revealer.set_transition_duration(180);
    revealer.set_reveal_child(false);

    let panel = GtkBox::new(Orientation::Horizontal, 14);
    panel.add_css_class("studio-card");

    let syncing = Rc::new(Cell::new(false));

    // Left Column: Live Avatar Preview + Visibility toggle
    let left_col = GtkBox::new(Orientation::Vertical, 6);
    left_col.add_css_class("studio-preview-col");
    left_col.set_valign(Align::Center);
    left_col.set_halign(Align::Center);

    let preview_area = DrawingArea::new();
    preview_area.set_content_width(92);
    preview_area.set_content_height(102);
    {
        let comp_c = companion.clone();
        preview_area.set_draw_func(move |_, cr, w, h| {
            let cfg = comp_c.config();
            let frame = comp_c.anim_frame();
            companion::draw_companion(cr, w as f64, h as f64, &cfg, frame);
        });
    }

    let init_cfg = companion.config();
    let preview_name = Label::new(Some(&format!(
        "{} • {}",
        init_cfg.display_name(),
        capitalize(&init_cfg.education)
    )));
    preview_name.add_css_class("studio-preview-name");
    preview_name.set_halign(Align::Center);

    let visible_check = CheckButton::with_label("Show on Shelf");
    visible_check.add_css_class("studio-visible-check");
    visible_check.set_active(init_cfg.visible);
    visible_check.set_halign(Align::Center);
    {
        let comp_c = companion.clone();
        let sync_c = syncing.clone();
        visible_check.connect_toggled(move |chk| {
            if sync_c.get() {
                return;
            }
            let mut cfg = comp_c.config();
            cfg.visible = chk.is_active();
            comp_c.set_config(cfg, true);
        });
    }

    left_col.append(&preview_area);
    left_col.append(&preview_name);
    left_col.append(&visible_check);

    // Right Column: Compact interactive RPG selectors
    let right_col = GtkBox::new(Orientation::Vertical, 6);
    right_col.set_hexpand(true);

    // Row 0: Name input
    let name_row = GtkBox::new(Orientation::Horizontal, 8);
    name_row.set_valign(Align::Center);
    let name_lbl = make_studio_label("Name");
    let name_entry = Entry::new();
    name_entry.add_css_class("studio-name-entry");
    name_entry.set_hexpand(true);
    name_entry.set_text(&init_cfg.name);
    name_entry.set_placeholder_text(Some("Companion name..."));
    {
        let comp_c = companion.clone();
        let sync_c = syncing.clone();
        let prev_lbl = preview_name.clone();
        name_entry.connect_changed(move |e| {
            if sync_c.get() {
                return;
            }
            let mut cfg = comp_c.config();
            cfg.name = e.text().to_string();
            prev_lbl.set_text(&format!(
                "{} • {}",
                cfg.display_name(),
                capitalize(&cfg.education)
            ));
            comp_c.set_config(cfg, true);
        });
    }
    name_row.append(&name_lbl);
    name_row.append(&name_entry);
    right_col.append(&name_row);

    let mut sync_closures: Vec<Box<dyn Fn(&CompanionConfig)>> = Vec::new();

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Skin",
        &[
            ("light", "Light"),
            ("warm", "Warm"),
            ("tan", "Tan"),
            ("deep", "Deep"),
        ],
        |c| c.skin_tone.as_str(),
        |c, v| c.skin_tone = v,
    );

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Hair",
        &[
            ("modern", "Modern"),
            ("curly", "Curly"),
            ("spiky", "Spiky"),
            ("long", "Long"),
        ],
        |c| c.hair_style.as_str(),
        |c, v| c.hair_style = v,
    );

    // Hair Color Swatch Row
    {
        let color_row = GtkBox::new(Orientation::Horizontal, 4);
        color_row.set_valign(Align::Center);
        color_row.append(&make_studio_label("Color"));

        let swatch_box = GtkBox::new(Orientation::Horizontal, 5);
        let mut swatch_btns: Vec<(String, Button)> = Vec::new();

        for &(name, hex) in HAIR_COLOR_PRESETS {
            let dot = DrawingArea::new();
            dot.set_content_width(14);
            dot.set_content_height(14);
            let rgb = parse_hex_preview(hex);
            dot.set_draw_func(move |_, cr, w, h| {
                let r = (w.min(h) as f64) / 2.0 - 1.0;
                cr.set_source_rgb(rgb.0, rgb.1, rgb.2);
                cr.arc(w as f64 / 2.0, h as f64 / 2.0, r, 0.0, 2.0 * PI);
                let _ = cr.fill();
            });

            let b = Button::new();
            b.add_css_class("studio-swatch-btn");
            b.set_tooltip_text(Some(&format!("{} ({})", name, hex)));
            b.set_child(Some(&dot));
            swatch_box.append(&b);
            swatch_btns.push((hex.to_string(), b));
        }

        let grp_rc = Rc::new(swatch_btns);
        for (hex, b) in grp_rc.iter() {
            let hex_c = hex.clone();
            let comp_c = companion.clone();
            let grp = grp_rc.clone();
            b.connect_clicked(move |_| {
                let mut cfg = comp_c.config();
                cfg.hair_color = hex_c.clone();
                for (h, btn) in grp.iter() {
                    if h.eq_ignore_ascii_case(&hex_c) {
                        btn.add_css_class("selected");
                    } else {
                        btn.remove_css_class("selected");
                    }
                }
                comp_c.set_config(cfg, true);
            });
        }

        {
            let grp = grp_rc.clone();
            sync_closures.push(Box::new(move |cfg: &CompanionConfig| {
                for (h, btn) in grp.iter() {
                    if h.eq_ignore_ascii_case(cfg.hair_color.trim()) {
                        btn.add_css_class("selected");
                    } else {
                        btn.remove_css_class("selected");
                    }
                }
            }));
        }

        color_row.append(&swatch_box);
        right_col.append(&color_row);
    }

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Outfit",
        &[
            ("hoodie", "Hoodie"),
            ("thobe", "Thobe"),
            ("blazer", "Blazer"),
            ("cyber", "Cyber"),
        ],
        |c| c.outfit.as_str(),
        |c, v| c.outfit = v,
    );

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Gear",
        &[
            ("none", "None"),
            ("glasses", "Glasses"),
            ("headphones", "Audio"),
            ("visor", "Visor"),
        ],
        |c| c.accessory.as_str(),
        |c, v| c.accessory = v,
    );

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Role",
        &[
            ("developer", "Dev"),
            ("business", "Business"),
            ("translator", "Translate"),
            ("general", "General"),
        ],
        |c| c.education.as_str(),
        |c, v| c.education = v,
    );

    add_option_row(
        &right_col,
        &companion,
        &preview_name,
        &mut sync_closures,
        "Tone",
        &[
            ("friendly", "Friendly"),
            ("concise", "Concise"),
            ("formal", "Formal"),
        ],
        |c| c.tone.as_str(),
        |c, v| c.tone = v,
    );

    panel.append(&left_col);
    panel.append(&right_col);
    revealer.set_child(Some(&panel));

    let sync_buttons: Rc<dyn Fn(&CompanionConfig)> = Rc::new(move |cfg: &CompanionConfig| {
        for f in &sync_closures {
            f(cfg);
        }
    });
    sync_buttons(&init_cfg);

    StudioControls {
        revealer,
        preview_area,
        preview_name,
        name_entry,
        visible_check,
        syncing,
        sync_buttons,
    }
}

fn make_studio_label(text: &str) -> Label {
    let lbl = Label::new(Some(text));
    lbl.add_css_class("studio-row-label");
    lbl.set_halign(Align::Start);
    lbl.set_xalign(0.0);
    lbl.set_width_chars(6);
    lbl
}

#[allow(clippy::too_many_arguments)]
fn add_option_row<G, S>(
    container: &GtkBox,
    companion: &CompanionState,
    preview_name: &Label,
    sync_closures: &mut Vec<Box<dyn Fn(&CompanionConfig)>>,
    label: &str,
    options: &[(&str, &str)],
    getter: G,
    setter: S,
) where
    G: Fn(&CompanionConfig) -> &str + 'static,
    S: Fn(&mut CompanionConfig, String) + 'static,
{
    let row = GtkBox::new(Orientation::Horizontal, 4);
    row.set_valign(Align::Center);
    row.append(&make_studio_label(label));

    let btn_box = GtkBox::new(Orientation::Horizontal, 4);
    btn_box.set_hexpand(true);
    let mut group_btns: Vec<(String, Button)> = Vec::new();

    for &(val, disp) in options {
        let b = Button::with_label(disp);
        b.add_css_class("studio-opt-btn");
        btn_box.append(&b);
        group_btns.push((val.to_string(), b));
    }

    let group_rc = Rc::new(group_btns);
    let setter_rc = Rc::new(setter);

    for (val, b) in group_rc.iter() {
        let val_c = val.clone();
        let comp_c = companion.clone();
        let grp = group_rc.clone();
        let prev_lbl = preview_name.clone();
        let set_fn = setter_rc.clone();
        b.connect_clicked(move |_| {
            let mut cfg = comp_c.config();
            set_fn(&mut cfg, val_c.clone());
            for (v, btn) in grp.iter() {
                if v == &val_c {
                    btn.add_css_class("selected");
                } else {
                    btn.remove_css_class("selected");
                }
            }
            prev_lbl.set_text(&format!(
                "{} • {}",
                cfg.display_name(),
                capitalize(&cfg.education)
            ));
            comp_c.set_config(cfg, true);
        });
    }

    let grp = group_rc.clone();
    sync_closures.push(Box::new(move |cfg: &CompanionConfig| {
        let cur = getter(cfg).trim().to_ascii_lowercase();
        for (v, btn) in grp.iter() {
            if v == &cur {
                btn.add_css_class("selected");
            } else {
                btn.remove_css_class("selected");
            }
        }
    }));

    row.append(&btn_box);
    container.append(&row);
}
