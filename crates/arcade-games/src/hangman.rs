//! Hangman — guess the word before the gallows fills in.
//!
//! Picks a random word from a small embedded list and reveals letters as
//! the player types them. Six wrong guesses = loss. All correct letters
//! revealed = win. Type any A-Z to guess; Enter / Space restart on a
//! finished round; Q returns to the hub.

use std::collections::HashSet;
use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const MAX_WRONG: usize = 6;

/// Embedded word bank. Kept short and ASCII for the v1 lineup; a Phase 9
/// commit will swap this out for a curated 5000-word list.
const WORDS: &[&str] = &[
    "rust", "cargo", "tetris", "minesweeper", "snake", "arcade", "terminal",
    "keyboard", "compiler", "lifetime", "borrow", "iterator", "closure",
    "module", "trait", "struct", "enum", "macro", "panic", "thread",
    "channel", "sigil", "binary", "static", "render", "buffer", "kitten",
    "octopus", "voyage", "lantern", "cipher", "horizon", "trumpet",
    "puzzle", "gravity", "shadow", "verdant", "echo", "gambit", "harbor",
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
        self.word.chars().all(|c| self.guessed.contains(&c.to_ascii_lowercase()))
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    /// Display string for the secret word — letter or underscore per char.
    fn display(&self, reveal_all: bool) -> String {
        let mut out = String::with_capacity(self.word.len() * 2);
        let chars: Vec<char> = self.word.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            let shown = if reveal_all || self.guessed.contains(&c.to_ascii_lowercase()) {
                c.to_ascii_uppercase()
            } else {
                '_'
            };
            out.push(shown);
            if i + 1 < chars.len() {
                out.push(' ');
            }
        }
        out
    }

    fn gallows_lines(&self) -> Vec<&'static str> {
        // Six steps; rendered as a static ASCII gallows.
        const FRAMES: [[&str; 6]; 7] = [
            ["       ", "       ", "       ", "       ", "       ", "═══════"],
            ["   │   ", "   │   ", "   │   ", "   │   ", "   │   ", "═══│═══"],
            ["   ┌───", "   │   ", "   │   ", "   │   ", "   │   ", "═══│═══"],
            ["   ┌───", "   │  O", "   │   ", "   │   ", "   │   ", "═══│═══"],
            ["   ┌───", "   │  O", "   │  │", "   │   ", "   │   ", "═══│═══"],
            ["   ┌───", "   │  O", "   │ /│", "   │   ", "   │   ", "═══│═══"],
            ["   ┌───", "   │  O", "   │ /│\\", "   │ / \\", "   │   ", "═══│═══"],
        ];
        FRAMES[self.wrong.min(MAX_WRONG)].to_vec()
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
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);

        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Hangman ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("  wrong {}/{}  seed {}", self.wrong, MAX_WRONG, self.seed)),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([
                Constraint::Length(8),                  // gallows
                Constraint::Length(3),                  // word
                Constraint::Min(3),                     // alphabet
                Constraint::Length(2),                  // hud
            ])
            .split(inner);

        // Gallows.
        let gallows: Vec<Line<'_>> = self
            .gallows_lines()
            .into_iter()
            .map(|s| {
                Line::from(Span::styled(
                    s.to_string(),
                    Style::default()
                        .fg(theme.color(Token::Hazard, tier))
                        .add_modifier(Modifier::BOLD),
                ))
            })
            .collect();
        frame.render_widget(
            Paragraph::new(gallows).alignment(Alignment::Center),
            chunks[0],
        );

        // Word display.
        let reveal = self.phase != Phase::Playing;
        let word_color = match self.phase {
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Lost => theme.color(Token::Hazard, tier),
            Phase::Playing => theme.color(Token::Text, tier),
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                self.display(reveal),
                Style::default().fg(word_color).add_modifier(Modifier::BOLD),
            )))
            .alignment(Alignment::Center),
            chunks[1],
        );

        // Alphabet — guessed letters dimmed/colored, others bright.
        let alpha: Vec<Span<'_>> = ('a'..='z')
            .map(|c| {
                if self.guessed.contains(&c) {
                    let in_word = self.word.contains(c);
                    let color = if in_word {
                        theme.color(Token::Success, tier)
                    } else {
                        theme.color(Token::Disabled, tier)
                    };
                    Span::styled(format!("{} ", c.to_ascii_uppercase()), Style::default().fg(color))
                } else {
                    Span::styled(
                        format!("{} ", c.to_ascii_uppercase()),
                        Style::default()
                            .fg(theme.color(Token::Text, tier))
                            .add_modifier(Modifier::BOLD),
                    )
                }
            })
            .collect();
        frame.render_widget(
            Paragraph::new(Line::from(alpha)).alignment(Alignment::Center),
            chunks[2],
        );

        let hud_text = match self.phase {
            Phase::Playing => "[ type a-z to guess  ·  Esc/Q to quit ]".to_string(),
            Phase::Won => "[ YOU WIN!  Enter/Space to play again  ·  Q to quit ]".to_string(),
            Phase::Lost => format!(
                "[ The word was '{}'  ·  Enter/Space new round  ·  Q quit ]",
                self.word.to_uppercase()
            ),
        };
        let hud_color = match self.phase {
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Lost => theme.color(Token::Hazard, tier),
            Phase::Playing => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            chunks[3],
        );
    }
}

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

    #[test]
    fn display_hides_unguessed_letters() {
        let mut rng = Rng::from_seed(1);
        let mut h = Hangman::new(&mut rng);
        h.word = "rust".to_string();
        let s = h.display(false);
        assert_eq!(s, "_ _ _ _");
        h.guess('r');
        assert_eq!(h.display(false), "R _ _ _");
        let revealed = h.display(true);
        assert_eq!(revealed, "R U S T");
    }
}
