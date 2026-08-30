//! Cell-accurate SVG export for a rendered ratatui [`Buffer`].
//!
//! Every screenshot in `docs/screenshots/` is produced from a real render
//! pass, not a hand-drawn mockup: the same `Screen::render` the arcade runs
//! at 60 fps draws into a `TestBackend`, and this module turns the resulting
//! cell grid into vector art.
//!
//! Two tricks keep the output faithful to a real terminal:
//!
//! - background runs become `<rect>`s, so contiguous fills tile seamlessly;
//! - full-block glyphs (`█`) become `<rect>`s too, which removes the hairline
//!   seams a font would otherwise leave between adjacent blocks;
//! - every text run carries `textLength`, so the grid stays aligned even when
//!   the viewer substitutes a different monospace font.

use std::fmt::Write as _;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

/// Width of one terminal cell, in SVG user units.
const CELL_W: f32 = 9.0;
/// Height of one terminal cell, in SVG user units.
const CELL_H: f32 = 19.0;
/// Font size for cell text.
const FONT_SIZE: f32 = 15.0;
/// Baseline offset inside a cell.
const BASELINE: f32 = 14.4;
/// Padding between the window frame and the terminal grid.
const PAD: f32 = 18.0;
/// Height of the faux title bar.
const TITLEBAR: f32 = 34.0;

const FONT_STACK: &str = "'JetBrains Mono','Fira Code','SF Mono',Menlo,Consolas,\
'DejaVu Sans Mono','Liberation Mono',monospace";

/// Chrome + palette settings for one exported screenshot.
#[derive(Debug, Clone)]
pub struct Frame {
    /// Text shown centred in the title bar.
    pub title: String,
    /// Page background behind the window frame.
    pub page: String,
    /// Terminal background, used for `Color::Reset` backgrounds.
    pub bg: String,
    /// Terminal foreground, used for `Color::Reset` foregrounds.
    pub fg: String,
}

/// Render `buf` to a standalone SVG document.
#[must_use]
pub fn render(buf: &Buffer, frame: &Frame) -> String {
    let cols = f32::from(buf.area.width);
    let rows = f32::from(buf.area.height);
    let term_w = cols * CELL_W;
    let term_h = rows * CELL_H;
    let w = term_w + PAD * 2.0;
    let h = term_h + PAD * 2.0 + TITLEBAR;

    let mut s = String::with_capacity(64 * 1024);
    let _ = write!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}" font-family="{FONT_STACK}" font-size="{FONT_SIZE}">"#
    );

    // Window frame: page ground, then title bar, then the terminal field.
    let _ = write!(
        s,
        r#"<rect width="{w:.0}" height="{h:.0}" rx="12" fill="{page}"/>"#,
        page = frame.page
    );
    let _ = write!(
        s,
        r#"<rect x="0.5" y="0.5" width="{:.0}" height="{:.0}" rx="11.5" fill="none" stroke="{}" stroke-opacity="0.16"/>"#,
        w - 1.0,
        h - 1.0,
        frame.fg
    );
    // Traffic lights — three flat dots, no gloss.
    for (i, color) in ["#ff5f57", "#febc2e", "#28c840"].iter().enumerate() {
        let cx = 20.0 + 18.0 * i as f32;
        let _ = write!(
            s,
            r#"<circle cx="{cx:.0}" cy="17" r="5.5" fill="{color}"/>"#
        );
    }
    let _ = write!(
        s,
        r#"<text x="{:.1}" y="22" text-anchor="middle" font-size="12.5" fill="{}" fill-opacity="0.6">{}</text>"#,
        w / 2.0,
        frame.fg,
        escape(&frame.title)
    );
    let _ = write!(
        s,
        r#"<rect x="{PAD}" y="{y:.0}" width="{term_w:.0}" height="{term_h:.0}" fill="{bg}"/>"#,
        y = TITLEBAR + PAD - PAD,
        bg = frame.bg
    );

    let ox = PAD;
    let oy = TITLEBAR;

    // Pass 1 — background rectangles, merged into horizontal runs.
    for y in 0..buf.area.height {
        let mut run_start = 0u16;
        let mut run_color: Option<String> = None;
        for x in 0..=buf.area.width {
            let color = if x == buf.area.width {
                None
            } else {
                bg_of(cell(buf, x, y), frame).filter(|c| *c != frame.bg)
            };
            if color != run_color {
                if let Some(prev) = run_color.take() {
                    emit_rect(&mut s, ox, oy, run_start, x - run_start, y, &prev);
                }
                run_start = x;
                run_color = color;
            }
        }
    }

    // Pass 2 — full-block glyphs as rects, so solid shapes have no seams.
    for y in 0..buf.area.height {
        let mut run_start = 0u16;
        let mut run_color: Option<String> = None;
        for x in 0..=buf.area.width {
            let color = if x == buf.area.width {
                None
            } else {
                let c = cell(buf, x, y);
                (c.symbol() == "\u{2588}")
                    .then(|| fg_of(c, frame))
                    .flatten()
            };
            if color != run_color {
                if let Some(prev) = run_color.take() {
                    emit_rect(&mut s, ox, oy, run_start, x - run_start, y, &prev);
                }
                run_start = x;
                run_color = color;
            }
        }
    }

    // Pass 3 — text runs, grouped by identical style.
    for y in 0..buf.area.height {
        let mut run: Vec<&str> = Vec::new();
        let mut run_start = 0u16;
        let mut run_style: Option<TextStyle> = None;
        for x in 0..=buf.area.width {
            let here = if x == buf.area.width {
                None
            } else {
                let c = cell(buf, x, y);
                let sym = c.symbol();
                // Blanks and blocks are already painted by passes 1 and 2.
                if sym.trim().is_empty() || sym == "\u{2588}" {
                    None
                } else {
                    Some((TextStyle::of(c, frame), sym))
                }
            };
            match here {
                Some((style, sym)) if run_style.as_ref() == Some(&style) => run.push(sym),
                other => {
                    if let (Some(style), false) = (run_style.take(), run.is_empty()) {
                        emit_text(&mut s, ox, oy, run_start, y, &run, &style);
                    }
                    run.clear();
                    if let Some((style, sym)) = other {
                        run_start = x;
                        run_style = Some(style);
                        run.push(sym);
                    }
                }
            }
        }
    }

    s.push_str("</svg>");
    s
}

