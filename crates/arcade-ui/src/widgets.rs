//! Shared chrome and board widgets.
//!
//! Every screen in the arcade — the hub and all twelve games — is drawn
//! inside the same frame: a full-bleed header bar, a centred content area,
//! and a footer bar of key hints. Putting that in one place means a game's
//! `render` only describes *its own board*, and a change to the arcade's
//! look lands everywhere at once.
//!
//! ```text
//! ┌─────────────────────────────────────────────────────────┐
//! │ ASCII ARCADE │ Tetris        score 1240 · lines 12 · L3  │  Chrome::header
//! │                                                         │
//! │                    ┌──────────┐  ┌────────┐             │  Board + Panel
//! │                    │          │  │  NEXT  │             │
//! │                    └──────────┘  └────────┘             │
//! │                                                         │
//! │ ←→ move   ␣ hard drop   x rotate   p pause   q quit      │  Chrome::footer
//! └─────────────────────────────────────────────────────────┘
//! ```
//!
//! Everything here paints through [`Token`]s, never literal colours, so a
//! theme switch reflows the whole arcade.

use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};
use ratatui::Frame;

use crate::runtime::RuntimeCtx;
use crate::settings::GlyphMode;
use crate::theme::{Theme, Token};
use crate::ColorTier;

/// Everything a widget needs to turn semantic intent into styled cells.
///
/// Built once per render from the [`RuntimeCtx`] and passed down, so no
/// widget has to re-derive the active colour tier or glyph mode.
#[derive(Debug, Clone, Copy)]
pub struct Ui<'a> {
    pub theme: &'a Theme,
    pub tier: ColorTier,
    pub glyphs: GlyphMode,
}

impl<'a> Ui<'a> {
    /// Derive the drawing context from the runtime context.
    #[must_use]
    pub fn new(ctx: &'a RuntimeCtx<'_>) -> Self {
        Self {
            theme: ctx.theme,
            tier: ctx.settings.color_override.resolve(ctx.capabilities.color),
            glyphs: ctx.settings.glyphs,
        }
    }

    /// Resolve a token to a colour.
    #[must_use]
    pub fn color(&self, token: Token) -> Color {
        self.theme.color(token, self.tier)
    }

    /// Foreground-only style for a token.
    #[must_use]
    pub fn fg(&self, token: Token) -> Style {
        Style::default().fg(self.color(token))
    }

    /// Bold foreground style for a token.
    #[must_use]
    pub fn bold(&self, token: Token) -> Style {
        self.fg(token).add_modifier(Modifier::BOLD)
    }

    /// Reversed "chip" style: token as background, page background as text.
    ///
    /// The `mono` palette leaves `Background` as `Color::Reset`, which would
    /// paint the label in the terminal's own foreground *on top of* the chip
    /// and make it vanish. There we fall back to `REVERSED`, which is how a
    /// terminal inverts a run natively and stays legible with no palette.
    #[must_use]
    pub fn chip(&self, token: Token) -> Style {
        let base = Style::default().add_modifier(Modifier::BOLD);
        if self.color(Token::Background) == Color::Reset {
            return base.fg(self.color(token)).add_modifier(Modifier::REVERSED);
        }
        base.fg(self.color(Token::Background)).bg(self.color(token))
    }

    /// True when the active glyph mode allows non-ASCII output.
    #[must_use]
    pub fn unicode(&self) -> bool {
        matches!(self.glyphs, GlyphMode::Unicode)
    }

    /// Pick between a Unicode and an ASCII spelling of the same thing.
    #[must_use]
    pub fn pick(&self, unicode: &'static str, ascii: &'static str) -> &'static str {
        if self.unicode() {
            unicode
        } else {
            ascii
        }
    }

    /// Border character set matching the active glyph mode.
    #[must_use]
    pub fn border_set(&self) -> border::Set {
        if self.unicode() {
            border::ROUNDED
        } else {
            border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            }
        }
    }
}

/// Paint the whole area in the theme's page background.
///
/// Without this the terminal's own background shows through and a theme is
/// only half-applied; with it, `arcade` looks the same in every terminal.
pub fn fill(frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
    frame.render_widget(
        Block::default().style(Style::default().bg(ui.color(Token::Background))),
        area,
    );
}

/// A `key`/`label` pair shown in the footer hint bar.
#[derive(Debug, Clone, Copy)]
pub struct Hint {
    pub key: &'static str,
    pub label: &'static str,
}

