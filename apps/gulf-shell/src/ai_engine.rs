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
            FollowAlongAction::Translate => "Translate (AR/EN)",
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
pub enum DesktopCommand {
    SetVolume(u32),
    AdjustVolume(i32),
    ToggleMute,
    SetBrightness(u32),
    Screenshot,
    SwitchLanguage,
    Lock,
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

/// Parses Yura-style local desktop commands in English and Arabic before sending to an LLM.
/// Keeps matching concise so regular AI questions are not hijacked.
pub fn parse_desktop_command(raw: &str) -> Option<DesktopCommand> {
    let cleaned = raw.trim().trim_start_matches('/').trim();
    if cleaned.is_empty() {
        return None;
    }
    let lower = cleaned.to_ascii_lowercase();
    let word_count = lower.split_whitespace().count();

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
    pub ram_guard_notice: Option<String>,
}

/// Runs a blocking AI request via `curl -s --max-time 30` (intended to be called from `std::thread`).
pub fn execute_query(
    mut cfg: AiConfig,
    companion: &CompanionConfig,
    user_prompt: &str,
) -> AiResponse {
    let mut active = cfg.active_provider();
    let mut ram_guard_notice: Option<String> = None;

    // 8 GB RAM Protection Rule (< 7.5 GiB MemTotal disables local Ollama)
    if active == AiProvider::Ollama && !sysinfo::can_run_local_ollama() {
        let total = sysinfo::total_ram_gb();
        let fallback = cfg.preferred_cloud_provider();
        cfg.set_provider(fallback);
        active = fallback;
        ram_guard_notice = Some(format!(
            "Local Ollama requires ≥8 GB RAM ({:.1} GB detected); using Cloud provider ({}).",
            total,
            fallback.display_name()
        ));
    }

    let system_prompt = companion.build_system_prompt();

    let result = match active {
        AiProvider::Gemini => call_gemini(&cfg, &system_prompt, user_prompt),
        AiProvider::Groq => call_groq(&cfg, &system_prompt, user_prompt),
        AiProvider::Ollama => call_ollama(&cfg, &system_prompt, user_prompt),
    };

    match result {
        Ok(text) => AiResponse {
            provider_name: active.display_name().to_string(),
            text,
            is_error: false,
            ram_guard_notice,
        },
        Err(err) => AiResponse {
            provider_name: active.display_name().to_string(),
            text: err,
            is_error: true,
            ram_guard_notice,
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

fn call_gemini(cfg: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let key = cfg.gemini_api_key.trim();
    if key.is_empty() {
        return Err(
            "Gemini API key is missing.\n\nAdd your key in ~/.config/gulf-os/ai.json:\n  \"gemini_api_key\": \"YOUR_API_KEY\"\n\nCreate a free key at aistudio.google.com — changes apply immediately without restarting."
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

    let body = json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": user_prompt }]
        }]
    });

    let resp = curl_post_json(&url, None, &body)?;

    if let Some(msg) = resp
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Gemini API error: {}", msg));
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

    Err("Gemini returned an empty response.".to_string())
}

fn call_groq(cfg: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let key = cfg.groq_api_key.trim();
    if key.is_empty() {
        return Err(
            "Groq API key is missing.\n\nAdd your key in ~/.config/gulf-os/ai.json:\n  \"groq_api_key\": \"YOUR_API_KEY\"\n\nCreate a key at console.groq.com — changes apply immediately without restarting."
                .to_string(),
        );
    }

    let model = if cfg.groq_model.trim().is_empty() {
        "llama-3.3-70b-versatile"
    } else {
        cfg.groq_model.trim()
    };

    let url = "https://api.groq.com/openai/v1/chat/completions";
    let body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let resp = curl_post_json(url, Some(key), &body)?;

    if let Some(msg) = resp
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
    {
        return Err(format!("Groq API error: {}", msg));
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

    Err("Groq returned an empty response.".to_string())
}

fn call_ollama(cfg: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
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

    let url = format!("{}/api/generate", base);
    let body = json!({
        "model": model,
        "system": system_prompt,
        "prompt": user_prompt,
        "stream": false
    });

    let resp = curl_post_json(&url, None, &body).map_err(|_| {
        format!(
            "Could not connect to local Ollama at {}.\nStart Ollama (`ollama serve`) and ensure model `{}` is pulled, or switch to Gemini / Groq.",
            base, model
        )
    })?;

    if let Some(err) = resp.get("error").and_then(|e| e.as_str()) {
        return Err(format!("Ollama error: {}", err));
    }

    if let Some(text) = resp.get("response").and_then(|r| r.as_str()) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    Err("Ollama returned an empty response.".to_string())
}
