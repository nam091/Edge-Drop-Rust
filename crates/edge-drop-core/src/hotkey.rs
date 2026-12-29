//! Parsing and formatting of global hotkey accelerators such as `Alt+C`.
//!
//! The core keeps the platform-neutral key description; the Windows layer maps
//! it to `RegisterHotKey` virtual-key codes and modifier flags.

/// Win32 modifier flags (also used by the platform layer).
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyKey {
    Char(char),
    Digit(u8),
    F(u8),
    Space,
    Tab,
    Enter,
    Escape,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: HotkeyKey,
}

impl Hotkey {
    /// Win32 virtual-key code for `RegisterHotKey`.
    pub fn virtual_key(&self) -> u32 {
        match self.key {
            HotkeyKey::Char(c) => {
                let u = c.to_ascii_uppercase() as u32;
                if (b'A' as u32..=b'Z' as u32).contains(&u) {
                    u
                } else {
                    match c {
                        '`' | '~' => 0xC0,
                        '-' | '_' => 0xBD,
                        '=' | '+' => 0xBB,
                        '[' | '{' => 0xDB,
                        ']' | '}' => 0xDD,
                        '\\' | '|' => 0xDC,
                        ';' | ':' => 0xBA,
                        '\'' | '"' => 0xDE,
                        ',' | '<' => 0xBC,
                        '.' | '>' => 0xBE,
                        '/' | '?' => 0xBF,
                        _ => 0,
                    }
                }
            }
            HotkeyKey::Digit(d) => 0x30 + d as u32,
            HotkeyKey::F(n) => 0x70 + (n.saturating_sub(1)) as u32,
            HotkeyKey::Space => 0x20,
            HotkeyKey::Tab => 0x09,
            HotkeyKey::Enter => 0x0D,
            HotkeyKey::Escape => 0x1B,
            HotkeyKey::Backspace => 0x08,
            HotkeyKey::Delete => 0x2E,
            HotkeyKey::Insert => 0x2D,
            HotkeyKey::Home => 0x24,
            HotkeyKey::End => 0x23,
            HotkeyKey::PageUp => 0x21,
            HotkeyKey::PageDown => 0x22,
            HotkeyKey::Up => 0x26,
            HotkeyKey::Down => 0x28,
            HotkeyKey::Left => 0x25,
            HotkeyKey::Right => 0x27,
        }
    }

    /// Win32 modifier flags for `RegisterHotKey`.
    pub fn modifiers(&self) -> u32 {
        let mut m = 0;
        if self.ctrl {
            m |= MOD_CONTROL;
        }
        if self.alt {
            m |= MOD_ALT;
        }
        if self.shift {
            m |= MOD_SHIFT;
        }
        if self.win {
            m |= MOD_WIN;
        }
        m
    }

    /// Canonical accelerator string, e.g. `Alt+C`, `Ctrl+Shift+Space`.
    pub fn accelerator(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(match self.key {
            HotkeyKey::Char(c) => c.to_ascii_uppercase().to_string(),
            HotkeyKey::Digit(d) => d.to_string(),
            HotkeyKey::F(n) => format!("F{n}"),
            HotkeyKey::Space => "Space".into(),
            HotkeyKey::Tab => "Tab".into(),
            HotkeyKey::Enter => "Enter".into(),
            HotkeyKey::Escape => "Esc".into(),
            HotkeyKey::Backspace => "Backspace".into(),
            HotkeyKey::Delete => "Delete".into(),
            HotkeyKey::Insert => "Insert".into(),
            HotkeyKey::Home => "Home".into(),
            HotkeyKey::End => "End".into(),
            HotkeyKey::PageUp => "PageUp".into(),
            HotkeyKey::PageDown => "PageDown".into(),
            HotkeyKey::Up => "Up".into(),
            HotkeyKey::Down => "Down".into(),
            HotkeyKey::Left => "Left".into(),
            HotkeyKey::Right => "Right".into(),
        });
        parts.join("+")
    }
}

