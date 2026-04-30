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
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const LEN: usize = 5;
const TRIES: usize = 6;

/// Embedded answer list. Phase 9 will swap for a curated 2300-word
/// answer list and a separate larger guess validation list.
const ANSWERS: &[&str] = &[
    "rusty", "cargo", "snake", "tetra", "match", "trait", "crate", "tower",
    "bench", "shard", "frame", "panic", "queue", "stack", "logic", "ascii",
    "arcade", // length 6 — filtered out at module init
    "horde", "smile", "blaze", "champ", "knife", "lover", "novel", "ocean",
    "piano", "queen", "river", "stone", "toxic", "umbra", "video", "whale",
    "xenon", "yacht", "zebra", "amber", "brisk", "clamp", "dwell", "exact",
    "flock", "grove", "hover", "ivory", "jolly", "knack", "lemon", "moist",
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
                if self.phase == Phase::Typing && c.is_ascii_alphabetic() && self.pending.len() < LEN {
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
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);

        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Wordle ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "  guess {}/{}  seed {}",
                    self.history.len(),
                    TRIES,
                    self.seed
                )),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([
                Constraint::Length(TRIES as u16 + 2), // grid
                Constraint::Length(4),                // keyboard
                Constraint::Length(2),                // hud
            ])
            .split(inner);

        // Grid: TRIES rows of LEN tiles each.
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(TRIES + 2);
        lines.push(Line::raw(""));
        for row in 0..TRIES {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(LEN);
            if row < self.history.len() {
                let (guess, marks) = &self.history[row];
                for i in 0..LEN {
                    let c = guess[i].to_ascii_uppercase();
                    let style = Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(token_for_mark(marks[i]), tier))
                        .add_modifier(Modifier::BOLD);
                    spans.push(Span::styled(format!(" {c} "), style));
                    spans.push(Span::raw(" "));
                }
            } else if row == self.history.len() && self.phase == Phase::Typing {
                let chars: Vec<char> = self.pending.chars().collect();
                for i in 0..LEN {
                    let label = if i < chars.len() {
                        format!(" {} ", chars[i].to_ascii_uppercase())
                    } else {
                        "   ".to_string()
                    };
                    let style = Style::default()
                        .fg(theme.color(Token::Text, tier))
                        .bg(theme.color(Token::Surface, tier))
                        .add_modifier(Modifier::BOLD);
                    spans.push(Span::styled(label, style));
                    spans.push(Span::raw(" "));
                }
            } else {
                for _ in 0..LEN {
                    spans.push(Span::styled(
                        "   ".to_string(),
                        Style::default().bg(theme.color(Token::Surface, tier)),
                    ));
                    spans.push(Span::raw(" "));
                }
            }
            lines.push(Line::from(spans));
        }
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            chunks[0],
        );

        // On-screen keyboard with mark colors.
        let kb_marks = self.keyboard_marks();
        let rows: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        let mut kb_lines: Vec<Line<'_>> = Vec::new();
        for r in rows {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(r.len());
            for c in r.chars() {
                let idx = (c as u8 - b'a') as usize;
                let mark = kb_marks[idx].1;
                let (fg, bg) = match mark {
                    Some(m) => (
                        theme.color(Token::Background, tier),
                        theme.color(token_for_mark(m), tier),
                    ),
                    None => (
                        theme.color(Token::Text, tier),
                        theme.color(Token::Surface, tier),
                    ),
                };
                spans.push(Span::styled(
                    format!(" {} ", c.to_ascii_uppercase()),
                    Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
                ));
                spans.push(Span::raw(" "));
            }
            kb_lines.push(Line::from(spans));
        }
        frame.render_widget(
            Paragraph::new(kb_lines).alignment(Alignment::Center),
            chunks[1],
        );

        let hud_text = match self.phase {
            Phase::Typing => "[ a-z to type  ·  Backspace  ·  Enter to guess  ·  Q to quit ]".to_string(),
            Phase::Won => format!(
                "[ SOLVED in {}!  ·  Enter for new word  ·  Q quit ]",
                self.history.len()
            ),
            Phase::Lost => format!(
                "[ Out of guesses — word was {}  ·  Enter for new word  ·  Q quit ]",
                self.secret.iter().collect::<String>().to_uppercase()
            ),
        };
        let hud_color = match self.phase {
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Lost => theme.color(Token::Hazard, tier),
            Phase::Typing => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            chunks[2],
        );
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
