//! Link cards, worked out offline from the link text alone (no network).
//!
//! What a card shows: the site's name and what kind of page it is ("GitHub ·
//! Issue"), a title when the link tells one (a repo, an article slug, a search,
//! a place), and the link itself, readable (decoded, international domains in
//! their own script). Everything is string work: exact host matching against a
//! directory of known sites, page-type rules for common platforms, and for any
//! other site a scored pick of the path part that reads like a title.

use std::sync::OnceLock;

use regex::Regex;
use url::Url;

use crate::model::UrlPreviewInfo;
use crate::url_preview_data::{BRAND_DIRECTORY, HOSTED_PLATFORMS, MULTI_PART_TLDS, SHORTENERS};

fn rx(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid built-in regex"))
}

/// Safe percent-decoding that never throws on truncated sequences.
pub fn safe_decode_uri_component(value: &str) -> String {
    match percent_encoding::percent_decode_str(value).decode_utf8() {
        Ok(decoded) => decoded.into_owned(),
        Err(_) => value.to_string(),
    }
}

/// Decodes each %XX run it can, leaving broken ones as written.
fn decode_loose(value: &str) -> String {
    if !value.contains('%') {
        return value.to_string();
    }
    let whole = safe_decode_uri_component(value);
    if whole != value {
        return whole;
    }
    static RUN: OnceLock<Regex> = OnceLock::new();
    let re = rx(&RUN, r"(?i)(%[0-9a-f]{2})+");
    re.replace_all(value, |caps: &regex::Captures| {
        let run = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        safe_decode_uri_component(run)
    })
    .into_owned()
}

/// Punctuation that was copied around a link, not part of it.
pub fn trim_link_text(raw: &str) -> String {
    let mut t = raw.trim().to_string();
    static LEADING: OnceLock<Regex> = OnceLock::new();
    let leading = rx(&LEADING, r#"^[<"'(\[]+"#);
    if let Some(m) = leading.find(&t) {
        let rest_starts_alpha = t[m.end()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
        if rest_starts_alpha {
            let matched = m.as_str();
            let keep: String = if matched.contains('(') || matched.contains('[') {
                matched
                    .chars()
                    .filter(|c| !matches!(c, '(' | '[' | '<' | '"' | '\''))
                    .collect()
            } else {
                String::new()
            };
            t.replace_range(m.range(), &keep);
        }
    }
    for _ in 0..8 {
        let Some(last) = t.chars().last() else {
            break;
        };
        if ".,;:!?'\">".contains(last) && t.chars().count() > 1 {
            t.pop();
            continue;
        }
        let open_char = match last {
            ')' => Some('('),
            ']' => Some('['),
            '}' => Some('{'),
            _ => None,
        };
        if let Some(open_char) = open_char {
            let open = t.chars().filter(|c| *c == open_char).count();
            let close = t.chars().filter(|c| *c == last).count();
            if close > open {
                t.pop();
                continue;
            }
        }
        break;
    }
    t
}

/// A copied link as something the browser can open: adds `https://` when
/// missing and drops stray punctuation around it.
pub fn external_href(text: &str) -> String {
    let t = trim_link_text(text);
    static SCHEME: OnceLock<Regex> = OnceLock::new();
    let scheme = rx(&SCHEME, r"(?i)^[a-z][a-z0-9+.-]*:");
    if scheme.is_match(&t) {
        t
    } else {
        format!("https://{t}")
    }
}

fn is_tracking_param(key: &str) -> bool {
    const TRACKING_PARAMS: &[&str] = &[
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "utm_id",
        "fbclid",
        "gclid",
        "dclid",
        "msclkid",
        "twclid",
        "gbraid",
        "wbraid",
        "ttclid",
        "li_fat_id",
        "epik",
        "srsltid",
        "ref",
        "ref_src",
        "ref_url",
        "source",
        "si",
        "igshid",
        "igsh",
        "feature",
        "trk",
        "trkid",
        "pp",
        "_hsenc",
        "_hsmi",
        "mc_cid",
        "mc_eid",
        "yclid",
        "zanpid",
        "sc_cid",
        "cmpid",
        "icid",
        "ncid",
        "mkt_tok",
        "spreportid",
        "__twitter_impression",
        "vero_id",
        "vero_conv",
        "oly_anon_id",
        "oly_enc_id",
        "rb_clickid",
        "s_cid",
        "share_id",
    ];
    const PREFIXES: &[&str] = &["utm_", "ga_", "mc_", "hs_", "pk_", "mtm_"];
    let k = key.to_ascii_lowercase();
    TRACKING_PARAMS.contains(&k.as_str()) || PREFIXES.iter().any(|p| k.starts_with(p))
}

/// The link with only its tracking parameters removed.
pub fn strip_tracking(raw_url: &str) -> String {
    let raw = raw_url.trim();
    static HTTP: OnceLock<Regex> = OnceLock::new();
    let http = rx(&HTTP, r"(?i)^https?://");
    let Some(q) = raw.find('?') else {
        return raw.to_string();
    };
    if !http.is_match(raw) {
        return raw.to_string();
    }
    let hash_at = raw[q..].find('#').map(|i| q + i);
    let head = &raw[..q];
    let query = &raw[q + 1..hash_at.unwrap_or(raw.len())];
    let hash = hash_at.map(|i| &raw[i..]).unwrap_or("");
    let parts: Vec<&str> = query.split('&').filter(|p| !p.is_empty()).collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| {
            let name = part.split('=').next().unwrap_or(part);
            let key = percent_encoding::percent_decode_str(&name.replace('+', " "))
                .decode_utf8_lossy()
                .to_string();
            !is_tracking_param(&key)
        })
        .collect();
    if kept.len() == parts.len() {
        return raw.to_string();
    }
    format!(
        "{}{}{}",
        head,
        if kept.is_empty() {
            String::new()
        } else {
            format!("?{}", kept.join("&"))
        },
        hash
    )
}

fn query_param(u: &Url, key: &str) -> Option<String> {
    u.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// The real link inside a redirect wrapper (Google, Facebook, Outlook, …).
pub fn unwrap_redirect(raw_url: &str) -> Option<String> {
    let Ok(u) = Url::parse(raw_url) else {
        return None;
    };
    let host = u
        .host_str()
        .unwrap_or("")
        .to_ascii_lowercase()
        .trim_start_matches("www.")
        .to_string();
    let path = u.path().to_string();
    let p = |k: &str| query_param(&u, k);
    let google_host = host == "google.com" || {
        static G: OnceLock<Regex> = OnceLock::new();
        rx(&G, r"^google\.[a-z.]+$").is_match(&host)
    };
    let target: Option<String> = if google_host && path == "/url" {
        p("q").filter(|s| !s.is_empty()).or_else(|| p("url"))
    } else if (matches!(
        host.as_str(),
        "l.facebook.com" | "lm.facebook.com" | "l.messenger.com"
    ) && path.starts_with("/l.php"))
        || host == "l.instagram.com"
    {
        p("u")
    } else if host == "youtube.com" && path == "/redirect" {
        p("q")
    } else if host.ends_with("safelinks.protection.outlook.com")
        || (host == "linkedin.com" && path.starts_with("/redir/redirect"))
        || host == "out.reddit.com"
    {
        p("url")
    } else if host == "t.umblr.com" && path.starts_with("/redirect") {
        p("z")
    } else if host == "steamcommunity.com" && path.starts_with("/linkfilter") {
        p("url").or_else(|| p("u"))
    } else if host == "duckduckgo.com" && path.starts_with("/l/") {
        p("uddg")
    } else if host == "href.li" {
        u.query().filter(|q| !q.is_empty()).map(|q| q.to_string())
    } else if host == "slack-redir.net" && path.starts_with("/link") {
        p("url")
    } else {
        None
    };
    let target = target?;
    static HTTP: OnceLock<Regex> = OnceLock::new();
    if !rx(&HTTP, r"(?i)^https?://").is_match(&target) {
        return None;
    }
    Some(target)
}

/// The link to copy as "clean": the real destination, tracking removed, stray
/// punctuation dropped.
pub fn clean_link(raw_url: &str) -> String {
    let mut t = trim_link_text(raw_url);
    static SCHEME: OnceLock<Regex> = OnceLock::new();
    let scheme = rx(&SCHEME, r"(?i)^[a-z][a-z0-9+.-]*:");
    for _ in 0..3 {
        let candidate = if scheme.is_match(&t) {
            t.clone()
        } else {
            format!("https://{t}")
        };
        match unwrap_redirect(&candidate) {
            Some(inner) => t = inner,
            None => break,
        }
    }
    strip_tracking(&t)
}

const ACRONYMS: &[&str] = &[
    "AI", "API", "UI", "UX", "SDK", "CLI", "URL", "URI", "CSS", "HTML", "JS", "TS", "SQL", "DB",
    "AWS", "GCP", "OS", "ID", "IP", "VR", "AR", "MR", "ML", "LLM", "PR", "FAQ", "PDF", "CSV",
    "JSON", "YAML", "XML", "SVG", "PNG", "JPG", "GIF", "BBC", "CNN", "WSJ", "IMDB", "NPM", "PYPI",
    "USA", "UK", "EU", "GB", "TB", "MB", "KB", "HD", "UHD", "TV", "PC", "USB", "SSD", "GPU", "CPU",
    "RAM", "IOS", "NFT", "CEO", "GPT",
];

const CASED_WORDS: &[(&str, &str)] = &[
    ("iphone", "iPhone"),
    ("ipad", "iPad"),
    ("ipod", "iPod"),
    ("imac", "iMac"),
    ("macbook", "MacBook"),
    ("airpods", "AirPods"),
    ("ios", "iOS"),
    ("macos", "macOS"),
    ("ipados", "iPadOS"),
    ("watchos", "watchOS"),
    ("icloud", "iCloud"),
    ("itunes", "iTunes"),
    ("youtube", "YouTube"),
    ("github", "GitHub"),
    ("gitlab", "GitLab"),
    ("javascript", "JavaScript"),
    ("typescript", "TypeScript"),
    ("nodejs", "Node.js"),
    ("linkedin", "LinkedIn"),
    ("paypal", "PayPal"),
    ("whatsapp", "WhatsApp"),
    ("tiktok", "TikTok"),
    ("chatgpt", "ChatGPT"),
    ("openai", "OpenAI"),
    ("wifi", "Wi-Fi"),
    ("ebay", "eBay"),
    ("playstation", "PlayStation"),
    ("xbox", "Xbox"),
    ("oneplus", "OnePlus"),
    ("powerpoint", "PowerPoint"),
    ("onedrive", "OneDrive"),
    ("sharepoint", "SharePoint"),
    ("wordpress", "WordPress"),
    ("mongodb", "MongoDB"),
    ("postgresql", "PostgreSQL"),
    ("mysql", "MySQL"),
    ("graphql", "GraphQL"),
    ("webassembly", "WebAssembly"),
    ("devops", "DevOps"),
    ("faq", "FAQ"),
    ("faqs", "FAQs"),
];

const SMALL_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "in", "on", "at", "to", "for", "by", "with", "vs",
    "via", "as", "from", "into",
];

fn title_word(word: &str, first: bool) -> String {
    let upper = word.to_ascii_uppercase();
    if ACRONYMS.contains(&upper.as_str()) {
        return upper;
    }
    let lower = word.to_lowercase();
    if let Some((_, cased)) = CASED_WORDS.iter().find(|(k, _)| *k == lower) {
        return (*cased).to_string();
    }
    if lower == "i" {
        return "I".to_string();
    }
    if !first && SMALL_WORDS.contains(&lower.as_str()) {
        return lower;
    }
    if word != lower && word != upper {
        return word.to_string();
    }
    if word == upper && word.chars().any(|c| c.is_ascii_uppercase()) && word.chars().count() <= 4 {
        return word.to_string();
    }
    let mut chars = word.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str().to_lowercase()),
        None => String::new(),
    }
}

