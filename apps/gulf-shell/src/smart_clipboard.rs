use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardKind {
    ErrorTrace,
    Json,
    LongUrl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardSuggestion {
    pub kind: ClipboardKind,
    pub bubble_label: &'static str,
    pub action_tag: &'static str,
    pub display_user_msg: String,
    pub prompt: String,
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

fn is_valid_json_payload(trimmed: &str) -> bool {
    if trimmed.chars().count() <= 20 {
        return false;
    }
    let looks_container = (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'));
    if !looks_container {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
}

fn is_error_or_stack_trace(trimmed: &str) -> bool {
    if trimmed.chars().count() < 6 {
        return false;
    }
    if trimmed.contains("ERR_") {
        return true;
    }
    let lower = trimmed.to_lowercase();
    lower.contains("error:")
        || lower.contains("panic")
        || lower.contains("traceback")
        || lower.contains("exception")
        || lower.contains("fatal:")
        || lower.contains("segmentation fault")
}

fn is_long_url(trimmed: &str) -> bool {
    if trimmed.len() < 20 || trimmed.contains(char::is_whitespace) {
        return false;
    }
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    !rest.is_empty() && (rest.contains('.') || rest.contains('/'))
}

/// Classifies copied clipboard text locally with lightweight heuristics.
pub fn classify_clipboard_text(raw: &str) -> Option<ClipboardSuggestion> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let clamped: String = trimmed.chars().take(4000).collect();

    if is_valid_json_payload(trimmed) {
        return Some(ClipboardSuggestion {
            kind: ClipboardKind::Json,
            bubble_label: "Format JSON?",
            action_tag: "Format JSON",
            display_user_msg: format!("Format JSON: \"{}\"", compact_snippet(&clamped, 100)),
            prompt: format!(
                "Format and pretty-print the following JSON clearly, and briefly summarize its structure:\n\n```json\n{}\n```",
                clamped
            ),
        });
    }

    if is_error_or_stack_trace(trimmed) {
        return Some(ClipboardSuggestion {
            kind: ClipboardKind::ErrorTrace,
            bubble_label: "Explain this error?",
            action_tag: "Explain Error",
            display_user_msg: format!("Explain this error: \"{}\"", compact_snippet(&clamped, 100)),
            prompt: format!(
                "Explain this error or stack trace clearly, identify the likely root cause, and suggest how to fix it:\n\n{}",
                clamped
            ),
        });
    }

    if is_long_url(trimmed) {
        return Some(ClipboardSuggestion {
            kind: ClipboardKind::LongUrl,
            bubble_label: "Summarize link?",
            action_tag: "Summarize Link",
            display_user_msg: format!("Summarize link: {}", compact_snippet(&clamped, 100)),
            prompt: format!(
                "Summarize what this link is about and provide key context or takeaways from the URL:\n\n{}",
                clamped
            ),
        });
    }

    None
}

/// Event-driven Wayland clipboard watcher (`wl-paste --watch`).
/// Consumes 0% CPU while idle (blocks in kernel pipe read) and ignores empty text,
/// startup bursts, and duplicate copies before classifying locally.
pub fn start_clipboard_watcher<F>(on_suggestion: F)
where
    F: Fn(ClipboardSuggestion) + Send + 'static,
{
    thread::spawn(move || {
        let started_at = Instant::now();
        let mut last_clip: Option<String> = None;
        let mut consecutive_failures: u32 = 0;

        loop {
            let child_res = Command::new("wl-paste")
                .args([
                    "--no-newline",
                    "--watch",
                    "sh",
                    "-c",
                    "head -c 8192; printf '\\0'",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            let mut child = match child_res {
                Ok(c) => {
                    consecutive_failures = 0;
                    c
                }
                Err(_) => {
                    consecutive_failures += 1;
                    if consecutive_failures >= 5 {
                        return;
                    }
                    thread::sleep(Duration::from_secs(3));
                    continue;
                }
            };

            if let Some(stdout) = child.stdout.take() {
                let mut reader = BufReader::new(stdout);
                let mut buf: Vec<u8> = Vec::with_capacity(512);

                loop {
                    buf.clear();
                    match reader.read_until(b'\0', &mut buf) {
                        Ok(0) => break,
                        Ok(_) => {
                            if buf.last() == Some(&b'\0') {
                                buf.pop();
                            }
                            if buf.is_empty() {
                                continue;
                            }
                            let raw = String::from_utf8_lossy(&buf);
                            let trimmed = raw.trim();
                            if trimmed.is_empty() {
                                continue;
                            }

                            let candidate: String = trimmed.chars().take(4096).collect();

                            // Ignore initial clipboard emission fired on login/startup
                            if started_at.elapsed() < Duration::from_millis(1200) {
                                last_clip = Some(candidate);
                                continue;
                            }

                            // Ignore unchanged duplicates
                            if last_clip.as_deref() == Some(candidate.as_str()) {
                                continue;
                            }

                            last_clip = Some(candidate.clone());

                            if let Some(suggestion) = classify_clipboard_text(&candidate) {
                                on_suggestion(suggestion);
                            }
                        }
                        Err(_) => break,
                    }
                }
            }

            let _ = child.wait();
            thread::sleep(Duration::from_secs(2));
        }
    });
}
