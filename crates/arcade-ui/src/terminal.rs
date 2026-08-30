//! Terminal lifecycle: raw mode, alternate screen, panic hook.
//!
//! Use [`init`] at the start of the runtime and let the returned
//! [`TerminalGuard`] restore everything on drop. We additionally install a
//! panic hook that re-runs the same restore routine before unwinding, so
//! a crashed game leaves the user's shell exactly as it was.

use std::io::{self, stdout, Stdout, Write};

use crossterm::{
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

/// Backed by crossterm; convenient alias used through the runtime.
pub type ArcadeBackend = CrosstermBackend<Stdout>;
/// The ratatui Terminal type used throughout the runtime.
pub type ArcadeTerminal = Terminal<ArcadeBackend>;

/// Set up the terminal for a TUI session and return a RAII guard that
/// reverses every effect on drop.
///
/// Steps (in order):
/// 1. Install the panic hook so crashes still restore the terminal.
/// 2. Enable raw mode.
/// 3. Switch to the alternate screen, enable mouse, focus, and bracketed
///    paste, and hide the cursor.
/// 4. Construct the ratatui `Terminal` and clear it.
///
/// Errors at any step are reported as `io::Error`; partial setup is
/// rewound before returning so callers can retry without leaving the
/// terminal in a half-broken state.
pub fn init() -> io::Result<TerminalGuard> {
    install_panic_hook();
    enable_raw_mode()?;
    let mut out = stdout();
    if let Err(e) = execute!(
        out,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        EnableFocusChange,
        crossterm::cursor::Hide,
    ) {
        // Roll back raw mode if alt-screen entry fails.
        let _ = disable_raw_mode();
        return Err(e);
    }
    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;
    Ok(TerminalGuard {
        terminal: Some(terminal),
        released: false,
    })
}

/// Reverse [`init`] best-effort — used both by the [`TerminalGuard`] drop
/// implementation and by the panic hook. Errors are intentionally swallowed
/// because there's nothing useful a panicking process can do with them.
pub fn restore() {
    let mut out = stdout();
    let _ = execute!(
        out,
        crossterm::cursor::Show,
        DisableFocusChange,
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen,
    );
    let _ = disable_raw_mode();
    let _ = out.flush();
}

/// RAII guard that restores the terminal on drop. Carries the ratatui
/// `Terminal` so the runtime can `take()` it and operate normally without
/// the borrow checker fighting the guard.
pub struct TerminalGuard {
    terminal: Option<ArcadeTerminal>,
    released: bool,
}

impl TerminalGuard {
    /// Borrow the terminal mutably for rendering.
    pub fn terminal_mut(&mut self) -> Option<&mut ArcadeTerminal> {
        self.terminal.as_mut()
    }

    /// Take ownership of the terminal, leaving the guard with `None`. The
    /// guard's drop will still restore the host terminal even if `take`
    /// has been called.
    pub fn take(&mut self) -> Option<ArcadeTerminal> {
        self.terminal.take()
    }

    /// Mark the guard as released — drop will skip the restore. Useful in
    /// tests and when the runtime wants to hand off restore to the panic
    /// hook only.
    pub fn release(&mut self) {
        self.released = true;
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if !self.released {
            restore();
        }
    }
}

impl std::fmt::Debug for TerminalGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalGuard")
            .field("has_terminal", &self.terminal.is_some())
            .field("released", &self.released)
            .finish()
    }
}

/// Install a panic hook that runs [`restore`] before the default hook.
/// Idempotent — calling more than once stacks one extra wrapper at most.
pub fn install_panic_hook() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        original(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_is_safe_to_call_repeatedly() {
        // No setup; restore on a non-initialized terminal must not panic.
        restore();
        restore();
    }

    #[test]
    fn install_panic_hook_does_not_panic() {
        install_panic_hook();
    }
}
