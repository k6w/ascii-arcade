//! Terminal capability probe.
//!
//! Inspects environment variables to classify the host terminal's color
//! support, Unicode support, and a few related flags. Active queries
//! (writing a CSI escape and parsing the reply) are deferred — this
//! passive probe is fast, side-effect free, and good enough for the
//! 95% case across Windows Terminal / iTerm2 / Terminal.app / kitty /
//! alacritty / wezterm / gnome-terminal / tmux.

use std::env;

/// Color depth supported by the active terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorTier {
    /// 24-bit true color.
    Truecolor,
    /// 256-color indexed palette.
    Indexed256,
    /// Standard 16 ANSI colors.
    Ansi16,
    /// Monochrome (NO_COLOR set, or dumb terminal).
    Mono,
}

/// Result of the capability probe.
#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub color: ColorTier,
    /// Likely Unicode-rendering capable. Falls back to `false` for `dumb`,
    /// `linux` console, and explicit `--ascii` overrides.
    pub unicode: bool,
    /// True when the user has set `NO_COLOR` (https://no-color.org).
    pub no_color: bool,
    /// Whether the host is running on Windows. Drives a few behaviors
    /// (e.g. spin-sleep usage on Windows for accurate frame pacing).
    pub windows: bool,
}

impl Capabilities {
    /// Probe the environment and produce a [`Capabilities`] snapshot.
    #[must_use]
    pub fn detect() -> Self {
        let no_color = env::var("NO_COLOR").is_ok_and(|s| !s.is_empty());
        let term = env::var("TERM").unwrap_or_default();
        let colorterm = env::var("COLORTERM").unwrap_or_default();
        let lang = env::var("LANG").unwrap_or_default();
        let lc_all = env::var("LC_ALL").unwrap_or_default();

        let color = if no_color || term == "dumb" {
            ColorTier::Mono
        } else if colorterm.eq_ignore_ascii_case("truecolor")
            || colorterm.eq_ignore_ascii_case("24bit")
        {
            ColorTier::Truecolor
        } else if term.contains("256color") {
            ColorTier::Indexed256
        } else if term.contains("kitty")
            || term.starts_with("xterm")
            || term.starts_with("screen")
            || term.starts_with("tmux")
            || term == "alacritty"
            || term == "wezterm"
        {
            ColorTier::Truecolor
        } else if !term.is_empty() {
            ColorTier::Ansi16
        } else {
            // No TERM at all — typical on Windows Terminal which sets WT_SESSION instead.
            if env::var("WT_SESSION").is_ok() {
                ColorTier::Truecolor
            } else {
                ColorTier::Ansi16
            }
        };

        let unicode = !matches!(term.as_str(), "dumb" | "linux")
            && (lang.contains("UTF-8") || lc_all.contains("UTF-8") || cfg!(target_os = "windows"));

        Self {
            color,
            unicode,
            no_color,
            windows: cfg!(target_os = "windows"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_runs_without_panicking() {
        // The env-driven probe is deliberately not asserted in detail —
        // its result depends on the test runner's environment and we
        // forbid `unsafe_code` (which env mutation would require). The
        // test simply ensures the probe is total and side-effect free.
        let caps = Capabilities::detect();
        assert!(matches!(
            caps.color,
            ColorTier::Truecolor | ColorTier::Indexed256 | ColorTier::Ansi16 | ColorTier::Mono
        ));
    }
}
