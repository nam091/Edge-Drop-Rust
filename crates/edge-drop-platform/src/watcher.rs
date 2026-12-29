//! Reports genuinely new clipboard content.
//!
//! Windows Explorer delay-renders formats after a copy (paths, then bitmap,
//! then extra shell data). Each render bumps the clipboard sequence number.
//! Reading the clipboard inside the notification forces the next render and
//! looks like many copies of the same files. The watcher therefore:
//!   1. Detects change via the sequence number only (no OpenClipboard).
//!   2. Resets a settle window on every bump and captures once it is quiet.
//!   3. Ignores a second capture of the same content for a short coalescing
//!      window so late Explorer thumbnails do not bump hit_count.
//!   4. Never re-reads a just-captured file list during that window.
//!   5. If the path list is unchanged, ignores later sequence bumps entirely.
//!
//! The state machine is generic over [`ClipboardBackend`], so it is unit-tested
//! against a fake clipboard and runs on the real Win32 clipboard in the app.

use edge_drop_core::clipboard_rules::{classify_clipboard, ClipboardPayload, RawClipboard};
use edge_drop_core::ids::create_id;
use edge_drop_core::model::{ClipboardItem, ImageFields, ItemData};
use edge_drop_core::signature::content_signature;

/// How long identical content is coalesced (Explorer late formats).
pub const COALESCE_MS: i64 = 500;
/// Extra settles to wait when Explorer advertised files that are not readable yet.
pub const MAX_INCOMPLETE_RETRIES: u32 = 4;

/// The slice of the OS clipboard the watcher needs.
pub trait ClipboardBackend {
    /// Monotonic clipboard change counter (Win32 `GetClipboardSequenceNumber`).
    fn sequence_number(&self) -> u32;
    /// Full raw snapshot of the clipboard.
    fn read_raw(&self) -> RawClipboard;
    /// Content key for the file drop currently on the clipboard (`files|…`),
    /// read without triggering delayed renders when possible.
    fn files_content_key(&self) -> Option<String>;
    /// True when FileNameW holds at least one path (cheap peek).
    fn has_file_name_w(&self) -> bool;
    /// Normalized plain text currently on the clipboard, if any.
    fn text_content(&self) -> Option<String>;
}

impl<T: ClipboardBackend + ?Sized> ClipboardBackend for Box<T> {
    fn sequence_number(&self) -> u32 {
        (**self).sequence_number()
    }
    fn read_raw(&self) -> RawClipboard {
        (**self).read_raw()
    }
    fn files_content_key(&self) -> Option<String> {
        (**self).files_content_key()
    }
    fn has_file_name_w(&self) -> bool {
        (**self).has_file_name_w()
    }
    fn text_content(&self) -> Option<String> {
        (**self).text_content()
    }
}

/// Content captured from the clipboard, ready for the history store.
#[derive(Clone, Debug)]
pub struct CapturedClipboard {
    pub data: ItemData,
    pub image_png: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub enum WatcherEvent {
    /// The clipboard changed; show the copy indicator immediately.
    CopyHint,
    /// Settled, genuinely new content.
    Captured(CapturedClipboard),
}

pub struct ClipboardWatcher<B: ClipboardBackend> {
    backend: B,
    last_sig: String,
    last_seq: Option<u32>,
    last_captured_key: String,
    last_captured_at: i64,
    paused: bool,
    settle_deadline: Option<i64>,
    incomplete_tries: u32,
    seeded: bool,
    settle_ms: i64,
}

impl<B: ClipboardBackend> ClipboardWatcher<B> {
    pub fn new(backend: B, settle_ms: i64) -> Self {
        Self {
            backend,
            last_sig: "empty".into(),
            last_seq: None,
            last_captured_key: String::new(),
            last_captured_at: 0,
            paused: false,
            settle_deadline: None,
            incomplete_tries: 0,
            seeded: false,
            settle_ms,
        }
    }

