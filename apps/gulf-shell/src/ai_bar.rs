use crate::ai_engine::{self, AiResponse, ChatTurn, DesktopCommand, FollowAlongAction};
use crate::chat_history::{self, ChatMessage, ChatStore, ChatThread};
use crate::companion::{CompanionMood, CompanionState};
use crate::config::{self, AiConfig, AiProvider};
use crate::doctor::{self, DoctorReport, HealthLevel};
use crate::ipc::OsdKind;
use crate::modes;
use crate::niri;
use crate::overlays::{CardAnchor, OverlayHost};
use crate::sysinfo;
use crate::widgets::{self, CompleteTaskResult, TasksWidgetHandle};
use gtk::prelude::*;
use gtk::{
    glib, pango, Align, Application, Box as GtkBox, Button, Entry, Label,
    Orientation, PolicyType, Revealer, RevealerTransitionType, ScrolledWindow,
    Stack, StackTransitionType,
};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

static DOCTOR_FIX_SEQ: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static AI_REPLY_DISPATCHER: RefCell<Option<Rc<dyn Fn(u64, AiResponse)>>> = const { RefCell::new(None) };
    static DOCTOR_REPORT_DISPATCHER: RefCell<Option<Rc<dyn Fn(u64, DoctorReport)>>> = const { RefCell::new(None) };
    static DOCTOR_FIX_CALLBACKS: RefCell<Vec<(u64, Box<dyn FnOnce(Result<String, String>)>)>> = const { RefCell::new(Vec::new()) };
}

const MAX_HISTORY_TURNS: usize = 10;

#[derive(Clone)]
pub struct AiBarOverlay {
    pub host: OverlayHost,
    stack: Stack,
    tab_chat_btn: Button,
    tab_chats_btn: Button,
    header_badge: Label,
    entry: Entry,
    send_btn: Button,
    online_btn: Button,
    offline_btn: Button,
    can_run_offline: bool,
    toast_revealer: Revealer,
    toast_label: Label,
    toast_gen: Rc<Cell<u64>>,
    selection_box: GtkBox,
    selection_label: Label,
    grabbed_text: Rc<RefCell<Option<String>>>,
    messages_box: GtkBox,
    messages_scroll: ScrolledWindow,
    chats_list_box: GtkBox,
    chat_store: Rc<RefCell<ChatStore>>,
    current_thread: Rc<RefCell<ChatThread>>,
    thinking_text: Rc<RefCell<Option<String>>>,
    request_gen: Rc<Cell<u64>>,
    ai_config: Rc<RefCell<AiConfig>>,
    companion: CompanionState,
    tasks_widget: TasksWidgetHandle,
    on_osd: Rc<dyn Fn(OsdKind)>,
    on_language_switched: Rc<dyn Fn()>,
}

