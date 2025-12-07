//! The [`Game`] trait and its associated metadata + outcome types.
//!
//! Every playable game in the arcade implements this trait. It is the
//! contract the runtime uses to drive the game loop:
//!
//! 1. [`Game::init`] is called once when the player enters the game.
//! 2. For each input event the runtime delivers, [`Game::handle_event`]
//!    is called and its [`EventOutcome`] decides whether the input was
//!    consumed, should bubble back to the hub, opens a pause/help overlay,
//!    or quits.
//! 3. For each fixed update tick, [`Game::update`] advances simulation
//!    state and returns an [`UpdateOutcome`] (`Continue`, `Win`, `GameOver`,
//!    or `RequestRedraw`).
//! 4. Rendering happens via the `RenderableGame` sub-trait declared in
//!    `arcade-ui` — kept out of this crate so `arcade-core` stays free of
//!    a `ratatui` dependency.
//! 5. [`Game::dispose`] is called once on exit; the runtime always invokes
//!    it, even on panic recovery, so games can flush state.

use std::num::NonZeroU32;

use crate::event::{Action, AppEvent};
use crate::rng::Rng;
use crate::time::Tick;

/// Stable identifier for a game, used in routing, persistence, and CLI args.
///
/// Must be a short, lowercase, kebab-cased ASCII string (e.g. `"snake"`,
/// `"connect-four"`, `"black-jack"`). The static registry guarantees
/// uniqueness across the full lineup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct GameId(pub &'static str);

impl GameId {
    /// Borrow the underlying string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Display for GameId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// Coarse-grained category, used for organizing the hub menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Tier {
    /// Tier-1 launch lineup — the polished core set.
    One,
    /// Tier-2 launch lineup — broader genres (chess, roguelike, etc.).
    Two,
}

/// Genre tag for filtering / grouping. Multiple genres may be assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Genre {
    Arcade,
    Puzzle,
    Board,
    Card,
    Roguelike,
    Word,
    Simulation,
}

/// Static metadata published by every game.
///
/// `tick_hz` is `Some(N)` for games whose simulation advances on a fixed
/// schedule (Snake, Tetris, Breakout) and `None` for purely event-driven
/// games (Sudoku, Wordle) where the runtime should skip the fixed-step
/// update entirely.
#[derive(Debug, Clone, Copy)]
pub struct GameMeta {
    pub id: GameId,
    pub title: &'static str,
    pub blurb: &'static str,
    pub tier: Tier,
    pub genres: &'static [Genre],
    pub tick_hz: Option<NonZeroU32>,
    /// Rough difficulty hint for the hub to show as a glyph (1=easy, 5=hard).
    pub difficulty: u8,
    /// Minimum terminal size required for sane rendering, as (cols, rows).
    pub min_size: (u16, u16),
}

impl GameMeta {
    /// True if this game runs the fixed-step update loop.
    #[must_use]
    pub fn has_fixed_tick(&self) -> bool {
        self.tick_hz.is_some()
    }
}

/// Result of [`Game::handle_event`].
///
/// The runtime uses this to decide whether to keep dispatching the event
/// further (e.g. to overlay or hub), to switch screens, or to exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventOutcome {
    /// Event consumed by the game; do not propagate further.
    Consumed,
    /// Game ignored the event; the runtime may forward it to the hub
    /// (used e.g. for global shortcuts the game didn't bind).
    Bubble,
    /// Open the in-game pause overlay.
    OpenPause,
    /// Open the help overlay.
    OpenHelp,
    /// Quit this game and return to the hub.
    QuitGame,
    /// Quit the entire arcade (Ctrl+C, "Quit" menu pick).
    QuitArcade,
}

/// Result of [`Game::update`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// Continue running.
    Continue,
    /// The game logic has new visible state; renderer should redraw even
    /// if no input arrived. (Action games typically return this every tick.)
    RequestRedraw,
    /// Game ended favorably with the given score.
    Win { score: i64 },
    /// Game ended in a loss with the given score.
    GameOver { score: i64 },
}