/// Build a hint. `Hint::new("␣", "hard drop")`.
#[must_use]
pub const fn hint(key: &'static str, label: &'static str) -> Hint {
    Hint { key, label }
}

/// A `label`/`value` pair shown in the header's stat run.
#[derive(Debug, Clone)]
pub struct Stat {
    pub label: &'static str,
    pub value: String,
    pub token: Token,
}

/// Build a neutral stat.
// Taking the value by move keeps call sites as `stat("score", self.score)`
// rather than `stat("score", &self.score)`; the values are all small Copy
// numbers or freshly-built strings.
#[allow(clippy::needless_pass_by_value)]
#[must_use]
pub fn stat(label: &'static str, value: impl ToString) -> Stat {
    Stat {
        label,
        value: value.to_string(),
        token: Token::Text,
    }
}

/// Build a stat highlighted with a specific token (e.g. a warning count).
#[allow(clippy::needless_pass_by_value)] // see `stat`
#[must_use]
pub fn stat_in(label: &'static str, value: impl ToString, token: Token) -> Stat {
    Stat {
        label,
        value: value.to_string(),
        token,
    }
}

/// The arcade's persistent frame: header bar, content area, footer bar.
#[derive(Debug, Default)]
pub struct Chrome<'a> {
    /// Screen name shown next to the wordmark, e.g. `"Tetris"`.
    pub title: &'a str,
    /// Right-aligned run of stats in the header.
    pub stats: Vec<Stat>,
    /// Key hints along the footer.
    pub hints: Vec<Hint>,
    /// Optional status word pinned to the right of the footer
    /// (`"PAUSED"`, `"GAME OVER"`), painted in the given token.
    pub status: Option<(String, Token)>,
}

