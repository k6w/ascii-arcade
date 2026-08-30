//! Fixed-timestep accumulator.
//!
//! Decouples render frequency from logic frequency using the classic
//! "Fix Your Timestep!" pattern: feed wall-clock elapsed time into the
//! accumulator each frame and pull as many fixed-size logical ticks as
//! the accumulator can afford. The leftover sub-step time is the render
//! interpolation factor `alpha`.
//!
//! A spiral-of-death guard caps the per-frame catch-up so a long pause
//! (debugger break, laptop suspend) doesn't burn the CPU replaying
//! thousands of ticks.

use std::num::NonZeroU32;
use std::time::Duration;

use crate::time::Tick;

/// Default per-frame tick cap. Matches the budget used by most TUI engines.
pub const DEFAULT_MAX_STEPS_PER_FRAME: u32 = 8;

/// Fixed-timestep accumulator.
///
/// # Example
///
/// ```
/// use std::num::NonZeroU32;
/// use std::time::Duration;
/// use arcade_core::loop_::FixedStepLoop;
///
/// // 10 Hz => 100 ms per step. Feed 350 ms; expect 3 ticks + 50 ms leftover.
/// let mut loop_ = FixedStepLoop::new(NonZeroU32::new(10).unwrap());
/// loop_.add(Duration::from_millis(350));
/// let ticks: Vec<_> = loop_.drain().collect();
/// assert_eq!(ticks.len(), 3);
/// assert!((loop_.alpha() - 0.5).abs() < 1e-9);
/// ```
#[derive(Debug, Clone)]
pub struct FixedStepLoop {
    step: Duration,
    accumulator: Duration,
    seq: u64,
    max_steps_per_frame: u32,
}

impl FixedStepLoop {
    /// Build a loop that ticks at `hz` updates per second.
    #[must_use]
    pub fn new(hz: NonZeroU32) -> Self {
        Self::with_cap(hz, DEFAULT_MAX_STEPS_PER_FRAME)
    }

    /// Build a loop with a custom spiral-of-death cap.
    ///
    /// `max_steps_per_frame` must be at least 1; a value of 0 is silently
    /// promoted to 1 (otherwise no progress would ever be made).
    #[must_use]
    pub fn with_cap(hz: NonZeroU32, max_steps_per_frame: u32) -> Self {
        let step = Duration::from_secs_f64(1.0 / f64::from(hz.get()));
        Self {
            step,
            accumulator: Duration::ZERO,
            seq: 0,
            max_steps_per_frame: max_steps_per_frame.max(1),
        }
    }

    /// The fixed step size between consecutive ticks.
    pub fn step(&self) -> Duration {
        self.step
    }

    /// Number of ticks emitted so far across the loop's lifetime.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Add elapsed wall-clock time to the accumulator. Caps at
    /// `max_steps_per_frame * step` to prevent spiral-of-death after a
    /// long pause.
    pub fn add(&mut self, elapsed: Duration) {
        self.accumulator = self.accumulator.saturating_add(elapsed);
        let cap = self.step.saturating_mul(self.max_steps_per_frame);
        if self.accumulator > cap {
            self.accumulator = cap;
        }
    }

    /// Pull the next pending tick, if any. Returns `None` once the
    /// accumulator is below one full step.
    pub fn next_tick(&mut self) -> Option<Tick> {
        if self.accumulator < self.step {
            return None;
        }
        self.accumulator -= self.step;
        self.seq = self.seq.saturating_add(1);
        Some(Tick {
            dt: self.step,
            seq: self.seq,
        })
    }

    /// Iterator over all pending ticks for this frame.
    pub fn drain(&mut self) -> Drain<'_> {
        Drain { loop_: self }
    }

    /// Sub-step interpolation factor in `[0.0, 1.0)`: how far into the next
    /// pending tick the accumulator currently sits. Renderers can use this
    /// for smooth animation between logical ticks.
    pub fn alpha(&self) -> f64 {
        if self.step.is_zero() {
            0.0
        } else {
            (self.accumulator.as_secs_f64() / self.step.as_secs_f64()).clamp(0.0, 1.0)
        }
    }

    /// Reset the accumulator and sequence counter (e.g. on game restart).
    pub fn reset(&mut self) {
        self.accumulator = Duration::ZERO;
        self.seq = 0;
    }
}

/// Iterator returned by [`FixedStepLoop::drain`].
#[derive(Debug)]
pub struct Drain<'a> {
    loop_: &'a mut FixedStepLoop,
}

impl Iterator for Drain<'_> {
    type Item = Tick;

    fn next(&mut self) -> Option<Self::Item> {
        self.loop_.next_tick()
    }
}
