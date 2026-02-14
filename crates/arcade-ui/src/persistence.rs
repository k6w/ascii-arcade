//! `state.json` — leaderboards, achievement unlocks, per-game stats.
//!
//! JSON rather than TOML because the data is mostly mechanical and the
//! number of dynamic keys (game ids, achievement ids) makes JSON ergonomics
//! a clear win. Schema-versioned with a migration seam: bump
//! [`STATE_VERSION`] when the shape changes and add a match arm in
//! [`migrate`].
//!
//! Atomic writes go through [`crate::paths::atomic_write`] so a power loss
//! mid-save can never corrupt a prior good copy.

use std::collections::HashMap;
use std::fs;

use arcade_core::score::{HighScore, Leaderboard};
use arcade_core::Unlock;
use serde::{Deserialize, Serialize};

use crate::paths::{atomic_write, Paths};

/// Current state.json schema version. Bump on incompatible shape changes
/// and add a migration arm to [`migrate`].
pub const STATE_VERSION: u32 = 1;

/// Per-game running counters. Useful for achievement triggers and the
/// stats screen ("you've played 42 games of Tetris").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameStats {
    pub plays: u64,
    pub wins: u64,
    pub best_streak: u32,
    /// Free-form game-defined counters; achievement triggers can read these.
    pub counters: HashMap<String, u64>,
}

/// Top-level persisted state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub schema: u32,
    /// Leaderboards keyed by GameId-as-string.
    pub scores: HashMap<String, Leaderboard>,
    /// Unlocked achievements, keyed by AchievementId-as-string.
    pub achievements: HashMap<String, Unlock>,
    /// Per-game running stats.
    pub stats: HashMap<String, GameStats>,
    /// id of the last game the player ran (drives the hub's default selection).
    pub last_played: Option<String>,
}

impl State {
    /// Build an empty state at the current schema version.
    #[must_use]
    pub fn empty() -> Self {
        Self { schema: STATE_VERSION, ..Self::default() }
    }

    /// Load state.json, falling back to an empty state if absent. JSON
    /// parse errors are surfaced as `Persistence` errors rather than
    /// silently resetting — the user should know if their state file is
    /// unreadable.
    pub fn load(paths: &Paths) -> arcade_core::Result<Self> {
        let path = paths.state_file();
        if !path.exists() {
            return Ok(Self::empty());
        }
        let text = fs::read_to_string(&path)?;
        let state: Self = serde_json::from_str(&text)
            .map_err(|e| arcade_core::Error::persistence(format!("state.json: {e}")))?;
        Ok(migrate(state))
    }

    /// Persist state.json atomically. Creates the data dir if needed.
    pub fn save(&self, paths: &Paths) -> arcade_core::Result<()> {
        paths.ensure_dirs()?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| arcade_core::Error::persistence(format!("serialize state: {e}")))?;
        atomic_write(&paths.state_file(), text.as_bytes())?;
        Ok(())
    }

    /// Record a finished session: pushes onto the leaderboard, increments
    /// stats, sets last_played. Returns the new 1-based rank for the
    /// just-recorded score (or None if it didn't make the top 100).
    pub fn record_session(
        &mut self,
        game_id: &str,
        score: HighScore,
    ) -> Option<usize> {
        self.last_played = Some(game_id.to_string());
        let stats = self.stats.entry(game_id.to_string()).or_default();
        stats.plays = stats.plays.saturating_add(1);
        if matches!(score.result, arcade_core::SessionResult::Won) {
            stats.wins = stats.wins.saturating_add(1);
        }
        let lb = self.scores.entry(game_id.to_string()).or_default();
        lb.insert(score)
    }

    /// Record an achievement unlock if not already unlocked. Returns true
    /// if this call freshly unlocked it.
    pub fn record_unlock(&mut self, unlock: Unlock) -> bool {
        let key = unlock.id.clone();
        if self.achievements.contains_key(&key) {
            return false;
        }
        self.achievements.insert(key, unlock);
        true
    }

    /// Best score for a given game id, if any.
    #[must_use]
    pub fn best_score(&self, game_id: &str) -> Option<&HighScore> {
        self.scores.get(game_id).and_then(arcade_core::Leaderboard::best)
    }
}

/// Apply migrations from older schema versions. Adding a new version:
/// bump [`STATE_VERSION`], add a match arm here, ship a fixture in
/// `tests/fixtures/state-v<old>.json`.
fn migrate(mut s: State) -> State {
    if s.schema == STATE_VERSION {
        return s;
    }
    // No older versions yet — schema is at v1.
    if s.schema > STATE_VERSION {
        eprintln!(
            "warning: state.json schema {} is newer than supported {}; using as-is",
            s.schema, STATE_VERSION
        );
    }
    s.schema = STATE_VERSION;
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use arcade_core::SessionResult;

    fn fresh_paths() -> (Paths, std::path::PathBuf) {
        // Unique per-test directory so concurrent tests don't collide.
        let salt = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let dir = std::env::temp_dir().join(format!("arcade-state-test-{salt}"));
        let paths = Paths {
            config_dir: dir.join("config"),
            data_dir: dir.join("data"),
            cache_dir: dir.join("cache"),
        };
        (paths, dir)
    }

    #[test]
    fn missing_file_yields_empty_state() {
        let (paths, dir) = fresh_paths();
        let s = State::load(&paths).unwrap();
        assert_eq!(s.schema, STATE_VERSION);
        assert!(s.scores.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let (paths, dir) = fresh_paths();
        let mut original = State::empty();
        original.last_played = Some("snake".into());
        let _ = original.record_session(
            "snake",
            HighScore::anonymous(120, SessionResult::Lost),
        );
        original.save(&paths).unwrap();

        let loaded = State::load(&paths).unwrap();
        assert_eq!(original, loaded);
        assert_eq!(loaded.last_played.as_deref(), Some("snake"));
        assert_eq!(loaded.best_score("snake").unwrap().score, 120);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn record_session_increments_plays_and_returns_rank() {
        let mut s = State::empty();
        let r = s.record_session(
            "snake",
            HighScore::anonymous(100, SessionResult::Won),
        );
        assert_eq!(r, Some(1));
        assert_eq!(s.stats["snake"].plays, 1);
        assert_eq!(s.stats["snake"].wins, 1);

        let r = s.record_session(
            "snake",
            HighScore::anonymous(50, SessionResult::Lost),
        );
        assert_eq!(r, Some(2)); // 50 < 100 so it sits at rank 2
        assert_eq!(s.stats["snake"].plays, 2);
        assert_eq!(s.stats["snake"].wins, 1);
    }

    #[test]
    fn record_unlock_is_idempotent() {
        let mut s = State::empty();
        let u = Unlock::for_definition(arcade_core::AchievementId("first-blood"));
        assert!(s.record_unlock(u.clone()));
        assert!(!s.record_unlock(u));
        assert_eq!(s.achievements.len(), 1);
    }

    #[test]
    fn migrate_advances_unknown_old_schema() {
        let mut s = State::empty();
        s.schema = 0;
        let m = migrate(s);
        assert_eq!(m.schema, STATE_VERSION);
    }
}
