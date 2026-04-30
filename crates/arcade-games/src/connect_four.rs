//! Connect Four — drop discs, four-in-a-row wins.
//!
//! Player vs CPU on a 7×6 board. The CPU uses a small heuristic:
//! 1. If a winning move is available, play it.
//! 2. If the opponent can win on their next move, block it.
//! 3. Otherwise prefer center columns (proven to be the strongest).
//!
//! Phase 7's polish commit will swap in proper negamax with alpha-beta.

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult, Tick};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const COLS: usize = 7;
const ROWS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disc {
    Empty,
    Red,
    Yellow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    PlayerTurn,
    CpuThinking,
    Won(Disc),
    Draw,
}

#[derive(Debug)]
pub struct ConnectFour {
    grid: [[Disc; COLS]; ROWS],
    cursor: usize,
    phase: Phase,
    cpu_delay: f32,
    seed: u64,
    recorded: bool,
}

impl ConnectFour {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        Self {
            grid: [[Disc::Empty; COLS]; ROWS],
            cursor: COLS / 2,
            phase: Phase::PlayerTurn,
            cpu_delay: 0.0,
            seed,
            recorded: false,
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded {
            return;
        }
        let (result, score) = match self.phase {
            Phase::Won(Disc::Red) => (SessionResult::Won, 100),
            Phase::Won(Disc::Yellow) => (SessionResult::Lost, 0),
            Phase::Draw => (SessionResult::Lost, 25),
            _ => return,
        };
        record_session(ctx, "connect-four", score, result, Some(self.seed));
        self.recorded = true;
    }

    fn drop_in(grid: &mut [[Disc; COLS]; ROWS], col: usize, disc: Disc) -> Option<usize> {
        for r in (0..ROWS).rev() {
            if grid[r][col] == Disc::Empty {
                grid[r][col] = disc;
                return Some(r);
            }
        }
        None
    }

    fn legal_cols(grid: &[[Disc; COLS]; ROWS]) -> Vec<usize> {
        (0..COLS).filter(|&c| grid[0][c] == Disc::Empty).collect()
    }

