//! Sudoku — fill the 9×9 grid so every row, column, and 3×3 box has 1-9.
//!
//! Picks one of an embedded bank of pre-validated puzzles. Givens are
//! locked (can't be edited); the player fills the blanks. Live red
//! highlighting on conflicts (row/column/box duplicates) so the player
//! sees mistakes immediately. Winning requires the grid full and conflict-free.
//!
//! Controls (event-driven):
//! - Arrows / WASD / hjkl move the cursor
//! - 1-9 set the cell, 0 / Backspace / Delete / Space clear the cell
//! - X also clears (mnemonic from keyboard layouts where it sits well)
//! - R restart the same puzzle, N next puzzle from the bank
//! - Q / Esc return to the hub

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const N: usize = 9;
const BOX: usize = 3;

/// Each puzzle is 81 characters: digit '1'..='9' for a given, '.' for a
/// blank. All puzzles in this bank are valid and have a unique solution.
const PUZZLES: &[&str] = &[
    "53..7....\
     6..195...\
     .98....6.\
     8...6...3\
     4..8.3..1\
     7...2...6\
     .6....28.\
     ...419..5\
     ....8..79",
    "...26.7.1\
     68..7..9.\
     19...45..\
     82.1...4.\
     ..46.29..\
     .5...3.28\
     ..93...74\
     .4..5..36\
     7.3.18...",
    ".2.6.8...\
     58...97..\
     ....4....\
     37....5..\
     6.......4\
     ..8....13\
     ....2....\
     ..98...36\
     ...3.6.9.",
    "..3.2.6..\
     9..3.5..1\
     ..18.64..\
     ..81.29..\
     7.......8\
     ..67.82..\
     ..26.95..\
     8..2.3..9\
     ..5.1.3..",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Won,
}

#[derive(Debug)]
pub struct Sudoku {
    /// 9×9 grid: 0 = empty, 1..=9 filled.
    grid: [[u8; N]; N],
    /// Cells that came from the puzzle (locked, drawn distinctly).
    given: [[bool; N]; N],
    /// Cursor position.
    cx: usize,
    cy: usize,
    phase: Phase,
    puzzle_idx: usize,
    seed: u64,
    recorded: bool,
}

