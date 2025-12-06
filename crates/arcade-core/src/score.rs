//! High-score and leaderboard data model.
//!
//! Storage format is the persistence layer's concern (`arcade-ui` writes
//! `state.json`). This crate just carries the typed records and offers a
//! `Leaderboard` with insertion + cap policy.
//!
//! When the `serde` feature is enabled the records derive `Serialize` /
//! `Deserialize` so callers can drop them into JSON/TOML directly.

use crate::game::SessionResult;

/// Wall-clock timestamp in milliseconds since the Unix epoch.
///
/// Stored as a plain `i64` to keep serialization trivial and human-readable
/// in JSON. Conversion to/from `SystemTime` is done at the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Timestamp(pub i64);

impl Timestamp {
    /// Build from the current system time. Returns 0 if the system clock
    /// is set before the Unix epoch (which would be... unusual).
    #[must_use]
    pub fn now() -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        Self(ms)
    }
}

/// One row in a per-game leaderboard.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HighScore {
    /// Score value. Bigger is better; games that track time-to-finish
    /// should negate the duration so "high score" still means "best".
    pub score: i64,
    /// Player name (empty string for anonymous play).
    pub name: String,
    /// When the run finished.
    pub at: Timestamp,
    /// RNG seed used for the run, when applicable. Lets the game-over
    /// screen offer a "replay this seed" option.
    pub seed: Option<u64>,
    /// Outcome of the run (some games like Wordle distinguish wins from
    /// losses; for arcade games every record is `Lost`).
    pub result: SessionResult,
}

impl HighScore {
    /// Build a record from the most common fields, defaulting `name` to
    /// `"player"`, leaving `seed` unset, and recording the current time.
    #[must_use]
    pub fn anonymous(score: i64, result: SessionResult) -> Self {
        Self {
            score,
            name: "player".to_string(),
            at: Timestamp::now(),
            seed: None,
            result,
        }
    }
}

/// Per-game capped leaderboard.
///
/// Keyed by `GameId` at the persistence layer, so this struct is just the
/// score list. `Leaderboard::insert` keeps records sorted descending by
/// score and truncates to [`Leaderboard::CAPACITY`] entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Leaderboard {
    pub entries: Vec<HighScore>,
}

impl Leaderboard {
    pub const CAPACITY: usize = 100;

    /// Build an empty leaderboard.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a new score and re-rank. Returns the 1-based rank of the
    /// new entry, or `None` if it didn't make the cut after truncation.
    pub fn insert(&mut self, entry: HighScore) -> Option<usize> {
        let target_score = entry.score;
        let target_at = entry.at;
        self.entries.push(entry);
        self.entries
            .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.at.cmp(&b.at)));
        if self.entries.len() > Self::CAPACITY {
            self.entries.truncate(Self::CAPACITY);
        }
        self.entries
            .iter()
            .position(|e| e.score == target_score && e.at == target_at)
            .map(|i| i + 1)
    }

    /// Best (highest) score, if any.
    #[must_use]
    pub fn best(&self) -> Option<&HighScore> {
        self.entries.first()
    }

    /// Number of recorded entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True if no entries are recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_keeps_sorted_descending() {
        let mut lb = Leaderboard::new();
        for s in [50, 20, 80, 10, 60] {
            lb.insert(HighScore::anonymous(s, SessionResult::Lost));
        }
        let scores: Vec<_> = lb.entries.iter().map(|e| e.score).collect();
        assert_eq!(scores, vec![80, 60, 50, 20, 10]);
    }

    #[test]
    fn insert_truncates_to_capacity() {
        let mut lb = Leaderboard::new();
        for i in 0..(Leaderboard::CAPACITY + 50) {
            lb.insert(HighScore::anonymous(i as i64, SessionResult::Lost));
        }
        assert_eq!(lb.len(), Leaderboard::CAPACITY);
        // The smallest score still kept should be exactly 50 (we inserted
        // 0..150; top 100 are 50..=149).
        let smallest_kept = lb.entries.last().unwrap().score;
        assert_eq!(smallest_kept, 50);
    }

    #[test]
    fn best_returns_top() {
        let mut lb = Leaderboard::new();
        lb.insert(HighScore::anonymous(10, SessionResult::Lost));
        lb.insert(HighScore::anonymous(99, SessionResult::Won));
        lb.insert(HighScore::anonymous(50, SessionResult::Lost));
        assert_eq!(lb.best().unwrap().score, 99);
    }

    #[test]
    fn empty_leaderboard_is_empty() {
        let lb = Leaderboard::new();
        assert!(lb.is_empty());
        assert!(lb.best().is_none());
    }
}
