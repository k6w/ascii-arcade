//! 2048 — slide and merge powers of two on a 4×4 grid.
//!
//! Event-driven (no fixed step). Each arrow / WASD / hjkl press slides the
//! whole board in that direction, merging equal-valued adjacent tiles into
//! their sum. After every successful move a new 2 (90 %) or 4 (10 %) tile
//! spawns in a random empty cell. Game over when no move can change the
//! board. Reaching the 2048 tile is the classic win condition; scoring
//! is the sum of all merge values.

use std::num::NonZeroU32;

use arcade_core::score::HighScore;
use arcade_core::{Action, AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{RuntimeCtx, Screen, ScreenOutcome};

const SIZE: usize = 4;
const WIN_TILE: u32 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveDir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Won,
    Lost,
}

/// 2048 game state. Public so the registry can construct it.
#[derive(Debug)]
pub struct TwentyFortyEight {
    grid: [[u32; SIZE]; SIZE],
    score: u64,
    phase: Phase,
    seed: u64,
    recorded: bool,
}

impl TwentyFortyEight {
    /// Build a new game seeded from the given RNG and pre-populated with
    /// two starting tiles.
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut g = Self {
            grid: [[0; SIZE]; SIZE],
            score: 0,
            phase: Phase::Playing,
            seed,
            recorded: false,
        };
        g.spawn_tile(rng);
        g.spawn_tile(rng);
        g
    }

    fn spawn_tile(&mut self, rng: &mut Rng) {
        let empties: Vec<(usize, usize)> = (0..SIZE)
            .flat_map(|r| (0..SIZE).map(move |c| (r, c)))
            .filter(|&(r, c)| self.grid[r][c] == 0)
            .collect();
        if empties.is_empty() {
            return;
        }
        let (r, c) = empties[rng.range_usize(0, empties.len())];
        self.grid[r][c] = if rng.chance(0.1) { 4 } else { 2 };
    }

    /// Slide one row left, merging equal pairs. Returns the merged sum
    /// added to the score, plus the new row.
    fn slide_row_left(row: [u32; SIZE]) -> (u64, [u32; SIZE], bool) {
        // Collect non-zero values.
        let mut packed: Vec<u32> = row.iter().copied().filter(|v| *v != 0).collect();
        let mut merged_score: u64 = 0;
        let mut out: Vec<u32> = Vec::with_capacity(SIZE);
        let mut i = 0;
        while i < packed.len() {
            if i + 1 < packed.len() && packed[i] == packed[i + 1] {
                let merged = packed[i] * 2;
                out.push(merged);
                merged_score += u64::from(merged);
                i += 2;
            } else {
                out.push(packed[i]);
                i += 1;
            }
        }
        while out.len() < SIZE {
            out.push(0);
        }
        let mut new_row = [0u32; SIZE];
        for (idx, v) in out.into_iter().enumerate() {
            new_row[idx] = v;
        }
        let changed = new_row != row;
        // Avoid a noisy `unused_assignments` if optimizer drops `packed`.
        packed.clear();
        (merged_score, new_row, changed)
    }

    /// Apply a move. Returns true if the board changed.
    fn slide(&mut self, dir: MoveDir) -> bool {
        let mut total_score: u64 = 0;
        let mut any_changed = false;

        match dir {
            MoveDir::Left => {
                for r in 0..SIZE {
                    let (s, new_row, changed) = Self::slide_row_left(self.grid[r]);
                    total_score += s;
                    any_changed |= changed;
                    self.grid[r] = new_row;
                }
            }
            MoveDir::Right => {
                for r in 0..SIZE {
                    let mut row = self.grid[r];
                    row.reverse();
                    let (s, new_row, changed) = Self::slide_row_left(row);
                    total_score += s;
                    any_changed |= changed;
                    let mut nr = new_row;
                    nr.reverse();
                    self.grid[r] = nr;
                }
            }
            MoveDir::Up => {
                for c in 0..SIZE {
                    let mut col = [0u32; SIZE];
                    for (r, cell) in col.iter_mut().enumerate() {
                        *cell = self.grid[r][c];
                    }
                    let (s, new_col, changed) = Self::slide_row_left(col);
                    total_score += s;
                    any_changed |= changed;
                    for (r, cell) in new_col.iter().enumerate() {
                        self.grid[r][c] = *cell;
                    }
                }
            }
            MoveDir::Down => {
                for c in 0..SIZE {
                    let mut col = [0u32; SIZE];
                    for r in 0..SIZE {
                        col[SIZE - 1 - r] = self.grid[r][c];
                    }
                    let (s, new_col, changed) = Self::slide_row_left(col);
                    total_score += s;
                    any_changed |= changed;
                    for r in 0..SIZE {
                        self.grid[r][c] = new_col[SIZE - 1 - r];
                    }
                }
            }
        }
        self.score += total_score;
        any_changed
    }

    /// True when the player has reached the 2048 tile.
    fn check_won(&self) -> bool {
        self.grid.iter().flatten().any(|&v| v >= WIN_TILE)
    }

    /// True when no move can change the board (game over).
    fn check_lost(&self) -> bool {
        // Any empty cell?
        if self.grid.iter().flatten().any(|&v| v == 0) {
            return false;
        }
        // Any adjacent equal pair?
        for r in 0..SIZE {
            for c in 0..SIZE {
                let v = self.grid[r][c];
                if c + 1 < SIZE && self.grid[r][c + 1] == v {
                    return false;
                }
                if r + 1 < SIZE && self.grid[r + 1][c] == v {
                    return false;
                }
            }
        }
        true
    }

    fn try_move(&mut self, dir: MoveDir, rng: &mut Rng) -> bool {
        if self.phase == Phase::Lost {
            return false;
        }
        if self.slide(dir) {
            self.spawn_tile(rng);
            let prev = self.phase;
            if self.check_won() && self.phase == Phase::Playing {
                self.phase = Phase::Won;
            } else if self.check_lost() {
                self.phase = Phase::Lost;
            }
            return prev != self.phase
                && matches!(self.phase, Phase::Won | Phase::Lost);
        }
        false
    }

    fn restart(&mut self, rng: &mut Rng) {
        *self = Self::new(rng);
    }

    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded || self.score == 0 {
            return;
        }
        let result = match self.phase {
            Phase::Won => SessionResult::Won,
            _ => SessionResult::Lost,
        };
        let score = i64::try_from(self.score).unwrap_or(i64::MAX);
        let mut entry = HighScore::anonymous(score, result);
        entry.seed = Some(self.seed);
        ctx.state.record_session("2048", entry);
        *ctx.state_dirty = true;
        self.recorded = true;
    }
}

