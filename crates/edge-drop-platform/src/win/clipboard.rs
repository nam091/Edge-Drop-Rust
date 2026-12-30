//! Win32 clipboard integration: reads text, HTML, PNG/DIB images and CF_HDROP
//! file lists, honors privacy opt-out formats, and writes text/HTML/images/files.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::Duration;

use edge_drop_core::clipboard_rules::{
    is_ignored_format, normalize_clipboard_text, RawClipboard, RawImage,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

use crate::ClipboardWrite;

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_HDROP: u32 = 15;

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn open_clipboard() -> Option<ClipboardGuard> {
    for attempt in 0..8 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Some(ClipboardGuard);
        }
        if attempt < 7 {
            sleep(Duration::from_millis(8));
        }
    }
    None
}

/// Registered clipboard format id, cached per session.
pub fn format_id(name: &str) -> u32 {
    static CACHE: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(id) = map.get(name) {
            return *id;
        }
    }
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let id = unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) };
    if let Ok(mut map) = cache.lock() {
        map.insert(name.to_string(), id);
    }
    id
}

/// The Win32 clipboard change counter.
pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

unsafe fn data_bytes(format: u32) -> Option<Vec<u8>> {
    let handle = GetClipboardData(format).ok()?;
    if handle.0.is_null() {
        return None;
    }
    let hglobal = HGLOBAL(handle.0);
    let size = GlobalSize(hglobal);
    if size == 0 {
        return Some(Vec::new());
    }
    let ptr = GlobalLock(hglobal) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let out = std::slice::from_raw_parts(ptr, size).to_vec();
    let _ = GlobalUnlock(hglobal);
    Some(out)
}

fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

fn utf16_to_string(bytes: &[u8]) -> String {
    let mut units = utf16_units(bytes);
    if let Some(pos) = units.iter().position(|u| *u == 0) {
        units.truncate(pos);
    }
    String::from_utf16_lossy(&units)
}

