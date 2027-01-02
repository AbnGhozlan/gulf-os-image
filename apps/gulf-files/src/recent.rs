//! Virtual `Recent` view aggregating opened files, XBEL bookmarks, and recently
//! modified user files across standard places (deduplicated, newest-first).

use crate::fs_ops::decode_trash_path;
use crate::tags::home_dir;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_RECENT_LIMIT: usize = 60;
const MAX_STORED_ENTRIES: usize = 120;
const SCAN_DIRS: &[&str] = &["Downloads", "Documents", "Desktop", "Pictures", "Videos"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFileItem {
    pub path: PathBuf,
    pub name: String,
    pub parent_name: String,
    pub size: u64,
    pub timestamp_unix: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentStore {
    #[serde(default)]
    pub entries: Vec<RecentEntryRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RecentEntryRecord {
    pub path: String,
    pub timestamp_unix: u64,
}

pub fn default_recent_store_path() -> PathBuf {
    home_dir().join(".local/share/gulf-os/files-recent.json")
}

pub fn default_xbel_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("recently-used.xbel");
        }
    }
    home_dir().join(".local/share/recently-used.xbel")
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl RecentStore {
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<RecentStore>(&raw).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let Some(parent) = path.parent() else {
            return Err("Could not prepare recent history folder.".to_string());
        };
        fs::create_dir_all(parent)
            .map_err(|_| "Could not prepare recent history folder.".to_string())?;
        let json = serde_json::to_string_pretty(self)
            .map_err(|_| "Could not serialize recent history.".to_string())?;
        fs::write(path, format!("{}\n", json))
            .map_err(|_| "Could not save recent history.".to_string())
    }

    pub fn record(&mut self, path: &Path, timestamp_unix: u64) {
        let key = path.to_string_lossy().to_string();
        self.entries.retain(|e| e.path != key);
        self.entries.insert(
            0,
            RecentEntryRecord {
                path: key,
                timestamp_unix,
            },
        );
        self.entries.truncate(MAX_STORED_ENTRIES);
    }
}

pub fn record_opened_file(path: &Path) {
    if !path.is_file() {
        return;
    }
    let store_path = default_recent_store_path();
    let mut store = RecentStore::load_from(&store_path);
    store.record(path, now_unix_secs());
    let _ = store.save_to(&store_path);
}

// ── Pure-Rust ISO-8601 & XBEL Parsing ────────────────────────────────────────

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

pub fn parse_iso8601_unix(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.len() < 19 || !s.is_ascii() {
        return None;
    }
    let b = s.as_bytes();
    if b.get(4) != Some(&b'-')
        || b.get(7) != Some(&b'-')
        || !matches!(b.get(10), Some(b'T' | b' '))
        || b.get(13) != Some(&b':')
        || b.get(16) != Some(&b':')
    {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return None,
    };
    if day > max_day || hour > 23 || min > 59 || sec > 60 {
        return None;
    }

    let mut offset_secs = 0i64;
    let tail = s.get(19..).unwrap_or("");
    if let Some(pos) = tail.find(['+', '-']) {
        let sign = if tail.as_bytes().get(pos) == Some(&b'-') {
            -1i64
        } else {
            1i64
        };
        let tz = tail.get(pos + 1..).unwrap_or("");
        let mut tz_parts = tz.split(':');
        if let (Some(h_part), Some(m_part)) = (tz_parts.next(), tz_parts.next()) {
            if let (Ok(th), Ok(tm)) = (h_part.parse::<i64>(), m_part.parse::<i64>()) {
                offset_secs = sign * (th * 3600 + tm * 60);
            }
        } else if tz.len() == 4 {
            if let (Some(h_str), Some(m_str)) = (tz.get(0..2), tz.get(2..4)) {
                if let (Ok(th), Ok(tm)) = (h_str.parse::<i64>(), m_str.parse::<i64>()) {
                    offset_secs = sign * (th * 3600 + tm * 60);
                }
            }
        }
    }

    let days = days_from_civil(year, month, day);
    let total = days * 86_400 + hour * 3600 + min * 60 + sec - offset_secs;
    u64::try_from(total).ok()
}

fn extract_xml_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let needle = format!("{}=\"", attr);
    let start = tag.find(&needle)?.checked_add(needle.len())?;
    let rest = tag.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end)
}

