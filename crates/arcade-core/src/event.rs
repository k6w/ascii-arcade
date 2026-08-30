//! Headless event and action model.
//!
//! `arcade-core` deliberately avoids depending on `crossterm`, so this
//! module mirrors the input concepts we care about in our own types.
//! `arcade-ui` translates from `crossterm::event::*` into [`AppEvent`]
//! at the boundary, keeping every game and engine module portable to
//! alternate backends (test harness, future web build, etc.).

use crate::time::Tick;

/// Modifier keys held during a key event.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// "super" / "windows" / "command" — single name for the OS-meta key.
    pub meta: bool,
}

impl KeyModifiers {
    pub const NONE: Self = Self {
        shift: false,
        ctrl: false,
        alt: false,
        meta: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };

    /// True when no modifier is held.
    #[must_use]
    pub fn is_empty(self) -> bool {
        !(self.shift || self.ctrl || self.alt || self.meta)
    }
}

/// Key codes we recognize. Unknown / unmapped keys arrive as
/// [`KeyCode::Unknown`] and are dropped by the dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// Function key. Valid range: 1..=24.
    F(u8),
    /// Unrecognized or platform-specific key we don't model.
    Unknown,
}

/// A keyboard event normalized away from any specific terminal backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeyEvent {
    /// Build a key event with no modifiers held.
    #[must_use]
    pub const fn plain(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: KeyModifiers::NONE,
        }
    }

    /// Convenience for `KeyCode::Char(c)` with no modifiers.
    #[must_use]
    pub const fn char(c: char) -> Self {
        Self::plain(KeyCode::Char(c))
    }
}

/// Mouse buttons we recognize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Mouse-event flavor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseKind {
    Down(MouseButton),
    Up(MouseButton),
    Drag(MouseButton),
    ScrollUp,
    ScrollDown,
    Move,
}

/// A mouse event. Coordinates are in cells, origin top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MouseEvent {
    pub col: u16,
    pub row: u16,
    pub kind: MouseKind,
    pub modifiers: KeyModifiers,
}

/// Top-level event dispatched by the runtime.
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// A keyboard event from the terminal.
    Key(KeyEvent),
    /// A mouse event from the terminal.
    Mouse(MouseEvent),
    /// Terminal was resized to (cols, rows).
    Resize(u16, u16),
    /// A paste arrived as a single block (bracketed paste).
    Paste(String),
    /// Window/terminal gained input focus.
    FocusGained,
    /// Window/terminal lost input focus.
    FocusLost,
    /// A logical update tick from the engine's [`crate::FixedStepLoop`].
    Tick(Tick),
    /// Sentinel emitted when the input thread shuts down. The runtime
    /// uses this to break out of its main loop cleanly.
    Shutdown,
}

/// Semantic actions games and the hub respond to.
///
/// The keymap maps `(Scope, KeyEvent)` to one of these — games never look
/// at raw keys, so rebinding (Vim/WASD/Arrows) is purely a config change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    // --- Movement ---
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    MoveUpFast,
    MoveDownFast,
    MoveLeftFast,
    MoveRightFast,

    // --- Manipulation ---
    Rotate,
    RotateCcw,
    Drop,
    HardDrop,
    Hold,

    // --- Selection / dialogs ---
    Confirm,
    Cancel,
    NextTab,
    PrevTab,

    // --- Meta ---
    Pause,
    Help,
    Restart,
    Undo,
    Redo,
    QuitGame,
    QuitArcade,

    // --- Hub navigation ---
    OpenMenu,
    OpenScores,
    OpenSettings,
    OpenAchievements,

    // --- Game-specific extensions ---
    /// Numeric input 0..=9 (Sudoku, Mastermind colors, etc.).
    Digit(u8),
    /// Letter input a..=z (Wordle, Hangman, Typing Test).
    Letter(char),
    /// Free-form game-defined action; semantics are private to the game.
    Custom(u16),
}

impl Action {
    /// True for the four cardinal-direction movements.
    #[must_use]
    pub fn is_move(self) -> bool {
        matches!(
            self,
            Action::MoveUp | Action::MoveDown | Action::MoveLeft | Action::MoveRight
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_default_is_empty() {
        assert!(KeyModifiers::default().is_empty());
        assert!(KeyModifiers::NONE.is_empty());
        assert!(!KeyModifiers::CTRL.is_empty());
    }

    #[test]
    fn key_event_constructors() {
        let a = KeyEvent::char('a');
        assert_eq!(a.code, KeyCode::Char('a'));
        assert!(a.modifiers.is_empty());

        let esc = KeyEvent::plain(KeyCode::Esc);
        assert_eq!(esc.code, KeyCode::Esc);
    }

    #[test]
    fn action_classifies_movement() {
        assert!(Action::MoveLeft.is_move());
        assert!(!Action::Pause.is_move());
        assert!(!Action::MoveLeftFast.is_move());
    }
}
