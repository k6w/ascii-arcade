//! Human-readable key binding parser and formatter.
//!
//! [`KeyBinding`] is the textual form users write in `keymap.toml`:
//!
//! ```text
//! "a"            "Up"          "Enter"
//! "Ctrl+c"       "Shift+Tab"   "Alt+Enter"
//! "Ctrl+Shift+P" "F5"          "Cmd+Q"
//! ```
//!
//! Parsing is permissive about whitespace, segment order (`Shift+Ctrl+x`
//! works), and the case of *named* keys (`up`, `Up`, `UP` all parse).
//! Single-char codes preserve case so `KeyBinding::from_str("A")` and
//! `from_str("a")` are distinct bindings.
//!
//! Formatting is canonical: modifiers in the order Ctrl, Alt, Shift, Cmd,
//! then the key, joined by `+`. This makes `Display` reversible — round
//! tripping a parsed binding yields a stable string.

use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};
use crate::event::{KeyCode, KeyEvent, KeyModifiers};

/// A user-facing key binding. Wraps [`KeyEvent`] with parse/display
/// implementations and a few ergonomic constructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyBinding(pub KeyEvent);

impl KeyBinding {
    /// Build a binding from a [`KeyEvent`].
    #[must_use]
    pub const fn from_event(ev: KeyEvent) -> Self {
        Self(ev)
    }

    /// Underlying key event.
    #[must_use]
    pub const fn event(self) -> KeyEvent {
        self.0
    }
}

impl From<KeyEvent> for KeyBinding {
    fn from(ev: KeyEvent) -> Self {
        Self(ev)
    }
}

impl From<KeyBinding> for KeyEvent {
    fn from(b: KeyBinding) -> Self {
        b.0
    }
}

fn parse_key_code(s: &str) -> Option<KeyCode> {
    // Single-char fast path — case-sensitive (so 'A' != 'a').
    let mut chars = s.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return Some(KeyCode::Char(c));
    }

    let lower = s.to_ascii_lowercase();
    match lower.as_str() {
        "enter" | "return" => Some(KeyCode::Enter),
        "esc" | "escape" => Some(KeyCode::Esc),
        "tab" => Some(KeyCode::Tab),
        "backtab" | "shifttab" => Some(KeyCode::BackTab),
        "backspace" | "bs" => Some(KeyCode::Backspace),
        "delete" | "del" => Some(KeyCode::Delete),
        "insert" | "ins" => Some(KeyCode::Insert),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" | "pgup" => Some(KeyCode::PageUp),
        "pagedown" | "pgdn" | "pgdown" => Some(KeyCode::PageDown),
        "space" | "spc" => Some(KeyCode::Char(' ')),
        s if s.starts_with('f') => {
            let n: u8 = s[1..].parse().ok()?;
            if (1..=24).contains(&n) {
                Some(KeyCode::F(n))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn parse_modifier(s: &str, mods: &mut KeyModifiers) -> bool {
    match s.to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "c" => {
            mods.ctrl = true;
            true
        }
        "shift" | "s" => {
            mods.shift = true;
            true
        }
        "alt" | "opt" | "option" | "a" => {
            mods.alt = true;
            true
        }
        "cmd" | "super" | "win" | "meta" => {
            mods.meta = true;
            true
        }
        _ => false,
    }
}

impl FromStr for KeyBinding {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(Error::key_binding("empty binding"));
        }

        let segments: Vec<&str> = trimmed.split('+').map(str::trim).collect();
        if segments.iter().any(|s| s.is_empty()) {
            return Err(Error::key_binding(format!("malformed binding: {input}")));
        }

        let (last, rest) = segments.split_last().expect("non-empty checked above");
        let mut modifiers = KeyModifiers::default();
        for seg in rest {
            if !parse_modifier(seg, &mut modifiers) {
                return Err(Error::key_binding(format!("unknown modifier: {seg}")));
            }
        }

        let code = parse_key_code(last)
            .ok_or_else(|| Error::key_binding(format!("unknown key: {last}")))?;

        Ok(KeyBinding(KeyEvent { code, modifiers }))
    }
}

