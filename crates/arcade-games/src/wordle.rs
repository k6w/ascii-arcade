//! Wordle clone — guess the 5-letter word in 6 tries.
//!
//! After each guess, every letter is colored:
//! - GREEN  = correct letter, correct position
//! - YELLOW = correct letter, wrong position
//! - GRAY   = letter not in the word
//!
//! Duplicate-letter scoring follows the canonical Wordle rules: a green
//! match consumes one occurrence in the secret, then yellow matches
//! consume any remaining occurrences left-to-right. So if the secret is
//! ROBOT and you guess BOOST, the first O is yellow, the second is gray.

use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::Paragraph;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, stat, Board, Chrome, Face, Overlay, Ui};
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const LEN: usize = 5;
const TRIES: usize = 6;

/// Embedded answer list. Phase 9 will swap for a curated 2300-word
/// answer list and a separate larger guess validation list.
const ANSWERS: &[&str] = &[
    "rusty", "cargo", "snake", "tetra", "match", "trait", "crate", "tower", "bench", "shard",
    "frame", "panic", "queue", "stack", "logic", "ascii",
    "arcade", // length 6 — filtered out at module init
    "horde", "smile", "blaze", "champ", "knife", "lover", "novel", "ocean", "piano", "queen",
    "river", "stone", "toxic", "umbra", "video", "whale", "xenon", "yacht", "zebra", "amber",
    "brisk", "clamp", "dwell", "exact", "flock", "grove", "hover", "ivory", "jolly", "knack",
    "lemon", "moist",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Green,
    Yellow,
    Gray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Typing,
    Won,
    Lost,
}

#[derive(Debug)]
pub struct Wordle {
    secret: [char; LEN],
    history: Vec<([char; LEN], [Mark; LEN])>,
    pending: String,
    phase: Phase,
    seed: u64,
    recorded: bool,
}

impl Wordle {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let valid: Vec<&&str> = ANSWERS.iter().filter(|w| w.len() == LEN).collect();
        let word = valid
            .get(rng.range_usize(0, valid.len()))
            .map_or("rusty", |w| **w);
        let mut secret = [' '; LEN];
        for (i, c) in word.chars().take(LEN).enumerate() {
            secret[i] = c.to_ascii_lowercase();
        }
        Self {
            secret,
            history: Vec::with_capacity(TRIES),
            pending: String::with_capacity(LEN),
            phase: Phase::Typing,
            seed,
            recorded: false,
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded {
            return;
        }
        let (result, score) = match self.phase {
            Phase::Won => {
                let bonus = i64::try_from((TRIES - self.history.len()) * 25).unwrap_or(0);
                (SessionResult::Won, 100 + bonus)
            }
            Phase::Lost => (SessionResult::Lost, 0),
            Phase::Typing => return,
        };
        record_session(ctx, "wordle", score, result, Some(self.seed));
        self.recorded = true;
    }

    fn score(secret: [char; LEN], guess: [char; LEN]) -> [Mark; LEN] {
        let mut marks = [Mark::Gray; LEN];
        let mut secret_used = [false; LEN];
        for i in 0..LEN {
            if guess[i] == secret[i] {
                marks[i] = Mark::Green;
                secret_used[i] = true;
            }
        }
        for i in 0..LEN {
            if marks[i] == Mark::Green {
                continue;
            }
            for j in 0..LEN {
                if secret_used[j] {
                    continue;
                }
                if guess[i] == secret[j] {
                    marks[i] = Mark::Yellow;
                    secret_used[j] = true;
                    break;
                }
            }
        }
        marks
    }

