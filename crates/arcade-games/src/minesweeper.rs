//! Minesweeper — reveal every safe cell without detonating a mine.
//!
//! Three difficulties: Easy 9×9 / 10 mines, Medium 16×16 / 40, Hard 16×30 / 99.
//! Mine layout is generated lazily on the first reveal so the player's
//! opening click is always safe (modern Minesweeper convention).
//!
//! Controls (event-driven, no fixed step):
//! - Arrows / WASD / hjkl move the cursor
//! - Space / Enter reveals the cell under the cursor
//! - F flags / unflags the cell under the cursor
//! - 1 / 2 / 3 switch difficulty (also restarts)
//! - R restarts at the current difficulty
//! - Q returns to the hub

use std::num::NonZeroU32;

use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::Rect;
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, stat, stat_in, Board, Chrome, Face, Overlay, Ui};
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    fn dimensions(self) -> (usize, usize, usize) {
        match self {
            Difficulty::Easy => (9, 9, 10),
            Difficulty::Medium => (16, 16, 40),
            Difficulty::Hard => (30, 16, 99),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    mine: bool,
    revealed: bool,
    flagged: bool,
    /// 0..=8, count of adjacent mines. Computed eagerly on board generation.
    adjacent: u8,
}

impl Cell {
    const fn empty() -> Self {
        Self {
            mine: false,
            revealed: false,
            flagged: false,
            adjacent: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Mines are not placed yet; first reveal will populate.
    PreFirstReveal,
    Playing,
    Won,
    Lost,
}

#[derive(Debug)]
pub struct Minesweeper {
    width: usize,
    height: usize,
    mines: usize,
    difficulty: Difficulty,
    cells: Vec<Cell>,
    cx: usize,
    cy: usize,
    phase: Phase,
    seed: u64,
    recorded: bool,
}

impl Minesweeper {
    pub fn new(rng: &mut Rng) -> Self {
        Self::with_difficulty(rng, Difficulty::Medium)
    }

    pub fn with_difficulty(rng: &mut Rng, difficulty: Difficulty) -> Self {
        let (w, h, mines) = difficulty.dimensions();
        Self {
            width: w,
            height: h,
            mines,
            difficulty,
            cells: vec![Cell::empty(); w * h],
            cx: w / 2,
            cy: h / 2,
            phase: Phase::PreFirstReveal,
            seed: rng.seed(),
            recorded: false,
        }
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded {
            return;
        }
        let (result, score) = match self.phase {
            Phase::Won => {
                // Score = base bonus per difficulty.
                let bonus = match self.difficulty {
                    Difficulty::Easy => 100,
                    Difficulty::Medium => 300,
                    Difficulty::Hard => 700,
                };
                (SessionResult::Won, bonus)
            }
            Phase::Lost => (SessionResult::Lost, 0),
            // Pre-first-reveal or active play: skip — nothing meaningful happened.
            _ => return,
        };
        record_session(ctx, "minesweeper", score, result, Some(self.seed));
        self.recorded = true;
    }

    fn idx(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    fn cell(&self, x: usize, y: usize) -> &Cell {
        &self.cells[self.idx(x, y)]
    }

    fn cell_mut(&mut self, x: usize, y: usize) -> &mut Cell {
        let i = self.idx(x, y);
        &mut self.cells[i]
    }

    fn neighbors(&self, x: usize, y: usize) -> impl Iterator<Item = (usize, usize)> {
        let w = self.width;
        let h = self.height;
        let xs = [
            x.checked_sub(1),
            Some(x),
            x.checked_add(1).filter(|nx| *nx < w),
        ];
        let ys = [
            y.checked_sub(1),
            Some(y),
            y.checked_add(1).filter(|ny| *ny < h),
        ];
        let mut out = Vec::with_capacity(8);
        for &nx in &xs {
            for &ny in &ys {
                if let (Some(nx), Some(ny)) = (nx, ny) {
                    if !(nx == x && ny == y) {
                        out.push((nx, ny));
                    }
                }
            }
        }
        out.into_iter()
    }

    /// Place mines avoiding `(safe_x, safe_y)` and its 8 neighbors so the
    /// opening reveal always opens a chunk (modern convention).
    fn place_mines(&mut self, rng: &mut Rng, safe_x: usize, safe_y: usize) {
        let mut forbidden: Vec<(usize, usize)> = self.neighbors(safe_x, safe_y).collect();
        forbidden.push((safe_x, safe_y));

        let mut candidates: Vec<usize> = (0..self.cells.len())
            .filter(|&i| {
                let x = i % self.width;
                let y = i / self.width;
                !forbidden.iter().any(|&(fx, fy)| fx == x && fy == y)
            })
            .collect();
        rng.shuffle(&mut candidates);
        for &i in candidates.iter().take(self.mines) {
            self.cells[i].mine = true;
        }
        // Compute adjacency counts.
        for y in 0..self.height {
            for x in 0..self.width {
                if self.cell(x, y).mine {
                    continue;
                }
                let count = self
                    .neighbors(x, y)
                    .filter(|&(nx, ny)| self.cell(nx, ny).mine)
                    .count();
                self.cell_mut(x, y).adjacent = count as u8;
            }
        }
    }

    fn reveal(&mut self, x: usize, y: usize, rng: &mut Rng) -> bool {
        // Returns true if the reveal transitioned phase to Won or Lost.
        if self.phase == Phase::Won || self.phase == Phase::Lost {
            return false;
        }
        if self.phase == Phase::PreFirstReveal {
            self.place_mines(rng, x, y);
            self.phase = Phase::Playing;
        }
        let cell = self.cell(x, y);
        if cell.revealed || cell.flagged {
            return false;
        }
        if cell.mine {
            self.cell_mut(x, y).revealed = true;
            self.phase = Phase::Lost;
            return true;
        }
        // BFS flood-fill on 0-adjacent cells.
        let mut stack: Vec<(usize, usize)> = vec![(x, y)];
        while let Some((cx, cy)) = stack.pop() {
            let c = self.cell_mut(cx, cy);
            if c.revealed || c.flagged {
                continue;
            }
            c.revealed = true;
            if c.adjacent == 0 {
                let neighbors: Vec<(usize, usize)> = self.neighbors(cx, cy).collect();
                for (nx, ny) in neighbors {
                    let n = self.cell(nx, ny);
                    if !n.revealed && !n.flagged && !n.mine {
                        stack.push((nx, ny));
                    }
                }
            }
        }
        let was_playing = self.phase == Phase::Playing;
        self.check_won();
        was_playing && self.phase == Phase::Won
    }

    fn toggle_flag(&mut self, x: usize, y: usize) {
        if matches!(self.phase, Phase::Won | Phase::Lost) {
            return;
        }
        let c = self.cell_mut(x, y);
        if c.revealed {
            return;
        }
        c.flagged = !c.flagged;
    }

    fn check_won(&mut self) {
        let unrevealed_safe = self.cells.iter().filter(|c| !c.revealed && !c.mine).count();
        if unrevealed_safe == 0 {
            self.phase = Phase::Won;
        }
    }

    fn restart(&mut self, rng: &mut Rng, difficulty: Difficulty) {
        *self = Self::with_difficulty(rng, difficulty);
    }

    fn move_cursor(&mut self, dx: isize, dy: isize) {
        let nx = self.cx as isize + dx;
        let ny = self.cy as isize + dy;
        if nx >= 0 && (nx as usize) < self.width {
            self.cx = nx as usize;
        }
        if ny >= 0 && (ny as usize) < self.height {
            self.cy = ny as usize;
        }
    }

    fn flag_count(&self) -> usize {
        self.cells.iter().filter(|c| c.flagged).count()
    }
}

impl Screen for Minesweeper {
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
        // Difficulty hotkeys (always work, even from Won/Lost).
        if let KeyCode::Char(c) = k.code {
            match c {
                '1' => {
                    self.restart(ctx.rng, Difficulty::Easy);
                    return ScreenOutcome::Continue;
                }
                '2' => {
                    self.restart(ctx.rng, Difficulty::Medium);
                    return ScreenOutcome::Continue;
                }
                '3' => {
                    self.restart(ctx.rng, Difficulty::Hard);
                    return ScreenOutcome::Continue;
                }
                'f' | 'F' => {
                    self.toggle_flag(self.cx, self.cy);
                    return ScreenOutcome::Continue;
                }
                'r' | 'R' => {
                    self.restart(ctx.rng, self.difficulty);
                    return ScreenOutcome::Continue;
                }
                'q' | 'Q' => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                _ => {}
            }
        }
        if matches!(k.code, KeyCode::Esc) {
            self.record_if_due(ctx);
            return ScreenOutcome::Pop;
        }
        if let Some(action) = ctx.keymap.resolve("minesweeper", *k) {
            match action {
                Action::MoveUp => self.move_cursor(0, -1),
                Action::MoveDown => self.move_cursor(0, 1),
                Action::MoveLeft => self.move_cursor(-1, 0),
                Action::MoveRight => self.move_cursor(1, 0),
                Action::Confirm => {
                    if self.reveal(self.cx, self.cy, ctx.rng) {
                        self.record_if_due(ctx);
                    }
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
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let board = Board::new(self.width as u16, self.height as u16, CELL_W);
        if widgets::too_small(frame, area, &ui, board.width() + 2, board.height() + 4) {
            return;
        }

        let left = self.mines as isize - self.flag_count() as isize;
        let revealed = self.cells.iter().filter(|c| c.revealed).count();
        let safe = self.width * self.height - self.mines;
        let mut chrome = Chrome::new("Minesweeper")
            .stats(vec![
                stat_in(
                    "mines left",
                    left,
                    if left < 0 { Token::Hazard } else { Token::Text },
                ),
                stat("cleared", format!("{}/{}", revealed.min(safe), safe)),
                stat("level", self.difficulty.label()),
            ])
            .hints(vec![
                hint(ui.pick("←↓↑→", "wasd"), "move"),
                hint("space", "reveal"),
                hint("f", "flag"),
                hint("1/2/3", "difficulty"),
                hint("r", "restart"),
                hint("q", "quit"),
            ]);
        chrome = match self.phase {
            Phase::Won => chrome.status("SWEPT", Token::Success),
            Phase::Lost => chrome.status("BOOM", Token::Hazard),
            _ => chrome,
        };
        let content = chrome.render(frame, area, &ui);

        let rect = widgets::center(content, board.width(), board.height());
        let over = matches!(self.phase, Phase::Won | Phase::Lost);
        board.render(frame, rect, &ui, "", |x, y| {
            self.face(&ui, x as usize, y as usize, over)
        });

        match self.phase {
            Phase::Won => Overlay::new("Swept", Token::Success)
                .line(
                    format!(
                        "Cleared {} on {}",
                        self.field_label(),
                        self.difficulty.label()
                    ),
                    ui.bold(Token::Accent),
                )
                .line("", ui.fg(Token::Text))
                .line("R to play again  ·  Q to quit", ui.fg(Token::TextMuted))
                .render(frame, content, &ui),
            Phase::Lost => Overlay::new("Boom", Token::Hazard)
                .line("You hit a mine.", ui.bold(Token::Hazard))
                .line(
                    format!("{revealed} of {safe} safe cells revealed"),
                    ui.fg(Token::TextMuted),
                )
                .line("", ui.fg(Token::Text))
                .line(
                    "R to play again  ·  1/2/3 to change difficulty",
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui),
            _ => {}
        }
    }
}

/// Two columns per cell keeps the minefield square instead of squashed.
const CELL_W: u16 = 2;

impl Minesweeper {
    fn field_label(&self) -> String {
        format!("{}×{}, {} mines", self.width, self.height, self.mines)
    }

    /// Paint one cell. `reveal_all` is set once the game is over so the
    /// player can see where the mines actually were.
    fn face(&self, ui: &Ui<'_>, x: usize, y: usize, reveal_all: bool) -> Face {
        let c = self.cell(x, y);
        let cursor = x == self.cx && y == self.cy;
        let hidden_bg = if cursor {
            Token::Disabled
        } else {
            Token::Surface
        };

        let mut face = if !c.revealed && c.flagged {
            Face::new(
                ui.pick("⚑", "F"),
                Style::default()
                    .fg(ui.color(if reveal_all && !c.mine {
                        Token::Warning
                    } else {
                        Token::Hazard
                    }))
                    .bg(ui.color(hidden_bg))
                    .add_modifier(Modifier::BOLD),
            )
        } else if !c.revealed && reveal_all && c.mine {
            Face::new(
                ui.pick("✷", "*"),
                Style::default()
                    .fg(ui.color(Token::Hazard))
                    .bg(ui.color(Token::Surface)),
            )
        } else if !c.revealed {
            Face::new(
                ui.pick("·", "."),
                Style::default()
                    .fg(ui.color(Token::Disabled))
                    .bg(ui.color(hidden_bg)),
            )
        } else if c.mine {
            Face::new(
                ui.pick("✷", "*"),
                Style::default()
                    .fg(ui.color(Token::Background))
                    .bg(ui.color(Token::Hazard))
                    .add_modifier(Modifier::BOLD),
            )
        } else if c.adjacent == 0 {
            Face::blank(ui.color(Token::Background))
        } else {
            Face::new(
                c.adjacent.to_string(),
                Style::default()
                    .fg(ui.color(adjacency_token(c.adjacent)))
                    .bg(ui.color(Token::Background))
                    .add_modifier(Modifier::BOLD),
            )
        };
        if cursor && c.revealed {
            face.style = face.style.bg(ui.color(Token::Cursor));
        }
        face
    }
}

/// Classic Minesweeper number colours, mapped onto the theme's slot ramp so
/// they stay distinguishable in every palette.
fn adjacency_token(n: u8) -> Token {
    match n {
        1 => Token::Slot4,
        2 => Token::Slot2,
        3 => Token::Slot1,
        4 => Token::Slot5,
        5 => Token::Slot7,
        6 => Token::Slot6,
        7 => Token::Slot3,
        _ => Token::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easy_dimensions() {
        let mut rng = Rng::from_seed(1);
        let m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        assert_eq!(m.width * m.height, 81);
        assert_eq!(m.mines, 10);
        assert_eq!(m.phase, Phase::PreFirstReveal);
    }

    #[test]
    fn first_reveal_is_always_safe() {
        let mut rng = Rng::from_seed(42);
        let mut m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        let (cx, cy) = (m.cx, m.cy);
        m.reveal(cx, cy, &mut rng);
        assert_eq!(m.phase, Phase::Playing);
        // The first-revealed cell and all 8 neighbors are guaranteed
        // mine-free.
        for (nx, ny) in m.neighbors(cx, cy) {
            assert!(!m.cell(nx, ny).mine, "neighbor at ({nx},{ny}) was a mine");
        }
        assert!(!m.cell(cx, cy).mine);
    }

    #[test]
    fn flagging_is_idempotent_per_press() {
        let mut rng = Rng::from_seed(2);
        let mut m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        m.toggle_flag(0, 0);
        assert!(m.cell(0, 0).flagged);
        m.toggle_flag(0, 0);
        assert!(!m.cell(0, 0).flagged);
    }

    #[test]
    fn cannot_flag_revealed_cell() {
        let mut rng = Rng::from_seed(3);
        let mut m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        m.reveal(0, 0, &mut rng);
        m.toggle_flag(0, 0);
        assert!(!m.cell(0, 0).flagged);
    }

    #[test]
    fn cursor_does_not_escape_board() {
        let mut rng = Rng::from_seed(4);
        let mut m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        m.cx = 0;
        m.cy = 0;
        m.move_cursor(-1, -1);
        assert_eq!((m.cx, m.cy), (0, 0));
        m.cx = m.width - 1;
        m.cy = m.height - 1;
        m.move_cursor(1, 1);
        assert_eq!((m.cx, m.cy), (m.width - 1, m.height - 1));
    }

    #[test]
    fn revealing_all_safe_cells_wins() {
        let mut rng = Rng::from_seed(5);
        let mut m = Minesweeper::with_difficulty(&mut rng, Difficulty::Easy);
        // Force a deterministic mine layout: just one mine at (0,0).
        m.place_mines(&mut rng, 4, 4);
        m.phase = Phase::Playing;
        // Manually clear all mines except a few to keep the test small,
        // then reveal everything.
        for c in &mut m.cells {
            c.mine = false;
        }
        m.cells[0].mine = true;
        // Recompute adjacency after the rewrite.
        for y in 0..m.height {
            for x in 0..m.width {
                if m.cell(x, y).mine {
                    continue;
                }
                let count = m
                    .neighbors(x, y)
                    .filter(|&(nx, ny)| m.cell(nx, ny).mine)
                    .count();
                m.cell_mut(x, y).adjacent = count as u8;
            }
        }
        // Reveal a 0-adjacent cell far from the mine — flood fill should
        // open the whole non-mine area.
        m.reveal(8, 8, &mut rng);
        assert_eq!(m.phase, Phase::Won);
    }
}
