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
use arcade_ui::ratatui::layout::Rect;
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::Paragraph;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, panel, stat, Chrome, Overlay, Ui};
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
        let ui = Ui::new(ctx);
        let stage_w = SHEET_W + 1 + LEGEND_W;
        let stage_h = MAX_GUESSES as u16 + 2;
        if widgets::too_small(frame, area, &ui, stage_w + 2, stage_h + 4) {
            return;
        }

        let mut chrome = Chrome::new("Mastermind")
            .stats(vec![
                stat("guess", format!("{}/{}", self.history.len(), MAX_GUESSES)),
                stat("seed", self.seed),
            ])
            .hints(vec![
                hint("1-6", "set colour"),
                hint(ui.pick("←→", "a/d"), "move peg"),
                hint("enter", "submit"),
                hint("x", "clear row"),
                hint("q", "quit"),
            ]);
        chrome = match self.phase {
            Phase::Guessing => chrome,
            Phase::Won => chrome.status("CRACKED", Token::Success),
            Phase::Lost => chrome.status("CODE HELD", Token::Hazard),
        };
        let content = chrome.render(frame, area, &ui);

        let stage = widgets::center(content, stage_w, stage_h);
        self.render_sheet(
            frame,
            Rect {
                width: SHEET_W,
                ..stage
            },
            &ui,
        );
        render_legend(
            frame,
            Rect {
                x: stage.x + SHEET_W + 1,
                width: LEGEND_W,
                ..stage
            },
            &ui,
        );

        match self.phase {
            Phase::Won => Overlay::new("Cracked", Token::Success)
                .line(
                    format!("Code broken in {} guesses", self.history.len()),
                    ui.bold(Token::Accent),
                )
                .line("", ui.fg(Token::Text))
                .line("R for a new code  ·  Q to quit", ui.fg(Token::TextMuted))
                .render(frame, content, &ui),
            Phase::Lost => Overlay::new("Code Held", Token::Hazard)
                .line("Out of guesses. The code was", ui.fg(Token::TextMuted))
                .raw(Line::from(
                    self.secret
                        .iter()
                        .map(|c| peg(*c, &ui, false))
                        .collect::<Vec<_>>(),
                ))
                .line("", ui.fg(Token::Text))
                .line("R for a new code  ·  Q to quit", ui.fg(Token::TextMuted))
                .render(frame, content, &ui),
            Phase::Guessing => {}
        }
    }
}

/// Guess sheet: row number, four pegs, then the black/white feedback.
const SHEET_W: u16 = 4 + (PEGS as u16) * 3 + 2 + (PEGS as u16) * 2;
/// Width of the colour legend column.
const LEGEND_W: u16 = 16;

impl Mastermind {
    /// The guess sheet, oldest at the top, with the working row highlighted.
    fn render_sheet(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let block = panel(ui, "guesses");
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let mut lines: Vec<Line<'_>> = Vec::with_capacity(MAX_GUESSES);
        for row in 0..MAX_GUESSES {
            let active = row == self.history.len() && self.phase == Phase::Guessing;
            let mut spans = vec![Span::styled(
                format!("{:>2} ", row + 1),
                ui.fg(if active {
                    Token::Accent
                } else {
                    Token::Disabled
                }),
            )];
            if let Some((guess, fb)) = self.history.get(row) {
                spans.extend(guess.iter().map(|c| peg(*c, ui, false)));
                spans.push(Span::raw("  "));
                for _ in 0..fb.black {
                    spans.push(Span::styled(ui.pick("● ", "# "), ui.bold(Token::Success)));
                }
                for _ in 0..fb.white {
                    spans.push(Span::styled(ui.pick("○ ", "o "), ui.bold(Token::Warning)));
                }
                for _ in 0..(PEGS as u8 - fb.black - fb.white) {
                    spans.push(Span::styled(ui.pick("· ", ". "), ui.fg(Token::Disabled)));
                }
            } else if active {
                spans.extend(
                    self.pending
                        .iter()
                        .enumerate()
                        .map(|(i, c)| peg(*c, ui, i == self.cursor)),
                );
            } else {
                spans.extend(
                    (0..PEGS).map(|_| Span::styled(ui.pick(" · ", " . "), ui.fg(Token::Disabled))),
                );
            }
            lines.push(Line::from(spans));
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

/// Legend for the six colours plus a reminder of what the feedback pegs
/// mean — the rule people forget most often.
fn render_legend(frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
    let block = panel(ui, "key");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line<'_>> = (1..=COLORS)
        .map(|c| {
            Line::from(vec![
                peg(c, ui, false),
                Span::styled(format!(" press {c}"), ui.fg(Token::TextMuted)),
            ])
        })
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled(ui.pick("● ", "# "), ui.bold(Token::Success)),
        Span::styled("right spot", ui.fg(Token::TextMuted)),
    ]));
    lines.push(Line::from(vec![
        Span::styled(ui.pick("○ ", "o "), ui.bold(Token::Warning)),
        Span::styled("right colour", ui.fg(Token::TextMuted)),
    ]));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// One coloured peg. `cursor` marks the slot the next keypress will fill.
fn peg<'a>(c: u8, ui: &Ui<'_>, cursor: bool) -> Span<'a> {
    if c == 0 {
        return Span::styled(
            if cursor {
                ui.pick(" ▁ ", " _ ")
            } else {
                ui.pick(" · ", " . ")
            }
            .to_string(),
            Style::default()
                .fg(ui.color(if cursor {
                    Token::Accent
                } else {
                    Token::Disabled
                }))
                .bg(ui.color(if cursor {
                    Token::Surface
                } else {
                    Token::Background
                })),
        );
    }
    let mut style = Style::default()
        .fg(ui.color(Token::Background))
        .bg(ui.color(color_token(c)))
        .add_modifier(Modifier::BOLD);
    if cursor {
        style = style.add_modifier(Modifier::UNDERLINED);
    }
    Span::styled(format!(" {c} "), style)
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
