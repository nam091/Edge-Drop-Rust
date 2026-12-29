//! Emoji catalog (names, categories, search) backed by the bundled metadata.
//! The 64px Twemoji PNGs live in the app crate and are looked up by `image`.

use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Emoji {
    /// Unified codepoint sequence, e.g. `1F600`.
    pub u: String,
    /// Primary short name, e.g. `grinning`.
    pub s: String,
    /// All short names (aliases for search).
    #[serde(default)]
    pub n: Vec<String>,
    /// Human name, e.g. `GRINNING FACE`.
    pub name: String,
    /// Source category, e.g. `Smileys & Emotion`.
    pub cat: String,
    /// PNG file name under the bundled emoji directory.
    pub img: String,
    #[serde(default)]
    pub order: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmojiCategory {
    /// Stable key used in code and settings.
    pub key: &'static str,
    /// Translation key (`emoji.smileys`, …).
    pub label_key: &'static str,
    /// Source category names that belong to this tab.
    pub sources: &'static [&'static str],
}

pub const CATEGORIES: &[EmojiCategory] = &[
    EmojiCategory {
        key: "smileys",
        label_key: "emoji.smileys",
        sources: &["Smileys & Emotion"],
    },
    EmojiCategory {
        key: "people",
        label_key: "emoji.people",
        sources: &["People & Body"],
    },
    EmojiCategory {
        key: "animals",
        label_key: "emoji.animals",
        sources: &["Animals & Nature"],
    },
    EmojiCategory {
        key: "food",
        label_key: "emoji.food",
        sources: &["Food & Drink"],
    },
    EmojiCategory {
        key: "travel",
        label_key: "emoji.travel",
        sources: &["Travel & Places"],
    },
    EmojiCategory {
        key: "activities",
        label_key: "emoji.activities",
        sources: &["Activities"],
    },
    EmojiCategory {
        key: "objects",
        label_key: "emoji.objects",
        sources: &["Objects"],
    },
    EmojiCategory {
        key: "symbols",
        label_key: "emoji.symbols",
        sources: &["Symbols"],
    },
    EmojiCategory {
        key: "flags",
        label_key: "emoji.flags",
        sources: &["Flags"],
    },
];

static EMOJI_JSON: &str = include_str!("../data/emoji.json");

/// Every emoji that has a bundled Twemoji image, ordered by the dataset order.
pub fn all() -> &'static [Emoji] {
    static ALL: OnceLock<Vec<Emoji>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut list: Vec<Emoji> = serde_json::from_str(EMOJI_JSON).unwrap_or_default();
        list.sort_by_key(|e| e.order);
        list
    })
}

pub fn find_by_unified(unified: &str) -> Option<&'static Emoji> {
    let upper = unified.to_ascii_uppercase();
    all().iter().find(|e| e.u == upper)
}

/// Emojis in one category tab, in dataset order.
pub fn by_category(category_key: &str) -> Vec<&'static Emoji> {
    let Some(cat) = CATEGORIES.iter().find(|c| c.key == category_key) else {
        return Vec::new();
    };
    all()
        .iter()
        .filter(|e| cat.sources.contains(&e.cat.as_str()))
        .collect()
}

/// Search emojis by name or short name; empty query returns nothing.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(i64, &'static Emoji)> = Vec::new();
    for emoji in all() {
        let hay_names: Vec<String> = emoji
            .n
            .iter()
            .chain(std::iter::once(&emoji.s))
            .map(|s| s.to_ascii_lowercase().replace(['_', '-'], " "))
            .collect();
        let name_lower = emoji.name.to_ascii_lowercase();
        let mut score = 0i64;
        let mut all_match = true;
        for term in &terms {
            let mut matched = false;
            for h in &hay_names {
                if h == term {
                    score += 12;
                    matched = true;
                } else if h.starts_with(term) {
                    score += 8;
                    matched = true;
                } else if h.contains(term) {
                    score += 4;
                    matched = true;
                }
            }
            if name_lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w == *term)
            {
                score += 3;
                matched = true;
            } else if name_lower.contains(term) {
                score += 1;
                matched = true;
            }
            if !matched {
                all_match = false;
                break;
            }
        }
        if all_match {
            scored.push((score, emoji));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.order.cmp(&b.1.order)));
    scored.into_iter().map(|(_, e)| e).collect()
}

/// The Unicode string for an emoji (from its unified codepoints).
pub fn glyph_string(emoji: &Emoji) -> String {
    emoji
        .u
        .split('-')
        .filter_map(|hex| u32::from_str_radix(hex, 16).ok())
        .filter_map(char::from_u32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_loads() {
        assert!(all().len() > 1500);
        assert!(!by_category("smileys").is_empty());
        assert!(!by_category("flags").is_empty());
        assert!(by_category("nope").is_empty());
    }

    #[test]
    fn searches_by_name() {
        let hits = search("grinning");
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|e| e.s == "grinning"));
        assert!(search("heart eyes").iter().any(|e| e.s == "heart_eyes"));
        assert!(search("").is_empty());
    }

    #[test]
    fn glyph_from_unified() {
        let e = find_by_unified("1F600").unwrap();
        assert_eq!(glyph_string(e), "😀");
    }
}