impl AiBarOverlay {
    pub fn new<F, O, L>(
        app: &Application,
        companion: CompanionState,
        tasks_widget: TasksWidgetHandle,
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

        // Check MemTotal from /proc/meminfo once at startup (cached via OnceLock)
        let can_run_offline = sysinfo::can_run_local_ollama();

        let mut initial_ai_cfg = config::load_ai_config();
        if initial_ai_cfg.active_provider() == AiProvider::Ollama && !can_run_offline {
            let fallback = initial_ai_cfg.preferred_cloud_provider();
            initial_ai_cfg.set_provider(fallback);
            config::save_ai_config(&initial_ai_cfg);
        }
        let ai_config = Rc::new(RefCell::new(initial_ai_cfg));

        let loaded_store = chat_history::load_chats();
        let initial_thread = loaded_store
            .threads
            .first()
            .cloned()
            .unwrap_or_else(new_empty_thread);

        let card = GtkBox::new(Orientation::Vertical, 10);
        card.add_css_class("glass-pill-card");
        card.add_css_class("ai-pill-card");
        card.add_css_class("ai-expanded");
        card.set_width_request(580);

        // ====================================================================
        // Top Header: Segmented Tab Bar (Chat | Chats) + Badge + Settings gear + New
        // ====================================================================
        let header_row = GtkBox::new(Orientation::Horizontal, 8);
        header_row.set_valign(Align::Center);
        header_row.set_hexpand(true);

        let tab_bar = GtkBox::new(Orientation::Horizontal, 2);
        tab_bar.add_css_class("ai-tab-bar");

        let tab_chat_btn = Button::with_label("Chat");
        tab_chat_btn.add_css_class("ai-tab-btn");
        tab_chat_btn.add_css_class("active");

        let tab_chats_btn = Button::with_label("Chats");
        tab_chats_btn.add_css_class("ai-tab-btn");

        tab_bar.append(&tab_chat_btn);
        tab_bar.append(&tab_chats_btn);

        let header_badge = Label::new(None);
        header_badge.add_css_class("ai-header-badge");
        header_badge.set_hexpand(true);
        header_badge.set_halign(Align::Center);
        header_badge.set_ellipsize(pango::EllipsizeMode::End);

        let new_chat_btn = Button::with_label("+ New");
        new_chat_btn.add_css_class("ai-new-chat-btn");
        new_chat_btn.set_tooltip_text(Some("Start a fresh conversation"));

        // Sleek gear: opens the standalone Gulf Settings app on the AI page.
        let settings_btn = Button::with_label("⚙");
        settings_btn.add_css_class("ai-gear-btn");
        settings_btn.set_tooltip_text(Some("Open Gulf Settings"));
        settings_btn.connect_clicked(|_| crate::shelf::open_settings("ai"));

        header_row.append(&tab_bar);
        header_row.append(&header_badge);
        header_row.append(&settings_btn);
        header_row.append(&new_chat_btn);

        // ====================================================================
        // Stack: Page 1 (Chat), Page 2 (Chats)
        // ====================================================================
        let stack = Stack::new();
        stack.set_transition_type(StackTransitionType::Crossfade);
        stack.set_transition_duration(150);
        stack.set_vhomogeneous(false);

        // --- Page 1: Chat ---
        let chat_page = GtkBox::new(Orientation::Vertical, 8);

        let messages_box = GtkBox::new(Orientation::Vertical, 8);
        messages_box.add_css_class("ai-messages-list");
        messages_box.set_valign(Align::Start);

        let messages_scroll = ScrolledWindow::new();
        messages_scroll.add_css_class("ai-chat-scroll");
        messages_scroll.set_hscrollbar_policy(PolicyType::Never);
        messages_scroll.set_vscrollbar_policy(PolicyType::Automatic);
        messages_scroll.set_min_content_height(170);
        messages_scroll.set_max_content_height(300);
        messages_scroll.set_propagate_natural_height(true);
        messages_scroll.set_child(Some(&messages_box));

        // Toast / Hint Banner (shown ONLY on explicit user triggers, never on startup for online)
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

        // FollowAlong Grabbed Selection Chip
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

        // Compact Control Bar: 2-Pill Provider Switcher + FollowAlong Chips
        let toolbar_row = GtkBox::new(Orientation::Horizontal, 6);
        toolbar_row.set_valign(Align::Center);
        toolbar_row.set_hexpand(true);

        let provider_group = GtkBox::new(Orientation::Horizontal, 4);
        provider_group.add_css_class("ai-provider-group");

        let online_btn = Button::with_label("Gulf AI Online");
        online_btn.add_css_class("ai-provider-pill");
        online_btn.set_tooltip_text(Some("Use Gulf AI Online (cloud)"));

        let offline_label = if can_run_offline {
            "Gulf AI Offline"
        } else {
            "Gulf AI Offline 🔒"
        };
        let offline_btn = Button::with_label(offline_label);
        offline_btn.add_css_class("ai-provider-pill");
        if can_run_offline {
            offline_btn.set_tooltip_text(Some("Use Gulf AI Offline (local model)"));
        } else {
            offline_btn.add_css_class("provider-locked");
            offline_btn.set_tooltip_text(Some("Gulf AI Offline requires ≥8 GB RAM"));
        }

        provider_group.append(&online_btn);
        provider_group.append(&offline_btn);

        let follow_bar = GtkBox::new(Orientation::Horizontal, 4);
        follow_bar.set_hexpand(true);
        follow_bar.set_halign(Align::End);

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

        toolbar_row.append(&provider_group);
        toolbar_row.append(&follow_bar);

        // Prompt Input Row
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

        chat_page.append(&messages_scroll);
        chat_page.append(&toast_revealer);
        chat_page.append(&selection_box);
        chat_page.append(&toolbar_row);
        chat_page.append(&input_row);

        // --- Page 2: Chats History ---
        let chats_page = GtkBox::new(Orientation::Vertical, 8);
        let chats_header = GtkBox::new(Orientation::Horizontal, 8);
        chats_header.set_valign(Align::Center);

        let chats_title = Label::new(Some("Conversation History"));
        chats_title.add_css_class("panel-header-title");
        chats_title.set_halign(Align::Start);
        chats_title.set_hexpand(true);

        let chats_new_btn = Button::with_label("+ New Chat");
        chats_new_btn.add_css_class("ai-new-chat-btn");

        chats_header.append(&chats_title);
        chats_header.append(&chats_new_btn);

        let chats_list_box = GtkBox::new(Orientation::Vertical, 6);
        let chats_scroll = ScrolledWindow::new();
        chats_scroll.add_css_class("ai-chat-scroll");
        chats_scroll.set_hscrollbar_policy(PolicyType::Never);
        chats_scroll.set_vscrollbar_policy(PolicyType::Automatic);
        chats_scroll.set_min_content_height(260);
        chats_scroll.set_max_content_height(330);
        chats_scroll.set_child(Some(&chats_list_box));

        chats_page.append(&chats_header);
        chats_page.append(&chats_scroll);

        stack.add_named(&chat_page, Some("chat"));
        stack.add_named(&chats_page, Some("chats"));
        stack.set_visible_child_name("chat");

        card.append(&header_row);
        card.append(&stack);

        let host = OverlayHost::new(
            app,
            "gulf-shell-ai",
            CardAnchor::BottomCenter,
            &card,
            on_close_notify,
        );

        let overlay = Self {
            host,
            stack: stack.clone(),
            tab_chat_btn: tab_chat_btn.clone(),
            tab_chats_btn: tab_chats_btn.clone(),
            header_badge,
            entry: entry.clone(),
            send_btn: send_btn.clone(),
            online_btn: online_btn.clone(),
            offline_btn: offline_btn.clone(),
            can_run_offline,
            toast_revealer,
            toast_label,
            toast_gen: Rc::new(Cell::new(0)),
            selection_box,
            selection_label,
            grabbed_text: Rc::new(RefCell::new(None)),
            messages_box,
            messages_scroll,
            chats_list_box,
            chat_store: Rc::new(RefCell::new(loaded_store)),
            current_thread: Rc::new(RefCell::new(initial_thread)),
            thinking_text: Rc::new(RefCell::new(None)),
            request_gen: Rc::new(Cell::new(0)),
            ai_config,
            companion: companion.clone(),
            tasks_widget,
            on_osd,
            on_language_switched,
        };

        overlay.refresh_provider_ui();
        overlay.refresh_placeholder();
        overlay.render_chat_feed();
        overlay.render_chats_list();

        // Register safe main-thread dispatchers for async std::thread work
        AI_REPLY_DISPATCHER.with(|slot| {
            let ov = overlay.clone();
            *slot.borrow_mut() = Some(Rc::new(move |req_id: u64, reply: AiResponse| {
                ov.handle_ai_reply(req_id, reply);
            }));
        });

        DOCTOR_REPORT_DISPATCHER.with(|slot| {
            let ov = overlay.clone();
            *slot.borrow_mut() = Some(Rc::new(move |req_id: u64, report: DoctorReport| {
                ov.handle_doctor_report(req_id, report);
            }));
        });

        // Keep badge and placeholder synced when companion.json changes (saved by Gulf Settings or XP/Lv)
        {
            let ov = overlay.clone();
            companion.subscribe(move || {
                ov.refresh_placeholder();
                ov.refresh_header_badge();
            });
        }

        // Tab switching
        {
            let ov = overlay.clone();
            tab_chat_btn.connect_clicked(move |_| ov.switch_tab("chat"));
        }
        {
            let ov = overlay.clone();
            tab_chats_btn.connect_clicked(move |_| ov.switch_tab("chats"));
        }

        // New Chat buttons (header & Chats tab)
        {
            let ov = overlay.clone();
            new_chat_btn.connect_clicked(move |_| ov.start_new_chat());
        }
        {
            let ov = overlay.clone();
            chats_new_btn.connect_clicked(move |_| ov.start_new_chat());
        }

        // Provider Switcher pills (Gulf AI Online / Gulf AI Offline)
        {
            let ov = overlay.clone();
            online_btn.connect_clicked(move |_| ov.select_online_provider());
        }
        {
            let ov = overlay.clone();
            offline_btn.connect_clicked(move |_| ov.select_offline_provider());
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

        overlay
    }

    pub fn is_open(&self) -> bool {
        self.host.is_open()
    }

    pub fn open(&self) {
        self.reload_configs_on_demand();
        self.switch_tab("chat");

        let entry = self.entry.clone();
        self.host.open(move || {
            entry.grab_focus();
        });
    }

    /// Deepin-style AI FollowAlong entry point (`Mod+Shift+A` / `gulf-shell --toggle followalong`).
    pub fn open_follow_along(&self) {
        self.reload_configs_on_demand();
        self.switch_tab("chat");

        let grabbed = sysinfo::grab_selected_text();
        let had_text = grabbed.is_some();
        self.set_grabbed_text(grabbed);

        if had_text {
            self.show_toast(
                "FollowAlong ready — choose Translate, Summarize, Explain, or Rewrite.",
                3500,
            );
        } else {
            self.show_toast(
                "No selected or copied text found. Select text or type below, then pick an action.",
                3500,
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

    /// Triggered directly from the automatic floating FollowAlong selection pill.
    pub fn open_follow_along_with_action(&self, selected_text: String, action: FollowAlongAction) {
        self.reload_configs_on_demand();
        self.switch_tab("chat");
        self.set_grabbed_text(Some(selected_text.clone()));

        let entry = self.entry.clone();
        if !self.host.is_open() {
            self.host.open(move || {
                entry.grab_focus();
            });
        } else {
            entry.grab_focus();
        }

        let display_user_msg = format!(
            "{}: \"{}\"",
            action.label(),
            compact_snippet(&selected_text, 120)
        );
        let prompt = action.build_prompt(&selected_text);
        self.dispatch_llm_prompt(display_user_msg, prompt, Some(action.label()));
    }

    /// Opens Gulf AI `Chat` and immediately sends a prompt (e.g. from Smart Clipboard bubbles).
    pub fn open_and_send_prompt(
        &self,
        display_user_msg: String,
        llm_prompt: String,
        action_tag: Option<&str>,
    ) {
        self.reload_configs_on_demand();
        self.switch_tab("chat");
        self.set_grabbed_text(None);

        let entry = self.entry.clone();
        if !self.host.is_open() {
            self.host.open(move || {
                entry.grab_focus();
            });
        } else {
            entry.grab_focus();
        }

        self.dispatch_llm_prompt(display_user_msg, llm_prompt, action_tag);
    }

    /// Schedules a lightweight GLib timer (`timer <N>m [label]` or right-click Quick 5m Timer).
    pub fn start_quick_timer(&self, minutes: u32, label: Option<String>, silent_in_chat: bool) {
        let mins = minutes.clamp(1, 720);
        let label_clean = label
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty());

        let scheduled_msg = match &label_clean {
            Some(lbl) => format!("⏱ Timer set for {}m ({})", mins, lbl),
            None => format!("⏱ Timer set for {}m", mins),
        };

        if silent_in_chat {
            self.companion
                .say_with_mood(&scheduled_msg, CompanionMood::Happy);
        } else {
            self.companion.set_mood(CompanionMood::Happy);
            self.append_system_message(&scheduled_msg);
        }

        let comp_c = self.companion.clone();
        let label_done = label_clean.clone();
        glib::timeout_add_seconds_local_once(mins * 60, move || {
            let done_msg = match &label_done {
                Some(lbl) => format!("⏰ Time's up: {}!", lbl),
                None => format!("⏰ {}m timer finished!", mins),
            };
            comp_c.say_with_mood(&done_msg, CompanionMood::Happy);
            sysinfo::send_notification("Gulf AI Timer", &done_msg);
        });
    }

    /// Schedules a lightweight GLib focus timer without immediately overwriting a welcome bubble.
    pub fn start_focus_timer_quiet(&self, minutes: u32, label: Option<String>) {
        let mins = minutes.clamp(1, 720);
        let label_clean = label
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty());

        let comp_c = self.companion.clone();
        glib::timeout_add_seconds_local_once(mins * 60, move || {
            let done_msg = match &label_clean {
                Some(lbl) => format!("⏰ Time's up: {}!", lbl),
                None => format!("⏰ {}m focus timer finished!", mins),
            };
            comp_c.say_with_mood(&done_msg, CompanionMood::Happy);
            sysinfo::send_notification("Gulf OS Focus Timer", &done_msg);
        });
    }

    fn switch_tab(&self, tab: &str) {
        self.stack.set_visible_child_name(tab);
        set_css_flag(&self.tab_chat_btn, "active", tab == "chat");
        set_css_flag(&self.tab_chats_btn, "active", tab == "chats");

        match tab {
            "chats" => {
                *self.chat_store.borrow_mut() = chat_history::load_chats();
                self.render_chats_list();
            }
            _ => {
                self.scroll_chat_to_bottom();
            }
        }
    }

    fn start_new_chat(&self) {
        // Cancel any in-flight request for the old thread
        self.request_gen.set(self.request_gen.get().wrapping_add(1));
        *self.thinking_text.borrow_mut() = None;
        self.send_btn.set_sensitive(true);
        self.companion.set_mood(CompanionMood::Idle);
        *self.current_thread.borrow_mut() = new_empty_thread();
        self.set_grabbed_text(None);
        self.render_chat_feed();
        self.render_chats_list();
        self.switch_tab("chat");
        self.entry.grab_focus();
    }

    fn resume_thread(&self, thread_id: &str) {
        let maybe_thread = self.chat_store.borrow().get_thread(thread_id).cloned();
        if let Some(thread) = maybe_thread {
            self.request_gen.set(self.request_gen.get().wrapping_add(1));
            *self.thinking_text.borrow_mut() = None;
            self.send_btn.set_sensitive(true);
            *self.current_thread.borrow_mut() = thread;
            self.render_chat_feed();
            self.render_chats_list();
            self.switch_tab("chat");
            self.entry.grab_focus();
        }
    }

    fn delete_thread(&self, thread_id: &str) {
        let deleted = {
            let mut store = self.chat_store.borrow_mut();
            let removed = store.delete_thread(thread_id);
            if removed {
                chat_history::save_chats(&store);
            }
            removed
        };
        if !deleted {
            return;
        }
        let is_current = self.current_thread.borrow().id == thread_id;
        if is_current {
            *self.current_thread.borrow_mut() = new_empty_thread();
            self.render_chat_feed();
        }
        self.render_chats_list();
    }

    fn reload_configs_on_demand(&self) {
        let mut cfg = config::load_ai_config();
        // Silently enforce <8 GB RAM guard without showing any yellow warning banner
        if cfg.active_provider() == AiProvider::Ollama && !self.can_run_offline {
            let fallback = cfg.preferred_cloud_provider();
            cfg.set_provider(fallback);
            config::save_ai_config(&cfg);
        }
        *self.ai_config.borrow_mut() = cfg;
        self.refresh_provider_ui();

        self.companion.reload_force();
        self.refresh_header_badge();
        self.refresh_placeholder();
    }

    fn refresh_placeholder(&self) {
        let cfg = self.companion.config();
        self.entry.set_placeholder_text(Some(&format!(
            "Ask {}, switch modes (work mode), manage tasks, or run doctor...",
            cfg.display_name()
        )));
    }

    fn refresh_header_badge(&self) {
        let comp = self.companion.config();
        let active = self.ai_config.borrow().active_provider();
        self.header_badge.set_text(&format!(
            "✦ {} • {}",
            comp.display_name(),
            active.display_name()
        ));
    }

    fn refresh_provider_ui(&self) {
        let active = self.ai_config.borrow().active_provider();
        let online_active = active.is_online();
        set_css_flag(&self.online_btn, "active", online_active);
        set_css_flag(
            &self.offline_btn,
            "active",
            !online_active && self.can_run_offline,
        );
        self.refresh_header_badge();
    }

    fn select_online_provider(&self) {
        let mut cfg = config::load_ai_config();
        if !cfg.active_provider().is_online() {
            let target = cfg.preferred_cloud_provider();
            cfg.set_provider(target);
            config::save_ai_config(&cfg);
        }
        *self.ai_config.borrow_mut() = cfg;
        self.refresh_provider_ui();
    }

    fn select_offline_provider(&self) {
        if !self.can_run_offline {
            // Keep active cloud provider untouched; show brief 3s auto-dismissing hint
            self.show_toast(
                "Gulf AI Offline requires ≥8 GB RAM; using Gulf AI Online.",
                3000,
            );
            return;
        }
        let mut cfg = config::load_ai_config();
        cfg.set_provider(AiProvider::Ollama);
        config::save_ai_config(&cfg);
        *self.ai_config.borrow_mut() = cfg;
        self.refresh_provider_ui();
    }

    fn show_toast(&self, message: &str, duration_ms: u64) {
        let next = self.toast_gen.get().wrapping_add(1);
        self.toast_gen.set(next);
        self.toast_label.set_text(message);
        self.toast_revealer.set_reveal_child(true);

        let rev = self.toast_revealer.clone();
        let gen_c = self.toast_gen.clone();
        glib::timeout_add_local_once(Duration::from_millis(duration_ms), move || {
            if gen_c.get() == next {
                rev.set_reveal_child(false);
            }
        });
    }

    fn set_grabbed_text(&self, text: Option<String>) {
        match text {
            Some(raw) if !raw.trim().is_empty() => {
                let preview = format!("✂ Selected: \"{}\"", compact_snippet(&raw, 54));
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
                "Select or copy text first (or type below), then click Translate / Summarize / Explain / Rewrite.",
                3500,
            );
            return;
        };

        let display_user_msg = format!("{}: \"{}\"", action.label(), compact_snippet(&text, 120));
        let prompt = action.build_prompt(&text);
        self.dispatch_llm_prompt(display_user_msg, prompt, Some(action.label()));
    }

    fn submit_entry(&self) {
        let prompt = self.entry.text().trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.entry.set_text("");

        // 1. Gulf OS Doctor self-diagnostics before calling LLM
        if doctor::is_doctor_query(&prompt) {
            self.append_user_message(&prompt);
            self.trigger_doctor_diagnostics();
            return;
        }

        // 2. Custom Entry Mode activation (modes.json) in English & Arabic before calling LLM
        let all_modes = modes::load_or_seed_modes();
        if let Some(matched_mode) = modes::match_mode_command(&prompt, &all_modes) {
            self.append_user_message(&prompt);
            self.companion.award_xp(5);
            let summary = modes::apply_entry_mode(&matched_mode, &self.companion, self);
            self.append_system_message(&summary);
            return;
        }

        // 3. Instant local desktop & Tasks widget commands before calling LLM
        if let Some(cmd) = ai_engine::parse_desktop_command(&prompt) {
            self.append_user_message(&prompt);
            self.execute_desktop_command(cmd);
            return;
        }

        // If FollowAlong text is attached and the user typed an instruction, include it
        let combined = if let Some(selected) = self.grabbed_text.borrow().clone() {
            format!("{}\n\nReference text:\n{}", prompt, selected)
        } else {
            prompt.clone()
        };

        self.dispatch_llm_prompt(prompt, combined, None);
    }

    fn trigger_doctor_diagnostics(&self) {
        let next_req = self.request_gen.get().wrapping_add(1);
        self.request_gen.set(next_req);

        self.companion.set_mood(CompanionMood::Thinking);
        self.send_btn.set_sensitive(false);
        *self.thinking_text.borrow_mut() =
            Some("🩺 Gulf OS Doctor is inspecting RAM, Audio & Network…".to_string());
        self.render_chat_feed();

        thread::spawn(move || {
            let report = doctor::run_diagnostics();
            glib::MainContext::default().invoke(move || {
                DOCTOR_REPORT_DISPATCHER.with(|slot| {
                    if let Some(cb) = slot.borrow().as_ref() {
                        cb(next_req, report);
                    }
                });
            });
        });
    }

    fn handle_doctor_report(&self, req_id: u64, report: DoctorReport) {
        if req_id != self.request_gen.get() {
            return;
        }
        self.send_btn.set_sensitive(true);
        *self.thinking_text.borrow_mut() = None;

        let overall = report.overall_level();
        let summary_text = report.summary_text();

        self.append_message(ChatMessage {
            role: "doctor".to_string(),
            text: summary_text,
            provider: "Gulf OS Doctor".to_string(),
            is_error: false,
            timestamp: chat_history::now_unix_secs(),
            diagnostic: Some(report),
        });

        let leveled = self.companion.award_xp(5).is_some();
        if !leveled {
            match overall {
                HealthLevel::Ok => self
                    .companion
                    .say_with_mood("🩺 System looks healthy!", CompanionMood::Happy),
                HealthLevel::Warn => self
                    .companion
                    .say_with_mood("🩺 Minor warning detected", CompanionMood::Worried),
                HealthLevel::Alert => self
                    .companion
                    .say_with_mood("🩺 Found an issue — fixes ready", CompanionMood::Worried),
            }
        }
    }

    fn execute_desktop_command(&self, cmd: DesktopCommand) {
        let leveled = if matches!(
            cmd,
            DesktopCommand::TaskAdd(_)
                | DesktopCommand::TaskComplete(_)
                | DesktopCommand::TaskRemove(_)
        ) {
            false
        } else {
            self.companion.award_xp(5).is_some()
        };

        match cmd {
            DesktopCommand::SetVolume(pct) => {
                sysinfo::set_volume_sync(pct as f64);
                (self.on_osd)(OsdKind::Volume);
                self.companion.set_mood(CompanionMood::Happy);
                self.append_system_message(&format!("✓ Volume set to {}%", pct));
            }
            DesktopCommand::AdjustVolume(delta) => {
                let (cur, _) = sysinfo::get_volume();
                let next = (cur + delta as f64).clamp(0.0, 100.0).round() as u32;
                sysinfo::set_volume_sync(next as f64);
                (self.on_osd)(OsdKind::Volume);
                self.companion.set_mood(CompanionMood::Happy);
                self.append_system_message(&format!("✓ Volume set to {}%", next));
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
                self.append_system_message(msg);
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
                self.append_system_message(&msg);
            }
            DesktopCommand::Screenshot => {
                let comp_c = self.companion.clone();
                self.host.close();
                glib::timeout_add_local_once(Duration::from_millis(220), move || {
                    niri::run_action(&["screenshot"]);
                    if !leveled {
                        comp_c.say_with_mood("Screenshot saved!", CompanionMood::Happy);
                    }
                });
            }
            DesktopCommand::SwitchLanguage => {
                niri::switch_layout_next();
                (self.on_language_switched)();
                let (short, full) = niri::query_keyboard_layouts()
                    .map(|l| {
                        let (c, f) = niri::short_layout_code(&l);
                        (c.to_string(), f)
                    })
                    .unwrap_or_else(|| ("next".to_string(), "next layout".to_string()));
                if !leveled {
                    self.companion
                        .say_with_mood(&format!("Switched to {}", short), CompanionMood::Happy);
                }
                self.append_system_message(&format!("✓ Switched keyboard language to {}", full));
            }
            DesktopCommand::Lock => {
                self.host.close();
                glib::timeout_add_local_once(Duration::from_millis(120), || {
                    sysinfo::lock_session();
                });
            }
            DesktopCommand::Timer { minutes, label } => {
                self.start_quick_timer(minutes, label, false);
            }
            DesktopCommand::TaskAdd(text) => {
                if let Some((title, pending)) = widgets::add_task(&text) {
                    self.tasks_widget.reload();
                    let task_leveled = self.companion.award_xp(5).is_some();
                    if !task_leveled {
                        self.companion.say_with_mood(
                            &format!("✓ Added task: {}", compact_snippet(&title, 28)),
                            CompanionMood::Happy,
                        );
                    }
                    self.append_system_message(&format!(
                        "✓ Added task \"{}\" ({} pending • +5 XP)",
                        title, pending
                    ));
                } else {
                    self.append_system_message("Please provide a task title to add.");
                }
            }
            DesktopCommand::TaskComplete(keyword) => {
                match widgets::complete_task_by_keyword(&keyword) {
                    CompleteTaskResult::Completed { title, remaining } => {
                        self.tasks_widget.reload();
                        let task_leveled = self.companion.award_xp(10).is_some();
                        if !task_leveled {
                            let bubble_msg = if remaining == 0 {
                                "All tasks done! 🎉".to_string()
                            } else {
                                format!(
                                    "✓ Done: {} ({} left)",
                                    compact_snippet(&title, 22),
                                    remaining
                                )
                            };
                            self.companion
                                .say_with_mood(&bubble_msg, CompanionMood::Happy);
                        }
                        self.append_system_message(&format!(
                            "✓ Completed \"{}\" ({} remaining • +10 XP)",
                            title, remaining
                        ));
                    }
                    CompleteTaskResult::AlreadyDone { title } => {
                        self.append_system_message(&format!(
                            "✓ \"{}\" is already marked done.",
                            title
                        ));
                    }
                    CompleteTaskResult::NotFound => {
                        self.append_system_message(&format!(
                            "No task matching \"{}\" found in Tasks.",
                            keyword
                        ));
                    }
                }
            }
            DesktopCommand::TaskRemove(keyword) => {
                if let Some((title, pending)) = widgets::remove_task_by_keyword(&keyword) {
                    self.tasks_widget.reload();
                    self.companion.say_with_mood(
                        &format!("🗑 Removed: {}", compact_snippet(&title, 26)),
                        CompanionMood::Happy,
                    );
                    self.append_system_message(&format!(
                        "✓ Removed task \"{}\" ({} pending)",
                        title, pending
                    ));
                } else {
                    self.append_system_message(&format!(
                        "No task matching \"{}\" found in Tasks.",
                        keyword
                    ));
                }
            }
        }
    }

    fn dispatch_llm_prompt(
        &self,
        display_user_text: String,
        llm_prompt: String,
        action_tag: Option<&str>,
    ) {
        // Reload both JSON configs fresh so manual API key edits apply immediately
        let mut cfg = config::load_ai_config();
        if cfg.active_provider() == AiProvider::Ollama && !self.can_run_offline {
            let fallback = cfg.preferred_cloud_provider();
            cfg.set_provider(fallback);
            config::save_ai_config(&cfg);
        }
        *self.ai_config.borrow_mut() = cfg.clone();
        self.refresh_provider_ui();

        self.companion.reload_force();
        let comp_cfg = self.companion.config();

        // Collect last 10 valid conversation turns BEFORE pushing the new prompt
        let history: Vec<ChatTurn> = {
            let thread = self.current_thread.borrow();
            let valid: Vec<ChatTurn> = thread
                .messages
                .iter()
                .filter(|m| !m.is_error && (m.role == "user" || m.role == "assistant"))
                .map(|m| ChatTurn {
                    role: m.role.clone(),
                    text: m.text.clone(),
                })
                .collect();
            let start = valid.len().saturating_sub(MAX_HISTORY_TURNS);
            valid[start..].to_vec()
        };

        self.append_user_message(&display_user_text);

        let next_req = self.request_gen.get().wrapping_add(1);
        self.request_gen.set(next_req);

        let provider_label = cfg.active_provider().display_name();
        let status_line = match action_tag {
            Some(tag) => format!(
                "{} is working on {} via {}…",
                comp_cfg.display_name(),
                tag,
                provider_label
            ),
            None => format!(
                "{} is thinking via {}…",
                comp_cfg.display_name(),
                provider_label
            ),
        };

        self.companion.set_mood(CompanionMood::Thinking);
        self.send_btn.set_sensitive(false);
        *self.thinking_text.borrow_mut() = Some(status_line);
        self.render_chat_feed();

        // Run curl HTTP call on lightweight std::thread (NO tokio runtime)
        thread::spawn(move || {
            let reply = ai_engine::execute_query(cfg, &comp_cfg, &history, &llm_prompt);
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
        *self.thinking_text.borrow_mut() = None;

        self.append_message(ChatMessage {
            role: "assistant".to_string(),
            text: reply.text,
            provider: reply.provider_name,
            is_error: reply.is_error,
            timestamp: chat_history::now_unix_secs(),
            diagnostic: None,
        });

        if reply.is_error {
            self.companion.set_mood(CompanionMood::Idle);
        } else {
            self.companion.set_mood(CompanionMood::Happy);
            self.companion.award_xp(5);
        }
    }

    fn append_user_message(&self, text: &str) {
        self.append_message(ChatMessage {
            role: "user".to_string(),
            text: text.to_string(),
            provider: String::new(),
            is_error: false,
            timestamp: chat_history::now_unix_secs(),
            diagnostic: None,
        });
    }

    fn append_system_message(&self, text: &str) {
        self.append_message(ChatMessage {
            role: "system".to_string(),
            text: text.to_string(),
            provider: "System".to_string(),
            is_error: false,
            timestamp: chat_history::now_unix_secs(),
            diagnostic: None,
        });
    }

    fn append_message(&self, msg: ChatMessage) {
        {
            let mut thread = self.current_thread.borrow_mut();
            if thread.title.is_empty() && msg.role == "user" {
                thread.title = chat_history::title_from_prompt(&msg.text);
            }
            thread.updated_at = chat_history::now_unix_secs();
            thread.messages.push(msg);
        }
        self.persist_current_thread();
        self.render_chat_feed();
    }

    fn persist_current_thread(&self) {
        let thread = self.current_thread.borrow().clone();
        if thread.messages.is_empty() {
            return;
        }
        let mut store = self.chat_store.borrow_mut();
        store.upsert_thread(thread);
        chat_history::save_chats(&store);
    }

    fn render_chat_feed(&self) {
        while let Some(child) = self.messages_box.first_child() {
            self.messages_box.remove(&child);
        }

        let thread = self.current_thread.borrow().clone();
        let comp_name = self.companion.config().display_name().to_string();
        let thinking = self.thinking_text.borrow().clone();

        if thread.messages.is_empty() && thinking.is_none() {
            let empty_box = GtkBox::new(Orientation::Vertical, 4);
            empty_box.add_css_class("ai-empty-state");
            empty_box.set_halign(Align::Center);
            empty_box.set_valign(Align::Center);
            empty_box.set_vexpand(true);

            let title = Label::new(Some(&format!("✦ Hi, I'm {}", comp_name)));
            title.add_css_class("ai-empty-title");

            let sub = Label::new(Some(
                "Try: work mode • add task review PR • doctor • timer 5m coffee • select text for FollowAlong",
            ));
            sub.add_css_class("ai-empty-sub");
            sub.set_wrap(true);
            sub.set_justify(gtk::Justification::Center);
            sub.set_max_width_chars(56);

            empty_box.append(&title);
            empty_box.append(&sub);
            self.messages_box.append(&empty_box);
            return;
        }

        for msg in &thread.messages {
            if let Some(report) = &msg.diagnostic {
                let doc_card = self.build_doctor_card(report);
                self.messages_box.append(&doc_card);
                continue;
            }
            if msg.role == "user" {
                let bubble = GtkBox::new(Orientation::Vertical, 2);
                bubble.add_css_class("ai-msg-bubble");
                bubble.add_css_class("ai-msg-user");
                bubble.set_halign(Align::End);

                let lbl = Label::new(Some(&msg.text));
                lbl.add_css_class("ai-msg-text");
                lbl.set_selectable(true);
                lbl.set_wrap(true);
                lbl.set_wrap_mode(pango::WrapMode::WordChar);
                lbl.set_xalign(0.0);
                lbl.set_max_width_chars(46);

                bubble.append(&lbl);
                self.messages_box.append(&bubble);
            } else {
                let bubble = GtkBox::new(Orientation::Vertical, 4);
                bubble.add_css_class("ai-msg-bubble");
                bubble.add_css_class("ai-msg-assistant");
                if msg.is_error {
                    bubble.add_css_class("ai-msg-error");
                }
                bubble.set_halign(Align::Start);

                let top = GtkBox::new(Orientation::Horizontal, 8);
                top.set_valign(Align::Center);

                let prov = if msg.provider.is_empty() {
                    "Gulf AI Online".to_string()
                } else {
                    msg.provider.clone()
                };
                let meta = Label::new(Some(&format!("✦ {} • {}", comp_name, prov)));
                meta.add_css_class("ai-msg-meta");
                meta.set_halign(Align::Start);
                meta.set_hexpand(true);

                let copy_btn = Button::with_label("Copy");
                copy_btn.add_css_class("ai-mini-btn");
                copy_btn.set_tooltip_text(Some("Copy reply"));
                let text_to_copy = msg.text.clone();
                copy_btn.connect_clicked(move |btn| {
                    sysinfo::copy_to_clipboard(&text_to_copy);
                    btn.set_label("Copied ✓");
                    let btn_c = btn.clone();
                    glib::timeout_add_local_once(Duration::from_millis(1400), move || {
                        btn_c.set_label("Copy");
                    });
                });

                top.append(&meta);
                top.append(&copy_btn);

                let lbl = Label::new(Some(&msg.text));
                lbl.add_css_class("ai-msg-text");
                if msg.is_error {
                    lbl.add_css_class("ai-response-error");
                }
                lbl.set_selectable(true);
                lbl.set_wrap(true);
                lbl.set_wrap_mode(pango::WrapMode::WordChar);
                lbl.set_xalign(0.0);
                lbl.set_max_width_chars(56);

                bubble.append(&top);
                bubble.append(&lbl);
                self.messages_box.append(&bubble);
            }
        }

        if let Some(status) = thinking {
            let bubble = GtkBox::new(Orientation::Horizontal, 6);
            bubble.add_css_class("ai-msg-bubble");
            bubble.add_css_class("ai-msg-thinking");
            bubble.set_halign(Align::Start);

            let lbl = Label::new(Some(&status));
            lbl.add_css_class("ai-msg-meta");
            bubble.append(&lbl);
            self.messages_box.append(&bubble);
        }

        self.scroll_chat_to_bottom();
    }

    fn build_doctor_card(&self, report: &DoctorReport) -> GtkBox {
        let card = GtkBox::new(Orientation::Vertical, 8);
        card.add_css_class("doctor-card");
        card.set_halign(Align::Fill);
        card.set_hexpand(true);

        // Header: Title + Status Pill + Re-check button
        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.set_valign(Align::Center);

        let title = Label::new(Some("🩺 Gulf OS Doctor"));
        title.add_css_class("doctor-title");
        title.set_halign(Align::Start);

        let overall = report.overall_level();
        let status_pill = Label::new(Some(overall.label()));
        status_pill.add_css_class("doctor-status-pill");
        status_pill.add_css_class(overall.css_class());

        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let recheck_btn = Button::with_label("Re-check");
        recheck_btn.add_css_class("ai-mini-btn");
        recheck_btn.set_tooltip_text(Some("Run system diagnostics again"));
        {
            let ov = self.clone();
            recheck_btn.connect_clicked(move |_| ov.trigger_doctor_diagnostics());
        }

        header.append(&title);
        header.append(&status_pill);
        header.append(&spacer);
        header.append(&recheck_btn);
        card.append(&header);

        // Diagnostic rows (RAM & Top 3 Processes, Audio, Network)
        let metrics = GtkBox::new(Orientation::Vertical, 6);
        metrics.add_css_class("doctor-metrics-list");

        metrics.append(&make_doctor_row(
            report.ram_level,
            &format!(
                "RAM: {}% ({} / {} MB)",
                report.ram_percent, report.ram_used_mb, report.ram_total_mb
            ),
            &report.top_processes_line(),
        ));

        metrics.append(&make_doctor_row(
            report.audio_level,
            &format!(
                "Audio: PipeWire {} • WirePlumber {}",
                report.pipewire_state, report.wireplumber_state
            ),
            &format!("Sink: {}", report.audio_summary),
        ));

        metrics.append(&make_doctor_row(
            report.network_level,
            &format!("Network: {}", report.network_iface_summary),
            &format!("NetworkManager: {}", report.nmcli_state),
        ));

        card.append(&metrics);

        // Safe user-approved one-click fixes (executed ONLY when clicked)
        let actions = GtkBox::new(Orientation::Horizontal, 6);
        actions.add_css_class("doctor-actions-row");
        actions.set_halign(Align::Start);

        let restart_audio_btn = Button::with_label("Restart Audio");
        restart_audio_btn.add_css_class("doctor-action-btn");
        restart_audio_btn.set_tooltip_text(Some(
            "Run: systemctl --user restart pipewire pipewire-pulse wireplumber",
        ));
        {
            let comp = self.companion.clone();
            restart_audio_btn.connect_clicked(move |btn| {
                run_doctor_fix_async(
                    btn.clone(),
                    comp.clone(),
                    "Restart Audio",
                    "Restarting…",
                    doctor::restart_audio,
                );
            });
        }

        let refresh_net_btn = Button::with_label("Refresh Network");
        refresh_net_btn.add_css_class("doctor-action-btn");
        refresh_net_btn.set_tooltip_text(Some("Run: nmcli networking off && nmcli networking on"));
        {
            let comp = self.companion.clone();
            refresh_net_btn.connect_clicked(move |btn| {
                run_doctor_fix_async(
                    btn.clone(),
                    comp.clone(),
                    "Refresh Network",
                    "Refreshing…",
                    doctor::refresh_network,
                );
            });
        }

        let reload_shell_btn = Button::with_label("Reload Shell");
        reload_shell_btn.add_css_class("doctor-action-btn");
        reload_shell_btn.add_css_class("doctor-action-reload");
        reload_shell_btn.set_tooltip_text(Some("Cleanly restart gulf-shell (--replace)"));
        {
            let ov = self.clone();
            reload_shell_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Reloading…");
                if let Err(err) = doctor::reload_shell() {
                    btn.set_sensitive(true);
                    btn.set_label("Reload Shell");
                    ov.show_toast(&err, 3200);
                }
            });
        }

        actions.append(&restart_audio_btn);
        actions.append(&refresh_net_btn);
        actions.append(&reload_shell_btn);
        card.append(&actions);

        card
    }

    fn scroll_chat_to_bottom(&self) {
        let scroll = self.messages_scroll.clone();
        glib::idle_add_local_once(move || {
            let vadj = scroll.vadjustment();
            vadj.set_value(vadj.upper());
        });
    }

    fn render_chats_list(&self) {
        while let Some(child) = self.chats_list_box.first_child() {
            self.chats_list_box.remove(&child);
        }

        let threads = self.chat_store.borrow().threads.clone();
        let active_id = self.current_thread.borrow().id.clone();

        if threads.is_empty() {
            let empty = Label::new(Some("No saved chats yet. Start a conversation in Chat!"));
            empty.add_css_class("launcher-empty-label");
            empty.set_halign(Align::Center);
            self.chats_list_box.append(&empty);
            return;
        }

        for thread in threads {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("ai-history-row");
            if thread.id == active_id {
                row.add_css_class("active");
            }
            row.set_valign(Align::Center);

            let info_col = GtkBox::new(Orientation::Vertical, 2);
            info_col.set_hexpand(true);
            info_col.set_halign(Align::Fill);

            let title_lbl = Label::new(Some(&thread.title));
            title_lbl.add_css_class("ai-history-title");
            title_lbl.set_halign(Align::Start);
            title_lbl.set_xalign(0.0);
            title_lbl.set_ellipsize(pango::EllipsizeMode::End);
            title_lbl.set_max_width_chars(44);

            let count = thread.messages.len();
            let sub_lbl = Label::new(Some(&format!(
                "{} {} • {}",
                count,
                if count == 1 { "message" } else { "messages" },
                chat_history::format_relative_time(thread.updated_at)
            )));
            sub_lbl.add_css_class("ai-history-sub");
            sub_lbl.set_halign(Align::Start);
            sub_lbl.set_xalign(0.0);

            info_col.append(&title_lbl);
            info_col.append(&sub_lbl);

            let open_btn = Button::new();
            open_btn.add_css_class("ai-history-open-btn");
            open_btn.set_hexpand(true);
            open_btn.set_child(Some(&info_col));
            {
                let ov = self.clone();
                let id_c = thread.id.clone();
                open_btn.connect_clicked(move |_| ov.resume_thread(&id_c));
            }

            let del_btn = Button::with_label("×");
            del_btn.add_css_class("ai-history-delete-btn");
            del_btn.set_tooltip_text(Some("Delete conversation"));
            {
                let ov = self.clone();
                let id_c = thread.id.clone();
                del_btn.connect_clicked(move |_| ov.delete_thread(&id_c));
            }

            row.append(&open_btn);
            row.append(&del_btn);
            self.chats_list_box.append(&row);
        }
    }
}

fn make_doctor_row(level: HealthLevel, title_text: &str, subtitle_text: &str) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_valign(Align::Start);

    let dot = Label::new(Some("●"));
    dot.add_css_class("doctor-dot");
    dot.add_css_class(level.css_class());
    dot.set_valign(Align::Start);

    let col = GtkBox::new(Orientation::Vertical, 1);
    col.set_hexpand(true);

    let title = Label::new(Some(title_text));
    title.add_css_class("doctor-row-title");
    title.set_halign(Align::Start);
    title.set_xalign(0.0);
    title.set_wrap(true);
    title.set_wrap_mode(pango::WrapMode::WordChar);
    title.set_max_width_chars(52);

    let sub = Label::new(Some(subtitle_text));
    sub.add_css_class("doctor-row-sub");
    sub.set_halign(Align::Start);
    sub.set_xalign(0.0);
    sub.set_wrap(true);
    sub.set_wrap_mode(pango::WrapMode::WordChar);
    sub.set_max_width_chars(54);

    col.append(&title);
    col.append(&sub);
    row.append(&dot);
    row.append(&col);
    row
}

fn run_doctor_fix_async<F>(
    btn: Button,
    companion: CompanionState,
    default_label: &'static str,
    busy_label: &'static str,
    action: F,
) where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    btn.set_sensitive(false);
    btn.set_label(busy_label);

