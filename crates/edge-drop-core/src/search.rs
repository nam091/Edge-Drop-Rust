//! Shelf search: every word typed must appear somewhere in the item, in any
//! order, across what it holds (text, file names) and the user's note.
//!
//! Matching ignores case and accents ("resume" finds "Résumé"), and a word
//! also matches with punctuation and spaces taken out on both sides, so
//! "wifi" finds "Wi-Fi" and "e-mail" finds "email".

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Lowercase, accents removed.
pub fn fold_text(s: &str) -> String {
    s.nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Only the letters and digits of a folded string.
fn pack_text(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchWord {
    /// The word folded.
    pub word: String,
    /// Its letters and digits only (empty for a word that is all punctuation).
    pub packed: String,
}

/// The words of a query (empty for an empty one).
pub fn query_words(query: &str) -> Vec<SearchWord> {
    fold_text(query)
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .map(|w| SearchWord {
            word: w.to_string(),
            packed: pack_text(w),
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct SearchText {
    pub folded: String,
    pub packed: String,
}

/// An item's searchable text, folded once.
pub fn search_text<'a>(parts: impl IntoIterator<Item = Option<&'a str>>) -> SearchText {
    let joined: Vec<&str> = parts
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    let folded = fold_text(&joined.join("\n"));
    let packed = pack_text(&folded);
    SearchText { folded, packed }
}

/// True when every word is found in the text.
pub fn matches_words(text: &SearchText, words: &[SearchWord]) -> bool {
    for w in words {
        if text.folded.contains(&w.word) {
            continue;
        }
        if !w.packed.is_empty() && text.packed.contains(&w.packed) {
            continue;
        }
        return false;
    }
    true
}

/// True when `query` matches an item described by `parts` (text, file names, note, title).
pub fn matches_query(query: &str, parts: &[&str]) -> bool {
    let words = query_words(query);
    if words.is_empty() {
        return true;
    }
    let text = search_text(parts.iter().copied().map(Some));
    matches_words(&text, &words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_case_and_accents() {
        assert!(matches_query("resume", &["Résumé final.pdf"]));
        assert!(matches_query("RESUME", &["Résumé final.pdf"]));
    }

    #[test]
    fn ignores_punctuation_and_spaces() {
        assert!(matches_query("wifi", &["Office Wi-Fi password"]));
        assert!(matches_query("email", &["e-mail thread"]));
    }

    #[test]
    fn every_word_must_match_in_any_order() {
        assert!(matches_query("acme invoice", &["Invoice for Acme, March"]));
        assert!(matches_query("invoice acme", &["Invoice for Acme, March"]));
        assert!(!matches_query("acme receipt", &["Invoice for Acme, March"]));
        assert!(matches_query("", &["anything"]));
    }

    #[test]
    fn vietnamese_search() {
        assert!(matches_query("hoa", &["Hóa đơn tháng 3"]));
        assert!(matches_query("hoá", &["Hoa don"]));
    }
}
