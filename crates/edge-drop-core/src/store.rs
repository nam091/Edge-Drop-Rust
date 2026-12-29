//! In-memory + on-disk store for clipboard history.
//!
//! Responsibilities:
//!   - Keep an ordered list (most recent first) of [`ClipboardItem`].
//!   - Deduplicate by content signature so re-copies bump `hit_count` instead
//!     of adding a clone.
//!   - Enforce a size cap, evicting the oldest items that aren't kept (pinned
//!     or noted).
//!   - Persist the index to JSON (optionally encrypted by the platform, e.g.
//!     Windows DPAPI) and image bytes to per-item PNG files.
//!   - Keep large text payloads in separate files with a 300-character preview
//!     in the index.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::{json, Value};

use crate::file_kind::is_image_path;
use crate::format::basename;
use crate::ids::{create_id_at, now_ms};
use crate::link_text::link_title_from_html;
use crate::model::{
    ClipboardItem, DragRequest, FileEntry, ItemData, MergeFailReason, MergeResult,
    MAX_ITEM_HTML_CHARS, MAX_STACK, MAX_TEXT_CHARS, PREVIEW_TEXT_CHARS,
};
use crate::signature::{content_signature, signature_matches_item};

pub const NOTE_MAX: usize = 120;

/// Optional at-rest encryption for the index (DPAPI on Windows).
pub trait StoreCrypto: Send + Sync {
    fn encrypt(&self, plain: &[u8]) -> Option<Vec<u8>>;
    fn decrypt(&self, cipher: &[u8]) -> Option<Vec<u8>>;
}

