//! Semantic theme + palette resolver.
//!
//! Games never write `Color::Red` — they ask the theme for `Token::Hazard`
//! and the active theme's palette resolves it for the active color tier
//! (truecolor / 256 / ansi16 / mono). Re-skinning is a config-only change.
//!
//! # Tokens
//!
//! [`Token`] is the closed set of named roles every game can paint with.
//! "Slot1..Slot8" are intentionally generic — Tetris pieces, Bejeweled
//! gems, and a roguelike's faction colors all map onto these.

use ratatui::style::Color;
use serde::{Deserialize, Serialize};

use crate::capabilities::ColorTier;

/// Number of distinct tokens. Bumped when you add a variant below.
pub const TOKEN_COUNT: usize = 21;

/// Semantic palette role. Each variant maps to one cell in [`Palette`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Token {
    Background = 0,
    Surface,
    Border,
    Text,
    TextMuted,
    Accent,
    AccentAlt,
    Success,
    Warning,
    Hazard,
    Info,
    Disabled,
    Slot1,
    Slot2,
    Slot3,
    Slot4,
    Slot5,
    Slot6,
    Slot7,
    Slot8,
    Cursor,
}

impl Token {
    /// Iterate every token in declaration order. Useful for theme tests
    /// (assert every token is covered).
    pub fn all() -> &'static [Token] {
        &[
            Token::Background,
            Token::Surface,
            Token::Border,
            Token::Text,
            Token::TextMuted,
            Token::Accent,
            Token::AccentAlt,
            Token::Success,
            Token::Warning,
            Token::Hazard,
            Token::Info,
            Token::Disabled,
            Token::Slot1,
            Token::Slot2,
            Token::Slot3,
            Token::Slot4,
            Token::Slot5,
            Token::Slot6,
            Token::Slot7,
            Token::Slot8,
            Token::Cursor,
        ]
    }
}

/// One full palette: a color for every token. Loaded from TOML.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    pub background: String,
    pub surface: String,
    pub border: String,
    pub text: String,
    pub text_muted: String,
    pub accent: String,
    pub accent_alt: String,
    pub success: String,
    pub warning: String,
    pub hazard: String,
    pub info: String,
    pub disabled: String,
    pub slot1: String,
    pub slot2: String,
    pub slot3: String,
    pub slot4: String,
    pub slot5: String,
    pub slot6: String,
    pub slot7: String,
    pub slot8: String,
    pub cursor: String,
}

impl Palette {
    /// Look up the raw color string for a token.
    #[must_use]
    pub fn raw(&self, token: Token) -> &str {
        match token {
            Token::Background => &self.background,
            Token::Surface => &self.surface,
            Token::Border => &self.border,
            Token::Text => &self.text,
            Token::TextMuted => &self.text_muted,
            Token::Accent => &self.accent,
            Token::AccentAlt => &self.accent_alt,
            Token::Success => &self.success,
            Token::Warning => &self.warning,
            Token::Hazard => &self.hazard,
            Token::Info => &self.info,
            Token::Disabled => &self.disabled,
            Token::Slot1 => &self.slot1,
            Token::Slot2 => &self.slot2,
            Token::Slot3 => &self.slot3,
            Token::Slot4 => &self.slot4,
            Token::Slot5 => &self.slot5,
            Token::Slot6 => &self.slot6,
            Token::Slot7 => &self.slot7,
            Token::Slot8 => &self.slot8,
            Token::Cursor => &self.cursor,
        }
    }
}

/// Full theme. Each color tier holds its own [`Palette`] so a single theme
/// can downgrade gracefully on terminals without truecolor support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub truecolor: Palette,
    pub indexed256: Palette,
    pub ansi16: Palette,
    pub mono: Palette,
}

impl Theme {
    /// Parse a theme TOML string.
    pub fn parse(text: &str) -> arcade_core::Result<Self> {
        toml::from_str(text).map_err(|e| arcade_core::Error::config(format!("theme: {e}")))
    }

    /// Pick the palette for the given color tier.
    #[must_use]
    pub fn palette(&self, tier: ColorTier) -> &Palette {
        match tier {
            ColorTier::Truecolor => &self.truecolor,
            ColorTier::Indexed256 => &self.indexed256,
            ColorTier::Ansi16 => &self.ansi16,
            ColorTier::Mono => &self.mono,
        }
    }

