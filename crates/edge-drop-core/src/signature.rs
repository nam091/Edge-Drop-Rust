//! Stable, content-based keys used for item deduplication.
//!
//! The store's dedup index and the clipboard watcher agree on identity through
//! these functions, so re-copying the same content bumps `hit_count` instead of
//! adding a clone.

use crate::model::ItemData;

/// Signature used by the history store (`text|…`, `image|…`, …).
pub fn content_signature(data: &ItemData) -> String {
    match data {
        ItemData::Text { text, .. } => format!("text|{text}"),
        ItemData::Image {
            image_id,
            width,
            height,
            bytes,
            ..
        } => {
            if *bytes > 0 {
                format!("image|{width}x{height}|{bytes}")
            } else {
                format!("image|{image_id}")
            }
        }
        ItemData::ImageCollection { images } => {
            let parts: Vec<String> = images
                .iter()
                .map(|img| {
                    let size = if img.bytes > 0 {
                        img.bytes.to_string()
                    } else {
                        img.image_id.clone()
                    };
                    format!("{}x{}|{}", img.width, img.height, size)
                })
                .collect();
            format!("image-collection|{}", parts.join(","))
        }
        ItemData::Files { paths, .. } => format!("files|{}", paths.join("\n")),
    }
}

/// True when a live clipboard fingerprint (`text:…`, `files:…`, `image:WxH:…`,
/// optionally prefixed with `seq:<n>:`) describes the same content as `data`.
pub fn signature_matches_item(sig: &str, data: &ItemData, full_text: Option<&str>) -> bool {
    let bare = strip_seq_prefix(sig);
    match data {
        ItemData::Text {
            text,
            has_full_payload,
            ..
        } => {
            let body = match full_text {
                Some(t) if !t.is_empty() => t,
                _ => text.as_str(),
            };
            if bare == format!("text:{body}") {
                return true;
            }
            // Long items store only a 300-char preview; the clipboard still has the full string.
            if *has_full_payload && !text.is_empty() && bare.starts_with(&format!("text:{text}")) {
                return true;
            }
            false
        }
        ItemData::Files { paths, .. } => bare == format!("files:{}", paths.join("\n")),
        ItemData::Image { width, height, .. } => {
            bare.starts_with(&format!("image:{width}x{height}:"))
        }
        ItemData::ImageCollection { .. } => bare.starts_with("image:"),
    }
}

fn strip_seq_prefix(sig: &str) -> &str {
    if let Some(rest) = sig.strip_prefix("seq:") {
        if let Some((digits, tail)) = rest.split_once(':') {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return tail;
            }
        }
    }
    sig
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ImageFields, ItemData};

    #[test]
    fn text_signature() {
        let d = ItemData::text("hello", None, false, false);
        assert_eq!(content_signature(&d), "text|hello");
    }

    #[test]
    fn image_signature_uses_bytes_then_id() {
        let with_bytes = ItemData::image(ImageFields::new("abc", 100, 50, 1234));
        assert_eq!(content_signature(&with_bytes), "image|100x50|1234");
        let no_bytes = ItemData::image(ImageFields::new("abc", 100, 50, 0));
        assert_eq!(content_signature(&no_bytes), "image|abc");
    }

    #[test]
    fn signature_matches_strips_sequence_prefix() {
        let d = ItemData::text("hello world", None, false, false);
        assert!(signature_matches_item("seq:42:text:hello world", &d, None));
        assert!(!signature_matches_item("seq:42:text:other", &d, None));
    }

    #[test]
    fn signature_matches_long_text_preview() {
        let d = ItemData::Text {
            text: "first 300 chars".into(),
            html: None,
            is_url: false,
            is_color: false,
            has_full_payload: true,
            preview_text: Some("first 300 chars".into()),
            link_title: None,
        };
        assert!(signature_matches_item(
            "text:first 300 chars and the rest",
            &d,
            None
        ));
    }
}
