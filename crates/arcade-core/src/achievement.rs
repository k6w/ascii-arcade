//! Achievement model.
//!
//! Achievements are static `Definition` values declared by games (or the
//! arcade core for cross-game achievements like "Play 10 different games"),
//! each paired with a [`Trigger`] describing the predicate that unlocks
//! them. Run-time the runtime feeds session events to a `Sink` (added in
//! Phase 4) which checks active triggers against accumulated stats.
//!
//! Storage of "which achievements have been unlocked" is the persistence
//! layer's concern — this module just defines the schema.

use crate::game::GameId;
use crate::score::Timestamp;

/// Stable identifier for an achievement.
///
/// Like [`GameId`], a kebab-cased ASCII string that lives forever — once
/// an achievement is published, its id never changes (renaming would
/// re-lock the achievement for existing players).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AchievementId(pub &'static str);

impl AchievementId {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Display for AchievementId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// Static definition of an achievement.
///
/// `game = None` means the achievement is cross-game (e.g. "Play any 10
/// different games to completion").
#[derive(Debug, Clone, Copy)]
pub struct Definition {
    pub id: AchievementId,
    pub title: &'static str,
    pub description: &'static str,
    pub game: Option<GameId>,
    pub trigger: Trigger,
    /// Hidden achievements are not displayed in the achievements list
    /// until unlocked (avoids spoiling secret-ending discoveries).
    pub hidden: bool,
}

/// Predicate that unlocks an achievement.
///
/// Triggers are intentionally simple — anything more elaborate should be
/// expressed by a game emitting a custom counter the trigger reads. The
/// hub will read these declaratively to render progress bars.
#[derive(Debug, Clone, Copy)]
pub enum Trigger {
    /// Unlock on the first finished session of the named game (any result).
    FirstPlay { game: GameId },
    /// Unlock when the player wins the named game at least N times.
    WinCount { game: GameId, count: u32 },
    /// Unlock when the player accumulates a session score >= threshold
    /// in the named game.
    ScoreAtLeast { game: GameId, threshold: i64 },
    /// Unlock when the player has played at least N distinct games.
    PlayDistinctGames { count: u32 },
    /// Unlock when the player accumulates `count` sessions across all
    /// games in a single calendar day (UTC).
    DailyStreak { count: u32 },
    /// Unlock when a custom counter exposed by the game reaches `at`.
    Counter {
        game: GameId,
        key: &'static str,
        at: u64,
    },
}

impl Trigger {
    /// The game this trigger is associated with, if any.
    #[must_use]
    pub fn game(&self) -> Option<GameId> {
        match self {
            Trigger::FirstPlay { game }
            | Trigger::WinCount { game, .. }
            | Trigger::ScoreAtLeast { game, .. }
            | Trigger::Counter { game, .. } => Some(*game),
            Trigger::PlayDistinctGames { .. } | Trigger::DailyStreak { .. } => None,
        }
    }
}

/// Persisted record of one unlocked achievement.
///
/// `id` is stored as a `String` rather than an [`AchievementId`] because
/// `AchievementId` borrows `'static` (it's a static string slice from the
/// definitions table) and serde can't synthesize `'static` lifetimes
/// during deserialization. The persistence layer maps freshly-loaded
/// strings back to their static definitions at load time.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Unlock {
    pub id: String,
    pub at: Timestamp,
}

impl Unlock {
    /// Build an unlock record from a static [`AchievementId`].
    #[must_use]
    pub fn for_definition(id: AchievementId) -> Self {
        Self {
            id: id.as_str().to_string(),
            at: Timestamp::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_round_trips() {
        let a = AchievementId("first-blood");
        assert_eq!(a.to_string(), "first-blood");
        assert_eq!(a.as_str(), "first-blood");
    }

    #[test]
    fn trigger_extracts_associated_game() {
        let g = GameId("snake");
        assert_eq!(Trigger::FirstPlay { game: g }.game(), Some(g));
        assert_eq!(Trigger::WinCount { game: g, count: 5 }.game(), Some(g));
        assert_eq!(Trigger::PlayDistinctGames { count: 10 }.game(), None);
        assert_eq!(Trigger::DailyStreak { count: 7 }.game(), None);
    }
}