impl Screen for TwentyFortyEight {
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
        if let Some(action) = ctx.keymap.resolve("2048", *k) {
            match action {
                Action::MoveUp => {
                    if self.try_move(MoveDir::Up, ctx.rng) {
                        self.record_if_due(ctx);
                    }
                }
                Action::MoveDown => {
                    if self.try_move(MoveDir::Down, ctx.rng) {
                        self.record_if_due(ctx);
                    }
                }
                Action::MoveLeft => {
                    if self.try_move(MoveDir::Left, ctx.rng) {
                        self.record_if_due(ctx);
                    }
                }
                Action::MoveRight => {
                    if self.try_move(MoveDir::Right, ctx.rng) {
                        self.record_if_due(ctx);
                    }
                }
                Action::Restart if self.phase != Phase::Playing => self.restart(ctx.rng),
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
            KeyCode::Char('r' | 'R') if self.phase != Phase::Playing => {
                self.restart(ctx.rng);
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
                    " 2048 ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("  score {}  seed {}", self.score, self.seed)),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([Constraint::Min(SIZE as u16 * 3 + 2), Constraint::Length(2)])
            .split(inner);
        let board_area = chunks[0];
        let hud_area = chunks[1];

        // Render the 4x4 grid as cells of 7 chars wide x 3 rows tall.
        let cell_w: u16 = 7;
        let cell_h: u16 = 3;
        let board_w = u16::try_from(SIZE).unwrap_or(0) * cell_w;
        let board_h = u16::try_from(SIZE).unwrap_or(0) * cell_h;
        let pad_x = board_area.width.saturating_sub(board_w) / 2;
        let pad_y = board_area.height.saturating_sub(board_h) / 2;

        let mut lines: Vec<Line<'_>> = Vec::with_capacity(usize::from(board_h));
        for _ in 0..pad_y {
            lines.push(Line::raw(""));
        }
        for r in 0..SIZE {
            for sub in 0..cell_h {
                let mut spans: Vec<Span<'_>> = Vec::with_capacity(SIZE * 2 + 1);
                spans.push(Span::raw(" ".repeat(usize::from(pad_x))));
                for c in 0..SIZE {
                    let v = self.grid[r][c];
                    let label = if v == 0 { String::new() } else { v.to_string() };
                    let bg_token = tile_token(v);
                    let fg_token = if v <= 4 { Token::Text } else { Token::Background };
                    let style = Style::default()
                        .fg(theme.color(fg_token, tier))
                        .bg(theme.color(bg_token, tier))
                        .add_modifier(Modifier::BOLD);
                    let content = if sub == 1 {
                        // Middle row carries the label centered.
                        let pad = (cell_w as usize).saturating_sub(label.len()) / 2;
                        let right = (cell_w as usize)
                            .saturating_sub(label.len())
                            .saturating_sub(pad);
                        format!("{}{}{}", " ".repeat(pad), label, " ".repeat(right))
                    } else {
                        " ".repeat(usize::from(cell_w))
                    };
                    spans.push(Span::styled(content, style));
                }
                lines.push(Line::from(spans));
            }
        }
        let board = Paragraph::new(lines).alignment(Alignment::Left);
        frame.render_widget(board, board_area);

        let hud_text = match self.phase {
            Phase::Playing => "[ arrows / WASD / hjkl move  ·  Q quit ]".to_string(),
            Phase::Won => format!(
                "[ YOU WIN! score {}  ·  R restart  ·  Q quit (keep playing for higher score) ]",
                self.score
            ),
            Phase::Lost => format!(
                "[ GAME OVER  ·  score {}  ·  R restart  ·  Q quit ]",
                self.score
            ),
        };
        let hud_color = match self.phase {
            Phase::Playing => theme.color(Token::TextMuted, tier),
            Phase::Won => theme.color(Token::Success, tier),
            Phase::Lost => theme.color(Token::Hazard, tier),
        };
        let hud = Paragraph::new(hud_text)
            .style(Style::default().fg(hud_color))
            .alignment(Alignment::Center);
        frame.render_widget(hud, hud_area);
    }
}

/// Map a tile value to a palette slot. Empty cells use Surface; small
/// tiles use TextMuted; bigger tiles cycle through Slot1..Slot8.
fn tile_token(v: u32) -> Token {
    match v {
        0 => Token::Surface,
        2 => Token::TextMuted,
        4 => Token::Disabled,
        8 => Token::Slot1,
        16 => Token::Slot2,
        32 => Token::Slot3,
        64 => Token::Slot4,
        128 => Token::Slot5,
        256 => Token::Slot6,
        512 => Token::Slot7,
        1024 => Token::Slot8,
        _ => Token::Accent, // 2048 and beyond
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_game_has_two_tiles_and_score_zero() {
        let mut rng = Rng::from_seed(1);
        let g = TwentyFortyEight::new(&mut rng);
        let nonzero = g.grid.iter().flatten().filter(|&&v| v != 0).count();
        assert_eq!(nonzero, 2);
        assert_eq!(g.score, 0);
        assert_eq!(g.phase, Phase::Playing);
    }

    #[test]
    fn slide_row_left_merges_pairs() {
        let (s, out, changed) = TwentyFortyEight::slide_row_left([2, 2, 4, 4]);
        assert_eq!(out, [4, 8, 0, 0]);
        assert_eq!(s, 12);
        assert!(changed);
    }

    #[test]
    fn slide_row_left_single_merge_per_step() {
        // 2 2 2 2 should become 4 4 0 0 (only adjacent pairs merge once).
        let (s, out, _) = TwentyFortyEight::slide_row_left([2, 2, 2, 2]);
        assert_eq!(out, [4, 4, 0, 0]);
        assert_eq!(s, 8);
    }

    #[test]
    fn slide_row_left_unchanged_returns_no_change() {
        let (_s, out, changed) = TwentyFortyEight::slide_row_left([2, 4, 8, 16]);
        assert_eq!(out, [2, 4, 8, 16]);
        assert!(!changed);
    }

    #[test]
    fn full_board_with_no_moves_is_lost() {
        let mut rng = Rng::from_seed(7);
        let mut g = TwentyFortyEight::new(&mut rng);
        // Fill grid with alternating 2/4 so no two adjacent tiles match.
        for r in 0..SIZE {
            for c in 0..SIZE {
                g.grid[r][c] = if (r + c) % 2 == 0 { 2 } else { 4 };
            }
        }
        assert!(g.check_lost());
    }

    #[test]
    fn reaching_2048_sets_won() {
        let mut rng = Rng::from_seed(8);
        let mut g = TwentyFortyEight::new(&mut rng);
        // Manually place two 1024 tiles next to each other and slide.
        g.grid = [[0; SIZE]; SIZE];
        g.grid[0][0] = 1024;
        g.grid[0][1] = 1024;
        g.try_move(MoveDir::Left, &mut rng);
        assert_eq!(g.phase, Phase::Won);
        assert!(g.score >= 2048);
    }
}
