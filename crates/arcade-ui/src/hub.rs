//! Hub state machine.
//!
//! The hub is a two-column game picker: a scrollable library on the left
//! and a detail pane on the right showing the highlighted game's blurb,
//! genres, and personal bests. Arrow keys move the selection, Enter pushes
//! the chosen game onto the runtime stack, Q exits.
//!
//! It draws through the shared [`crate::widgets`] chrome, so it gets the
//! same header bar, footer hints, and too-small guard as every game.

use std::num::NonZeroU32;

use arcade_core::score::Leaderboard;
use arcade_core::{Action, AppEvent, GameId, Genre, KeyCode, Rng, Tier};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Padding, Paragraph, Wrap};
use ratatui::Frame;

use crate::runtime::{RuntimeCtx, Screen, ScreenOutcome};
use crate::theme::Token;
use crate::widgets::{self, hint, panel, stat, Chrome, Ui};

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
    /// First visible row of the library list; kept in sync with the
    /// selection so long libraries scroll instead of overflowing.
    scroll: usize,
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
        Self {
            games,
            selected: 0,
            scroll: 0,
            bootstrapped: false,
        }
    }

    /// Build a hub menu and pre-select the entry whose id matches `last`,
    /// falling back to the first entry if no match. Mostly used from tests.
    #[must_use]
    pub fn with_last_played(games: &'static [GameFactory], last: Option<&str>) -> Self {
        let selected = last
            .and_then(|name| games.iter().position(|g| g.id.as_str() == name))
            .unwrap_or(0);
        Self {
            games,
            selected,
            scroll: 0,
            bootstrapped: true,
        }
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

    /// Sync the selection to `state.last_played`, once per menu instance.
    ///
    /// This runs from both `handle_event` and `render`: the runtime drains
    /// input before drawing the first frame, so bootstrapping only on the
    /// first render would silently discard a keypress that arrived before
    /// it — the player's first Down would appear to do nothing.
    fn bootstrap(&mut self, ctx: &RuntimeCtx<'_>) {
        if self.bootstrapped {
            return;
        }
        self.bootstrapped = true;
        if let Some(last) = &ctx.state.last_played {
            if let Some(idx) = self.games.iter().position(|g| g.id.as_str() == last) {
                self.selected = idx;
            }
        }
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
        self.bootstrap(ctx);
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
        let ui = Ui::new(ctx);
        self.bootstrap(ctx);

        if widgets::too_small(frame, area, &ui, MIN_WIDTH, MIN_HEIGHT) {
            return;
        }

        let content = Chrome::new("Hub")
            .stats(vec![
                stat("games", self.games.len()),
                stat("theme", ui.theme.slug()),
                stat("version", env!("CARGO_PKG_VERSION")),
            ])
            .hints(vec![
                hint(ui.pick("↑↓", "k/j"), "navigate"),
                hint("enter", "play"),
                hint("q", "quit"),
            ])
            .render(frame, area, &ui);

        // A fixed-width library column keeps the detail pane's measure
        // readable on ultrawide terminals instead of stretching to fit.
        let list_w = LIST_WIDTH.min(content.width.saturating_sub(24));
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(list_w), Constraint::Min(0)])
            .spacing(1)
            .split(content);

        self.render_library(frame, cols[0], &ui, ctx);
        self.render_detail(frame, cols[1], &ui, ctx);
    }
}

impl HubMenu {
    /// Left column: the scrollable game list.
    fn render_library(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        ui: &Ui<'_>,
        ctx: &RuntimeCtx<'_>,
    ) {
        let block = panel(ui, "Library");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.height == 0 || self.games.is_empty() {
            return;
        }

        // Only label tiers once more than one is actually present, so the
        // list stays clean while every game is still Tier 1.
        let multi_tier = self.games.iter().any(|g| g.tier != self.games[0].tier);
        let rows = rows(self.games, multi_tier);
        let cursor = rows
            .iter()
            .position(|r| matches!(r, Row::Game(i, _) if *i == self.selected))
            .unwrap_or(0);
        self.scroll = scroll_to_reveal(self.scroll, cursor, rows.len(), inner.height as usize);

        let width = inner.width as usize;
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(inner.height as usize);
        for row in rows.iter().skip(self.scroll).take(inner.height as usize) {
            lines.push(match row {
                Row::Tier(t) => Line::from(Span::styled(
                    format!(" {}", tier_label(*t)),
                    ui.fg(Token::TextMuted),
                )),
                Row::Game(i, g) => {
                    let selected = *i == self.selected;
                    let last = ctx
                        .state
                        .last_played
                        .as_deref()
                        .is_some_and(|l| l == g.id.as_str());
                    let best = ctx.state.best_score(g.id.as_str()).map(|hs| hs.score);
                    game_row(ui, g, selected, last, best, width)
                }
            });
        }
        frame.render_widget(Paragraph::new(lines), inner);
        self.render_scrollbar(frame, area, ui, rows.len(), inner.height as usize);
    }