fn dword(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 {
        return None;
    }
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

unsafe fn read_text_inner() -> String {
    match data_bytes(CF_UNICODETEXT) {
        Some(bytes) => utf16_to_string(&bytes),
        None => String::new(),
    }
}

/// Extract the HTML document from the Windows `HTML Format` clipboard payload.
fn parse_cf_html(bytes: &[u8]) -> String {
    let header_probe: String = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_string();
    let field = |name: &str| -> Option<usize> {
        header_probe.lines().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case(name) {
                v.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
    };
    let start_fragment = field("StartFragment");
    let end_fragment = field("EndFragment");
    if let (Some(s), Some(e)) = (start_fragment, end_fragment) {
        if s < e && e <= bytes.len() {
            return String::from_utf8_lossy(&bytes[s..e]).to_string();
        }
    }
    let start_html = field("StartHTML");
    let end_html = field("EndHTML");
    if let (Some(s), Some(e)) = (start_html, end_html) {
        if s < e && e <= bytes.len() {
            return String::from_utf8_lossy(&bytes[s..e]).to_string();
        }
    }
    if let Some(start) = bytes.iter().position(|b| *b == b'<') {
        return String::from_utf8_lossy(&bytes[start..])
            .trim_end_matches('\0')
            .to_string();
    }
    String::new()
}

unsafe fn read_html_inner() -> String {
    let id = format_id("HTML Format");
    if id == 0 {
        return String::new();
    }
    match data_bytes(id) {
        Some(bytes) if !bytes.is_empty() => parse_cf_html(&bytes),
        _ => String::new(),
    }
}

unsafe fn read_file_name_w_inner() -> Vec<String> {
    let id = format_id("FileNameW");
    if id == 0 {
        return Vec::new();
    }
    let Some(bytes) = data_bytes(id) else {
        return Vec::new();
    };
    utf16_units(&bytes)
        .split(|u| *u == 0)
        .filter_map(|chunk| {
            let s = String::from_utf16_lossy(chunk);
            let s = s.trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .collect()
}

unsafe fn read_hdrop_inner() -> Option<Vec<String>> {
    if IsClipboardFormatAvailable(CF_HDROP).is_err() {
        return None;
    }
    let handle = GetClipboardData(CF_HDROP).ok()?;
    if handle.0.is_null() {
        return None;
    }
    let hdrop = HDROP(handle.0);
    let count = DragQueryFileW(hdrop, u32::MAX, None);
    if count == 0 {
        return None;
    }
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let len = DragQueryFileW(hdrop, i, None);
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = DragQueryFileW(hdrop, i, Some(&mut buf));
        if copied == 0 {
            continue;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let path = path.trim().to_string();
        if !path.is_empty() && !path.contains('\0') {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        None
    } else {
        Some(paths)
    }
}

/// Decode a BITMAPINFOHEADER + pixel data (CF_DIB / CF_DIBV5) to RGBA.
pub fn dib_to_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let width = i32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let height_raw = i32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let bit_count = u16::from_le_bytes(bytes[14..16].try_into().ok()?) as u32;
    let compression = u32::from_le_bytes(bytes[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(bytes[32..36].try_into().ok()?);
    if width <= 0 || height_raw == 0 {
        return None;
    }
    let top_down = height_raw < 0;
    let w = width as u32;
    let h = height_raw.unsigned_abs();
    if bit_count != 24 && bit_count != 32 {
        return None;
    }
    // BI_RGB = 0, BI_BITFIELDS = 3
    if compression != 0 && compression != 3 {
        return None;
    }
    let mut offset = header_size.max(40);
    if header_size == 40 && compression == 3 {
        offset += 12; // three color masks follow a 40-byte header
    }
    if bit_count <= 8 {
        let entries = if clr_used == 0 {
            1u32 << bit_count
        } else {
            clr_used
        };
        offset += entries as usize * 4;
    }
    let stride = ((w * bit_count).div_ceil(32) * 4) as usize;
    let total = offset.checked_add(stride.checked_mul(h as usize)?)?;
    if bytes.len() < total {
        return None;
    }
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    let mut any_alpha = false;
    for y in 0..h {
        let src_y = if top_down { y } else { h - 1 - y } as usize;
        let row_start = offset + src_y * stride;
        let row = &bytes[row_start..row_start + (w as usize * (bit_count as usize / 8))];
        for x in 0..w as usize {
            let (r, g, b, a) = if bit_count == 32 {
                let i = x * 4;
                (row[i + 2], row[i + 1], row[i], row[i + 3])
            } else {
                let i = x * 3;
                (row[i + 2], row[i + 1], row[i], 255)
            };
            if bit_count == 32 && a != 0 {
                any_alpha = true;
            }
            let dst = ((y as usize * w as usize) + x) * 4;
            rgba[dst] = r;
            rgba[dst + 1] = g;
            rgba[dst + 2] = b;
            rgba[dst + 3] = if bit_count == 32 { a } else { 255 };
        }
    }
    if bit_count == 32 && !any_alpha {
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Some((w, h, rgba))
}

pub fn encode_png(w: u32, h: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut cursor, image::ImageFormat::Png)
        .ok()?;
    Some(cursor.into_inner())
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if w == 0 || h == 0 {
        None
    } else {
        Some((w, h))
    }
}

unsafe fn read_image_inner() -> Option<RawImage> {
    // 1. Registered "PNG" format (Chromium, browsers, modern apps).
    let png_id = format_id("PNG");
    if png_id != 0 {
        if let Some(bytes) = data_bytes(png_id) {
            if let Some((w, h)) = png_dimensions(&bytes) {
                return Some(RawImage {
                    width: w,
                    height: h,
                    png: bytes,
                });
            }
        }
    }
    // 2. CF_DIBV5 / CF_DIB (Windows synthesizes CF_DIB from CF_BITMAP too).
    for format in [17u32, 8u32] {
        if let Some(bytes) = data_bytes(format) {
            if let Some((w, h, rgba)) = dib_to_rgba(&bytes) {
                if let Some(png) = encode_png(w, h, rgba) {
                    return Some(RawImage {
                        width: w,
                        height: h,
                        png,
                    });
                }
            }
        }
    }
    None
}

struct FormatScan {
    names: Vec<String>,
    formats: Vec<String>,
    excluded: bool,
}

unsafe fn scan_formats() -> FormatScan {
    let mut fmt = 0u32;
    let mut names: Vec<String> = Vec::new();
    let mut raw_names_lower: Vec<String> = Vec::new();
    loop {
        fmt = EnumClipboardFormats(fmt);
        if fmt == 0 {
            break;
        }
        if fmt >= 0xC000 {
            let mut buf = [0u16; 256];
            let n = GetClipboardFormatNameW(fmt, &mut buf);
            if n > 0 {
                let name = String::from_utf16_lossy(&buf[..n as usize]);
                raw_names_lower.push(name.to_ascii_lowercase());
                names.push(name);
            }
        }
    }
    let mut excluded = names.iter().any(|n| is_ignored_format(n));
    if !excluded {
        let flag = |name: &str| -> Option<Vec<u8>> {
            let id = format_id(name);
            if id == 0 {
                None
            } else {
                data_bytes(id)
            }
        };
        if let Some(bytes) = flag("CanIncludeInClipboardHistory") {
            if dword(&bytes) == Some(0) {
                excluded = true;
            }
        }
        if let Some(bytes) = flag("CanUploadToCloudClipboard") {
            if dword(&bytes) == Some(0) {
                excluded = true;
            }
        }
        if let Some(bytes) = flag("ExcludeClipboardContentFromMonitorProcessing") {
            if dword(&bytes).is_some_and(|v| v != 0) {
                excluded = true;
            }
        }
        if let Some(bytes) = flag("Clipboard Viewer Ignore") {
            if !bytes.is_empty() {
                excluded = true;
            }
        }
    }
    let has = |f: u32| IsClipboardFormatAvailable(f).is_ok();
    let mut formats = Vec::new();
    if has(CF_UNICODETEXT) {
        formats.push("text/plain".to_string());
    }
    if has(format_id("HTML Format")) {
        formats.push("text/html".to_string());
    }
    if has(format_id("Rich Text Format")) {
        formats.push("text/rtf".to_string());
    }
    if has(format_id("PNG")) || has(8) || has(2) {
        formats.push("image/png".to_string());
    }
    if has(CF_HDROP) {
        formats.push("text/uri-list".to_string());
    }
    FormatScan {
        names: raw_names_lower,
        formats,
        excluded,
    }
}

/// Read a full raw snapshot of the clipboard in one open session.
pub fn read_raw() -> RawClipboard {
    let Some(_guard) = open_clipboard() else {
        return RawClipboard::default();
    };
    unsafe {
        let scan = scan_formats();
        if scan.excluded {
            return RawClipboard {
                excluded: true,
                ..Default::default()
            };
        }
        let files = read_hdrop_inner();
        let file_name_w = read_file_name_w_inner();
        let has_file_name_w = !file_name_w.is_empty();
        let shell_idlist = scan.names.iter().any(|n| n.contains("shell idlist"));
        let files_final = match files {
            Some(f) => Some(f),
            None if !file_name_w.is_empty() => Some(file_name_w),
            None => None,
        };
        let text = read_text_inner();
        let html = read_html_inner();
        let image = read_image_inner();
        RawClipboard {
            formats: scan.formats,
            format_names: scan.names,
            excluded: false,
            files: files_final,
            file_list_advertised: has_file_name_w || shell_idlist,
            text,
            html,
            image,
        }
    }
}

/// Cheap peek: FileNameW currently holds at least one path.
pub fn has_file_name_w() -> bool {
    let id = format_id("FileNameW");
    id != 0 && unsafe { IsClipboardFormatAvailable(id).is_ok() }
}

/// Content key for the file drop on the clipboard (`files|<paths>`), read
/// without requesting CF_BITMAP / FileContents so Explorer's delayed render is
/// not retriggered.
pub fn files_content_key() -> Option<String> {
    let _guard = open_clipboard()?;
    unsafe {
        let from_name = read_file_name_w_inner();
        if from_name.is_empty() {
            return None;
        }
        let mut paths = from_name.clone();
        let raw_text = read_text_inner();
        if !raw_text.is_empty() {
            let lines: Vec<String> = raw_text
                .split('\n')
                .map(|l| {
                    let l = l.trim().trim_end_matches('\r').trim();
                    let l = l
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .unwrap_or(l);
                    l.trim().to_string()
                })
                .filter(|l| !l.is_empty())
                .collect();
            if lines.len() >= from_name.len() && lines.contains(&from_name[0]) {
                paths = lines;
            }
        }
        Some(format!("files|{}", paths.join("\n")))
    }
}

/// Normalized plain text currently on the clipboard.
pub fn text_content() -> Option<String> {
    let _guard = open_clipboard()?;
    let raw = unsafe { read_text_inner() };
    let normalized = normalize_clipboard_text(&raw);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

unsafe fn set_global(format: u32, data: &[u8]) -> bool {
    let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len().max(1)) else {
        return false;
    };
    let ptr = GlobalLock(hmem) as *mut u8;
    if ptr.is_null() {
        let _ = GlobalFree(Some(hmem));
        return false;
    }
    if !data.is_empty() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
    }
    let _ = GlobalUnlock(hmem);
    match SetClipboardData(format, Some(HANDLE(hmem.0))) {
        Ok(_) => true,
        Err(_) => {
            let _ = GlobalFree(Some(hmem));
            false
        }
    }
}

fn wide_bytes(s: &str) -> Vec<u8> {
    let mut units: Vec<u16> = s.encode_utf16().collect();
    units.push(0);
    let mut out = Vec::with_capacity(units.len() * 2);
    for u in units {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn build_cf_html(html: &str) -> Vec<u8> {
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let probe = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    );
    let header_len = probe.len();
    let start_html = header_len;
    let start_fragment = start_html + prefix.len();
    let end_fragment = start_fragment + html.len();
    let end_html = end_fragment + suffix.len();
    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    );
    let mut out = Vec::with_capacity(end_html);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(prefix.as_bytes());
    out.extend_from_slice(html.as_bytes());
    out.extend_from_slice(suffix.as_bytes());
    out
}

fn build_dib(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + (w as usize) * (h as usize) * 4);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(w * h * 4).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    out
}

fn build_hdrop(paths: &[String]) -> Vec<u8> {
    let mut units: Vec<u16> = Vec::new();
    for p in paths {
        units.extend(p.encode_utf16());
        units.push(0);
    }
    units.push(0);
    let mut out = Vec::with_capacity(20 + units.len() * 2);
    out.extend_from_slice(&20u32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    for u in units {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

/// Write content to the system clipboard.
pub fn write(content: &ClipboardWrite) -> bool {
    let Some(_guard) = open_clipboard() else {
        return false;
    };
    unsafe {
        if EmptyClipboard().is_err() {
            return false;
        }
        match content {
            ClipboardWrite::Text { text, html, plain } => {
                let mut ok = set_global(CF_UNICODETEXT, &wide_bytes(text));
                if !*plain {
                    if let Some(html) = html.as_ref().filter(|h| !h.is_empty()) {
                        let id = format_id("HTML Format");
                        if id != 0 {
                            ok = set_global(id, &build_cf_html(html)) || ok;
                        }
                    }
                }
                ok
            }
            ClipboardWrite::Image { png, width, height } => {
                let png_id = format_id("PNG");
                let mut ok = false;
                if png_id != 0 {
                    ok = set_global(png_id, png) || ok;
                }
                if let Ok(img) = image::load_from_memory(png) {
                    let rgba = img.to_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    let dib = build_dib(w, h, rgba.as_raw());
                    ok = set_global(8, &dib) || ok;
                } else if *width > 0 && *height > 0 {
                    // PNG could not be decoded; nothing else we can synthesize.
                }
                ok
            }
            ClipboardWrite::Files { paths } => {
                let mut ok = set_global(CF_HDROP, &build_hdrop(paths));
                let effect = format_id("Preferred DropEffect");
                if effect != 0 {
                    set_global(effect, &1u32.to_le_bytes());
                }
                set_global(CF_UNICODETEXT, &wide_bytes(&paths.join("\r\n")));
                ok = ok || !paths.is_empty();
                ok
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cf_html_offsets_are_consistent() {
        let html = "<p>Hello <b>world</b></p>";
        let data = build_cf_html(html);
        let text = String::from_utf8_lossy(&data);
        let start = text
            .lines()
            .find_map(|l| l.strip_prefix("StartFragment:"))
            .unwrap()
            .trim()
            .parse::<usize>()
            .unwrap();
        let end = text
            .lines()
            .find_map(|l| l.strip_prefix("EndFragment:"))
            .unwrap()
            .trim()
            .parse::<usize>()
            .unwrap();
        assert_eq!(&text[start..end], html);
    }

    #[test]
    fn dib_roundtrip_24bpp() {
        // 2x1 image, 24bpp: bottom-up single row, padded to 4 bytes (2*3=6 -> 8 bytes).
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&2i32.to_le_bytes());
        bytes.extend_from_slice(&1i32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&24u16.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 16]);
        // pixel 0: BGR (0,0,255) = red, pixel 1: (255,0,0) = blue, padding 2 bytes
        bytes.extend_from_slice(&[0, 0, 255, 255, 0, 0, 0, 0]);
        let (w, h, rgba) = dib_to_rgba(&bytes).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&rgba[4..8], &[0, 0, 255, 255]);
    }

    #[test]
    fn png_roundtrip_and_dims() {
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let png = encode_png(2, 2, rgba).unwrap();
        assert_eq!(png_dimensions(&png), Some((2, 2)));
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
    }

    #[test]
    fn hdrop_layout() {
        let data = build_hdrop(&["C:\\a.txt".into(), "C:\\b.txt".into()]);
        assert_eq!(u32::from_le_bytes(data[0..4].try_into().unwrap()), 20);
        assert_eq!(i32::from_le_bytes(data[16..20].try_into().unwrap()), 1);
        let units: Vec<u16> = data[20..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&units);
        assert!(s.starts_with("C:\\a.txt\0C:\\b.txt\0\0"));
    }
}

/// Stateless clipboard backend used by the watcher state machine.
pub struct SystemClipboard;

impl crate::watcher::ClipboardBackend for SystemClipboard {
    fn sequence_number(&self) -> u32 {
        sequence_number()
    }
    fn read_raw(&self) -> RawClipboard {
        read_raw()
    }
    fn files_content_key(&self) -> Option<String> {
        files_content_key()
    }
    fn has_file_name_w(&self) -> bool {
        has_file_name_w()
    }
    fn text_content(&self) -> Option<String> {
        text_content()
    }
}
