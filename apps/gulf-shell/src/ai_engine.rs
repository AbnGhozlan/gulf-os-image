use crate::config::{AiConfig, AiProvider, CompanionConfig};
use crate::sysinfo;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowAlongAction {
    Translate,
    Summarize,
    Explain,
    Rewrite,
}

impl FollowAlongAction {
    pub fn label(self) -> &'static str {
        match self {
            FollowAlongAction::Translate => "Translate",
            FollowAlongAction::Summarize => "Summarize",
            FollowAlongAction::Explain => "Explain",
            FollowAlongAction::Rewrite => "Rewrite",
        }
    }

    pub fn build_prompt(self, selected_text: &str) -> String {
        match self {
            FollowAlongAction::Translate => format!(
                "Translate the following text between Arabic and English (if it is Arabic, translate to natural English; otherwise translate to natural Arabic). Return the translation clearly:\n\n{}",
                selected_text
            ),
            FollowAlongAction::Summarize => format!(
                "Summarize the following text clearly and concisely in its original language:\n\n{}",
                selected_text
            ),
            FollowAlongAction::Explain => format!(
                "Explain the following text clearly and simply in its original language:\n\n{}",
                selected_text
            ),
            FollowAlongAction::Rewrite => format!(
                "Rewrite the following text to improve clarity, flow, and polish while preserving its meaning and language:\n\n{}",
                selected_text
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTurn {
    pub role: String, // "user" | "assistant"
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopCommand {
    SetVolume(u32),
    AdjustVolume(i32),
    ToggleMute,
    SetBrightness(u32),
    Screenshot,
    SwitchLanguage,
    Lock,
    Timer { minutes: u32, label: Option<String> },
    TaskAdd(String),
    TaskComplete(String),
    TaskRemove(String),
}

fn normalize_arabic_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '٠' => '0',
            '١' => '1',
            '٢' => '2',
            '٣' => '3',
            '٤' => '4',
            '٥' => '5',
            '٦' => '6',
            '٧' => '7',
            '٨' => '8',
            '٩' => '9',
            _ => c,
        })
        .collect()
}

fn extract_u32(input: &str) -> Option<u32> {
    let normalized = normalize_arabic_digits(input);
    for token in normalized.split(|c: char| !c.is_ascii_digit()) {
        if !token.is_empty() {
            if let Ok(n) = token.parse::<u32>() {
                return Some(n);
            }
        }
    }
    None
}

fn parse_timer_command(cleaned: &str) -> Option<DesktopCommand> {
    let normalized = normalize_arabic_digits(cleaned);
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let first_lower = tokens[0].to_ascii_lowercase();
    let mut idx = 1usize;

    let is_timer = matches!(
        first_lower.as_str(),
        "timer" | "remind" | "reminder" | "مؤقت" | "منبه" | "تذكير" | "ذكرني"
    );
    if !is_timer {
        return None;
    }

    // Optional filler words: "remind me in 5m coffee" / "timer for 5m coffee"
    while idx < tokens.len() {
        let w = tokens[idx].to_ascii_lowercase();
        if matches!(w.as_str(), "me" | "in" | "for" | "بعد" | "لمدة") {
            idx += 1;
        } else {
            break;
        }
    }

    if idx >= tokens.len() {
        return None;
    }

    let dur_tok = tokens[idx];
    let dur_lower = dur_tok.to_ascii_lowercase();
    let digit_prefix: String = dur_lower
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let minutes_raw = digit_prefix.parse::<u32>().ok()?;
    let unit_suffix = &dur_lower[digit_prefix.len()..];

    // Accept bare number or minute suffixes (m, min, mins, minute, minutes, د)
    if !unit_suffix.is_empty()
        && !matches!(
            unit_suffix,
            "m" | "min" | "mins" | "minute" | "minutes" | "د" | "دقيقة" | "دقائق"
        )
    {
        return None;
    }

    idx += 1;
    // Skip separate unit word if present (e.g. "timer 5 min coffee" or "مؤقت 5 دقائق قهوة")
    if idx < tokens.len() {
        let next_w = tokens[idx].to_ascii_lowercase();
        if matches!(
            next_w.as_str(),
            "m" | "min" | "mins" | "minute" | "minutes" | "د" | "دقيقة" | "دقائق" | "دقايق"
        ) {
            idx += 1;
        }
    }
    // Optional connector ("to", "for", "about", "ل")
    if idx < tokens.len() {
        let next_w = tokens[idx].to_ascii_lowercase();
        if matches!(next_w.as_str(), "to" | "for" | "about" | "ل") {
            idx += 1;
        }
    }

    let label = if idx < tokens.len() {
        let joined = tokens[idx..].join(" ").trim().to_string();
        if joined.is_empty() {
            None
        } else {
            Some(joined)
        }
    } else {
        None
    };

    Some(DesktopCommand::Timer {
        minutes: minutes_raw.clamp(1, 720),
        label,
    })
}

fn strip_prefix_ci<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_ascii() {
        let len = prefix.len();
        if input.len() >= len
            && input.is_char_boundary(len)
            && input[..len].eq_ignore_ascii_case(prefix)
        {
            return Some(&input[len..]);
        }
        None
    } else {
        input.strip_prefix(prefix)
    }
}