impl<'a> Chrome<'a> {
    /// Start a chrome for the named screen.
    #[must_use]
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            ..Self::default()
        }
    }

    /// Replace the header stat run.
    #[must_use]
    pub fn stats(mut self, stats: Vec<Stat>) -> Self {
        self.stats = stats;
        self
    }

    /// Replace the footer hint run.
    #[must_use]
    pub fn hints(mut self, hints: Vec<Hint>) -> Self {
        self.hints = hints;
        self
    }

    /// Pin a status word to the right of the footer.
    #[must_use]
    pub fn status(mut self, text: impl Into<String>, token: Token) -> Self {
        self.status = Some((text.into(), token));
        self
    }

    /// Draw the frame and return the content rect between the two bars.
    ///
    /// The content rect is inset by one column on each side so nothing a
    /// game draws ever touches the terminal edge.
    pub fn render(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) -> Rect {
        fill(frame, area, ui);
        if area.height < 3 || area.width < 20 {
            return area;
        }
        let header = Rect { height: 1, ..area };
        let footer = Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..area
        };
        let content = Rect {
            x: area.x + 1,
            y: area.y + 2,
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(4),
        };

        self.render_header(frame, header, ui);
        self.render_footer(frame, footer, ui);
        content
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let bar = Style::default()
            .bg(ui.color(Token::Surface))
            .fg(ui.color(Token::Text));
        frame.render_widget(Block::default().style(bar), area);

        let mut left = vec![
            Span::styled(" ASCII ARCADE ", ui.chip(Token::Accent)),
            Span::styled("  ", bar),
        ];
        if !self.title.is_empty() {
            left.push(Span::styled(
                self.title.to_string(),
                bar.add_modifier(Modifier::BOLD),
            ));
        }
        let left_width: usize = left.iter().map(|s| s.content.chars().count()).sum();
        frame.render_widget(Paragraph::new(Line::from(left)), area);

        if self.stats.is_empty() {
            return;
        }
        let mut right: Vec<Span<'_>> = Vec::with_capacity(self.stats.len() * 4);
        for (i, s) in self.stats.iter().enumerate() {
            if i > 0 {
                right.push(Span::styled(
                    ui.pick("  ·  ", "  |  "),
                    Style::default()
                        .fg(ui.color(Token::Disabled))
                        .bg(ui.color(Token::Surface)),
                ));
            }
            right.push(Span::styled(
                format!("{} ", s.label),
                Style::default()
                    .fg(ui.color(Token::TextMuted))
                    .bg(ui.color(Token::Surface)),
            ));
            right.push(Span::styled(
                s.value.clone(),
                Style::default()
                    .fg(ui.color(s.token))
                    .bg(ui.color(Token::Surface))
                    .add_modifier(Modifier::BOLD),
            ));
        }
        let right_width: usize = right.iter().map(|s| s.content.chars().count()).sum();
        // Drop the stat run rather than overprint the title on narrow terminals.
        if left_width + right_width + 2 > area.width as usize {
            return;
        }
        right.push(Span::styled(" ", bar));
        // Draw into a right-hand sub-rect: a second full-width `Paragraph`
        // would re-`set_style` the whole bar and flatten the wordmark chip.
        let w = (right_width + 1) as u16;
        frame.render_widget(
            Paragraph::new(Line::from(right)).alignment(Alignment::Right),
            Rect {
                x: area.x + area.width - w,
                width: w,
                ..area
            },
        );
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let bar = Style::default()
            .bg(ui.color(Token::Surface))
            .fg(ui.color(Token::TextMuted));
        frame.render_widget(Block::default().style(bar), area);

        let mut spans = vec![Span::styled(" ", bar)];
        for h in &self.hints {
            // The bar is Surface; a key chip painted in the page Background
            // reads as recessed and keeps full text contrast. Using
            // `Disabled` here went invisible in themes where Disabled and
            // Surface are the same colour (Dracula).
            spans.push(Span::styled(
                format!(" {} ", h.key),
                Style::default()
                    .fg(ui.color(Token::Text))
                    .bg(ui.color(Token::Background))
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(format!(" {}   ", h.label), bar));
        }
        // Trim hints that would overflow: keep the leading ones, which are
        // ordered most-useful-first by every caller.
        let status_width = self
            .status
            .as_ref()
            .map_or(0, |(t, _)| t.chars().count() + 3);
        let budget = area.width as usize;
        let mut used = 0usize;
        let mut kept: Vec<Span<'_>> = Vec::with_capacity(spans.len());
        for s in spans {
            let w = s.content.chars().count();
            if used + w + status_width > budget {
                break;
            }
            used += w;
            kept.push(s);
        }
        frame.render_widget(Paragraph::new(Line::from(kept)), area);

        if let Some((text, token)) = &self.status {
            let chip = Line::from(vec![
                Span::styled(format!(" {text} "), ui.chip(*token)),
                Span::styled(" ", bar),
            ]);
            let w = status_width as u16;
            frame.render_widget(
                Paragraph::new(chip).alignment(Alignment::Right),
                Rect {
                    x: area.x + area.width.saturating_sub(w),
                    width: w,
                    ..area
                },
            );
        }
    }
}

/// A bordered, titled panel in the arcade's house style.
#[must_use]
pub fn panel<'a>(ui: &Ui<'_>, title: &'a str) -> Block<'a> {
    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_set(ui.border_set())
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ui.color(Token::Border)))
        .style(Style::default().bg(ui.color(Token::Background)));
    if !title.is_empty() {
        block = block.title(Line::from(vec![
            Span::raw(" "),
            Span::styled(
                title.to_string(),
                Style::default()
                    .fg(ui.color(Token::Accent))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
        ]));
    }
    block
}

/// Centre a `w × h` box inside `area`, clamped so it never overflows.
#[must_use]
pub fn center(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

/// Centre horizontally only, keeping `area`'s vertical extent.
#[must_use]
pub fn center_h(area: Rect, w: u16) -> Rect {
    let w = w.min(area.width);
    Rect {
        x: area.x + (area.width - w) / 2,
        width: w,
        ..area
    }
}

/// One painted board cell.
#[derive(Debug, Clone)]
pub struct Face {
    /// Text for the cell. Shorter than the board's `cell_w` is centred;
    /// longer is truncated.
    pub text: String,
    pub style: Style,
}

impl Face {
    /// A cell showing `text` in `style`.
    #[must_use]
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }

    /// An empty cell filled with `bg`.
    #[must_use]
    pub fn blank(bg: Color) -> Self {
        Self {
            text: String::new(),
            style: Style::default().bg(bg),
        }
    }
}