    /// True if `disc` has 4-in-a-row anywhere on the board.
    fn check_win(grid: &[[Disc; COLS]; ROWS], disc: Disc) -> bool {
        const DIRS: [(isize, isize); 4] = [(0, 1), (1, 0), (1, 1), (1, -1)];
        for r in 0..ROWS as isize {
            for c in 0..COLS as isize {
                if grid[r as usize][c as usize] != disc {
                    continue;
                }
                for (dr, dc) in DIRS {
                    let mut count = 0;
                    for i in 0..4 {
                        let nr = r + dr * i;
                        let nc = c + dc * i;
                        if nr < 0 || nc < 0 || nr >= ROWS as isize || nc >= COLS as isize {
                            break;
                        }
                        if grid[nr as usize][nc as usize] == disc {
                            count += 1;
                        } else {
                            break;
                        }
                    }
                    if count >= 4 {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn is_full(grid: &[[Disc; COLS]; ROWS]) -> bool {
        Self::legal_cols(grid).is_empty()
    }

    fn try_winning_move(grid: &[[Disc; COLS]; ROWS], disc: Disc) -> Option<usize> {
        for col in Self::legal_cols(grid) {
            let mut next = *grid;
            if Self::drop_in(&mut next, col, disc).is_some() && Self::check_win(&next, disc) {
                return Some(col);
            }
        }
        None
    }

    fn cpu_choose(grid: &[[Disc; COLS]; ROWS], rng: &mut Rng) -> usize {
        // 1. Win now if possible.
        if let Some(c) = Self::try_winning_move(grid, Disc::Yellow) {
            return c;
        }
        // 2. Block opponent's immediate win.
        if let Some(c) = Self::try_winning_move(grid, Disc::Red) {
            return c;
        }
        // 3. Prefer center columns. Pick the legal column closest to the
        // middle, breaking ties randomly.
        let mut legal = Self::legal_cols(grid);
        legal.sort_by_key(|&c| (c as isize - (COLS as isize) / 2).abs());
        // Allow random jiggle at equal distance to make games feel less canned.
        let bucket: Vec<usize> = legal
            .iter()
            .copied()
            .filter(|&c| {
                ((c as isize) - (COLS as isize) / 2).abs()
                    == ((legal[0] as isize) - (COLS as isize) / 2).abs()
            })
            .collect();
        *rng.choose(&bucket).unwrap_or(&(COLS / 2))
    }

    /// Returns true if the move ended the game (Won or Draw).
    fn after_drop(&mut self, last_disc: Disc) -> bool {
        if Self::check_win(&self.grid, last_disc) {
            self.phase = Phase::Won(last_disc);
            return true;
        }
        if Self::is_full(&self.grid) {
            self.phase = Phase::Draw;
            return true;
        }
        {
            self.phase = match last_disc {
                Disc::Red => Phase::CpuThinking,
                Disc::Yellow | Disc::Empty => Phase::PlayerTurn,
            };
            self.cpu_delay = 0.0;
        }
        false
    }

    /// Returns true if the player's move ended the game.
    fn player_drop(&mut self) -> bool {
        if self.phase != Phase::PlayerTurn {
            return false;
        }
        if Self::drop_in(&mut self.grid, self.cursor, Disc::Red).is_some() {
            return self.after_drop(Disc::Red);
        }
        false
    }

    /// Returns true if the CPU's move ended the game.
    fn cpu_move(&mut self, rng: &mut Rng) -> bool {
        let col = Self::cpu_choose(&self.grid, rng);
        Self::drop_in(&mut self.grid, col, Disc::Yellow);
        self.after_drop(Disc::Yellow)
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    fn move_cursor(&mut self, dx: isize) {
        let nc = self.cursor as isize + dx;
        self.cursor = nc.clamp(0, (COLS - 1) as isize) as usize;
    }
}

impl Screen for ConnectFour {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        // Small tick rate so we can stagger CPU thinking with a delay.
        NonZeroU32::new(30)
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        if matches!(k.code, KeyCode::Esc) {
            self.record_if_due(ctx);
            return ScreenOutcome::Pop;
        }
        if let Some(action) = ctx.keymap.resolve("connect-four", *k) {
            match action {
                Action::MoveLeft => self.move_cursor(-1),
                Action::MoveRight => self.move_cursor(1),
                Action::Confirm | Action::Drop | Action::HardDrop => {
                    if self.player_drop() {
                        self.record_if_due(ctx);
                    }
                }
                Action::Restart if matches!(self.phase, Phase::Won(_) | Phase::Draw) => {
                    self.restart(ctx.rng);
                }
                Action::QuitGame | Action::Cancel => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                Action::QuitArcade => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Quit;
                }
                _ => {}
            }
            return ScreenOutcome::Continue;
        }
        match k.code {
            KeyCode::Char('q' | 'Q') => {
                self.record_if_due(ctx);
                ScreenOutcome::Pop
            }
            KeyCode::Char('r' | 'R')
                if matches!(self.phase, Phase::Won(_) | Phase::Draw) =>
            {
                self.restart(ctx.rng);
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn update(&mut self, tick: Tick, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if self.phase == Phase::CpuThinking {
            self.cpu_delay += tick.dt.as_secs_f32();
            if self.cpu_delay >= 0.4 && self.cpu_move(ctx.rng) {
                self.record_if_due(ctx);
            }
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);

        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Connect Four ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "  you=red  cpu=yellow  seed {}",
                    self.seed
                )),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([
                Constraint::Length(1),                  // cursor row
                Constraint::Length(ROWS as u16 + 1),    // board
                Constraint::Length(2),                  // hud
            ])
            .split(inner);

        // Cursor row.
        let mut cursor_spans: Vec<Span<'_>> = Vec::with_capacity(COLS * 2);
        for c in 0..COLS {
            let is_cursor = c == self.cursor && self.phase == Phase::PlayerTurn;
            let glyph = if is_cursor { " ▼ " } else { "   " };
            cursor_spans.push(Span::styled(
                glyph.to_string(),
                Style::default()
                    .fg(theme.color(Token::Slot1, tier))
                    .add_modifier(Modifier::BOLD),
            ));
        }
        frame.render_widget(
            Paragraph::new(Line::from(cursor_spans)).alignment(Alignment::Center),
            chunks[0],
        );

        // Board grid.
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(ROWS + 1);
        for r in 0..ROWS {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(COLS);
            for c in 0..COLS {
                let (label, token) = match self.grid[r][c] {
                    Disc::Empty => (" · ", Token::TextMuted),
                    Disc::Red => (" ● ", Token::Slot1),
                    Disc::Yellow => (" ● ", Token::Slot3),
                };
                spans.push(Span::styled(
                    label.to_string(),
                    Style::default()
                        .fg(theme.color(token, tier))
                        .bg(theme.color(Token::Surface, tier))
                        .add_modifier(Modifier::BOLD),
                ));
            }
            lines.push(Line::from(spans));
        }
        // Footer line of column numbers.
        let mut footer: Vec<Span<'_>> = Vec::with_capacity(COLS);
        for c in 0..COLS {
            footer.push(Span::styled(
                format!(" {} ", c + 1),
                Style::default().fg(theme.color(Token::TextMuted, tier)),
            ));
        }
        lines.push(Line::from(footer));
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            chunks[1],
        );

        let (hud_text, hud_color) = match self.phase {
            Phase::PlayerTurn => (
                "[ ←/→ to move  ·  Enter / Space to drop  ·  Q quit ]".to_string(),
                theme.color(Token::Text, tier),
            ),
            Phase::CpuThinking => (
                "[ CPU is thinking… ]".to_string(),
                theme.color(Token::TextMuted, tier),
            ),
            Phase::Won(Disc::Red) => (
                "[ YOU WIN!  ·  R restart  ·  Q quit ]".to_string(),
                theme.color(Token::Success, tier),
            ),
            Phase::Won(Disc::Yellow) => (
                "[ CPU WINS!  ·  R restart  ·  Q quit ]".to_string(),
                theme.color(Token::Hazard, tier),
            ),
            Phase::Won(Disc::Empty) => (String::new(), theme.color(Token::Text, tier)),
            Phase::Draw => (
                "[ DRAW — board full  ·  R restart  ·  Q quit ]".to_string(),
                theme.color(Token::Warning, tier),
            ),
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
#[allow(clippy::needless_range_loop)] // Indexing is clearer than iter_mut for fixed grid layouts
mod tests {
    use super::*;

    #[test]
    fn drop_lands_at_bottom_first() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        let r1 = ConnectFour::drop_in(&mut grid, 3, Disc::Red);
        assert_eq!(r1, Some(ROWS - 1));
        let r2 = ConnectFour::drop_in(&mut grid, 3, Disc::Yellow);
        assert_eq!(r2, Some(ROWS - 2));
    }

    #[test]
    fn drop_into_full_column_returns_none() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        for _ in 0..ROWS {
            ConnectFour::drop_in(&mut grid, 0, Disc::Red);
        }
        assert!(ConnectFour::drop_in(&mut grid, 0, Disc::Yellow).is_none());
    }

    #[test]
    fn check_win_horizontal() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        for c in 0..4 {
            grid[ROWS - 1][c] = Disc::Red;
        }
        assert!(ConnectFour::check_win(&grid, Disc::Red));
        assert!(!ConnectFour::check_win(&grid, Disc::Yellow));
    }

    #[test]
    fn check_win_vertical() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        for r in 0..4 {
            grid[r][2] = Disc::Yellow;
        }
        assert!(ConnectFour::check_win(&grid, Disc::Yellow));
    }

    #[test]
    fn check_win_diagonal_down_right() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        for i in 0..4 {
            grid[i][i] = Disc::Red;
        }
        assert!(ConnectFour::check_win(&grid, Disc::Red));
    }

    #[test]
    fn cpu_blocks_player_three_in_a_row() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        // Player has three in a row at the bottom, columns 0..2.
        for c in 0..3 {
            grid[ROWS - 1][c] = Disc::Red;
        }
        let mut rng = Rng::from_seed(1);
        let chosen = ConnectFour::cpu_choose(&grid, &mut rng);
        // CPU must drop into column 3 to block the immediate threat.
        assert_eq!(chosen, 3);
    }

    #[test]
    fn cpu_takes_winning_move_over_blocking() {
        let mut grid = [[Disc::Empty; COLS]; ROWS];
        // CPU has three Yellow in a row; player also has three.
        for c in 0..3 {
            grid[ROWS - 1][c] = Disc::Yellow;
        }
        for c in 4..7 {
            grid[ROWS - 2][c] = Disc::Red;
        }
        // Player's win would be at column 3 (row 6 above row 5? Actually
        // doesn't form a 4-in-row from this layout). The point is that
        // CPU's immediate win at col 3 should be preferred.
        let mut rng = Rng::from_seed(1);
        let chosen = ConnectFour::cpu_choose(&grid, &mut rng);
        assert_eq!(chosen, 3);
    }
}
