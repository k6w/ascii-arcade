//! Hub state machine.
//!
//! For v1 the hub is a single-screen game picker — list games by tier,
//! arrow keys move the selection, Enter pushes the chosen game onto the
//! runtime stack, Q exits. Settings / theme picker / scores screens
//! land later in Phase 4.

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, GameId, Genre, KeyCode, Rng, Tier};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

use crate::runtime::{RuntimeCtx, Screen, ScreenOutcome};
use crate::theme::Token;

/// Static description of a playable game. The `create` field is a thin
/// constructor that takes the runtime's RNG and returns a boxed Screen
/// — the same trait the runtime drives.
#[derive(Clone, Copy)]
pub struct GameFactory {
    pub id: GameId,
    pub title: &'static str,
    pub blurb: &'static str,
    pub tier: Tier,
    pub genres: &'static [Genre],
    pub create: fn(&mut Rng) -> Box<dyn Screen>,
}

impl std::fmt::Debug for GameFactory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameFactory")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("tier", &self.tier)
            .field("genres", &self.genres)
            .finish_non_exhaustive() // create is a fn pointer; not interesting
    }
}

/// Top-level hub menu. Lists every registered game grouped by tier with
/// arrow-key selection.
#[derive(Debug)]
pub struct HubMenu {
    games: &'static [GameFactory],
    selected: usize,
    /// Set on first render; consults state.last_played to preselect.
    /// We can't do this in `new` because `State` isn't available there.
    bootstrapped: bool,
}

impl HubMenu {
    /// Build a hub menu over the given static games table. `selected`
    /// defaults to the first entry; the first render auto-syncs to
    /// `state.last_played` so the player resumes on the most-recent game.
    #[must_use]
    pub fn new(games: &'static [GameFactory]) -> Self {
        Self { games, selected: 0, bootstrapped: false }
    }

    /// Build a hub menu and pre-select the entry whose id matches `last`,
    /// falling back to the first entry if no match. Mostly used from tests.
    #[must_use]
    pub fn with_last_played(games: &'static [GameFactory], last: Option<&str>) -> Self {
        let selected = last
            .and_then(|name| games.iter().position(|g| g.id.as_str() == name))
            .unwrap_or(0);
        Self { games, selected, bootstrapped: true }
    }

    fn move_selection(&mut self, delta: isize) {
        if self.games.is_empty() {
            return;
        }
        let len = self.games.len() as isize;
        let mut i = self.selected as isize + delta;
        i = ((i % len) + len) % len;
        self.selected = i as usize;
    }

    fn launch_selected(&self, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if let Some(game) = self.games.get(self.selected) {
            let screen = (game.create)(ctx.rng);
            ScreenOutcome::Push(screen)
        } else {
            ScreenOutcome::Continue
        }
    }
}

impl Screen for HubMenu {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        None // event-driven; no fixed step needed
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        if let Some(action) = ctx.keymap.resolve("hub", *k) {
            match action {
                Action::MoveUp => self.move_selection(-1),
                Action::MoveDown => self.move_selection(1),
                Action::Confirm => return self.launch_selected(ctx),
                Action::QuitGame | Action::QuitArcade | Action::Cancel => {
                    return ScreenOutcome::Pop;
                }
                _ => {}
            }
            return ScreenOutcome::Continue;
        }
        // Fallback for keys not in the keymap.
        match k.code {
            KeyCode::Char('q' | 'Q') | KeyCode::Esc => ScreenOutcome::Pop,
            _ => ScreenOutcome::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);

        // First render: pre-select the player's most-recent game so they
        // resume where they left off across sessions.
        if !self.bootstrapped {
            if let Some(last) = &ctx.state.last_played {
                if let Some(idx) = self.games.iter().position(|g| g.id.as_str() == last) {
                    self.selected = idx;
                }
            }
            self.bootstrapped = true;
        }