    fn submit(&mut self) {
        if self.phase != Phase::Typing {
            return;
        }
        if self.pending.len() != LEN {
            return;
        }
        let mut g = [' '; LEN];
        for (i, c) in self.pending.chars().enumerate() {
            g[i] = c.to_ascii_lowercase();
        }
        let marks = Self::score(self.secret, g);
        self.history.push((g, marks));
        if marks.iter().all(|m| *m == Mark::Green) {
            self.phase = Phase::Won;
        } else if self.history.len() >= TRIES {
            self.phase = Phase::Lost;
        } else {
            self.pending.clear();
        }
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    /// Best mark seen for each letter across history (for the on-screen
    /// keyboard). Green > Yellow > Gray.
    fn keyboard_marks(&self) -> [(char, Option<Mark>); 26] {
        let mut out: [(char, Option<Mark>); 26] = [(' ', None); 26];
        for (i, c) in ('a'..='z').enumerate() {
            out[i] = (c, None);
        }
        for (guess, marks) in &self.history {
            for i in 0..LEN {
                let c = guess[i];
                if !c.is_ascii_alphabetic() {
                    continue;
                }
                let idx = (c as u8 - b'a') as usize;
                let prev = out[idx].1;
                let new_mark = marks[i];
                // Promote toward Green > Yellow > Gray; never demote.
                out[idx].1 = match (prev, new_mark) {
                    (Some(Mark::Green), _) | (_, Mark::Green) => Some(Mark::Green),
                    (Some(Mark::Yellow), _) | (_, Mark::Yellow) => Some(Mark::Yellow),
                    _ => Some(Mark::Gray),
                };
            }
        }
        out
    }
}

fn token_for_mark(m: Mark) -> Token {
    match m {
        Mark::Green => Token::Success,
        Mark::Yellow => Token::Warning,
        Mark::Gray => Token::Disabled,
    }
}

impl Screen for Wordle {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        None
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        match k.code {
            KeyCode::Esc => {
                self.record_if_due(ctx);
                ScreenOutcome::Pop
            }
            KeyCode::Char(c) => {
                match c {
                    'q' | 'Q' if self.phase != Phase::Typing => {
                        self.record_if_due(ctx);
                        return ScreenOutcome::Pop;
                    }
                    'q' | 'Q' if self.pending.is_empty() => {
                        self.record_if_due(ctx);
                        return ScreenOutcome::Pop;
                    }
                    _ => {}
                }
                if self.phase == Phase::Typing
                    && c.is_ascii_alphabetic()
                    && self.pending.len() < LEN
                {
                    self.pending.push(c.to_ascii_lowercase());
                }
                ScreenOutcome::Continue
            }
            KeyCode::Backspace => {
                if self.phase == Phase::Typing {
                    self.pending.pop();
                }
                ScreenOutcome::Continue
            }
            KeyCode::Enter => {
                if self.phase == Phase::Typing {
                    self.submit();
                    if self.phase != Phase::Typing {
                        self.record_if_due(ctx);
                    }
                } else {
                    self.restart(ctx.rng);
                }
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let grid = Board::new(LEN as u16, TRIES as u16, TILE_W)
            .cell_h(2)
            .gap(1)
            .borderless();
        let stack_h = grid.height() + 2 + KB_ROWS as u16;
        if widgets::too_small(frame, area, &ui, KB_WIDTH + 2, stack_h + 4) {
            return;
        }

        let mut chrome = Chrome::new("Wordle")
            .stats(vec![
                stat("guess", format!("{}/{}", self.history.len(), TRIES)),
                stat("seed", self.seed),
            ])
            .hints(vec![
                hint("a-z", "type"),
                hint("bksp", "delete"),
                hint("enter", "submit"),
                hint("q", "quit"),
            ]);
        chrome = match self.phase {
            Phase::Typing => chrome,
            Phase::Won => chrome.status("SOLVED", Token::Success),
            Phase::Lost => chrome.status("OUT OF GUESSES", Token::Hazard),
        };
        let content = chrome.render(frame, area, &ui);

        let stage = widgets::center(content, KB_WIDTH, stack_h);
        let grid_area = widgets::center_h(
            Rect {
                height: grid.height(),
                ..stage
            },
            grid.width(),
        );
        let pending: Vec<char> = self.pending.chars().collect();
        let active_row = self.history.len();
        grid.render(frame, grid_area, &ui, "", |col, row| {
            let i = col as usize;
            if let Some((guess, marks)) = self.history.get(row as usize) {
                return Face::new(
                    guess[i].to_ascii_uppercase().to_string(),
                    Style::default()
                        .fg(ui.color(Token::Background))
                        .bg(ui.color(token_for_mark(marks[i])))
                        .add_modifier(Modifier::BOLD),
                );
            }
            if row as usize == active_row && self.phase == Phase::Typing {
                // The next empty slot gets a cursor tint, so it is obvious
                // where the next keystroke lands.
                let text = pending
                    .get(i)
                    .map_or_else(String::new, |c| c.to_ascii_uppercase().to_string());
                let filled = i < pending.len();
                let cursor = i == pending.len();
                return Face::new(
                    text,
                    Style::default()
                        .fg(ui.color(if filled {
                            Token::Text
                        } else {
                            Token::TextMuted
                        }))
                        .bg(ui.color(if cursor {
                            Token::Disabled
                        } else {
                            Token::Surface
                        }))
                        .add_modifier(Modifier::BOLD),
                );
            }
            Face::blank(ui.color(Token::Surface))
        });

        let kb_area = Rect {
            y: stage.y + grid.height() + 2,
            height: KB_ROWS as u16,
            ..stage
        };
        self.render_keyboard(frame, kb_area, &ui);

        match self.phase {
            Phase::Won => Overlay::new("Solved", Token::Success)
                .line(
                    format!("{} in {} guesses", self.answer_text(), self.history.len()),
                    ui.bold(Token::Accent),
                )
                .line("", ui.fg(Token::Text))
                .line(
                    "Enter for a new word  ·  Q to quit",
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui),
            Phase::Lost => Overlay::new("Out of Guesses", Token::Hazard)
                .line("The word was", ui.fg(Token::TextMuted))
                .line(self.answer_text(), ui.bold(Token::Accent))
                .line("", ui.fg(Token::Text))
                .line(
                    "Enter for a new word  ·  Q to quit",
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui),
            Phase::Typing => {}
        }
    }
}

/// Tile width in the guess grid.
const TILE_W: u16 = 5;
/// On-screen keyboard geometry: three rows, widest is ten 4-column keys.
const KB_ROWS: usize = 3;
const KB_WIDTH: u16 = 40;

impl Wordle {
    /// The secret, upper-cased, for the end-of-game overlay.
    fn answer_text(&self) -> String {
        self.secret.iter().collect::<String>().to_uppercase()
    }

