//! Mastermind — break the 4-peg secret code in 10 guesses.
//!
//! Six color slots (1..=6). The player builds a 4-peg guess one position
//! at a time, presses Enter to submit, and gets feedback:
//!
//! - black peg = right color, right position
//! - white peg = right color, wrong position
//!
//! Repeats are scored correctly (each peg in the secret can only be
//! credited once across black + white).

use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const PEGS: usize = 4;
const COLORS: u8 = 6;
const MAX_GUESSES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Feedback {
    black: u8, // exact matches
    white: u8, // color present, wrong position
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Guessing,
    Won,
    Lost,
}

#[derive(Debug)]
pub struct Mastermind {
    secret: [u8; PEGS],
    history: Vec<([u8; PEGS], Feedback)>,
    /// Working guess, slot-by-slot. 0 = empty.
    pending: [u8; PEGS],
    cursor: usize,
    phase: Phase,
    seed: u64,
    recorded: bool,
}

impl Mastermind {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut secret = [0u8; PEGS];
        for s in &mut secret {
            *s = (rng.range_u32(1, u32::from(COLORS) + 1)) as u8;
        }
        Self {
            secret,
            history: Vec::with_capacity(MAX_GUESSES),
            pending: [0; PEGS],
            cursor: 0,
            phase: Phase::Guessing,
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
                let bonus = i64::try_from((MAX_GUESSES - self.history.len()) * 50).unwrap_or(0);
                (SessionResult::Won, 100 + bonus)
            }
            Phase::Lost => (SessionResult::Lost, 0),
            Phase::Guessing => return,
        };
        record_session(ctx, "mastermind", score, result, Some(self.seed));
        self.recorded = true;
    }

    fn score_guess(secret: [u8; PEGS], guess: [u8; PEGS]) -> Feedback {
        let mut black = 0u8;
        let mut secret_used = [false; PEGS];
        let mut guess_used = [false; PEGS];
        #[allow(clippy::needless_range_loop)]
        for i in 0..PEGS {
            if guess[i] == secret[i] {
                black += 1;
                secret_used[i] = true;
                guess_used[i] = true;
            }
        }
        let mut white = 0u8;
        for i in 0..PEGS {
            if guess_used[i] {
                continue;
            }
            for j in 0..PEGS {
                if secret_used[j] {
                    continue;
                }
                if guess[i] == secret[j] {
                    white += 1;
                    secret_used[j] = true;
                    break;
                }
            }
        }
        Feedback { black, white }
    }

    fn place(&mut self, color: u8) {
        if self.phase != Phase::Guessing {
            return;
        }
        if (1..=COLORS).contains(&color) {
            self.pending[self.cursor] = color;
            if self.cursor + 1 < PEGS {
                self.cursor += 1;
            }
        }
    }

    fn move_cursor(&mut self, dx: isize) {
        let nx = self.cursor as isize + dx;
        self.cursor = nx.clamp(0, (PEGS - 1) as isize) as usize;
    }

    fn submit(&mut self) {
        if self.phase != Phase::Guessing {
            return;
        }
        if self.pending.contains(&0) {
            return; // not all slots filled
        }
        let fb = Self::score_guess(self.secret, self.pending);
        self.history.push((self.pending, fb));
        if fb.black == PEGS as u8 {
            self.phase = Phase::Won;
        } else if self.history.len() >= MAX_GUESSES {
            self.phase = Phase::Lost;
        } else {
            self.pending = [0; PEGS];
            self.cursor = 0;
        }
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    fn clear_pending(&mut self) {
        self.pending = [0; PEGS];
        self.cursor = 0;
    }
}

fn color_token(c: u8) -> Token {
    match c {
        1 => Token::Slot1, // red
        2 => Token::Slot2, // green
        3 => Token::Slot3, // yellow
        4 => Token::Slot4, // blue/cyan
        5 => Token::Slot5, // magenta
        6 => Token::Slot6, // teal/blue-alt
        _ => Token::Surface,
    }
}

impl Screen for Mastermind {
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
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => {
                self.record_if_due(ctx);
                ScreenOutcome::Pop
            }
            KeyCode::Left => {
                self.move_cursor(-1);
                ScreenOutcome::Continue
            }
            KeyCode::Right => {
                self.move_cursor(1);
                ScreenOutcome::Continue
            }
            KeyCode::Backspace => {
                if self.phase == Phase::Guessing {
                    self.pending[self.cursor] = 0;
                    if self.cursor > 0 {
                        self.cursor -= 1;
                    }
                }
                ScreenOutcome::Continue
            }
            KeyCode::Enter => {
                if self.phase == Phase::Guessing {
                    self.submit();
                    if self.phase != Phase::Guessing {
                        self.record_if_due(ctx);
                    }
                } else {
                    self.restart(ctx.rng);
                }
                ScreenOutcome::Continue
            }
            KeyCode::Char(' ') => {
                if self.phase != Phase::Guessing {
                    self.restart(ctx.rng);
                }
                ScreenOutcome::Continue
            }
            KeyCode::Char(c) => {
                if let Some(d) = c.to_digit(10) {
                    self.place(d as u8);
                } else if matches!(c, 'h' | 'a') {
                    self.move_cursor(-1);
                } else if matches!(c, 'l' | 'd') {
                    self.move_cursor(1);
                } else if matches!(c, 'x' | 'X') {
                    self.clear_pending();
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
                    " Mastermind ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "  guess {}/{}  seed {}",
                    self.history.len(),
                    MAX_GUESSES,
                    self.seed
                )),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([
                Constraint::Min(MAX_GUESSES as u16 + 4),
                Constraint::Length(2),
            ])
            .split(inner);

