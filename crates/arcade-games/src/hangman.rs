//! Hangman — guess the word before the gallows fills in.
//!
//! Picks a random word from a small embedded list and reveals letters as
//! the player types them. Six wrong guesses = loss. All correct letters
//! revealed = win. Type any A-Z to guess; Enter / Space restart on a
//! finished round; Q returns to the hub.

use std::collections::HashSet;
use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::Paragraph;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, stat_in, Chrome, Overlay, Ui};
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const MAX_WRONG: usize = 6;

/// Embedded word bank. Kept short and ASCII for the v1 lineup; a Phase 9
/// commit will swap this out for a curated 5000-word list.
const WORDS: &[&str] = &[
    "rust",
    "cargo",
    "tetris",
    "minesweeper",
    "snake",
    "arcade",
    "terminal",
    "keyboard",
    "compiler",
    "lifetime",
    "borrow",
    "iterator",
    "closure",
    "module",
    "trait",
    "struct",
    "enum",
    "macro",
    "panic",
    "thread",
    "channel",
    "sigil",
    "binary",
    "static",
    "render",
    "buffer",
    "kitten",
    "octopus",
    "voyage",
    "lantern",
    "cipher",
    "horizon",
    "trumpet",
    "puzzle",
    "gravity",
    "shadow",
    "verdant",
    "echo",
    "gambit",
    "harbor",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Won,
    Lost,
}

#[derive(Debug)]
pub struct Hangman {
    word: String,
    guessed: HashSet<char>,
    wrong: usize,
    phase: Phase,
    seed: u64,
    recorded: bool,
}

impl Hangman {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let word = (*rng.choose(WORDS).unwrap_or(&"rust")).to_string();
        Self {
            word,
            guessed: HashSet::new(),
            wrong: 0,
            phase: Phase::Playing,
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
                let bonus = i64::try_from((MAX_WRONG - self.wrong) * 20).unwrap_or(0);
                (SessionResult::Won, 100 + bonus)
            }
            Phase::Lost => (SessionResult::Lost, 0),
            Phase::Playing => return,
        };
        record_session(ctx, "hangman", score, result, Some(self.seed));
        self.recorded = true;
    }

    fn guess(&mut self, c: char) {
        if self.phase != Phase::Playing {
            return;
        }
        let c = c.to_ascii_lowercase();
        if !c.is_ascii_alphabetic() {
            return;
        }
        if !self.guessed.insert(c) {
            return; // already guessed
        }
        if !self.word.contains(c) {
            self.wrong += 1;
            if self.wrong >= MAX_WRONG {
                self.phase = Phase::Lost;
            }
        }
        if self.is_complete() {
            self.phase = Phase::Won;
        }
        // Note: caller invokes record_if_due after this from the screen
        // event handler when phase transitions out of Playing.
    }

    fn is_complete(&self) -> bool {
        self.word
            .chars()
            .all(|c| self.guessed.contains(&c.to_ascii_lowercase()))
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    /// One slot per letter of the secret: the character to show, and
    /// whether it is actually known (as opposed to a blank). The renderer
    /// colours known and unknown slots differently.
    fn word_slots(&self, reveal_all: bool) -> Vec<(char, bool)> {
        self.word
            .chars()
            .map(|c| {
                let known = reveal_all || self.guessed.contains(&c.to_ascii_lowercase());
                (if known { c.to_ascii_uppercase() } else { '_' }, known)
            })
            .collect()
    }

    /// The gallows as a fixed 7×11 character grid: the scaffold is always
    /// drawn, and one body part appears per wrong guess. Every row is
    /// exactly [`GALLOWS_W`] cells wide so centred rendering stays aligned —
    /// ragged rows are what made the old art look broken.
    ///
    /// Returns runs of `(text, is_body)` so the caller can paint the
    /// scaffold and the figure in different colours.
    fn gallows_rows(&self, ui: &Ui<'_>) -> Vec<Vec<(String, bool)>> {
        let w = usize::from(GALLOWS_W);
        let mut glyphs = vec![vec![' '; w]; usize::from(GALLOWS_H)];
        let mut body = vec![vec![false; w]; usize::from(GALLOWS_H)];

        let (beam_h, post, base, rope) = if ui.unicode() {
            ('─', '│', '═', '│')
        } else {
            ('-', '|', '=', '|')
        };
        // Scaffold: upright at column 2, beam across the top, rope hanging
        // from column 8, ground along the bottom row.
        glyphs[0][2] = if ui.unicode() { '┌' } else { '+' };
        for cell in glyphs[0].iter_mut().take(8).skip(3) {
            *cell = beam_h;
        }
        glyphs[0][8] = if ui.unicode() { '┐' } else { '+' };
        for row in glyphs.iter_mut().take(usize::from(GALLOWS_H) - 1).skip(1) {
            row[2] = post;
        }
        glyphs[1][8] = rope;
        let ground = usize::from(GALLOWS_H) - 1;
        for cell in &mut glyphs[ground] {
            *cell = base;
        }
        glyphs[ground][2] = if ui.unicode() { '╧' } else { '+' };

        // Body parts, in the order they are lost.
        let (head, torso, larm, rarm, lleg, rleg) = if ui.unicode() {
            ('O', '│', '╱', '╲', '╱', '╲')
        } else {
            ('O', '|', '/', '\\', '/', '\\')
        };
        let parts = [
            (1usize, 2usize, 8usize, head),
            (2, 3, 8, torso),
            (3, 3, 7, larm),
            (4, 3, 9, rarm),
            (5, 4, 7, lleg),
            (6, 4, 9, rleg),
        ];
        for (need, y, x, glyph) in parts {
            if self.wrong >= need {
                glyphs[y][x] = glyph;
                body[y][x] = true;
            }
        }

        // Collapse each row into runs of like-coloured characters.
        glyphs
            .iter()
            .zip(body.iter())
            .map(|(grow, brow)| {
                let mut runs: Vec<(String, bool)> = Vec::new();
                for (c, is_body) in grow.iter().zip(brow.iter()) {
                    match runs.last_mut() {
                        Some((text, flag)) if flag == is_body => text.push(*c),
                        _ => runs.push((c.to_string(), *is_body)),
                    }
                }
                runs
            })
            .collect()
    }
}

