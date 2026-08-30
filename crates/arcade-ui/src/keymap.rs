//! `keymap.toml` loader with scope inheritance.
//!
//! Two-layer model: a `[default]` table that applies everywhere, plus
//! optional per-scope tables (e.g. `[snake]`, `[hub]`, `[chess]`) that
//! override or extend the default. Lookup is `(scope, key) -> action`,
//! falling back to `default` when the scope has no binding.
//!
//! ```toml
//! [default]
//! move_up    = ["Up", "k", "w"]
//! move_down  = ["Down", "j", "s"]
//! confirm    = ["Enter", "Space"]
//! pause      = ["p", "Esc"]
//!
//! [snake]
//! quit_game  = ["q"]
//!
//! [chess]
//! toggle_engine = ["e"]
//! ```

use std::collections::HashMap;
use std::fs;

use arcade_core::{Action, KeyBinding, KeyEvent};
use serde::{Deserialize, Serialize};

use crate::paths::{atomic_write, Paths};

/// Top-level keymap: a default scope plus any number of named scopes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeymapFile {
    pub default: ScopeBindings,
    #[serde(flatten)]
    pub scopes: HashMap<String, ScopeBindings>,
}

/// Per-scope action -> keys mapping. Field names are `snake_case` so the
/// TOML reads as `move_up = ["Up", "k"]`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScopeBindings {
    pub move_up: Vec<String>,
    pub move_down: Vec<String>,
    pub move_left: Vec<String>,
    pub move_right: Vec<String>,
    pub rotate: Vec<String>,
    pub rotate_ccw: Vec<String>,
    pub drop: Vec<String>,
    pub hard_drop: Vec<String>,
    pub hold: Vec<String>,
    pub confirm: Vec<String>,
    pub cancel: Vec<String>,
    pub pause: Vec<String>,
    pub help: Vec<String>,
    pub restart: Vec<String>,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub quit_game: Vec<String>,
    pub quit_arcade: Vec<String>,
    pub open_menu: Vec<String>,
    pub open_scores: Vec<String>,
    pub open_settings: Vec<String>,
}

/// Compiled lookup table built from a [`KeymapFile`].
#[derive(Debug, Clone, Default)]
pub struct Keymap {
    /// (scope_name | "default") -> map of KeyEvent -> Action
    tables: HashMap<String, HashMap<KeyEvent, Action>>,
}

impl Keymap {
    /// Build a Keymap from a parsed TOML file. Invalid bindings are
    /// surfaced as a single accumulated error rather than aborting on the
    /// first one — users get a useful error instead of a one-at-a-time fix
    /// loop.
    pub fn compile(file: &KeymapFile) -> arcade_core::Result<Self> {
        let mut tables: HashMap<String, HashMap<KeyEvent, Action>> = HashMap::new();
        let mut errors: Vec<String> = Vec::new();

        compile_scope("default", &file.default, &mut tables, &mut errors);
        for (name, bindings) in &file.scopes {
            compile_scope(name, bindings, &mut tables, &mut errors);
        }

        if !errors.is_empty() {
            return Err(arcade_core::Error::config(format!(
                "keymap: {} error(s): {}",
                errors.len(),
                errors.join("; ")
            )));
        }
        Ok(Self { tables })
    }

    /// Resolve a key event to an action under the given scope, falling back
    /// to the default scope if the named one has no binding.
    #[must_use]
    pub fn resolve(&self, scope: &str, ev: KeyEvent) -> Option<Action> {
        if let Some(action) = self.tables.get(scope).and_then(|t| t.get(&ev)) {
            return Some(*action);
        }
        self.tables.get("default").and_then(|t| t.get(&ev)).copied()
    }

    /// Number of scopes (including the default).
    #[must_use]
    pub fn scope_count(&self) -> usize {
        self.tables.len()
    }
}