/// Whether a session ended in success or failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SessionResult {
    Won,
    Lost,
}

impl UpdateOutcome {
    /// Extract `(SessionResult, score)` if this outcome ends the session.
    #[must_use]
    pub fn finished(self) -> Option<(SessionResult, i64)> {
        match self {
            UpdateOutcome::Win { score } => Some((SessionResult::Won, score)),
            UpdateOutcome::GameOver { score } => Some((SessionResult::Lost, score)),
            _ => None,
        }
    }
}

/// Per-session game context the runtime threads through trait methods.
///
/// Core fields only. UI-facing context (settings, keymap, theme, score
/// sink) lives in `arcade-ui` and wraps this struct. Holding `Rng` here
/// lets game logic stay deterministic without the trait dragging in any
/// UI types.
#[derive(Debug)]
pub struct GameCtx<'a> {
    /// Seedable RNG for the run. Recorded seed surfaces in the game-over
    /// screen so the player can replay an interesting board.
    pub rng: &'a mut Rng,
}

impl<'a> GameCtx<'a> {
    /// Build a context from a borrowed RNG.
    pub fn new(rng: &'a mut Rng) -> Self {
        Self { rng }
    }
}

/// The headless half of the game contract.
///
/// The render half lives on `arcade-ui::RenderableGame`, which extends this
/// trait. Games implement both. Keeping `Game` headless lets us write
/// pure-logic unit tests with no ratatui dependency, and lets a future
/// non-terminal frontend reuse the same simulation code.
pub trait Game: Send {
    /// Static metadata; cheap, idempotent, called any time.
    fn meta(&self) -> &GameMeta;

    /// Called once before the first event/tick.
    fn init(&mut self, _ctx: &mut GameCtx<'_>) -> crate::Result<()> {
        Ok(())
    }

    /// React to an input event. Returning [`EventOutcome::Bubble`] gives
    /// the runtime a chance to handle hub-global keys.
    fn handle_event(&mut self, event: &AppEvent, ctx: &mut GameCtx<'_>) -> EventOutcome;

    /// Translated semantic action from the keymap. Most games override
    /// this and ignore [`Game::handle_event`]; the default implementation
    /// matches the keymap's translated action.
    fn handle_action(&mut self, _action: Action, _ctx: &mut GameCtx<'_>) -> EventOutcome {
        EventOutcome::Bubble
    }

    /// Advance simulation by one fixed tick. Only called for games whose
    /// `meta().tick_hz` is `Some(_)`.
    fn update(&mut self, _tick: Tick, _ctx: &mut GameCtx<'_>) -> UpdateOutcome {
        UpdateOutcome::Continue
    }

    /// Called once when the player exits or the game finishes. Always
    /// invoked; runtime panics route through here for cleanup.
    fn dispose(&mut self, _ctx: &mut GameCtx<'_>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_id_display_is_inner_str() {
        let id = GameId("snake");
        assert_eq!(id.to_string(), "snake");
        assert_eq!(id.as_str(), "snake");
    }

    #[test]
    fn meta_reports_fixed_tick() {
        let m = GameMeta {
            id: GameId("snake"),
            title: "Snake",
            blurb: "",
            tier: Tier::One,
            genres: &[Genre::Arcade],
            tick_hz: NonZeroU32::new(12),
            difficulty: 1,
            min_size: (40, 20),
        };
        assert!(m.has_fixed_tick());

        let m2 = GameMeta { tick_hz: None, ..m };
        assert!(!m2.has_fixed_tick());
    }

    #[test]
    fn update_outcome_finished_unwraps_results() {
        assert_eq!(
            UpdateOutcome::Win { score: 100 }.finished(),
            Some((SessionResult::Won, 100)),
        );
        assert_eq!(
            UpdateOutcome::GameOver { score: 5 }.finished(),
            Some((SessionResult::Lost, 5)),
        );
        assert_eq!(UpdateOutcome::Continue.finished(), None);
        assert_eq!(UpdateOutcome::RequestRedraw.finished(), None);
    }
}
