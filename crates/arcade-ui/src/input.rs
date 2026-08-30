//! Input thread.
//!
//! Crossterm's `event::read` blocks; running it on the main thread would
//! starve the render loop. The runtime spawns a single dedicated thread
//! that loops on `event::poll(timeout) → event::read()`, translates each
//! event into the headless [`arcade_core::AppEvent`] type, and pushes
//! the result onto a [`crossbeam_channel`] receiver the main thread
//! drains non-blocking each frame.
//!
//! `InputHandle::shutdown` flips an atomic flag the thread checks on the
//! poll boundary; the thread also pushes one final [`AppEvent::Shutdown`]
//! sentinel so the main loop can wake up out of any blocking drain.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use arcade_core::{
    AppEvent, KeyCode as CoreKeyCode, KeyEvent as CoreKeyEvent, KeyModifiers as CoreKeyModifiers,
    MouseButton as CoreMouseButton, MouseEvent as CoreMouseEvent, MouseKind as CoreMouseKind,
};
use crossbeam_channel::{unbounded, Receiver, Sender};
use crossterm::event::{
    self, Event as CtEvent, KeyCode as CtKeyCode, KeyEvent as CtKeyEvent, KeyEventKind,
    KeyModifiers as CtKeyModifiers, MouseButton as CtMouseButton, MouseEvent as CtMouseEvent,
    MouseEventKind as CtMouseKind,
};

/// Handle returned by [`spawn`]. Drop or call [`InputHandle::shutdown`]
/// to stop the input thread; the channel receiver returned alongside the
/// handle is the source the runtime drains.
pub struct InputHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl InputHandle {
    /// Signal the input thread to stop and wait for it to finish.
    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for InputHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl std::fmt::Debug for InputHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputHandle")
            .field("stopping", &self.stop.load(Ordering::Relaxed))
            .field("running", &self.join.is_some())
            .finish()
    }
}

/// Spawn the input thread. Returns a handle for shutdown and a receiver
/// channel the main thread drains for [`AppEvent`]s.
#[must_use]
pub fn spawn() -> (InputHandle, Receiver<AppEvent>) {
    let (tx, rx) = unbounded();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);

    let join = thread::Builder::new()
        .name("arcade-input".into())
        .spawn(move || run(&tx, &stop_thread))
        .expect("failed to spawn input thread");

    (
        InputHandle {
            stop,
            join: Some(join),
        },
        rx,
    )
}

/// Inner loop. Exits when the stop flag is set or the receiver is dropped.
fn run(tx: &Sender<AppEvent>, stop: &AtomicBool) {
    let poll_timeout = Duration::from_millis(50);
    while !stop.load(Ordering::Relaxed) {
        // poll() returns Ok(true) if an event is ready, Ok(false) on timeout.
        let ready = event::poll(poll_timeout).unwrap_or(false);
        if !ready {
            continue;
        }
        let Ok(raw) = event::read() else {
            break; // terminal disconnected
        };
        if let Some(app) = translate(raw) {
            if tx.send(app).is_err() {
                break; // receiver dropped
            }
        }
    }
    let _ = tx.send(AppEvent::Shutdown);
}

/// Translate one crossterm event into our headless [`AppEvent`].
///
/// Returns `None` for events we don't surface (e.g. key release events
/// when the terminal sends them — we only forward `Press` to keep games
/// from double-firing).
pub fn translate(event: CtEvent) -> Option<AppEvent> {
    match event {
        CtEvent::Key(k) => translate_key(k).map(AppEvent::Key),
        CtEvent::Mouse(m) => Some(AppEvent::Mouse(translate_mouse(m))),
        CtEvent::Resize(c, r) => Some(AppEvent::Resize(c, r)),
        CtEvent::Paste(s) => Some(AppEvent::Paste(s)),
        CtEvent::FocusGained => Some(AppEvent::FocusGained),
        CtEvent::FocusLost => Some(AppEvent::FocusLost),
    }
}

fn translate_key(k: CtKeyEvent) -> Option<CoreKeyEvent> {
    // Drop release events; forward Press and Repeat (held keys keep firing
    // in arrow-driven games like Snake/Tetris).
    if matches!(k.kind, KeyEventKind::Release) {
        return None;
    }
    Some(CoreKeyEvent {
        code: translate_keycode(k.code),
        modifiers: translate_modifiers(k.modifiers),
    })
}