fn clean_task_arg(raw: &str) -> String {
    raw.trim()
        .trim_start_matches([':', '-', '—', '–'])
        .trim()
        .to_string()
}

fn parse_task_command(cleaned: &str) -> Option<DesktopCommand> {
    if cleaned.contains('?') || cleaned.contains('؟') {
        return None;
    }

    // 1. Add task (EN & AR)
    for prefix in [
        "add task ",
        "new task ",
        "create task ",
        "remind me to ",
        "ضيف مهمة ",
        "ضيف مهمه ",
        "أضف مهمة ",
        "أضف مهمه ",
        "اضف مهمة ",
        "اضف مهمه ",
        "فكرني ",
        "ذكرني ",
    ] {
        if let Some(rest) = strip_prefix_ci(cleaned, prefix) {
            let text = clean_task_arg(rest);
            if !text.is_empty() {
                return Some(DesktopCommand::TaskAdd(text));
            }
        }
    }

    // 2. Remove task (EN & AR)
    for prefix in [
        "delete task ",
        "remove task ",
        "del task ",
        "rm task ",
        "احذف مهمة ",
        "احذف مهمه ",
        "امسح مهمة ",
        "امسح مهمه ",
        "حذف مهمة ",
        "حذف مهمه ",
    ] {
        if let Some(rest) = strip_prefix_ci(cleaned, prefix) {
            let keyword = clean_task_arg(rest);
            if !keyword.is_empty() {
                return Some(DesktopCommand::TaskRemove(keyword));
            }
        }
    }

    // 3. Complete task (EN & AR) — keep concise so normal sentences don't misfire
    if cleaned.split_whitespace().count() <= 8 {
        for prefix in [
            "complete task ",
            "finish task ",
            "done with ",
            "done ",
            "complete ",
            "خلصت مهمة ",
            "خلصت مهمه ",
            "خلصت من ",
            "خلصت ",
            "أنهيت مهمة ",
            "انهيت مهمة ",
            "أنهيت ",
            "انهيت ",
        ] {
            if let Some(rest) = strip_prefix_ci(cleaned, prefix) {
                let keyword = clean_task_arg(rest);
                if !keyword.is_empty() {
                    return Some(DesktopCommand::TaskComplete(keyword));
                }
            }
        }
    }

    None
}