fn cell(buf: &Buffer, x: u16, y: u16) -> &ratatui::buffer::Cell {
    &buf[(buf.area.x + x, buf.area.y + y)]
}

/// Effective foreground for a cell, with `REVERSED` applied.
///
/// Terminals swap the pair at draw time, and the *defaults* swap with them:
/// a `Color::Reset` that arrives in the foreground slot via reversal means
/// "the terminal's background", not its text colour. Getting that wrong is
/// what made reversed runs in the `mono` palette render invisible.
fn fg_of(c: &ratatui::buffer::Cell, frame: &Frame) -> Option<String> {
    if c.modifier.contains(Modifier::REVERSED) {
        resolve(c.bg, &frame.bg)
    } else {
        resolve(c.fg, &frame.fg)
    }
}

/// Effective background for a cell, with `REVERSED` applied.
fn bg_of(c: &ratatui::buffer::Cell, frame: &Frame) -> Option<String> {
    if c.modifier.contains(Modifier::REVERSED) {
        resolve(c.fg, &frame.fg)
    } else {
        resolve(c.bg, &frame.bg)
    }
}

fn emit_rect(s: &mut String, ox: f32, oy: f32, col: u16, span: u16, row: u16, color: &str) {
    let _ = write!(
        s,
        r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{color}"/>"#,
        ox + f32::from(col) * CELL_W,
        oy + f32::from(row) * CELL_H,
        f32::from(span) * CELL_W,
        CELL_H,
    );
}

