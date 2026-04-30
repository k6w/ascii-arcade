//! Snake — the canonical demo game.
//!
//! Toroidal 32x18 board, 12 Hz fixed step (~83ms per move), arrows / WASD /
//! vim hjkl all wired through the keymap to the same MoveDirection actions.
//! Eating food grows the snake and adds 10 points. Hitting yourself ends
//! the game. P pauses, R restarts on game-over, Q quits to the hub.
//!
//! Renders entirely through theme [`Token`]s — a global re-skin or
//! colorblind-palette switch reflows the whole board automatically.

use std::collections::VecDeque;
use std::num::NonZeroU32;

use arcade_core::score::HighScore;
use arcade_core::{Action, AppEvent, KeyCode, SessionResult};
use arcade_ui::glyph::common as g;
use arcade_ui::glyph::Glyph;
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use arcade_ui::ratatui::style::{Color, Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::{RuntimeCtx, Screen, ScreenOutcome};

const BOARD_W: u16 = 32;
const BOARD_H: u16 = 18;
const TICK_HZ: u32 = 12;

const HEAD_GLYPH: Glyph = Glyph::new("◉", "@");
const BODY_GLYPH: Glyph = Glyph::new("●", "o");
const FOOD_GLYPH: Glyph = Glyph::new("◆", "*");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn opposite(self) -> Self {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Point {
    x: i16,
    y: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Paused,
    Dead,
}

/// Snake game state. Public via `Snake::new` so `arcade-cli` and the
/// future hub registry can construct one.
#[derive(Debug)]
pub struct Snake {
    body: VecDeque<Point>,
    dir: Dir,
    pending_dir: Option<Dir>,
    food: Point,
    score: i64,
    seed: u64,
    phase: Phase,
    /// True once a final score has been written to State for this run.
    recorded: bool,
}

impl Snake {
    /// Build a fresh game seeded from the supplied RNG. Initial state:
    /// 4-segment snake near the center, food placed at random.
    pub fn new(rng: &mut arcade_core::Rng) -> Self {
        let mut body = VecDeque::new();
        let cx = i16::try_from(BOARD_W).unwrap_or(0) / 2;
        let cy = i16::try_from(BOARD_H).unwrap_or(0) / 2;
        for i in 0..4 {
            body.push_back(Point { x: cx - i, y: cy });
        }
        let seed = rng.seed();
        let mut s = Self {
            body,
            dir: Dir::Right,
            pending_dir: None,
            food: Point { x: 0, y: 0 },
            score: 0,
            seed,
            phase: Phase::Playing,
            recorded: false,
        };
        s.place_food(rng);
        s
    }

    fn place_food(&mut self, rng: &mut arcade_core::Rng) {
        loop {
            let x = i16::try_from(rng.range_u32(0, u32::from(BOARD_W))).unwrap_or(0);
            let y = i16::try_from(rng.range_u32(0, u32::from(BOARD_H))).unwrap_or(0);
            let p = Point { x, y };
            if !self.body.iter().any(|s| *s == p) {
                self.food = p;
                return;
            }
        }
    }

    fn try_set_dir(&mut self, next: Dir) {
        // Don't allow reversing onto the segment immediately behind the head.
        if self.dir.opposite() == next {
            return;
        }
        self.pending_dir = Some(next);
    }

    fn advance(&mut self, rng: &mut arcade_core::Rng) {
        if self.phase != Phase::Playing {
            return;
        }
        if let Some(d) = self.pending_dir.take() {
            self.dir = d;
        }
        let head = *self.body.front().expect("non-empty body");
        let mut next = head;
        match self.dir {
            Dir::Up => next.y -= 1,
            Dir::Down => next.y += 1,
            Dir::Left => next.x -= 1,
            Dir::Right => next.x += 1,
        }
        let w = i16::try_from(BOARD_W).unwrap_or(0);
        let h = i16::try_from(BOARD_H).unwrap_or(0);
        next.x = (next.x + w) % w;
        next.y = (next.y + h) % h;

        // Self-collision: the tail moves out of the way each step *unless*
        // we just ate, so check against everything except the very last
        // segment (which will be popped if no food).
        let about_to_eat = next == self.food;
        let collide = if about_to_eat {
            self.body.iter().any(|s| *s == next)
        } else {
            self.body.iter().take(self.body.len().saturating_sub(1)).any(|s| *s == next)
        };
        if collide {
            self.phase = Phase::Dead;
            return;
        }

        self.body.push_front(next);
        if about_to_eat {
            self.score += 10;
            self.place_food(rng);
        } else {
            self.body.pop_back();
        }
    }

    fn restart(&mut self, rng: &mut arcade_core::Rng) {
        *self = Self::new(rng);
    }
}

impl Screen for Snake {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        NonZeroU32::new(TICK_HZ)
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        // Quit-arcade always works (Ctrl+C) — pops past every screen.
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            self.record_if_due(ctx);
            return ScreenOutcome::Quit;
        }
        // Translate via keymap (scope = "snake", falling back to default).
        if let Some(action) = ctx.keymap.resolve("snake", *k) {
            return apply_action(self, action, ctx);
        }
        // Direct fallbacks for the small set of unbound keys.
        if let KeyCode::Char(c) = k.code {
            match c.to_ascii_lowercase() {
                'q' => {
                    self.record_if_due(ctx);
                    return ScreenOutcome::Pop;
                }
                'p' => self.toggle_pause(),
                'r' if self.phase == Phase::Dead => self.restart(ctx.rng),
                _ => {}
            }
        }
        ScreenOutcome::Continue
    }

    fn update(
        &mut self,
        _tick: arcade_core::Tick,
        ctx: &mut RuntimeCtx<'_>,
    ) -> ScreenOutcome {
        let was_alive = self.phase == Phase::Playing;
        self.advance(ctx.rng);
        if was_alive && self.phase == Phase::Dead {
            self.record_if_due(ctx);
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);
        let mode = ctx.settings.glyphs;

        // Outer frame.
        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Snake ",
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
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(BOARD_H + 2), Constraint::Length(2)])
            .split(inner);
        let board_area = chunks[0];
        let hud_area = chunks[1];

        // Build the board as a stack of styled lines.
        let bw = usize::from(BOARD_W);
        let bh = usize::from(BOARD_H);
        let mut grid: Vec<Vec<Span<'_>>> = (0..bh)
            .map(|_| {
                (0..bw)
                    .map(|_| {
                        Span::styled(
                            g::EMPTY.pick(mode),
                            Style::default().bg(theme.color(Token::Surface, tier)),
                        )
                    })
                    .collect()
            })
            .collect();

        // Food.
        if let (Ok(fx), Ok(fy)) = (usize::try_from(self.food.x), usize::try_from(self.food.y)) {
            if fy < bh && fx < bw {
                grid[fy][fx] = Span::styled(
                    FOOD_GLYPH.pick(mode),
                    Style::default()
                        .fg(theme.color(Token::Hazard, tier))
                        .bg(theme.color(Token::Surface, tier))
                        .add_modifier(Modifier::BOLD),
                );
            }
        }

        // Body — head highlighted with Accent, rest with Success.
        for (i, seg) in self.body.iter().enumerate() {
            if let (Ok(sx), Ok(sy)) = (usize::try_from(seg.x), usize::try_from(seg.y)) {
                if sy < bh && sx < bw {
                    let (fg, glyph) = if i == 0 {
                        (theme.color(Token::Accent, tier), HEAD_GLYPH)
                    } else {
                        (theme.color(Token::Success, tier), BODY_GLYPH)
                    };
                    grid[sy][sx] = Span::styled(
                        glyph.pick(mode),
                        Style::default()
                            .fg(fg)
                            .bg(theme.color(Token::Surface, tier))
                            .add_modifier(Modifier::BOLD),
                    );
                }
            }
        }

        let lines: Vec<Line<'_>> = grid.into_iter().map(Line::from).collect();
        let board = Paragraph::new(lines).alignment(Alignment::Center);
        frame.render_widget(board, board_area);

        // HUD line below the board.
        let hud_text = match self.phase {
            Phase::Playing => "[ arrows / WASD / hjkl move  ·  P pause  ·  Q quit ]".to_string(),
            Phase::Paused => "[ PAUSED — press P to resume ]".to_string(),
            Phase::Dead => format!(
                "[ GAME OVER — score {}  ·  R restart  ·  Q quit ]",
                self.score
            ),
        };
        let hud_color = match self.phase {
            Phase::Playing => theme.color(Token::TextMuted, tier),
            Phase::Paused => theme.color(Token::Warning, tier),
            Phase::Dead => theme.color(Token::Hazard, tier),
        };
        let hud = Paragraph::new(hud_text)
            .style(Style::default().fg(hud_color))
            .alignment(Alignment::Center);
        frame.render_widget(hud, hud_area);

        // Suppress unused-warning when Color isn't otherwise referenced.
        let _ = Color::Reset;
    }
}