    /// Start watching: seed with whatever is already on the clipboard.
    pub fn start(&mut self) {
        self.seed();
        self.seeded = true;
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    fn seed(&mut self) {
        let seq = self.backend.sequence_number();
        if seq > 0 {
            self.last_seq = Some(seq);
            self.last_sig = format!("seq:{seq}");
            return;
        }
        self.last_seq = None;
        self.last_sig = self.signature_from_raw();
    }

    fn signature_from_raw(&self) -> String {
        let raw = self.backend.read_raw();
        if raw.excluded {
            return "excluded".into();
        }
        if let Some(files) = raw.files.as_ref().filter(|f| !f.is_empty()) {
            return format!("files:{}", files.join("\n"));
        }
        let text = raw.text.as_str();
        if text.contains('\t')
            || text.chars().take_while(|c| *c != '\n').count() >= 2
            || text.matches('\n').count() >= 2
        {
            return format!(
                "text:{}",
                edge_drop_core::clipboard_rules::normalize_clipboard_text(text)
            );
        }
        let trimmed = text.trim();
        if let Some(img) = &raw.image {
            let step = (img.png.len() / 400).max(1);
            let mut hash: u32 = 0x811c_9dc5;
            for b in img.png.iter().step_by(step) {
                hash ^= *b as u32;
                hash = hash.wrapping_mul(0x0100_0193);
            }
            return format!("image:{}x{}:{hash:x}", img.width, img.height);
        }
        if !trimmed.is_empty() {
            return format!("text:{trimmed}");
        }
        "empty".into()
    }

    fn in_coalesce_window(&self, now: i64) -> bool {
        !self.last_captured_key.is_empty() && now - self.last_captured_at < COALESCE_MS
    }

    /// Explorer keeps bumping the sequence number as delayed formats appear,
    /// and again when the source window closes. Same file list: absorb with no
    /// time limit. Text/image: absorb only inside the short coalesce window.
    fn absorb_late_explorer_formats(&self, now: i64) -> bool {
        if self.last_captured_key.is_empty() {
            return false;
        }
        if self.last_captured_key.starts_with("files|") {
            let Some(next) = self.backend.files_content_key() else {
                return false;
            };
            if next == self.last_captured_key {
                return true;
            }
            let last_paths: Vec<&str> = self
                .last_captured_key
                .trim_start_matches("files|")
                .split('\n')
                .collect();
            let next_paths: Vec<&str> = next.trim_start_matches("files|").split('\n').collect();
            return next_paths.len() == 1 && last_paths.contains(&next_paths[0]);
        }
        if !self.in_coalesce_window(now) {
            return false;
        }
        if self.last_captured_key.starts_with("image|") {
            return !self.backend.has_file_name_w();
        }
        if let Some(expected) = self.last_captured_key.strip_prefix("text|") {
            return self.backend.text_content().as_deref() == Some(expected);
        }
        false
    }

    fn changed(&mut self, now: i64, events: &mut Vec<WatcherEvent>) {
        if self.absorb_late_explorer_formats(now) {
            self.last_captured_at = now;
            self.settle_deadline = None;
            return;
        }
        let already_settling = self.settle_deadline.is_some();
        if !already_settling && !self.in_coalesce_window(now) {
            events.push(WatcherEvent::CopyHint);
        }
        self.settle_deadline = Some(now + self.settle_ms);
    }

    fn commit_capture(&mut self, now: i64, events: &mut Vec<WatcherEvent>) {
        self.settle_deadline = None;
        if self.paused {
            return;
        }
        let raw = self.backend.read_raw();
        self.seed();
        let Some(payload) = classify_clipboard(&raw) else {
            if self.incomplete_tries < MAX_INCOMPLETE_RETRIES {
                self.incomplete_tries += 1;
                self.settle_deadline = Some(now + self.settle_ms);
            } else {
                self.incomplete_tries = 0;
            }
            return;
        };
        self.incomplete_tries = 0;

        let (data, image_png) = match payload {
            ClipboardPayload::Files { paths } => (
                ItemData::Files {
                    paths,
                    entries: Vec::new(),
                },
                None,
            ),
            ClipboardPayload::Text {
                text,
                html,
                is_url,
                is_color,
            } => (ItemData::text(text, html, is_url, is_color), None),
            ClipboardPayload::Image {
                width,
                height,
                png,
                source,
                file_name,
            } => {
                let image_id = create_id();
                let bytes = png.len() as u64;
                let fields = ImageFields {
                    image_id,
                    width,
                    height,
                    bytes,
                    ext: Some("png".into()),
                    source,
                    file_name,
                };
                (ItemData::image(fields), Some(png))
            }
        };
        let key = content_signature(&data);
        let same_as_last = key == self.last_captured_key;
        let files_unchanged = same_as_last && matches!(data, ItemData::Files { .. });
        if same_as_last && (files_unchanged || now - self.last_captured_at < COALESCE_MS) {
            self.last_captured_at = now;
            return;
        }
        self.last_captured_key = key;
        self.last_captured_at = now;
        events.push(WatcherEvent::Captured(CapturedClipboard {
            data,
            image_png,
        }));
    }

    /// Advance the watcher. Call this every ~40–60 ms; returns events to handle.
    pub fn poll(&mut self, now: i64) -> Vec<WatcherEvent> {
        let mut events = Vec::new();
        if !self.seeded || self.paused {
            return events;
        }
        let seq = self.backend.sequence_number();
        if seq > 0 {
            if self.last_seq == Some(seq) {
                if self.settle_deadline.is_some_and(|d| now >= d) {
                    self.commit_capture(now, &mut events);
                }
                return events;
            }
            self.last_seq = Some(seq);
            self.changed(now, &mut events);
            return events;
        }
        // No sequence number: compare content signatures.
        let sig = self.signature_from_raw();
        if sig == self.last_sig {
            if self.settle_deadline.is_some_and(|d| now >= d) {
                self.commit_capture(now, &mut events);
            }
            return events;
        }
        self.last_sig = sig;
        self.changed(now, &mut events);
        events
    }

    /// Temporarily stop recording (incognito mode or self-copy).
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.settle_deadline = None;
        } else {
            self.seed();
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Resync to the current clipboard (after deleting/clearing items) so
    /// deleted content still on the clipboard is not re-captured.
    pub fn resync_signature(&mut self) {
        self.settle_deadline = None;
        self.incomplete_tries = 0;
        self.seed();
    }

    /// Forget the last-seen signature so the very next copy is detected even
    /// when it is the same content as the last paste.
    pub fn invalidate_signature(&mut self) {
        self.settle_deadline = None;
        self.incomplete_tries = 0;
        self.last_sig = "__post-paste__".into();
        self.last_seq = None;
        self.last_captured_key.clear();
        self.last_captured_at = 0;
    }
}

/// Convenience: build a minimal raw clipboard for tests.
pub fn raw_text(text: &str) -> RawClipboard {
    RawClipboard {
        formats: vec!["text/plain".into()],
        text: text.to_string(),
        ..Default::default()
    }
}

/// Signature matching helper re-exported for the app.
pub fn clipboard_item_matches(sig: &str, item: &ClipboardItem) -> bool {
    edge_drop_core::signature::signature_matches_item(sig, &item.data, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct FakeState {
        seq: u32,
        raw: RawClipboard,
        files_key: Option<String>,
    }

    #[derive(Clone)]
    struct FakeBackend {
        state: Arc<Mutex<FakeState>>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                state: Arc::new(Mutex::new(FakeState {
                    seq: 1,
                    raw: RawClipboard::default(),
                    files_key: None,
                })),
            }
        }
        fn set_text(&self, text: &str) {
            let mut s = self.state.lock().unwrap();
            s.raw = raw_text(text);
            s.seq += 1;
            s.files_key = None;
        }
        fn bump_without_change(&self) {
            let mut s = self.state.lock().unwrap();
            s.seq += 1;
        }
        fn set_files(&self, paths: &[&str]) {
            let mut s = self.state.lock().unwrap();
            let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
            let joined = paths.join("\n");
            s.raw = RawClipboard {
                formats: vec!["text/plain".into(), "text/uri-list".into()],
                files: Some(paths),
                text: joined.clone(),
                ..Default::default()
            };
            s.files_key = Some(format!("files|{joined}"));
            s.seq += 1;
        }
    }

