//! Crate error type and result alias.
//!
//! `arcade-core` is the headless engine, so its errors stay narrow: I/O,
//! persistence (corrupt save / schema mismatch), config parsing, and key
//! binding parsing. Higher-level crates (`arcade-ui`, `arcade-games`)
//! re-export and extend through their own error types as needed.

use std::io;

/// Crate-wide `Result` alias.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// All errors produced by `arcade-core`.
///
/// The variants are deliberately coarse-grained — finer detail lives in the
/// embedded source error or the human-readable message. Display strings are
/// stable enough to surface to end users via the hub's toast widget.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// An underlying I/O operation failed.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    /// A persisted file (state.json, save blob) couldn't be parsed or
    /// failed schema validation.
    #[error("persistence error: {0}")]
    Persistence(String),

    /// A configuration file (settings.toml, keymap.toml) couldn't be parsed.
    #[error("config error: {0}")]
    Config(String),

    /// A key binding string couldn't be parsed (e.g. `"Ctrl+Shift+Quux"`).
    #[error("invalid key binding: {0}")]
    KeyBinding(String),

    /// A schema migration was requested but the source version is unknown
    /// or the migration path doesn't exist yet.
    #[error("unsupported schema version: {0}")]
    UnsupportedSchema(u32),
}

impl Error {
    /// Build a [`Persistence`](Error::Persistence) error from any displayable
    /// message.
    pub fn persistence(msg: impl Into<String>) -> Self {
        Self::Persistence(msg.into())
    }

    /// Build a [`Config`](Error::Config) error from any displayable message.
    pub fn config(msg: impl Into<String>) -> Self {
        Self::Config(msg.into())
    }

    /// Build a [`KeyBinding`](Error::KeyBinding) error from any displayable
    /// message.
    pub fn key_binding(msg: impl Into<String>) -> Self {
        Self::KeyBinding(msg.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_messages_are_stable() {
        let e = Error::persistence("corrupt blob");
        assert_eq!(e.to_string(), "persistence error: corrupt blob");

        let e = Error::config("missing key 'theme'");
        assert_eq!(e.to_string(), "config error: missing key 'theme'");

        let e = Error::key_binding("Quux");
        assert_eq!(e.to_string(), "invalid key binding: Quux");

        let e = Error::UnsupportedSchema(42);
        assert_eq!(e.to_string(), "unsupported schema version: 42");
    }

    #[test]
    fn io_error_converts_via_from() {
        let io_err = io::Error::new(io::ErrorKind::NotFound, "missing");
        let e: Error = io_err.into();
        assert!(matches!(e, Error::Io(_)));
    }
}
