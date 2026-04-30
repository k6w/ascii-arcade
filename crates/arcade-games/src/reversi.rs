//! Reversi (Othello) — flip discs on an 8×8 grid until no legal moves remain.
//!
//! Player is Black, CPU is White. CPU uses a one-ply minimax with a
//! corner/edge weighted evaluation: corners score huge (worth 100×),
//! edges 5×, X-squares (diagonally adjacent to corners) -20× because
//! they often hand a corner away. Phase 7's polish commit will swap
//! in proper alpha-beta to depth ~5.

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult, Tick};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const N: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disc {
    Empty,
    Black,
    White,
}

impl Disc {
    fn opposite(self) -> Self {
        match self {
            Disc::Black => Disc::White,
            Disc::White => Disc::Black,
            Disc::Empty => Disc::Empty,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    PlayerTurn,
    CpuTurn,
    Done,
}

const DIRS: [(isize, isize); 8] = [
    (-1, -1), (-1, 0), (-1, 1),
    (0, -1),           (0, 1),
    (1, -1),  (1, 0),  (1, 1),
];

#[derive(Debug)]
pub struct Reversi {
    grid: [[Disc; N]; N],
    cx: usize,
    cy: usize,
    phase: Phase,
    cpu_delay: f32,
    seed: u64,
    recorded: bool,
}

impl Reversi {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut grid = [[Disc::Empty; N]; N];
        // Standard starting position:
        //   . W B .
        //   . B W .
        let m = N / 2;
        grid[m - 1][m - 1] = Disc::White;
        grid[m - 1][m] = Disc::Black;
        grid[m][m - 1] = Disc::Black;
        grid[m][m] = Disc::White;
        Self {
            grid,
            cx: m,
            cy: m,
            phase: Phase::PlayerTurn,
            cpu_delay: 0.0,
            seed,
            recorded: false,
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded || self.phase != Phase::Done {
            return;
        }
        let black = i64::from(Self::count(&self.grid, Disc::Black));
        let white = i64::from(Self::count(&self.grid, Disc::White));
        let result = if black > white {
            SessionResult::Won
        } else {
            SessionResult::Lost
        };
        record_session(ctx, "reversi", black, result, Some(self.seed));
        self.recorded = true;
    }

    /// Returns the list of opponent discs that would be flipped if `disc`
    /// were placed at (x, y). Empty list = illegal move.
    fn flips_for(grid: &[[Disc; N]; N], x: usize, y: usize, disc: Disc) -> Vec<(usize, usize)> {
        let mut flips: Vec<(usize, usize)> = Vec::new();
        if grid[y][x] != Disc::Empty {
            return flips;
        }
        let opp = disc.opposite();
        for (dx, dy) in DIRS {
            let mut run: Vec<(usize, usize)> = Vec::new();
            let mut nx = x as isize + dx;
            let mut ny = y as isize + dy;
            while nx >= 0 && ny >= 0 && (nx as usize) < N && (ny as usize) < N {
                let cell = grid[ny as usize][nx as usize];
                if cell == opp {
                    run.push((nx as usize, ny as usize));
                } else if cell == disc {
                    flips.extend(&run);
                    break;
                } else {
                    break;
                }
                nx += dx;
                ny += dy;
            }
        }
        flips
    }

    fn legal_moves(grid: &[[Disc; N]; N], disc: Disc) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for y in 0..N {
            for x in 0..N {
                if !Self::flips_for(grid, x, y, disc).is_empty() {
                    out.push((x, y));
                }
            }
        }
        out
    }

    fn place(grid: &mut [[Disc; N]; N], x: usize, y: usize, disc: Disc) -> bool {
        let flips = Self::flips_for(grid, x, y, disc);
        if flips.is_empty() {
            return false;
        }
        grid[y][x] = disc;
        for (fx, fy) in flips {
            grid[fy][fx] = disc;
        }
        true
    }

    fn count(grid: &[[Disc; N]; N], disc: Disc) -> u32 {
        let mut c = 0;
        for row in grid {
            for cell in row {
                if *cell == disc {
                    c += 1;
                }
            }
        }
        c
    }

    /// Static-position evaluation. Higher = better for `disc`.
    fn evaluate(grid: &[[Disc; N]; N], disc: Disc) -> i32 {
        const WEIGHTS: [[i32; N]; N] = [
            [100, -20, 10,  5,  5, 10, -20, 100],
            [-20, -50, -2, -2, -2, -2, -50, -20],
            [ 10,  -2,  1,  1,  1,  1,  -2,  10],
            [  5,  -2,  1,  0,  0,  1,  -2,   5],
            [  5,  -2,  1,  0,  0,  1,  -2,   5],
            [ 10,  -2,  1,  1,  1,  1,  -2,  10],
            [-20, -50, -2, -2, -2, -2, -50, -20],
            [100, -20, 10,  5,  5, 10, -20, 100],
        ];
        let opp = disc.opposite();
        let mut score = 0;
        for y in 0..N {
            for x in 0..N {
                if grid[y][x] == disc {
                    score += WEIGHTS[y][x];
                } else if grid[y][x] == opp {
                    score -= WEIGHTS[y][x];
                }
            }
        }
        score
    }

    fn cpu_choose(grid: &[[Disc; N]; N]) -> Option<(usize, usize)> {
        let moves = Self::legal_moves(grid, Disc::White);
        let mut best: Option<((usize, usize), i32)> = None;
        for (x, y) in moves {
            let mut next = *grid;
            Self::place(&mut next, x, y, Disc::White);
            let score = Self::evaluate(&next, Disc::White);
            if best.is_none_or(|(_, s)| score > s) {
                best = Some(((x, y), score));
            }
        }
        best.map(|(m, _)| m)
    }

    /// Returns true if the next-turn check landed in Phase::Done.
    fn step_after_move_returning_done(&mut self) -> bool {
        self.step_after_move();
        self.phase == Phase::Done
    }

    fn step_after_move(&mut self) {
        // After any move, check turn-passing logic. If next player has
        // no legal moves, swap again. If neither player has legal moves,
        // game over.
        loop {
            let next_disc = match self.phase {
                Phase::PlayerTurn => Disc::Black,
                Phase::CpuTurn => Disc::White,
                Phase::Done => return,
            };
            if !Self::legal_moves(&self.grid, next_disc).is_empty() {
                return;
            }
            // Try the other player.
            let other = next_disc.opposite();
            if Self::legal_moves(&self.grid, other).is_empty() {
                self.phase = Phase::Done;
                return;
            }
            self.phase = match self.phase {
                Phase::PlayerTurn => Phase::CpuTurn,
                Phase::CpuTurn => Phase::PlayerTurn,
                Phase::Done => Phase::Done,
            };
        }
    }

    /// Returns true if the player's move ended the game.
    fn player_play(&mut self) -> bool {
        if self.phase != Phase::PlayerTurn {
            return false;
        }
        if Self::place(&mut self.grid, self.cx, self.cy, Disc::Black) {
            self.phase = Phase::CpuTurn;
            self.cpu_delay = 0.0;
            return self.step_after_move_returning_done();
        }
        false
    }

    /// Returns true if the CPU's move ended the game.
    fn cpu_play(&mut self) -> bool {
        if self.phase != Phase::CpuTurn {
            return false;
        }
        if let Some((x, y)) = Self::cpu_choose(&self.grid) {
            Self::place(&mut self.grid, x, y, Disc::White);
        }
        self.phase = Phase::PlayerTurn;
        self.step_after_move_returning_done()
    }

    fn move_cursor(&mut self, dx: isize, dy: isize) {
        let nx = (self.cx as isize + dx).clamp(0, (N - 1) as isize);
        let ny = (self.cy as isize + dy).clamp(0, (N - 1) as isize);
        self.cx = nx as usize;
        self.cy = ny as usize;
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }
}

impl Screen for Reversi {
    fn tick_hz(&self) -> Option<NonZeroU32> {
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
        if let Some(action) = ctx.keymap.resolve("reversi", *k) {
            match action {
                Action::MoveUp => self.move_cursor(0, -1),
                Action::MoveDown => self.move_cursor(0, 1),
                Action::MoveLeft => self.move_cursor(-1, 0),
                Action::MoveRight => self.move_cursor(1, 0),
                Action::Confirm => {
                    if self.player_play() {
                        self.record_if_due(ctx);
                    }
                }
                Action::Restart if self.phase == Phase::Done => self.restart(ctx.rng),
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
            KeyCode::Char('r' | 'R') if self.phase == Phase::Done => {
                self.restart(ctx.rng);
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn update(&mut self, tick: Tick, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if self.phase == Phase::CpuTurn {
            self.cpu_delay += tick.dt.as_secs_f32();
            if self.cpu_delay >= 0.5 && self.cpu_play() {
                self.record_if_due(ctx);
            }
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);

        let black = Self::count(&self.grid, Disc::Black);
        let white = Self::count(&self.grid, Disc::White);
        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Reversi ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("  you=⬤  cpu=○  {black}-{white}  seed {}", self.seed)),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([Constraint::Min(N as u16 + 2), Constraint::Length(2)])
            .split(inner);
        let board_area = chunks[0];
        let hud_area = chunks[1];

        let legal = if self.phase == Phase::PlayerTurn {
            Self::legal_moves(&self.grid, Disc::Black)
        } else {
            Vec::new()
        };

        let mut lines: Vec<Line<'_>> = Vec::with_capacity(N);
        for y in 0..N {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(N);
            for x in 0..N {
                let is_cursor = x == self.cx && y == self.cy && self.phase == Phase::PlayerTurn;
                let is_legal = legal.iter().any(|&(lx, ly)| lx == x && ly == y);
                let (label, fg_token) = match self.grid[y][x] {
                    Disc::Empty => {
                        if is_legal {
                            (" + ", Token::Success)
                        } else {
                            (" · ", Token::TextMuted)
                        }
                    }
                    Disc::Black => (" ⬤ ", Token::Slot1),
                    Disc::White => (" ○ ", Token::Slot4),
                };
                let mut style = Style::default()
                    .fg(theme.color(fg_token, tier))
                    .bg(theme.color(Token::Surface, tier))
                    .add_modifier(Modifier::BOLD);
                if is_cursor {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                spans.push(Span::styled(label.to_string(), style));
            }
            lines.push(Line::from(spans));
        }
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            board_area,
        );

        let hud_text = match self.phase {
            Phase::PlayerTurn => {
                "[ arrows / WASD / hjkl move  ·  Enter / Space play  ·  Q quit ]".to_string()
            }
            Phase::CpuTurn => "[ CPU is thinking… ]".to_string(),
            Phase::Done => match black.cmp(&white) {
                std::cmp::Ordering::Greater => {
                    format!("[ YOU WIN  {black}-{white}  ·  R new game  ·  Q quit ]")
                }
                std::cmp::Ordering::Less => {
                    format!("[ CPU WINS  {white}-{black}  ·  R new game  ·  Q quit ]")
                }
                std::cmp::Ordering::Equal => {
                    "[ DRAW  ·  R new game  ·  Q quit ]".to_string()
                }
            },
        };
        let hud_color = match self.phase {
            Phase::Done if black > white => theme.color(Token::Success, tier),
            Phase::Done if white > black => theme.color(Token::Hazard, tier),
            Phase::Done => theme.color(Token::Warning, tier),
            _ => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            hud_area,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> [[Disc; N]; N] {
        let mut rng = Rng::from_seed(1);
        Reversi::new(&mut rng).grid
    }

    #[test]
    fn fresh_board_has_four_starter_discs() {
        let g = fresh();
        let m = N / 2;
        assert_eq!(g[m - 1][m - 1], Disc::White);
        assert_eq!(g[m - 1][m], Disc::Black);
        assert_eq!(g[m][m - 1], Disc::Black);
        assert_eq!(g[m][m], Disc::White);
    }

    #[test]
    fn black_has_four_legal_opening_moves() {
        let g = fresh();
        let moves = Reversi::legal_moves(&g, Disc::Black);
        assert_eq!(moves.len(), 4);
    }

    #[test]
    fn placing_flips_the_sandwiched_disc() {
        let mut g = fresh();
        // Black plays (3, 2) — flips (3, 3) White.
        let ok = Reversi::place(&mut g, 3, 2, Disc::Black);
        assert!(ok);
        assert_eq!(g[2][3], Disc::Black);
        assert_eq!(g[3][3], Disc::Black); // flipped
    }

    #[test]
    fn illegal_move_is_rejected() {
        let mut g = fresh();
        // (0, 0) — empty, far from any disc, no flips possible.
        let ok = Reversi::place(&mut g, 0, 0, Disc::Black);
        assert!(!ok);
        assert_eq!(g[0][0], Disc::Empty);
    }

    #[test]
    fn count_starts_at_2_2() {
        let g = fresh();
        assert_eq!(Reversi::count(&g, Disc::Black), 2);
        assert_eq!(Reversi::count(&g, Disc::White), 2);
    }
}
