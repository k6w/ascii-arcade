//! Time primitives.
//!
//! Two distinct concepts:
//!
//! - [`Tick`] — a discrete logical update at the active game's fixed `tick_hz`.
//!   Game `update()` consumes ticks; `dt` is always exactly `1 / tick_hz`.
//! - [`FrameTime`] — wall-clock time delivered to renderers, used for
//!   animation interpolation between ticks.
//!
//! Decoupling the two lets logic stay deterministic (good for replays,
//! tests, and snapshot fixtures) while rendering can interpolate at the
//! terminal's natural frame rate.

use std::time::{Duration, Instant};

/// One logical update step.
///
/// Game `update()` functions consume ticks; the `dt` value is the engine's
/// fixed step size and stays constant across the run, so games can use it
/// as a known quantity for movement/physics math.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tick {
    /// Always equal to `FixedStepLoop::step()` for the loop that produced it.
    pub dt: Duration,
    /// Monotonically increasing tick sequence number, starting at 1 for the
    /// first tick a `FixedStepLoop` emits. Useful for replay determinism
    /// and snapshot tests.
    pub seq: u64,
}

/// Wall-clock frame information passed to renderers.
///
/// Unlike [`Tick`], `FrameTime::dt` is variable (it's the time since the
/// previous render, not a fixed step) and reflects real terminal cadence.
#[derive(Debug, Clone, Copy)]
pub struct FrameTime {
    /// Instant the frame started.
    pub now: Instant,
    /// Time elapsed since the previous frame.
    pub dt: Duration,
    /// Monotonically increasing frame counter, starting at 1.
    pub frame: u64,
}

impl FrameTime {
    /// Build the very first frame at the given `now`.
    #[must_use]
    pub fn first(now: Instant) -> Self {
        Self {
            now,
            dt: Duration::ZERO,
            frame: 1,
        }
    }

    /// Advance to the next frame given the current `now`. Returns the new
    /// frame; the caller should overwrite their stored `FrameTime`.
    #[must_use]
    pub fn advance(&self, now: Instant) -> Self {
        Self {
            now,
            dt: now.saturating_duration_since(self.now),
            frame: self.frame.saturating_add(1),
        }
    }
}
