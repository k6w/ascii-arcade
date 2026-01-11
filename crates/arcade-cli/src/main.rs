//! `arcade` — the ASCII Arcade command-line entry point.
//!
//! This binary is intentionally thin: subcommand parsing (`play`, `list`,
//! `scores`, `theme`, `doctor`, `export-saves`/`import-saves`) lives in
//! `commands/` and is added in Phase 5. For now it boots the runtime
//! directly with a placeholder hub screen so we can validate the engine
//! end-to-end as the rest of the system lands.

use std::io;

use arcade_core::{AppEvent, KeyCode};
use arcade_ui::ratatui::layout::{Alignment, Rect};
use arcade_ui::ratatui::style::{Color, Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use arcade_ui::ratatui::Frame;
use arcade_ui::{Runtime, RuntimeConfig, RuntimeCtx, Screen, ScreenOutcome};

/// Placeholder hub. Real hub state machine lands in Phase 4.
struct PlaceholderHub;

impl Screen for PlaceholderHub {
    fn handle_event(&mut self, event: &AppEvent, _ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        if let AppEvent::Key(k) = event {
            match k.code {
                KeyCode::Char('q' | 'Q') | KeyCode::Esc => return ScreenOutcome::Quit,
                KeyCode::Char('c') if k.modifiers.ctrl => return ScreenOutcome::Quit,
                _ => {}
            }
        }
        ScreenOutcome::Continue
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, _ctx: &mut RuntimeCtx<'_>) {
        let title = Line::from(vec![
            Span::styled(
                "  ASCII Arcade  ",
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!("  v{}", env!("CARGO_PKG_VERSION"))),
        ]);
        let body = vec![
            Line::raw(""),
            Line::raw("Foundation up. Hub, theme system, and game library are landing."),
            Line::raw("commit-by-commit on the rewrite branch."),
            Line::raw(""),
            Line::raw("Press Q or Esc to quit."),
        ];
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));
        let para = Paragraph::new(body)
            .block(block)
            .alignment(Alignment::Left)
            .wrap(Wrap { trim: false });
        frame.render_widget(para, area);
    }
}

fn main() -> io::Result<()> {
    let runtime = Runtime::new(RuntimeConfig::default())?;
    runtime.run(Box::new(PlaceholderHub))
}