/// Humanizes raw domain slugs into properly formatted company / site names.
pub fn humanize_domain_name(raw_name: &str) -> String {
    if raw_name.is_empty() {
        return "Web Link".to_string();
    }
    static CAMEL: OnceLock<Regex> = OnceLock::new();
    let camel = rx(&CAMEL, r"([a-z0-9])([A-Z])");
    static SEP: OnceLock<Regex> = OnceLock::new();
    let sep = rx(&SEP, r"[-_.]+");
    let spaced = camel.replace_all(raw_name, "$1 $2");
    let spaced = sep.replace_all(&spaced, " ");
    let words: Vec<&str> = spaced
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return raw_name.to_string();
    }
    static NO_VOWELS: OnceLock<Regex> = OnceLock::new();
    let no_vowels = rx(&NO_VOWELS, r"(?i)^[a-z]{2,6}$");
    static HAS_VOWEL: OnceLock<Regex> = OnceLock::new();
    let has_vowel = rx(&HAS_VOWEL, r"(?i)[aeiouy]");
    words
        .iter()
        .map(|word| {
            let upper = word.to_ascii_uppercase();
            if ACRONYMS.contains(&upper.as_str()) {
                return upper;
            }
            if no_vowels.is_match(word) && !has_vowel.is_match(word) {
                return upper;
            }
            let mut chars = word.chars();
            match chars.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str().to_lowercase()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Humanizes URL path slugs into clean readable article / document titles.
pub fn humanize_slug(slug: &str) -> String {
    static SEP: OnceLock<Regex> = OnceLock::new();
    let sep = rx(&SEP, r"[-_+]+");
    static EXT: OnceLock<Regex> = OnceLock::new();
    let ext = rx(
        &EXT,
        r"(?i)\.(html?|php|aspx?|jsp|json|md|txt|cms|shtml|cfm)$",
    );
    let decoded = decode_loose(slug);
    let decoded = sep.replace_all(&decoded, " ");
    let decoded = ext.replace(&decoded, "");
    let decoded = decoded.trim();
    if decoded.is_empty() || decoded.chars().count() < 2 {
        return String::new();
    }
    static HEX: OnceLock<Regex> = OnceLock::new();
    let hex = rx(&HEX, r"(?i)^[0-9a-f]{8,}$");
    static NUM: OnceLock<Regex> = OnceLock::new();
    let num = rx(&NUM, r"^\d+$");
    if hex.is_match(decoded) || num.is_match(decoded) {
        return String::new();
    }
    decoded
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .enumerate()
        .map(|(i, w)| title_word(w, i == 0))
        .collect::<Vec<_>>()
        .join(" ")
}

const FILLER_SEGMENTS: &[&str] = &[
    "view",
    "edit",
    "index",
    "default",
    "home",
    "main",
    "p",
    "dp",
    "gp",
    "d",
    "s",
    "w",
    "r",
    "u",
    "c",
    "g",
    "e",
    "t",
    "a",
    "b",
    "l",
    "x",
    "product",
    "products",
    "item",
    "items",
    "itm",
    "article",
    "articles",
    "post",
    "posts",
    "page",
    "pages",
    "search",
    "amp",
    "m",
    "share",
    "shared",
    "embed",
    "watch",
    "file",
    "files",
    "folder",
    "folders",
    "open",
    "details",
    "detail",
    "show",
    "read",
    "story",
    "stories",
    "content",
    "contents",
    "entry",
    "category",
    "categories",
    "tag",
    "tags",
    "id",
    "preview",
    "download",
    "status",
    "comments",
    "thread",
    "topic",
    "articleshow",
    "photostory",
    "videoshow",
    "liveblog",
    "web",
    "www",
    "public",
    "static",
    "assets",
    "en",
    "us",
    "html",
    "php",
    "aspx",
    "redirect",
    "link",
    "out",
    "go",
    "click",
];

/// True for an ID, hash, version, locale or parameter blob rather than words.
fn is_id_like(seg: &str) -> bool {
    if seg.is_empty() {
        return true;
    }
    if seg.contains(['=', ';', '&']) {
        return true;
    }
    let checks = [
        (r"^\d+$", false),
        (r"(?i)^[0-9a-f]{8,}$", false),
        (r"(?i)^[0-9a-f]{8}-[0-9a-f]{4}-", false),
        (r"(?i)^v?\d+(\.\d+)+$", false),
        (r"(?i)^v\d+$", false),
        (r"(?i)^intl-[a-z]{2}$", false),
    ];
    for (pattern, _) in checks {
        let re = regex_cached(pattern);
        if re.is_match(seg) {
            return true;
        }
    }
    // en-us, intl-de: two-letter language with a region
    let re_locale = regex_cached(r"(?i)^[a-z]{2}([-_][a-z]{2,4})?$");
    if re_locale.is_match(seg) && seg.chars().count() <= 5 && seg.contains(['-', '_']) {
        return true;
    }
    // letters and digits run together with no separators: B09G9FPHY6, C1a2b3c4d5e
    if seg.chars().count() >= 6
        && seg.chars().any(|c| c.is_ascii_digit())
        && seg.chars().any(|c| c.is_ascii_alphabetic())
        && !seg.contains(['-', '_', '.', '~', '+', ' '])
    {
        return true;
    }
    false
}

/// Small cache for the few fixed patterns used by hot helpers.
fn regex_cached(pattern: &'static str) -> &'static Regex {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static Regex>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().expect("regex cache poisoned");
    if let Some(re) = guard.get(pattern) {
        return re;
    }
    let re: &'static Regex = Box::leak(Box::new(Regex::new(pattern).expect("valid regex")));
    guard.insert(pattern, re);
    re
}

/// Removes an ID glued to the end (or start) of a word slug.
fn strip_slug_id(seg: &str) -> String {
    static TAIL: OnceLock<Regex> = OnceLock::new();
    let tail = rx(
        &TAIL,
        r"(?i)[-_](?:[0-9a-f]{8,}|\d{5,}|[0-9a-z]*\d[0-9a-z]*\d[0-9a-z]{6,})$",
    );
    static HEAD: OnceLock<Regex> = OnceLock::new();
    let head = rx(&HEAD, r"^\d{4,}[-_]");
    let s = tail.replace(seg, "");
    if let Some(m) = head.find(&s) {
        if s[m.end()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        {
            return s[m.end()..].to_string();
        }
    }
    s.into_owned()
}

/// The path part that reads most like a title, from the end; "" when none does.
fn title_from_segments(segments: &[String]) -> String {
    static EXT: OnceLock<Regex> = OnceLock::new();
    let ext = rx(&EXT, r"(?i)\.(html?|php|aspx?|jsp|cms|shtml|cfm|asp)$");
    static HAS_LETTER: OnceLock<Regex> = OnceLock::new();
    let has_letter = rx(&HAS_LETTER, r"\p{L}");
    for raw in segments.iter().rev() {
        let decoded = decode_loose(raw);
        let seg = ext.replace(&decoded, "").into_owned();
        if is_id_like(&seg) {
            continue;
        }
        let seg = strip_slug_id(&seg);
        if is_id_like(&seg) || FILLER_SEGMENTS.contains(&seg.to_lowercase().as_str()) {
            continue;
        }
        if !has_letter.is_match(&seg) {
            continue;
        }
        let title = humanize_slug(&seg);
        if title.chars().count() >= 2 {
            return title;
        }
    }
    String::new()
}

const SEARCH_PARAMS: &[&str] = &[
    "q",
    "query",
    "search_query",
    "search",
    "k",
    "keywords",
    "keyword",
    "term",
    "text",
    "p",
    "wd",
    "searchTerm",
    "st",
];

fn search_query(u: &Url, keys: &[&str]) -> String {
    static HTTP: OnceLock<Regex> = OnceLock::new();
    let http = rx(&HTTP, r"(?i)^https?://");
    for key in keys {
        if let Some(v) = query_param(u, key) {
            let trimmed = v.split_whitespace().collect::<Vec<_>>().join(" ");
            if !trimmed.is_empty() && !http.is_match(&trimmed) {
                return trimmed;
            }
        }
    }
    String::new()
}

/// "dQw4w9WgXcQ&t=1m30s" → "1:30" (YouTube-style start times).
fn format_start(t: &str) -> String {
    if t.is_empty() {
        return String::new();
    }
    static START: OnceLock<Regex> = OnceLock::new();
    let re = rx(&START, r"^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s?)?$");
    let Some(caps) = re.captures(t.trim()) else {
        return String::new();
    };
    let h: i64 = caps
        .get(1)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    let m: i64 = caps
        .get(2)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    let s: i64 = caps
        .get(3)
        .map(|m| m.as_str().parse().unwrap_or(0))
        .unwrap_or(0);
    if caps.get(1).is_none() && caps.get(2).is_none() && caps.get(3).is_none() {
        return String::new();
    }
    let secs = h * 3600 + m * 60 + s;
    if secs == 0 {
        return String::new();
    }
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;
    if hh > 0 {
        format!("{hh}:{mm:02}:{ss:02}")
    } else {
        format!("{mm}:{ss:02}")
    }
}

/// "1234567890" → "123 456 7890" (meeting IDs as people read them).
fn group_digits(id: &str) -> String {
    let d: String = id.chars().filter(|c| c.is_ascii_digit()).collect();
    match d.len() {
        9 => format!("{} {} {}", &d[0..3], &d[3..6], &d[6..9]),
        10 => format!("{} {} {}", &d[0..3], &d[3..6], &d[6..10]),
        11 => format!("{} {} {}", &d[0..3], &d[3..7], &d[7..11]),
        _ => d,
    }
}

/* ------------------------- international domains ------------------------- */

fn punycode_decode(input: &str) -> Option<String> {
    const BASE: i64 = 36;
    const T_MIN: i64 = 1;
    const T_MAX: i64 = 26;
    const SKEW: i64 = 38;
    const DAMP: i64 = 700;
    let mut out: Vec<u32> = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let basic = input.rfind('-').map(|i| i as i64).unwrap_or(0);
    if basic > 0 {
        for c in chars.iter().take(basic as usize) {
            out.push(*c as u32);
        }
    }
    let mut n: i64 = 128;
    let mut i: i64 = 0;
    let mut bias: i64 = 72;
    let adapt = |mut delta: i64, num_points: i64, first: bool| -> i64 {
        delta = if first { delta / DAMP } else { delta >> 1 };
        delta += delta / num_points;
        let mut k = 0;
        while delta > ((BASE - T_MIN) * T_MAX) >> 1 {
            delta /= BASE - T_MIN;
            k += BASE;
        }
        k + (((BASE - T_MIN + 1) * delta) / (delta + SKEW))
    };
    let mut idx = if basic > 0 { basic + 1 } else { 0 } as usize;
    while idx < chars.len() {
        let old_i = i;
        let mut w: i64 = 1;
        let mut k = BASE;
        loop {
            if idx >= chars.len() {
                return None;
            }
            let c = chars[idx] as i64;
            idx += 1;
            let digit = if c - 48 < 10 {
                c - 22
            } else if c - 65 < 26 {
                c - 65
            } else if c - 97 < 26 {
                c - 97
            } else {
                BASE
            };
            if digit >= BASE {
                return None;
            }
            i += digit * w;
            let t = if k <= bias {
                T_MIN
            } else if k >= bias + T_MAX {
                T_MAX
            } else {
                k - bias
            };
            if digit < t {
                break;
            }
            w *= BASE - t;
            k += BASE;
        }
        let out_len = out.len() as i64 + 1;
        bias = adapt(i - old_i, out_len, old_i == 0);
        n += i / out_len;
        i %= out_len;
        if !(0..=0x10FFFF).contains(&n) {
            return None;
        }
        out.insert(i as usize, n as u32);
        i += 1;
    }
    out.into_iter().map(char::from_u32).collect()
}

const LATIN_LOOKALIKES: &str = "аеорсухіјӏԁѕԛԝһкмпвтгьзΑΒΕΖΗΙΚΜΝΟΡΤΥΧαβεικνορτυχοаАВЕКМНОРСТХѵѡԑɡ";

fn safe_to_show(label: &str) -> bool {
    let letters: Vec<char> = label.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return true;
    }
    let latin = letters.iter().filter(|c| c.is_ascii_alphabetic()).count();
    if latin > 0 && latin < letters.len() {
        return false;
    }
    if latin == 0 && letters.iter().all(|c| LATIN_LOOKALIKES.contains(*c)) {
        return false;
    }
    true
}

/// "xn--fsqu00a.xn--0zwm56d" → "例子.测试" for display; look-alike or
/// undecodable labels stay encoded.
pub fn host_to_unicode(host: &str) -> String {
    if !host.contains("xn--") {
        return host.to_string();
    }
    host.split('.')
        .map(|label| {
            if let Some(rest) = label.strip_prefix("xn--") {
                match punycode_decode(rest) {
                    Some(decoded) if safe_to_show(&decoded) => decoded,
                    _ => label.to_string(),
                }
            } else {
                label.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Resolves the eTLD+1 root domain taking multi-part TLDs into account.
pub fn extract_root_domain(hostname: &str) -> (String, String) {
    let parts: Vec<String> = hostname
        .to_ascii_lowercase()
        .split('.')
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string())
        .collect();
    if parts.len() <= 1 {
        return (hostname.to_string(), hostname.to_string());
    }
    if parts.len() >= 3 {
        let last_two = format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1]);
        if MULTI_PART_TLDS.contains(&last_two.as_str()) {
            let main = parts[parts.len() - 3].clone();
            return (format!("{main}.{last_two}"), main);
        }
    }
    if parts.len() >= 4 {
        let last_three = format!(
            "{}.{}.{}",
            parts[parts.len() - 3],
            parts[parts.len() - 2],
            parts[parts.len() - 1]
        );
        if MULTI_PART_TLDS.contains(&last_three.as_str()) {
            let main = parts[parts.len() - 4].clone();
            return (format!("{main}.{last_three}"), main);
        }
    }
    let main = parts[parts.len() - 2].clone();
    let tld = parts[parts.len() - 1].clone();
    (format!("{main}.{tld}"), main)
}

fn on_host(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn brand_for(host: &str) -> String {
    let mut h = host;
    while h.contains('.') {
        if let Some((_, name)) = BRAND_DIRECTORY.iter().find(|(k, _)| *k == h) {
            return (*name).to_string();
        }
        h = &h[h.find('.').unwrap() + 1..];
    }
    String::new()
}

fn is_private_ipv4(host: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = rx(
        &RE,
        r"^(10\.\d+\.\d+\.\d+|192\.168\.\d+\.\d+|172\.(1[6-9]|2\d|3[01])\.\d+\.\d+|169\.254\.\d+\.\d+)$",
    );
    re.is_match(host)
}

fn is_ip(host: &str) -> bool {
    static IPV4: OnceLock<Regex> = OnceLock::new();
    rx(&IPV4, r"^\d+\.\d+\.\d+\.\d+$").is_match(host) || host.contains(':')
}

fn google_host(host: &str) -> bool {
    host == "google.com" || {
        static G: OnceLock<Regex> = OnceLock::new();
        rx(&G, r"^google\.[a-z.]+$").is_match(host)
    }
}

struct Page {
    title: Option<String>,
    subtitle: Option<String>,
    service_name: Option<String>,
}

fn page(title: Option<String>, subtitle: Option<&str>) -> Option<Page> {
    Some(Page {
        title,
        subtitle: subtitle.map(|s| s.to_string()),
        service_name: None,
    })
}

fn page_service(service: &str, title: Option<String>, subtitle: Option<&str>) -> Option<Page> {
    Some(Page {
        title,
        subtitle: subtitle.map(|s| s.to_string()),
        service_name: Some(service.to_string()),
    })
}

fn non_empty(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Page-type rules for common platforms. `segs` are the raw path parts.
fn platform_page(host: &str, root_main: &str, u: &Url, segs: &[String]) -> Option<Page> {
    let seg = |i: usize| -> String { segs.get(i).map(|s| decode_loose(s)).unwrap_or_default() };
    let raw_seg = |i: usize| -> &str { segs.get(i).map(|s| s.as_str()).unwrap_or("") };
    let first = seg(0).to_lowercase();
    let q = |k: &str| query_param(u, k);
    let qs = |k: &str| query_param(u, k).filter(|s| !s.is_empty());

    // GitHub
    if host == "github.com" {
        const RESERVED: &[&str] = &[
            "settings",
            "features",
            "marketplace",
            "orgs",
            "topics",
            "explore",
            "notifications",
            "pulls",
            "issues",
            "sponsors",
            "about",
            "pricing",
            "login",
            "join",
            "new",
            "codespaces",
            "enterprise",
            "collections",
            "trending",
            "events",
            "search",
            "apps",
            "security",
            "customer-stories",
            "readme",
            "site",
            "team",
            "solutions",
            "resources",
            "contact",
            "organizations",
            "dashboard",
            "copilot",
            "premium-support",
        ];
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        if RESERVED.contains(&first.as_str()) {
            let title = non_empty(humanize_slug(&seg(segs.len().saturating_sub(1))))
                .or_else(|| non_empty(humanize_slug(&first)));
            return page(title, None);
        }
        if segs.len() >= 2 {
            let repo = format!("{}/{}", seg(0), strip_git_suffix(&seg(1)));
            let kind = seg(2);
            match kind.as_str() {
                "pull" if !raw_seg(3).is_empty() => {
                    return page(Some(format!("{repo} #{}", seg(3))), Some("Pull request"));
                }
                "issues" if !raw_seg(3).is_empty() => {
                    return page(Some(format!("{repo} #{}", seg(3))), Some("Issue"));
                }
                "issues" => return page(Some(repo), Some("Issues")),
                "pulls" => return page(Some(repo), Some("Pull requests")),
                "discussions" => {
                    let title = if !raw_seg(3).is_empty() {
                        format!("{repo} #{}", seg(3))
                    } else {
                        repo
                    };
                    return page(Some(title), Some("Discussion"));
                }
                "commit" | "commits" if !raw_seg(3).is_empty() => {
                    let short: String = seg(3).chars().take(7).collect();
                    return page(Some(format!("{repo} @ {short}")), Some("Commit"));
                }
                "blob" | "tree" if segs.len() >= 4 => {
                    let rest = if segs.len() > 4 {
                        segs[4..]
                            .iter()
                            .map(|s| decode_loose(s))
                            .collect::<Vec<_>>()
                            .join("/")
                    } else {
                        String::new()
                    };
                    let tail = if rest.is_empty() { seg(3) } else { rest };
                    return page(
                        Some(format!("{repo} · {tail}")),
                        Some(if kind == "blob" { "File" } else { "Folder" }),
                    );
                }
                "releases" => {
                    let sub = if !raw_seg(4).is_empty() {
                        format!("Release {}", seg(4))
                    } else {
                        "Releases".to_string()
                    };
                    return page(Some(repo), Some(&sub));
                }
                "actions" => return page(Some(repo), Some("Actions")),
                "wiki" => {
                    let title = if !raw_seg(3).is_empty() {
                        humanize_slug(&seg(3))
                    } else {
                        repo
                    };
                    return page(Some(title), Some("Wiki"));
                }
                _ => return page(Some(repo), Some("Repository")),
            }
        }
        if segs.len() == 1 {
            return page(Some(format!("@{}", seg(0))), Some("Profile"));
        }
        return None;
    }
    if host == "gist.github.com" && !segs.is_empty() {
        return page(Some(format!("@{}", seg(0))), Some("Gist"));
    }
    if host == "raw.githubusercontent.com" && segs.len() >= 2 {
        let rest = if segs.len() > 3 {
            segs[3..]
                .iter()
                .map(|s| decode_loose(s))
                .collect::<Vec<_>>()
                .join("/")
        } else {
            String::new()
        };
        let title = if rest.is_empty() {
            format!("{}/{}", seg(0), seg(1))
        } else {
            format!("{}/{} · {rest}", seg(0), seg(1))
        };
        return page(Some(title), Some("Raw file"));
    }
    if matches!(host, "gitlab.com" | "bitbucket.org" | "codeberg.org") {
        if segs.len() >= 2 {
            let repo = format!("{}/{}", seg(0), strip_git_suffix(&seg(1)));
            if let Some(mr) = segs
                .iter()
                .position(|s| s == "merge_requests" || s == "pull-requests" || s == "pulls")
            {
                let title = if !raw_seg(mr + 1).is_empty() {
                    format!("{repo} !{}", seg(mr + 1))
                } else {
                    repo
                };
                return page(
                    Some(title),
                    Some(if host == "gitlab.com" {
                        "Merge request"
                    } else {
                        "Pull request"
                    }),
                );
            }
            if let Some(is) = segs.iter().position(|s| s == "issues") {
                let title = if !raw_seg(is + 1).is_empty() {
                    format!("{repo} #{}", seg(is + 1))
                } else {
                    repo
                };
                return page(Some(title), Some("Issue"));
            }
            return page(Some(repo), Some("Repository"));
        }
        if segs.len() == 1 {
            return page(Some(format!("@{}", seg(0))), Some("Profile"));
        }
        return None;
    }

    // YouTube
    if on_host(host, "youtube.com") || host == "youtu.be" {
        let start = format_start(&q("t").or_else(|| q("start")).unwrap_or_default());
        let start_title = if start.is_empty() {
            None
        } else {
            Some(format!("Starts at {start}"))
        };
        if host == "youtu.be" && !raw_seg(0).is_empty() {
            return page(start_title, Some("Video"));
        }
        if first == "watch" && q("v").is_some_and(|v| !v.is_empty()) {
            let sub = if q("list").is_some_and(|l| !l.is_empty()) {
                "Playlist video"
            } else {
                "Video"
            };
            return page(start_title, Some(sub));
        }
        if first == "shorts" {
            return page(None, Some("Short"));
        }
        if first == "live" {
            return page(start_title, Some("Live"));
        }
        if first == "playlist" {
            return page(None, Some("Playlist"));
        }
        if first == "results" {
            return page(
                non_empty(search_query(u, &["search_query", "q"])),
                Some("Search"),
            );
        }
        if first.starts_with('@') {
            return page(Some(seg(0)), Some("Channel"));
        }
        if matches!(first.as_str(), "channel" | "c" | "user") {
            let title = if first == "channel" {
                None
            } else {
                non_empty(seg(1))
            };
            return page(title, Some("Channel"));
        }
        if matches!(first.as_str(), "embed" | "v") {
            return page(None, Some("Video"));
        }
        return None;
    }

    // Reddit
    if on_host(host, "reddit.com") {
        if first == "r" && raw_seg(2) == "comments" {
            let post = non_empty(humanize_slug(&seg(4)));
            return page(post, Some(&format!("r/{}", seg(1))));
        }
        if first == "r" && !raw_seg(1).is_empty() {
            let sub = if raw_seg(2) == "wiki" {
                "Wiki"
            } else {
                "Community"
            };
            return page(Some(format!("r/{}", seg(1))), Some(sub));
        }
        if matches!(first.as_str(), "u" | "user") && !raw_seg(1).is_empty() {
            return page(Some(format!("u/{}", seg(1))), Some("Profile"));
        }
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        return None;
    }

    // Wikipedia and friends
    if on_host(host, "wikipedia.org")
        || on_host(host, "wiktionary.org")
        || on_host(host, "wikimedia.org")
    {
        if first == "wiki" && !raw_seg(1).is_empty() {
            let name = decode_loose(&segs[1..].join("/")).replace('_', " ");
            static SPECIAL_SEARCH: OnceLock<Regex> = OnceLock::new();
            if rx(&SPECIAL_SEARCH, r"(?i)^Special:Search").is_match(&name) {
                return page(non_empty(search_query(u, &["search", "q"])), Some("Search"));
            }
            let section = u
                .fragment()
                .map(|f| decode_loose(f).replace('_', " "))
                .unwrap_or_default();
            let title = if section.is_empty() {
                name
            } else {
                format!("{name} § {section}")
            };
            return page(Some(title), Some("Article"));
        }
        if first == "w" && qs("search").is_some() {
            return page(qs("search"), Some("Search"));
        }
        return None;
    }

    // Spotify / Apple Music / SoundCloud
    if on_host(host, "spotify.com") {
        let parts: Vec<String> = if first.starts_with("intl-") {
            segs[1..].iter().map(|s| decode_loose(s)).collect()
        } else {
            segs.iter().map(|s| decode_loose(s)).collect()
        };
        let kind = parts.first().map(|s| s.to_lowercase()).unwrap_or_default();
        let sub = match kind.as_str() {
            "track" => Some("Track"),
            "album" => Some("Album"),
            "playlist" => Some("Playlist"),
            "artist" => Some("Artist"),
            "episode" => Some("Episode"),
            "show" => Some("Podcast"),
            "user" => Some("Profile"),
            "search" => Some("Search"),
            _ => None,
        };
        if let Some(sub) = sub {
            let title = if kind == "search" {
                parts.get(1).cloned()
            } else {
                None
            };
            return page(title, Some(sub));
        }
        return None;
    }
    if matches!(
        host,
        "music.apple.com" | "podcasts.apple.com" | "apps.apple.com"
    ) {
        let kinds = [
            ("album", "Album"),
            ("playlist", "Playlist"),
            ("song", "Song"),
            ("artist", "Artist"),
            ("podcast", "Podcast"),
            ("app", "App"),
        ];
        if let Some((idx, (_, label))) = segs.iter().enumerate().find_map(|(i, s)| {
            let l = s.to_lowercase();
            kinds.iter().find(|(k, _)| *k == l).map(|k| (i, *k))
        }) {
            let name = non_empty(humanize_slug(&seg(idx + 1)));
            return page(name, Some(label));
        }
        return None;
    }
    if host == "soundcloud.com" && !segs.is_empty() {
        if segs.len() >= 2 && raw_seg(1) != "sets" {
            return page(non_empty(humanize_slug(&seg(1))), Some("Track"));
        }
        if raw_seg(1) == "sets" {
            return page(non_empty(humanize_slug(&seg(2))), Some("Playlist"));
        }
        return page(Some(seg(0)), Some("Profile"));
    }

    // X / Twitter
    if host == "x.com" || on_host(host, "twitter.com") {
        const RESERVED: &[&str] = &[
            "home",
            "explore",
            "notifications",
            "messages",
            "settings",
            "i",
            "search",
            "compose",
            "login",
            "signup",
            "tos",
            "privacy",
        ];
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        if raw_seg(1) == "status" && !raw_seg(2).is_empty() {
            return page(Some(format!("@{}", seg(0))), Some("Post"));
        }
        if !raw_seg(0).is_empty() && !RESERVED.contains(&first.as_str()) {
            return page(Some(format!("@{}", seg(0))), Some("Profile"));
        }
        return None;
    }

    // Google
    if host == "docs.google.com" {
        let has = |s: &str| segs.iter().any(|x| x == s);
        if has("document") {
            return page_service("Google Docs", None, Some("Document"));
        }
        if has("spreadsheets") {
            return page_service("Google Sheets", None, Some("Spreadsheet"));
        }
        if has("presentation") {
            return page_service("Google Slides", None, Some("Presentation"));
        }
        if has("forms") {
            return page_service("Google Forms", None, Some("Form"));
        }
        if has("drawings") {
            return page_service("Google Drawings", None, Some("Drawing"));
        }
        return None;
    }
    if host == "drive.google.com" {
        if first == "file" {
            return page(None, Some("File"));
        }
        if segs.iter().any(|x| x == "folders") {
            return page(None, Some("Folder"));
        }
        if matches!(first.as_str(), "open" | "uc") {
            return page(None, Some("File"));
        }
        return None;
    }
    if host == "meet.google.com" && !raw_seg(0).is_empty() {
        static MEET: OnceLock<Regex> = OnceLock::new();
        if rx(&MEET, r"(?i)^[a-z]{3,4}-[a-z]{4}-[a-z]{3,4}$").is_match(&seg(0)) {
            return page(Some(seg(0).to_lowercase()), Some("Meeting"));
        }
    }
    if host == "maps.google.com" || (google_host(host) && first == "maps") {
        let parts: Vec<String> = if first == "maps" {
            segs[1..].iter().map(|s| decode_loose(s)).collect()
        } else {
            segs.iter().map(|s| decode_loose(s)).collect()
        };
        let k = parts.first().map(|s| s.to_lowercase()).unwrap_or_default();
        let words = |s: &str| decode_loose(&s.replace('+', " ")).trim().to_string();
        if k == "place" && parts.len() > 1 {
            return page_service("Google Maps", non_empty(words(&parts[1])), Some("Place"));
        }
        if k == "search" && parts.len() > 1 {
            return page_service("Google Maps", non_empty(words(&parts[1])), Some("Search"));
        }
        if k == "dir" {
            let stops: Vec<String> = parts[1..]
                .iter()
                .filter(|p| !p.is_empty() && !p.starts_with('@') && !p.starts_with("data="))
                .map(|p| words(p))
                .filter(|s| !s.is_empty())
                .collect();
            let title = if stops.is_empty() {
                None
            } else {
                Some(stops.join(" → "))
            };
            return page_service("Google Maps", title, Some("Directions"));
        }
        let qq = qs("q").or_else(|| qs("query"));
        let title = qq
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let sub = if title.is_some() { "Search" } else { "Map" };
        return page_service("Google Maps", title, Some(sub));
    }
    if google_host(host)
        && (first == "search" || first == "webhp" || (first.is_empty() && qs("q").is_some()))
    {
        let sub = if q("tbm").as_deref() == Some("isch") || q("udm").as_deref() == Some("2") {
            "Image search"
        } else {
            "Search"
        };
        return page(non_empty(search_query(u, SEARCH_PARAMS)), Some(sub));
    }
    if host == "play.google.com" {
        if let Some(pkg) = qs("id") {
            let last = pkg.rsplit('.').next().unwrap_or(&pkg);
            return page(Some(humanize_domain_name(last)), Some("App"));
        }
    }

    // Other search engines
    if (on_host(host, "bing.com") && first == "search")
        || (host == "duckduckgo.com" && qs("q").is_some())
        || host == "search.yahoo.com"
        || (on_host(host, "baidu.com") && first == "s")
        || (root_main == "yandex" && first == "search")
        || (host == "ecosia.org" && first == "search")
        || (host == "search.brave.com" && first == "search")
        || host == "startpage.com"
    {
        return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
    }
    if host == "perplexity.ai" && first == "search" {
        let from_path = if !raw_seg(1).is_empty() {
            humanize_slug(&strip_slug_id(&seg(1)))
        } else {
            String::new()
        };
        let title = non_empty(search_query(u, SEARCH_PARAMS)).or_else(|| non_empty(from_path));
        return page(title, Some("Search"));
    }

    // Meetings
    if on_host(host, "zoom.us") || on_host(host, "zoom.com") {
        if matches!(first.as_str(), "j" | "w" | "s") && !raw_seg(1).is_empty() {
            return page(
                Some(group_digits(&seg(1))),
                Some(if first == "w" { "Webinar" } else { "Meeting" }),
            );
        }
        if first == "my" && !raw_seg(1).is_empty() {
            return page(Some(seg(1)), Some("Personal room"));
        }
        if first == "rec" {
            return page(None, Some("Recording"));
        }
        return None;
    }
    if matches!(host, "teams.microsoft.com" | "teams.live.com") {
        let path = segs
            .iter()
            .map(|s| s.to_lowercase())
            .collect::<Vec<_>>()
            .join("/");
        if path.contains("meetup-join") || first == "meet" {
            return page(None, Some("Meeting"));
        }
        if path.contains("channel") {
            return page(None, Some("Channel"));
        }
        if path.contains("chat") {
            return page(None, Some("Chat"));
        }
        return None;
    }
    if on_host(host, "webex.com") {
        if first == "meet" && !raw_seg(1).is_empty() {
            return page(Some(seg(1)), Some("Meeting"));
        }
        static JOIN: OnceLock<Regex> = OnceLock::new();
        let join = rx(&JOIN, r"(?i)^j\.php$|^join$");
        if segs.iter().any(|s| join.is_match(s)) {
            return page(None, Some("Meeting"));
        }
        return None;
    }

    // LinkedIn
    if host == "linkedin.com" || on_host(host, "linkedin.com") {
        if first == "in" && !raw_seg(1).is_empty() {
            return page(Some(seg(1)), Some("Profile"));
        }
        if first == "company" && !raw_seg(1).is_empty() {
            let title = non_empty(humanize_slug(&seg(1))).unwrap_or_else(|| seg(1));
            return page(Some(title), Some("Company"));
        }
        if first == "school" && !raw_seg(1).is_empty() {
            let title = non_empty(humanize_slug(&seg(1))).unwrap_or_else(|| seg(1));
            return page(Some(title), Some("School"));
        }
        if first == "jobs" {
            let title = if !raw_seg(2).is_empty() {
                non_empty(humanize_slug(&strip_slug_id(&seg(2))))
            } else {
                None
            };
            let sub = if raw_seg(1) == "view" { "Job" } else { "Jobs" };
            return page(title, Some(sub));
        }
        if first == "posts" && !raw_seg(1).is_empty() {
            static POST: OnceLock<Regex> = OnceLock::new();
            let re = rx(&POST, r"(?i)^([^_]+)_(.*?)-(?:activity|ugcpost|share)-\d+");
            let s1 = seg(1);
            if let Some(caps) = re.captures(&s1) {
                let user = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
                let words = humanize_slug(caps.get(2).map(|m| m.as_str()).unwrap_or(""));
                let title = if words.split(' ').filter(|w| !w.is_empty()).count() >= 2 {
                    words
                } else {
                    user
                };
                return page(non_empty(title), Some("Post"));
            }
            return page(None, Some("Post"));
        }
        if first == "feed" && raw_seg(1) == "update" {
            return page(None, Some("Post"));
        }
        if first == "pulse" && !raw_seg(1).is_empty() {
            return page(
                non_empty(humanize_slug(&strip_slug_id(&seg(1)))),
                Some("Article"),
            );
        }
        if first == "groups" {
            return page(None, Some("Group"));
        }
        if first == "events" {
            return page(None, Some("Event"));
        }
        return None;
    }

    // Instagram / Facebook / TikTok / Threads / Pinterest
    if host == "instagram.com" || on_host(host, "instagram.com") {
        if first == "p" && !raw_seg(1).is_empty() {
            return page(None, Some("Post"));
        }
        if matches!(first.as_str(), "reel" | "reels") && !raw_seg(1).is_empty() {
            return page(None, Some("Reel"));
        }
        if first == "stories" && !raw_seg(1).is_empty() {
            return page(Some(format!("@{}", seg(1))), Some("Story"));
        }
        if first == "explore" && raw_seg(1) == "tags" && !raw_seg(2).is_empty() {
            return page(Some(format!("#{}", seg(2))), Some("Tag"));
        }
        if !raw_seg(0).is_empty()
            && ![
                "explore",
                "accounts",
                "direct",
                "tv",
                "about",
                "developer",
                "legal",
            ]
            .contains(&first.as_str())
        {
            if raw_seg(1) == "p" || raw_seg(1) == "reel" {
                return page(
                    Some(format!("@{}", seg(0))),
                    Some(if raw_seg(1) == "p" { "Post" } else { "Reel" }),
                );
            }
            return page(Some(format!("@{}", seg(0))), Some("Profile"));
        }
        return None;
    }
    if on_host(host, "facebook.com") || host == "fb.com" || host == "fb.watch" {
        if host == "fb.watch" {
            return page(None, Some("Video"));
        }
        if first == "groups" && !raw_seg(1).is_empty() {
            static DIGITS: OnceLock<Regex> = OnceLock::new();
            let digits = rx(&DIGITS, r"^\d+$");
            let name = if digits.is_match(&seg(1)) {
                None
            } else {
                non_empty(humanize_slug(&seg(1)))
            };
            let sub = if matches!(raw_seg(2), "posts" | "permalink") {
                "Group post"
            } else {
                "Group"
            };
            return page(name, Some(sub));
        }
        if first == "watch" || raw_seg(1) == "videos" || first == "reel" {
            return page(None, Some(if first == "reel" { "Reel" } else { "Video" }));
        }
        if first == "events" {
            return page(None, Some("Event"));
        }
        if first == "marketplace" {
            return page(
                None,
                Some(if raw_seg(1) == "item" {
                    "Marketplace item"
                } else {
                    "Marketplace"
                }),
            );
        }
        if first == "photo" || first == "photo.php" || raw_seg(1) == "photos" {
            return page(None, Some("Photo"));
        }
        if first == "story.php" || first == "permalink.php" || raw_seg(1) == "posts" {
            return page(None, Some("Post"));
        }
        if first == "share" {
            return page(None, Some("Shared link"));
        }
        if first == "profile.php" {
            return page(None, Some("Profile"));
        }
        if !raw_seg(0).is_empty()
            && ![
                "login", "help", "settings", "pages", "gaming", "business", "privacy", "policies",
            ]
            .contains(&first.as_str())
        {
            return page(Some(seg(0)), Some("Page"));
        }
        return None;
    }
    if on_host(host, "tiktok.com") {
        if first.starts_with('@') && raw_seg(1) == "video" {
            return page(Some(seg(0)), Some("Video"));
        }
        if first.starts_with('@') {
            return page(Some(seg(0)), Some("Profile"));
        }
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        return None;
    }
    if matches!(host, "threads.net" | "threads.com") {
        if first.starts_with('@') && raw_seg(1) == "post" {
            return page(Some(seg(0)), Some("Post"));
        }
        if first.starts_with('@') {
            return page(Some(seg(0)), Some("Profile"));
        }
        return None;
    }
    if host == "bsky.app" && first == "profile" && !raw_seg(1).is_empty() {
        return page(
            Some(format!("@{}", seg(1))),
            Some(if raw_seg(2) == "post" {
                "Post"
            } else {
                "Profile"
            }),
        );
    }
    if on_host(host, "pinterest.com") {
        if first == "pin" {
            return page(None, Some("Pin"));
        }
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        if !raw_seg(0).is_empty() && !raw_seg(1).is_empty() {
            return page(non_empty(humanize_slug(&seg(1))), Some("Board"));
        }
        return None;
    }

    // Messaging and invites
    if host == "discord.gg" || (host == "discord.com" && first == "invite") {
        return page(None, Some("Invite"));
    }
    if host == "discord.com" && first == "channels" {
        return page(None, Some("Channel"));
    }
    if matches!(host, "t.me" | "telegram.me") {
        if first.starts_with('+') || first == "joinchat" {
            return page(None, Some("Invite"));
        }
        if !raw_seg(0).is_empty() {
            static DIGITS: OnceLock<Regex> = OnceLock::new();
            let digits = rx(&DIGITS, r"^\d+$");
            let sub = if !raw_seg(1).is_empty() && digits.is_match(raw_seg(1)) {
                "Message"
            } else {
                "Chat"
            };
            return page(Some(format!("@{}", seg(0))), Some(sub));
        }
        return None;
    }
    if host == "wa.me" && !raw_seg(0).is_empty() {
        return page(
            Some(format!("+{}", seg(0).trim_start_matches('+'))),
            Some("Chat"),
        );
    }
    if host == "chat.whatsapp.com" {
        return page(None, Some("Group invite"));
    }
    if host == "linktr.ee" && !raw_seg(0).is_empty() {
        return page(Some(format!("@{}", seg(0))), Some("Profile"));
    }

    // Video and streaming
    if host == "twitch.tv" || on_host(host, "twitch.tv") {
        if first == "videos" {
            return page(None, Some("Video"));
        }
        if raw_seg(1) == "clip" || host == "clips.twitch.tv" {
            return page(None, Some("Clip"));
        }
        if !raw_seg(0).is_empty()
            && !["directory", "settings", "search", "downloads", "jobs", "p"]
                .contains(&first.as_str())
        {
            return page(Some(seg(0)), Some("Channel"));
        }
        return None;
    }
    if on_host(host, "netflix.com") {
        static LOCALE: OnceLock<Regex> = OnceLock::new();
        let locale = rx(&LOCALE, r"(?i)^[a-z]{2}(-[a-z]{2})?$");
        let parts: Vec<String> = if locale.is_match(&first) {
            segs[1..].iter().map(|s| decode_loose(s)).collect()
        } else {
            segs.iter().map(|s| decode_loose(s)).collect()
        };
        let k = parts.first().map(|s| s.to_lowercase()).unwrap_or_default();
        if k == "title" {
            return page(None, Some("Title"));
        }
        if k == "watch" {
            return page(None, Some("Watch"));
        }
        if k == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        return None;
    }
    if host == "vimeo.com" && !raw_seg(0).is_empty() {
        static DIGITS: OnceLock<Regex> = OnceLock::new();
        if rx(&DIGITS, r"^\d+$").is_match(raw_seg(0)) {
            return page(None, Some("Video"));
        }
    }
    if on_host(host, "imdb.com") {
        if first == "title" {
            return page(None, Some("Title"));
        }
        if first == "name" {
            return page(None, Some("Person"));
        }
        if first == "find" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        return None;
    }

    // Shopping
    if root_main == "amazon" || host.starts_with("amazon.") {
        if first == "s" && (qs("k").is_some() || qs("field-keywords").is_some()) {
            let title = qs("k").or_else(|| qs("field-keywords")).unwrap_or_default();
            return page(non_empty(title.trim().to_string()), Some("Search"));
        }
        let dp = segs
            .iter()
            .position(|s| matches!(s.as_str(), "dp" | "product" | "d"));
        if dp.is_some() || first == "gp" {
            let slug = dp
                .filter(|i| *i > 0)
                .map(|i| seg(i - 1))
                .unwrap_or_default();
            let title = if !slug.is_empty() && !is_id_like(&slug) {
                non_empty(humanize_slug(&slug))
            } else {
                None
            };
            return page(title, Some("Product"));
        }
        return None;
    }
    if host == "flipkart.com" {
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        if let Some(p) = segs.iter().position(|s| s == "p") {
            if p > 0 {
                return page(non_empty(humanize_slug(&seg(p - 1))), Some("Product"));
            }
        }
        return None;
    }

    // AI chats
    if matches!(host, "chatgpt.com" | "chat.openai.com") {
        if first == "c" || (first == "g" && raw_seg(2) == "c") {
            return page(None, Some("Conversation"));
        }
        if first == "share" {
            return page(None, Some("Shared conversation"));
        }
        if first == "g" && !raw_seg(1).is_empty() {
            static GPT_PREFIX: OnceLock<Regex> = OnceLock::new();
            let re = rx(&GPT_PREFIX, r"(?i)^g-[a-z0-9]+-?");
            let name = re.replace(&seg(1), "").into_owned();
            let title = if name.is_empty() {
                None
            } else {
                non_empty(humanize_slug(&name))
            };
            return page(title, Some("GPT"));
        }
        return None;
    }
    if host == "claude.ai" {
        if first == "chat" {
            return page(None, Some("Chat"));
        }
        if first == "share" {
            return page(None, Some("Shared chat"));
        }
        if first == "project" {
            return page(None, Some("Project"));
        }
        return None;
    }
    if host == "gemini.google.com" {
        if first == "app" {
            return page(None, Some("Chat"));
        }
        if first == "share" {
            return page(None, Some("Shared chat"));
        }
        if first == "gem" {
            return page(None, Some("Gem"));
        }
        return None;
    }

    // Writing platforms
    if host == "medium.com" || on_host(host, "medium.com") {
        let last = if segs.is_empty() {
            String::new()
        } else {
            seg(segs.len() - 1)
        };
        if !segs.is_empty() && !last.starts_with('@') {
            return page(
                non_empty(humanize_slug(&strip_slug_id(&last))),
                Some("Article"),
            );
        }
        if last.starts_with('@') {
            return page(Some(last), Some("Profile"));
        }
        return None;
    }
    if on_host(host, "substack.com") && first == "p" && !raw_seg(1).is_empty() {
        return page(non_empty(humanize_slug(&seg(1))), Some("Post"));
    }
    if host == "dev.to" && segs.len() >= 2 {
        return page(
            non_empty(humanize_slug(&strip_slug_id(&seg(1)))),
            Some("Article"),
        );
    }

    // Q&A
    if [
        "stackoverflow.com",
        "superuser.com",
        "serverfault.com",
        "askubuntu.com",
        "mathoverflow.net",
    ]
    .contains(&host)
        || on_host(host, "stackexchange.com")
    {
        if matches!(first.as_str(), "questions" | "q") && !raw_seg(1).is_empty() {
            let title = if !raw_seg(2).is_empty() {
                non_empty(humanize_slug(&seg(2)))
            } else {
                None
            };
            return page(title, Some("Question"));
        }
        if first == "a" {
            return page(None, Some("Answer"));
        }
        if first == "users" && !raw_seg(2).is_empty() {
            return page(non_empty(humanize_slug(&seg(2))), Some("Profile"));
        }
        if first == "search" {
            return page(non_empty(search_query(u, SEARCH_PARAMS)), Some("Search"));
        }
        return None;
    }
    if host == "quora.com" && !raw_seg(0).is_empty() {
        return page(non_empty(humanize_slug(&seg(0))), Some("Question"));
    }
    if host == "news.ycombinator.com" && first == "item" {
        return page(None, Some("Discussion"));
    }

    // Design and workspace
    if on_host(host, "figma.com") {
        let kinds = [
            ("file", "Design"),
            ("design", "Design"),
            ("proto", "Prototype"),
            ("board", "FigJam board"),
            ("slides", "Slides"),
            ("community", "Community file"),
        ];
        if let Some((_, label)) = kinds.iter().find(|(k, _)| *k == first) {
            if !raw_seg(2).is_empty() {
                return page(non_empty(humanize_slug(&seg(2))), Some(label));
            }
            return page(None, Some(label));
        }
        return None;
    }
    if on_host(host, "notion.so") || on_host(host, "notion.site") {
        if !segs.is_empty() {
            static NOTION_ID: OnceLock<Regex> = OnceLock::new();
            let re = rx(&NOTION_ID, r"(?i)-?[a-f0-9]{32}$");
            let last = seg(segs.len() - 1);
            let name = humanize_slug(&re.replace(&last, ""));
            return page(non_empty(name), Some("Page"));
        }
        return None;
    }
    if host == "linear.app" && raw_seg(1) == "issue" && !raw_seg(2).is_empty() {
        let name = if !raw_seg(3).is_empty() {
            humanize_slug(&seg(3))
        } else {
            String::new()
        };
        let title = if name.is_empty() {
            seg(2)
        } else {
            format!("{} · {name}", seg(2))
        };
        return page(Some(title), Some("Issue"));
    }
    if on_host(host, "atlassian.net") {
        if first == "browse" && !raw_seg(1).is_empty() {
            return page_service("Jira", Some(seg(1)), Some("Issue"));
        }
        if first == "wiki" {
            let pi = segs.iter().position(|s| s == "pages");
            let title = pi.and_then(|i| {
                if !raw_seg(i + 2).is_empty() {
                    non_empty(humanize_slug(&seg(i + 2)))
                } else {
                    None
                }
            });
            return page_service("Confluence", title, Some("Page"));
        }
        return None;
    }
    if host == "trello.com" && matches!(first.as_str(), "b" | "c") && !raw_seg(1).is_empty() {
        let title = if !raw_seg(2).is_empty() {
            static NUM_PREFIX: OnceLock<Regex> = OnceLock::new();
            let re = rx(&NUM_PREFIX, r"^\d+-");
            non_empty(humanize_slug(&re.replace(&seg(2), "")))
        } else {
            None
        };
        return page(title, Some(if first == "b" { "Board" } else { "Card" }));
    }
    if host == "miro.com" && first == "app" {
        return page(None, Some("Board"));
    }
    if host == "canva.com" && first == "design" {
        return page(None, Some("Design"));
    }
    if on_host(host, "dropbox.com") && matches!(first.as_str(), "s" | "scl") {
        return page(
            non_empty(humanize_slug(&seg(segs.len().saturating_sub(1)))),
            Some("Shared file"),
        );
    }

    // Packages, papers, models
    if host == "npmjs.com" && first == "package" && !raw_seg(1).is_empty() {
        let title = segs[1..]
            .iter()
            .map(|s| decode_loose(s))
            .collect::<Vec<_>>()
            .join("/");
        return page(Some(title), Some("Package"));
    }
    if host == "pypi.org" && first == "project" && !raw_seg(1).is_empty() {
        return page(Some(seg(1)), Some("Python package"));
    }
    if host == "crates.io" && first == "crates" && !raw_seg(1).is_empty() {
        return page(Some(seg(1)), Some("Rust crate"));
    }
    if host == "pkg.go.dev" && !raw_seg(0).is_empty() {
        let title = segs
            .iter()
            .map(|s| decode_loose(s))
            .collect::<Vec<_>>()
            .join("/");
        return page(Some(title), Some("Go package"));
    }
    if host == "hub.docker.com" && matches!(first.as_str(), "r" | "_") && !raw_seg(1).is_empty() {
        let title = if first == "_" {
            seg(1)
        } else {
            segs[1..segs.len().min(3)]
                .iter()
                .map(|s| decode_loose(s))
                .collect::<Vec<_>>()
                .join("/")
        };
        return page(Some(title), Some("Image"));
    }
    if host == "arxiv.org" && matches!(first.as_str(), "abs" | "pdf") && !raw_seg(1).is_empty() {
        static PDF: OnceLock<Regex> = OnceLock::new();
        let re = rx(&PDF, r"(?i)\.pdf$");
        return page(Some(re.replace(&seg(1), "").into_owned()), Some("Paper"));
    }
    if host == "doi.org" && !raw_seg(0).is_empty() {
        let title = segs
            .iter()
            .map(|s| decode_loose(s))
            .collect::<Vec<_>>()
            .join("/");
        return page(Some(title), Some("Paper"));
    }
    if host == "huggingface.co" {
        if matches!(first.as_str(), "datasets" | "spaces") && !raw_seg(2).is_empty() {
            return page(
                Some(format!("{}/{}", seg(1), seg(2))),
                Some(if first == "datasets" {
                    "Dataset"
                } else {
                    "Space"
                }),
            );
        }
        if segs.len() >= 2
            && !["docs", "blog", "papers", "learn", "tasks", "models"].contains(&first.as_str())
        {
            return page(Some(format!("{}/{}", seg(0), seg(1))), Some("Model"));
        }
        return None;
    }
    if host == "leetcode.com" && first == "problems" && !raw_seg(1).is_empty() {
        return page(non_empty(humanize_slug(&seg(1))), Some("Problem"));
    }
    if matches!(host, "store.steampowered.com" | "steamcommunity.com")
        && first == "app"
        && !raw_seg(1).is_empty()
    {
        let title = if !raw_seg(2).is_empty() {
            non_empty(humanize_slug(&seg(2)))
        } else {
            None
        };
        return page(title, Some("Game"));
    }

    None
}

fn strip_git_suffix(s: &str) -> String {
    static GIT: OnceLock<Regex> = OnceLock::new();
    let re = rx(&GIT, r"(?i)\.git$");
    re.replace(s, "").into_owned()
}

/// Parse a link into the metadata a link card shows.
pub fn parse_url_preview(raw_url: &str) -> UrlPreviewInfo {
    parse(raw_url, 0)
}

fn parse(raw: &str, depth: usize) -> UrlPreviewInfo {
    let url = raw.trim().to_string();
    let link = trim_link_text(&url);

    // Email and phone links
    static MAIL: OnceLock<Regex> = OnceLock::new();
    let mail_re = rx(&MAIL, r"(?i)^mailto:([^?]+)(\?.*)?$");
    if let Some(caps) = mail_re.captures(&link) {
        let address = decode_loose(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        let mut subject = String::new();
        if let Some(query) = caps.get(2).map(|m| m.as_str()) {
            for pair in query.trim_start_matches('?').split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    if k.eq_ignore_ascii_case("subject") {
                        subject = percent_encoding::percent_decode_str(&v.replace('+', " "))
                            .decode_utf8_lossy()
                            .to_string();
                    }
                }
            }
        }
        let domain = address.split('@').nth(1).unwrap_or("").to_string();
        return UrlPreviewInfo {
            url,
            clean_url: link,
            display_url: address,
            domain: domain.clone(),
            root_domain: domain,
            service_name: "Email".into(),
            title: non_empty(subject),
            subtitle: None,
            display_path: String::new(),
        };
    }
    static TEL: OnceLock<Regex> = OnceLock::new();
    let tel_re = rx(&TEL, r"(?i)^tel:(.+)$");
    if let Some(caps) = tel_re.captures(&link) {
        let number = decode_loose(caps.get(1).map(|m| m.as_str()).unwrap_or(""))
            .trim()
            .to_string();
        return UrlPreviewInfo {
            url,
            clean_url: link,
            display_url: number,
            domain: String::new(),
            root_domain: String::new(),
            service_name: "Phone".into(),
            title: None,
            subtitle: Some("Call".into()),
            display_path: String::new(),
        };
    }

    static HAS_SCHEME: OnceLock<Regex> = OnceLock::new();
    let scheme_re = rx(&HAS_SCHEME, r"(?i)^[a-z][a-z0-9+.-]*://");
    let has_scheme = scheme_re.is_match(&link);
    let parsed = Url::parse(&if has_scheme {
        link.clone()
    } else {
        format!("https://{link}")
    });

    if let Ok(u) = &parsed {
        if u.scheme() == "file" {
            let path = u.path();
            let segs_f: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            let name = decode_loose(segs_f.last().copied().unwrap_or(""));
            static DRIVE: OnceLock<Regex> = OnceLock::new();
            let drive = rx(&DRIVE, r"(?i)^/([a-z]:)");
            let display = decode_loose(&drive.replace(path, "$1"));
            return UrlPreviewInfo {
                url,
                clean_url: link,
                display_url: display.clone(),
                domain: "This computer".into(),
                root_domain: String::new(),
                service_name: "File".into(),
                title: non_empty(name),
                subtitle: Some("Local file".into()),
                display_path: display,
            };
        }
    }

    let Ok(u) = parsed else {
        return fallback_info(url, &link);
    };
    if u.host_str().map(|h| h.is_empty()).unwrap_or(true) {
        return fallback_info(url, &link);
    }

    // Redirect wrappers: show (and clean to) the real destination
    if depth < 2 && matches!(u.scheme(), "http" | "https") {
        if let Some(inner) = unwrap_redirect(u.as_str()) {
            let mut dest = parse(&inner, depth + 1);
            dest.url = url;
            return dest;
        }
    }

    let ascii_host = u
        .host_str()
        .unwrap_or("")
        .to_ascii_lowercase()
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    static WWW: OnceLock<Regex> = OnceLock::new();
    let www = rx(&WWW, r"^www\d?\.");
    let host_no_www = www.replace(&ascii_host, "").into_owned();
    let host = if let Some(rest) = host_no_www.strip_prefix("m.") {
        let looks_like_domain = match rest.find('.') {
            Some(dot) if dot > 0 => rest[dot + 1..].chars().any(|c| c != '.'),
            _ => false,
        };
        if looks_like_domain {
            rest.to_string()
        } else {
            host_no_www.clone()
        }
    } else {
        host_no_www.clone()
    };
    let unicode_host = host_to_unicode(&host_no_www);
    let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
    let segs: Vec<String> = u
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    let is_web = matches!(u.scheme(), "http" | "https");

    // Clean, readable link
    let mut clean_params: Vec<String> = Vec::new();
    for (k, v) in u.query_pairs() {
        if !is_tracking_param(&k) {
            if v.is_empty() {
                clean_params.push(k.into_owned());
            } else {
                clean_params.push(format!("{k}={v}"));
            }
        }
    }
    let path_part = if u.path() == "/" { "" } else { u.path() };
    let query_part = if clean_params.is_empty() {
        String::new()
    } else {
        format!("?{}", clean_params.join("&"))
    };
    let hash_part = u
        .fragment()
        .map(|f| format!("#{}", decode_loose(f)))
        .unwrap_or_default();
    let display_path = format!("{}{}{}", decode_loose(path_part), query_part, hash_part);
    let display_url = format!(
        "{}{}{}{}",
        if is_web {
            String::new()
        } else {
            format!("{}://", u.scheme())
        },
        unicode_host,
        port,
        display_path
    );
    let clean_url = if is_web {
        strip_tracking(&if has_scheme {
            link.clone()
        } else {
            format!("https://{link}")
        })
    } else {
        link.clone()
    };
    let domain = format!("{unicode_host}{port}");

    let base = |service_name: String,
                root_domain: String,
                title: Option<String>,
                subtitle: Option<String>|
     -> UrlPreviewInfo {
        UrlPreviewInfo {
            url: url.clone(),
            clean_url: clean_url.clone(),
            display_url: display_url.clone(),
            domain: domain.clone(),
            root_domain,
            service_name,
            title,
            subtitle,
            display_path: display_path.clone(),
        }
    };

    // Other schemes
    if !is_web && u.scheme() != "ftp" && u.scheme() != "ftps" {
        return base(
            humanize_domain_name(u.scheme()),
            host.clone(),
            non_empty(title_from_segments(&segs)),
            None,
        );
    }

    // This computer / local network / plain IP addresses
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.starts_with("127.")
        || host == "::1"
        || host == "0.0.0.0"
    {
        return base(
            "This computer".into(),
            host.clone(),
            non_empty(title_from_segments(&segs)),
            u.port().map(|p| format!("Port {p}")),
        );
    }
    if is_private_ipv4(&host)
        || host.ends_with(".local")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
    {
        return base(
            "Local network".into(),
            host.clone(),
            non_empty(title_from_segments(&segs)),
            None,
        );
    }
    if is_ip(&host) {
        return base(
            host.clone(),
            host.clone(),
            non_empty(title_from_segments(&segs)),
            None,
        );
    }

    let (root_domain, main_name) = extract_root_domain(&host);
    let mut service_name = brand_for(&host);

    // you.github.io, app.vercel.app, someone.substack.com: the subdomain is the site
    let mut hosted_on = String::new();
    if let Some(platform) = HOSTED_PLATFORMS
        .iter()
        .find(|p| host.ends_with(&format!(".{p}")))
    {
        let prefix = &host[..host.len() - (platform.len() + 1)];
        let sub = prefix.rsplit('.').next().unwrap_or("");
        if !sub.is_empty() && sub != "www" {
            hosted_on = BRAND_DIRECTORY
                .iter()
                .find(|(k, _)| k == platform)
                .map(|(_, v)| (*v).to_string())
                .unwrap_or_else(|| {
                    humanize_domain_name(platform.split('.').next().unwrap_or(platform))
                });
            service_name = humanize_domain_name(&host_to_unicode(sub));
        }
    }
    if service_name.is_empty() {
        let main = host_to_unicode(&main_name);
        service_name = if main.starts_with("xn--") {
            host_to_unicode(&root_domain)
        } else {
            humanize_domain_name(&main)
        };
    }

    // Short links: nothing more can be known without opening them
    if SHORTENERS.contains(&host.as_str()) {
        return base(service_name, root_domain, None, Some("Short link".into()));
    }

    if let Some(page) = platform_page(&host, &main_name, &u, &segs) {
        return base(
            page.service_name.unwrap_or(service_name),
            root_domain,
            page.title,
            page.subtitle.or_else(|| non_empty(hosted_on)),
        );
    }

    // Any other site: the most title-like path part, else a search query, else a named parameter
    let mut title = title_from_segments(&segs);
    let mut subtitle = non_empty(hosted_on);
    if title.is_empty() {
        let query = search_query(
            &u,
            &[
                "q",
                "query",
                "search",
                "search_query",
                "keywords",
                "keyword",
                "k",
                "term",
            ],
        );
        if !query.is_empty() {
            title = query;
            subtitle = Some("Search".into());
        } else {
            static HAS_LETTER: OnceLock<Regex> = OnceLock::new();
            let has_letter = rx(&HAS_LETTER, r"\p{L}");
            for key in ["title", "name", "page", "topic"] {
                if let Some(v) = query_param(&u, key) {
                    if has_letter.is_match(&v) && !is_id_like(&v) {
                        title = humanize_slug(&v);
                        break;
                    }
                }
            }
        }
    }
    base(service_name, root_domain, non_empty(title), subtitle)
}

fn fallback_info(url: String, link: &str) -> UrlPreviewInfo {
    static SCHEME: OnceLock<Regex> = OnceLock::new();
    let scheme = rx(&SCHEME, r"(?i)^[a-z][a-z0-9+.-]*://");
    let without_scheme = scheme.replace(link, "").into_owned();
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(link)
        .to_string();
    let first = host.split('.').next().unwrap_or(&host);
    UrlPreviewInfo {
        url,
        clean_url: link.to_string(),
        display_url: link.to_string(),
        domain: host.clone(),
        root_domain: host.clone(),
        service_name: humanize_domain_name(first),
        title: None,
        subtitle: None,
        display_path: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(url: &str) -> (String, String) {
        let i = parse_url_preview(url);
        let top = match &i.subtitle {
            Some(sub) if !sub.is_empty() => format!("{} · {}", i.service_name, sub),
            _ => i.service_name.clone(),
        };
        let t = i.title.clone().unwrap_or_default();
        let lower = t.to_lowercase();
        let has = !t.trim().is_empty()
            && lower != i.display_url.to_lowercase()
            && lower != i.domain.to_lowercase()
            && lower != i.service_name.to_lowercase();
        let body = if has { t } else { i.display_url.clone() };
        (top, body)
    }

    #[test]
    fn decodes_percent_and_never_throws() {
        assert_eq!(safe_decode_uri_component("%E3%82%AF"), "ク");
        assert_eq!(safe_decode_uri_component("%E3%82"), "%E3%82");
        assert_eq!(safe_decode_uri_component("foo%"), "foo%");
    }

    #[test]
    fn root_domains() {
        assert_eq!(extract_root_domain("news.bbc.co.uk").0, "bbc.co.uk");
        assert_eq!(extract_root_domain("store.apple.com.au").0, "apple.com.au");
        assert_eq!(extract_root_domain("amazon.co.jp").0, "amazon.co.jp");
        assert_eq!(extract_root_domain("portal.uidai.gov.in").0, "uidai.gov.in");
        assert_eq!(extract_root_domain("g1.globo.com.br").0, "globo.com.br");
        assert_eq!(
            extract_root_domain("health.gov.bc.ca").0,
            "health.gov.bc.ca"
        );
        assert_eq!(extract_root_domain("service.sh.cn").0, "service.sh.cn");
        assert_eq!(extract_root_domain("startup.co.kr").0, "startup.co.kr");
        assert_eq!(
            extract_root_domain("sub.domain.example.com").0,
            "example.com"
        );
        assert_eq!(extract_root_domain("api.github.com").0, "github.com");
        assert_eq!(extract_root_domain("app.linear.app").0, "linear.app");
    }

    #[test]
    fn humanizes_names() {
        assert_eq!(humanize_domain_name("super-ai-tools"), "Super AI Tools");
        assert_eq!(humanize_domain_name("myCoolApiDev"), "My Cool API Dev");
        assert_eq!(humanize_slug("made-in-india"), "Made in India");
        assert_eq!(humanize_domain_name("fast-ui-sdk"), "Fast UI SDK");
        assert_eq!(humanize_domain_name("hacker-news-feed"), "Hacker News Feed");
        assert_eq!(
            humanize_slug("how-to-build-a-neural-network.html"),
            "How to Build a Neural Network"
        );
        assert_eq!(
            humanize_slug("release-v2.0.0_final"),
            "Release V2.0.0 Final"
        );
        assert_eq!(humanize_slug("12345678abcdef0123456789"), "");
    }

    #[test]
    fn truncated_urls_survive() {
        let truncated = "https://www.amazon.co.jp/%E3%82%AF%E3%83%AF%E3%83%88%E3%82%B8%E3%83%A3%E3%83%91%E3%83%B3/dp/B0EXAMPLE/%E3%82%B8%";
        let info = parse_url_preview(truncated);
        assert!(info.domain.contains("amazon.co.jp"));
        assert_eq!(info.service_name, "Amazon");
        let truncated2 = "https://www.amazon.co.jp/foo/%E3%82";
        assert_eq!(parse_url_preview(truncated2).domain, "amazon.co.jp");
    }

    #[test]
    fn strips_tracking() {
        let dirty = "https://theverge.com/tech/2026/cool-gadget?utm_source=twitter&utm_medium=social&fbclid=IwAR123&gclid=456&si=xyz&keep=1";
        let info = parse_url_preview(dirty);
        assert!(!info.clean_url.contains("utm_source"));
        assert!(!info.clean_url.contains("fbclid"));
        assert!(!info.clean_url.contains("gclid"));
        assert!(!info.clean_url.contains("si=xyz"));
        assert!(info.clean_url.contains("keep=1"));
        assert_eq!(info.service_name, "The Verge");
    }

    #[test]
    fn product_and_article_titles() {
        assert_eq!(
            card("https://www.amazon.in/Apple-iPhone-15-128-GB/dp/B0CHX1W1XY/ref=sr_1_3?crid=2X&keywords=iphone"),
            ("Amazon · Product".into(), "Apple iPhone 15 128 GB".into())
        );
        assert_eq!(
            card("https://www.flipkart.com/apple-iphone-15-black-128-gb/p/itm6ac6485515ae4"),
            (
                "Flipkart · Product".into(),
                "Apple iPhone 15 Black 128 GB".into()
            )
        );
        assert_eq!(
            card("https://www.amazon.co.uk/dp/B09G9FPHY6"),
            (
                "Amazon · Product".into(),
                "amazon.co.uk/dp/B09G9FPHY6".into()
            )
        );
        assert_eq!(
            card("https://timesofindia.indiatimes.com/india/some-news-headline/articleshow/104123456.cms"),
            ("Times of India".into(), "Some News Headline".into())
        );
        assert_eq!(
            card("https://medium.com/@someone/how-i-built-a-thing-3f2a9b1c4d5e"),
            ("Medium · Article".into(), "How I Built a Thing".into())
        );
        assert_eq!(
            card("https://www.bbc.co.uk/news/world-asia-india-12345678"),
            ("BBC".into(), "World Asia India".into())
        );
        assert_eq!(
            card("https://www.example.com/blog/2026/10/how-to-make-great-coffee-at-home").1,
            "How to Make Great Coffee at Home"
        );
    }

    #[test]
    fn pages_with_nothing_to_tell_show_the_link() {
        assert_eq!(
            card("https://chatgpt.com/c/671234ab-1234-5678-9abc-def012345678"),
            (
                "ChatGPT · Conversation".into(),
                "chatgpt.com/c/671234ab-1234-5678-9abc-def012345678".into()
            )
        );
        assert_eq!(
            card("https://claude.ai/chat/0b1c2d3e-4f5a-6b7c-8d9e-0f1a2b3c4d5e").0,
            "Claude · Chat"
        );
        assert_eq!(
            card("https://drive.google.com/file/d/1AbCdEf/view?usp=sharing"),
            (
                "Google Drive · File".into(),
                "drive.google.com/file/d/1AbCdEf/view?usp=sharing".into()
            )
        );
        assert_eq!(
            card("https://shop.example.com/products/12345?variant=67890").1,
            "shop.example.com/products/12345?variant=67890"
        );
    }

    #[test]
    fn searches_show_query() {
        assert_eq!(
            card("https://www.google.com/search?q=best+mechanical+keyboard+2026"),
            (
                "Google · Search".into(),
                "best mechanical keyboard 2026".into()
            )
        );
        assert_eq!(
            card("https://www.youtube.com/results?search_query=lofi+beats"),
            ("YouTube · Search".into(), "lofi beats".into())
        );
        assert_eq!(
            card("https://www.amazon.in/s?k=usb+c+hub"),
            ("Amazon · Search".into(), "usb c hub".into())
        );
        assert_eq!(
            card("https://duckduckgo.com/?q=electron+tray"),
            ("DuckDuckGo · Search".into(), "electron tray".into())
        );
    }

    #[test]
    fn github_rules() {
        assert_eq!(
            card("https://github.com/facebook/react/pull/28000"),
            (
                "GitHub · Pull request".into(),
                "facebook/react #28000".into()
            )
        );
        assert_eq!(
            card("https://github.com/microsoft/vscode/issues/199000"),
            ("GitHub · Issue".into(), "microsoft/vscode #199000".into())
        );
        assert_eq!(
            card("https://github.com/kushagrasinghx/BitChord.git"),
            (
                "GitHub · Repository".into(),
                "kushagrasinghx/BitChord".into()
            )
        );
        assert_eq!(
            card("https://github.com/vercel/next.js/blob/canary/packages/next/src/server/next.ts"),
            (
                "GitHub · File".into(),
                "vercel/next.js · packages/next/src/server/next.ts".into()
            )
        );
        assert_eq!(
            card("https://github.com/features/copilot"),
            ("GitHub".into(), "Copilot".into())
        );
        assert_eq!(card("https://github.com/settings/profile").0, "GitHub");
        assert_eq!(
            card("https://github.com/torvalds"),
            ("GitHub · Profile".into(), "@torvalds".into())
        );
    }

    #[test]
    fn youtube_rules() {
        assert_eq!(
            card("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"),
            ("YouTube · Video".into(), "Starts at 0:42".into())
        );
        assert_eq!(
            card("https://youtu.be/dQw4w9WgXcQ?t=1h2m3s").1,
            "Starts at 1:02:03"
        );
        assert_eq!(
            card("https://youtu.be/dQw4w9WgXcQ?si=abc"),
            ("YouTube · Video".into(), "youtu.be/dQw4w9WgXcQ".into())
        );
        assert_eq!(
            card("https://m.youtube.com/watch?v=dQw4w9WgXcQ").0,
            "YouTube · Video"
        );
        assert_eq!(
            card("https://youtube.com/shorts/abc123xyz").0,
            "YouTube · Short"
        );
        assert_eq!(
            card("https://www.youtube.com/@mkbhd/videos"),
            ("YouTube · Channel".into(), "@mkbhd".into())
        );
    }

    #[test]
    fn social_rules() {
        assert_eq!(
            card("https://www.reddit.com/r/reactjs/comments/12345/awesome_new_state_manager/"),
            (
                "Reddit · r/reactjs".into(),
                "Awesome New State Manager".into()
            )
        );
        assert_eq!(
            card("https://reddit.com/r/webdev"),
            ("Reddit · Community".into(), "r/webdev".into())
        );
        assert_eq!(
            card("https://en.wikipedia.org/wiki/Artificial_intelligence"),
            (
                "Wikipedia · Article".into(),
                "Artificial intelligence".into()
            )
        );
        assert_eq!(
            card("https://en.m.wikipedia.org/wiki/Mount_Everest#History").1,
            "Mount Everest § History"
        );
        assert_eq!(
            card("https://x.com/elonmusk/status/1712345678901234567"),
            ("X · Post".into(), "@elonmusk".into())
        );
        assert_eq!(
            card("https://www.linkedin.com/in/satyanadella/"),
            ("LinkedIn · Profile".into(), "satyanadella".into())
        );
        assert_eq!(
            card("https://www.linkedin.com/jobs/view/3912345678/").0,
            "LinkedIn · Job"
        );
        assert_eq!(
            card("https://www.instagram.com/p/C1a2b3c4d5e/").0,
            "Instagram · Post"
        );
        assert_eq!(
            card("https://www.instagram.com/natgeo/"),
            ("Instagram · Profile".into(), "@natgeo".into())
        );
        assert_eq!(
            card("https://www.facebook.com/groups/123456789/posts/987654321/").0,
            "Facebook · Group post"
        );
    }

    #[test]
    fn maps_meetings_documents() {
        assert_eq!(
            card("https://www.google.com/maps/place/Eiffel+Tower/@48.85,2.29,17z"),
            ("Google Maps · Place".into(), "Eiffel Tower".into())
        );
        assert_eq!(
            card("https://www.google.com/maps/dir/Home/Office/@12.9,77.6,13z"),
            ("Google Maps · Directions".into(), "Home → Office".into())
        );
        assert_eq!(
            card("https://meet.google.com/abc-defg-hij"),
            ("Google Meet · Meeting".into(), "abc-defg-hij".into())
        );
        assert_eq!(
            card("https://us02web.zoom.us/j/1234567890?pwd=abc"),
            ("Zoom · Meeting".into(), "123 456 7890".into())
        );
        assert_eq!(
            card("https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc").0,
            "Microsoft Teams · Meeting"
        );
        assert_eq!(
            card("https://docs.google.com/spreadsheets/d/1AbCdEfGh/edit#gid=0").0,
            "Google Sheets · Spreadsheet"
        );
        assert_eq!(
            card("https://www.figma.com/design/AbC123/Edge-Drop-UI?node-id=1-2"),
            ("Figma · Design".into(), "Edge Drop UI".into())
        );
        assert_eq!(
            card("https://www.notion.so/myteam/Project-Roadmap-0123456789abcdef0123456789abcdef"),
            ("Notion · Page".into(), "Project Roadmap".into())
        );
        assert_eq!(
            card("https://www.npmjs.com/package/@types/react"),
            ("npm · Package".into(), "@types/react".into())
        );
        assert_eq!(
            card("https://arxiv.org/abs/2401.12345"),
            ("arXiv · Paper".into(), "2401.12345".into())
        );
        assert_eq!(card("https://chatgpt.com/g/g-1234").0, "ChatGPT · GPT");
    }

    #[test]
    fn site_names() {
        assert_eq!(
            parse_url_preview("https://raw.githubusercontent.com/user/repo/main/README.md")
                .service_name,
            "GitHub"
        );
        assert_eq!(
            parse_url_preview("https://someone.substack.com/p/the-future-of-work").service_name,
            "Someone"
        );
        assert_eq!(card("https://my-app.vercel.app/").0, "My App · Vercel");
        assert_eq!(
            parse_url_preview("https://www.irctc.co.in/nget/train-search").service_name,
            "IRCTC"
        );
        assert_eq!(
            parse_url_preview("https://subdomain.my-cool-startup.io/").service_name,
            "My Cool Startup"
        );
        assert_eq!(
            parse_url_preview("https://xkcd.com/927/").service_name,
            "XKCD"
        );
    }

    #[test]
    fn local_and_ip() {
        assert_eq!(
            card("http://localhost:3000/dashboard"),
            ("This computer · Port 3000".into(), "Dashboard".into())
        );
        assert_eq!(
            card("http://127.0.0.1:8080/").0,
            "This computer · Port 8080"
        );
        assert_eq!(
            card("http://192.168.1.1/admin"),
            ("Local network".into(), "Admin".into())
        );
        assert_eq!(card("http://printer.local/").0, "Local network");
        assert_eq!(parse_url_preview("http://8.8.8.8/").service_name, "8.8.8.8");
    }

    #[test]
    fn short_links() {
        assert_eq!(
            card("https://bit.ly/3xYzAbC"),
            ("Bitly · Short link".into(), "bit.ly/3xYzAbC".into())
        );
        assert_eq!(card("https://t.co/AbCdEf123").0, "X · Short link");
        assert_eq!(
            card("https://maps.app.goo.gl/AbCdEf123").0,
            "Google Maps · Short link"
        );
        assert_eq!(card("https://amzn.to/3AbCdEf").0, "Amazon · Short link");
    }

    #[test]
    fn redirects_and_clean_links() {
        assert_eq!(
            card("https://www.google.com/url?q=https://example.com/page&sa=D").1,
            "example.com/page"
        );
        assert_eq!(
            clean_link("https://www.google.com/url?q=https://example.com/page&sa=D"),
            "https://example.com/page"
        );
        assert_eq!(
            clean_link("https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2Fa%3Fx%3D1%26utm_source%3Dfb&h=AT0"),
            "https://example.com/a?x=1"
        );
        assert_eq!(
            clean_link("https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fexample.org%2Fdoc&data=05"),
            "https://example.org/doc"
        );
        assert_eq!(
            clean_link("https://www.youtube.com/redirect?event=video_description&q=https%3A%2F%2Fexample.com%2F"),
            "https://example.com/"
        );
        assert_eq!(
            unwrap_redirect("https://example.com/url?q=https://evil.test"),
            None
        );
        assert_eq!(
            clean_link("https://example.com/page?utm_source=x&id=5)"),
            "https://example.com/page?id=5"
        );
        assert_eq!(
            clean_link("(https://example.com/a_(b))"),
            "https://example.com/a_(b)"
        );
        assert_eq!(
            clean_link("https://example.com/end."),
            "https://example.com/end"
        );
    }

    #[test]
    fn readable_links_and_idn() {
        let hi =
            parse_url_preview("https://hi.wikipedia.org/wiki/%E0%A4%AD%E0%A4%BE%E0%A4%B0%E0%A4%A4");
        assert_eq!(hi.title.as_deref(), Some("भारत"));
        assert_eq!(hi.display_url, "hi.wikipedia.org/wiki/भारत");
        let idn = parse_url_preview("https://例子.测试/路径");
        assert_eq!(idn.domain, "例子.测试");
        assert_eq!(idn.display_url, "例子.测试/路径");
        assert_eq!(host_to_unicode("xn--fsqu00a.xn--0zwm56d"), "例子.测试");
        let fake = parse_url_preview("https://xn--80ak6aa92e.com/");
        assert_eq!(fake.domain, "xn--80ak6aa92e.com");
        assert_eq!(fake.service_name, "xn--80ak6aa92e.com");
        assert_eq!(host_to_unicode("xn--80ak6aa92e.com"), "xn--80ak6aa92e.com");
    }

    #[test]
    fn credentials_and_stray_punctuation() {
        assert_eq!(
            parse_url_preview("https://user:pass@example.com/secret").display_url,
            "example.com/secret"
        );
        assert_eq!(card("  https://example.com/trailing-space  ").0, "Example");
        assert_eq!(
            parse_url_preview("https://example.com/page)").display_url,
            "example.com/page"
        );
        assert_eq!(
            external_href("(www.example.com/page)."),
            "https://www.example.com/page"
        );
    }

    #[test]
    fn email_and_phone_links() {
        assert_eq!(
            card("mailto:someone@example.com"),
            ("Email".into(), "someone@example.com".into())
        );
        assert_eq!(
            card("mailto:someone@example.com?subject=Invoice%20March"),
            ("Email".into(), "Invoice March".into())
        );
        assert_eq!(
            card("tel:+919876543210"),
            ("Phone · Call".into(), "+919876543210".into())
        );
    }

    #[test]
    fn weird_urls_never_panic() {
        for w in [
            "",
            " ",
            "https://",
            "http://[::1]:3000/x",
            "https://a..b/",
            "https://example.com/%",
            "ftp://files.example.com/a.zip",
            "file:///C:/x/y.pdf",
            "javascript:alert(1)",
            &format!("https://{}.com", "a".repeat(5000)),
        ] {
            let _ = parse_url_preview(w);
        }
    }
}