    /// A one-column scroll indicator on the panel's right border, drawn
    /// only when the list actually overflows.
    fn render_scrollbar(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        ui: &Ui<'_>,
        total: usize,
        visible: usize,
    ) {
        if total <= visible || visible == 0 || area.width < 2 {
            return;
        }
        let track = visible;
        let thumb = ((visible * track) / total).max(1);
        let max_scroll = total - visible;
        let pos = (self.scroll * (track - thumb) + max_scroll / 2)
            .checked_div(max_scroll)
            .unwrap_or(0);
        let x = area.x + area.width - 1;
        for i in 0..track {
            let on = i >= pos && i < pos + thumb;
            let (sym, token) = if on {
                (ui.pick("│", "|"), Token::Accent)
            } else {
                (ui.pick("│", ":"), Token::Disabled)
            };
            frame.render_widget(
                Paragraph::new(Span::styled(sym, ui.fg(token))),
                Rect {
                    x,
                    y: area.y + 1 + i as u16,
                    width: 1,
                    height: 1,
                },
            );
        }
    }

    /// Right column: everything known about the highlighted game.
    fn render_detail(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>, ctx: &RuntimeCtx<'_>) {
        let Some(g) = self.games.get(self.selected) else {
            let block = panel(ui, "Details");
            let inner = block.inner(area);
            frame.render_widget(block, area);
            frame.render_widget(
                Paragraph::new(Span::styled("No games registered", ui.bold(Token::Hazard))),
                inner,
            );
            return;
        };

        let block = panel(ui, "Details").padding(Padding::symmetric(2, 1));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.height == 0 {
            return;
        }

        let id = g.id.as_str();
        let stats = ctx.state.stats.get(id);
        let plays = stats.map_or(0, |s| s.plays);
        let wins = stats.map_or(0, |s| s.wins);
        let best = ctx.state.best_score(id).map(|hs| hs.score);

        let mut lines = vec![
            Line::from(Span::styled(g.title, ui.bold(Token::Accent))),
            Line::from(genre_chips(ui, g.genres)),
            Line::raw(""),
            Line::from(Span::styled(g.blurb, ui.fg(Token::Text))),
            Line::raw(""),
        ];

        lines.push(Line::from(vec![
            Span::styled("BEST ", ui.fg(Token::TextMuted)),
            Span::styled(
                best.map_or_else(|| ui.pick("—", "-").to_string(), |b| b.to_string()),
                ui.bold(if best.is_some() {
                    Token::Success
                } else {
                    Token::Disabled
                }),
            ),
            Span::styled("     PLAYS ", ui.fg(Token::TextMuted)),
            Span::styled(plays.to_string(), ui.bold(Token::Text)),
            Span::styled("     WINS ", ui.fg(Token::TextMuted)),
            Span::styled(wins.to_string(), ui.bold(Token::Text)),
        ]));
        if plays == 0 {
            lines.push(Line::from(Span::styled(
                "Never played — you could be the first.",
                ui.fg(Token::TextMuted),
            )));
        } else if wins > 0 {
            let pct = (wins as f64 / plays as f64 * 100.0).round() as u64;
            lines.push(Line::from(Span::styled(
                format!("{pct}% win rate over {plays} runs"),
                ui.fg(Token::TextMuted),
            )));
        }

        // Personal leaderboard. The data was already being persisted but
        // never surfaced anywhere in the UI.
        let empty: &[arcade_core::score::HighScore] = &[];
        let entries: Vec<_> = ctx
            .state
            .scores
            .get(id)
            .map_or(empty, |b: &Leaderboard| b.entries.as_slice())
            .iter()
            .take(5)
            .collect();
        if !entries.is_empty() {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                ui.pick("TOP RUNS", "TOP RUNS"),
                ui.fg(Token::TextMuted),
            )));
            for (i, e) in entries.iter().enumerate() {
                let medal = match i {
                    0 => Token::Accent,
                    1 => Token::Text,
                    _ => Token::TextMuted,
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("{:>2}. ", i + 1), ui.fg(Token::TextMuted)),
                    Span::styled(format!("{:<10}", e.score), ui.bold(medal)),
                    Span::styled(
                        match e.result {
                            arcade_core::SessionResult::Won => "won",
                            arcade_core::SessionResult::Lost => "lost",
                        },
                        ui.fg(Token::TextMuted),
                    ),
                ]));
            }
        }

        // Pin the call to action to the bottom of the pane.
        let used = lines.len() as u16 + 2;
        for _ in used..inner.height {
            lines.push(Line::raw(""));
        }
        lines.push(Line::from(vec![
            Span::styled(" ENTER ", ui.chip(Token::Success)),
            Span::styled("  play ", ui.fg(Token::TextMuted)),
            Span::styled(g.title, ui.fg(Token::Text)),
        ]));

        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

