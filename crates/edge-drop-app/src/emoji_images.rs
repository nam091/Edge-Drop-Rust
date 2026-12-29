//! Lookup table for the bundled Twemoji PNGs (generated at build time).

include!(concat!(env!("OUT_DIR"), "/emoji_pngs.rs"));

pub fn png_for(image_name: &str) -> Option<&'static [u8]> {
    EMOJI_PNGS
        .binary_search_by_key(&image_name, |(name, _)| *name)
        .ok()
        .map(|index| EMOJI_PNGS[index].1)
}
