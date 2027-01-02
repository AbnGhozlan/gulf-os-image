use crate::state::{self, AiConfig};
use crate::widgets::{
    make_divider, make_page_header, make_section_card, set_css_flag, show_confirm_dialog,
    show_toast, HelpActionButton, QuickGuide, SettingRow, StatusBadge,
};
use gtk4 as gtk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Entry, Label, Orientation, PolicyType,
    ScrolledWindow, Switch,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn make_secret_row(
    entry: &Entry,
    guide: &QuickGuide,
    title: &str,
    placeholder: &str,
) -> GtkBox {
    let wrap = GtkBox::new(Orientation::Horizontal, 6);
    wrap.set_hexpand(true);
    wrap.set_halign(Align::End);

    entry.set_visibility(false);
    entry.set_invisible_char(Some('•'));
    entry.set_placeholder_text(Some(placeholder));
    entry.set_width_chars(24);
    entry.add_css_class("field-entry");

    let eye_btn = Button::with_label("👁");
    eye_btn.add_css_class("eye-btn");
    guide.attach_hover(
        &eye_btn,
        &format!("Reveal {}", title),
        "Temporarily shows or hides the typed API key so you can verify it safely.\nNothing is changed on disk.",
        Some(StatusBadge::Safe),
    );

    let entry_c = entry.clone();
    let eye_c = eye_btn.clone();
    let revealed = Rc::new(Cell::new(false));
    eye_btn.connect_clicked(move |_| {
        let now_visible = !revealed.get();
        revealed.set(now_visible);
        entry_c.set_visibility(now_visible);
        eye_c.set_label(if now_visible { "🙈" } else { "👁" });
    });

    wrap.append(entry);
    wrap.append(&eye_btn);
    wrap
}

