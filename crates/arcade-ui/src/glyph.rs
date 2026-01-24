//! Unicode/ASCII glyph pair.
//!
//! Every visual primitive (snake head, food, paddle, …) declares a
//! `Glyph { unicode, ascii }` pair. The active [`crate::GlyphMode`]
//! decides which side renders, so toggling `--ascii` flips every glyph
//! in the arcade with no per-game changes.

use crate::settings::GlyphMode;

/// One Unicode/ASCII glyph pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub unicode: &'static str,
    pub ascii: &'static str,
}

impl Glyph {
    /// Build a glyph pair.
    #[must_use]
    pub const fn new(unicode: &'static str, ascii: &'static str) -> Self {
        Self { unicode, ascii }
    }

    /// Pick the side matching the active mode.
    #[must_use]
    pub fn pick(self, mode: GlyphMode) -> &'static str {
        match mode {
            GlyphMode::Unicode => self.unicode,
            GlyphMode::Ascii => self.ascii,
        }
    }
}

/// Common glyphs shared across multiple games.
pub mod common {
    use super::Glyph;

    pub const EMPTY: Glyph = Glyph::new(" ", " ");
    pub const BLOCK: Glyph = Glyph::new("█", "#");
    pub const HALF_BLOCK: Glyph = Glyph::new("▀", "=");
    pub const DOT: Glyph = Glyph::new("·", ".");
    pub const STAR: Glyph = Glyph::new("★", "*");
    pub const HEART: Glyph = Glyph::new("♥", "v");
    pub const ARROW_UP: Glyph = Glyph::new("▲", "^");
    pub const ARROW_DOWN: Glyph = Glyph::new("▼", "v");
    pub const ARROW_LEFT: Glyph = Glyph::new("◀", "<");
    pub const ARROW_RIGHT: Glyph = Glyph::new("▶", ">");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_returns_correct_side() {
        let g = Glyph::new("●", "o");
        assert_eq!(g.pick(GlyphMode::Unicode), "●");
        assert_eq!(g.pick(GlyphMode::Ascii), "o");
    }

    #[test]
    fn common_glyphs_are_const() {
        // Compile-time assertion that the common module exposes const items.
        const _: &str = common::BLOCK.unicode;
        const _: &str = common::EMPTY.ascii;
    }
}