/// Parses local desktop commands in English and Arabic before sending to an LLM.
/// Keeps matching concise so regular AI questions are not hijacked.
pub fn parse_desktop_command(raw: &str) -> Option<DesktopCommand> {
    let cleaned = raw.trim().trim_start_matches('/').trim();
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    let word_count = lower.split_whitespace().count();

    // 0. Quick Timer / Reminder (`timer 5m coffee`, `remind 10m standup`, `مؤقت 5`)
    if word_count <= 10 {
        if let Some(cmd) = parse_timer_command(cleaned) {
            return Some(cmd);
        }
    }

    // 0.5. Direct Tasks widget control (Add / Complete / Remove in EN & AR)
    if let Some(cmd) = parse_task_command(cleaned) {
        return Some(cmd);
    }

    // 1. Lock screen
    if matches!(
        lower.as_str(),
        "lock" | "lock screen" | "lock session" | "قفل" | "اقفل" | "قفل الشاشة" | "تأمين"
    ) {
        return Some(DesktopCommand::Lock);
    }

    // 2. Screenshot
    if word_count <= 4
        && (lower == "screenshot"
            || lower == "take screenshot"
            || lower == "take a screenshot"
            || lower == "capture screen"
            || lower == "snip"
            || cleaned == "لقطة"
            || cleaned.contains("لقطة شاشة")
            || cleaned.contains("سكرين شوت")
            || cleaned.contains("تصوير الشاشة"))
    {
        return Some(DesktopCommand::Screenshot);
    }

    // 3. Switch keyboard language
    if word_count <= 4
        && matches!(
            lower.as_str(),
            "switch language"
                | "change language"
                | "switch layout"
                | "keyboard layout"
                | "arabic"
                | "english"
                | "switch to arabic"
                | "switch to english"
                | "عربي"
                | "العربية"
                | "انجليزي"
                | "إنجليزي"
                | "تغيير اللغة"
                | "غير اللغة"
                | "بدل اللغة"
                | "اللغة"
        )
    {
        return Some(DesktopCommand::SwitchLanguage);
    }

    // 4. Mute / unmute
    if word_count <= 3
        && matches!(
            lower.as_str(),
            "mute"
                | "unmute"
                | "toggle mute"
                | "mute audio"
                | "mute volume"
                | "كتم"
                | "اكتم"
                | "كتم الصوت"
                | "الغاء الكتم"
                | "إلغاء الكتم"
        )
    {
        return Some(DesktopCommand::ToggleMute);
    }

    // 5. Volume <0-100> or up/down
    if word_count <= 4
        && (lower.starts_with("volume")
            || lower.starts_with("vol ")
            || lower.starts_with("set volume")
            || cleaned.contains("الصوت")
            || cleaned.contains("صوت"))
    {
        if let Some(val) = extract_u32(cleaned) {
            return Some(DesktopCommand::SetVolume(val.min(100)));
        }
        if lower.contains("up")
            || lower.contains("louder")
            || lower.contains("raise")
            || cleaned.contains("ارفع")
            || cleaned.contains("زود")
        {
            return Some(DesktopCommand::AdjustVolume(10));
        }
        if lower.contains("down")
            || lower.contains("quieter")
            || lower.contains("lower")
            || cleaned.contains("اخفض")
            || cleaned.contains("نقص")
        {
            return Some(DesktopCommand::AdjustVolume(-10));
        }
    }

    // 6. Brightness <10-100>
    if word_count <= 4
        && (lower.starts_with("brightness")
            || lower.starts_with("bright ")
            || lower.starts_with("set brightness")
            || lower.starts_with("screen brightness")
            || cleaned.contains("السطوع")
            || cleaned.contains("سطوع")
            || cleaned.contains("اضاءة")
            || cleaned.contains("إضاءة"))
    {
        if let Some(val) = extract_u32(cleaned) {
            return Some(DesktopCommand::SetBrightness(val.clamp(10, 100)));
        }
    }

    None
}

#[derive(Debug, Clone)]
pub struct AiResponse {
    pub provider_name: String,
    pub text: String,
    pub is_error: bool,
}

/// Runs a blocking multi-turn AI request via `curl -s --max-time 30` (intended for `std::thread`).
pub fn execute_query(
    mut cfg: AiConfig,
    companion: &CompanionConfig,
    history: &[ChatTurn],
    user_prompt: &str,
) -> AiResponse {
    let mut active = cfg.active_provider();

    // 8 GB RAM Protection Rule (< 7.5 GiB MemTotal disables Gulf AI Offline)
    if active == AiProvider::Ollama && !sysinfo::can_run_local_ollama() {
        let fallback = cfg.preferred_cloud_provider();
        cfg.set_provider(fallback);
        active = fallback;
    }

    let system_prompt = companion.build_system_prompt();

    let result = match active {
        AiProvider::Gemini => call_gemini(&cfg, &system_prompt, history, user_prompt),
        AiProvider::Groq => call_groq(&cfg, &system_prompt, history, user_prompt),
        AiProvider::Ollama => call_ollama(&cfg, &system_prompt, history, user_prompt),
    };

    match result {
        Ok(text) => AiResponse {
            provider_name: active.display_name().to_string(),
            text,
            is_error: false,
        },
        Err(err) => AiResponse {
            provider_name: active.display_name().to_string(),
            text: err,
            is_error: true,
        },
    }
}

fn curl_post_json(url: &str, bearer: Option<&str>, body: &Value) -> Result<Value, String> {
    let payload = serde_json::to_vec(body).map_err(|e| format!("Failed encoding JSON: {}", e))?;

    let mut cmd = Command::new("curl");
    cmd.args([
        "-s",
        "--max-time",
        "30",
        "-H",
        "Content-Type: application/json",
    ]);
    if let Some(token) = bearer {
        cmd.args(["-H", &format!("Authorization: Bearer {}", token)]);
    }
    cmd.args(["--data-binary", "@-", url]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke curl: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&payload);
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("Request failed: {}", e))?;

    if out.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !stderr.is_empty() {
            return Err(format!("Network error: {}", stderr));
        }
        return Err(format!(
            "No response from server (curl exit code {}). Check your network or endpoint.",
            out.status.code().unwrap_or(-1)
        ));
    }

    serde_json::from_slice::<Value>(&out.stdout).map_err(|e| {
        let raw = String::from_utf8_lossy(&out.stdout);
        let snippet: String = raw.chars().take(160).collect();
        format!("Invalid JSON response ({}): {}", e, snippet)
    })
}