/// A grid of fixed-size cells with an optional border.
///
/// `cell_w` is the payoff: terminal cells are about twice as tall as they
/// are wide, so a board drawn one character per cell renders squashed.
/// Two characters per cell gives Snake, Life, Minesweeper and friends
/// roughly square cells and a much more substantial board.
#[derive(Debug, Clone, Copy)]
pub struct Board {
    pub cols: u16,
    pub rows: u16,
    pub cell_w: u16,
    pub cell_h: u16,
    /// Cells of empty space between neighbouring cells, in the board's own
    /// background. Turns a solid block of colour into discrete tiles.
    pub gap: u16,
    pub bordered: bool,
}

impl Board {
    /// A bordered board of `cols × rows` cells, each `cell_w` chars wide.
    #[must_use]
    pub const fn new(cols: u16, rows: u16, cell_w: u16) -> Self {
        Self {
            cols,
            rows,
            cell_w,
            cell_h: 1,
            gap: 0,
            bordered: true,
        }
    }

    /// Taller cells, for boards with few rows (Connect Four, Reversi).
    #[must_use]
    pub const fn cell_h(mut self, h: u16) -> Self {
        self.cell_h = h;
        self
    }

    /// Separate cells by `gap` blank cells in both directions.
    #[must_use]
    pub const fn gap(mut self, gap: u16) -> Self {
        self.gap = gap;
        self
    }

    /// Drop the border (for boards that sit inside another panel).
    #[must_use]
    pub const fn borderless(mut self) -> Self {
        self.bordered = false;
        self
    }