fn translate_keycode(code: CtKeyCode) -> CoreKeyCode {
    match code {
        CtKeyCode::Char(c) => CoreKeyCode::Char(c),
        CtKeyCode::Enter => CoreKeyCode::Enter,
        CtKeyCode::Esc => CoreKeyCode::Esc,
        CtKeyCode::Tab => CoreKeyCode::Tab,
        CtKeyCode::BackTab => CoreKeyCode::BackTab,
        CtKeyCode::Backspace => CoreKeyCode::Backspace,
        CtKeyCode::Delete => CoreKeyCode::Delete,
        CtKeyCode::Insert => CoreKeyCode::Insert,
        CtKeyCode::Left => CoreKeyCode::Left,
        CtKeyCode::Right => CoreKeyCode::Right,
        CtKeyCode::Up => CoreKeyCode::Up,
        CtKeyCode::Down => CoreKeyCode::Down,
        CtKeyCode::Home => CoreKeyCode::Home,
        CtKeyCode::End => CoreKeyCode::End,
        CtKeyCode::PageUp => CoreKeyCode::PageUp,
        CtKeyCode::PageDown => CoreKeyCode::PageDown,
        CtKeyCode::F(n) => CoreKeyCode::F(n),
        // Anything we don't model — null, caps lock, media keys, modifier
        // changes — is funneled to Unknown so the dispatcher can drop it.
        _ => CoreKeyCode::Unknown,
    }
}

fn translate_modifiers(m: CtKeyModifiers) -> CoreKeyModifiers {
    CoreKeyModifiers {
        shift: m.contains(CtKeyModifiers::SHIFT),
        ctrl: m.contains(CtKeyModifiers::CONTROL),
        alt: m.contains(CtKeyModifiers::ALT),
        meta: m.contains(CtKeyModifiers::SUPER) || m.contains(CtKeyModifiers::META),
    }
}

fn translate_mouse(m: CtMouseEvent) -> CoreMouseEvent {
    let modifiers = translate_modifiers(m.modifiers);
    let kind = match m.kind {
        CtMouseKind::Down(b) => CoreMouseKind::Down(translate_button(b)),
        CtMouseKind::Up(b) => CoreMouseKind::Up(translate_button(b)),
        CtMouseKind::Drag(b) => CoreMouseKind::Drag(translate_button(b)),
        CtMouseKind::Moved => CoreMouseKind::Move,
        // Horizontal scroll isn't modeled in the core; squash to the
        // matching vertical so games at least see *some* scroll.
        CtMouseKind::ScrollUp | CtMouseKind::ScrollLeft => CoreMouseKind::ScrollUp,
        CtMouseKind::ScrollDown | CtMouseKind::ScrollRight => CoreMouseKind::ScrollDown,
    };
    CoreMouseEvent {
        col: m.column,
        row: m.row,
        kind,
        modifiers,
    }
}

fn translate_button(b: CtMouseButton) -> CoreMouseButton {
    match b {
        CtMouseButton::Left => CoreMouseButton::Left,
        CtMouseButton::Right => CoreMouseButton::Right,
        CtMouseButton::Middle => CoreMouseButton::Middle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_key_press_round_trips() {
        let ct = CtEvent::Key(CtKeyEvent {
            code: CtKeyCode::Char('q'),
            modifiers: CtKeyModifiers::CONTROL,
            kind: KeyEventKind::Press,
            state: crossterm::event::KeyEventState::NONE,
        });
        let app = translate(ct).unwrap();
        match app {
            AppEvent::Key(k) => {
                assert_eq!(k.code, CoreKeyCode::Char('q'));
                assert!(k.modifiers.ctrl);
                assert!(!k.modifiers.shift);
            }
            _ => panic!("expected key event"),
        }
    }

    #[test]
    fn translate_key_release_is_dropped() {
        let ct = CtEvent::Key(CtKeyEvent {
            code: CtKeyCode::Char('q'),
            modifiers: CtKeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: crossterm::event::KeyEventState::NONE,
        });
        assert!(translate(ct).is_none());
    }

    #[test]
    fn translate_resize() {
        match translate(CtEvent::Resize(120, 40)).unwrap() {
            AppEvent::Resize(c, r) => assert_eq!((c, r), (120, 40)),
            _ => panic!("expected resize"),
        }
    }

    #[test]
    fn translate_paste() {
        match translate(CtEvent::Paste("hi".into())).unwrap() {
            AppEvent::Paste(s) => assert_eq!(s, "hi"),
            _ => panic!("expected paste"),
        }
    }

    #[test]
    fn translate_focus_events() {
        assert!(matches!(
            translate(CtEvent::FocusGained).unwrap(),
            AppEvent::FocusGained
        ));
        assert!(matches!(
            translate(CtEvent::FocusLost).unwrap(),
            AppEvent::FocusLost
        ));
    }
}