fn format_key_code(code: KeyCode) -> String {
    match code {
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".to_string(),
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::BackTab => "BackTab".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Delete => "Delete".to_string(),
        KeyCode::Insert => "Insert".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        KeyCode::Home => "Home".to_string(),
        KeyCode::End => "End".to_string(),
        KeyCode::PageUp => "PageUp".to_string(),
        KeyCode::PageDown => "PageDown".to_string(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::Unknown => "Unknown".to_string(),
    }
}

impl fmt::Display for KeyBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.0.modifiers;
        let mut out = String::new();
        if m.ctrl {
            out.push_str("Ctrl+");
        }
        if m.alt {
            out.push_str("Alt+");
        }
        if m.shift {
            out.push_str("Shift+");
        }
        if m.meta {
            out.push_str("Cmd+");
        }
        out.push_str(&format_key_code(self.0.code));
        f.write_str(&out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(code: KeyCode, m: KeyModifiers) -> KeyEvent {
        KeyEvent { code, modifiers: m }
    }

    #[test]
    fn parses_plain_chars() {
        assert_eq!(
            "a".parse::<KeyBinding>().unwrap().event(),
            KeyEvent::char('a'),
        );
        assert_eq!(
            "A".parse::<KeyBinding>().unwrap().event(),
            KeyEvent::char('A'),
        );
        assert_eq!(
            "1".parse::<KeyBinding>().unwrap().event(),
            KeyEvent::char('1'),
        );
    }

    #[test]
    fn parses_named_keys_case_insensitively() {
        for s in ["Up", "up", "UP"] {
            assert_eq!(s.parse::<KeyBinding>().unwrap().event().code, KeyCode::Up,);
        }
        assert_eq!(
            "PgDn".parse::<KeyBinding>().unwrap().event().code,
            KeyCode::PageDown,
        );
    }

    #[test]
    fn parses_modifier_combos_in_any_order() {
        let a = "Ctrl+Shift+P".parse::<KeyBinding>().unwrap();
        let b = "Shift+Ctrl+P".parse::<KeyBinding>().unwrap();
        assert_eq!(a, b);
        assert!(a.event().modifiers.ctrl);
        assert!(a.event().modifiers.shift);
        assert!(!a.event().modifiers.alt);
    }

    #[test]
    fn parses_function_keys() {
        let f5 = "F5".parse::<KeyBinding>().unwrap();
        assert_eq!(f5.event().code, KeyCode::F(5));
        assert!("F0".parse::<KeyBinding>().is_err()); // out of range
        assert!("F25".parse::<KeyBinding>().is_err());
    }

    #[test]
    fn parses_space_alias() {
        let s = "Space".parse::<KeyBinding>().unwrap();
        assert_eq!(s.event().code, KeyCode::Char(' '));
    }

    #[test]
    fn rejects_garbage() {
        assert!("".parse::<KeyBinding>().is_err());
        assert!("Ctrl+".parse::<KeyBinding>().is_err());
        assert!("Quux".parse::<KeyBinding>().is_err());
        assert!("Ctrl+Quux".parse::<KeyBinding>().is_err());
    }

    #[test]
    fn round_trip_via_display() {
        let cases = [
            "a",
            "A",
            "Up",
            "Enter",
            "Ctrl+c",
            "Ctrl+Shift+P",
            "Alt+Enter",
            "F12",
            "Space",
            "Cmd+q",
        ];
        for input in cases {
            let parsed: KeyBinding = input.parse().unwrap();
            let formatted = parsed.to_string();
            // Re-parsing the formatted form yields an identical event.
            let reparsed: KeyBinding = formatted.parse().unwrap();
            assert_eq!(parsed, reparsed, "round-trip mismatch for {input}");
        }
    }

    #[test]
    fn display_canonicalizes_modifier_order() {
        let b = KeyBinding(ev(
            KeyCode::Char('p'),
            KeyModifiers {
                ctrl: true,
                alt: true,
                shift: true,
                meta: true,
            },
        ));
        assert_eq!(b.to_string(), "Ctrl+Alt+Shift+Cmd+p");
    }
}
