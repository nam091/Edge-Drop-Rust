//! What counts as a copied link, and the page title a browser may copy with it.
//!
//! Pure string work: no network, no OS calls.

use std::sync::OnceLock;

use regex::Regex;

fn scheme_link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^(?:https?://|www\.)[^\s]+$").unwrap())
}

fn mailto_link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^mailto:[^\s@]+@[^\s@]+\.[^\s@]+$").unwrap())
}

fn tel_link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^tel:\+?[\d\s().-]{5,}$").unwrap())
}

fn bare_link() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^((?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+)([a-z]{2,24})(:\d{2,5})?([/?#][^\s]*)?$",
        )
        .unwrap()
    })
}

/// Real top-level domains a bare "example.com/page" may end in. Kept to common
/// ones so ordinary text ("Node.js", "e.g.", "v1.2") never becomes a link.
const TLDS: &[&str] = &[
    "com", "net", "org", "edu", "gov", "mil", "int", "info", "biz", "io", "co", "ai", "app", "dev",
    "me", "tv", "in", "uk", "us", "ca", "au", "de", "fr", "jp", "cn", "ru", "br", "it", "es", "nl",
    "se", "no", "fi", "dk", "pl", "ch", "at", "be", "ie", "nz", "za", "sg", "hk", "tw", "kr", "id",
    "my", "ph", "vn", "th", "tr", "ae", "sa", "il", "eg", "ng", "ke", "pk", "bd", "lk", "np", "mx",
    "ar", "cl", "pe", "eu", "asia", "xyz", "online", "site", "tech", "store", "shop", "blog",
    "news", "live", "link", "page", "cloud", "email", "so", "gg", "ly", "to", "fm", "sh", "md",
    "py", "rs", "cc", "ws", "one", "zip", "mov", "design", "studio", "art", "wiki", "top", "icu",
    "pro", "gl", "gd", "is",
];

/// TLDs that are also common file extensions ("notes.md", "logo.ai"): need a path to count.
const NEEDS_PATH: &[&str] = &[
    "md", "py", "rs", "sh", "pl", "cc", "zip", "mov", "ai", "so", "app", "is", "to", "gd",
];

/// True when the whole text is one link (scheme, www., mailto:, tel:, or a bare domain).
pub fn is_link_text(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.len() > 8192 {
        return false;
    }
    if scheme_link().is_match(t) || mailto_link().is_match(t) || tel_link().is_match(t) {
        return true;
    }
    let Some(caps) = bare_link().captures(t) else {
        return false;
    };
    let tld = caps
        .get(2)
        .map(|m| m.as_str().to_ascii_lowercase())
        .unwrap_or_default();
    if !TLDS.contains(&tld.as_str()) {
        return false;
    }
    let has_path = caps.get(4).is_some();
    !(NEEDS_PATH.contains(&tld.as_str()) && !has_path)
}