fn emit_text(s: &mut String, ox: f32, oy: f32, col: u16, row: u16, run: &[&str], st: &TextStyle) {
    let text: String = run.concat();
    let len = run.len() as f32 * CELL_W;
    let _ = write!(
        s,
        r#"<text x="{:.1}" y="{:.1}" textLength="{len:.1}" lengthAdjust="spacingAndGlyphs" fill="{}""#,
        ox + f32::from(col) * CELL_W,
        oy + f32::from(row) * CELL_H + BASELINE,
        st.fg,
    );
    if st.bold {
        s.push_str(r#" font-weight="700""#);
    }
    if st.italic {
        s.push_str(r#" font-style="italic""#);
    }
    if st.dim {
        s.push_str(r#" fill-opacity="0.55""#);
    }
    if st.underline {
        s.push_str(r#" text-decoration="underline""#);
    }
    let _ = write!(s, ">{}</text>", escape(&text));
}

#[derive(Debug, PartialEq, Eq)]
struct TextStyle {
    fg: String,
    bold: bool,
    italic: bool,
    dim: bool,
    underline: bool,
}

impl TextStyle {
    fn of(c: &ratatui::buffer::Cell, frame: &Frame) -> Self {
        Self {
            fg: fg_of(c, frame).unwrap_or_else(|| frame.fg.clone()),
            bold: c.modifier.contains(Modifier::BOLD),
            italic: c.modifier.contains(Modifier::ITALIC),
            dim: c.modifier.contains(Modifier::DIM),
            underline: c.modifier.contains(Modifier::UNDERLINED),
        }
    }
}

/// Map a ratatui [`Color`] to a CSS color string. `Reset` resolves to the
/// caller's default so themes that lean on the terminal's own colors still
/// export something sensible.
fn resolve(color: Color, default: &str) -> Option<String> {
    let hex = |rgb: (u8, u8, u8)| Some(format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2));
    match color {
        Color::Reset => Some(default.to_string()),
        Color::Rgb(r, g, b) => hex((r, g, b)),
        Color::Indexed(i) => hex(xterm256(i)),
        Color::Black => hex((0x28, 0x28, 0x28)),
        Color::Red => hex((0xcc, 0x24, 0x1d)),
        Color::Green => hex((0x98, 0x97, 0x1a)),
        Color::Yellow => hex((0xd7, 0x99, 0x21)),
        Color::Blue => hex((0x45, 0x85, 0x88)),
        Color::Magenta => hex((0xb1, 0x62, 0x86)),
        Color::Cyan => hex((0x68, 0x9d, 0x6a)),
        Color::Gray => hex((0xa8, 0x99, 0x84)),
        Color::DarkGray => hex((0x66, 0x5c, 0x54)),
        Color::LightRed => hex((0xfb, 0x49, 0x34)),
        Color::LightGreen => hex((0xb8, 0xbb, 0x26)),
        Color::LightYellow => hex((0xfa, 0xbd, 0x2f)),
        Color::LightBlue => hex((0x83, 0xa5, 0x98)),
        Color::LightMagenta => hex((0xd3, 0x86, 0x9b)),
        Color::LightCyan => hex((0x8e, 0xc0, 0x7c)),
        Color::White => hex((0xeb, 0xdb, 0xb2)),
    }
}

/// Standard xterm-256 palette: 16 ANSI, a 6×6×6 cube, then 24 greys.
fn xterm256(i: u8) -> (u8, u8, u8) {
    const ANSI: [(u8, u8, u8); 16] = [
        (0x00, 0x00, 0x00),
        (0x80, 0x00, 0x00),
        (0x00, 0x80, 0x00),
        (0x80, 0x80, 0x00),
        (0x00, 0x00, 0x80),
        (0x80, 0x00, 0x80),
        (0x00, 0x80, 0x80),
        (0xc0, 0xc0, 0xc0),
        (0x80, 0x80, 0x80),
        (0xff, 0x00, 0x00),
        (0x00, 0xff, 0x00),
        (0xff, 0xff, 0x00),
        (0x00, 0x00, 0xff),
        (0xff, 0x00, 0xff),
        (0x00, 0xff, 0xff),
        (0xff, 0xff, 0xff),
    ];
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match i {
        0..=15 => ANSI[i as usize],
        16..=231 => {
            let n = i - 16;
            (
                LEVELS[(n / 36) as usize],
                LEVELS[(n / 6 % 6) as usize],
                LEVELS[(n % 6) as usize],
            )
        }
        _ => {
            let v = 8 + 10 * (i - 232);
            (v, v, v)
        }
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_cube_and_greys() {
        assert_eq!(xterm256(0), (0, 0, 0));
        assert_eq!(xterm256(196), (255, 0, 0));
        assert_eq!(xterm256(231), (255, 255, 255));
        assert_eq!(xterm256(232), (8, 8, 8));
        assert_eq!(xterm256(255), (238, 238, 238));
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(escape("a<b&c\">"), "a&lt;b&amp;c&quot;&gt;");
    }

    #[test]
    fn reset_falls_back_to_default() {
        assert_eq!(resolve(Color::Reset, "#123456").as_deref(), Some("#123456"));
        assert_eq!(
            resolve(Color::Rgb(1, 2, 3), "#000").as_deref(),
            Some("#010203")
        );
    }
}