impl Snake {
    fn toggle_pause(&mut self) {
        self.phase = match self.phase {
            Phase::Playing => Phase::Paused,
            Phase::Paused => Phase::Playing,
            Phase::Dead => Phase::Dead,
        };
    }

    /// Record the run's score in persistent state, exactly once. Called
    /// from the quit/pop paths and on game-over auto-record.
    fn record_if_due(&mut self, ctx: &mut RuntimeCtx<'_>) {
        if self.recorded {
            return;
        }
        if self.score == 0 && self.phase != Phase::Dead {
            // Don't pollute leaderboards with zero-score "I just opened it" noise.
            return;
        }
        let result = if self.phase == Phase::Dead {
            SessionResult::Lost
        } else {
            // Player quit mid-run; record the score they achieved as a Loss
            // so it counts toward stats but doesn't masquerade as a win.
            SessionResult::Lost
        };
        let mut entry = HighScore::anonymous(self.score, result);
        entry.seed = Some(self.seed);
        ctx.state.record_session("snake", entry);
        *ctx.state_dirty = true;
        self.recorded = true;
    }
}

fn apply_action(snake: &mut Snake, action: Action, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
    match action {
        Action::MoveUp => snake.try_set_dir(Dir::Up),
        Action::MoveDown => snake.try_set_dir(Dir::Down),
        Action::MoveLeft => snake.try_set_dir(Dir::Left),
        Action::MoveRight => snake.try_set_dir(Dir::Right),
        Action::Pause => snake.toggle_pause(),
        Action::Restart if snake.phase == Phase::Dead => snake.restart(ctx.rng),
        Action::QuitGame => {
            snake.record_if_due(ctx);
            return ScreenOutcome::Pop;
        }
        Action::QuitArcade => {
            snake.record_if_due(ctx);
            return ScreenOutcome::Quit;
        }
        _ => {}
    }
    ScreenOutcome::Continue
}

