//! Stable, dependency-free id generator for clipboard items.
//!
//! Combines a monotonic millisecond timestamp with random entropy, encoded in
//! base 36: `m9x2k1-a8f3k2z1`. Good enough for a single-machine local store.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

fn base36(mut value: u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if value == 0 {
        return "0".to_string();
    }
    let mut buf = Vec::with_capacity(13);
    while value > 0 {
        buf.push(DIGITS[(value % 36) as usize]);
        value /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).expect("base36 digits are ASCII")
}

fn next_entropy() -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut x = now ^ counter.rotate_left(17) ^ (std::process::id() as u64) << 32;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Create an id from the current wall clock.
pub fn create_id() -> String {
    create_id_at(now_ms())
}

/// Create an id for a given timestamp (ms since epoch).
pub fn create_id_at(now_ms: i64) -> String {
    let stamp = base36(now_ms.max(0) as u64);
    let entropy = base36(next_entropy() % 2_821_109_907_456); // 36^8
    let padded = format!("{entropy:0>8}");
    format!("{stamp}-{}", &padded[padded.len() - 8..])
}

/// Current unix time in milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_shape_and_uniqueness() {
        let a = create_id_at(1_700_000_000_000);
        let b = create_id_at(1_700_000_000_000);
        assert_ne!(a, b);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].len(), 8);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }
}
