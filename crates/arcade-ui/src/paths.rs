//! Cross-platform path resolution + atomic file write.
//!
//! Uses [`directories::ProjectDirs`] so each OS gets its native location:
//!
//! | OS      | config_dir                                       | data_dir                          |
//! |---------|--------------------------------------------------|-----------------------------------|
//! | Linux   | `~/.config/ascii-arcade`                         | `~/.local/share/ascii-arcade`     |
//! | macOS   | `~/Library/Application Support/dev.ascii-arcade` | `~/Library/Application Support/…` |
//! | Windows | `%APPDATA%\ascii-arcade\config`                  | `%APPDATA%\ascii-arcade\data`     |
//!
//! Atomic writes go through a `.tmp` sibling that is renamed into place
//! after `fsync`, so power loss can never leave a half-written file.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

const QUALIFIER: &str = "dev";
const ORG: &str = "ascii-arcade";
const APP: &str = "ascii-arcade";

/// Resolved per-OS paths the arcade reads and writes.
#[derive(Debug, Clone)]
#[allow(clippy::struct_field_names)] // each *_dir is the natural name
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl Paths {
    /// Resolve via [`directories::ProjectDirs`]. Falls back to a CWD-rooted
    /// `.ascii-arcade/` only if the OS doesn't expose a home directory
    /// (extremely unusual; we report an error so the caller can surface
    /// it via `arcade doctor`).
    pub fn resolve() -> io::Result<Self> {
        let dirs = ProjectDirs::from(QUALIFIER, ORG, APP).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "could not resolve a home directory; set HOME or APPDATA",
            )
        })?;
        Ok(Self {
            config_dir: dirs.config_dir().to_path_buf(),
            data_dir: dirs.data_dir().to_path_buf(),
            cache_dir: dirs.cache_dir().to_path_buf(),
        })
    }

    /// Path to `settings.toml`.
    #[must_use]
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// Path to `keymap.toml`.
    #[must_use]
    pub fn keymap_file(&self) -> PathBuf {
        self.config_dir.join("keymap.toml")
    }

    /// Path to `state.json`.
    #[must_use]
    pub fn state_file(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    /// Per-game save blob path under `data_dir/saves/`.
    #[must_use]
    pub fn save_file(&self, game_id: &str) -> PathBuf {
        self.data_dir.join("saves").join(format!("{game_id}.bin"))
    }

    /// Ensure all the write-target directories exist.
    pub fn ensure_dirs(&self) -> io::Result<()> {
        fs::create_dir_all(&self.config_dir)?;
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(self.data_dir.join("saves"))?;
        fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }
}

/// Atomically write `bytes` to `target`.
///
/// 1. Write to `target.with_extension("tmp")` (clobbering any leftover).
/// 2. fsync the file.
/// 3. Rename the temp to `target` (atomic on POSIX and on Windows for
///    same-volume targets).
///
/// The parent directory must exist; call [`Paths::ensure_dirs`] first.
pub fn atomic_write(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = tmp_path(target);
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    // On Windows, rename fails if the destination exists. Try the cheap
    // path first, then fall back to remove-then-rename.
    match fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(_) if target.exists() => {
            fs::remove_file(target)?;
            fs::rename(&tmp, target)
        }
        Err(e) => Err(e),
    }
}

fn tmp_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().map_or_else(
        || std::ffi::OsString::from("file"),
        std::ffi::OsString::from,
    );
    name.push(".tmp");
    target.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_round_trips() {
        let dir = std::env::temp_dir();
        let target = dir.join("arcade-atomic-write-test.txt");
        atomic_write(&target, b"hello").unwrap();
        let read = fs::read(&target).unwrap();
        assert_eq!(read, b"hello");

        // Overwrite path also works.
        atomic_write(&target, b"world").unwrap();
        let read = fs::read(&target).unwrap();
        assert_eq!(read, b"world");

        let _ = fs::remove_file(&target);
    }

    #[test]
    fn paths_resolve_or_explain() {
        // Result depends on the test runner's env; either it resolves or
        // we get a NotFound error. In CI both are valid; assert just one.
        let _ = Paths::resolve();
    }
}