/// Parses `<bookmark href="file://..." modified="..." visited="..." added="...">` entries from XBEL XML.
pub fn parse_xbel_bookmarks(xml: &str) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(slice) = xml.get(cursor..) {
        let Some(rel) = slice.find("<bookmark ") else {
            break;
        };
        let tag_start = cursor + rel;
        let Some(after_start) = xml.get(tag_start..) else {
            break;
        };
        let Some(tag_end_rel) = after_start.find('>') else {
            break;
        };
        let Some(tag) = xml.get(tag_start..tag_start + tag_end_rel + 1) else {
            break;
        };
        cursor = tag_start + tag_end_rel + 1;

        let Some(href) = extract_xml_attr(tag, "href") else {
            continue;
        };
        let Some(stripped) = href.strip_prefix("file://") else {
            continue;
        };
        let decoded = decode_trash_path(stripped);
        let ts = extract_xml_attr(tag, "visited")
            .and_then(parse_iso8601_unix)
            .into_iter()
            .chain(extract_xml_attr(tag, "modified").and_then(parse_iso8601_unix))
            .chain(extract_xml_attr(tag, "added").and_then(parse_iso8601_unix))
            .max()
            .unwrap_or(0);
        out.push((PathBuf::from(decoded), ts));
    }
    out
}

// ── Relative Timestamp Formatting ────────────────────────────────────────────

/// Deterministic relative time formatter using UTC day boundaries (unit-test friendly).
pub fn format_relative_time(ts_unix: u64, now_unix: u64) -> String {
    if ts_unix == 0 {
        return "—".to_string();
    }
    if ts_unix >= now_unix {
        return "Just now".to_string();
    }
    let delta = now_unix - ts_unix;
    if delta < 60 {
        return "Just now".to_string();
    }
    if delta < 3600 {
        return format!("{}m ago", delta / 60);
    }

    let ts_day = (ts_unix / 86_400) as i64;
    let now_day = (now_unix / 86_400) as i64;
    if ts_day == now_day {
        return "Today".to_string();
    }
    if now_day - ts_day == 1 {
        return "Yesterday".to_string();
    }
    let days_ago = now_day - ts_day;
    if days_ago < 7 {
        return format!("{}d ago", days_ago);
    }
    let (y, m, d) = civil_from_days(ts_day);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

// ── Aggregation & Deduplication ──────────────────────────────────────────────

fn consider_candidate(map: &mut HashMap<PathBuf, u64>, path: PathBuf, ts_unix: u64) {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if name.starts_with('.') {
        return;
    }
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let best_ts = ts_unix.max(mtime);
    let entry = map.entry(path).or_insert(best_ts);
    if best_ts > *entry {
        *entry = best_ts;
    }
}

fn scan_dir_shallow(dir: &Path, depth: u8, map: &mut HashMap<PathBuf, u64>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let slot = map.entry(path).or_insert(mtime);
            if mtime > *slot {
                *slot = mtime;
            }
        } else if meta.is_dir() && depth > 0 {
            scan_dir_shallow(&path, depth - 1, map);
        }
    }
}