    /// Resolve a token to a `ratatui::Color` at the given tier.
    #[must_use]
    pub fn color(&self, token: Token, tier: ColorTier) -> Color {
        parse_color_string(self.palette(tier).raw(token)).unwrap_or(Color::Reset)
    }

    /// Kebab-case identifier derived from [`Theme::name`], e.g.
    /// `"Gruvbox Dark"` -> `"gruvbox-dark"`. This is the form used in
    /// `settings.toml`, on the CLI, and in the in-hub theme picker.
    #[must_use]
    pub fn slug(&self) -> String {
        slugify(&self.name)
    }
}

/// Lowercase and collapse every run of non-alphanumeric characters into a
/// single dash, so `"Okabe-Ito"`, `"okabe ito"`, and `"OKABE_ITO"` all name
/// the same theme.
fn slugify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending_dash = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out
}

/// Parse one of:
/// - `"#rrggbb"` -> `Color::Rgb`
/// - `"123"` (decimal 0..=255) -> `Color::Indexed`
/// - `"red"` / `"bright_red"` / `"reset"` etc. -> `Color::*`
///
/// Anything unrecognized returns `None` (caller falls back to `Reset`).
fn parse_color_string(s: &str) -> Option<Color> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(Color::Rgb(r, g, b));
        }
        return None;
    }
    if let Ok(n) = trimmed.parse::<u8>() {
        return Some(Color::Indexed(n));
    }
    Some(match trimmed.to_ascii_lowercase().as_str() {
        "reset" | "default" => Color::Reset,
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "darkgray" | "darkgrey" => Color::DarkGray,
        "lightred" | "bright_red" => Color::LightRed,
        "lightgreen" | "bright_green" => Color::LightGreen,
        "lightyellow" | "bright_yellow" => Color::LightYellow,
        "lightblue" | "bright_blue" => Color::LightBlue,
        "lightmagenta" | "bright_magenta" => Color::LightMagenta,
        "lightcyan" | "bright_cyan" => Color::LightCyan,
        "white" => Color::White,
        _ => return None,
    })
}

/// Static registry of bundled themes.
///
/// Embedded via `include_str!` so the binary stays single-file and the
/// arcade always has a working palette even when the user has no
/// `assets/themes/` directory deployed.
pub struct ThemeRegistry {
    themes: Vec<Theme>,
}

impl ThemeRegistry {
    /// Build the registry by parsing every bundled theme. Panics on a
    /// malformed bundled theme (those are static data, so a panic at
    /// startup is the right behavior — it means we shipped a broken theme).
    #[must_use]
    pub fn bundled() -> Self {
        let bundled: &[(&str, &str)] = &[
            (
                "solarized-dark",
                include_str!("../../../assets/themes/solarized-dark.toml"),
            ),
            (
                "solarized-light",
                include_str!("../../../assets/themes/solarized-light.toml"),
            ),
            (
                "gruvbox-dark",
                include_str!("../../../assets/themes/gruvbox-dark.toml"),
            ),
            (
                "dracula",
                include_str!("../../../assets/themes/dracula.toml"),
            ),
            (
                "okabe-ito",
                include_str!("../../../assets/themes/okabe-ito.toml"),
            ),
            ("mono", include_str!("../../../assets/themes/mono.toml")),
        ];
        let themes: Vec<Theme> = bundled
            .iter()
            .map(|(name, text)| {
                Theme::parse(text)
                    .unwrap_or_else(|e| panic!("bundled theme '{name}' failed to parse: {e}"))
            })
            .collect();
        Self { themes }
    }

    /// Look up a theme by display name or slug. Both `"Gruvbox Dark"` and
    /// `"gruvbox-dark"` resolve to the same theme, so a name copied out of
    /// the theme picker works verbatim in `settings.toml`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Theme> {
        let wanted = slugify(name);
        self.themes.iter().find(|t| slugify(&t.name) == wanted)
    }

    /// Default theme: gruvbox-dark (matches Settings::default()).
    #[must_use]
    pub fn default_theme(&self) -> &Theme {
        self.get("gruvbox-dark")
            .or_else(|| self.themes.first())
            .expect("registry must contain at least one theme")
    }

    /// Slug of every bundled theme, in load order. Drives the theme picker
    /// and `arcade doctor`.
    #[must_use]
    pub fn slugs(&self) -> Vec<String> {
        self.themes.iter().map(Theme::slug).collect()
    }

    /// Index of the theme matching `name`, for cycling in the picker.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        let wanted = slugify(name);
        self.themes.iter().position(|t| slugify(&t.name) == wanted)
    }

    /// All bundled themes in load order.
    #[must_use]
    pub fn all(&self) -> &[Theme] {
        &self.themes
    }
}

