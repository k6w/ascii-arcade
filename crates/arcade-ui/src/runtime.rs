//! Engine runtime — ties the terminal, input thread, fixed-step loop, and
//! a renderable [`Screen`] together.
//!
//! Architectural shape:
//!
//! ```text
//!   +-----------+     AppEvent      +-----------------+
//!   |  input    | ----------------> |   crossbeam      |
//!   |  thread   |   (key/mouse/...) |   channel rx     |
//!   +-----------+                   +-----------------+
//!                                            |
//!                                            v
//!   +-----------+   render frames    +-----------------+
//!   |  ratatui  | <------------------|     Runtime     |
//!   | terminal  |    every ~16ms     |  + Screen + RNG |
//!   +-----------+                    +-----------------+
//! ```
//!
//! The runtime is single-threaded except for the input thread, so games
//! never deal with concurrency themselves.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use arcade_core::{AppEvent, FixedStepLoop, FrameTime, Rng, Tick};
use ratatui::layout::Rect;
use ratatui::Frame;

use crate::capabilities::Capabilities;
use crate::input::{spawn as spawn_input, InputHandle};
use crate::keymap::{self, Keymap};
use crate::paths::Paths;
use crate::persistence::State;
use crate::settings::Settings;
use crate::terminal::{init as terminal_init, TerminalGuard};
use crate::theme::{Theme, ThemeRegistry};

/// Trait implemented by any "screen" the runtime can drive: hub menu, game,
/// settings dialog, etc. Game implementors typically wrap an
/// [`arcade_core::Game`] with a render method.
pub trait Screen {
    /// React to an event. Return [`ScreenOutcome::Continue`] for the
    /// common case; other variants change the runtime's state.
    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome;

    /// Optional fixed-step update. Default is no-op for event-driven
    /// screens (settings, hub menu).
    fn update(&mut self, _tick: Tick, _ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        ScreenOutcome::Continue
    }

    /// Draw the screen. Receives the full available area.
    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>);

    /// Logical update rate. `Some(hz)` enables the fixed-step accumulator
    /// for [`Screen::update`]; `None` skips updates entirely.
    fn tick_hz(&self) -> Option<NonZeroU32> {
        None
    }
}

/// Outcome of `Screen::handle_event` and `Screen::update`.
pub enum ScreenOutcome {
    /// Keep running this screen.
    Continue,
    /// Push a new screen on top of this one. The current screen is paused;
    /// popping it returns control here (commonly: hub pushes a game).
    Push(Box<dyn Screen>),
    /// Pop this screen off the stack. If the stack becomes empty, the
    /// runtime exits.
    Pop,
    /// Replace the current screen in place.
    Replace(Box<dyn Screen>),
    /// Quit the runtime entirely, regardless of stack depth.
    Quit,
}

impl std::fmt::Debug for ScreenOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Continue => f.write_str("ScreenOutcome::Continue"),
            Self::Push(_) => f.write_str("ScreenOutcome::Push(<screen>)"),
            Self::Pop => f.write_str("ScreenOutcome::Pop"),
            Self::Replace(_) => f.write_str("ScreenOutcome::Replace(<screen>)"),
            Self::Quit => f.write_str("ScreenOutcome::Quit"),
        }
    }
}

/// Context the runtime threads through Screen methods.
///
/// Holds everything a screen needs at draw/dispatch time without taking
/// ownership of any of it. Lifetimes are tied to a single call so the
/// runtime can keep mutating its own state between dispatches.
pub struct RuntimeCtx<'a> {
    pub rng: &'a mut Rng,
    pub frame_time: FrameTime,
    pub settings: &'a Settings,
    pub theme: &'a Theme,
    pub keymap: &'a Keymap,
    pub capabilities: Capabilities,
    /// Persistent run-state: scores, achievements, stats. Games call
    /// `state.record_session(...)` when they finish a round; the runtime
    /// flushes to disk at safe points (game-over Pop, runtime exit).
    pub state: &'a mut State,
    pub paths: &'a Paths,
    /// Set by a screen when it has mutated state and wants the runtime
    /// to flush to disk on the next safe boundary. Idempotent.
    pub state_dirty: &'a mut bool,
}

impl std::fmt::Debug for RuntimeCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeCtx")
            .field("rng_seed", &self.rng.seed())
            .field("frame_time", &self.frame_time)
            .field("theme", &self.theme.name)
            .field("scope_count", &self.keymap.scope_count())
            .field("state_dirty", &*self.state_dirty)
            .finish()
    }
}

/// Configuration knobs for the runtime.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeConfig {
    /// Maximum render frames per second. Defaults to 60.
    pub render_fps: u32,
    /// RNG seed for the run. `None` means "seed from system entropy".
    pub seed: Option<u64>,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            render_fps: 60,
            seed: None,
        }
    }
}