fn decode_entities(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)&(#x[0-9a-f]+|#\d+|[a-z]+);").unwrap());
    re.replace_all(s, |caps: &regex::Captures| {
        let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let name = caps
            .get(1)
            .map(|m| m.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(hex) = name.strip_prefix("#x") {
            if let Ok(code) = u32::from_str_radix(hex, 16) {
                if code > 0 && code < 0x11_0000 {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            }
            return whole.to_string();
        }
        if let Some(dec) = name.strip_prefix('#') {
            if let Ok(code) = dec.parse::<u32>() {
                if code > 0 && code < 0x11_0000 {
                    if let Some(ch) = char::from_u32(code) {
                        return ch.to_string();
                    }
                }
            }
            return whole.to_string();
        }
        match name.as_str() {
            "amp" => "&".to_string(),
            "lt" => "<".to_string(),
            "gt" => ">".to_string(),
            "quot" => "\"".to_string(),
            "apos" | "#39" => "'".to_string(),
            "nbsp" => " ".to_string(),
            _ => whole.to_string(),
        }
    })
    .into_owned()
}

fn same_link(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> String {
        let lower = s.trim().to_ascii_lowercase();
        let without_scheme = {
            // strip ^[a-z][a-z0-9+.-]*://
            if let Some(pos) = lower.find("://") {
                let scheme = &lower[..pos];
                let mut chars = scheme.chars();
                let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                    && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
                if valid {
                    lower[pos + 3..].to_string()
                } else {
                    lower.clone()
                }
            } else {
                lower.clone()
            }
        };
        let without_www = without_scheme
            .strip_prefix("www.")
            .map(|s| s.to_string())
            .unwrap_or(without_scheme);
        let trimmed = without_www.trim_end_matches('/');
        trimmed.to_string()
    }
    norm(a) == norm(b)
}

const TITLE_MAX: usize = 200;

/// The page title a browser put on the clipboard next to the link (Edge
/// "friendly links" and other apps copy `<a href="link">Page title</a>`).
/// Only an anchor pointing at this same link counts, and only text that isn't
/// itself a link.
pub fn link_title_from_html(html: Option<&str>, link: &str) -> Option<String> {
    let html = html?;
    if html.len() > 200_000 || link.is_empty() {
        return None;
    }
    static ANCHOR_RE: OnceLock<Regex> = OnceLock::new();
    let re = ANCHOR_RE.get_or_init(|| {
        Regex::new(r#"(?is)<a\b[^>]*?\bhref\s*=\s*(?:"([^"]*)"|'([^']*)')[^>]*>([\s\S]*?)</a\s*>"#)
            .unwrap()
    });
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"<[^>]*>").unwrap());
    static WS_RE: OnceLock<Regex> = OnceLock::new();
    let ws_re = WS_RE.get_or_init(|| Regex::new(r"\s+").unwrap());

    for (idx, caps) in re.captures_iter(html).enumerate() {
        if idx >= 50 {
            break;
        }
        let raw_href = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        let href = decode_entities(raw_href);
        if !same_link(&href, link) {
            continue;
        }
        let raw_text = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        let without_tags = tag_re.replace_all(raw_text, " ");
        let decoded = decode_entities(&without_tags);
        let text = ws_re.replace_all(&decoded, " ").trim().to_string();
        if text.is_empty() || same_link(&text, link) || is_link_text(&text) {
            continue;
        }
        let chars: Vec<char> = text.chars().collect();
        if chars.len() > TITLE_MAX {
            let cut: String = chars[..TITLE_MAX - 1].iter().collect();
            return Some(format!("{}…", cut.trim_end()));
        }
        return Some(text);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_links() {
        for yes in [
            "https://example.com",
            "http://localhost:3000",
            "www.example.com",
            "example.com",
            "example.com/page",
            "docs.example.dev/v2",
            "sub.domain.co.in/path?x=1",
            "mailto:a@b.com",
            "tel:+91 98765 43210",
            "notion.so/page",
            "claude.ai/chat",
            "github.io/x",
        ] {
            assert!(is_link_text(yes), "{yes} should be a link");
        }
    }

    #[test]
    fn rejects_ordinary_text() {
        for no in [
            "hello world",
            "Node.js",
            "e.g.",
            "v1.2.3",
            "3.14",
            "readme.md",
            "notes.md",
            "logo.ai",
            "script.sh",
            "archive.zip",
            "app.py",
            "Safari.app",
            "report.pdf",
            "a@b.com",
            "example.com is great",
            "https://a.com https://b.com",
            "example.c",
            "my.file.txt",
        ] {
            assert!(!is_link_text(no), "{no} should not be a link");
        }
    }

    #[test]
    fn reads_title_from_matching_anchor() {
        let link = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let html = format!(
            r#"<html><body><!--StartFragment--><a href="{link}">Rick Astley - Never Gonna Give You Up (Official Video)</a><!--EndFragment--></body></html>"#
        );
        assert_eq!(
            link_title_from_html(Some(&html), link).as_deref(),
            Some("Rick Astley - Never Gonna Give You Up (Official Video)")
        );
        assert_eq!(
            link_title_from_html(
                Some(r#"<a href="https://example.com/a?x=1&amp;y=2">Tom &amp; Jerry &#8211; <b>Episode</b> 1</a>"#),
                "example.com/a?x=1&y=2/"
            )
            .as_deref(),
            Some("Tom & Jerry – Episode 1")
        );
    }

    #[test]
    fn ignores_other_anchors_and_caps_length() {
        assert_eq!(
            link_title_from_html(
                Some(r#"<a href="https://other.com">Other</a>"#),
                "https://example.com"
            ),
            None
        );
        assert_eq!(
            link_title_from_html(
                Some(r#"<a href="https://example.com">https://example.com</a>"#),
                "https://example.com"
            ),
            None
        );
        assert_eq!(
            link_title_from_html(
                Some(r#"<a href="https://example.com">   </a>"#),
                "https://example.com"
            ),
            None
        );
        assert_eq!(link_title_from_html(None, "https://example.com"), None);
        let long = format!(r#"<a href="https://example.com">{}</a>"#, "x ".repeat(400));
        let title = link_title_from_html(Some(&long), "https://example.com").unwrap();
        assert!(title.chars().count() <= 200);
    }
}