impl Sudoku {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let puzzle_idx = rng.range_usize(0, PUZZLES.len());
        let mut s = Self {
            grid: [[0; N]; N],
            given: [[false; N]; N],
            cx: 0,
            cy: 0,
            phase: Phase::Playing,
            puzzle_idx,
            seed,
            recorded: false,
        };
        s.load_puzzle(puzzle_idx);
        // Place cursor at the first empty cell so the player isn't on a given.
        if let Some((x, y)) = s.first_empty() {
            s.cx = x;
            s.cy = y;
        }
        s
    }

    fn load_puzzle(&mut self, idx: usize) {
        let raw = PUZZLES[idx % PUZZLES.len()];
        let chars: Vec<char> = raw.chars().filter(|c| !c.is_whitespace()).collect();
        debug_assert_eq!(chars.len(), N * N, "puzzle wrong size");
        for (i, c) in chars.iter().enumerate() {
            let r = i / N;
            let col = i % N;
            if let '1'..='9' = c {
                self.grid[r][col] = (*c as u8) - b'0';
                self.given[r][col] = true;
            } else {
                self.grid[r][col] = 0;
                self.given[r][col] = false;
            }
        }
    }

    fn first_empty(&self) -> Option<(usize, usize)> {
        for y in 0..N {
            for x in 0..N {
                if self.grid[y][x] == 0 {
                    return Some((x, y));
                }
            }
        }
        None
    }

    fn set_cell(&mut self, value: u8) {
        if self.phase != Phase::Playing {
            return;
        }
        if self.given[self.cy][self.cx] {
            return;
        }
        self.grid[self.cy][self.cx] = value;
        self.check_won();
    }

    /// True if the value at (x, y) conflicts with another non-zero in the
    /// same row, column, or 3×3 box.
    fn cell_in_conflict(&self, x: usize, y: usize) -> bool {
        let v = self.grid[y][x];
        if v == 0 {
            return false;
        }
        // Row.
        for c in 0..N {
            if c != x && self.grid[y][c] == v {
                return true;
            }
        }
        // Column.
        for r in 0..N {
            if r != y && self.grid[r][x] == v {
                return true;
            }
        }
        // Box.
        let bx = (x / BOX) * BOX;
        let by = (y / BOX) * BOX;
        for r in by..by + BOX {
            for c in bx..bx + BOX {
                if (r, c) != (y, x) && self.grid[r][c] == v {
                    return true;
                }
            }
        }
        false
    }

    fn check_won(&mut self) {
        // Win = grid fully filled AND no conflicts anywhere.
        for y in 0..N {
            for x in 0..N {
                if self.grid[y][x] == 0 {
                    return;
                }
                if self.cell_in_conflict(x, y) {
                    return;
                }
            }
        }
        self.phase = Phase::Won;
    }

    fn move_cursor(&mut self, dx: isize, dy: isize) {
        let nx = (self.cx as isize + dx).clamp(0, (N - 1) as isize) as usize;
        let ny = (self.cy as isize + dy).clamp(0, (N - 1) as isize) as usize;
        self.cx = nx;
        self.cy = ny;
    }

    fn next_puzzle(&mut self, rng: &mut Rng) {
        let next = (self.puzzle_idx + 1) % PUZZLES.len();
        let seed = rng.seed();
        *self = Self {
            grid: [[0; N]; N],
            given: [[false; N]; N],
            cx: 0,
            cy: 0,
            phase: Phase::Playing,
            puzzle_idx: next,
            seed,
            recorded: false,
        };
        self.load_puzzle(next);
        if let Some((x, y)) = self.first_empty() {
            self.cx = x;
            self.cy = y;
        }
    }

    fn restart(&mut self) {
        self.load_puzzle(self.puzzle_idx);
        self.phase = Phase::Playing;
        self.recorded = false;
        if let Some((x, y)) = self.first_empty() {
            self.cx = x;
            self.cy = y;
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded {
            return;
        }
        let score = match self.phase {
            Phase::Won => {
                // Solved: 100 base. Future polish commit will weight by time.
                100
            }
            Phase::Playing => {
                // Quit mid-puzzle: count givens vs filled correctly.
                let filled = (0..N)
                    .flat_map(|y| (0..N).map(move |x| (x, y)))
                    .filter(|&(x, y)| {
                        !self.given[y][x] && self.grid[y][x] != 0 && !self.cell_in_conflict(x, y)
                    })
                    .count();
                if filled == 0 {
                    return; // nothing to record
                }
                i64::try_from(filled).unwrap_or(0)
            }
        };
        let result = match self.phase {
            Phase::Won => SessionResult::Won,
            Phase::Playing => SessionResult::Lost,
        };
        record_session(ctx, "sudoku", score, result, Some(self.seed));
        self.recorded = true;
    }
}