pub fn build_page(parent: &ApplicationWindow, guide: &QuickGuide) -> ScrolledWindow {
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);

    body.append(&make_page_header(
        "AI & Providers",
        "Choose how Gulf AI answers, configure API keys, and control privacy features.",
    ));

    let toast = Label::new(None);
    toast.add_css_class("toast-bar");
    toast.set_halign(Align::Start);
    toast.set_visible(false);
    body.append(&toast);

    let initial = state::load_ai_config();
    let ram_gb = state::total_ram_gb();
    let offline_allowed = state::can_use_offline_ai();

    let active_mode = if initial.provider.eq_ignore_ascii_case("ollama") && offline_allowed {
        "ollama"
    } else if initial.provider.eq_ignore_ascii_case("groq") {
        "groq"
    } else {
        "gemini"
    };
    let selected_provider = Rc::new(RefCell::new(active_mode.to_string()));

    // ── Provider Selection Card ──────────────────────────────────────────────
    let prov_card = make_section_card(
        "Gulf AI Engine",
        Some("Switch between fast cloud responses and private on-device inference."),
    );

    let prov_row = GtkBox::new(Orientation::Horizontal, 10);
    prov_row.set_homogeneous(true);

    // Online card button
    let online_btn = Button::new();
    online_btn.add_css_class("provider-card");
    let online_inner = GtkBox::new(Orientation::Vertical, 3);
    let online_title = Label::new(Some("✦  Gulf AI Online"));
    online_title.add_css_class("setting-title");
    online_title.set_halign(Align::Start);
    let online_sub = Label::new(Some("Powered by Gemini (or optional Groq)"));
    online_sub.add_css_class("setting-subtitle");
    online_sub.set_halign(Align::Start);
    online_sub.set_wrap(true);
    online_inner.append(&online_title);
    online_inner.append(&online_sub);
    online_btn.set_child(Some(&online_inner));
    guide.attach_hover(
        &online_btn,
        "Gulf AI Online",
        "Uses cloud models for fast, accurate answers with zero local RAM overhead.\nApplies right after saving.",
        Some(StatusBadge::Live),
    );

    // Offline card button
    let offline_btn = Button::new();
    offline_btn.add_css_class("provider-card");
    let offline_inner = GtkBox::new(Orientation::Vertical, 3);
    let offline_top = GtkBox::new(Orientation::Horizontal, 6);
    let offline_title = Label::new(Some("🏠  Gulf AI Offline"));
    offline_title.add_css_class("setting-title");
    offline_title.set_halign(Align::Start);
    offline_top.append(&offline_title);

    if !offline_allowed {
        let lock_lbl = Label::new(Some("Requires ≥8 GB RAM"));
        lock_lbl.add_css_class("ram-lock-badge");
        offline_top.append(&lock_lbl);
    }

    let offline_sub_text = if offline_allowed {
        format!("Local Ollama server ({:.1} GB RAM detected)", ram_gb)
    } else {
        format!("Locked — {:.1} GB RAM detected", ram_gb)
    };
    let offline_sub = Label::new(Some(&offline_sub_text));
    offline_sub.add_css_class("setting-subtitle");
    offline_sub.set_halign(Align::Start);
    offline_sub.set_wrap(true);
    offline_inner.append(&offline_top);
    offline_inner.append(&offline_sub);
    offline_btn.set_child(Some(&offline_inner));

    if offline_allowed {
        guide.attach_hover(
            &offline_btn,
            "Gulf AI Offline",
            "Runs models locally through Ollama so prompts never leave your computer.\nSpawns on demand and applies after saving.",
            Some(StatusBadge::Live),
        );
    } else {
        offline_btn.set_sensitive(false);
        guide.attach_hover(
            &offline_btn,
            "Gulf AI Offline (Locked)",
            "Requires ≥8 GB RAM to keep the desktop smooth and responsive.\nUse Gulf AI Online on this system.",
            Some(StatusBadge::Safe),
        );
        // Ensure GTK tooltip directly shows the exact requested lock message.
        offline_btn.set_tooltip_text(Some("Requires ≥8 GB RAM"));
    }

    let is_offline_init = selected_provider.borrow().as_str() == "ollama";
    set_css_flag(&online_btn, "selected", !is_offline_init);
    set_css_flag(&offline_btn, "selected", is_offline_init);

    prov_row.append(&online_btn);
    prov_row.append(&offline_btn);
    prov_card.append(&prov_row);

    // Prefer Groq toggle inside Gulf AI Online
    let prefer_groq_switch = Switch::new();
    prefer_groq_switch.set_active(active_mode == "groq");
    let prefer_groq_row = SettingRow::new(
        guide,
        "Prefer Groq for Gulf AI Online",
        "Route online chats to Groq instead of Gemini when both keys are set.",
        "Uses your optional Groq API key for ultra-fast responses while staying in Gulf AI Online.\nApplies immediately after saving.",
        Some(StatusBadge::Live),
        &prefer_groq_switch,
    );
    prov_card.append(&make_divider());
    prov_card.append(prefer_groq_row.widget());

    body.append(&prov_card);

    // ── Cloud API Keys Card ──────────────────────────────────────────────────
    let keys_card = make_section_card(
        "Online Provider Keys",
        Some("Keys are stored locally in ~/.config/gulf-os/ai.json and never synced to the greeter."),
    );

    let gemini_key_entry = Entry::new();
    gemini_key_entry.set_text(&initial.gemini_api_key);
    let gemini_key_ctrl = make_secret_row(&gemini_key_entry, guide, "Gemini Key", "AIza...");
    let gemini_key_row = SettingRow::new(
        guide,
        "Gemini API Key",
        "Primary key for Gulf AI Online (Google AI Studio).",
        "Stored only in your user folder with no background daemon.\nChanges take effect on your next Gulf AI message after saving.",
        Some(StatusBadge::Safe),
        &gemini_key_ctrl,
    );

    let gemini_model_entry = Entry::new();
    gemini_model_entry.set_text(&initial.gemini_model);
    gemini_model_entry.set_placeholder_text(Some("gemini-2.5-flash"));
    gemini_model_entry.set_width_chars(24);
    gemini_model_entry.add_css_class("field-entry");
    let gemini_model_row = SettingRow::new(
        guide,
        "Gemini Model",
        "Model identifier used for online Gemini requests.",
        "Default is gemini-2.5-flash for crisp speed and quality.\nApplies live on the next request after saving.",
        Some(StatusBadge::Live),
        &gemini_model_entry,
    );

    let groq_key_entry = Entry::new();
    groq_key_entry.set_text(&initial.groq_api_key);
    let groq_key_ctrl = make_secret_row(&groq_key_entry, guide, "Groq Key", "gsk_... (optional)");
    let groq_key_row = SettingRow::new(
        guide,
        "Groq API Key (Optional)",
        "Optional backup or fast-inference key for Gulf AI Online.",
        "Leave blank if you only use Gemini. Stored only on your device.\nApplies on your next chat after saving.",
        Some(StatusBadge::Safe),
        &groq_key_ctrl,
    );

    let groq_model_entry = Entry::new();
    groq_model_entry.set_text(&initial.groq_model);
    groq_model_entry.set_placeholder_text(Some("llama-3.3-70b-versatile"));
    groq_model_entry.set_width_chars(24);
    groq_model_entry.add_css_class("field-entry");
    let groq_model_row = SettingRow::new(
        guide,
        "Groq Model",
        "Model used when Groq is active for Gulf AI Online.",
        "Default is llama-3.3-70b-versatile for strong multilingual replies.\nApplies on your next request after saving.",
        Some(StatusBadge::Live),
        &groq_model_entry,
    );

    keys_card.append(gemini_key_row.widget());
    keys_card.append(&make_divider());
    keys_card.append(gemini_model_row.widget());
    keys_card.append(&make_divider());
    keys_card.append(groq_key_row.widget());
    keys_card.append(&make_divider());
    keys_card.append(groq_model_row.widget());
    body.append(&keys_card);

    // ── Local Ollama Card ────────────────────────────────────────────────────
    let ollama_card = make_section_card(
        "Gulf AI Offline (Ollama)",
        Some("Configure the local inference endpoint used when offline mode is enabled."),
    );

    let ollama_url_entry = Entry::new();
    ollama_url_entry.set_text(&initial.ollama_url);
    ollama_url_entry.set_placeholder_text(Some("http://127.0.0.1:11434"));
    ollama_url_entry.set_width_chars(24);
    ollama_url_entry.add_css_class("field-entry");
    ollama_url_entry.set_sensitive(offline_allowed);
    let ollama_url_row = SettingRow::new(
        guide,
        "Ollama Server URL",
        "Local HTTP endpoint for on-device inference.",
        "Usually http://127.0.0.1:11434 on the same machine.\nLocked automatically on systems below 8 GB RAM.",
        Some(StatusBadge::Live),
        &ollama_url_entry,
    );

    let ollama_model_entry = Entry::new();
    ollama_model_entry.set_text(&initial.ollama_model);
    ollama_model_entry.set_placeholder_text(Some("qwen2.5:3b"));
    ollama_model_entry.set_width_chars(24);
    ollama_model_entry.add_css_class("field-entry");
    ollama_model_entry.set_sensitive(offline_allowed);
    let ollama_model_row = SettingRow::new(
        guide,
        "Ollama Model",
        "Local model tag installed in your Ollama instance.",
        "Smaller quantized models like qwen2.5:3b keep memory usage light.\nApplies immediately after saving.",
        Some(StatusBadge::Live),
        &ollama_model_entry,
    );

    ollama_card.append(ollama_url_row.widget());
    ollama_card.append(&make_divider());
    ollama_card.append(ollama_model_row.widget());
    body.append(&ollama_card);

    // ── AI Privacy Toggles & History Card ────────────────────────────────────
    let privacy_card = make_section_card(
        "AI Privacy & Controls",
        Some("Decide when Gulf AI reacts to copied text or highlighted selections."),
    );

    let smart_clip_switch = Switch::new();
    smart_clip_switch.set_active(initial.smart_clipboard_bubbles);
    let smart_clip_row = SettingRow::new(
        guide,
        "Smart Clipboard Bubbles",
        "Offer quick AI actions when you copy errors, JSON, or long links.",
        "Detection runs locally with lightweight heuristics and never sends data unless you click.\nSaves to ai.json and applies live.",
        Some(StatusBadge::Live),
        &smart_clip_switch,
    );

    let follow_along_switch = Switch::new();
    follow_along_switch.set_active(initial.ai_follow_along);
    let follow_along_row = SettingRow::new(
        guide,
        "AI FollowAlong",
        "Show Translate, Summarize, Explain, and Rewrite pill near selections.",
        "Only reads the highlighted text when you tap one of the quick actions.\nSaves to ai.json and applies live.",
        Some(StatusBadge::Live),
        &follow_along_switch,
    );

    let clear_btn = HelpActionButton::new(
        guide,
        "Clear Chat History",
        "Clear Chat History",
        "Removes all saved Gulf AI conversation threads from ~/.config/gulf-os/chats.json.\nAsks for confirmation first and cannot be undone.",
        Some(StatusBadge::Safe),
        "danger-btn",
    );
    let clear_row = SettingRow::new(
        guide,
        "Chat History",
        "Delete saved local conversation threads from disk.",
        "Clears ~/.config/gulf-os/chats.json without touching your API keys or companion.\nAsks for confirmation before erasing.",
        Some(StatusBadge::Safe),
        clear_btn.button(),
    );

    let parent_c = parent.clone();
    let toast_clear = toast.clone();
    clear_btn.button().connect_clicked(move |_| {
        let toast_ok = toast_clear.clone();
        show_confirm_dialog(
            &parent_c,
            "Clear Chat History?",
            "All saved Gulf AI conversations in ~/.config/gulf-os/chats.json will be permanently deleted. Your API keys and settings will stay intact.",
            "Clear History",
            true,
            move || match state::clear_chat_history() {
                Ok(n) => {
                    let msg = if n == 0 {
                        "Chat history was already empty.".to_string()
                    } else {
                        format!("Cleared {} saved conversation(s).", n)
                    };
                    show_toast(&toast_ok, &msg, false);
                }
                Err(err) => show_toast(&toast_ok, &err, true),
            },
        );
    });

    privacy_card.append(smart_clip_row.widget());
    privacy_card.append(&make_divider());
    privacy_card.append(follow_along_row.widget());
    privacy_card.append(&make_divider());
    privacy_card.append(clear_row.widget());
    body.append(&privacy_card);

    // ── Provider Button Wiring ───────────────────────────────────────────────
    {
        let prov = selected_provider.clone();
        let on_b = online_btn.clone();
        let off_b = offline_btn.clone();
        let groq_sw = prefer_groq_switch.clone();
        online_btn.connect_clicked(move |_| {
            *prov.borrow_mut() = if groq_sw.is_active() {
                "groq".to_string()
            } else {
                "gemini".to_string()
            };
            set_css_flag(&on_b, "selected", true);
            set_css_flag(&off_b, "selected", false);
        });
    }
    if offline_allowed {
        let prov = selected_provider.clone();
        let on_b = online_btn.clone();
        let off_b = offline_btn.clone();
        offline_btn.connect_clicked(move |_| {
            *prov.borrow_mut() = "ollama".to_string();
            set_css_flag(&on_b, "selected", false);
            set_css_flag(&off_b, "selected", true);
        });
    }

    {
        let prov = selected_provider.clone();
        prefer_groq_switch.connect_state_set(move |_, active| {
            let mut cur = prov.borrow_mut();
            if *cur != "ollama" {
                *cur = if active {
                    "groq".to_string()
                } else {
                    "gemini".to_string()
                };
            }
            glib::Propagation::Proceed
        });
    }

    // ── Save Footer ──────────────────────────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.set_halign(Align::End);
    footer.set_margin_top(4);

    let save_btn = HelpActionButton::new(
        guide,
        "Save AI Settings",
        "Save AI Settings",
        "Writes your provider choice, keys, models, and privacy toggles to ~/.config/gulf-os/ai.json.\nApplies live to Gulf AI without rebooting.",
        Some(StatusBadge::Live),
        "primary-btn",
    );

    let prov_save = selected_provider.clone();
    let g_key = gemini_key_entry.clone();
    let g_model = gemini_model_entry.clone();
    let q_key = groq_key_entry.clone();
    let q_model = groq_model_entry.clone();
    let o_url = ollama_url_entry.clone();
    let o_model = ollama_model_entry.clone();
    let groq_sw = prefer_groq_switch.clone();
    let clip_sw = smart_clip_switch.clone();
    let follow_sw = follow_along_switch.clone();
    let toast_save = toast.clone();

    save_btn.button().connect_clicked(move |_| {
        let mut provider = prov_save.borrow().clone();
        if provider == "ollama" && !state::can_use_offline_ai() {
            provider = "gemini".to_string();
        } else if provider != "ollama" {
            provider = if groq_sw.is_active() {
                "groq".to_string()
            } else {
                "gemini".to_string()
            };
        }

        let cfg = AiConfig {
            provider,
            gemini_api_key: g_key.text().trim().to_string(),
            gemini_model: {
                let m = g_model.text().trim().to_string();
                if m.is_empty() {
                    "gemini-2.5-flash".to_string()
                } else {
                    m
                }
            },
            groq_api_key: q_key.text().trim().to_string(),
            groq_model: {
                let m = q_model.text().trim().to_string();
                if m.is_empty() {
                    "llama-3.3-70b-versatile".to_string()
                } else {
                    m
                }
            },
            ollama_url: {
                let u = o_url.text().trim().to_string();
                if u.is_empty() {
                    "http://127.0.0.1:11434".to_string()
                } else {
                    u
                }
            },
            ollama_model: {
                let m = o_model.text().trim().to_string();
                if m.is_empty() {
                    "qwen2.5:3b".to_string()
                } else {
                    m
                }
            },
            smart_clipboard_bubbles: clip_sw.is_active(),
            ai_follow_along: follow_sw.is_active(),
        };

        match state::save_ai_config(&cfg) {
            Ok(()) => show_toast(
                &toast_save,
                "Saved AI settings to ~/.config/gulf-os/ai.json",
                false,
            ),
            Err(err) => show_toast(&toast_save, &err, true),
        }
    });

    footer.append(save_btn.button());
    body.append(&footer);

    scroll.set_child(Some(&body));
    scroll
}