    let id = DOCTOR_FIX_SEQ.fetch_add(1, Ordering::Relaxed);
    DOCTOR_FIX_CALLBACKS.with(|slot| {
        slot.borrow_mut().push((
            id,
            Box::new(move |res: Result<String, String>| {
                match res {
                    Ok(msg) => {
                        btn.set_label("Done ✓");
                        companion.say_with_mood(&msg, CompanionMood::Happy);
                    }
                    Err(err) => {
                        btn.set_label("Failed");
                        companion.say_with_mood(&err, CompanionMood::Worried);
                    }
                }
                let btn_c = btn.clone();
                glib::timeout_add_local_once(Duration::from_millis(2200), move || {
                    btn_c.set_label(default_label);
                    btn_c.set_sensitive(true);
                });
            }),
        ));
    });

    thread::spawn(move || {
        let result = action();
        glib::MainContext::default().invoke(move || {
            let cb = DOCTOR_FIX_CALLBACKS.with(|slot| {
                let mut list = slot.borrow_mut();
                let pos = list.iter().position(|(entry_id, _)| *entry_id == id);
                pos.map(|idx| list.remove(idx).1)
            });
            if let Some(callback) = cb {
                callback(result);
            }
        });
    });
}

fn new_empty_thread() -> ChatThread {
    ChatThread {
        id: chat_history::new_thread_id(),
        title: String::new(),
        updated_at: chat_history::now_unix_secs(),
        messages: Vec::new(),
    }
}

fn compact_snippet(raw: &str, max_chars: usize) -> String {
    let compact: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() > max_chars {
        let short: String = compact.chars().take(max_chars).collect();
        format!("{}…", short.trim_end())
    } else {
        compact
    }
}

fn make_follow_btn(label: &str) -> Button {
    let btn = Button::with_label(label);
    btn.add_css_class("ai-follow-chip");
    btn
}

fn set_css_flag<W: IsA<gtk::Widget>>(widget: &W, class: &str, active: bool) {
    if active {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}
