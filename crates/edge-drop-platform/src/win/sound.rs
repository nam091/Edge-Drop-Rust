//! Tiny synthesized UI sounds played through Win32 `PlaySound` (no audio
//! device is kept open between sounds).

use std::sync::OnceLock;

use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

use crate::Sound;

fn make_wav(freq_start: f64, freq_end: f64, ms: u32, amp: f64) -> Vec<u8> {
    let sample_rate = 44_100u32;
    let samples = sample_rate * ms / 1000;
    let data_len = samples * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    let mut phase = 0.0f64;
    for i in 0..samples {
        let t = i as f64 / samples as f64;
        let freq = freq_start + (freq_end - freq_start) * t;
        phase += 2.0 * std::f64::consts::PI * freq / sample_rate as f64;
        let attack = (t * 14.0).min(1.0);
        let release = (1.0 - t).powf(2.4);
        let sample = (phase.sin() * amp * attack * release * 32767.0) as i16;
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn wavs() -> &'static [Vec<u8>; 4] {
    static WAVS: OnceLock<[Vec<u8>; 4]> = OnceLock::new();
    WAVS.get_or_init(|| {
        [
            make_wav(520.0, 780.0, 90, 0.22),  // Open
            make_wav(880.0, 1180.0, 70, 0.20), // Copy
            make_wav(660.0, 660.0, 50, 0.16),  // Toggle
            make_wav(440.0, 380.0, 40, 0.14),  // Click
        ]
    })
}

pub fn play(sound: Sound) {
    let idx = match sound {
        Sound::Open => 0,
        Sound::Copy => 1,
        Sound::Toggle => 2,
        Sound::Click => 3,
    };
    let wav = &wavs()[idx];
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
