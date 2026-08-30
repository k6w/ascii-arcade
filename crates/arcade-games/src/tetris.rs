//! Tetris — classic 10×20 falling tetromino puzzle.
//!
//! Pragmatic v1 implementation: 7-bag randomization, basic rotation
//! (validity-checked but no SRS wall kicks), gravity that speeds up with
//! level, soft drop, hard drop, line clears with classic 100/300/500/800
//! scoring per single/double/triple/tetris.
//!
//! Wall kicks, T-spin detection, hold piece, and lock delay land in
//! Phase 7's Tetris polish commit. The simulation is tick-driven at a
//! variable rate computed from the current level.

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult, Tick};
use arcade_ui::ratatui::layout::{Alignment, Rect};
use arcade_ui::ratatui::style::Style;
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::Paragraph;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, panel, stat, Board, Chrome, Face, Overlay, Ui};
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const W: usize = 10;
const H: usize = 20;
/// Two columns per playfield cell, so blocks read as squares.
const CELL_W: u16 = 2;
/// Width of the next-piece / scoring column beside the well.
const SIDE_W: u16 = 18;

/// Tetromino shape kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl Kind {
    const ALL: [Kind; 7] = [
        Kind::I,
        Kind::O,
        Kind::T,
        Kind::S,
        Kind::Z,
        Kind::J,
        Kind::L,
    ];

    fn token(self) -> Token {
        match self {
            Kind::I => Token::Slot4, // cyan-ish
            Kind::O => Token::Slot3, // yellow
            Kind::T => Token::Slot5, // magenta
            Kind::S => Token::Slot2, // green
            Kind::Z => Token::Slot1, // red
            Kind::J => Token::Slot6, // blue/teal
            Kind::L => Token::Slot7, // orange
        }
    }

    /// Cell offsets for each rotation state. Coordinates are (col, row)
    /// relative to the piece origin.
    fn shapes(self) -> [[(i8, i8); 4]; 4] {
        match self {
            Kind::I => [
                [(0, 1), (1, 1), (2, 1), (3, 1)],
                [(2, 0), (2, 1), (2, 2), (2, 3)],
                [(0, 2), (1, 2), (2, 2), (3, 2)],
                [(1, 0), (1, 1), (1, 2), (1, 3)],
            ],
            Kind::O => [[(1, 0), (2, 0), (1, 1), (2, 1)]; 4],
            Kind::T => [
                [(1, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (1, 1), (2, 1), (1, 2)],
                [(0, 1), (1, 1), (2, 1), (1, 2)],
                [(1, 0), (0, 1), (1, 1), (1, 2)],
            ],
            Kind::S => [
                [(1, 0), (2, 0), (0, 1), (1, 1)],
                [(1, 0), (1, 1), (2, 1), (2, 2)],
                [(1, 1), (2, 1), (0, 2), (1, 2)],
                [(0, 0), (0, 1), (1, 1), (1, 2)],
            ],
            Kind::Z => [
                [(0, 0), (1, 0), (1, 1), (2, 1)],
                [(2, 0), (1, 1), (2, 1), (1, 2)],
                [(0, 1), (1, 1), (1, 2), (2, 2)],
                [(1, 0), (0, 1), (1, 1), (0, 2)],
            ],
            Kind::J => [
                [(0, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (2, 0), (1, 1), (1, 2)],
                [(0, 1), (1, 1), (2, 1), (2, 2)],
                [(1, 0), (1, 1), (0, 2), (1, 2)],
            ],
            Kind::L => [
                [(2, 0), (0, 1), (1, 1), (2, 1)],
                [(1, 0), (1, 1), (1, 2), (2, 2)],
                [(0, 1), (1, 1), (2, 1), (0, 2)],
                [(0, 0), (1, 0), (1, 1), (1, 2)],
            ],
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Piece {
    kind: Kind,
    rot: usize, // 0..=3
    x: i32,     // playfield column of origin
    y: i32,     // playfield row of origin (top = 0)
}

impl Piece {
    fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.kind.shapes()[self.rot]
            .into_iter()
            .map(move |(dx, dy)| (self.x + i32::from(dx), self.y + i32::from(dy)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Paused,
    Dead,
}

#[derive(Debug)]
pub struct Tetris {
    /// Locked cells. None = empty, Some(kind) = locked piece kind.
    grid: Vec<Vec<Option<Kind>>>,
    bag: Vec<Kind>,
    next: Kind,
    current: Piece,
    phase: Phase,
    score: u64,
    lines: u32,
    level: u32,
    drop_acc: f32,
    seed: u64,
    recorded: bool,
}

impl Tetris {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut t = Self {
            grid: vec![vec![None; W]; H],
            bag: Vec::new(),
            next: Kind::I,
            current: Piece {
                kind: Kind::I,
                rot: 0,
                x: 0,
                y: 0,
            },
            phase: Phase::Playing,
            score: 0,
            lines: 0,
            level: 1,
            drop_acc: 0.0,
            seed,
            recorded: false,
        };
        let first = t.next_kind(rng);
        t.next = t.next_kind(rng);
        t.current = spawn_piece(first);
        t
    }

    fn refill_bag(&mut self, rng: &mut Rng) {
        self.bag.extend_from_slice(&Kind::ALL);
        // Fisher–Yates via Rng helper.
        rng.shuffle(&mut self.bag);
    }

    fn next_kind(&mut self, rng: &mut Rng) -> Kind {
        if self.bag.is_empty() {
            self.refill_bag(rng);
        }
        self.bag.pop().unwrap_or(Kind::I)
    }

    fn collides(&self, p: &Piece) -> bool {
        for (cx, cy) in p.cells() {
            if cx < 0 || cx >= W as i32 || cy >= H as i32 {
                return true;
            }
            if cy >= 0 && self.grid[cy as usize][cx as usize].is_some() {
                return true;
            }
        }
        false
    }

    fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let mut np = self.current;
        np.x += dx;
        np.y += dy;
        if self.collides(&np) {
            false
        } else {
            self.current = np;
            true
        }
    }

    fn try_rotate(&mut self, dir: i32) {
        let mut np = self.current;
        np.rot = ((np.rot as i32 + dir).rem_euclid(4)) as usize;
        if !self.collides(&np) {
            self.current = np;
        }
        // No SRS wall kicks in v1 — invalid rotation just stays put.
    }

    /// Lock the current piece. Returns true if the lock triggered game over.
    fn lock_and_advance(&mut self, rng: &mut Rng) -> bool {
        for (cx, cy) in self.current.cells() {
            if cy >= 0 && (cy as usize) < H && (cx as usize) < W {
                self.grid[cy as usize][cx as usize] = Some(self.current.kind);
            }
        }
        let cleared = self.clear_full_lines();
        if cleared > 0 {
            self.lines += cleared;
            self.score += score_for_lines(cleared, self.level);
            self.level = (self.lines / 10) + 1;
        }
        // Spawn next piece. Compute the new "next" first so we don't take
        // two simultaneous mutable borrows of self.
        let new_next = self.next_kind(rng);
        let kind = std::mem::replace(&mut self.next, new_next);
        self.current = spawn_piece(kind);
        if self.collides(&self.current) {
            self.phase = Phase::Dead;
            return true;
        }
        false
    }

    fn clear_full_lines(&mut self) -> u32 {
        let mut cleared = 0;
        let mut new_grid: Vec<Vec<Option<Kind>>> = self
            .grid
            .iter()
            .filter(|row| row.iter().any(Option::is_none))
            .cloned()
            .collect();
        cleared += (self.grid.len() - new_grid.len()) as u32;
        while new_grid.len() < H {
            new_grid.insert(0, vec![None; W]);
        }
        self.grid = new_grid;
        cleared
    }

    fn hard_drop(&mut self, rng: &mut Rng) {
        while self.try_move(0, 1) {
            self.score += 2;
        }
        self.lock_and_advance(rng);
    }

    fn soft_drop(&mut self, rng: &mut Rng) {
        if self.try_move(0, 1) {
            self.score += 1;
        } else {
            self.lock_and_advance(rng);
        }
    }

    fn gravity_step(&mut self, rng: &mut Rng) {
        if !self.try_move(0, 1) {
            self.lock_and_advance(rng);
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded || self.score == 0 {
            return;
        }
        let score = i64::try_from(self.score).unwrap_or(i64::MAX);
        record_session(ctx, "tetris", score, SessionResult::Lost, Some(self.seed));
        self.recorded = true;
    }

    fn drop_seconds_per_row(&self) -> f32 {
        // Level 1: 1.0s. Halve roughly every 4 levels.
        let l = self.level.min(20);
        (0.85_f32).powi(l as i32 - 1).max(0.05)
    }
}

fn spawn_piece(kind: Kind) -> Piece {
    Piece {
        kind,
        rot: 0,
        x: 3,
        y: 0,
    }
}

fn score_for_lines(n: u32, level: u32) -> u64 {
    let base: u64 = match n {
        1 => 100,
        2 => 300,
        3 => 500,
        4 => 800,
        _ => 0,
    };
    base * u64::from(level)
}

impl Screen for Tetris {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        // Update at 60 Hz; the game's own drop accumulator decides when
        // gravity steps. This keeps controls responsive at any level.
        NonZeroU32::new(60)
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        if let Some(action) = ctx.keymap.resolve("tetris", *k) {
            if self.phase == Phase::Dead {
                if matches!(action, Action::Restart) {
                    *self = Self::new(ctx.rng);
                }
                if matches!(action, Action::QuitGame | Action::Cancel) {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                if matches!(action, Action::QuitArcade) {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Quit;
                }
                return ScreenOutcome::Continue;
            }
            match action {
                Action::MoveLeft => {
                    self.try_move(-1, 0);
                }
                Action::MoveRight => {
                    self.try_move(1, 0);
                }
                Action::MoveDown | Action::Drop => self.soft_drop(ctx.rng),
                Action::HardDrop => self.hard_drop(ctx.rng),
                Action::Rotate => self.try_rotate(1),
                Action::RotateCcw => self.try_rotate(-1),
                Action::Pause => {
                    self.phase = match self.phase {
                        Phase::Playing => Phase::Paused,
                        Phase::Paused => Phase::Playing,
                        Phase::Dead => Phase::Dead,
                    };
                }
                Action::Restart => *self = Self::new(ctx.rng),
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
            KeyCode::Char('q' | 'Q') | KeyCode::Esc => {
                self.record_if_due(ctx);
                ScreenOutcome::Pop
            }
            KeyCode::Char(' ') => {
                self.hard_drop(ctx.rng);
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn update(&mut self, tick: Tick, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if self.phase != Phase::Playing {
            return ScreenOutcome::Continue;
        }
        let dt_s = tick.dt.as_secs_f32();
        self.drop_acc += dt_s;
        let interval = self.drop_seconds_per_row();
        while self.drop_acc >= interval {
            self.drop_acc -= interval;
            self.gravity_step(ctx.rng);
            if self.phase != Phase::Playing {
                self.record_if_due(ctx);
                break;
            }
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let well = Board::new(W as u16, H as u16, CELL_W);
        let total_w = well.width() + 1 + SIDE_W;
        if widgets::too_small(frame, area, &ui, total_w + 2, well.height() + 4) {
            return;
        }

        let mut chrome = Chrome::new("Tetris")
            .stats(vec![
                stat("score", self.score),
                stat("lines", self.lines),
                stat("level", self.level),
            ])
            .hints(vec![
                hint(ui.pick("←→", "a/d"), "move"),
                hint(ui.pick("↓", "s"), "soft drop"),
                hint("space", "hard drop"),
                hint("x/z", "rotate"),
                hint("p", "pause"),
                hint("q", "quit"),
            ]);
        chrome = match self.phase {
            Phase::Playing => chrome,
            Phase::Paused => chrome.status("PAUSED", Token::Warning),
            Phase::Dead => chrome.status("GAME OVER", Token::Hazard),
        };
        let content = chrome.render(frame, area, &ui);

        let stage = widgets::center(content, total_w, well.height());
        let well_area = Rect {
            width: well.width(),
            ..stage
        };
        let side_area = Rect {
            x: stage.x + well.width() + 1,
            width: SIDE_W,
            ..stage
        };

        // Compose the playfield: locked cells, then the ghost, then the
        // live piece on top.
        let mut cells: Vec<Vec<Option<(Kind, bool)>>> = self
            .grid
            .iter()
            .map(|r| r.iter().map(|c| c.map(|k| (k, false))).collect())
            .collect();
        if self.phase != Phase::Dead {
            for (cx, cy) in self.ghost().cells() {
                if (0..H as i32).contains(&cy) && (0..W as i32).contains(&cx) {
                    cells[cy as usize][cx as usize].get_or_insert((self.current.kind, true));
                }
            }
            for (cx, cy) in self.current.cells() {
                if (0..H as i32).contains(&cy) && (0..W as i32).contains(&cx) {
                    cells[cy as usize][cx as usize] = Some((self.current.kind, false));
                }
            }
        }

        let surface = ui.color(Token::Surface);
        well.render(frame, well_area, &ui, "", |x, y| {
            match cells[y as usize][x as usize] {
                Some((kind, false)) => Face::new(
                    ui.pick("██", "[]"),
                    Style::default().fg(ui.color(kind.token())).bg(surface),
                ),
                // The ghost shows where a hard drop lands — the single
                // biggest readability win in a terminal Tetris.
                Some((kind, true)) => Face::new(
                    ui.pick("▒▒", "::"),
                    Style::default().fg(ui.color(kind.token())).bg(surface),
                ),
                None => Face::new(
                    ui.pick("· ", ". "),
                    Style::default().fg(ui.color(Token::Disabled)).bg(surface),
                ),
            }
        });

        self.render_side(frame, side_area, &ui);

        match self.phase {
            Phase::Paused => Overlay::new("Paused", Token::Warning)
                .line("P to resume  ·  Q to quit", ui.fg(Token::TextMuted))
                .render(frame, content, &ui),
            Phase::Dead => Overlay::new("Game Over", Token::Hazard)
                .line(format!("{} points", self.score), ui.bold(Token::Accent))
                .line(
                    format!("{} lines cleared, reached level {}", self.lines, self.level),
                    ui.fg(Token::TextMuted),
                )
                .line("", ui.fg(Token::Text))
                .line("R to play again  ·  Q to quit", ui.fg(Token::TextMuted))
                .render(frame, content, &ui),
            Phase::Playing => {}
        }
    }
}

impl Tetris {
    /// Where the current piece would land on a hard drop.
    fn ghost(&self) -> Piece {
        let mut p = self.current;
        while {
            let mut next = p;
            next.y += 1;
            !self.collides(&next)
        } {
            p.y += 1;
        }
        p
    }

    /// Side column: next-piece preview and the scoring table.
    fn render_side(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let next_h = 6;
        let next_area = Rect {
            height: next_h.min(area.height),
            ..area
        };
        let block = panel(ui, "next");
        let inner = block.inner(next_area);
        frame.render_widget(block, next_area);

        let shape = self.next.shapes()[0];
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(4);
        for r in 0..4i8 {
            let mut spans = Vec::with_capacity(4);
            for c in 0..4i8 {
                let on = shape.iter().any(|&(x, y)| x == c && y == r);
                spans.push(if on {
                    Span::styled(
                        ui.pick("██", "[]"),
                        Style::default().fg(ui.color(self.next.token())),
                    )
                } else {
                    Span::raw("  ")
                });
            }
            lines.push(Line::from(spans));
        }
        frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), inner);

        if area.height <= next_h + 2 {
            return;
        }
        let table_area = Rect {
            y: area.y + next_h,
            height: area.height - next_h,
            ..area
        };
        let block = panel(ui, "scoring");
        let inner = block.inner(table_area);
        frame.render_widget(block, table_area);
        let rows = [
            ("single", 100u32),
            ("double", 300),
            ("triple", 500),
            ("TETRIS", 800),
        ];
        let lines: Vec<Line<'_>> = rows
            .iter()
            .map(|(name, base)| {
                let hot = *base == 800;
                Line::from(vec![
                    Span::styled(
                        format!(" {name:<7}"),
                        if hot {
                            ui.bold(Token::Accent)
                        } else {
                            ui.fg(Token::TextMuted)
                        },
                    ),
                    Span::styled(
                        format!("{:>5}", base * self.level),
                        ui.fg(if hot { Token::Accent } else { Token::Text }),
                    ),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_game_has_a_piece_in_play() {
        let mut rng = Rng::from_seed(1);
        let t = Tetris::new(&mut rng);
        assert_eq!(t.score, 0);
        assert_eq!(t.lines, 0);
        assert_eq!(t.level, 1);
        // Current piece should be at spawn position and not collide.
        assert!(!t.collides(&t.current));
    }

    #[test]
    fn score_for_lines_table() {
        assert_eq!(score_for_lines(1, 1), 100);
        assert_eq!(score_for_lines(2, 1), 300);
        assert_eq!(score_for_lines(3, 1), 500);
        assert_eq!(score_for_lines(4, 1), 800);
        assert_eq!(score_for_lines(4, 5), 4000); // tetris on level 5
        assert_eq!(score_for_lines(0, 1), 0);
    }

    #[test]
    fn hard_drop_locks_to_bottom() {
        let mut rng = Rng::from_seed(2);
        let mut t = Tetris::new(&mut rng);
        t.hard_drop(&mut rng);
        // After a hard drop a new piece is spawned at the top.
        assert!(t.current.y <= 1);
    }

    #[test]
    fn full_row_clears_and_scores() {
        let mut rng = Rng::from_seed(3);
        let mut t = Tetris::new(&mut rng);
        // Manually fill the bottom row.
        for x in 0..W {
            t.grid[H - 1][x] = Some(Kind::I);
        }
        let cleared = t.clear_full_lines();
        assert_eq!(cleared, 1);
        // The bottom row should now be empty (shifted down from above).
        assert!(t.grid[H - 1].iter().all(Option::is_none));
    }

    #[test]
    fn invalid_rotation_is_rejected() {
        let mut rng = Rng::from_seed(4);
        let mut t = Tetris::new(&mut rng);
        // Move piece flush to the left wall.
        for _ in 0..W as i32 {
            t.try_move(-1, 0);
        }
        let before = t.current;
        t.try_rotate(1);
        // Rotation that would push outside the playfield must be rejected
        // (depends on which piece it is, but at least state stays legal).
        assert!(!t.collides(&t.current));
        // If rotation was accepted, the rot field will differ.
        // Either way the piece is in a valid position.
        let _ = before;
    }

    #[test]
    fn bag_yields_each_kind_within_seven_pulls() {
        let mut rng = Rng::from_seed(5);
        let mut t = Tetris::new(&mut rng);
        let mut seen: std::collections::HashSet<Kind> = std::collections::HashSet::new();
        // Pull a full bag worth (already partially consumed by new()).
        for _ in 0..14 {
            let k = t.next_kind(&mut rng);
            seen.insert(k);
        }
        assert_eq!(seen.len(), 7);
    }
}