pub fn collect_recent_entries(
    home: &Path,
    xbel_path: &Path,
    store_path: &Path,
    max_items: usize,
) -> Vec<RecentFileItem> {
    let mut candidates: HashMap<PathBuf, u64> = HashMap::new();

    // 1. Files opened via Gulf Files.
    let store = RecentStore::load_from(store_path);
    for rec in store.entries {
        consider_candidate(&mut candidates, PathBuf::from(rec.path), rec.timestamp_unix);
    }

    // 2. Standard FreeDesktop recently-used.xbel (if present).
    if let Ok(xml) = fs::read_to_string(xbel_path) {
        for (path, ts) in parse_xbel_bookmarks(&xml) {
            consider_candidate(&mut candidates, path, ts);
        }
    }

    // 3. Recently modified files in standard user folders (top-level + 1 level deep).
    for folder in SCAN_DIRS {
        let dir = home.join(folder);
        if dir.is_dir() {
            scan_dir_shallow(&dir, 1, &mut candidates);
        }
    }

    let mut items = Vec::with_capacity(candidates.len());
    for (path, timestamp_unix) in candidates {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let parent_name = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("Home")
            .to_string();
        items.push(RecentFileItem {
            name: name.to_string(),
            parent_name,
            size: meta.len(),
            timestamp_unix,
            modified: if timestamp_unix > 0 {
                Some(UNIX_EPOCH + std::time::Duration::from_secs(timestamp_unix))
            } else {
                meta.modified().ok()
            },
            path,
        });
    }

    items.sort_by(|a, b| {
        b.timestamp_unix
            .cmp(&a.timestamp_unix)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items.truncate(max_items);
    items
}

pub fn collect_default_recent_entries() -> Vec<RecentFileItem> {
    collect_recent_entries(
        &home_dir(),
        &default_xbel_path(),
        &default_recent_store_path(),
        DEFAULT_RECENT_LIMIT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(prefix: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("gulf-files-recent-{}-{}", prefix, nonce));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn formats_relative_time_labels() {
        // 2027-01-02T18:00:00Z
        let now = parse_iso8601_unix("2027-01-02T18:00:00Z").expect("now");
        assert_eq!(format_relative_time(now - 20, now), "Just now");
        assert_eq!(format_relative_time(now + 10, now), "Just now");
        assert_eq!(format_relative_time(now - 300, now), "5m ago");
        assert_eq!(format_relative_time(now - 4 * 3600, now), "Today");
        assert_eq!(format_relative_time(now - 26 * 3600, now), "Yesterday");
        assert_eq!(format_relative_time(now - 3 * 86_400, now), "3d ago");
        assert_eq!(
            format_relative_time(now - 20 * 86_400, now),
            "2026-12-13"
        );
        assert_eq!(format_relative_time(0, now), "—");
    }

    #[test]
    fn parses_xbel_bookmarks_with_percent_encoding() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///home/user/Downloads/My%20Report.pdf" added="2027-01-02T10:00:00Z" modified="2027-01-02T12:30:00Z" visited="2027-01-02T13:00:00Z"/>
  <bookmark href="http://example.com/skip" modified="2027-01-02T12:00:00Z"/>
  <bookmark href="file:///home/user/Documents/%D8%AA%D9%82%D8%B1%D9%8A%D8%B1.txt" modified="2027-01-01T08:00:00+02:00"/>
</xbel>"#;
        let parsed = parse_xbel_bookmarks(xml);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, PathBuf::from("/home/user/Downloads/My Report.pdf"));
        assert_eq!(parsed[0].1, parse_iso8601_unix("2027-01-02T13:00:00Z").unwrap());
        assert_eq!(parsed[1].0, PathBuf::from("/home/user/Documents/تقرير.txt"));
        assert_eq!(parsed[1].1, parse_iso8601_unix("2027-01-01T06:00:00Z").unwrap());
        // Non-ASCII malformed timestamps must never panic on UTF-8 char boundaries.
        assert_eq!(parse_iso8601_unix("٠٠٠٠-01-01T00:00:00Z"), None);
        assert_eq!(parse_iso8601_unix("2027-01-01T00:00:00+٠٠٠٠"), None);
    }

    #[test]
    fn collects_deduplicates_filters_and_caps_recent_entries() {
        let home = temp_dir("collect");
        let dl = home.join("Downloads");
        let docs = home.join("Documents");
        fs::create_dir_all(&dl).expect("dl");
        fs::create_dir_all(&docs).expect("docs");

        let f1 = dl.join("newest.pdf");
        let f2 = docs.join("older.txt");
        let hidden = dl.join(".secret.txt");
        fs::write(&f1, b"1").expect("f1");
        fs::write(&f2, b"2").expect("f2");
        fs::write(&hidden, b"h").expect("hidden");

        let store_path = home.join("files-recent.json");
        let mut store = RecentStore::default();
        store.record(&f1, 2_000_000_500);
        store.record(&f2, 2_000_000_100);
        store.record(&home.join("missing.pdf"), 2_000_000_999);
        store.save_to(&store_path).expect("save store");

        let xbel_path = home.join("recently-used.xbel");
        let xbel = format!(
            "<xbel><bookmark href=\"file://{}\" modified=\"2027-01-02T12:00:00Z\"/></xbel>",
            f1.display()
        );
        fs::write(&xbel_path, xbel).expect("write xbel");

        let items = collect_recent_entries(&home, &xbel_path, &store_path, 60);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "newest.pdf");
        assert_eq!(items[0].parent_name, "Downloads");
        assert_eq!(items[1].name, "older.txt");
        assert_eq!(items[1].parent_name, "Documents");

        // Verify cap works.
        for i in 0..65 {
            fs::write(dl.join(format!("item-{:02}.txt", i)), b"x").expect("seed item");
        }
        let capped = collect_recent_entries(&home, &xbel_path, &store_path, 60);
        assert_eq!(capped.len(), 60);

        let _ = fs::remove_dir_all(&home);
    }
}
