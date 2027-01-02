use crate::state::{self, AiConfig};
use crate::widgets::{
    make_page_scroll,
    make_divider, make_page_header, make_section_card, set_css_flag, show_confirm_dialog,
    show_toast, HelpActionButton, QuickGuide, SettingRow,
};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, Entry, Label, Orientation,
    ScrolledWindow, Switch,
};
use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;

fn parse_curl_response(stdout: &[u8]) -> (u16, String) {
    let text = String::from_utf8_lossy(stdout);
    if let Some((body, code_str)) = text.rsplit_once('\n') {
        let code = code_str.trim().parse::<u16>().unwrap_or(0);
        (code, body.trim().to_string())
    } else {
        let trimmed = text.trim();
        let code = trimmed.parse::<u16>().unwrap_or(0);
        (code, String::new())
    }
}

fn extract_json_error(body: &str) -> Option<String> {
    let val = serde_json::from_str::<serde_json::Value>(body).ok()?;
    val.get("error")
        .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
        .map(|s| {
            let short: String = s.chars().take(120).collect();
            short
        })
}

fn test_ai_connection(
    provider: String,
    gemini_key: String,
    gemini_model: String,
    groq_key: String,
    ollama_url: String,
    ollama_model: String,
) -> Result<String, String> {
    match provider.as_str() {
        "ollama" => {
            let base = if ollama_url.trim().is_empty() {
                "http://127.0.0.1:11434"
            } else {
                ollama_url.trim()
            }
            .trim_end_matches('/');
            let url = format!("{}/api/tags", base);
            let out = Command::new("curl")
                .args(["-sS", "--max-time", "4", "-w", "\n%{http_code}", &url])
                .output()
                .map_err(|e| format!("Could not run curl: {}", e))?;
            if !out.status.success() {
                return Err(format!("Could not reach Ollama at {}", base));
            }
            let (code, body) = parse_curl_response(&out.stdout);
            if code == 200 {
                let target = ollama_model.trim();
                let model_found = !target.is_empty()
                    && serde_json::from_str::<serde_json::Value>(&body)
                        .ok()
                        .and_then(|v| v.get("models")?.as_array().cloned())
                        .map(|models| {
                            models.iter().any(|m| {
                                m.get("name")
                                    .and_then(|n| n.as_str())
                                    .map(|n| n == target || n.starts_with(target))
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);
                if model_found {
                    Ok("Connected ✓ (Ollama · model ready)".to_string())
                } else {
                    Ok("Connected ✓ (Ollama reachable)".to_string())
                }
            } else {
                Err(format!("Ollama returned HTTP {}", code))
            }
        }
        "groq" => {
            let key = groq_key.trim();
            if key.is_empty() {
                return Err("Enter a Groq API key first.".to_string());
            }
            let auth = format!("Authorization: Bearer {}", key);
            let out = Command::new("curl")
                .args([
                    "-sS",
                    "--max-time",
                    "6",
                    "-H",
                    &auth,
                    "-w",
                    "\n%{http_code}",
                    "https://api.groq.com/openai/v1/models",
                ])
                .output()
                .map_err(|e| format!("Could not run curl: {}", e))?;
            if !out.status.success() {
                return Err("Network error reaching Groq API.".to_string());
            }
            let (code, body) = parse_curl_response(&out.stdout);
            if code == 200 {
                Ok("Connected ✓ (Groq)".to_string())
            } else if let Some(msg) = extract_json_error(&body) {
                Err(format!("HTTP {}: {}", code, msg))
            } else {
                Err(format!("Groq returned HTTP {}", code))
            }
        }
        _ => {
            let key = gemini_key.trim();
            if key.is_empty() {
                return Err("Enter a Gemini API key first.".to_string());
            }
            let model = if gemini_model.trim().is_empty() {
                "gemini-2.5-flash"
            } else {
                gemini_model.trim()
            };
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}?key={}",
                model, key
            );
            let out = Command::new("curl")
                .args(["-sS", "--max-time", "6", "-w", "\n%{http_code}", &url])
                .output()
                .map_err(|e| format!("Could not run curl: {}", e))?;
            if !out.status.success() {
                return Err("Network error reaching Gemini API.".to_string());
            }
            let (code, body) = parse_curl_response(&out.stdout);
            if code == 200 {
                Ok("Connected ✓ (Gemini)".to_string())
            } else if let Some(msg) = extract_json_error(&body) {
                Err(format!("HTTP {}: {}", code, msg))
            } else {
                Err(format!("Gemini returned HTTP {}", code))
            }
        }
    }
}

fn make_secret_row(entry: &Entry, placeholder: &str) -> GtkBox {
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
    let scroll = make_page_scroll();

    let body = GtkBox::new(Orientation::Vertical, 14);
    body.set_margin_top(20);
    body.set_margin_bottom(24);
    body.set_margin_start(22);
    body.set_margin_end(22);
    body.set_hexpand(true);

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
    );
    } else {
        offline_btn.set_sensitive(false);
        guide.attach_hover(
            &offline_btn,
            "Gulf AI Offline (Locked)",
            "Requires ≥8 GB RAM to keep the desktop smooth and responsive.\nUse Gulf AI Online on this system.",
    );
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
        "",
        None,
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
    let gemini_key_ctrl = make_secret_row(&gemini_key_entry, "AIza...");
    let gemini_key_row = SettingRow::new(
        guide,
        "Gemini API Key",
        "Primary key for Gulf AI Online (Google AI Studio).",
        "",
        None,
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
        "",
        None,
        &gemini_model_entry,
    );

    let groq_key_entry = Entry::new();
    groq_key_entry.set_text(&initial.groq_api_key);
    let groq_key_ctrl = make_secret_row(&groq_key_entry, "gsk_... (optional)");
    let groq_key_row = SettingRow::new(
        guide,
        "Groq API Key (Optional)",
        "Optional backup or fast-inference key for Gulf AI Online.",
        "",
        None,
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
        "",
        None,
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
        "",
        None,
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
        "",
        None,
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
        "Detection runs locally with lightweight heuristics and never sends data unless you click.\nSaves to ai.json and applies right away.",
        None,
        &smart_clip_switch,
    );

    let follow_along_switch = Switch::new();
    follow_along_switch.set_active(initial.ai_follow_along);
    let follow_along_row = SettingRow::new(
        guide,
        "AI FollowAlong",
        "Show Translate, Summarize, Explain, and Rewrite pill near selections.",
        "Only reads the highlighted text when you tap one of the quick actions.\nSaves to ai.json and applies right away.",
        None,
        &follow_along_switch,
    );

    let clear_btn = HelpActionButton::new(
        guide,
        "Clear Chat History",
        "Clear Chat History",
        "Removes all saved Gulf AI conversation threads from ~/.config/gulf-os/chats.json.\nAsks for confirmation first and cannot be undone.",
        None,
        "danger-btn",
    );
    let clear_row = SettingRow::new(
        guide,
        "Chat History",
        "Delete saved local conversation threads from disk.",
        "Clears ~/.config/gulf-os/chats.json without touching your API keys or companion.\nAsks for confirmation before erasing.",
        None,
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

    // ── Save & Test Connection Footer ────────────────────────────────────────
    let footer = GtkBox::new(Orientation::Horizontal, 10);
    footer.set_hexpand(true);
    footer.set_margin_top(4);
    footer.set_valign(Align::Center);

    let conn_status_lbl = Label::new(None);
    conn_status_lbl.set_halign(Align::Start);
    conn_status_lbl.set_xalign(0.0);
    conn_status_lbl.set_hexpand(true);
    conn_status_lbl.set_wrap(true);
    conn_status_lbl.set_visible(false);

    let test_btn = HelpActionButton::new(
        guide,
        "Test Connection",
        "Test Connection",
        "Sends a lightweight check to the selected provider without blocking the UI.",
        None,
        "action-btn",
    );

    let save_btn = HelpActionButton::new(
        guide,
        "Save AI Settings",
        "Save AI Settings",
        "",
        None,
        "primary-btn",
    );

    {
        let prov_test = selected_provider.clone();
        let g_key_t = gemini_key_entry.clone();
        let g_model_t = gemini_model_entry.clone();
        let q_key_t = groq_key_entry.clone();
        let o_url_t = ollama_url_entry.clone();
        let o_model_t = ollama_model_entry.clone();
        let groq_sw_t = prefer_groq_switch.clone();
        let status_t = conn_status_lbl.clone();
        let test_btn_c = test_btn.button().clone();

        test_btn.button().connect_clicked(move |_| {
            let mut provider = prov_test.borrow().clone();
            if provider == "ollama" && !state::can_use_offline_ai() {
                provider = "gemini".to_string();
            } else if provider != "ollama" {
                provider = if groq_sw_t.is_active() {
                    "groq".to_string()
                } else {
                    "gemini".to_string()
                };
            }

            let gk = g_key_t.text().to_string();
            let gm = g_model_t.text().to_string();
            let qk = q_key_t.text().to_string();
            let ou = o_url_t.text().to_string();
            let om = o_model_t.text().to_string();

            test_btn_c.set_sensitive(false);
            status_t.remove_css_class("conn-status-ok");
            status_t.remove_css_class("conn-status-err");
            status_t.add_css_class("conn-status-pending");
            status_t.set_text("Testing connection…");
            status_t.set_visible(true);

            let btn_done = test_btn_c.clone();
            let st_done = status_t.clone();
            state::spawn_bg(
                move || test_ai_connection(provider, gk, gm, qk, ou, om),
                move |res| {
                    btn_done.set_sensitive(true);
                    st_done.remove_css_class("conn-status-pending");
                    match res {
                        Ok(msg) => {
                            st_done.remove_css_class("conn-status-err");
                            st_done.add_css_class("conn-status-ok");
                            st_done.set_text(&msg);
                        }
                        Err(err) => {
                            st_done.remove_css_class("conn-status-ok");
                            st_done.add_css_class("conn-status-err");
                            st_done.set_text(&err);
                        }
                    }
                    st_done.set_visible(true);
                },
            );
        });
    }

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

    footer.append(&conn_status_lbl);
    footer.append(test_btn.button());
    footer.append(save_btn.button());
    body.append(&footer);

    scroll.set_child(Some(&body));
    scroll
}
