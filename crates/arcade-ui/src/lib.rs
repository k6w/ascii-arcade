//! Terminal UI runtime for ASCII Arcade.
//!
//! This crate owns everything that talks to the terminal: the [`runtime`]
//! main loop, the [`terminal`] init/restore guard with panic hook, the
//! [`input`] thread, the [`theme`] palette resolver, the [`keymap`] loader,
//! the [`persistence`] layer, the shared [`widgets`], and the [`hub`]
//! screen state machine.
//!
//! It depends on [`arcade-core`] for the headless `Game` trait and event
//! model, and on `ratatui` + `crossterm` for rendering and input.
//!
//! # Module layout (filled in across Phase 2–4)
//!
//! - [`terminal`] — raw mode, alt screen, panic hook, capability probe
//! - [`runtime`] — fixed-step + render loop, screen stack, dispatch
//! - [`input`] — input thread + event normalization
//! - [`theme`] — `Token`, `Theme`, capability-tier downgrade
//! - [`glyph`] — Unicode/ASCII pair primitive
//! - [`config`] — `Settings` loader (settings.toml)
//! - [`keymap`] — `Keymap` loader (keymap.toml)
//! - [`persistence`] — `state.json` reader/writer (atomic)
//! - [`widgets`] — Grid, ScorePanel, Modal, PauseOverlay, HelpBar, MenuList, Toast
//! - [`hub`] — main menu, settings, theme, keybind, scores, achievements, about

pub mod capabilities;
pub mod glyph;
pub mod hub;
pub mod input;
pub mod keymap;
pub mod paths;
pub mod persistence;
pub mod runtime;
pub mod settings;
pub mod terminal;
pub mod theme;
pub mod widgets;

pub use capabilities::{Capabilities, ColorTier};
pub use glyph::Glyph;
pub use hub::{GameFactory, HubMenu};
pub use input::{spawn as spawn_input_thread, InputHandle};
pub use keymap::{default_file as default_keymap_file, Keymap, KeymapFile, ScopeBindings};
pub use paths::{atomic_write, Paths};
pub use persistence::{GameStats, State, STATE_VERSION};
pub use runtime::{record_session, Runtime, RuntimeConfig, RuntimeCtx, Screen, ScreenOutcome};
pub use settings::{ColorOverride, GlyphMode, Settings, SETTINGS_VERSION};
pub use terminal::{
    init as terminal_init, restore as terminal_restore, ArcadeTerminal, TerminalGuard,
};
pub use theme::{Palette, Theme, ThemeRegistry, Token};
pub use widgets::{hint, panel, stat, stat_in, Board, Chrome, Face, Hint, Overlay, Stat, Ui};

/// Re-export of [`ratatui`] so games and the CLI can pull every render
/// type from a single dependency. Pin the version in arcade-ui, not in
/// every consumer.
pub use ratatui;
