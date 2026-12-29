//! Color detection, parsing and conversion (HEX / RGB / HSL) for swatch cards.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub struct ColorInfo {
    pub css_color: String,
    pub display_text: String,
    pub secondary_text: String,
    pub is_light: bool,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorFormats {
    pub source: ColorFormat,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

fn clamp_f(v: f64, min: f64, max: f64) -> f64 {
    v.min(max).max(min)
}

fn to_hex2(n: f64) -> String {
    format!("{:02x}", clamp_f(n, 0.0, 255.0).round() as u8)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let h = (((h % 360.0) + 360.0) % 360.0) / 360.0;
    let s = clamp_f(s, 0.0, 100.0) / 100.0;
    let l = clamp_f(l, 0.0, 100.0) / 100.0;
    if s == 0.0 {
        let val = (l * 255.0).round() as u8;
        return (val, val, val);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f64| -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        (hue2rgb(h + 1.0 / 3.0) * 255.0).round() as u8,
        (hue2rgb(h) * 255.0).round() as u8,
        (hue2rgb(h - 1.0 / 3.0) * 255.0).round() as u8,
    )
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u32, u32, u32) {
    let rn = r as f64 / 255.0;
    let gn = g as f64 / 255.0;
    let bn = b as f64 / 255.0;
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let l = (max + min) / 2.0;
    if max == min {
        return (0, 0, (l * 100.0).round() as u32);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == rn {
        (gn - bn) / d + if gn < bn { 6.0 } else { 0.0 }
    } else if max == gn {
        (bn - rn) / d + 2.0
    } else {
        (rn - gn) / d + 4.0
    };
    (
        ((h * 60.0).round() as u32) % 360,
        (s * 100.0).round() as u32,
        (l * 100.0).round() as u32,
    )
}

fn brightness(r: u8, g: u8, b: u8, a: f64) -> bool {
    let perceived = (r as f64 * 299.0 + g as f64 * 587.0 + b as f64 * 114.0) / 1000.0;
    let effective = perceived * a + 20.0 * (1.0 - a);
    effective >= 140.0
}

fn parse_alpha(raw: &str) -> f64 {
    if let Some(pct) = raw.strip_suffix('%') {
        clamp_f(pct.parse::<f64>().unwrap_or(1.0) / 100.0, 0.0, 1.0)
    } else {
        clamp_f(raw.parse::<f64>().unwrap_or(1.0), 0.0, 1.0)
    }
}

/// Parse a HEX, RGB(A) or HSL(A) color string; `None` when it is not a color code.
pub fn parse_color(raw: &str) -> Option<ColorInfo> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    // 1. HEX
    if let Some(hex) = s.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let valid = bytes.iter().all(|b| b.is_ascii_hexdigit());
        let lens = [3usize, 4, 6, 8];
        if valid && lens.contains(&bytes.len()) {
            let digits: Vec<u8> = bytes
                .iter()
                .map(|b| (*b as char).to_digit(16).unwrap_or(0) as u8)
                .collect();
            let (r, g, b, a) = match digits.len() {
                3 => (digits[0] * 17, digits[1] * 17, digits[2] * 17, 1.0),
                4 => (
                    digits[0] * 17,
                    digits[1] * 17,
                    digits[2] * 17,
                    (digits[3] * 17) as f64 / 255.0,
                ),
                6 => (
                    digits[0] * 16 + digits[1],
                    digits[2] * 16 + digits[3],
                    digits[4] * 16 + digits[5],
                    1.0,
                ),
                _ => (
                    digits[0] * 16 + digits[1],
                    digits[2] * 16 + digits[3],
                    digits[4] * 16 + digits[5],
                    (digits[6] * 16 + digits[7]) as f64 / 255.0,
                ),
            };
            let is_light = brightness(r, g, b, a);
            let secondary = if a < 1.0 {
                format!("rgba({r}, {g}, {b}, {})", (a * 100.0).round() / 100.0)
            } else {
                format!("rgb({r}, {g}, {b})")
            };
            return Some(ColorInfo {
                css_color: s.to_string(),
                display_text: s.to_string(),
                secondary_text: secondary,
                is_light,
                r,
                g,
                b,
                a,
            });
        }
    }

    // 2. RGB / RGBA (comma or modern space syntax)
    if let Some(inner) = strip_fn(s, &["rgb(", "rgba("]) {
        let body = inner.strip_suffix(')')?;
        let comma_parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
        let (r, g, b, a_raw): (u8, u8, u8, Option<&str>) =
            if comma_parts.len() == 3 || comma_parts.len() == 4 {
                if comma_parts.len() == 4 || body.contains(',') {
                    (
                        comma_parts[0].parse::<i64>().ok()?.clamp(0, 255) as u8,
                        comma_parts[1].parse::<i64>().ok()?.clamp(0, 255) as u8,
                        comma_parts[2].parse::<i64>().ok()?.clamp(0, 255) as u8,
                        comma_parts.get(3).copied(),
                    )
                } else {
                    return None;
                }
            } else {
                let (rgb_part, alpha_part) = match body.split_once('/') {
                    Some((left, right)) => (left.trim(), Some(right.trim())),
                    None => (body.trim(), None),
                };
                let nums: Vec<&str> = rgb_part.split_whitespace().collect();
                if nums.len() != 3 {
                    return None;
                }
                (
                    nums[0].parse::<i64>().ok()?.clamp(0, 255) as u8,
                    nums[1].parse::<i64>().ok()?.clamp(0, 255) as u8,
                    nums[2].parse::<i64>().ok()?.clamp(0, 255) as u8,
                    alpha_part,
                )
            };
        let a = a_raw.map(parse_alpha).unwrap_or(1.0);
        let is_light = brightness(r, g, b, a);
        let hex = format!(
            "#{}{}{}{}",
            to_hex2(r as f64),
            to_hex2(g as f64),
            to_hex2(b as f64),
            if a < 1.0 {
                to_hex2((a * 255.0).round())
            } else {
                String::new()
            }
        );
        return Some(ColorInfo {
            css_color: s.to_string(),
            display_text: s.to_string(),
            secondary_text: hex,
            is_light,
            r,
            g,
            b,
            a,
        });
    }

    // 3. HSL / HSLA
    if let Some(inner) = strip_fn(s, &["hsl(", "hsla("]) {
        let body = inner.strip_suffix(')')?;
        let (h, sat, l, a_raw): (f64, f64, f64, Option<&str>) = if body.contains(',') {
            let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
            if parts.len() != 3 && parts.len() != 4 {
                return None;
            }
            (
                parse_hue(parts[0])?,
                parse_percent(parts[1])?,
                parse_percent(parts[2])?,
                parts.get(3).copied(),
            )
        } else {
            let (hsl_part, alpha_part) = match body.split_once('/') {
                Some((left, right)) => (left.trim(), Some(right.trim())),
                None => (body.trim(), None),
            };
            let nums: Vec<&str> = hsl_part.split_whitespace().collect();
            if nums.len() != 3 {
                return None;
            }
            (
                parse_hue(nums[0])?,
                parse_percent(nums[1])?,
                parse_percent(nums[2])?,
                alpha_part,
            )
        };
        let a = a_raw.map(parse_alpha).unwrap_or(1.0);
        let (r, g, b) = hsl_to_rgb(h, sat, l);
        let is_light = brightness(r, g, b, a);
        let hex = format!(
            "#{}{}{}{}",
            to_hex2(r as f64),
            to_hex2(g as f64),
            to_hex2(b as f64),
            if a < 1.0 {
                to_hex2((a * 255.0).round())
            } else {
                String::new()
            }
        );
        return Some(ColorInfo {
            css_color: s.to_string(),
            display_text: s.to_string(),
            secondary_text: hex,
            is_light,
            r,
            g,
            b,
            a,
        });
    }

    None
}

