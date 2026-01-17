//! `settings.toml` — user-facing arcade configuration.
//!
//! Loaded once at startup, written back when the user changes a setting in
//! the hub. Schema-versioned via the `version` field so we can migrate
//! older files without losing data.

use std::fs;

use serde::{Deserialize, Serialize};

use crate::capabilities::ColorTier;
use crate::paths::{atomic_write, Paths};

/// Current settings.toml schema version.
pub const SETTINGS_VERSION: u32 = 1;

/// Color tier override. `Auto` means "use the runtime's capability probe";
/// the other variants force a specific tier (useful for screenshots and
/// for users on terminals that lie about capabilities).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorOverride {
    #[default]
    Auto,
    Truecolor,
    Indexed256,
    Ansi16,
    Mono,
}

impl ColorOverride {
    /// Resolve to a concrete `ColorTier`, applying the override if any.
    #[must_use]
    pub fn resolve(self, detected: ColorTier) -> ColorTier {
        match self {
            ColorOverride::Auto => detected,
            ColorOverride::Truecolor => ColorTier::Truecolor,
            ColorOverride::Indexed256 => ColorTier::Indexed256,
            ColorOverride::Ansi16 => ColorTier::Ansi16,
            ColorOverride::Mono => ColorTier::Mono,
        }
    }
}

/// Glyph mode: pretty Unicode (default) vs ASCII fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlyphMode {
    #[default]
    Unicode,
    Ascii,
}

/// Top-level settings struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// Active theme name (matches a file in `assets/themes/`).
    pub theme: String,
    pub color_override: ColorOverride,
    pub glyphs: GlyphMode,
    /// Render fps cap (effective only between 30 and 144).
    pub render_fps: u32,
    /// Reduced-motion mode disables flashes / shakes / fast animations
    /// (accessibility setting).
    pub reduced_motion: bool,
    /// Stdout-friendly screen-reader mode (Phase 9). Disables raw mode
    /// and renders state to stdout in plain text.
    pub screen_reader: bool,
    /// Last-played game id, restored at the top of the hub menu.
    pub last_played: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            theme: "gruvbox-dark".into(),
            color_override: ColorOverride::Auto,
            glyphs: GlyphMode::Unicode,
            render_fps: 60,
            reduced_motion: false,
            screen_reader: false,
            last_played: None,
        }
    }
}

impl Settings {
    /// Load from disk if present, else return defaults. Unrecognized files
    /// are surfaced as a parse error so the user notices instead of having
    /// their settings silently reset.
    pub fn load(paths: &Paths) -> arcade_core::Result<Self> {
        let path = paths.settings_file();
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&path).map_err(arcade_core::Error::Io)?;
        let mut settings: Self = toml::from_str(&text)
            .map_err(|e| arcade_core::Error::config(format!("settings.toml: {e}")))?;
        settings = migrate(settings);
        Ok(settings)
    }

    /// Save to disk atomically. Creates the config dir if needed.
    pub fn save(&self, paths: &Paths) -> arcade_core::Result<()> {
        paths.ensure_dirs()?;
        let text = toml::to_string_pretty(self)
            .map_err(|e| arcade_core::Error::config(format!("serialize settings: {e}")))?;
        atomic_write(&paths.settings_file(), text.as_bytes())?;
        Ok(())
    }
}

/// Apply migrations from older schema versions to the current one.
/// Adding a new version means: bump `SETTINGS_VERSION`, add a match arm.
fn migrate(mut s: Settings) -> Settings {
    // No migrations yet — schema is at v1.
    if s.version > SETTINGS_VERSION {
        // Forward-compatibility: keep what we can, log via stderr is fine
        // here since the hub will surface a startup toast as well.
        eprintln!(
            "warning: settings.toml version {} is newer than supported {}; using defaults for unknown fields",
            s.version, SETTINGS_VERSION
        );
    }
    s.version = SETTINGS_VERSION;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_through_toml() {
        let s = Settings::default();
        let text = toml::to_string_pretty(&s).unwrap();
        let parsed: Settings = toml::from_str(&text).unwrap();
        assert_eq!(s, parsed);
    }

    #[test]
    fn missing_file_yields_defaults() {
        // Use a path we know doesn't exist.
        let paths = Paths {
            config_dir: std::env::temp_dir().join("arcade-test-missing-config-XXX"),
            data_dir: std::env::temp_dir().join("arcade-test-missing-data-XXX"),
            cache_dir: std::env::temp_dir().join("arcade-test-missing-cache-XXX"),
        };
        let s = Settings::load(&paths).unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = std::env::temp_dir().join(format!("arcade-test-{}", std::process::id()));
        let paths = Paths {
            config_dir: dir.clone(),
            data_dir: dir.join("data"),
            cache_dir: dir.join("cache"),
        };
        let original = Settings {
            theme: "dracula".into(),
            glyphs: GlyphMode::Ascii,
            last_played: Some("snake".into()),
            ..Settings::default()
        };
        original.save(&paths).unwrap();

        let loaded = Settings::load(&paths).unwrap();
        assert_eq!(original, loaded);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn color_override_resolves() {
        assert_eq!(
            ColorOverride::Auto.resolve(ColorTier::Indexed256),
            ColorTier::Indexed256
        );
        assert_eq!(
            ColorOverride::Mono.resolve(ColorTier::Truecolor),
            ColorTier::Mono
        );
    }
}