impl Screen for Sudoku {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        None
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            self.record_if_due(ctx);
            return ScreenOutcome::Quit;
        }
        if matches!(k.code, KeyCode::Esc) {
            self.record_if_due(ctx);
            return ScreenOutcome::Pop;
        }
        if let Some(action) = ctx.keymap.resolve("sudoku", *k) {
            match action {
                Action::MoveUp => self.move_cursor(0, -1),
                Action::MoveDown => self.move_cursor(0, 1),
                Action::MoveLeft => self.move_cursor(-1, 0),
                Action::MoveRight => self.move_cursor(1, 0),
                Action::QuitGame | Action::Cancel => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                Action::QuitArcade => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Quit;
                }
                Action::Restart => self.restart(),
                _ => {}
            }
            return ScreenOutcome::Continue;
        }
        match k.code {
            KeyCode::Char(c) => match c {
                '1'..='9' => {
                    let v = (c as u8) - b'0';
                    self.set_cell(v);
                    if self.phase == Phase::Won {
                        self.record_if_due(ctx);
                    }
                }
                '0' | ' ' | 'x' | 'X' => self.set_cell(0),
                'q' | 'Q' => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                'r' | 'R' => self.restart(),
                'n' | 'N' if self.phase == Phase::Won => self.next_puzzle(ctx.rng),
                _ => {}
            },
            KeyCode::Backspace | KeyCode::Delete => self.set_cell(0),
            _ => {}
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
                    " Sudoku ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "  puzzle {}/{}  seed {}",
                    self.puzzle_idx + 1,
                    PUZZLES.len(),
                    self.seed
                )),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([Constraint::Min((N as u16) + 6), Constraint::Length(2)])
            .split(inner);

        let mut lines: Vec<Line<'_>> = Vec::with_capacity(N + 4);
        lines.push(Line::raw(""));
        // Top frame row.
        lines.push(Line::from(Span::styled(
            "    ┌───────┬───────┬───────┐".to_string(),
            Style::default().fg(theme.color(Token::Border, tier)),
        )));
        for y in 0..N {
            let mut spans: Vec<Span<'_>> = Vec::with_capacity(N + 4);
            spans.push(Span::raw("    "));
            spans.push(Span::styled(
                "│".to_string(),
                Style::default().fg(theme.color(Token::Border, tier)),
            ));
            for x in 0..N {
                let v = self.grid[y][x];
                let label = if v == 0 {
                    " ".to_string()
                } else {
                    v.to_string()
                };
                let is_cursor = x == self.cx && y == self.cy && self.phase == Phase::Playing;
                let is_given = self.given[y][x];
                let conflict = self.cell_in_conflict(x, y);
                let fg = if conflict {
                    theme.color(Token::Hazard, tier)
                } else if is_given {
                    theme.color(Token::Text, tier)
                } else {
                    theme.color(Token::Accent, tier)
                };
                let mut style = Style::default().fg(fg);
                if is_given {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if is_cursor {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                spans.push(Span::styled(format!(" {label} "), style));
                if x == 2 || x == 5 || x == 8 {
                    spans.push(Span::styled(
                        "│".to_string(),
                        Style::default().fg(theme.color(Token::Border, tier)),
                    ));
                }
            }
            lines.push(Line::from(spans));
            if matches!(y, 2 | 5) {
                lines.push(Line::from(Span::styled(
                    "    ├───────┼───────┼───────┤".to_string(),
                    Style::default().fg(theme.color(Token::Border, tier)),
                )));
            }
        }
        lines.push(Line::from(Span::styled(
            "    └───────┴───────┴───────┘".to_string(),
            Style::default().fg(theme.color(Token::Border, tier)),
        )));
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            chunks[0],
        );

        let hud_text = match self.phase {
            Phase::Playing => "[ arrows/WASD/hjkl move  ·  1-9 fill  ·  0/Space/Backspace clear  ·  R restart  ·  Q quit ]"
                .to_string(),
            Phase::Won => "[ SOLVED!  ·  N next puzzle  ·  R restart  ·  Q quit ]".to_string(),
        };
        let hud_color = match self.phase {
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Playing => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            chunks[1],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_a_puzzle() {
        let mut rng = Rng::from_seed(1);
        let s = Sudoku::new(&mut rng);
        // Each puzzle has at least 17 givens (the known minimum for a unique solution).
        let givens = s
            .given
            .iter()
            .flatten()
            .filter(|g| **g)
            .count();
        assert!(givens >= 17, "sudoku puzzle had only {givens} givens");
    }

    #[test]
    fn given_cells_are_immutable() {
        let mut rng = Rng::from_seed(1);
        let mut s = Sudoku::new(&mut rng);
        // Find a given cell.
        for y in 0..N {
            for x in 0..N {
                if s.given[y][x] {
                    let original = s.grid[y][x];
                    s.cx = x;
                    s.cy = y;
                    s.set_cell(0);
                    assert_eq!(s.grid[y][x], original);
                    return;
                }
            }
        }
    }

    #[test]
    fn conflict_detection_flags_row_dupes() {
        let mut rng = Rng::from_seed(1);
        let mut s = Sudoku::new(&mut rng);
        // Find an empty cell whose row has at least one given.
        s.grid = [[0; N]; N];
        s.given = [[false; N]; N];
        s.grid[0][0] = 5;
        s.grid[0][8] = 5;
        assert!(s.cell_in_conflict(0, 0));
        assert!(s.cell_in_conflict(8, 0));
        assert!(!s.cell_in_conflict(0, 1));
    }

    #[test]
    fn conflict_detection_flags_box_dupes() {
        let mut rng = Rng::from_seed(1);
        let mut s = Sudoku::new(&mut rng);
        s.grid = [[0; N]; N];
        s.given = [[false; N]; N];
        s.grid[0][0] = 7;
        s.grid[2][2] = 7; // same 3×3 box
        assert!(s.cell_in_conflict(0, 0));
        assert!(s.cell_in_conflict(2, 2));
    }

    #[test]
    fn empty_cell_is_not_in_conflict() {
        let mut rng = Rng::from_seed(1);
        let mut s = Sudoku::new(&mut rng);
        s.grid[0][0] = 0;
        assert!(!s.cell_in_conflict(0, 0));
    }
}