fn call_gemini(
    cfg: &AiConfig,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
) -> Result<String, String> {
    let key = cfg.gemini_api_key.trim();
    if key.is_empty() {
        return Err(
            "Gulf AI Online API key is missing.\n\nAdd your key in ~/.config/gulf-os/ai.json:\n  \"gemini_api_key\": \"YOUR_API_KEY\"\n\nChanges apply immediately without restarting."
                .to_string(),
        );
    }

    let model = if cfg.gemini_model.trim().is_empty() {
        "gemini-2.5-flash"
    } else {
        cfg.gemini_model.trim()
    };

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
        model, key
    );

    let mut contents: Vec<Value> = Vec::with_capacity(history.len() + 1);
    for turn in history {
        let trimmed = turn.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let role = if turn.role == "assistant" {
            "model"
        } else {
            "user"
        };
        contents.push(json!({
            "role": role,
            "parts": [{ "text": trimmed }]
        }));
    }
    contents.push(json!({
        "role": "user",
        "parts": [{ "text": user_prompt }]
    }));

    let body = json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": contents
    });

    let resp = curl_post_json(&url, None, &body)?;

    if let Some(msg) = resp
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Gulf AI Online error: {}", msg));
    }

    let parts = resp
        .get("candidates")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|cand| cand.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(|p| p.as_array());

    if let Some(parts) = parts {
        let joined: String = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed = joined.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    Err("Gulf AI Online returned an empty response.".to_string())
}

fn call_groq(
    cfg: &AiConfig,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
) -> Result<String, String> {
    let key = cfg.groq_api_key.trim();
    if key.is_empty() {
        return Err(
            "Gulf AI Online API key is missing.\n\nAdd your key in ~/.config/gulf-os/ai.json:\n  \"groq_api_key\": \"YOUR_API_KEY\"\n\nChanges apply immediately without restarting."
                .to_string(),
        );
    }

    let model = if cfg.groq_model.trim().is_empty() {
        "llama-3.3-70b-versatile"
    } else {
        cfg.groq_model.trim()
    };

    let url = "https://api.groq.com/openai/v1/chat/completions";
    let mut messages: Vec<Value> = Vec::with_capacity(history.len() + 2);
    messages.push(json!({ "role": "system", "content": system_prompt }));
    for turn in history {
        let trimmed = turn.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let role = if turn.role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        messages.push(json!({ "role": role, "content": trimmed }));
    }
    messages.push(json!({ "role": "user", "content": user_prompt }));

    let body = json!({
        "model": model,
        "messages": messages
    });

    let resp = curl_post_json(url, Some(key), &body)?;

    if let Some(msg) = resp
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Gulf AI Online error: {}", msg));
    }

    if let Some(content) = resp
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
    {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    Err("Gulf AI Online returned an empty response.".to_string())
}

fn call_ollama(
    cfg: &AiConfig,
    system_prompt: &str,
    history: &[ChatTurn],
    user_prompt: &str,
) -> Result<String, String> {
    let base = cfg.ollama_url.trim().trim_end_matches('/');
    let base = if base.is_empty() {
        "http://127.0.0.1:11434"
    } else {
        base
    };
    let model = if cfg.ollama_model.trim().is_empty() {
        "qwen2.5:3b"
    } else {
        cfg.ollama_model.trim()
    };

    let url = format!("{}/api/chat", base);
    let mut messages: Vec<Value> = Vec::with_capacity(history.len() + 2);
    messages.push(json!({ "role": "system", "content": system_prompt }));
    for turn in history {
        let trimmed = turn.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let role = if turn.role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        messages.push(json!({ "role": role, "content": trimmed }));
    }
    messages.push(json!({ "role": "user", "content": user_prompt }));

    let body = json!({
        "model": model,
        "messages": messages,
        "stream": false
    });

    let resp = curl_post_json(&url, None, &body).map_err(|_| {
        format!(
            "Could not connect to Gulf AI Offline at {}.\nMake sure the local AI service is running with model `{}`, or switch to Gulf AI Online.",
            base, model
        )
    })?;

    if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
        return Err(format!("Gulf AI Offline error: {}", err));
    }

    if let Some(text) = resp
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|r| r.as_str())
        .or_else(|| resp.get("response").and_then(|r| r.as_str()))
    {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    Err("Gulf AI Offline returned an empty response.".to_string())
}