/// Flatten a note to one line: control characters and runs of whitespace
/// become a single space, trimmed, at most [`NOTE_MAX`] characters.
pub fn normalize_note(value: Option<&str>) -> Option<String> {
    let value = value?;
    let flat: String = value
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed: String = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped: String = collapsed.chars().take(NOTE_MAX).collect();
    let out = clipped.trim().to_string();
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Two notes as one (merging cards): both, once each, joined with " · ".
pub fn join_notes(a: Option<&str>, b: Option<&str>) -> Option<String> {
    match (a, b) {
        (None, None) => None,
        (Some(a), None) => normalize_note(Some(a)),
        (None, Some(b)) => normalize_note(Some(b)),
        (Some(a), Some(b)) => {
            if a.to_lowercase() == b.to_lowercase() {
                normalize_note(Some(a))
            } else {
                normalize_note(Some(&format!("{a} · {b}")))
            }
        }
    }
}

/// The note for an item saved before notes replaced labels and tags.
pub fn note_from_legacy(label: Option<&str>, tags: Option<&[String]>) -> Option<String> {
    let words = tags
        .map(|tags| {
            tags.iter()
                .map(|t| t.trim_start_matches('#').trim().to_string())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    join_notes(
        normalize_note(label).as_deref(),
        normalize_note(Some(&words)).as_deref(),
    )
}

/// What happened when adding content to the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    /// A brand-new item was created.
    Added { id: String },
    /// Existing content was bumped to the top and its hit count incremented.
    Bumped { id: String },
}

pub struct ItemStore {
    items: Vec<ClipboardItem>,
    sig_to_id: HashMap<String, String>,
    root: PathBuf,
    crypto: Option<Box<dyn StoreCrypto + Send + Sync>>,
    index_unreadable: bool,
    index_encrypted: bool,
}

impl ItemStore {
    pub fn new(
        root: impl Into<PathBuf>,
        crypto: Option<Box<dyn StoreCrypto + Send + Sync>>,
    ) -> Self {
        Self {
            items: Vec::new(),
            sig_to_id: HashMap::new(),
            root: root.into(),
            crypto,
            index_unreadable: false,
            index_encrypted: false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn images_dir(&self) -> PathBuf {
        self.root.join("images")
    }

    pub fn payloads_dir(&self) -> PathBuf {
        self.root.join("payloads")
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.root.join("temp")
    }

    pub fn index_file(&self) -> PathBuf {
        self.root.join("items.json")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.images_dir())?;
        fs::create_dir_all(self.payloads_dir())?;
        fs::create_dir_all(self.temp_dir())?;
        Ok(())
    }

    pub fn items(&self) -> &[ClipboardItem] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&ClipboardItem> {
        self.items.iter().find(|it| it.id == id)
    }

    pub fn index_unreadable(&self) -> bool {
        self.index_unreadable
    }

    /* ------------------------------ loading ------------------------------ */

    /// Load persisted state from disk. Called once at startup.
    pub fn load(&mut self) {
        self.index_unreadable = false;
        self.index_encrypted = false;
        self.items.clear();
        let file = self.index_file();
        if file.exists() {
            match read_file_retrying(&file) {
                Ok(raw) => self.load_index(&file, &raw),
                Err(_) => {
                    // Could not even read it (held by another process, no access):
                    // leave it alone this session.
                    self.index_unreadable = true;
                }
            }
        }
        self.rebuild_index();
        if !self.index_unreadable {
            self.merge_set_aside(&file);
        }
    }

    fn load_index(&mut self, file: &Path, raw: &[u8]) {
        if String::from_utf8_lossy(raw).trim().is_empty() {
            return;
        }
        let read = self.read_index(raw);
        if read.encrypted {
            self.index_encrypted = true;
        }
        let Some(mut items) = read.items else {
            self.set_aside_unreadable(file, raw);
            return;
        };
        let upgraded = upgrade_items(&mut items, &self.payloads_dir());
        self.items = items;
        // Auto-migrate legacy plain JSON: keep a backup and persist in the
        // current (encrypted when available) shape.
        if read.plain || upgraded {
            let backup = PathBuf::from(format!("{}.v1.bak", file.display()));
            if !backup.exists() {
                let _ = fs::write(&backup, raw);
            }
            self.persist_sync();
        }
    }

    fn read_index(&self, raw: &[u8]) -> ReadIndex {
        let text = String::from_utf8_lossy(raw);
        let Ok(parsed) = serde_json::from_str::<Value>(text.trim()) else {
            return ReadIndex::default();
        };
        let parse_items = |index: &Value| -> Option<Vec<ClipboardItem>> {
            let arr = index.get("items")?.as_array()?;
            let mut items = Vec::new();
            for value in arr {
                if let Ok(item) = serde_json::from_value::<ClipboardItem>(value.clone()) {
                    if !item.id.is_empty() {
                        items.push(item);
                    }
                }
            }
            Some(items)
        };
        if parsed.get("encrypted").and_then(|v| v.as_bool()) == Some(true) {
            let mut items = None;
            if let Some(payload) = parsed.get("payload").and_then(|v| v.as_str()) {
                if let Some(crypto) = &self.crypto {
                    if let Ok(cipher) = base64::engine::general_purpose::STANDARD.decode(payload) {
                        if let Some(plain) = crypto.decrypt(&cipher) {
                            if let Ok(index) = serde_json::from_slice::<Value>(&plain) {
                                items = parse_items(&index);
                            }
                        }
                    }
                }
            }
            return ReadIndex {
                items,
                encrypted: true,
                plain: false,
            };
        }
        if parsed.get("items").and_then(|v| v.as_array()).is_some() {
            return ReadIndex {
                items: parse_items(&parsed),
                encrypted: false,
                plain: true,
            };
        }
        ReadIndex::default()
    }

    /// The saved history is there but this launch cannot read it. Set a
    /// byte-for-byte copy aside first; only once that copy is safe does this
    /// session start a new history.
    fn set_aside_unreadable(&mut self, file: &Path, raw: &[u8]) {
        let copy = PathBuf::from(format!("{}.unreadable-{}.bak", file.display(), now_ms()));
        let ok = fs::write(&copy, raw)
            .and_then(|_| fs::read(&copy))
            .map(|check| check == raw)
            .unwrap_or(false);
        if !ok {
            self.index_unreadable = true;
        }
    }

    /// Merge back histories set aside because a launch could not read them.
    fn merge_set_aside(&mut self, file: &Path) {
        let Some(dir) = file.parent() else {
            return;
        };
        let base = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| {
                (n.starts_with(&format!("{base}.unreadable-")) && n.ends_with(".bak"))
                    || n.starts_with(&format!("{base}.corrupted."))
            })
            .collect();
        names.sort();
        for name in names {
            let copy = dir.join(&name);
            let Ok(raw) = fs::read(&copy) else {
                continue;
            };
            let read = self.read_index(&raw);
            let Some(mut back) = read.items else {
                continue;
            };
            let here: HashSet<String> = self.items.iter().map(|it| it.id.clone()).collect();
            back.retain(|it| !here.contains(&it.id));
            upgrade_items(&mut back, &self.payloads_dir());
            let fresh: Vec<ClipboardItem> = back
                .into_iter()
                .filter(|it| !self.sig_to_id.contains_key(&self.signature_of(it)))
                .collect();
            if !fresh.is_empty() {
                self.items.extend(fresh);
                self.items.sort_by_key(|it| Reverse(it.captured_at));
                self.rebuild_index();
            }
            if !self.persist_sync() {
                break;
            }
            let _ = fs::remove_file(&copy);
        }
    }

    fn signature_of(&self, item: &ClipboardItem) -> String {
        match &item.data {
            ItemData::Text {
                has_full_payload: true,
                ..
            } => {
                let full = self.get_full_text(&item.id);
                content_signature(&ItemData::text(full, None, false, false))
            }
            other => content_signature(other),
        }
    }

    fn rebuild_index(&mut self) {
        self.sig_to_id.clear();
        let entries: Vec<(String, String)> = self
            .items
            .iter()
            .map(|it| (self.signature_of(it), it.id.clone()))
            .collect();
        for (sig, id) in entries {
            self.sig_to_id.insert(sig, id);
        }
    }

    /* ----------------------------- persisting ---------------------------- */

    /// Persist the current index to disk. Returns true when written.
    pub fn persist_sync(&mut self) -> bool {
        if self.index_unreadable {
            return false;
        }
        let index_obj = json!({ "items": self.items });
        let json_str = match serde_json::to_string(&index_obj) {
            Ok(s) => s,
            Err(_) => return false,
        };
        let file = self.index_file();
        if let Some(parent) = file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Some(crypto) = &self.crypto {
            if let Some(cipher) = crypto.encrypt(json_str.as_bytes()) {
                let envelope = json!({
                    "v": 2,
                    "encrypted": true,
                    "payload": base64::engine::general_purpose::STANDARD.encode(cipher),
                });
                let ok = write_file_atomic(&file, envelope.to_string().as_bytes()).is_ok();
                if ok {
                    self.index_encrypted = true;
                }
                return ok;
            }
        }
        if self.index_encrypted {
            // Never trade encrypted history for a plain copy.
            return false;
        }
        write_file_atomic(&file, json_str.as_bytes()).is_ok()
    }

    /* ------------------------------ mutations ---------------------------- */

    /// Add or refresh a piece of content. Returns what happened and any items
    /// evicted by the history limit.
    pub fn add(
        &mut self,
        mut data: ItemData,
        limit: u32,
        now: i64,
        image_png: Option<&[u8]>,
    ) -> (AddOutcome, Vec<ClipboardItem>) {
        if let ItemData::Text { text, .. } = &mut data {
            if text.chars().count() > MAX_TEXT_CHARS {
                *text = text.chars().take(500_000).collect();
            }
        }
        // Fill in image byte length from the PNG bytes when the caller had only a placeholder.
        if let ItemData::Image { bytes, ext, .. } = &mut data {
            if *bytes == 0 {
                if let Some(png) = image_png {
                    *bytes = png.len() as u64;
                    if ext.is_none() {
                        *ext = Some("png".into());
                    }
                }
            }
        }
        // A link copied with its page title (browsers put `<a href>Title</a>` in the html).
        if let ItemData::Text {
            text,
            html,
            is_url: true,
            link_title,
            ..
        } = &mut data
        {
            if link_title.is_none() {
                if let Some(title) = link_title_from_html(html.as_deref(), text.trim()) {
                    *link_title = Some(title);
                }
            }
        }
        let sig = content_signature(&data);

        if let Some(existing_id) = self.sig_to_id.get(&sig).cloned() {
            if let Some(idx) = self.items.iter().position(|it| it.id == existing_id) {
                let mut updated = self.items.remove(idx);
                updated.hit_count = updated.hit_count.saturating_add(1);
                updated.captured_at = now;
                if let (
                    ItemData::Text {
                        link_title: Some(new_title),
                        ..
                    },
                    ItemData::Text {
                        link_title: old_title,
                        ..
                    },
                ) = (&data, &mut updated.data)
                {
                    if old_title.is_none() {
                        *old_title = Some(new_title.clone());
                    }
                }
                self.items.insert(0, updated);
                self.persist_sync();
                return (AddOutcome::Bumped { id: existing_id }, Vec::new());
            }
        }

        let id = create_id_at(now);
        let mut final_data = data;
        if let ItemData::Text {
            text,
            html,
            has_full_payload,
            preview_text,
            ..
        } = &mut final_data
        {
            if html
                .as_ref()
                .is_some_and(|h| h.chars().count() > MAX_ITEM_HTML_CHARS)
            {
                *html = None;
            }
            if text.chars().count() > PREVIEW_TEXT_CHARS {
                let _ = self.write_text_payload(&id, text);
                let preview: String = text.chars().take(PREVIEW_TEXT_CHARS).collect();
                *has_full_payload = true;
                *preview_text = Some(preview.clone());
                *text = preview;
            }
        }
        if let ItemData::Image { image_id, ext, .. } = &final_data {
            if let Some(png) = image_png {
                self.stage_image_bytes(image_id, png, ext.as_deref().unwrap_or("png"));
            }
        }
        let item = ClipboardItem {
            id: id.clone(),
            data: final_data,
            captured_at: now,
            hit_count: 1,
            pinned: false,
            note: None,
        };
        self.items.insert(0, item);
        self.sig_to_id.insert(sig, id.clone());
        let mut removed = Vec::new();
        self.trim(limit as usize, &mut removed);
        self.persist_sync();
        (AddOutcome::Added { id }, removed)
    }

    /// Enforce the size cap by evicting the oldest items that aren't kept.
    fn trim(&mut self, limit: usize, removed: &mut Vec<ClipboardItem>) {
        if self.items.len() <= limit {
            return;
        }
        let mut need = self.items.len() - limit;
        let mut survivors: Vec<ClipboardItem> = Vec::with_capacity(self.items.len());
        let mut evicted: Vec<ClipboardItem> = Vec::new();
        let all = std::mem::take(&mut self.items);
        for item in all.into_iter().rev() {
            if need > 0 && !item.is_kept() {
                let sig = self.signature_of(&item);
                self.sig_to_id.remove(&sig);
                self.cleanup_item_files(&item);
                evicted.push(item);
                need -= 1;
            } else {
                survivors.push(item);
            }
        }
        survivors.reverse();
        self.items = survivors;
        evicted.reverse();
        removed.extend(evicted);
    }

    fn cleanup_item_files(&self, item: &ClipboardItem) {
        match &item.data {
            ItemData::Image { image_id, .. } => self.remove_image_file(image_id),
            ItemData::ImageCollection { images } => {
                for img in images {
                    self.remove_image_file(&img.image_id);
                }
            }
            ItemData::Text { .. } => self.remove_text_payload(&item.id),
            ItemData::Files { .. } => {}
        }
    }

    /// Touch an item (e.g. on paste): bump hit count and timestamp; unpinned
    /// items move to the front when `move_to_top` is set.
    pub fn touch(&mut self, id: &str, now: i64, move_to_top: bool) -> bool {
        let Some(idx) = self.items.iter().position(|it| it.id == id) else {
            return false;
        };
        let pinned = self.items[idx].pinned;
        if !pinned && move_to_top {
            let mut item = self.items.remove(idx);
            item.hit_count = item.hit_count.saturating_add(1);
            item.captured_at = now;
            self.items.insert(0, item);
        } else {
            let item = &mut self.items[idx];
            item.hit_count = item.hit_count.saturating_add(1);
            item.captured_at = now;
        }
        self.persist_sync();
        true
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> bool {
        let Some(item) = self.items.iter_mut().find(|it| it.id == id) else {
            return false;
        };
        item.pinned = pinned;
        self.persist_sync();
        true
    }

    /// Set or clear an item's note (normalized here).
    pub fn set_note(&mut self, id: &str, note: Option<&str>) -> bool {
        let Some(item) = self.items.iter_mut().find(|it| it.id == id) else {
            return false;
        };
        item.note = normalize_note(note);
        self.persist_sync();
        true
    }

    pub fn delete(&mut self, id: &str) -> Option<ClipboardItem> {
        let idx = self.items.iter().position(|it| it.id == id)?;
        let removed = self.items.remove(idx);
        let sig = self.signature_of(&removed);
        self.sig_to_id.remove(&sig);
        self.cleanup_item_files(&removed);
        self.persist_sync();
        Some(removed)
    }

    pub fn delete_batch(&mut self, ids: &[String]) -> Vec<ClipboardItem> {
        if ids.is_empty() {
            return Vec::new();
        }
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        let all = std::mem::take(&mut self.items);
        for item in all {
            if set.contains(item.id.as_str()) {
                let sig = self.signature_of(&item);
                self.sig_to_id.remove(&sig);
                self.cleanup_item_files(&item);
                removed.push(item);
            } else {
                kept.push(item);
            }
        }
        self.items = kept;
        self.persist_sync();
        removed
    }

    /// Remove everything that isn't kept (pinned or noted).
    pub fn clear_unpinned(&mut self) -> Vec<ClipboardItem> {
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        let all = std::mem::take(&mut self.items);
        for item in all {
            if item.is_kept() {
                kept.push(item);
            } else {
                let sig = self.signature_of(&item);
                self.sig_to_id.remove(&sig);
                self.cleanup_item_files(&item);
                removed.push(item);
            }
        }
        self.items = kept;
        self.persist_sync();
        removed
    }

    /// Remove non-kept items captured within the last `hours` hours.
    pub fn clear_recent(&mut self, hours: u32, now: i64) -> Vec<ClipboardItem> {
        if hours == 0 {
            return Vec::new();
        }
        let cutoff = now - hours as i64 * 3_600_000;
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        let all = std::mem::take(&mut self.items);
        for item in all {
            if item.is_kept() || item.captured_at < cutoff {
                kept.push(item);
            } else {
                let sig = self.signature_of(&item);
                self.sig_to_id.remove(&sig);
                self.cleanup_item_files(&item);
                removed.push(item);
            }
        }
        self.items = kept;
        self.persist_sync();
        removed
    }

    /// Remove non-kept items older than `hours` hours. Returns true when anything was removed.
    pub fn prune_expired(&mut self, hours: u32, now: i64) -> bool {
        if hours == 0 {
            return false;
        }
        let cutoff = now - hours as i64 * 3_600_000;
        let mut kept = Vec::new();
        let mut expired = Vec::new();
        let all = std::mem::take(&mut self.items);
        for item in all {
            if item.is_kept() || item.captured_at >= cutoff {
                kept.push(item);
            } else {
                let sig = self.signature_of(&item);
                self.sig_to_id.remove(&sig);
                self.cleanup_item_files(&item);
                expired.push(item);
            }
        }
        if expired.is_empty() {
            self.items = kept;
            return false;
        }
        self.items = kept;
        self.persist_sync();
        true
    }

    /// Merge one item into another (stacking files or images).
    pub fn merge(&mut self, source_id: &str, target_id: &str, now: i64) -> MergeResult {
        if source_id == target_id {
            return MergeResult {
                ok: false,
                reason: None,
                message: None,
            };
        }
        let Some(src_idx) = self.items.iter().position(|x| x.id == source_id) else {
            return MergeResult::fail(MergeFailReason::NotFound, "toast.mergeIncompatible");
        };
        let Some(tgt_idx) = self.items.iter().position(|x| x.id == target_id) else {
            return MergeResult::fail(MergeFailReason::NotFound, "toast.mergeIncompatible");
        };
        let src = self.items[src_idx].clone();
        let tgt = self.items[tgt_idx].clone();

        if matches!(src.data, ItemData::Text { .. }) || matches!(tgt.data, ItemData::Text { .. }) {
            return MergeResult::fail(MergeFailReason::Incompatible, "toast.mergeTextLinks");
        }

        let new_data: Option<ItemData> = if is_pure_image(&src) && is_pure_image(&tgt) {
            let tgt_images = tgt.data.image_fields_vec();
            let src_images = src.data.image_fields_vec();
            let mut combined = tgt_images;
            for img in src_images {
                if !combined.iter().any(|i| i.image_id == img.image_id) {
                    combined.push(img);
                }
            }
            if combined.len() > MAX_STACK {
                return MergeResult::fail(MergeFailReason::Full, "toast.mergeImagesFull");
            }
            Some(ItemData::ImageCollection { images: combined })
        } else if !matches!(src.data, ItemData::Text { .. })
            && !matches!(tgt.data, ItemData::Text { .. })
        {
            let tgt_paths = self.item_paths(&tgt);
            let src_paths = self.item_paths(&src);
            let mut combined = tgt_paths;
            for p in src_paths {
                if !combined.contains(&p) {
                    combined.push(p);
                }
            }
            if combined.len() > MAX_STACK {
                return MergeResult::fail(MergeFailReason::Full, "toast.mergeFilesFull");
            }
            Some(ItemData::Files {
                paths: combined,
                entries: Vec::new(),
            })
        } else {
            None
        };
        let Some(new_data) = new_data else {
            return MergeResult::fail(MergeFailReason::Incompatible, "toast.mergeIncompatible");
        };

        let old_tgt_sig = content_signature(&self.items[tgt_idx].data);
        let old_src_sig = content_signature(&self.items[src_idx].data);
        self.sig_to_id.remove(&old_tgt_sig);
        let new_sig = content_signature(&new_data);
        {
            let target = &mut self.items[tgt_idx];
            target.data = new_data;
            target.captured_at = now;
            if let Some(src_note) = src.note.as_deref() {
                target.note = join_notes(target.note.as_deref(), Some(src_note));
            }
        }
        self.sig_to_id.insert(new_sig, target_id.to_string());
        self.sig_to_id.remove(&old_src_sig);
        self.items.remove(src_idx);
        self.rebuild_index();
        self.persist_sync();
        MergeResult::ok()
    }

    fn item_paths(&self, item: &ClipboardItem) -> Vec<String> {
        match &item.data {
            ItemData::Files { paths, .. } => paths.clone(),
            ItemData::Image { image_id, ext, .. } => vec![self
                .image_path(image_id, ext.as_deref())
                .to_string_lossy()
                .to_string()],
            ItemData::ImageCollection { images } => images
                .iter()
                .map(|img| {
                    self.image_path(&img.image_id, img.ext.as_deref())
                        .to_string_lossy()
                        .to_string()
                })
                .collect(),
            ItemData::Text { .. } => Vec::new(),
        }
    }

    /// Remove a sub-item from a bundle.
    pub fn remove_subitem(&mut self, req: &DragRequest) -> bool {
        let Some(source_idx) = self.items.iter().position(|i| i.id == req.id) else {
            return false;
        };
        let mut removed_image: Option<String> = None;
        match &mut self.items[source_idx].data {
            ItemData::ImageCollection { images } => {
                let Some(image_id) = req.image_id.as_deref() else {
                    return false;
                };
                let Some(img_idx) = images.iter().position(|i| i.image_id == image_id) else {
                    return false;
                };
                let removed = images.remove(img_idx);
                let remaining = images.len();
                if remaining == 1 {
                    let single = images[0].clone();
                    self.items[source_idx].data = ItemData::image(single);
                } else if remaining == 0 {
                    self.items.remove(source_idx);
                }
                removed_image = Some(removed.image_id);
            }
            ItemData::Files { paths, entries } => {
                let Some(target_paths) = req.paths.as_ref().filter(|p| !p.is_empty()) else {
                    return false;
                };
                paths.retain(|p| !target_paths.contains(p));
                entries.clear();
                if paths.is_empty() {
                    self.items.remove(source_idx);
                }
            }
            _ => return false,
        }
        if let Some(image_id) = removed_image {
            self.remove_image_file(&image_id);
        }
        self.rebuild_index();
        self.persist_sync();
        true
    }

    /// Split a sub-item out of a bundle into a new standalone item.
    pub fn split(&mut self, req: &DragRequest, now: i64) -> bool {
        let Some(source_idx) = self.items.iter().position(|i| i.id == req.id) else {
            return false;
        };
        let placement = if req.split_placement_after {
            source_idx + 1
        } else {
            source_idx
        };
        match self.items[source_idx].data.clone() {
            ItemData::ImageCollection { mut images } => {
                let Some(image_id) = req.image_id.as_deref() else {
                    return false;
                };
                let Some(img_idx) = images.iter().position(|i| i.image_id == image_id) else {
                    return false;
                };
                let target_img = images.remove(img_idx);
                if images.len() == 1 {
                    let single = images[0].clone();
                    self.items[source_idx].data = ItemData::image(single);
                } else if images.is_empty() {
                    self.items.remove(source_idx);
                } else {
                    self.items[source_idx].data = ItemData::ImageCollection { images };
                }
                let insert_at = placement.min(self.items.len());
                let new_item = ClipboardItem {
                    id: create_id_at(now),
                    data: ItemData::image(target_img),
                    captured_at: now,
                    hit_count: 1,
                    pinned: false,
                    note: None,
                };
                self.items.insert(insert_at, new_item);
                self.rebuild_index();
                self.persist_sync();
                true
            }
            ItemData::Files { mut paths, .. } => {
                let Some(target_paths) = req.paths.clone().filter(|p| !p.is_empty()) else {
                    return false;
                };
                paths.retain(|p| !target_paths.contains(p));
                if paths.is_empty() {
                    self.items.remove(source_idx);
                } else {
                    self.items[source_idx].data = ItemData::Files {
                        paths,
                        entries: Vec::new(),
                    };
                }
                let mut new_data = ItemData::Files {
                    paths: target_paths.clone(),
                    entries: Vec::new(),
                };
                if target_paths.len() == 1 {
                    let p = &target_paths[0];
                    let lower = p.to_ascii_lowercase();
                    let managed = lower.contains("images")
                        || lower.contains("temp")
                        || lower.contains("edge-drop");
                    if is_image_path(p) && managed {
                        let name = basename(p);
                        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name);
                        let ext = p
                            .rsplit_once('.')
                            .map(|(_, e)| e.to_ascii_lowercase())
                            .unwrap_or_else(|| "png".into());
                        let valid_id = {
                            let bytes = stem.as_bytes();
                            let mut parts = stem.splitn(2, '-');
                            let a = parts.next().unwrap_or("");
                            let b = parts.next().unwrap_or("");
                            (6..=12).contains(&a.len())
                                && (6..=12).contains(&b.len())
                                && a.bytes().all(|c| c.is_ascii_alphanumeric())
                                && b.bytes().all(|c| c.is_ascii_alphanumeric())
                                && !bytes.is_empty()
                        };
                        let image_id = if valid_id {
                            stem.to_string()
                        } else {
                            let new_id = create_id_at(now);
                            if let Ok(bytes) = fs::read(p) {
                                self.stage_image_bytes(&new_id, &bytes, &ext);
                            }
                            new_id
                        };
                        let bytes = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        new_data = ItemData::Image {
                            image_id,
                            width: 0,
                            height: 0,
                            bytes,
                            ext: Some(ext),
                            source: None,
                            file_name: None,
                        };
                    }
                }
                let insert_at = placement.min(self.items.len());
                let new_item = ClipboardItem {
                    id: create_id_at(now),
                    data: new_data,
                    captured_at: now,
                    hit_count: 1,
                    pinned: false,
                    note: None,
                };
                self.items.insert(insert_at, new_item);
                self.rebuild_index();
                self.persist_sync();
                true
            }
            _ => false,
        }
    }

    /* ----------------------------- image files --------------------------- */

    pub fn image_path(&self, image_id: &str, ext: Option<&str>) -> PathBuf {
        let dir = self.images_dir();
        if let Some(ext) = ext.filter(|e| !e.is_empty()) {
            let clean = ext.trim_start_matches('.');
            return dir.join(format!("{image_id}.{clean}"));
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            let prefix = format!("{image_id}.");
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(&prefix) {
                    return dir.join(name);
                }
            }
        }
        dir.join(format!("{image_id}.png"))
    }

    /// Resolve the on-disk path for a stored image, recovering via a directory
    /// scan when the exact extension path is missing.
    pub fn resolve_stored_image_path(&self, image_id: &str, ext: Option<&str>) -> Option<PathBuf> {
        if image_id.is_empty() {
            return None;
        }
        if let Some(ext) = ext.filter(|e| !e.is_empty()) {
            let clean = ext.trim_start_matches('.');
            let primary = self.images_dir().join(format!("{image_id}.{clean}"));
            if primary.exists() {
                return Some(primary);
            }
        }
        let scanned = self.image_path(image_id, None);
        if scanned.exists() {
            return Some(scanned);
        }
        None
    }

    pub fn stage_image_bytes(&self, image_id: &str, bytes: &[u8], ext: &str) {
        let _ = fs::create_dir_all(self.images_dir());
        let clean = ext.trim_start_matches('.');
        let path = self.images_dir().join(format!("{image_id}.{clean}"));
        let _ = fs::write(path, bytes);
    }

    pub fn remove_image_file(&self, image_id: &str) {
        let dir = self.images_dir();
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let prefix = format!("{image_id}.");
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Copy an item's stored images into `dir` (e.g. Downloads). Returns the
    /// saved file names.
    pub fn export_images(&self, id: &str, dir: &Path, now: i64) -> Vec<String> {
        let Some(item) = self.get(id) else {
            return Vec::new();
        };
        let images = match &item.data {
            ItemData::Image { .. } => item.data.image_fields_vec(),
            ItemData::ImageCollection { images } => images.clone(),
            _ => return Vec::new(),
        };
        let _ = fs::create_dir_all(dir);
        let mut saved = Vec::new();
        for (idx, img) in images.iter().enumerate() {
            let Some(src) = self.resolve_stored_image_path(&img.image_id, img.ext.as_deref())
            else {
                continue;
            };
            let ext = src
                .extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_else(|| "png".into());
            let base = match img.file_name.as_deref().filter(|n| !n.trim().is_empty()) {
                Some(name) => name.to_string(),
                None => {
                    let stamp = crate::format::file_stamp(now);
                    if images.len() > 1 {
                        format!("Edge-Drop-{stamp}-{}.{ext}", idx + 1)
                    } else {
                        format!("Edge-Drop-{stamp}.{ext}")
                    }
                }
            };
            let mut dest = dir.join(&base);
            if dest.exists() {
                let stem = dest
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "image".into());
                let mut n = 2;
                loop {
                    let candidate = dir.join(format!("{stem} ({n}).{ext}"));
                    if !candidate.exists() {
                        dest = candidate;
                        break;
                    }
                    n += 1;
                }
            }
            if fs::copy(&src, &dest).is_ok() {
                if let Some(name) = dest.file_name() {
                    saved.push(name.to_string_lossy().to_string());
                }
            }
        }
        saved
    }

    /* ----------------------------- text payloads ------------------------- */

    fn text_payload_path(&self, id: &str) -> PathBuf {
        self.payloads_dir().join(format!("{id}.txt"))
    }

    fn write_text_payload(&self, id: &str, text: &str) -> std::io::Result<()> {
        fs::create_dir_all(self.payloads_dir())?;
        fs::write(self.text_payload_path(id), text)
    }

    fn remove_text_payload(&self, id: &str) {
        let _ = fs::remove_file(self.text_payload_path(id));
    }

    /// Full text of a text item, reading the payload file for long items.
    pub fn get_full_text(&self, id: &str) -> String {
        let Some(item) = self.get(id) else {
            return String::new();
        };
        match &item.data {
            ItemData::Text {
                text,
                has_full_payload,
                ..
            } => {
                if *has_full_payload {
                    if let Ok(full) = fs::read_to_string(self.text_payload_path(id)) {
                        return full;
                    }
                }
                text.clone()
            }
            _ => String::new(),
        }
    }

    /// True when the clipboard fingerprint matches this item (used to avoid
    /// re-capturing content that is still on the clipboard after deletion).
    pub fn matches_live_signature(&self, sig: &str) -> bool {
        self.items.iter().any(|item| match &item.data {
            ItemData::Text {
                has_full_payload: true,
                ..
            } => {
                let full = self.get_full_text(&item.id);
                signature_matches_item(sig, &item.data, Some(&full))
            }
            other => signature_matches_item(sig, other, None),
        })
    }

    /// Build display metadata for a file path (size, extension, image flag).
    pub fn file_entry(path: &str) -> FileEntry {
        let meta = fs::metadata(path).ok();
        let is_directory = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = if is_directory {
            0
        } else {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        };
        let ext = if is_directory {
            String::new()
        } else {
            crate::file_kind::ext_of(path)
        };
        FileEntry {
            name: basename(path),
            ext,
            size,
            is_image: !is_directory && is_image_path(path),
            is_directory: if is_directory { Some(true) } else { None },
            preview: None,
        }
    }
}

fn is_pure_image(item: &ClipboardItem) -> bool {
    matches!(
        item.data,
        ItemData::Image { .. } | ItemData::ImageCollection { .. }
    )
}

#[derive(Default)]
struct ReadIndex {
    items: Option<Vec<ClipboardItem>>,
    encrypted: bool,
    plain: bool,
}

fn read_file_retrying(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut last_err = None;
    for attempt in 0..3 {
        match fs::read(path) {
            Ok(bytes) => return Ok(bytes),
            Err(err) => {
                last_err = Some(err);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("read failed")))
}

/// Write a file only once its new contents are on disk: side file, flush, swap.
fn write_file_atomic(file: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", file.display()));
    {
        let mut handle = fs::File::create(&tmp)?;
        handle.write_all(data)?;
        handle.sync_all()?;
    }
    fs::rename(&tmp, file)
}

/// Bring items saved by older versions up to date. Returns true when anything changed.
fn upgrade_items(items: &mut [ClipboardItem], payloads_dir: &Path) -> bool {
    let mut changed = false;
    for item in items.iter_mut() {
        if let Some(note) = &item.note {
            let normalized = normalize_note(Some(note));
            if normalized != item.note {
                item.note = normalized;
                changed = true;
            }
        }
        if let ItemData::Text {
            text,
            html,
            is_url,
            link_title,
            has_full_payload,
            preview_text,
            ..
        } = &mut item.data
        {
            if *is_url && link_title.is_none() {
                if let Some(title) = link_title_from_html(html.as_deref(), text.trim()) {
                    *link_title = Some(title);
                    changed = true;
                }
            }
            if !*has_full_payload && text.chars().count() > PREVIEW_TEXT_CHARS {
                let _ = fs::create_dir_all(payloads_dir);
                let _ = fs::write(payloads_dir.join(format!("{}.txt", item.id)), text.as_str());
                let preview: String = text.chars().take(PREVIEW_TEXT_CHARS).collect();
                *has_full_payload = true;
                *preview_text = Some(preview.clone());
                *text = preview;
                changed = true;
            }
            if html
                .as_ref()
                .is_some_and(|h| h.chars().count() > MAX_ITEM_HTML_CHARS)
            {
                *html = None;
                changed = true;
            }
        }
    }
    changed
}

/// Memory crypto used by tests (XOR with a fixed key; NOT for production).
#[cfg(test)]
pub struct TestCrypto;

#[cfg(test)]
impl StoreCrypto for TestCrypto {
    fn encrypt(&self, plain: &[u8]) -> Option<Vec<u8>> {
        Some(plain.iter().map(|b| b ^ 0x5A).collect())
    }
    fn decrypt(&self, cipher: &[u8]) -> Option<Vec<u8>> {
        Some(cipher.iter().map(|b| b ^ 0x5A).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::create_id_at;
    use crate::model::ImageFields;
    use std::sync::atomic::{AtomicU64, Ordering};

    static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "edge-drop-core-test-{}-{}-{}",
                std::process::id(),
                now_ms(),
                n
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn text_item(text: &str) -> ItemData {
        ItemData::text(text, None, false, false)
    }

    #[test]
    fn notes_normalize_and_join() {
        assert_eq!(
            normalize_note(Some("  hello\n\tworld  ")),
            Some("hello world".into())
        );
        assert_eq!(normalize_note(Some("   ")), None);
        assert_eq!(normalize_note(None), None);
        let long = "x".repeat(200);
        assert_eq!(
            normalize_note(Some(&long)).unwrap().chars().count(),
            NOTE_MAX
        );
        assert_eq!(join_notes(Some("wifi"), Some("WIFI")), Some("wifi".into()));
        assert_eq!(join_notes(Some("a"), Some("b")), Some("a · b".into()));
        assert_eq!(join_notes(None, Some("b")), Some("b".into()));
        assert_eq!(
            note_from_legacy(
                Some("Wifi password"),
                Some(&["#home".into(), "network".into()])
            ),
            Some("Wifi password · home network".into())
        );
    }

    #[test]
    fn add_dedupes_and_bumps() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let (out, _) = store.add(text_item("hello"), 250, 1000, None);
        let id = match out {
            AddOutcome::Added { id } => id,
            _ => panic!("expected added"),
        };
        let (out2, _) = store.add(text_item("hello"), 250, 2000, None);
        assert_eq!(out2, AddOutcome::Bumped { id: id.clone() });
        assert_eq!(store.len(), 1);
        let item = store.get(&id).unwrap();
        assert_eq!(item.hit_count, 2);
        assert_eq!(item.captured_at, 2000);
    }

    #[test]
    fn trims_oldest_unpinned_and_keeps_pinned_or_noted() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        for i in 0..4 {
            store.add(text_item(&format!("item-{i}")), 3, 1000 + i, None);
        }
        assert_eq!(store.len(), 3);
        // Oldest (item-0) evicted.
        assert!(store
            .items()
            .iter()
            .all(|it| !matches!(&it.data, ItemData::Text { text, .. } if text == "item-0")));
        // Pin the oldest remaining and add more: pinned survives.
        let oldest_id = store.items().last().unwrap().id.clone();
        store.set_pinned(&oldest_id, true);
        for i in 4..8 {
            store.add(text_item(&format!("item-{i}")), 3, 1000 + i, None);
        }
        assert_eq!(store.len(), 3);
        assert!(store.get(&oldest_id).is_some());
    }

    #[test]
    fn long_text_moves_to_payload_and_keeps_preview() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let long = "a".repeat(500);
        let (out, _) = store.add(text_item(&long), 250, 1000, None);
        let id = match out {
            AddOutcome::Added { id } => id,
            _ => panic!(),
        };
        let item = store.get(&id).unwrap();
        match &item.data {
            ItemData::Text {
                text,
                has_full_payload,
                preview_text,
                ..
            } => {
                assert!(*has_full_payload);
                assert_eq!(text.chars().count(), 300);
                assert_eq!(preview_text.as_deref().unwrap().chars().count(), 300);
            }
            _ => panic!(),
        }
        assert_eq!(store.get_full_text(&id), long);
        assert!(dir.0.join("payloads").join(format!("{id}.txt")).exists());
        // Re-copying the same full text bumps instead of duplicating.
        let (out2, _) = store.add(text_item(&long), 250, 2000, None);
        assert!(matches!(out2, AddOutcome::Bumped { .. }));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn persists_plain_and_encrypted_and_reloads() {
        let dir = TempDir::new();
        {
            let mut store = ItemStore::new(&dir.0, None);
            store.add(text_item("first"), 250, 1000, None);
            store.add(text_item("second"), 250, 2000, None);
        }
        assert!(dir.0.join("items.json").exists());
        let raw = fs::read_to_string(dir.0.join("items.json")).unwrap();
        assert!(raw.contains("\"items\""));
        let mut reloaded = ItemStore::new(&dir.0, None);
        reloaded.load();
        assert_eq!(reloaded.len(), 2);
        assert_eq!(
            reloaded.items()[0].data,
            ItemData::text("second", None, false, false)
        );

        // Encrypted store.
        let dir2 = TempDir::new();
        {
            let mut store = ItemStore::new(&dir2.0, Some(Box::new(TestCrypto)));
            store.add(text_item("secret"), 250, 1000, None);
        }
        let raw2 = fs::read_to_string(dir2.0.join("items.json")).unwrap();
        assert!(raw2.contains("\"encrypted\":true"));
        assert!(!raw2.contains("secret"));
        let mut reloaded2 = ItemStore::new(&dir2.0, Some(Box::new(TestCrypto)));
        reloaded2.load();
        assert_eq!(reloaded2.len(), 1);
        // Without the key, the history is set aside and never overwritten.
        let mut locked = ItemStore::new(&dir2.0, None);
        locked.load();
        assert_eq!(locked.len(), 0);
        locked.add(text_item("new"), 250, 3000, None);
        assert!(!locked.persist_sync());
        assert!(raw2.contains("\"encrypted\":true"));
        let backups: Vec<_> = fs::read_dir(&dir2.0)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".unreadable-"))
            .collect();
        assert_eq!(backups.len(), 1);
        // Reading again with the key merges the set-aside history back.
        let mut recovered = ItemStore::new(&dir2.0, Some(Box::new(TestCrypto)));
        recovered.load();
        assert!(recovered
            .items()
            .iter()
            .any(|it| matches!(&it.data, ItemData::Text { text, .. } if text == "secret")));
    }

    #[test]
    fn damaged_index_is_set_aside_not_overwritten() {
        let dir = TempDir::new();
        fs::write(dir.0.join("items.json"), b"{broken").unwrap();
        let mut store = ItemStore::new(&dir.0, None);
        store.load();
        assert_eq!(store.len(), 0);
        assert!(store.persist_sync());
        let backups: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".unreadable-"))
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn merge_images_and_files_and_notes() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let img1 = ItemData::image(ImageFields::new("img1", 10, 10, 100));
        let img2 = ItemData::image(ImageFields::new("img2", 20, 20, 200));
        let (a, _) = store.add(img1, 250, 1000, Some(&[1, 2, 3]));
        let (b, _) = store.add(img2, 250, 1001, Some(&[4, 5, 6]));
        let AddOutcome::Added { id: id1 } = a else {
            panic!()
        };
        let AddOutcome::Added { id: id2 } = b else {
            panic!()
        };
        store.set_note(&id1, Some("first note"));
        store.set_note(&id2, Some("second note"));
        let res = store.merge(&id2, &id1, 2000);
        assert!(res.ok);
        assert_eq!(store.len(), 1);
        let merged = store.get(&id1).unwrap();
        match &merged.data {
            ItemData::ImageCollection { images } => {
                assert_eq!(images.len(), 2);
                assert_eq!(images[0].image_id, "img1");
                assert_eq!(images[1].image_id, "img2");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(merged.note.as_deref(), Some("first note · second note"));

        // Text cannot merge.
        let (c, _) = store.add(text_item("hello"), 250, 3000, None);
        let AddOutcome::Added { id: text_id } = c else {
            panic!()
        };
        let res = store.merge(&text_id, &id1, 4000);
        assert!(!res.ok);
        assert_eq!(res.reason, Some(MergeFailReason::Incompatible));
        assert_eq!(res.message.as_deref(), Some("toast.mergeTextLinks"));
    }

    #[test]
    fn split_and_remove_subitem() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let img1 = ItemData::image(ImageFields::new("img1", 10, 10, 100));
        let img2 = ItemData::image(ImageFields::new("img2", 20, 20, 200));
        let (a, _) = store.add(img1, 250, 1000, Some(&[1]));
        let (b, _) = store.add(img2, 250, 1001, Some(&[2]));
        let AddOutcome::Added { id: id1 } = a else {
            panic!()
        };
        let AddOutcome::Added { id: id2 } = b else {
            panic!()
        };
        store.merge(&id2, &id1, 2000);
        let req = DragRequest {
            id: id1.clone(),
            image_id: Some("img2".into()),
            split_placement_after: true,
            ..Default::default()
        };
        assert!(store.split(&req, 3000));
        assert_eq!(store.len(), 2);
        // Source collection is now a single image.
        assert!(matches!(
            store.get(&id1).unwrap().data,
            ItemData::Image { .. }
        ));
        // The split-out item is a new image item.
        let other = store.items().iter().find(|it| it.id != id1).unwrap();
        assert!(matches!(&other.data, ItemData::Image { image_id, .. } if image_id == "img2"));
        // Removing the remaining subitem... single images can't remove subitems.
        let remove_req = DragRequest {
            id: id1.clone(),
            image_id: Some("img1".into()),
            ..Default::default()
        };
        assert!(!store.remove_subitem(&remove_req));
    }

    #[test]
    fn clear_and_prune_respect_kept_items() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        store.add(text_item("a"), 250, 1000, None);
        let (b, _) = store.add(text_item("b"), 250, 1000, None);
        let AddOutcome::Added { id: b_id } = b else {
            panic!()
        };
        store.add(text_item("c"), 250, 1000, None);
        store.set_pinned(&b_id, true);
        let removed = store.clear_unpinned();
        assert_eq!(removed.len(), 2);
        assert_eq!(store.len(), 1);
        assert!(store.get(&b_id).is_some());

        let mut store2 = ItemStore::new(dir.0.join("p2"), None);
        store2.add(text_item("old"), 250, 1_000, None);
        let (new_item, _) = store2.add(text_item("new"), 250, 10_000_000, None);
        let AddOutcome::Added { id: new_id } = new_item else {
            panic!()
        };
        assert!(store2.prune_expired(1, 10_000_000));
        assert_eq!(store2.len(), 1);
        assert!(store2.get(&new_id).is_some());
    }

    #[test]
    fn link_title_enriched_from_html() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let link = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let html = format!(r#"<a href="{link}">Rick Astley - Never Gonna Give You Up</a>"#);
        let data = ItemData::text(link, Some(html), true, false);
        let (out, _) = store.add(data, 250, 1000, None);
        let AddOutcome::Added { id } = out else {
            panic!()
        };
        match &store.get(&id).unwrap().data {
            ItemData::Text { link_title, .. } => {
                assert_eq!(
                    link_title.as_deref(),
                    Some("Rick Astley - Never Gonna Give You Up")
                );
            }
            _ => panic!(),
        }
    }

    #[test]
    fn touch_moves_unpinned_to_top() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let (a, _) = store.add(text_item("a"), 250, 1000, None);
        store.add(text_item("b"), 250, 2000, None);
        let AddOutcome::Added { id: a_id } = a else {
            panic!()
        };
        assert_eq!(store.items()[1].id, a_id);
        assert!(store.touch(&a_id, 3000, true));
        assert_eq!(store.items()[0].id, a_id);
        assert_eq!(store.get(&a_id).unwrap().hit_count, 2);
    }

    #[test]
    fn image_export_and_cleanup() {
        let dir = TempDir::new();
        let mut store = ItemStore::new(&dir.0, None);
        let data = ItemData::image(ImageFields::new("pic1", 4, 4, 3));
        let (out, _) = store.add(data, 250, 1000, Some(&[9, 8, 7]));
        let AddOutcome::Added { id } = out else {
            panic!()
        };
        assert!(store
            .resolve_stored_image_path("pic1", Some("png"))
            .is_some());
        let downloads = dir.0.join("Downloads");
        let saved = store.export_images(&id, &downloads, 1_700_000_000_000);
        assert_eq!(saved.len(), 1);
        assert!(downloads.join(&saved[0]).exists());
        store.delete(&id);
        assert!(store
            .resolve_stored_image_path("pic1", Some("png"))
            .is_none());
    }

    #[test]
    fn signature_of_helpers_exist() {
        // Guard against accidental signature drift.
        assert_eq!(content_signature(&text_item("x")), "text|x");
        let id = create_id_at(1);
        assert!(id.contains('-'));
    }
}
