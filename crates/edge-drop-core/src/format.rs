//! Small display helpers for clipboard item previews.

use crate::i18n::t_args;
use crate::model::ImageSource;

/// Truncate long text for list previews.
pub fn preview_text(text: &str, max: usize) -> String {
    if text.is_empty() {
        return String::new();
    }
    let head: String = text.chars().take(max * 4).collect();
    let single: String = head.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = single.chars().count();
    if count <= max {
        return single;
    }
    let cut: String = single.chars().take(max.saturating_sub(1)).collect();
    format!("{cut}…")
}

/// One decimal in the language's own number style ("402.3", "402,3").
fn size_number(lang: &str, n: f64) -> String {
    let s = format!("{n:.1}");
    let comma_langs = [
        "de", "fr", "es", "it", "pt", "ru", "uk", "pl", "nl", "sv", "da", "fi", "no", "cs", "ro",
        "hu", "el", "tr", "vi", "id", "bn", "ar", "fa", "he",
    ];
    if comma_langs.contains(&lang) {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Human-readable byte size with the unit the language's File Explorer uses.
pub fn format_bytes(bytes: u64, lang: &str) -> String {
    if bytes < 1024 {
        return t_args(lang, "units.bytes", &[("n", &bytes.to_string())]);
    }
    if bytes < 1024 * 1024 {
        let n = size_number(lang, bytes as f64 / 1024.0);
        return t_args(lang, "units.kb", &[("n", &n)]);
    }
    let n = size_number(lang, bytes as f64 / (1024.0 * 1024.0));
    t_args(lang, "units.mb", &[("n", &n)])
}

/// Convert unix milliseconds to (year, month 1-12, day, hour, minute, second) in UTC.
pub fn civil_from_ms(ts_ms: i64) -> (i64, u32, u32, u32, u32, u32) {
    let secs = ts_ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = (rem / 3600) as u32;
    let minute = ((rem % 3600) / 60) as u32;
    let second = (rem % 60) as u32;
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32, hour, minute, second)
}

fn month_short(month: u32, lang: &str) -> &'static str {
    let vi = lang == "vi";
    match month {
        1 => {
            if vi {
                "Thg 1"
            } else {
                "Jan"
            }
        }
        2 => {
            if vi {
                "Thg 2"
            } else {
                "Feb"
            }
        }
        3 => {
            if vi {
                "Thg 3"
            } else {
                "Mar"
            }
        }
        4 => {
            if vi {
                "Thg 4"
            } else {
                "Apr"
            }
        }
        5 => {
            if vi {
                "Thg 5"
            } else {
                "May"
            }
        }
        6 => {
            if vi {
                "Thg 6"
            } else {
                "Jun"
            }
        }
        7 => {
            if vi {
                "Thg 7"
            } else {
                "Jul"
            }
        }
        8 => {
            if vi {
                "Thg 8"
            } else {
                "Aug"
            }
        }
        9 => {
            if vi {
                "Thg 9"
            } else {
                "Sep"
            }
        }
        10 => {
            if vi {
                "Thg 10"
            } else {
                "Oct"
            }
        }
        11 => {
            if vi {
                "Thg 11"
            } else {
                "Nov"
            }
        }
        _ => {
            if vi {
                "Thg 12"
            } else {
                "Dec"
            }
        }
    }
}

/// Relative time such as "just now", "3m ago", or a short date for older items.
pub fn relative_time(ts_ms: i64, now_ms: i64, lang: &str) -> String {
    let diff = now_ms - ts_ms;
    let s = ((diff as f64) / 1000.0).round().max(0.0) as i64;
    if s < 5 {
        return crate::i18n::t(lang, "item.justNow");
    }
    let ago = crate::i18n::t(lang, "item.ago");
    if s < 60 {
        return format!("{s}s {ago}").trim().to_string();
    }
    let m = ((s as f64) / 60.0).round() as i64;
    if m < 60 {
        return format!("{m}m {ago}").trim().to_string();
    }
    let h = ((m as f64) / 60.0).round() as i64;
    if h < 24 {
        return format!("{h}h {ago}").trim().to_string();
    }
    let d = ((h as f64) / 24.0).round() as i64;
    if d < 7 {
        return format!("{d}d {ago}").trim().to_string();
    }
    let (y, mo, day, _, _, _) = civil_from_ms(ts_ms);
    format!("{y:04}-{mo:02}-{day:02}")
}

/// Pull a filename out of a path, cross-platform.
pub fn basename(p: &str) -> String {
    let norm = p.replace('\\', "/");
    norm.split('/')
        .rfind(|s| !s.is_empty())
        .unwrap_or(p)
        .to_string()
}

