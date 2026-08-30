//! Core engine primitives for ASCII Arcade.
//!
//! This crate is the headless side of the arcade. It holds the [`Game`] trait,
//! the event/action model, fixed-step loop machinery, and persistence types.
//! It has no terminal or render dependencies; that lives in `arcade-ui`.
//!
//! The split lets games be unit-tested without spinning up a renderer, and
//! lets the engine be re-targeted (web, audio-only) in the future.
//!
//! # Layout
//!
//! - [`event`] — `AppEvent`, `Action`, `KeyBinding`
//! - [`game`] — `Game`, `GameMeta`, `GameId`, outcomes (added in Phase 1)
//! - [`loop_`] — `FixedStepLoop` accumulator
//! - [`rng`] — seedable RNG wrapper
//! - [`score`] — `HighScore`, `Leaderboard`
//! - [`achievement`] — `Achievement`, `Trigger`
//! - [`error`] — crate error type

#![doc(html_root_url = "https://docs.rs/arcade-core")]

pub mod achievement;
pub mod error;
pub mod event;
pub mod game;
pub mod keybinding;
pub mod loop_;
pub mod rng;
pub mod score;
pub mod time;

pub use achievement::{AchievementId, Definition as AchievementDefinition, Trigger, Unlock};
pub use error::{Error, Result};
pub use event::{
    Action, AppEvent, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseKind,
};
pub use game::{
    EventOutcome, Game, GameCtx, GameId, GameMeta, Genre, SessionResult, Tier, UpdateOutcome,
};
pub use keybinding::KeyBinding;
pub use loop_::FixedStepLoop;
pub use rng::Rng;
pub use score::{HighScore, Leaderboard, Timestamp};
pub use time::{FrameTime, Tick};
