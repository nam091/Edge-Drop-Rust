//! Domain types shared by the store, the platform layer and the UI.
//!
//! Items are serialized to the on-disk index (`items.json`) and kept in memory
//! while the app runs. Images live in separate PNG files referenced by
//! `image_id`; large text payloads live in `payloads/<id>.txt`.

use serde::{Deserialize, Serialize};

/// Maximum number of sub-items that may live in a single stack/bundle.
pub const MAX_STACK: usize = 10;

/// Longest text kept verbatim in the index before it is moved to a payload file.
pub const PREVIEW_TEXT_CHARS: usize = 300;

/// Text longer than this is truncated on capture.
pub const MAX_TEXT_CHARS: usize = 500_000;

/// Longest HTML payload kept on an item for rich paste.
pub const MAX_ITEM_HTML_CHARS: usize = 32_768;

/// Smallest/largest history limit accepted from the settings UI.
pub const HISTORY_LIMIT_MIN: u32 = 50;
pub const HISTORY_LIMIT_MAX: u32 = 2000;

/// Bounds of the hover open-delay slider (ms).
pub const HOVER_OPEN_DELAY_MIN: u32 = 0;
pub const HOVER_OPEN_DELAY_MAX: u32 = 1000;
pub const HOVER_OPEN_DELAY_STEP: u32 = 50;

/// How a clipboard bitmap was captured.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImageSource {
    Screenshot,
    Image,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImageFields {
    pub image_id: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ImageSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
}

impl ImageFields {
    pub fn new(image_id: impl Into<String>, width: u32, height: u32, bytes: u64) -> Self {
        Self {
            image_id: image_id.into(),
            width,
            height,
            bytes,
            ext: Some("png".to_string()),
            source: None,
            file_name: None,
        }
    }
}

/// Display metadata for a single file inside a `files` bundle.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    #[serde(default)]
    pub ext: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub is_image: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_directory: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// Payload of a clipboard item.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ItemData {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        html: Option<String>,
        #[serde(rename = "isUrl", default)]
        is_url: bool,
        #[serde(rename = "isColor", default)]
        is_color: bool,
        #[serde(rename = "hasFullPayload", default)]
        has_full_payload: bool,
        #[serde(
            rename = "previewText",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        preview_text: Option<String>,
        #[serde(rename = "linkTitle", default, skip_serializing_if = "Option::is_none")]
        link_title: Option<String>,
    },
    Image {
        #[serde(rename = "imageId")]
        image_id: String,
        #[serde(default)]
        width: u32,
        #[serde(default)]
        height: u32,
        #[serde(default)]
        bytes: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ext: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<ImageSource>,
        #[serde(rename = "fileName", default, skip_serializing_if = "Option::is_none")]
        file_name: Option<String>,
    },
    ImageCollection {
        #[serde(default)]
        images: Vec<ImageFields>,
    },
    Files {
        #[serde(default)]
        paths: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        entries: Vec<FileEntry>,
    },
}

impl ItemData {
    pub fn text(
        text: impl Into<String>,
        html: Option<String>,
        is_url: bool,
        is_color: bool,
    ) -> Self {
        ItemData::Text {
            text: text.into(),
            html,
            is_url,
            is_color,
            has_full_payload: false,
            preview_text: None,
            link_title: None,
        }
    }

    pub fn image(fields: ImageFields) -> Self {
        ItemData::Image {
            image_id: fields.image_id,
            width: fields.width,
            height: fields.height,
            bytes: fields.bytes,
            ext: fields.ext,
            source: fields.source,
            file_name: fields.file_name,
        }
    }

    pub fn kind_str(&self) -> &'static str {
        match self {
            ItemData::Text { .. } => "text",
            ItemData::Image { .. } => "image",
            ItemData::ImageCollection { .. } => "image-collection",
            ItemData::Files { .. } => "files",
        }
    }

    pub fn as_image_fields(&self) -> Option<ImageFields> {
        match self {
            ItemData::Image {
                image_id,
                width,
                height,
                bytes,
                ext,
                source,
                file_name,
            } => Some(ImageFields {
                image_id: image_id.clone(),
                width: *width,
                height: *height,
                bytes: *bytes,
                ext: ext.clone(),
                source: *source,
                file_name: file_name.clone(),
            }),
            _ => None,
        }
    }

    pub fn image_fields_vec(&self) -> Vec<ImageFields> {
        match self {
            ItemData::Image { .. } => self.as_image_fields().into_iter().collect(),
            ItemData::ImageCollection { images } => images.clone(),
            _ => Vec::new(),
        }
    }
}

/// A single clipboard entry.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub data: ItemData,
    /// Unix epoch milliseconds of the moment the item was captured.
    #[serde(default)]
    pub captured_at: i64,
    #[serde(default)]
    pub hit_count: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl ClipboardItem {
    pub fn is_kept(&self) -> bool {
        self.pinned || self.note.as_deref().is_some_and(|n| !n.is_empty())
    }
}

/// Section the shelf groups items into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemSection {
    Pinned,
    Shelf,
}

/// Type filter selected in the shelf header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeFilter {
    All,
    Text,
    Links,
    Images,
    Files,
    Colors,
}

impl TypeFilter {
    pub const ALL: [TypeFilter; 6] = [
        TypeFilter::All,
        TypeFilter::Text,
        TypeFilter::Links,
        TypeFilter::Images,
        TypeFilter::Files,
        TypeFilter::Colors,
    ];

    pub fn key(self) -> &'static str {
        match self {
            TypeFilter::All => "all",
            TypeFilter::Text => "text",
            TypeFilter::Links => "links",
            TypeFilter::Images => "images",
            TypeFilter::Files => "files",
            TypeFilter::Colors => "colors",
        }
    }
}

/// Outcome of a merge attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeResult {
    pub ok: bool,
    pub reason: Option<MergeFailReason>,
    /// Translation key resolved by the UI, e.g. `toast.mergeImagesFull`.
    pub message: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeFailReason {
    Full,
    Incompatible,
    NotFound,
}

impl MergeResult {
    pub fn ok() -> Self {
        Self {
            ok: true,
            reason: None,
            message: None,
        }
    }

    pub fn fail(reason: MergeFailReason, message: &str) -> Self {
        Self {
            ok: false,
            reason: Some(reason),
            message: Some(message.to_string()),
        }
    }
}

/// Request that narrows an action to one sub-item of a bundle.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragRequest {
    pub id: String,
    pub paths: Option<Vec<String>>,
    pub image_id: Option<String>,
    pub split_placement_after: bool,
}

/// A monitor as reported by the platform layer.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub id: i64,
    pub bounds: Rect,
    pub work_area: Rect,
    pub is_primary: bool,
    pub name: String,
    pub scale_factor: f64,
}

/// Rectangle in screen (work-area) coordinates, CSS pixels.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

/// Display metadata for a link card, worked out offline from the URL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlPreviewInfo {
    pub url: String,
    pub clean_url: String,
    pub display_url: String,
    pub domain: String,
    pub root_domain: String,
    pub service_name: String,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub display_path: String,
}
