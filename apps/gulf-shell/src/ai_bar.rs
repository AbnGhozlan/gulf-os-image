use crate::ai_engine::{self, AiResponse, ChatTurn, DesktopCommand, FollowAlongAction};
use crate::chat_history::{self, ChatMessage, ChatStore, ChatThread};
use crate::companion::{self, CompanionMood, CompanionState};
use crate::config::{self, AiConfig, AiProvider, CompanionConfig};
use crate::doctor::{self, DoctorReport, HealthLevel};
use crate::ipc::OsdKind;
use crate::modes::{self, EntryMode};
use crate::niri;
use crate::overlays::{CardAnchor, OverlayHost};
use crate::sysinfo;
use crate::widgets::{self, CompleteTaskResult, TasksWidgetHandle};
use gtk::prelude::*;
use gtk::{
    glib, pango, Align, Application, Box as GtkBox, Button, CheckButton, DrawingArea, Entry, Label,
    Orientation, PolicyType, Revealer, RevealerTransitionType, Scale, ScrolledWindow, SpinButton,
    Stack, StackTransitionType,
};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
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

const HAIR_COLOR_PRESETS: &[(&str, &str)] = &[
    ("Slate", "#22303c"),
    ("Jet", "#111827"),
    ("Chestnut", "#5c3a21"),
    ("Amber", "#a16207"),
    ("Emerald", "#0f766e"),
    ("Gold", "#d4af37"),
];

const MAX_HISTORY_TURNS: usize = 10;

#[derive(Clone)]
struct StudioControls {
    panel: GtkBox,
    preview_area: DrawingArea,
    preview_name: Label,
    level_badge: Label,
    xp_label: Label,
    name_entry: Entry,
    visible_check: CheckButton,
    syncing: Rc<Cell<bool>>,
    sync_buttons: Rc<dyn Fn(&CompanionConfig)>,
}

#[derive(Clone)]
pub struct AiBarOverlay {
    pub host: OverlayHost,
    stack: Stack,
    tab_chat_btn: Button,
    tab_chats_btn: Button,
    tab_modes_btn: Button,
    tab_studio_btn: Button,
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
    studio: StudioControls,
    modes_reload: Rc<dyn Fn()>,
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
        // Top Header: Segmented Tab Bar (Chat | Chats | Modes | Studio) + Badge + New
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

        let tab_modes_btn = Button::with_label("Modes");
        tab_modes_btn.add_css_class("ai-tab-btn");

        let tab_studio_btn = Button::with_label("Studio");
        tab_studio_btn.add_css_class("ai-tab-btn");

        tab_bar.append(&tab_chat_btn);
        tab_bar.append(&tab_chats_btn);
        tab_bar.append(&tab_modes_btn);
        tab_bar.append(&tab_studio_btn);

        let header_badge = Label::new(None);
        header_badge.add_css_class("ai-header-badge");
        header_badge.set_hexpand(true);
        header_badge.set_halign(Align::Center);
        header_badge.set_ellipsize(pango::EllipsizeMode::End);

        let new_chat_btn = Button::with_label("+ New");
        new_chat_btn.add_css_class("ai-new-chat-btn");
        new_chat_btn.set_tooltip_text(Some("Start a fresh conversation"));

        header_row.append(&tab_bar);
        header_row.append(&header_badge);
        header_row.append(&new_chat_btn);

        // ====================================================================
        // Stack: Page 1 (Chat), Page 2 (Chats), Page 3 (Studio)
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

        // --- Page 3: Customizable Entry Modes ---
        let (modes_panel, modes_reload) = build_modes_editor();

        // --- Page 4: Companion Studio ---
        let studio = build_companion_studio(companion.clone());

        stack.add_named(&chat_page, Some("chat"));
        stack.add_named(&chats_page, Some("chats"));
        stack.add_named(&modes_panel, Some("modes"));
        stack.add_named(&studio.panel, Some("studio"));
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
            tab_modes_btn: tab_modes_btn.clone(),
            tab_studio_btn: tab_studio_btn.clone(),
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
            studio: studio.clone(),
            modes_reload,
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