    impl ClipboardBackend for FakeBackend {
        fn sequence_number(&self) -> u32 {
            self.state.lock().unwrap().seq
        }
        fn read_raw(&self) -> RawClipboard {
            self.state.lock().unwrap().raw.clone()
        }
        fn files_content_key(&self) -> Option<String> {
            self.state.lock().unwrap().files_key.clone()
        }
        fn has_file_name_w(&self) -> bool {
            self.state.lock().unwrap().raw.files.is_some()
        }
        fn text_content(&self) -> Option<String> {
            let s = self.state.lock().unwrap();
            let t = edge_drop_core::clipboard_rules::normalize_clipboard_text(&s.raw.text);
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        }
    }

    fn captured(events: &[WatcherEvent]) -> Vec<&CapturedClipboard> {
        events
            .iter()
            .filter_map(|e| match e {
                WatcherEvent::Captured(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn captures_after_settle_window() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        backend.set_text("hello world");
        let ev = w.poll(1000);
        assert!(matches!(ev.as_slice(), [WatcherEvent::CopyHint]));
        assert!(w.poll(1100).is_empty());
        let ev = w.poll(1220);
        let caps = captured(&ev);
        assert_eq!(caps.len(), 1);
        assert_eq!(
            caps[0].data,
            ItemData::text("hello world", None, false, false)
        );
    }

    #[test]
    fn repeated_bumps_restart_settle_without_extra_hint() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        backend.set_text("abc");
        assert!(matches!(w.poll(1000).as_slice(), [WatcherEvent::CopyHint]));
        backend.bump_without_change();
        assert!(w.poll(1100).is_empty());
        assert!(w.poll(1300).is_empty());
        assert_eq!(captured(&w.poll(1320)).len(), 1);
    }

    #[test]
    fn coalesces_same_content_and_allows_real_recopy_later() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        backend.set_text("same");
        w.poll(1000);
        assert_eq!(captured(&w.poll(1220)).len(), 1);
        // Sequence bumps 300ms later with the same text: absorbed by coalesce.
        backend.bump_without_change();
        w.poll(1500);
        assert!(captured(&w.poll(1720)).is_empty());
        // A real re-copy after the coalesce window is captured again.
        backend.set_text("same");
        w.poll(3000);
        assert_eq!(captured(&w.poll(3220)).len(), 1);
    }

    #[test]
    fn absorbs_explorer_late_file_formats() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        backend.set_files(&["C:\\a.txt", "C:\\b.txt"]);
        w.poll(1000);
        let ev = w.poll(1220);
        let caps = captured(&ev);
        assert_eq!(caps.len(), 1);
        assert!(matches!(&caps[0].data, ItemData::Files { paths, .. } if paths.len() == 2));
        // Explorer bumps the sequence number again with the same file list.
        backend.bump_without_change();
        w.poll(5000);
        assert!(captured(&w.poll(5220)).is_empty());
    }