fn is_internal_image_name(name: &str, path: &str) -> bool {
    let bytes = name.as_bytes();
    let hash_like = {
        // ^[a-z0-9]{6,12}-[a-z0-9]{6,12}\.[a-z0-9]+$
        let mut parts = name.splitn(2, '.');
        let stem = parts.next().unwrap_or("");
        let ext = parts.next().unwrap_or("");
        if let Some((a, b)) = stem.split_once('-') {
            (6..=12).contains(&a.len())
                && (6..=12).contains(&b.len())
                && a.bytes().all(|c| c.is_ascii_alphanumeric())
                && b.bytes().all(|c| c.is_ascii_alphanumeric())
                && !ext.is_empty()
                && ext.bytes().all(|c| c.is_ascii_alphanumeric())
        } else {
            false
        }
    };
    let _ = bytes;
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    hash_like
        || lower.contains("edge-drop/images")
        || lower.contains("edge-drop/temp")
        || lower.contains("edge-drop-rust/images")
        || lower.contains("edge-drop-rust/temp")
}

/// Formats an internal image path into a display title ("Screenshot Mar 5, 14:02").
pub fn format_image_display_name(
    path: &str,
    captured_at: Option<i64>,
    source: Option<ImageSource>,
    original_name: Option<&str>,
    lang: &str,
) -> String {
    if let Some(name) = original_name {
        if !name.trim().is_empty() {
            return name.trim().to_string();
        }
    }
    let name = basename(path);
    if is_internal_image_name(&name, path) {
        let label = match source {
            Some(ImageSource::Image) => crate::i18n::t(lang, "item.imageItem"),
            _ => crate::i18n::t(lang, "item.screenshot"),
        };
        if let Some(ts) = captured_at {
            let (_, mo, day, hour, minute, _) = civil_from_ms(ts);
            let date = format!("{} {day}", month_short(mo, lang));
            let time = format!("{hour}:{minute:02}");
            return t_args(
                lang,
                "item.imageNameAt",
                &[("label", &label), ("date", &date), ("time", &time)],
            );
        }
        return label;
    }
    name
}

/// Is this a path to an image (by extension)?
pub fn is_image_path(p: &str) -> bool {
    crate::file_kind::is_image_path(p)
}

/// A compact local timestamp for file names: `20261230-153045`.
pub fn file_stamp(ts_ms: i64) -> String {
    let (y, mo, d, h, mi, s) = civil_from_ms(ts_ms);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_are_single_line_and_capped() {
        assert_eq!(
            preview_text("  hello   world \n again ", 160),
            "hello world again"
        );
        let long = "word ".repeat(100);
        let out = preview_text(&long, 20);
        assert!(out.chars().count() <= 20);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn formats_bytes() {
        assert_eq!(format_bytes(512, "en"), "512 B");
        assert_eq!(format_bytes(1024 * 402 + 300, "en"), "402.3 KB");
        assert_eq!(format_bytes(2 * 1024 * 1024, "en"), "2.0 MB");
        assert_eq!(format_bytes(1024 * 402 + 300, "de"), "402,3 KB");
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_ms(0), (1970, 1, 1, 0, 0, 0));
        // 2026-12-30T17:10:05Z = 1798641005 s
        assert_eq!(civil_from_ms(1798650605000), (2026, 12, 30, 17, 10, 5));
    }

    #[test]
    fn relative_times() {
        let now = 1798650605000;
        assert_eq!(relative_time(now - 1000, now, "en"), "just now");
        assert_eq!(relative_time(now - 30_000, now, "en"), "30s ago");
        assert_eq!(relative_time(now - 180_000, now, "en"), "3m ago");
        assert_eq!(relative_time(now - 7_200_000, now, "en"), "2h ago");
        assert_eq!(relative_time(now - 86_400_000 * 2, now, "en"), "2d ago");
        assert_eq!(
            relative_time(now - 86_400_000 * 30, now, "en"),
            "2026-11-30"
        );
    }

    #[test]
    fn image_display_names() {
        let name = format_image_display_name(
            "C:\\Users\\me\\AppData\\edge-drop\\images\\abc123def-xyz987uvw.png",
            Some(1798650605000),
            Some(ImageSource::Screenshot),
            None,
            "en",
        );
        assert_eq!(name, "Screenshot Dec 30, 17:10");
        assert_eq!(
            format_image_display_name("C:\\pics\\holiday.jpg", None, None, None, "en"),
            "holiday.jpg"
        );
        assert_eq!(
            format_image_display_name("C:\\x\\abc.png", None, None, Some("Logo.png"), "en"),
            "Logo.png"
        );
    }
}