/// The engine runtime. Build via [`Runtime::new`], then call [`Runtime::run`].
pub struct Runtime {
    terminal_guard: TerminalGuard,
    input_handle: Option<InputHandle>,
    event_rx: crossbeam_channel::Receiver<AppEvent>,
    config: RuntimeConfig,
    rng: Rng,
    settings: Settings,
    theme_registry: ThemeRegistry,
    keymap: Keymap,
    capabilities: Capabilities,
    paths: Paths,
    state: State,
    state_dirty: bool,
}

impl Runtime {
    /// Build a runtime: install panic hook, set up terminal, spawn input
    /// thread, load settings/keymap/theme.
    ///
    /// On the first run (no config files yet) defaults are used. Parse
    /// errors in user-edited config files are surfaced as `io::Error`
    /// because we don't want to enter raw mode with a corrupt config.
    pub fn new(config: RuntimeConfig) -> std::io::Result<Self> {
        // Load config BEFORE entering raw mode so any parse error reports
        // cleanly to the user's normal terminal.
        let paths = Paths::resolve()?;
        let settings = Settings::load(&paths).map_err(|e| std::io::Error::other(e.to_string()))?;
        let keymap = keymap::load(&paths).map_err(|e| std::io::Error::other(e.to_string()))?;
        let state = State::load(&paths).map_err(|e| std::io::Error::other(e.to_string()))?;
        let theme_registry = ThemeRegistry::bundled();
        let capabilities = Capabilities::detect();

        let terminal_guard = terminal_init()?;
        let (input_handle, event_rx) = spawn_input();
        let rng = match config.seed {
            Some(s) => Rng::from_seed(s),
            None => Rng::from_entropy(),
        };
        Ok(Self {
            terminal_guard,
            input_handle: Some(input_handle),
            event_rx,
            config,
            rng,
            settings,
            theme_registry,
            keymap,
            capabilities,
            paths,
            state,
            state_dirty: false,
        })
    }

    /// Drive a screen stack until it empties or [`ScreenOutcome::Quit`]
    /// is returned. Push pauses the caller; Pop resumes them. The first
    /// argument is the bottom-of-stack screen (typically the hub).
    pub fn run(mut self, root: Box<dyn Screen>) -> std::io::Result<()> {
        let frame_budget =
            Duration::from_micros(1_000_000 / u64::from(self.config.render_fps.max(1)));
        let mut stack: Vec<Box<dyn Screen>> = vec![root];
        let mut loop_ = stack
            .last()
            .and_then(|s| s.tick_hz())
            .map(FixedStepLoop::new);
        let mut frame_time = FrameTime::first(Instant::now());
        let mut prev_frame = Instant::now();

        'outer: loop {
            if stack.is_empty() {
                break 'outer;
            }
            let frame_start = Instant::now();
            frame_time = frame_time.advance(frame_start);
            let elapsed = frame_start.saturating_duration_since(prev_frame);
            prev_frame = frame_start;

            // 1. Drain pending events without blocking.
            let mut stack_changed = false;
            while let Ok(ev) = self.event_rx.try_recv() {
                if matches!(ev, AppEvent::Shutdown) {
                    break 'outer;
                }
                let outcome = {
                    let theme = self
                        .theme_registry
                        .get(&self.settings.theme)
                        .unwrap_or_else(|| self.theme_registry.default_theme());
                    let mut ctx = RuntimeCtx {
                        rng: &mut self.rng,
                        frame_time,
                        settings: &self.settings,
                        theme,
                        keymap: &self.keymap,
                        capabilities: self.capabilities,
                        state: &mut self.state,
                        paths: &self.paths,
                        state_dirty: &mut self.state_dirty,
                    };
                    let Some(top) = stack.last_mut() else {
                        break 'outer;
                    };
                    top.handle_event(&ev, &mut ctx)
                };
                let popped = matches!(outcome, ScreenOutcome::Pop | ScreenOutcome::Replace(_));
                if apply_outcome(&mut stack, outcome) {
                    stack_changed = true;
                    if popped && self.state_dirty {
                        let _ = self.state.save(&self.paths);
                        self.state_dirty = false;
                    }
                    if stack.is_empty() {
                        break 'outer;
                    }
                }
            }
            if stack_changed {
                loop_ = stack
                    .last()
                    .and_then(|s| s.tick_hz())
                    .map(FixedStepLoop::new);
            }

            // 2. Pump fixed-step updates for tick-driven screens.
            let mut quit_after_update = false;
            if let Some(l) = loop_.as_mut() {
                l.add(elapsed);
                let mut ticks: Vec<Tick> = Vec::new();
                while let Some(t) = l.next_tick() {
                    ticks.push(t);
                }
                for t in ticks {
                    let outcome = {
                        let theme = self
                            .theme_registry
                            .get(&self.settings.theme)
                            .unwrap_or_else(|| self.theme_registry.default_theme());
                        let mut ctx = RuntimeCtx {
                            rng: &mut self.rng,
                            frame_time,
                            settings: &self.settings,
                            theme,
                            keymap: &self.keymap,
                            capabilities: self.capabilities,
                            state: &mut self.state,
                            paths: &self.paths,
                            state_dirty: &mut self.state_dirty,
                        };
                        let Some(top) = stack.last_mut() else { break };
                        top.update(t, &mut ctx)
                    };
                    let popped = matches!(outcome, ScreenOutcome::Pop | ScreenOutcome::Replace(_));
                    if apply_outcome(&mut stack, outcome) {
                        if popped && self.state_dirty {
                            let _ = self.state.save(&self.paths);
                            self.state_dirty = false;
                        }
                        loop_ = stack
                            .last()
                            .and_then(|s| s.tick_hz())
                            .map(FixedStepLoop::new);
                        if stack.is_empty() {
                            quit_after_update = true;
                        }
                        break;
                    }
                }
            }
            if quit_after_update {
                break 'outer;
            }

            // 3. Render one frame.
            let term = self
                .terminal_guard
                .terminal_mut()
                .ok_or_else(|| std::io::Error::other("terminal already taken from guard"))?;
            let theme = self
                .theme_registry
                .get(&self.settings.theme)
                .unwrap_or_else(|| self.theme_registry.default_theme());
            term.draw(|f| {
                let area = f.area();
                let mut ctx = RuntimeCtx {
                    rng: &mut self.rng,
                    frame_time,
                    settings: &self.settings,
                    theme,
                    keymap: &self.keymap,
                    capabilities: self.capabilities,
                    state: &mut self.state,
                    paths: &self.paths,
                    state_dirty: &mut self.state_dirty,
                };
                if let Some(top) = stack.last_mut() {
                    top.render(f, area, &mut ctx);
                }
            })?;

            // 4. Sleep to maintain the frame budget.
            let elapsed_frame = frame_start.elapsed();
            let to_sleep = frame_budget.saturating_sub(elapsed_frame);
            if !to_sleep.is_zero() {
                std::thread::sleep(to_sleep);
            }
        }