fn strip_fn<'a>(s: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let lower = s.to_ascii_lowercase();
    for p in prefixes {
        if lower.starts_with(p) {
            return Some(&s[p.len()..]);
        }
    }
    None
}

fn parse_hue(raw: &str) -> Option<f64> {
    let t = raw
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let v = t.parse::<f64>().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn parse_percent(raw: &str) -> Option<f64> {
    let t = raw.trim().trim_end_matches('%');
    let v = t.parse::<f64>().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

/// True when the text is a simple HEX color code (as captured on the clipboard).
pub fn is_hex_color_text(text: &str) -> bool {
    let t = text.trim();
    let Some(hex) = t.strip_prefix('#') else {
        return false;
    };
    let len = hex.len();
    (len == 3 || len == 6 || len == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn alpha_text(a: f64) -> String {
    format!("{}", (a * 100.0).round() / 100.0)
}

/// The same color written as HEX, RGB and HSL (with alpha when translucent),
/// or `None` when `raw` is not a color code [`parse_color`] accepts.
pub fn color_formats(raw: &str) -> Option<ColorFormats> {
    let c = parse_color(raw)?;
    let s = raw.trim();
    let source = if s.starts_with('#') {
        ColorFormat::Hex
    } else if s.to_ascii_lowercase().starts_with("rgb") {
        ColorFormat::Rgb
    } else {
        ColorFormat::Hsl
    };
    let translucent = c.a < 1.0;
    let hex = format!(
        "#{}{}{}{}",
        to_hex2(c.r as f64),
        to_hex2(c.g as f64),
        to_hex2(c.b as f64),
        if translucent {
            to_hex2((c.a * 255.0).round())
        } else {
            String::new()
        }
    );
    let rgb = if translucent {
        format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, alpha_text(c.a))
    } else {
        format!("rgb({}, {}, {})", c.r, c.g, c.b)
    };
    let (h, sat, l) = rgb_to_hsl(c.r, c.g, c.b);
    let hsl = if translucent {
        format!("hsla({h}, {sat}%, {l}%, {})", alpha_text(c.a))
    } else {
        format!("hsl({h}, {sat}%, {l}%)")
    };
    Some(ColorFormats {
        source,
        hex: if source == ColorFormat::Hex {
            s.to_string()
        } else {
            hex
        },
        rgb: if source == ColorFormat::Rgb {
            s.to_string()
        } else {
            rgb
        },
        hsl: if source == ColorFormat::Hsl {
            s.to_string()
        } else {
            hsl
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_forms() {
        let c = parse_color("#ff8800").unwrap();
        assert_eq!((c.r, c.g, c.b), (255, 136, 0));
        assert!((c.a - 1.0).abs() < 1e-9);
        assert!(c.is_light);
        let short = parse_color("#f80").unwrap();
        assert_eq!((short.r, short.g, short.b), (255, 136, 0));
        let alpha = parse_color("#ff880080").unwrap();
        assert!((alpha.a - 128.0 / 255.0).abs() < 0.01);
        assert!(parse_color("#12").is_none());
        assert!(parse_color("not a color").is_none());
    }

    #[test]
    fn parses_rgb_and_hsl() {
        let c = parse_color("rgb(255, 136, 0)").unwrap();
        assert_eq!(c.secondary_text, "#ff8800");
        let space = parse_color("rgb(255 136 0 / 50%)").unwrap();
        assert!((space.a - 0.5).abs() < 1e-9);
        assert_eq!(space.secondary_text, "#ff880080");
        let h = parse_color("hsl(120, 100%, 50%)").unwrap();
        assert_eq!((h.r, h.g, h.b), (0, 255, 0));
        let hsl_space = parse_color("hsl(0 100% 50% / 0.5)").unwrap();
        assert_eq!((hsl_space.r, hsl_space.g, hsl_space.b), (255, 0, 0));
        assert!((hsl_space.a - 0.5).abs() < 1e-9);
    }

    #[test]
    fn color_formats_roundtrip() {
        let f = color_formats("#ff8800").unwrap();
        assert_eq!(f.source, ColorFormat::Hex);
        assert_eq!(f.hex, "#ff8800");
        assert_eq!(f.rgb, "rgb(255, 136, 0)");
        assert_eq!(f.hsl, "hsl(32, 100%, 50%)");

        let g = color_formats("rgb(0, 128, 255)").unwrap();
        assert_eq!(g.hex, "#0080ff");
        assert_eq!(g.rgb, "rgb(0, 128, 255)");
        assert_eq!(g.hsl, "hsl(210, 100%, 50%)");

        let translucent = color_formats("rgba(255, 0, 0, 0.5)").unwrap();
        assert_eq!(translucent.hex, "#ff000080");
        assert_eq!(translucent.rgb, "rgba(255, 0, 0, 0.5)");
        assert_eq!(translucent.hsl, "hsla(0, 100%, 50%, 0.5)");
    }

    #[test]
    fn light_detection() {
        assert!(parse_color("#ffffff").unwrap().is_light);
        assert!(!parse_color("#000000").unwrap().is_light);
    }
}