        // Outer chrome.
        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    "  ASCII Arcade  ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "  v{}   theme: {}",
                    env!("CARGO_PKG_VERSION"),
                    theme.name
                )),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        // Split: list on the left, details on the right.
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(inner);
        let list_area = cols[0];
        let detail_area = cols[1];

        // Left pane — game list grouped by tier.
        let mut list_lines: Vec<Line<'_>> = Vec::with_capacity(self.games.len() + 4);
        list_lines.push(Line::from(Span::styled(
            "  Games",
            Style::default()
                .fg(theme.color(Token::Accent, tier))
                .add_modifier(Modifier::BOLD),
        )));
        list_lines.push(Line::raw(""));

        let mut last_tier: Option<Tier> = None;
        for (i, g) in self.games.iter().enumerate() {
            if last_tier != Some(g.tier) {
                let label = match g.tier {
                    Tier::One => "  Tier 1",
                    Tier::Two => "  Tier 2",
                };
                list_lines.push(Line::from(Span::styled(
                    label,
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                )));
                last_tier = Some(g.tier);
            }
            let is_selected = i == self.selected;
            let is_last_played = ctx
                .state
                .last_played
                .as_deref()
                .is_some_and(|l| l == g.id.as_str());
            let marker = if is_selected { " ▶ " } else { "   " };
            let style = if is_selected {
                Style::default()
                    .fg(theme.color(Token::Background, tier))
                    .bg(theme.color(Token::Accent, tier))
                    .add_modifier(Modifier::BOLD)
            } else if is_last_played {
                Style::default()
                    .fg(theme.color(Token::Accent, tier))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.color(Token::Text, tier))
            };
            // Best score badge after the title, dimmed.
            let best = ctx
                .state
                .best_score(g.id.as_str())
                .map(|hs| format!("  best {}", hs.score));
            let mut spans = vec![
                Span::raw(marker),
                Span::styled(g.title.to_string(), style),
            ];
            if let Some(b) = best {
                spans.push(Span::styled(
                    b,
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                ));
            }
            list_lines.push(Line::from(spans));
        }

        let list = Paragraph::new(list_lines)
            .alignment(Alignment::Left)
            .wrap(Wrap { trim: false });
        frame.render_widget(list, list_area);

        // Right pane — selected game details.
        let detail_lines: Vec<Line<'_>> = if let Some(g) = self.games.get(self.selected) {
            let genre_str = g
                .genres
                .iter()
                .map(|gn| match gn {
                    Genre::Arcade => "arcade",
                    Genre::Puzzle => "puzzle",
                    Genre::Board => "board",
                    Genre::Card => "card",
                    Genre::Roguelike => "roguelike",
                    Genre::Word => "word",
                    Genre::Simulation => "simulation",
                })
                .collect::<Vec<_>>()
                .join(", ");
            // Stats block from State.
            let id = g.id.as_str();
            let stats = ctx.state.stats.get(id);
            let leaderboard = ctx.state.scores.get(id);
            let plays = stats.map_or(0, |s| s.plays);
            let wins = stats.map_or(0, |s| s.wins);
            let best = leaderboard
                .and_then(arcade_core::Leaderboard::best)
                .map(|hs| hs.score);

            let mut lines = vec![
                Line::raw(""),
                Line::from(Span::styled(
                    format!("  {}", g.title),
                    Style::default()
                        .fg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    format!("  id: {}   tier: {:?}   genres: {}", g.id, g.tier, genre_str),
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    format!("  {}", g.blurb),
                    Style::default().fg(theme.color(Token::Text, tier)),
                )),
                Line::raw(""),
            ];
            if plays > 0 {
                let best_str = best.map_or_else(|| "—".to_string(), |s| s.to_string());
                lines.push(Line::from(Span::styled(
                    format!("  best {best_str}   plays {plays}   wins {wins}"),
                    Style::default().fg(theme.color(Token::Info, tier)),
                )));
            } else {
                lines.push(Line::from(Span::styled(
                    "  Never played yet — go on, you can be the first.",
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                )));
            }
            lines.extend([
                Line::raw(""),
                Line::raw(""),
                Line::from(Span::styled(
                    "  Press Enter / Space to play",
                    Style::default().fg(theme.color(Token::Success, tier)),
                )),
                Line::from(Span::styled(
                    "  ↑/↓ or k/j or w/s to navigate",
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                )),
                Line::from(Span::styled(
                    "  Q or Esc to quit the arcade",
                    Style::default().fg(theme.color(Token::TextMuted, tier)),
                )),
            ]);
            lines
        } else {
            vec![Line::from(Span::styled(
                "  No games registered",
                Style::default().fg(theme.color(Token::Hazard, tier)),
            ))]
        };
        let details = Paragraph::new(detail_lines)
            .alignment(Alignment::Left)
            .wrap(Wrap { trim: false });
        frame.render_widget(details, detail_area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_create(_rng: &mut Rng) -> Box<dyn Screen> {
        // Placeholder screen for tests.
        struct Empty;
        impl Screen for Empty {
            fn handle_event(&mut self, _: &AppEvent, _: &mut RuntimeCtx<'_>) -> ScreenOutcome {
                ScreenOutcome::Pop
            }
            fn render(&mut self, _: &mut Frame<'_>, _: Rect, _: &mut RuntimeCtx<'_>) {}
        }
        Box::new(Empty)
    }

    static TEST_GAMES: &[GameFactory] = &[
        GameFactory {
            id: GameId("a"),
            title: "Alpha",
            blurb: "first",
            tier: Tier::One,
            genres: &[Genre::Arcade],
            create: dummy_create,
        },
        GameFactory {
            id: GameId("b"),
            title: "Bravo",
            blurb: "second",
            tier: Tier::One,
            genres: &[Genre::Puzzle],
            create: dummy_create,
        },
        GameFactory {
            id: GameId("c"),
            title: "Charlie",
            blurb: "third",
            tier: Tier::Two,
            genres: &[Genre::Board],
            create: dummy_create,
        },
    ];

    #[test]
    fn fresh_menu_selects_first() {
        let m = HubMenu::new(TEST_GAMES);
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn last_played_preselect_matches_id() {
        let m = HubMenu::with_last_played(TEST_GAMES, Some("b"));
        assert_eq!(m.selected, 1);

        let m = HubMenu::with_last_played(TEST_GAMES, Some("nonexistent"));
        assert_eq!(m.selected, 0);

        let m = HubMenu::with_last_played(TEST_GAMES, None);
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn move_selection_wraps() {
        let mut m = HubMenu::new(TEST_GAMES);
        m.move_selection(-1);
        assert_eq!(m.selected, 2); // wraps to last
        m.move_selection(1);
        assert_eq!(m.selected, 0); // wraps back
        m.move_selection(2);
        assert_eq!(m.selected, 2);
    }

    #[test]
    fn move_selection_on_empty_is_safe() {
        static EMPTY: &[GameFactory] = &[];
        let mut m = HubMenu::new(EMPTY);
        m.move_selection(-1);
        m.move_selection(1);
        assert_eq!(m.selected, 0);
    }
}
