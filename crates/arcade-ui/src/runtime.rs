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
    /// Keep running.
    Continue,
    /// Replace the current screen with `next`.
    Replace(Box<dyn Screen>),
    /// Quit the runtime entirely.
    Quit,
}

impl std::fmt::Debug for ScreenOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Continue => f.write_str("ScreenOutcome::Continue"),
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
}

impl std::fmt::Debug for RuntimeCtx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeCtx")
            .field("rng_seed", &self.rng.seed())
            .field("frame_time", &self.frame_time)
            .field("theme", &self.theme.name)
            .field("scope_count", &self.keymap.scope_count())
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
        Self { render_fps: 60, seed: None }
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
        })
    }

    /// Drive the given screen until it returns [`ScreenOutcome::Quit`] or
    /// the input thread shuts down.
    pub fn run(mut self, mut screen: Box<dyn Screen>) -> std::io::Result<()> {
        let frame_budget = Duration::from_micros(1_000_000 / u64::from(self.config.render_fps.max(1)));
        let mut loop_ = screen.tick_hz().map(FixedStepLoop::new);
        let mut frame_time = FrameTime::first(Instant::now());
        let mut prev_frame = Instant::now();

        'outer: loop {
            let frame_start = Instant::now();
            frame_time = frame_time.advance(frame_start);
            let elapsed = frame_start.saturating_duration_since(prev_frame);
            prev_frame = frame_start;

            // 1. Drain pending events without blocking.
            while let Ok(ev) = self.event_rx.try_recv() {
                if matches!(ev, AppEvent::Shutdown) {
                    break 'outer;
                }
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
                };
                match screen.handle_event(&ev, &mut ctx) {
                    ScreenOutcome::Continue => {}
                    ScreenOutcome::Replace(next) => {
                        screen = next;
                        loop_ = screen.tick_hz().map(FixedStepLoop::new);
                    }
                    ScreenOutcome::Quit => break 'outer,
                }
            }

            // 2. Pump fixed-step updates for tick-driven screens.
            if let Some(l) = loop_.as_mut() {
                l.add(elapsed);
                let mut ticks: Vec<Tick> = Vec::new();
                while let Some(t) = l.next_tick() {
                    ticks.push(t);
                }
                for t in ticks {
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
                };
                    match screen.update(t, &mut ctx) {
                        ScreenOutcome::Continue => {}
                        ScreenOutcome::Replace(next) => {
                            screen = next;
                            loop_ = screen.tick_hz().map(FixedStepLoop::new);
                            break;
                        }
                        ScreenOutcome::Quit => break 'outer,
                    }
                }
            }

            // 3. Render one frame.
            let term = self.terminal_guard.terminal_mut().ok_or_else(|| {
                std::io::Error::other("terminal already taken from guard")
            })?;
            term.draw(|f| {
                let area = f.area();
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
                };
                screen.render(f, area, &mut ctx);
            })?;

            // 4. Sleep to maintain the frame budget.
            let elapsed_frame = frame_start.elapsed();
            let to_sleep = frame_budget.saturating_sub(elapsed_frame);
            if !to_sleep.is_zero() {
                std::thread::sleep(to_sleep);
            }
        }

        // Tear down the input thread before the terminal guard's Drop runs.
        if let Some(h) = self.input_handle.take() {
            h.shutdown();
        }
        Ok(())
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
            .finish()
    }
}