    #[test]
    fn paused_watcher_ignores_changes_and_reseeds_on_resume() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        w.set_paused(true);
        backend.set_text("while paused");
        assert!(w.poll(1000).is_empty());
        assert!(w.poll(1300).is_empty());
        w.set_paused(false);
        assert!(w.poll(2000).is_empty());
        assert!(w.poll(2300).is_empty());
        backend.set_text("after resume");
        w.poll(3000);
        assert_eq!(captured(&w.poll(3220)).len(), 1);
    }

    #[test]
    fn invalidate_signature_detects_same_text_recopy() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        backend.set_text("copy me");
        w.poll(1000);
        assert_eq!(captured(&w.poll(1220)).len(), 1);
        w.invalidate_signature();
        // Sequence bumps again for the same content after invalidation.
        backend.bump_without_change();
        w.poll(4000);
        assert_eq!(captured(&w.poll(4220)).len(), 1);
    }

    #[test]
    fn incomplete_file_list_retries_then_gives_up() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 100);
        w.start();
        {
            let mut s = backend.state.lock().unwrap();
            s.seq += 1;
            s.raw = RawClipboard {
                file_list_advertised: true,
                text: "C:\\a.txt".into(),
                ..Default::default()
            };
        }
        w.poll(1000);
        // 4 retries after the first attempt.
        for i in 0..4 {
            let t = 1100 + i * 100;
            assert!(captured(&w.poll(t)).is_empty());
        }
        assert!(captured(&w.poll(1600)).is_empty());
        assert!(w.settle_deadline.is_none());
    }

    #[test]
    fn image_capture_sets_png_bytes_and_id() {
        let backend = FakeBackend::new();
        let mut w = ClipboardWatcher::new(backend.clone(), 220);
        w.start();
        {
            let mut s = backend.state.lock().unwrap();
            s.seq += 1;
            s.raw = RawClipboard {
                formats: vec!["image/png".into()],
                image: Some(edge_drop_core::clipboard_rules::RawImage {
                    width: 10,
                    height: 20,
                    png: vec![1, 2, 3, 4],
                }),
                ..Default::default()
            };
        }
        w.poll(1000);
        let ev = w.poll(1220);
        let caps = captured(&ev);
        assert_eq!(caps.len(), 1);
        assert!(caps[0].image_png.as_deref() == Some(&[1u8, 2, 3, 4][..]));
        match &caps[0].data {
            ItemData::Image {
                width,
                height,
                bytes,
                ext,
                image_id,
                ..
            } => {
                assert_eq!((*width, *height, *bytes), (10, 20, 4));
                assert_eq!(ext.as_deref(), Some("png"));
                assert!(!image_id.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