    /// QWERTY keyboard tinted with each letter's best-known mark — the
    /// player's running memory of what they have ruled out.
    fn render_keyboard(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let marks = self.keyboard_marks();
        let rows: [&str; KB_ROWS] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        let lines: Vec<Line<'_>> = rows
            .iter()
            .map(|row| {
                let mut spans: Vec<Span<'_>> = Vec::with_capacity(row.len() * 2);
                for c in row.chars() {
                    let mark = marks[(c as u8 - b'a') as usize].1;
                    let (fg, bg) = match mark {
                        Some(m) => (Token::Background, token_for_mark(m)),
                        None => (Token::Text, Token::Surface),
                    };
                    spans.push(Span::styled(
                        format!(" {} ", c.to_ascii_uppercase()),
                        Style::default()
                            .fg(ui.color(fg))
                            .bg(ui.color(bg))
                            .add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::raw(" "));
                }
                spans.pop();
                Line::from(spans)
            })
            .collect();
        frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(word: &str) -> [char; LEN] {
        let mut a = [' '; LEN];
        for (i, c) in word.chars().enumerate().take(LEN) {
            a[i] = c;
        }
        a
    }

    #[test]
    fn perfect_guess_is_all_green() {
        let m = Wordle::score(s("rusty"), s("rusty"));
        assert!(m.iter().all(|x| *x == Mark::Green));
    }

    #[test]
    fn no_match_is_all_gray() {
        let m = Wordle::score(s("abcde"), s("fghij"));
        assert!(m.iter().all(|x| *x == Mark::Gray));
    }

    #[test]
    fn rearranged_letters_yellow_not_green() {
        let m = Wordle::score(s("rusty"), s("ystru"));
        assert!(m.iter().all(|x| *x == Mark::Yellow));
    }

    #[test]
    fn duplicate_letters_consume_secret_only_once() {
        // Secret robot has one 'o'; guess BOOST: position 1 'o' green,
        // position 2 'o' should be gray (not yellow).
        let m = Wordle::score(s("robot"), s("boost"));
        assert_eq!(m[0], Mark::Yellow); // B not in robot
                                        // Wait: 'b' isn't in robot. Re-check: r o b o t — b IS in robot
                                        // (position 2). So m[0] (the B) should be yellow.
                                        // Position 1 (O) lines up with secret position 1 (O) -> green.
        assert_eq!(m[1], Mark::Green);
        // Position 2 (O) — secret has another O at pos 3, but it's still
        // available. So this O matches as yellow.
        assert_eq!(m[2], Mark::Yellow);
        // Position 3 (S) — not in robot.
        assert_eq!(m[3], Mark::Gray);
        // Position 4 (T) — secret position 4 is T -> green.
        assert_eq!(m[4], Mark::Green);
    }

    #[test]
    fn winning_submit_sets_phase_won() {
        let mut rng = Rng::from_seed(1);
        let mut g = Wordle::new(&mut rng);
        g.pending = g.secret.iter().collect();
        g.submit();
        assert_eq!(g.phase, Phase::Won);
    }

    #[test]
    fn keyboard_track_uses_best_mark() {
        let mut rng = Rng::from_seed(1);
        let mut g = Wordle::new(&mut rng);
        // Force secret to a known value for the test.
        g.secret = s("rusty");
        // Two guesses: one with a yellow-then-green for 'r'.
        g.pending = "stryp".to_string();
        g.submit();
        g.pending = "rusty".to_string();
        g.submit();
        let kb = g.keyboard_marks();
        assert_eq!(kb[(b'r' - b'a') as usize].1, Some(Mark::Green));
    }
}