impl std::fmt::Debug for ThemeRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ThemeRegistry")
            .field("count", &self.themes.len())
            .field(
                "names",
                &self.themes.iter().map(|t| &t.name).collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_color() {
        assert_eq!(
            parse_color_string("#ff8800"),
            Some(Color::Rgb(0xff, 0x88, 0x00))
        );
        assert_eq!(parse_color_string("#abc"), None);
        assert_eq!(parse_color_string("#zzzzzz"), None);
    }

    #[test]
    fn parses_indexed_color() {
        assert_eq!(parse_color_string("0"), Some(Color::Indexed(0)));
        assert_eq!(parse_color_string("255"), Some(Color::Indexed(255)));
        assert_eq!(parse_color_string("256"), None);
    }

    #[test]
    fn parses_named_color_aliases() {
        assert_eq!(parse_color_string("red"), Some(Color::Red));
        assert_eq!(parse_color_string("BRIGHT_RED"), Some(Color::LightRed));
        assert_eq!(parse_color_string("grey"), Some(Color::Gray));
        assert_eq!(parse_color_string("xxx"), None);
    }

    #[test]
    fn slugs_are_kebab_case() {
        assert_eq!(slugify("Gruvbox Dark"), "gruvbox-dark");
        assert_eq!(slugify("Okabe-Ito"), "okabe-ito");
        assert_eq!(slugify("  Solarized   Light  "), "solarized-light");
        assert_eq!(slugify("Mono"), "mono");
    }

    #[test]
    fn lookup_accepts_slug_and_display_name() {
        let r = ThemeRegistry::bundled();
        // Regression: settings.toml ships `theme = "gruvbox-dark"`, which
        // must resolve even though the theme's display name has a space.
        assert_eq!(
            r.get("gruvbox-dark").map(|t| t.name.as_str()),
            Some("Gruvbox Dark")
        );
        assert_eq!(
            r.get("Gruvbox Dark").map(|t| t.name.as_str()),
            Some("Gruvbox Dark")
        );
        assert_eq!(
            r.get("okabe-ito").map(|t| t.name.as_str()),
            Some("Okabe-Ito")
        );
        assert!(r.get("nope").is_none());
    }

    #[test]
    fn default_theme_is_gruvbox_not_a_fallback() {
        let r = ThemeRegistry::bundled();
        assert_eq!(r.default_theme().slug(), "gruvbox-dark");
    }

    #[test]
    fn every_bundled_slug_round_trips_through_get() {
        let r = ThemeRegistry::bundled();
        for slug in r.slugs() {
            assert!(r.get(&slug).is_some(), "slug {slug} did not resolve");
        }
    }

    #[test]
    fn bundled_registry_has_all_themes() {
        let r = ThemeRegistry::bundled();
        assert!(r.get("Gruvbox Dark").is_some());
        assert!(r.get("Solarized Dark").is_some());
        assert!(r.get("Solarized Light").is_some());
        assert!(r.get("Dracula").is_some());
        assert!(r.get("Okabe-Ito").is_some());
        assert!(r.get("Mono").is_some());
        assert_eq!(r.all().len(), 6);
    }

    #[test]
    fn every_token_resolves_in_every_bundled_theme_at_every_tier() {
        let r = ThemeRegistry::bundled();
        for theme in r.all() {
            for &tier in &[
                ColorTier::Truecolor,
                ColorTier::Indexed256,
                ColorTier::Ansi16,
                ColorTier::Mono,
            ] {
                for &token in Token::all() {
                    let raw = theme.palette(tier).raw(token);
                    assert!(
                        parse_color_string(raw).is_some(),
                        "theme {:?} tier {:?} token {:?} has unparseable color {:?}",
                        theme.name,
                        tier,
                        token,
                        raw
                    );
                }
            }
        }
    }
}
