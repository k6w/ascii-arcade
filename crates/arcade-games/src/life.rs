//! Conway's Game of Life — cellular automaton on a finite torus.
//!
//! Edit mode: arrow keys move the cursor, Space toggles a cell, 1/2/3
//! load presets (glider, R-pentomino, gosper-glider-gun-ish blob),
//! C clears, X randomizes ~30%. Press P to start/stop the simulation.
//! While running, generations advance at 8 Hz; +/- adjust speed.

use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, Tick};
use arcade_ui::ratatui::layout::Rect;
use arcade_ui::ratatui::style::Style;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, stat, stat_in, Board, Chrome, Face, Ui};
use arcade_ui::{RuntimeCtx, Screen, ScreenOutcome};

const W: usize = 64;
const H: usize = 24;

#[derive(Debug)]
pub struct Life {
    cells: Vec<bool>, // row-major W*H
    cx: usize,
    cy: usize,
    running: bool,
    generation: u64,
    /// Step interval in seconds. 1.0/8.0 by default; clamped on bumps.
    step_secs: f32,
    acc: f32,
    seed: u64,
}

impl Life {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut g = Self {
            cells: vec![false; W * H],
            cx: W / 2,
            cy: H / 2,
            running: false,
            generation: 0,
            step_secs: 1.0 / 8.0,
            acc: 0.0,
            seed,
        };
        g.load_glider();
        g
    }

    fn idx(x: usize, y: usize) -> usize {
        y * W + x
    }

    fn alive(&self, x: usize, y: usize) -> bool {
        self.cells[Self::idx(x, y)]
    }

    fn set(&mut self, x: usize, y: usize, v: bool) {
        self.cells[Self::idx(x, y)] = v;
    }

    fn live_neighbors(&self, x: usize, y: usize) -> u8 {
        let mut count = 0;
        for dy in [-1i32, 0, 1] {
            for dx in [-1i32, 0, 1] {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = ((x as i32 + dx).rem_euclid(W as i32)) as usize;
                let ny = ((y as i32 + dy).rem_euclid(H as i32)) as usize;
                if self.alive(nx, ny) {
                    count += 1;
                }
            }
        }
        count
    }

    /// Advance one generation. Pure function over (cells, neighbors).
    fn step(&mut self) {
        let mut next = self.cells.clone();
        for y in 0..H {
            for x in 0..W {
                let n = self.live_neighbors(x, y);
                let live = self.alive(x, y);
                next[Self::idx(x, y)] = matches!((live, n), (true, 2) | (_, 3));
            }
        }
        self.cells = next;
        self.generation += 1;
    }

    fn clear(&mut self) {
        self.cells.fill(false);
        self.generation = 0;
    }

    fn randomize(&mut self, rng: &mut Rng) {
        self.clear();
        for v in &mut self.cells {
            *v = rng.chance(0.3);
        }
    }

    fn load_glider(&mut self) {
        self.clear();
        let cx = W / 2;
        let cy = H / 2;
        // Standard glider:
        //   . X .
        //   . . X
        //   X X X
        let pattern = [(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)];
        for (dx, dy) in pattern {
            self.set(cx + dx, cy + dy, true);
        }
    }

    fn load_r_pentomino(&mut self) {
        self.clear();
        let cx = W / 2;
        let cy = H / 2;
        let pattern = [(1, 0), (2, 0), (0, 1), (1, 1), (1, 2)];
        for (dx, dy) in pattern {
            self.set(cx + dx, cy + dy, true);
        }
    }

    fn load_blob(&mut self, rng: &mut Rng) {
        self.clear();
        for _ in 0..50 {
            let x = rng.range_usize(W / 4, 3 * W / 4);
            let y = rng.range_usize(H / 4, 3 * H / 4);
            self.set(x, y, true);
        }
    }

    fn move_cursor(&mut self, dx: isize, dy: isize) {
        self.cx = ((self.cx as isize + dx).rem_euclid(W as isize)) as usize;
        self.cy = ((self.cy as isize + dy).rem_euclid(H as isize)) as usize;
    }

    fn toggle_cursor(&mut self) {
        let v = !self.alive(self.cx, self.cy);
        self.set(self.cx, self.cy, v);
    }

    fn faster(&mut self) {
        self.step_secs = (self.step_secs * 0.75).max(0.02);
    }

    fn slower(&mut self) {
        self.step_secs = (self.step_secs * 1.33).min(2.0);
    }
}