        // Final flush of any pending state changes.
        if self.state_dirty {
            let _ = self.state.save(&self.paths);
            self.state_dirty = false;
        }
        // Tear down the input thread before the terminal guard's Drop runs.
        if let Some(h) = self.input_handle.take() {
            h.shutdown();
        }
        Ok(())
    }
}

/// Convenience for games: record a finished session to the persisted
/// state and mark it dirty so the runtime flushes on the next safe
/// boundary. Idempotent on the runtime side; per-game `recorded` flags
/// keep it once-per-run.
pub fn record_session(
    ctx: &mut RuntimeCtx<'_>,
    game_id: &str,
    score: i64,
    result: arcade_core::SessionResult,
    seed: Option<u64>,
) {
    let mut entry = arcade_core::score::HighScore::anonymous(score, result);
    entry.seed = seed;
    ctx.state.record_session(game_id, entry);
    *ctx.state_dirty = true;
}

/// Apply a screen outcome to the stack. Returns true if the active screen
/// changed (caller refreshes the fixed-step loop). Quit empties the stack.
fn apply_outcome(stack: &mut Vec<Box<dyn Screen>>, outcome: ScreenOutcome) -> bool {
    match outcome {
        ScreenOutcome::Continue => false,
        ScreenOutcome::Push(next) => {
            stack.push(next);
            true
        }
        ScreenOutcome::Pop => {
            stack.pop();
            true
        }
        ScreenOutcome::Replace(next) => {
            stack.pop();
            stack.push(next);
            true
        }
        ScreenOutcome::Quit => {
            stack.clear();
            true
        }
    }
}

impl std::fmt::Debug for Runtime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runtime")
            .field("config", &self.config)
            .field("seed", &self.rng.seed())
            .field("input_running", &self.input_handle.is_some())
            .field("event_rx_len", &self.event_rx.len())
            .field("terminal_guard", &self.terminal_guard)
            .field("theme", &self.settings.theme)
            .field("theme_count", &self.theme_registry.all().len())
            .field("scope_count", &self.keymap.scope_count())
            .field("capabilities", &self.capabilities)
            .field("paths", &self.paths)
            .field("state_dirty", &self.state_dirty)
            .finish_non_exhaustive() // omit large `state` payload
    }
}