        // Render history rows (top) + pending row (bottom).
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(MAX_GUESSES + 2);
        lines.push(Line::raw(""));
        for (idx, (guess, fb)) in self.history.iter().enumerate() {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(PEGS * 2 + 6);
            spans.push(Span::styled(
                format!(" {:>2}. ", idx + 1),
                Style::default().fg(theme.color(Token::TextMuted, tier)),
            ));
            for &c in guess {
                spans.push(peg_span(c, theme, tier));
            }
            spans.push(Span::raw("   "));
            for _ in 0..fb.black {
                spans.push(Span::styled(
                    "● ".to_string(),
                    Style::default()
                        .fg(theme.color(Token::Success, tier))
                        .add_modifier(Modifier::BOLD),
                ));
            }
            for _ in 0..fb.white {
                spans.push(Span::styled(
                    "○ ".to_string(),
                    Style::default()
                        .fg(theme.color(Token::Warning, tier))
                        .add_modifier(Modifier::BOLD),
                ));
            }
            lines.push(Line::from(spans));
        }

        // Pending row (only while still guessing or just settled).
        if self.phase == Phase::Guessing {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(PEGS + 2);
            spans.push(Span::styled(
                "  ▶  ".to_string(),
                Style::default()
                    .fg(theme.color(Token::Accent, tier))
                    .add_modifier(Modifier::BOLD),
            ));
            for (i, &c) in self.pending.iter().enumerate() {
                let mut s = peg_span(c, theme, tier);
                if i == self.cursor {
                    s = Span::styled(s.content, s.style.add_modifier(Modifier::REVERSED));
                }
                spans.push(s);
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(spans));
        }

        // Reveal the secret on win/loss.
        if self.phase != Phase::Guessing {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(PEGS + 2);
            spans.push(Span::styled(
                "  KEY".to_string(),
                Style::default()
                    .fg(theme.color(Token::Accent, tier))
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::raw(" "));
            for &c in &self.secret {
                spans.push(peg_span(c, theme, tier));
            }
            lines.push(Line::raw(""));
            lines.push(Line::from(spans));
        }

        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            chunks[0],
        );

        let hud_text = match self.phase {
            Phase::Guessing => "[ 1-6 set color  ·  ←/→ move cursor  ·  Backspace clear  ·  Enter submit  ·  X clear row  ·  Q quit ]".to_string(),
            Phase::Won => format!(
                "[ CRACKED in {} guesses!  ·  Enter / Space new game  ·  Q quit ]",
                self.history.len()
            ),
            Phase::Lost => "[ OUT OF GUESSES  ·  Enter / Space new game  ·  Q quit ]".to_string(),
        };
        let hud_color = match self.phase {
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Lost => theme.color(Token::Hazard, tier),
            Phase::Guessing => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            chunks[1],
        );
    }
}

fn peg_span(c: u8, theme: &arcade_ui::theme::Theme, tier: arcade_ui::ColorTier) -> Span<'_> {
    if c == 0 {
        return Span::styled(
            " · ".to_string(),
            Style::default().fg(theme.color(Token::TextMuted, tier)),
        );
    }
    Span::styled(
        format!(" {c} "),
        Style::default()
            .fg(theme.color(Token::Background, tier))
            .bg(theme.color(color_token(c), tier))
            .add_modifier(Modifier::BOLD),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_guess_scores_four_black() {
        let fb = Mastermind::score_guess([1, 2, 3, 4], [1, 2, 3, 4]);
        assert_eq!(fb.black, 4);
        assert_eq!(fb.white, 0);
    }

    #[test]
    fn no_match_scores_zero() {
        let fb = Mastermind::score_guess([1, 2, 3, 4], [5, 5, 6, 6]);
        assert_eq!(fb.black, 0);
        assert_eq!(fb.white, 0);
    }

    #[test]
    fn shuffled_correct_colors_score_white() {
        let fb = Mastermind::score_guess([1, 2, 3, 4], [4, 3, 2, 1]);
        assert_eq!(fb.black, 0);
        assert_eq!(fb.white, 4);
    }

    #[test]
    fn duplicates_count_only_once() {
        // Secret has one 1; guess has two 1s, one in the right position.
        let fb = Mastermind::score_guess([1, 2, 3, 4], [1, 1, 5, 6]);
        // Position 0 gives 1 black; the second 1 in the guess has no
        // remaining matching peg in the secret.
        assert_eq!(fb.black, 1);
        assert_eq!(fb.white, 0);
    }

    #[test]
    fn submitting_partial_guess_is_a_no_op() {
        let mut rng = Rng::from_seed(1);
        let mut g = Mastermind::new(&mut rng);
        g.pending = [1, 2, 0, 0];
        g.submit();
        assert!(g.history.is_empty());
        assert_eq!(g.phase, Phase::Guessing);
    }

    #[test]
    fn winning_guess_sets_phase_won() {
        let mut rng = Rng::from_seed(1);
        let mut g = Mastermind::new(&mut rng);
        g.pending = g.secret;
        g.submit();
        assert_eq!(g.phase, Phase::Won);
        assert_eq!(g.history.len(), 1);
        assert_eq!(g.history[0].1.black, 4);
    }
}