impl Screen for Hangman {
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
            KeyCode::Enter | KeyCode::Char(' ') if self.phase != Phase::Playing => {
                self.restart(ctx.rng);
                ScreenOutcome::Continue
            }
            KeyCode::Char(c) => {
                if matches!(c, 'q' | 'Q') && self.phase != Phase::Playing {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                if c.is_ascii_alphabetic() {
                    self.guess(c);
                    if self.phase != Phase::Playing {
                        self.record_if_due(ctx);
                    }
                }
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let stage_h = GALLOWS_H + 2 + 1 + 2 + 3;
        if widgets::too_small(frame, area, &ui, 44, stage_h + 4) {
            return;
        }

        let lives = MAX_WRONG - self.wrong.min(MAX_WRONG);
        let mut chrome = Chrome::new("Hangman")
            .stats(vec![
                stat_in(
                    "lives",
                    ui.pick("♥", "*")
                        .repeat(lives.max(1))
                        .chars()
                        .take(lives)
                        .collect::<String>(),
                    if lives <= 2 {
                        Token::Hazard
                    } else {
                        Token::Success
                    },
                ),
                stat_in(
                    "wrong",
                    format!("{}/{}", self.wrong, MAX_WRONG),
                    Token::Text,
                ),
            ])
            .hints(vec![
                hint("a-z", "guess"),
                hint("enter", "new word"),
                hint("q", "quit"),
            ]);
        chrome = match self.phase {
            Phase::Playing => chrome,
            Phase::Won => chrome.status("SAVED", Token::Success),
            Phase::Lost => chrome.status("HANGED", Token::Hazard),
        };
        let content = chrome.render(frame, area, &ui);
        let stage = widgets::center(content, content.width, stage_h);

        // Gallows.
        let rows: Vec<Line<'_>> = self
            .gallows_rows(&ui)
            .into_iter()
            .map(|row| {
                Line::from(
                    row.into_iter()
                        .map(|(text, body)| {
                            Span::styled(
                                text,
                                if body {
                                    ui.bold(Token::Hazard)
                                } else {
                                    ui.fg(Token::Border)
                                },
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        frame.render_widget(
            Paragraph::new(rows).alignment(Alignment::Center),
            Rect {
                height: GALLOWS_H,
                ..stage
            },
        );

        // The word, as spaced letter slots.
        let reveal = self.phase != Phase::Playing;
        let letters: Vec<Span<'_>> = self
            .word_slots(reveal)
            .into_iter()
            .map(|(c, known)| {
                Span::styled(
                    format!(" {c} "),
                    Style::default()
                        .fg(ui.color(match (known, self.phase) {
                            (false, _) => Token::Disabled,
                            (true, Phase::Lost) => Token::Hazard,
                            (true, Phase::Won) => Token::Success,
                            (true, Phase::Playing) => Token::Accent,
                        }))
                        .add_modifier(Modifier::BOLD),
                )
            })
            .collect();
        frame.render_widget(
            Paragraph::new(Line::from(letters)).alignment(Alignment::Center),
            Rect {
                y: stage.y + GALLOWS_H + 1,
                height: 1,
                ..stage
            },
        );

        // Alphabet, split into two rows so it stays readable on narrow
        // terminals and letters line up in a grid.
        let alpha_rows: Vec<Line<'_>> = ["abcdefghijklm", "nopqrstuvwxyz"]
            .iter()
            .map(|row| {
                Line::from(
                    row.chars()
                        .map(|c| {
                            let (fg, bg) = if !self.guessed.contains(&c) {
                                (Token::Text, Token::Surface)
                            } else if self.word.contains(c) {
                                (Token::Background, Token::Success)
                            } else {
                                (Token::Disabled, Token::Background)
                            };
                            Span::styled(
                                format!(" {} ", c.to_ascii_uppercase()),
                                Style::default()
                                    .fg(ui.color(fg))
                                    .bg(ui.color(bg))
                                    .add_modifier(Modifier::BOLD),
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        frame.render_widget(
            Paragraph::new(alpha_rows).alignment(Alignment::Center),
            Rect {
                y: stage.y + GALLOWS_H + 3,
                height: 2,
                ..stage
            },
        );

        match self.phase {
            Phase::Won => Overlay::new("Saved", Token::Success)
                .line(self.word.to_uppercase(), ui.bold(Token::Accent))
                .line(
                    format!("Guessed with {lives} lives to spare"),
                    ui.fg(Token::TextMuted),
                )
                .line("", ui.fg(Token::Text))
                .line(
                    "Enter for a new word  ·  Q to quit",
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui),
            Phase::Lost => Overlay::new("Hanged", Token::Hazard)
                .line("The word was", ui.fg(Token::TextMuted))
                .line(self.word.to_uppercase(), ui.bold(Token::Accent))
                .line("", ui.fg(Token::Text))
                .line(
                    "Enter for a new word  ·  Q to quit",
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui),
            Phase::Playing => {}
        }
    }
}

/// Gallows art size, in terminal cells.
const GALLOWS_H: u16 = 7;
const GALLOWS_W: u16 = 11;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_a_word_from_the_bank() {
        let mut rng = Rng::from_seed(1);
        let h = Hangman::new(&mut rng);
        assert!(WORDS.contains(&h.word.as_str()));
        assert_eq!(h.wrong, 0);
        assert_eq!(h.phase, Phase::Playing);
    }

    #[test]
    fn correct_guess_does_not_count_as_wrong() {
        let mut rng = Rng::from_seed(1);
        let mut h = Hangman::new(&mut rng);
        let c = h.word.chars().next().unwrap();
        h.guess(c);
        assert_eq!(h.wrong, 0);
        assert!(h.guessed.contains(&c.to_ascii_lowercase()));
    }

    #[test]
    fn six_wrong_guesses_loses() {
        let mut rng = Rng::from_seed(1);
        let mut h = Hangman::new(&mut rng);
        // Guess letters definitely not in the word ("rust" / etc — most
        // word entries are short; pick characters extremely unlikely
        // to appear).
        let attempts = ['x', 'q', 'z', 'j', 'k', 'v'];
        for c in attempts {
            if !h.word.contains(c) {
                h.guess(c);
            }
        }
        // Fall through: keep guessing until we hit MAX_WRONG.
        for c in 'a'..='z' {
            if h.phase != Phase::Playing {
                break;
            }
            if !h.word.contains(c) && !h.guessed.contains(&c) {
                h.guess(c);
            }
        }
        assert_eq!(h.phase, Phase::Lost);
    }

    #[test]
    fn revealing_all_letters_wins() {
        let mut rng = Rng::from_seed(7);
        let mut h = Hangman::new(&mut rng);
        for c in h.word.chars().collect::<Vec<_>>() {
            h.guess(c);
        }
        assert_eq!(h.phase, Phase::Won);
    }

    fn slots(h: &Hangman, reveal: bool) -> String {
        h.word_slots(reveal).iter().map(|(c, _)| *c).collect()
    }

    #[test]
    fn word_slots_hide_unguessed_letters() {
        let mut rng = Rng::from_seed(1);
        let mut h = Hangman::new(&mut rng);
        h.word = "rust".to_string();
        assert_eq!(slots(&h, false), "____");
        h.guess('r');
        assert_eq!(slots(&h, false), "R___");
        assert_eq!(slots(&h, true), "RUST");
        // The known flag drives the colouring, so it must track the guess.
        assert_eq!(
            h.word_slots(false)
                .iter()
                .map(|(_, k)| *k)
                .collect::<Vec<_>>(),
            vec![true, false, false, false]
        );
    }
}