/// Convenience constructor returning a boxed Screen for the runtime.
pub fn boxed(rng: &mut arcade_core::Rng) -> Box<dyn Screen> {
    Box::new(Snake::new(rng))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arcade_core::Rng;

    #[test]
    fn fresh_snake_has_four_segments_and_score_zero() {
        let mut rng = Rng::from_seed(1);
        let s = Snake::new(&mut rng);
        assert_eq!(s.body.len(), 4);
        assert_eq!(s.score, 0);
        assert_eq!(s.phase, Phase::Playing);
    }

    #[test]
    fn cannot_reverse_into_self() {
        let mut rng = Rng::from_seed(2);
        let mut s = Snake::new(&mut rng);
        assert_eq!(s.dir, Dir::Right);
        s.try_set_dir(Dir::Left); // 180° — should be ignored
        s.advance(&mut rng);
        // Direction stays Right.
        assert_eq!(s.dir, Dir::Right);
    }

    #[test]
    fn turning_works_perpendicularly() {
        let mut rng = Rng::from_seed(3);
        let mut s = Snake::new(&mut rng);
        s.try_set_dir(Dir::Up);
        s.advance(&mut rng);
        assert_eq!(s.dir, Dir::Up);
    }

    #[test]
    fn eating_food_grows_and_scores() {
        let mut rng = Rng::from_seed(4);
        let mut s = Snake::new(&mut rng);
        // Force food directly in front of the head.
        let head = *s.body.front().unwrap();
        s.food = Point { x: head.x + 1, y: head.y };
        let len_before = s.body.len();
        s.advance(&mut rng);
        assert_eq!(s.body.len(), len_before + 1);
        assert_eq!(s.score, 10);
    }

    #[test]
    fn toroidal_wrap_x() {
        let mut rng = Rng::from_seed(5);
        let mut s = Snake::new(&mut rng);
        // Move head to the east edge and step right — should wrap to x=0.
        let mut head = *s.body.front().unwrap();
        let w = i16::try_from(BOARD_W).unwrap();
        head.x = w - 1;
        // Replace the body so the head is at the right edge.
        s.body.clear();
        for i in 0..4 {
            s.body.push_back(Point { x: head.x - i, y: head.y });
        }
        s.dir = Dir::Right;
        s.advance(&mut rng);
        assert_eq!(s.body.front().unwrap().x, 0);
    }

    #[test]
    fn pause_toggles() {
        let mut rng = Rng::from_seed(6);
        let mut s = Snake::new(&mut rng);
        s.toggle_pause();
        assert_eq!(s.phase, Phase::Paused);
        // Advance does nothing when paused.
        let head_before = *s.body.front().unwrap();
        s.advance(&mut rng);
        assert_eq!(*s.body.front().unwrap(), head_before);
        s.toggle_pause();
        assert_eq!(s.phase, Phase::Playing);
    }
}