impl std::fmt::Display for Hotkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.accelerator())
    }
}

fn parse_key(token: &str) -> Option<HotkeyKey> {
    let t = token.trim();
    if t.is_empty() {
        return None;
    }
    let upper = t.to_ascii_uppercase();
    match upper.as_str() {
        "SPACE" | "SPACEBAR" => return Some(HotkeyKey::Space),
        "TAB" => return Some(HotkeyKey::Tab),
        "ENTER" | "RETURN" => return Some(HotkeyKey::Enter),
        "ESC" | "ESCAPE" => return Some(HotkeyKey::Escape),
        "BACKSPACE" | "BACK" => return Some(HotkeyKey::Backspace),
        "DELETE" | "DEL" => return Some(HotkeyKey::Delete),
        "INSERT" | "INS" => return Some(HotkeyKey::Insert),
        "HOME" => return Some(HotkeyKey::Home),
        "END" => return Some(HotkeyKey::End),
        "PAGEUP" | "PGUP" => return Some(HotkeyKey::PageUp),
        "PAGEDOWN" | "PGDN" => return Some(HotkeyKey::PageDown),
        "UP" => return Some(HotkeyKey::Up),
        "DOWN" => return Some(HotkeyKey::Down),
        "LEFT" => return Some(HotkeyKey::Left),
        "RIGHT" => return Some(HotkeyKey::Right),
        _ => {}
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Some(HotkeyKey::F(n));
            }
        }
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        if c.is_ascii_alphanumeric() {
            return Some(HotkeyKey::Char(c.to_ascii_uppercase()));
        }
        if "`~-_=+[{]}\\|;:'\",<.>/?".contains(c) {
            return Some(HotkeyKey::Char(c));
        }
    }
    None
}

/// Parse an accelerator string such as `Alt+C` or `Ctrl+Shift+Space`.
/// Returns `None` when there is no key or only modifiers.
pub fn parse_hotkey(input: &str) -> Option<Hotkey> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<HotkeyKey> = None;
    for raw in input.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" | "opt" => alt = true,
            "shift" => shift = true,
            "win" | "windows" | "super" | "meta" | "cmd" | "command" => win = true,
            _ => {
                key = Some(parse_key(token)?);
            }
        }
    }
    let key = key?;
    if !(ctrl || alt || shift || win) {
        return None;
    }
    Some(Hotkey {
        ctrl,
        alt,
        shift,
        win,
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_hotkey() {
        let hk = parse_hotkey("Alt+C").unwrap();
        assert!(hk.alt);
        assert!(!hk.ctrl && !hk.shift && !hk.win);
        assert_eq!(hk.key, HotkeyKey::Char('C'));
        assert_eq!(hk.virtual_key(), 0x43);
        assert_eq!(hk.modifiers(), MOD_ALT);
        assert_eq!(hk.to_string(), "Alt+C");
    }

    #[test]
    fn parses_combinations() {
        let hk = parse_hotkey("Ctrl+Shift+Space").unwrap();
        assert!(hk.ctrl && hk.shift && !hk.alt);
        assert_eq!(hk.key, HotkeyKey::Space);
        assert_eq!(hk.virtual_key(), 0x20);
        assert_eq!(hk.modifiers(), MOD_CONTROL | MOD_SHIFT);
        assert_eq!(hk.to_string(), "Ctrl+Shift+Space");

        let f = parse_hotkey("ctrl+alt+f8").unwrap();
        assert_eq!(f.key, HotkeyKey::F(8));
        assert_eq!(f.virtual_key(), 0x77);
    }

    #[test]
    fn rejects_invalid() {
        assert!(parse_hotkey("").is_none());
        assert!(parse_hotkey("Alt").is_none());
        assert!(parse_hotkey("C").is_none());
        assert!(parse_hotkey("Alt+Nope").is_none());
    }
}