        // Keep Studio preview, badge, and placeholder synced when companion changes (including XP/Lv)
        {
            let ov = overlay.clone();
            companion.subscribe(move || {
                ov.refresh_placeholder();
                ov.refresh_header_badge();
                ov.sync_studio_from_config();
            });
        }

        // Animate Studio preview gently only while overlay is open on Studio tab
        {
            let ov = overlay.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || {
                if ov.host.is_open() && ov.stack.visible_child_name().as_deref() == Some("studio") {
                    ov.studio.preview_area.queue_draw();
                }
                glib::ControlFlow::Continue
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
        {
            let ov = overlay.clone();
            tab_modes_btn.connect_clicked(move |_| ov.switch_tab("modes"));
        }
        {
            let ov = overlay.clone();
            tab_studio_btn.connect_clicked(move |_| ov.switch_tab("studio"));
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

    pub fn open_studio(&self) {
        self.reload_configs_on_demand();
        self.switch_tab("studio");

        if !self.host.is_open() {
            self.host.open(|| {});
        }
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
        set_css_flag(&self.tab_modes_btn, "active", tab == "modes");
        set_css_flag(&self.tab_studio_btn, "active", tab == "studio");

        match tab {
            "chats" => {
                *self.chat_store.borrow_mut() = chat_history::load_chats();
                self.render_chats_list();
            }
            "modes" => {
                (self.modes_reload)();
            }
            "studio" => {
                self.companion.reload_force();
                self.sync_studio_from_config();
                self.studio.preview_area.queue_draw();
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
        self.sync_studio_from_config();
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
        let lvl = cfg.effective_level();
        self.studio.level_badge.set_text(&format!("Lv. {}", lvl));
        self.studio
            .xp_label
            .set_text(&format!("{}/50 XP", cfg.xp_in_current_level()));
        self.studio.visible_check.set_active(cfg.visible);
        (self.studio.sync_buttons)(&cfg);
        self.studio.syncing.set(false);
        self.studio.preview_area.queue_draw();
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
    let panel = GtkBox::new(Orientation::Horizontal, 14);
    panel.add_css_class("studio-card");

    let syncing = Rc::new(Cell::new(false));

    // Left Column: Live Avatar Preview + Lv. Badge + XP + Visibility toggle
    let left_col = GtkBox::new(Orientation::Vertical, 6);
    left_col.add_css_class("studio-preview-col");
    left_col.set_valign(Align::Center);
    left_col.set_halign(Align::Center);

    let init_cfg = companion.config();

    let level_badge = Label::new(Some(&format!("Lv. {}", init_cfg.effective_level())));
    level_badge.add_css_class("studio-level-badge");
    level_badge.set_halign(Align::Center);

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

    let preview_name = Label::new(Some(&format!(
        "{} • {}",
        init_cfg.display_name(),
        capitalize(&init_cfg.education)
    )));
    preview_name.add_css_class("studio-preview-name");
    preview_name.set_halign(Align::Center);

    let xp_label = Label::new(Some(&format!("{}/50 XP", init_cfg.xp_in_current_level())));
    xp_label.add_css_class("studio-xp-label");
    xp_label.set_halign(Align::Center);
    xp_label.set_tooltip_text(Some("Earn +10 XP completing Tasks and +5 XP using Gulf AI"));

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

    left_col.append(&level_badge);
    left_col.append(&preview_area);
    left_col.append(&preview_name);
    left_col.append(&xp_label);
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
                    set_css_flag(btn, "selected", h.eq_ignore_ascii_case(&hex_c));
                }
                comp_c.set_config(cfg, true);
            });
        }

        {
            let grp = grp_rc.clone();
            sync_closures.push(Box::new(move |cfg: &CompanionConfig| {
                for (h, btn) in grp.iter() {
                    set_css_flag(
                        btn,
                        "selected",
                        h.eq_ignore_ascii_case(cfg.hair_color.trim()),
                    );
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

    // Gear Row with RPG level-gated accessories (Coffee at Lv. 2, Crown at Lv. 3)
    {
        let gear_outer = GtkBox::new(Orientation::Horizontal, 4);
        gear_outer.set_valign(Align::Start);
        let gear_lbl = make_studio_label("Gear");
        gear_lbl.set_margin_top(4);
        gear_outer.append(&gear_lbl);

        let gear_rows = GtkBox::new(Orientation::Vertical, 4);
        gear_rows.set_hexpand(true);

        let row1 = GtkBox::new(Orientation::Horizontal, 4);
        let row2 = GtkBox::new(Orientation::Horizontal, 4);

        // (id, base_label, required_level)
        let gear_specs: &[(&str, &str, u32, bool)] = &[
            ("none", "None", 1, true),
            ("glasses", "Glasses", 1, true),
            ("headphones", "Audio", 1, true),
            ("visor", "Visor", 1, false),
            ("coffee", "Coffee", 2, false),
            ("crown", "Crown", 3, false),
        ];

        let mut gear_btns: Vec<(String, String, u32, Button)> = Vec::new();
        for &(val, disp, req_lvl, first_row) in gear_specs {
            let b = Button::with_label(disp);
            b.add_css_class("studio-opt-btn");
            if first_row {
                row1.append(&b);
            } else {
                row2.append(&b);
            }
            gear_btns.push((val.to_string(), disp.to_string(), req_lvl, b));
        }

        let grp_rc = Rc::new(gear_btns);
        for (val, _disp, req_lvl, b) in grp_rc.iter() {
            let val_c = val.clone();
            let req = *req_lvl;
            let comp_c = companion.clone();
            let grp = grp_rc.clone();
            b.connect_clicked(move |_| {
                let mut cfg = comp_c.config();
                if cfg.effective_level() < req {
                    comp_c.say(&format!("Unlocks at Lv. {}!", req));
                    return;
                }
                cfg.accessory = val_c.clone();
                for (v, _, _, btn) in grp.iter() {
                    set_css_flag(btn, "selected", v == &val_c);
                }
                comp_c.set_config(cfg, true);
            });
        }

        {
            let grp = grp_rc.clone();
            sync_closures.push(Box::new(move |cfg: &CompanionConfig| {
                let cur = cfg.accessory.trim().to_ascii_lowercase();
                let lvl = cfg.effective_level();
                for (v, disp, req, btn) in grp.iter() {
                    let unlocked = lvl >= *req;
                    if unlocked {
                        btn.set_label(disp);
                        btn.remove_css_class("studio-opt-locked");
                        btn.set_tooltip_text(None);
                    } else {
                        btn.set_label(&format!("{} 🔒", disp));
                        btn.add_css_class("studio-opt-locked");
                        btn.set_tooltip_text(Some(&format!(
                            "Unlocks at Lv. {} ({} XP)",
                            req,
                            (req - 1) * 50
                        )));
                    }
                    set_css_flag(btn, "selected", unlocked && v == &cur);
                }
            }));
        }

        gear_rows.append(&row1);
        gear_rows.append(&row2);
        gear_outer.append(&gear_rows);
        right_col.append(&gear_outer);
    }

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

    let sync_buttons: Rc<dyn Fn(&CompanionConfig)> = Rc::new(move |cfg: &CompanionConfig| {
        for f in &sync_closures {
            f(cfg);
        }
    });
    sync_buttons(&init_cfg);

    StudioControls {
        panel,
        preview_area,
        preview_name,
        level_badge,
        xp_label,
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
                set_css_flag(btn, "selected", v == &val_c);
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
            set_css_flag(btn, "selected", v == &cur);
        }
    }));

    row.append(&btn_box);
    container.append(&row);
}

const MODE_EMOJI_PRESETS: &[&str] = &["🌊", "💼", "🌙", "🎮", "📚", "🎨", "⚡", "✨"];

fn build_modes_editor() -> (GtkBox, Rc<dyn Fn()>) {
    let panel = GtkBox::new(Orientation::Horizontal, 12);
    panel.add_css_class("modes-card");

    let modes_data = Rc::new(RefCell::new(modes::load_or_seed_modes()));
    let selected_idx = Rc::new(Cell::new(0usize));
    let syncing = Rc::new(Cell::new(false));

    // Left column: Mode list + "+ New Mode" button
    let left_col = GtkBox::new(Orientation::Vertical, 6);
    left_col.add_css_class("modes-list-col");
    left_col.set_width_request(168);

    let list_header = GtkBox::new(Orientation::Horizontal, 6);
    list_header.set_valign(Align::Center);

    let list_title = Label::new(Some("Entry Modes"));
    list_title.add_css_class("studio-preview-name");
    list_title.set_halign(Align::Start);
    list_title.set_hexpand(true);

    let new_mode_btn = Button::with_label("+ New Mode");
    new_mode_btn.add_css_class("ai-new-chat-btn");
    new_mode_btn.set_tooltip_text(Some("Create a new pre-login Entry Mode"));

    list_header.append(&list_title);

    let list_box = GtkBox::new(Orientation::Vertical, 4);
    let list_scroll = ScrolledWindow::new();
    list_scroll.add_css_class("modes-list-scroll");
    list_scroll.set_hscrollbar_policy(PolicyType::Never);
    list_scroll.set_vscrollbar_policy(PolicyType::Automatic);
    list_scroll.set_min_content_height(215);
    list_scroll.set_max_content_height(250);
    list_scroll.set_vexpand(true);
    list_scroll.set_child(Some(&list_box));

    left_col.append(&list_header);
    left_col.append(&list_scroll);
    left_col.append(&new_mode_btn);

    // Right column: Mode Editor form
    let right_col = GtkBox::new(Orientation::Vertical, 8);
    right_col.add_css_class("modes-editor-col");
    right_col.set_hexpand(true);

    // Row 1: Icon + Name
    let id_row = GtkBox::new(Orientation::Horizontal, 6);
    id_row.set_valign(Align::Center);

    let icon_lbl = make_studio_label("Icon");
    let icon_entry = Entry::new();
    icon_entry.add_css_class("studio-name-entry");
    icon_entry.add_css_class("modes-icon-entry");
    icon_entry.set_width_chars(3);
    icon_entry.set_max_width_chars(4);
    gtk4::prelude::EntryExt::set_alignment(&icon_entry, 0.5);
    icon_entry.set_placeholder_text(Some("🌊"));

    let name_entry = Entry::new();
    name_entry.add_css_class("studio-name-entry");
    name_entry.set_hexpand(true);
    name_entry.set_placeholder_text(Some("Mode name (e.g. Work Mode)"));

    id_row.append(&icon_lbl);
    id_row.append(&icon_entry);
    id_row.append(&name_entry);

    // Quick emoji presets row
    let emoji_row = GtkBox::new(Orientation::Horizontal, 4);
    emoji_row.set_valign(Align::Center);
    let emoji_spacer = make_studio_label("");
    emoji_row.append(&emoji_spacer);
    for &emoji in MODE_EMOJI_PRESETS {
        let eb = Button::with_label(emoji);
        eb.add_css_class("modes-emoji-chip");
        let ie = icon_entry.clone();
        eb.connect_clicked(move |_| {
            ie.set_text(emoji);
        });
        emoji_row.append(&eb);
    }

    // Row 2: Startup Apps (comma-separated)
    let apps_row = GtkBox::new(Orientation::Horizontal, 6);
    apps_row.set_valign(Align::Center);
    let apps_lbl = make_studio_label("Apps");
    let apps_entry = Entry::new();
    apps_entry.add_css_class("studio-name-entry");
    apps_entry.set_hexpand(true);
    apps_entry.set_placeholder_text(Some("brave-browser, foot"));
    apps_entry.set_tooltip_text(Some("Comma-separated commands to launch on login"));
    apps_row.append(&apps_lbl);
    apps_row.append(&apps_entry);

    // Row 3: Do Not Disturb toggle
    let dnd_row = GtkBox::new(Orientation::Horizontal, 6);
    dnd_row.set_valign(Align::Center);
    let dnd_lbl = make_studio_label("DND");
    let dnd_check = CheckButton::with_label("Enable Do Not Disturb (mako)");
    dnd_check.add_css_class("studio-visible-check");
    dnd_row.append(&dnd_lbl);
    dnd_row.append(&dnd_check);

    // Row 4: Brightness slider (optional)
    let bright_row = GtkBox::new(Orientation::Horizontal, 6);
    bright_row.set_valign(Align::Center);
    let bright_check = CheckButton::with_label("Bright");
    bright_check.add_css_class("studio-visible-check");
    bright_check.set_tooltip_text(Some("Optional: set screen brightness on login"));

    let bright_scale = Scale::with_range(Orientation::Horizontal, 10.0, 100.0, 5.0);
    bright_scale.add_css_class("qs-scale");
    bright_scale.set_draw_value(false);
    bright_scale.set_hexpand(true);
    bright_scale.set_value(85.0);

    let bright_val_lbl = Label::new(Some("Off"));
    bright_val_lbl.add_css_class("qs-value-label");
    bright_val_lbl.set_width_chars(4);
    bright_val_lbl.set_xalign(1.0);

    bright_row.append(&bright_check);
    bright_row.append(&bright_scale);
    bright_row.append(&bright_val_lbl);

    // Row 5: Focus Timer minutes (0 = off)
    let timer_row = GtkBox::new(Orientation::Horizontal, 6);
    timer_row.set_valign(Align::Center);
    let timer_lbl = make_studio_label("Focus");
    let timer_spin = SpinButton::with_range(0.0, 180.0, 5.0);
    timer_spin.add_css_class("modes-spin");
    timer_spin.set_numeric(true);
    timer_spin.set_digits(0);
    let timer_hint = Label::new(Some("min (0 = off)"));
    timer_hint.add_css_class("ai-history-sub");
    timer_row.append(&timer_lbl);
    timer_row.append(&timer_spin);
    timer_row.append(&timer_hint);

    // Row 6: Delete + Save Mode buttons
    let action_row = GtkBox::new(Orientation::Horizontal, 8);
    action_row.set_halign(Align::End);
    action_row.set_valign(Align::End);
    action_row.set_vexpand(true);

    let delete_btn = Button::with_label("Delete");
    delete_btn.add_css_class("modes-delete-btn");
    delete_btn.set_tooltip_text(Some("Delete selected mode"));

    let save_btn = Button::with_label("Save Mode");
    save_btn.add_css_class("modes-save-btn");
    save_btn.set_tooltip_text(Some("Save to modes.json and sync to login screen"));

    action_row.append(&delete_btn);
    action_row.append(&save_btn);

    right_col.append(&id_row);
    right_col.append(&emoji_row);
    right_col.append(&apps_row);
    right_col.append(&dnd_row);
    right_col.append(&bright_row);
    right_col.append(&timer_row);
    right_col.append(&action_row);

    panel.append(&left_col);
    panel.append(&right_col);

    // Populate editor fields from currently selected mode
    let populate_editor: Rc<dyn Fn()> = {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let sync_c = syncing.clone();
        let icon_e = icon_entry.clone();
        let name_e = name_entry.clone();
        let apps_e = apps_entry.clone();
        let dnd_chk = dnd_check.clone();
        let br_chk = bright_check.clone();
        let br_scale = bright_scale.clone();
        let br_lbl = bright_val_lbl.clone();
        let tm_spin = timer_spin.clone();
        let del_btn = delete_btn.clone();

        Rc::new(move || {
            let (mode_opt, total) = {
                let list = modes_c.borrow();
                let len = list.len();
                let idx = idx_c.get().min(len.saturating_sub(1));
                idx_c.set(idx);
                (list.get(idx).cloned(), len)
            };

            let Some(mode) = mode_opt else {
                return;
            };

            sync_c.set(true);
            icon_e.set_text(&mode.icon);
            name_e.set_text(&mode.name);
            apps_e.set_text(&mode.apps.join(", "));
            dnd_chk.set_active(mode.dnd);

            if let Some(b) = mode.brightness {
                br_chk.set_active(true);
                br_scale.set_sensitive(true);
                br_scale.set_value(b.clamp(10, 100) as f64);
                br_lbl.set_text(&format!("{}%", b.clamp(10, 100)));
            } else {
                br_chk.set_active(false);
                br_scale.set_sensitive(false);
                br_lbl.set_text("Off");
            }

            tm_spin.set_value(mode.focus_timer_mins as f64);
            del_btn.set_sensitive(total > 1);
            sync_c.set(false);
        })
    };

    // Brightness toggle + slider live label updates
    {
        let sync_c = syncing.clone();
        let br_scale = bright_scale.clone();
        let br_lbl = bright_val_lbl.clone();
        bright_check.connect_toggled(move |chk| {
            if sync_c.get() {
                return;
            }
            let enabled = chk.is_active();
            br_scale.set_sensitive(enabled);
            if enabled {
                let val = br_scale.value().round().clamp(10.0, 100.0) as u32;
                br_lbl.set_text(&format!("{}%", val));
            } else {
                br_lbl.set_text("Off");
            }
        });
    }
    {
        let sync_c = syncing.clone();
        let br_chk = bright_check.clone();
        let br_lbl = bright_val_lbl.clone();
        bright_scale.connect_value_changed(move |scale| {
            if sync_c.get() || !br_chk.is_active() {
                return;
            }
            let val = scale.value().round().clamp(10.0, 100.0) as u32;
            br_lbl.set_text(&format!("{}%", val));
        });
    }

    // Render left-hand modes list (using a Rc<RefCell<Option<Rc<dyn Fn()>>>> to allow self-refresh)
    let render_list_slot: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let render_list: Rc<dyn Fn()> = {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let lb = list_box.clone();
        let pop = populate_editor.clone();
        let slot_c = render_list_slot.clone();

        Rc::new(move || {
            while let Some(child) = lb.first_child() {
                lb.remove(&child);
            }

            let items: Vec<(usize, String, String)> = {
                let list = modes_c.borrow();
                list.iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.icon.clone(), m.name.clone()))
                    .collect()
            };
            let active_idx = idx_c.get().min(items.len().saturating_sub(1));

            for (i, icon, name) in items {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.set_valign(Align::Center);

                let ic_lbl = Label::new(Some(if icon.trim().is_empty() {
                    "🌊"
                } else {
                    icon.trim()
                }));
                let nm_lbl = Label::new(Some(&name));
                nm_lbl.set_halign(Align::Start);
                nm_lbl.set_xalign(0.0);
                nm_lbl.set_hexpand(true);
                nm_lbl.set_ellipsize(pango::EllipsizeMode::End);

                row.append(&ic_lbl);
                row.append(&nm_lbl);

                let btn = Button::new();
                btn.add_css_class("mode-list-btn");
                if i == active_idx {
                    btn.add_css_class("active");
                }
                btn.set_child(Some(&row));

                let idx_inner = idx_c.clone();
                let pop_inner = pop.clone();
                let slot_inner = slot_c.clone();
                btn.connect_clicked(move |_| {
                    idx_inner.set(i);
                    pop_inner();
                    if let Some(ref refresh) = *slot_inner.borrow() {
                        refresh();
                    }
                });

                lb.append(&btn);
            }
        })
    };
    *render_list_slot.borrow_mut() = Some(render_list.clone());

    // "+ New Mode" button
    {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let render_c = render_list.clone();
        let pop_c = populate_editor.clone();
        let name_e = name_entry.clone();
        new_mode_btn.connect_clicked(move |_| {
            let snapshot = {
                let mut list = modes_c.borrow_mut();
                let id = modes::slugify_mode_id("Custom Mode", &list, None);
                list.push(EntryMode {
                    id,
                    name: "Custom Mode".to_string(),
                    icon: "✨".to_string(),
                    apps: Vec::new(),
                    dnd: false,
                    brightness: None,
                    focus_timer_mins: 0,
                });
                idx_c.set(list.len() - 1);
                list.clone()
            };
            modes::save_modes(&snapshot);
            render_c();
            pop_c();
            name_e.grab_focus();
            name_e.select_region(0, -1);
        });
    }

    // "Save Mode" button
    {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let icon_e = icon_entry.clone();
        let name_e = name_entry.clone();
        let apps_e = apps_entry.clone();
        let dnd_chk = dnd_check.clone();
        let br_chk = bright_check.clone();
        let br_scale = bright_scale.clone();
        let tm_spin = timer_spin.clone();
        let render_c = render_list.clone();
        let pop_c = populate_editor.clone();
        save_btn.connect_clicked(move |btn| {
            let raw_name = name_e.text().trim().to_string();
            let name = if raw_name.is_empty() {
                "Unnamed Mode".to_string()
            } else {
                raw_name
            };
            let raw_icon = icon_e.text().trim().to_string();
            let icon = if raw_icon.is_empty() {
                "🌊".to_string()
            } else {
                raw_icon
            };
            let apps: Vec<String> = apps_e
                .text()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            let dnd = dnd_chk.is_active();
            let brightness = if br_chk.is_active() {
                Some(br_scale.value().round().clamp(10.0, 100.0) as u8)
            } else {
                None
            };
            let focus_timer_mins = tm_spin.value().round().clamp(0.0, 180.0) as u32;

            let snapshot = {
                let mut list = modes_c.borrow_mut();
                let idx = idx_c.get();
                if idx < list.len() {
                    let cur_id = list[idx].id.clone();
                    let next_id = if cur_id.is_empty() || cur_id.starts_with("custom-mode") {
                        modes::slugify_mode_id(&name, &list, Some(idx))
                    } else {
                        cur_id
                    };
                    list[idx] = EntryMode {
                        id: next_id,
                        name,
                        icon,
                        apps,
                        dnd,
                        brightness,
                        focus_timer_mins,
                    };
                }
                list.clone()
            };

            modes::save_modes(&snapshot);
            render_c();
            pop_c();

            btn.set_label("Saved ✓");
            let btn_c = btn.clone();
            glib::timeout_add_local_once(Duration::from_millis(1400), move || {
                btn_c.set_label("Save Mode");
            });
        });
    }

    // "Delete" button
    {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let render_c = render_list.clone();
        let pop_c = populate_editor.clone();
        delete_btn.connect_clicked(move |_| {
            let snapshot = {
                let mut list = modes_c.borrow_mut();
                if list.len() <= 1 {
                    return;
                }
                let idx = idx_c.get().min(list.len() - 1);
                list.remove(idx);
                if idx >= list.len() {
                    idx_c.set(list.len().saturating_sub(1));
                }
                list.clone()
            };
            modes::save_modes(&snapshot);
            render_c();
            pop_c();
        });
    }

    render_list();
    populate_editor();

    let reload_fn: Rc<dyn Fn()> = {
        let modes_c = modes_data.clone();
        let idx_c = selected_idx.clone();
        let render_c = render_list.clone();
        let pop_c = populate_editor.clone();
        Rc::new(move || {
            let fresh = modes::load_or_seed_modes();
            let clamped = idx_c.get().min(fresh.len().saturating_sub(1));
            idx_c.set(clamped);
            *modes_c.borrow_mut() = fresh;
            render_c();
            pop_c();
        })
    };

    (panel, reload_fn)
}