impl Screen for Life {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        NonZeroU32::new(60)
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        match k.code {
            KeyCode::Esc => ScreenOutcome::Pop,
            KeyCode::Up => {
                self.move_cursor(0, -1);
                ScreenOutcome::Continue
            }
            KeyCode::Down => {
                self.move_cursor(0, 1);
                ScreenOutcome::Continue
            }
            KeyCode::Left => {
                self.move_cursor(-1, 0);
                ScreenOutcome::Continue
            }
            KeyCode::Right => {
                self.move_cursor(1, 0);
                ScreenOutcome::Continue
            }
            KeyCode::Char(c) => {
                match c.to_ascii_lowercase() {
                    ' ' => self.toggle_cursor(),
                    'p' => self.running = !self.running,
                    'q' => return ScreenOutcome::Pop,
                    'k' | 'w' => self.move_cursor(0, -1),
                    'j' | 's' => self.move_cursor(0, 1),
                    'h' | 'a' => self.move_cursor(-1, 0),
                    'l' | 'd' => self.move_cursor(1, 0),
                    '1' => {
                        self.load_glider();
                        self.running = false;
                    }
                    '2' => {
                        self.load_r_pentomino();
                        self.running = false;
                    }
                    '3' => {
                        self.load_blob(ctx.rng);
                        self.running = false;
                    }
                    'c' => self.clear(),
                    'x' => self.randomize(ctx.rng),
                    'n' if !self.running => self.step(),
                    '+' | '=' => self.faster(),
                    '-' | '_' => self.slower(),
                    _ => {}
                }
                ScreenOutcome::Continue
            }
            KeyCode::Enter => {
                self.running = !self.running;
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn update(&mut self, tick: Tick, _ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if !self.running {
            return ScreenOutcome::Continue;
        }
        self.acc += tick.dt.as_secs_f32();
        while self.acc >= self.step_secs {
            self.acc -= self.step_secs;
            self.step();
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let board = Board::new(W as u16, H as u16, 1);
        if widgets::too_small(frame, area, &ui, board.width() + 2, board.height() + 4) {
            return;
        }

        let population = self.cells.iter().filter(|c| **c).count();
        let hints = if self.running {
            vec![
                hint("p", "pause"),
                hint("+/-", "speed"),
                hint("c", "clear"),
                hint("q", "quit"),
            ]
        } else {
            vec![
                hint(ui.pick("←↓↑→", "wasd"), "move"),
                hint("space", "toggle"),
                hint("n", "step"),
                hint("p", "run"),
                hint("1/2/3", "patterns"),
                hint("x", "random"),
                hint("c", "clear"),
                hint("q", "quit"),
            ]
        };
        let content = Chrome::new("Conway's Life")
            .stats(vec![
                stat("gen", self.generation),
                stat_in(
                    "population",
                    population,
                    if population == 0 {
                        Token::Disabled
                    } else {
                        Token::Text
                    },
                ),
                stat("rate", format!("{:.0}/s", 1.0 / self.step_secs)),
                stat("seed", self.seed),
            ])
            .hints(hints)
            .status(
                if self.running { "RUNNING" } else { "EDITING" },
                if self.running {
                    Token::Success
                } else {
                    Token::AccentAlt
                },
            )
            .render(frame, area, &ui);

        let rect = widgets::center(content, board.width(), board.height());
        let surface = ui.color(Token::Surface);
        board.render(frame, rect, &ui, "", |x, y| {
            let live = self.alive(x as usize, y as usize);
            let cursor = !self.running && x as usize == self.cx && y as usize == self.cy;
            match (live, cursor) {
                (true, true) => Face::new(
                    ui.pick("▣", "#"),
                    Style::default()
                        .fg(ui.color(Token::Background))
                        .bg(ui.color(Token::Cursor)),
                ),
                (true, false) => Face::new(
                    ui.pick("▣", "#"),
                    Style::default().fg(ui.color(Token::Accent)).bg(surface),
                ),
                (false, true) => Face::new(" ", Style::default().bg(ui.color(Token::Cursor))),
                // A sparse dot lattice keeps the torus readable when the
                // population is small without drowning out live cells.
                (false, false) if x % 4 == 0 && y % 2 == 0 => Face::new(
                    ui.pick("·", " "),
                    Style::default().fg(ui.color(Token::Disabled)).bg(surface),
                ),
                (false, false) => Face::blank(surface),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glider_returns_to_initial_pattern_after_4_steps_translated() {
        let mut rng = Rng::from_seed(1);
        let mut g = Life::new(&mut rng);
        // new() loads a glider already.
        let initial: Vec<(usize, usize)> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&(x, y)| g.alive(x, y))
            .collect();
        for _ in 0..4 {
            g.step();
        }
        let after: Vec<(usize, usize)> = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&(x, y)| g.alive(x, y))
            .collect();
        // A glider after 4 steps is the same shape translated by (+1, +1).
        assert_eq!(initial.len(), after.len());
        let dx = after[0].0 as isize - initial[0].0 as isize;
        let dy = after[0].1 as isize - initial[0].1 as isize;
        for (i, &(ax, ay)) in after.iter().enumerate() {
            let (ix, iy) = initial[i];
            assert_eq!(ax as isize - ix as isize, dx);
            assert_eq!(ay as isize - iy as isize, dy);
        }
    }

    #[test]
    fn blinker_oscillates() {
        let mut rng = Rng::from_seed(1);
        let mut g = Life::new(&mut rng);
        g.clear();
        // Horizontal 3-cell blinker.
        let cx = W / 2;
        let cy = H / 2;
        g.set(cx - 1, cy, true);
        g.set(cx, cy, true);
        g.set(cx + 1, cy, true);
        g.step();
        // Should be vertical now.
        assert!(g.alive(cx, cy - 1));
        assert!(g.alive(cx, cy));
        assert!(g.alive(cx, cy + 1));
        assert!(!g.alive(cx - 1, cy));
        assert!(!g.alive(cx + 1, cy));
        g.step();
        // Back to horizontal.
        assert!(g.alive(cx - 1, cy));
        assert!(g.alive(cx + 1, cy));
    }

    #[test]
    fn empty_grid_stays_empty() {
        let mut rng = Rng::from_seed(1);
        let mut g = Life::new(&mut rng);
        g.clear();
        for _ in 0..10 {
            g.step();
        }
        assert!(g.cells.iter().all(|&v| !v));
    }

    #[test]
    fn block_is_still_life() {
        let mut rng = Rng::from_seed(1);
        let mut g = Life::new(&mut rng);
        g.clear();
        let (cx, cy) = (W / 2, H / 2);
        g.set(cx, cy, true);
        g.set(cx + 1, cy, true);
        g.set(cx, cy + 1, true);
        g.set(cx + 1, cy + 1, true);
        let before: Vec<bool> = g.cells.clone();
        g.step();
        assert_eq!(g.cells, before);
    }

    #[test]
    fn cursor_wraps_torically() {
        let mut rng = Rng::from_seed(1);
        let mut g = Life::new(&mut rng);
        g.cx = 0;
        g.cy = 0;
        g.move_cursor(-1, -1);
        assert_eq!((g.cx, g.cy), (W - 1, H - 1));
    }
}