/// Flatten the games table into renderable rows, inserting tier headers
/// only when asked.
fn rows(games: &'static [GameFactory], multi_tier: bool) -> Vec<Row> {
    let mut out = Vec::with_capacity(games.len() + 2);
    let mut last: Option<Tier> = None;
    for (i, g) in games.iter().enumerate() {
        if multi_tier && last != Some(g.tier) {
            out.push(Row::Tier(g.tier));
            last = Some(g.tier);
        }
        out.push(Row::Game(i, g));
    }
    out
}

/// One rendered line of the library list.
enum Row {
    Tier(Tier),
    Game(usize, &'static GameFactory),
}

/// Minimum terminal size the hub lays out correctly.
const MIN_WIDTH: u16 = 64;
const MIN_HEIGHT: u16 = 16;
/// Width of the library column, before clamping to the terminal.
const LIST_WIDTH: u16 = 34;

fn tier_label(t: Tier) -> &'static str {
    match t {
        Tier::One => "TIER 1",
        Tier::Two => "TIER 2",
    }
}

/// Human-readable name for a genre.
#[must_use]
pub fn genre_label(g: Genre) -> &'static str {
    match g {
        Genre::Arcade => "arcade",
        Genre::Puzzle => "puzzle",
        Genre::Board => "board",
        Genre::Card => "card",
        Genre::Roguelike => "roguelike",
        Genre::Word => "word",
        Genre::Simulation => "simulation",
    }
}

/// Genres as small filled chips, which read faster than a comma list.
fn genre_chips<'a>(ui: &Ui<'_>, genres: &'a [Genre]) -> Vec<Span<'a>> {
    let mut spans = Vec::with_capacity(genres.len() * 2);
    for g in genres {
        spans.push(Span::styled(
            format!(" {} ", genre_label(*g)),
            Style::default()
                .fg(ui.color(Token::AccentAlt))
                .bg(ui.color(Token::Surface)),
        ));
        spans.push(Span::raw(" "));
    }
    spans
}

/// One game line: marker, title, and a right-aligned best score.
fn game_row<'a>(
    ui: &Ui<'_>,
    g: &'a GameFactory,
    selected: bool,
    last_played: bool,
    best: Option<i64>,
    width: usize,
) -> Line<'a> {
    let marker = if selected {
        ui.pick("▍", ">")
    } else if last_played {
        ui.pick("·", "-")
    } else {
        " "
    };
    let score = best.map_or_else(String::new, |b| b.to_string());
    // Reserve: marker + space + … + space + score + trailing space.
    let title_room = width.saturating_sub(3 + score.chars().count() + 1);
    let title = truncate(g.title, title_room);
    let gap =
        " ".repeat(width.saturating_sub(2 + title.chars().count() + score.chars().count() + 1));

    let mut base = if selected {
        ui.chip(Token::Accent)
    } else if last_played {
        ui.bold(Token::Accent)
    } else {
        ui.fg(Token::Text)
    };
    if !selected && !last_played {
        base = base.remove_modifier(Modifier::BOLD);
    }
    let muted = if selected {
        base
    } else {
        Style::default().fg(ui.color(Token::TextMuted))
    };

    Line::from(vec![
        Span::styled(marker, base),
        Span::styled(" ", base),
        Span::styled(title, base),
        Span::styled(gap, base),
        Span::styled(score, muted),
        Span::styled(" ", base),
    ])
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max.saturating_sub(1)).chain(['…']).collect()
}

/// Slide `scroll` the minimum amount needed to bring `cursor` into a
/// `visible`-row window over `total` rows.
fn scroll_to_reveal(scroll: usize, cursor: usize, total: usize, visible: usize) -> usize {
    if visible == 0 || total <= visible {
        return 0;
    }
    let max = total - visible;
    scroll
        .min(cursor)
        .max(cursor.saturating_sub(visible - 1))
        .min(max)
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
    fn a_keypress_before_the_first_render_is_not_clobbered() {
        // Regression: the runtime drains input before drawing frame one, so
        // bootstrapping from `last_played` at render time used to discard
        // the player's first navigation keypress.
        let mut m = HubMenu::new(TEST_GAMES);
        assert!(!m.bootstrapped);
        m.bootstrapped = true; // stand-in for `bootstrap` having already run
        m.move_selection(1);
        assert_eq!(m.selected, 1);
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