fn compile_scope(
    scope: &str,
    bindings: &ScopeBindings,
    tables: &mut HashMap<String, HashMap<KeyEvent, Action>>,
    errors: &mut Vec<String>,
) {
    let entry = tables.entry(scope.to_string()).or_default();
    let pairs: &[(&[String], Action)] = &[
        (&bindings.move_up, Action::MoveUp),
        (&bindings.move_down, Action::MoveDown),
        (&bindings.move_left, Action::MoveLeft),
        (&bindings.move_right, Action::MoveRight),
        (&bindings.rotate, Action::Rotate),
        (&bindings.rotate_ccw, Action::RotateCcw),
        (&bindings.drop, Action::Drop),
        (&bindings.hard_drop, Action::HardDrop),
        (&bindings.hold, Action::Hold),
        (&bindings.confirm, Action::Confirm),
        (&bindings.cancel, Action::Cancel),
        (&bindings.pause, Action::Pause),
        (&bindings.help, Action::Help),
        (&bindings.restart, Action::Restart),
        (&bindings.undo, Action::Undo),
        (&bindings.redo, Action::Redo),
        (&bindings.quit_game, Action::QuitGame),
        (&bindings.quit_arcade, Action::QuitArcade),
        (&bindings.open_menu, Action::OpenMenu),
        (&bindings.open_scores, Action::OpenScores),
        (&bindings.open_settings, Action::OpenSettings),
    ];
    for (strings, action) in pairs {
        for s in *strings {
            match s.parse::<KeyBinding>() {
                Ok(binding) => {
                    // Binding one key to two actions in the same scope used
                    // to silently keep whichever was compiled last, which is
                    // how `Space` stopped hard-dropping in Tetris. Report it
                    // instead: the file is ambiguous and only the author can
                    // say which action they meant.
                    if let Some(existing) = entry.insert(binding.event(), *action) {
                        if existing != *action {
                            errors.push(format!(
                                "[{scope}] {s} is bound to both {existing:?} and {action:?}"
                            ));
                        }
                    }
                }
                Err(e) => {
                    errors.push(format!("[{scope}] {s}: {e}"));
                }
            }
        }
    }
}

/// Default keymap shipped when the user has no `keymap.toml`. Combines
/// arrows + WASD + vim hjkl into the same actions so any player feels
/// at home immediately.
#[must_use]
pub fn default_file() -> KeymapFile {
    KeymapFile {
        default: ScopeBindings {
            move_up: v(&["Up", "k", "w"]),
            move_down: v(&["Down", "j", "s"]),
            move_left: v(&["Left", "h", "a"]),
            move_right: v(&["Right", "l", "d"]),
            rotate: v(&["x", "Shift+r"]),
            rotate_ccw: v(&["z"]),
            // `drop` and `hard_drop` live in the Tetris scope, not here:
            // globally, Down must stay MoveDown and Space must stay Confirm.
            drop: Vec::new(),
            hard_drop: Vec::new(),
            hold: v(&["c"]),
            confirm: v(&["Enter", "Space"]),
            cancel: v(&["Esc", "Backspace"]),
            pause: v(&["p"]),
            help: v(&["?", "F1"]),
            restart: v(&["r"]),
            undo: v(&["u", "Ctrl+z"]),
            redo: v(&["Ctrl+y", "Ctrl+Shift+z"]),
            quit_game: v(&["q"]),
            quit_arcade: v(&["Ctrl+c"]),
            open_menu: v(&["m"]),
            open_scores: v(&["F2"]),
            open_settings: v(&["F3"]),
        },
        scopes: HashMap::from([(
            "tetris".to_string(),
            ScopeBindings {
                drop: v(&["Down"]),
                hard_drop: v(&["Space"]),
                ..ScopeBindings::default()
            },
        )]),
    }
}

fn v(s: &[&str]) -> Vec<String> {
    s.iter().map(|s| (*s).to_string()).collect()
}

/// Load `keymap.toml` from disk, falling back to [`default_file`] if absent.
pub fn load(paths: &Paths) -> arcade_core::Result<Keymap> {
    let path = paths.keymap_file();
    let file = if path.exists() {
        let text = fs::read_to_string(&path).map_err(arcade_core::Error::Io)?;
        toml::from_str::<KeymapFile>(&text)
            .map_err(|e| arcade_core::Error::config(format!("keymap.toml: {e}")))?
    } else {
        default_file()
    };
    Keymap::compile(&file)
}