    /// Total width in terminal columns, border included.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.cols * self.cell_w
            + self.cols.saturating_sub(1) * self.gap
            + if self.bordered { 2 } else { 0 }
    }

    /// Total height in terminal rows, border included.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.rows * self.cell_h
            + self.rows.saturating_sub(1) * self.gap
            + if self.bordered { 2 } else { 0 }
    }

    /// Draw the board at `area`'s top-left, calling `paint(col, row)` once
    /// per cell. `area` should be at least [`Board::width`] × [`Board::height`].
    pub fn render<F>(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        ui: &Ui<'_>,
        title: &str,
        mut paint: F,
    ) where
        F: FnMut(u16, u16) -> Face,
    {
        let inner = if self.bordered {
            let block = panel(ui, title);
            let inner = block.inner(area);
            frame.render_widget(block, area);
            inner
        } else {
            area
        };

        let gap_span = |n: u16| Span::raw(" ".repeat(usize::from(n)));
        let mut lines: Vec<Line<'_>> = Vec::with_capacity(usize::from(self.height()));
        // A tall cell shows its label on the middle sub-row only; the rest
        // carry the fill so the tile reads as one block, not a stack.
        let label_row = self.cell_h / 2;
        for row in 0..self.rows {
            let faces: Vec<Face> = (0..self.cols).map(|col| paint(col, row)).collect();
            for sub in 0..self.cell_h {
                let mut spans: Vec<Span<'_>> = Vec::with_capacity(usize::from(self.cols) * 2);
                for (i, face) in faces.iter().enumerate() {
                    if i > 0 && self.gap > 0 {
                        spans.push(gap_span(self.gap));
                    }
                    let text = if sub == label_row {
                        face.text.as_str()
                    } else {
                        ""
                    };
                    spans.push(Span::styled(pad_center(text, self.cell_w), face.style));
                }
                lines.push(Line::from(spans));
            }
            if row + 1 < self.rows {
                for _ in 0..self.gap {
                    lines.push(Line::raw(""));
                }
            }
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

/// Centre `text` in a `width`-column field, truncating if it does not fit.
#[must_use]
pub fn pad_center(text: &str, width: u16) -> String {
    let w = usize::from(width);
    let n = text.chars().count();
    if n >= w {
        return text.chars().take(w).collect();
    }
    let left = (w - n) / 2;
    let right = w - n - left;
    format!(
        "{:left$}{text}{:right$}",
        "",
        "",
        left = left,
        right = right
    )
}

/// A centred modal box — pause, game over, win, help.
///
/// Games used to signal these states with a line of footer text, which is
/// easy to miss mid-game. A dimmed overlay is unmissable and gives the
/// available actions somewhere obvious to live.
#[derive(Debug)]
pub struct Overlay<'a> {
    pub title: &'a str,
    pub token: Token,
    pub lines: Vec<Line<'a>>,
    pub width: u16,
}

impl<'a> Overlay<'a> {
    /// A modal titled `title`, tinted with `token`.
    #[must_use]
    pub fn new(title: &'a str, token: Token) -> Self {
        Self {
            title,
            token,
            lines: Vec::new(),
            width: 44,
        }
    }

    /// Append a plain, centred line of body text.
    #[must_use]
    pub fn line(mut self, text: impl Into<String>, style: Style) -> Self {
        self.lines
            .push(Line::from(Span::styled(text.into(), style)));
        self
    }

    /// Append a pre-built line.
    #[must_use]
    pub fn raw(mut self, line: Line<'a>) -> Self {
        self.lines.push(line);
        self
    }

    /// Override the modal width.
    #[must_use]
    pub const fn width(mut self, w: u16) -> Self {
        self.width = w;
        self
    }

    /// Draw the modal centred in `area`.
    pub fn render(self, frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>) {
        let h = self.lines.len() as u16 + 4;
        let rect = center(area, self.width, h);
        frame.render_widget(Clear, rect);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_set(ui.border_set())
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(ui.color(self.token)))
            .style(Style::default().bg(ui.color(Token::Surface)))
            .padding(Padding::symmetric(2, 1))
            .title(Line::from(vec![
                Span::raw(" "),
                Span::styled(format!(" {} ", self.title), ui.chip(self.token)),
                Span::raw(" "),
            ]))
            .title_alignment(Alignment::Center);

        let body = Paragraph::new(self.lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .block(block);
        frame.render_widget(body, rect);
    }
}

/// Render a "terminal too small" notice and report whether it fired.
///
/// Games call this first; if it returns `true` they skip their own drawing,
/// so a cramped window shows a clear instruction instead of a mangled board.
pub fn too_small(frame: &mut Frame<'_>, area: Rect, ui: &Ui<'_>, need_w: u16, need_h: u16) -> bool {
    if area.width >= need_w && area.height >= need_h {
        return false;
    }
    fill(frame, area, ui);
    let msg = vec![
        Line::from(Span::styled("Terminal too small", ui.bold(Token::Warning))),
        Line::raw(""),
        Line::from(Span::styled(
            format!(
                "need {need_w}×{need_h}, have {}×{}",
                area.width, area.height
            ),
            ui.fg(Token::TextMuted),
        )),
        Line::from(Span::styled("resize to continue", ui.fg(Token::TextMuted))),
    ];
    let rect = center(area, 34.min(area.width), 4.min(area.height));
    frame.render_widget(Paragraph::new(msg).alignment(Alignment::Center), rect);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_center_centres_and_truncates() {
        assert_eq!(pad_center("x", 3), " x ");
        assert_eq!(pad_center("ab", 4), " ab ");
        assert_eq!(pad_center("", 2), "  ");
        assert_eq!(pad_center("abcd", 2), "ab");
        // Odd remainder biases left, matching the visual weight of a cursor.
        assert_eq!(pad_center("a", 4), " a  ");
    }

    #[test]
    fn board_dimensions_account_for_border() {
        let b = Board::new(10, 20, 2);
        assert_eq!(b.width(), 22);
        assert_eq!(b.height(), 22);
        assert_eq!(b.borderless().width(), 20);
        assert_eq!(Board::new(7, 6, 4).cell_h(2).height(), 14);
    }

    #[test]
    fn board_gaps_land_between_cells_only() {
        // 4 tiles of 8 + 3 gaps of 1 + 2 border columns.
        let b = Board::new(4, 4, 8).cell_h(3).gap(1);
        assert_eq!(b.width(), 4 * 8 + 3 + 2);
        assert_eq!(b.height(), 4 * 3 + 3 + 2);
        // A single-cell board has no interior gap to add.
        assert_eq!(Board::new(1, 1, 4).gap(3).width(), 6);
    }

    #[test]
    fn center_clamps_to_area() {
        let area = Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        assert_eq!(
            center(area, 4, 2),
            Rect {
                x: 3,
                y: 4,
                width: 4,
                height: 2
            }
        );
        // Oversized boxes are clamped, never negative-offset.
        assert_eq!(center(area, 40, 40), area);
    }

    #[test]
    fn center_h_keeps_vertical_extent() {
        let area = Rect {
            x: 2,
            y: 5,
            width: 20,
            height: 8,
        };
        let r = center_h(area, 10);
        assert_eq!((r.x, r.y, r.width, r.height), (7, 5, 10, 8));
    }
}