/// Save a keymap to disk atomically.
pub fn save(paths: &Paths, file: &KeymapFile) -> arcade_core::Result<()> {
    paths.ensure_dirs()?;
    let text = toml::to_string_pretty(file)
        .map_err(|e| arcade_core::Error::config(format!("serialize keymap: {e}")))?;
    atomic_write(&paths.keymap_file(), text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {

    use super::*;
    use arcade_core::{KeyCode, KeyModifiers};

    fn ev_char(c: char) -> KeyEvent {
        KeyEvent {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::NONE,
        }
    }

    fn ev(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn compiles_default_keymap() {
        let km = Keymap::compile(&default_file()).unwrap();
        // Up, k, and w all map to MoveUp.
        assert_eq!(km.resolve("default", ev(KeyCode::Up)), Some(Action::MoveUp));
        assert_eq!(km.resolve("default", ev_char('k')), Some(Action::MoveUp));
        assert_eq!(km.resolve("default", ev_char('w')), Some(Action::MoveUp));
        // Some others.
        assert_eq!(
            km.resolve("default", ev(KeyCode::Enter)),
            Some(Action::Confirm)
        );
        assert_eq!(km.resolve("default", ev_char('q')), Some(Action::QuitGame));
    }

    #[test]
    fn scope_falls_back_to_default() {
        let km = Keymap::compile(&default_file()).unwrap();
        // 'snake' scope has no entries, so it falls through to default.
        assert_eq!(km.resolve("snake", ev_char('w')), Some(Action::MoveUp));
    }

    #[test]
    fn scope_overrides_default() {
        let mut file = default_file();
        // In Snake, 'w' should not move up — make it the restart key instead.
        let snake = ScopeBindings {
            restart: v(&["w"]),
            ..ScopeBindings::default()
        };
        file.scopes.insert("snake".into(), snake);

        let km = Keymap::compile(&file).unwrap();
        assert_eq!(km.resolve("snake", ev_char('w')), Some(Action::Restart));
        // Default-only key still works under snake scope.
        assert_eq!(km.resolve("snake", ev_char('k')), Some(Action::MoveUp));
    }

    #[test]
    fn unknown_binding_string_surfaces_as_error() {
        let file = KeymapFile {
            default: ScopeBindings {
                move_up: v(&["Quux+Up"]),
                ..ScopeBindings::default()
            },
            ..KeymapFile::default()
        };
        let err = Keymap::compile(&file).unwrap_err();
        assert!(err.to_string().contains("Quux"));
    }

    #[test]
    fn default_file_round_trips_through_toml() {
        let file = default_file();
        let text = toml::to_string_pretty(&file).unwrap();
        let parsed: KeymapFile = toml::from_str(&text).unwrap();
        // Round-trip through compile() — same set of resolved actions.
        let km1 = Keymap::compile(&file).unwrap();
        let km2 = Keymap::compile(&parsed).unwrap();
        for &c in &['k', 'w', 'h', 'a', 'q', 'p', 'r'] {
            assert_eq!(
                km1.resolve("default", ev_char(c)),
                km2.resolve("default", ev_char(c))
            );
        }
    }
}

#[cfg(test)]
mod default_keymap_tests {
    use super::*;
    use arcade_core::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn shipped_defaults_have_no_ambiguous_bindings() {
        // Guards the class of bug where one key was compiled to two
        // actions and the surviving one depended on field order.
        Keymap::compile(&default_file()).expect("default keymap must be unambiguous");
    }

    #[test]
    fn arrows_move_everywhere() {
        let km = Keymap::compile(&default_file()).unwrap();
        assert_eq!(
            km.resolve("sudoku", key(KeyCode::Down)),
            Some(Action::MoveDown)
        );
        assert_eq!(
            km.resolve("2048", key(KeyCode::Down)),
            Some(Action::MoveDown)
        );
        assert_eq!(km.resolve("hub", key(KeyCode::Up)), Some(Action::MoveUp));
    }

    #[test]
    fn space_confirms_except_in_tetris_where_it_hard_drops() {
        let km = Keymap::compile(&default_file()).unwrap();
        let space = key(KeyCode::Char(' '));
        assert_eq!(km.resolve("hub", space), Some(Action::Confirm));
        assert_eq!(km.resolve("minesweeper", space), Some(Action::Confirm));
        assert_eq!(km.resolve("tetris", space), Some(Action::HardDrop));
        // Down soft-drops in Tetris but still resolves; both map to the
        // same handler there.
        assert_eq!(km.resolve("tetris", key(KeyCode::Down)), Some(Action::Drop));
    }

    #[test]
    fn conflicting_user_bindings_are_reported() {
        let file = KeymapFile {
            default: ScopeBindings {
                confirm: v(&["Space"]),
                hard_drop: v(&["Space"]),
                ..ScopeBindings::default()
            },
            scopes: HashMap::new(),
        };
        let err = Keymap::compile(&file).unwrap_err().to_string();
        assert!(
            err.contains("Space is bound to both"),
            "unexpected error: {err}"
        );
    }
}
