//! `arcade-shots` — renders arcade screens headlessly and writes SVG
//! screenshots to `docs/screenshots/`.
//!
//! Screens are driven exactly as the real runtime drives them: a scripted
//! sequence of key events and fixed-step ticks, then one `render` pass into a
//! `TestBackend`. Because every scene pins an RNG seed, re-running this tool
//! reproduces byte-identical output — screenshots can be regenerated in CI
//! and diffed like any other artifact.
//!
//! ```sh
//! cargo run -p arcade-shots            # write every scene
//! cargo run -p arcade-shots -- hub     # write scenes matching "hub"
//! ```

mod svg;

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use arcade_core::{AppEvent, FrameTime, KeyCode, KeyEvent, KeyModifiers, Rng, Tick};
use arcade_games::registry::GAMES;
use arcade_ui::persistence::State;
use arcade_ui::runtime::{RuntimeCtx, Screen, ScreenOutcome};
use arcade_ui::theme::Token;
use arcade_ui::{
    Capabilities, ColorOverride, ColorTier, GlyphMode, HubMenu, Keymap, Paths, Settings,
    ThemeRegistry,
};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

/// One scripted input step.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// Press a character key.
    Ch(char),
    /// Press a non-character key.
    Key(KeyCode),
    /// Advance the fixed-step loop by `n` ticks.
    Tick(u32),
}

use Step::{Ch, Key, Tick as T};

/// A single screenshot: which screen, how big, how to get it into an
/// interesting state, and what the window chrome should say.
struct Scene {
    /// Output file stem, e.g. `hub` -> `docs/screenshots/hub.svg`.
    name: &'static str,
    /// Title bar caption.
    title: &'static str,
    /// Terminal size in cells.
    size: (u16, u16),
    /// `None` for the hub; otherwise a game id from the registry.
    game: Option<&'static str>,
    /// Theme name; `None` uses the arcade default.
    theme: Option<&'static str>,
    /// Glyph mode. ASCII scenes prove the no-Unicode fallback really works.
    glyphs: GlyphMode,
    /// Colour tier. Forcing `Mono` exercises the screen-reader palette.
    color: ColorOverride,
    /// Deterministic RNG seed.
    seed: u64,
    /// Input script applied before the captured frame.
    script: &'static [Step],
    /// Pre-seeded leaderboard entries, so hub screenshots show real numbers.
    scores: &'static [(&'static str, i64, u64, u64)],
}

impl Scene {
    const fn game(name: &'static str, title: &'static str, id: &'static str) -> Self {
        Self {
            name,
            title,
            size: (100, 34),
            game: Some(id),
            theme: None,
            glyphs: GlyphMode::Unicode,
            color: ColorOverride::Truecolor,
            seed: 20_260_830,
            script: &[],
            scores: &[],
        }
    }
}

/// Plausible-looking save data so hub and score screens are not empty.
const DEMO_SCORES: &[(&str, i64, u64, u64)] = &[
    ("snake", 1_480, 37, 0),
    ("tetris", 24_600, 22, 0),
    ("2048", 18_244, 15, 3),
    ("minesweeper", 812, 19, 11),
    ("sudoku", 1_190, 8, 6),
    ("wordle", 640, 41, 33),
    ("hangman", 470, 26, 18),
    ("connect-four", 300, 12, 7),
    ("reversi", 244, 9, 5),
    ("blackjack", 1_620, 31, 17),
    ("mastermind", 780, 14, 9),
    ("life", 0, 6, 0),
];

/// One lap of Snake's sweep: right across the board, down a row, left
/// across, down a row.
const SNAKE_LAP: [Step; 8] = [Ch('d'), T(30), Ch('s'), T(1), Ch('a'), T(30), Ch('s'), T(1)];

/// Number of laps to run before capturing. Each lap covers two rows of the
/// board, so this walks the whole field a couple of times over.
const SNAKE_LAPS: usize = 26;

/// [`SNAKE_LAP`] repeated, which is what the Snake scene plays.
const SNAKE_SWEEP: [Step; SNAKE_LAP.len() * SNAKE_LAPS] = {
    let mut out = [T(0); SNAKE_LAP.len() * SNAKE_LAPS];
    let mut lap = 0;
    while lap < SNAKE_LAPS {
        let mut i = 0;
        while i < SNAKE_LAP.len() {
            out[lap * SNAKE_LAP.len() + i] = SNAKE_LAP[i];
            i += 1;
        }
        lap += 1;
    }
    out
};

fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            name: "hub",
            title: "ascii-arcade — hub",
            size: (100, 34),
            game: None,
            theme: None,
            glyphs: GlyphMode::Unicode,
            color: ColorOverride::Truecolor,
            seed: 7,
            script: &[],
            scores: DEMO_SCORES,
        },
        Scene {
            name: "hub-dracula",
            title: "ascii-arcade — theme: dracula",
            size: (100, 34),
            game: None,
            theme: Some("dracula"),
            glyphs: GlyphMode::Unicode,
            color: ColorOverride::Truecolor,
            seed: 7,
            script: &[Ch('j'), Ch('j'), Ch('j')],
            scores: DEMO_SCORES,
        },
        Scene {
            name: "hub-solarized-light",
            title: "ascii-arcade — theme: solarized light",
            size: (100, 34),
            game: None,
            theme: Some("solarized-light"),
            glyphs: GlyphMode::Unicode,
            color: ColorOverride::Truecolor,
            seed: 7,
            script: &[Ch('j'), Ch('j'), Ch('j'), Ch('j'), Ch('j'), Ch('j')],
            scores: DEMO_SCORES,
        },
        Scene {
            name: "hub-okabe-ito",
            title: "ascii-arcade — theme: okabe-ito (colourblind-safe)",
            size: (100, 34),
            game: None,
            theme: Some("okabe-ito"),
            glyphs: GlyphMode::Unicode,
            color: ColorOverride::Truecolor,
            seed: 7,
            script: &[Ch('k')],
            scores: DEMO_SCORES,
        },
        Scene {
            // Snake needs to have actually eaten for the screenshot to show
            // a snake rather than a stub, and a blind script almost never
            // finds food. A boustrophedon sweep does, deterministically.
            seed: 233,
            script: &SNAKE_SWEEP,
            ..Scene::game("snake", "ascii-arcade — snake", "snake")
        },
        Scene {
            // Build a stack a few pieces deep so the ghost piece is visible
            // hovering over real terrain.
            script: &[
                T(40),
                Ch(' '),
                Ch('x'),
                T(20),
                Ch('a'),
                Ch('a'),
                Ch('a'),
                Ch(' '),
                Ch('d'),
                Ch('d'),
                Ch(' '),
                Ch('z'),
                Ch('d'),
                Ch('d'),
                Ch(' '),
                Ch('x'),
                Ch('a'),
                Ch(' '),
                T(24),
            ],
            ..Scene::game("tetris", "ascii-arcade — tetris", "tetris")
        },
        Scene {
            // Enough merges to walk a few steps up the tile colour ramp.
            script: &[
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('a'),
                Ch('s'),
                Ch('d'),
                Ch('s'),
            ],
            ..Scene::game("2048", "ascii-arcade — 2048", "2048")
        },
        Scene {
            // Open a chunk of the field without stepping on a mine.
            script: &[
                Ch('d'),
                Ch('d'),
                Ch('d'),
                Ch('s'),
                Ch('s'),
                Ch(' '),
                Ch('d'),
                Ch('d'),
                Ch('d'),
                Ch('d'),
                Ch('f'),
                Ch('w'),
                Ch('w'),
                Ch('d'),
                Ch('f'),
                Ch('a'),
                Ch('a'),
                Ch('s'),
            ],
            ..Scene::game("minesweeper", "ascii-arcade — minesweeper", "minesweeper")
        },
        Scene {
            // Opening position after one exchange: legal-move markers, the
            // cursor, and the score bar are all visible at once.
            script: &[
                Ch('d'),
                Ch('d'),
                Ch('s'),
                Ch('s'),
                Key(KeyCode::Enter),
                T(60),
                Ch('a'),
                Ch('s'),
                T(10),
            ],
            ..Scene::game("reversi", "ascii-arcade — reversi", "reversi")
        },
        Scene {
            script: &[
                Ch('1'),
                Ch('2'),
                Ch('3'),
                Ch('4'),
                Key(KeyCode::Enter),
                Ch('4'),
                Ch('1'),
                Ch('5'),
                Ch('2'),
                Key(KeyCode::Enter),
                Ch('6'),
                Ch('3'),
            ],
            ..Scene::game("mastermind", "ascii-arcade — mastermind", "mastermind")
        },
        Scene {
            // Proves the two accessibility fallbacks actually render: ASCII
            // glyphs for terminals without Unicode, and the Mono palette for
            // NO_COLOR / screen-reader setups.
            name: "ascii-mono",
            title: "ascii-arcade — ascii glyphs, mono palette",
            size: (100, 34),
            game: Some("tetris"),
            theme: Some("mono"),
            glyphs: GlyphMode::Ascii,
            color: ColorOverride::Mono,
            seed: 20_260_830,
            script: &[
                T(40),
                Ch(' '),
                Ch('x'),
                T(20),
                Ch('a'),
                Ch('a'),
                Ch('a'),
                Ch(' '),
                Ch('d'),
                Ch('d'),
                Ch(' '),
                Ch('z'),
                Ch('d'),
                Ch('d'),
                Ch(' '),
                T(24),
            ],
            scores: &[],
        },
    ]
}

fn main() -> std::io::Result<()> {
    let filter: Vec<String> = std::env::args().skip(1).collect();
    let out_dir = repo_root().join("docs/screenshots");
    std::fs::create_dir_all(&out_dir)?;

    let mut written = 0usize;
    for scene in scenes() {
        if !filter.is_empty() && !filter.iter().any(|f| scene.name.contains(f.as_str())) {
            continue;
        }
        let doc = capture(&scene);
        let path = out_dir.join(format!("{}.svg", scene.name));
        std::fs::write(&path, doc)?;
        println!("  {}", display_path(&path));
        written += 1;
    }
    if written == 0 {
        eprintln!("no scenes matched {filter:?}");
        std::process::exit(1);
    }
    println!(
        "{written} screenshot(s) written to {}",
        display_path(&out_dir)
    );
    Ok(())
}

/// Drive one scene and return its SVG document.
fn capture(scene: &Scene) -> String {
    let registry = ThemeRegistry::bundled();
    let theme = scene
        .theme
        .and_then(|n| registry.get(n))
        .unwrap_or_else(|| registry.default_theme());

    let settings = Settings {
        // Scenes pin their own palette and glyph mode so output does not
        // depend on the terminal this tool happens to run in.
        color_override: scene.color,
        glyphs: scene.glyphs,
        theme: theme.name.clone(),
        ..Settings::default()
    };
    let keymap = Keymap::compile(&arcade_ui::default_keymap_file()).expect("default keymap");
    let tier = scene.color.resolve(ColorTier::Truecolor);
    let capabilities = Capabilities {
        color: tier,
        unicode: matches!(scene.glyphs, GlyphMode::Unicode),
        no_color: tier == ColorTier::Mono,
        windows: false,
    };
    // A throwaway path root: nothing in a capture run writes to disk.
    let paths = Paths {
        config_dir: PathBuf::from("/nonexistent/arcade-shots"),
        data_dir: PathBuf::from("/nonexistent/arcade-shots"),
        cache_dir: PathBuf::from("/nonexistent/arcade-shots"),
    };

    let mut state = State::empty();
    for (id, score, plays, wins) in scene.scores {
        // A short run of descending scores, so the hub's leaderboard has
        // something to show rather than a single lonely row.
        for (i, factor) in [1.0_f64, 0.82, 0.71, 0.55, 0.38].iter().enumerate() {
            let result = if i < *wins as usize && *wins > 0 {
                arcade_core::SessionResult::Won
            } else {
                arcade_core::SessionResult::Lost
            };
            let value = (*score as f64 * factor).round() as i64;
            state.record_session(id, arcade_core::score::HighScore::anonymous(value, result));
        }
        let stats = state.stats.entry((*id).to_string()).or_default();
        stats.plays = *plays;
        stats.wins = *wins;
    }
    state.last_played = scene.scores.first().map(|_| "tetris".to_string());

    let mut rng = Rng::from_seed(scene.seed);
    let mut screen: Box<dyn Screen> = match scene.game {
        None => Box::new(HubMenu::new(GAMES)),
        Some(id) => {
            let factory = GAMES
                .iter()
                .find(|g| g.id.as_str() == id)
                .unwrap_or_else(|| panic!("unknown game id {id:?} in scene {:?}", scene.name));
            (factory.create)(&mut rng)
        }
    };

    let mut dirty = false;
    let now = Instant::now();
    let hz = screen.tick_hz().map_or(60, NonZeroU32::get);
    let dt = Duration::from_nanos(1_000_000_000 / u64::from(hz));
    let mut seq = 0u64;

    macro_rules! ctx {
        () => {
            RuntimeCtx {
                rng: &mut rng,
                frame_time: FrameTime::first(now),
                settings: &settings,
                theme,
                keymap: &keymap,
                capabilities,
                state: &mut state,
                paths: &paths,
                state_dirty: &mut dirty,
            }
        };
    }

    for step in scene.script {
        match *step {
            Ch(c) => {
                let ev = AppEvent::Key(KeyEvent::char(c));
                let _: ScreenOutcome = screen.handle_event(&ev, &mut ctx!());
            }
            Key(code) => {
                let ev = AppEvent::Key(KeyEvent {
                    code,
                    modifiers: KeyModifiers::NONE,
                });
                let _: ScreenOutcome = screen.handle_event(&ev, &mut ctx!());
            }
            T(n) => {
                for _ in 0..n {
                    seq += 1;
                    let tick = Tick { dt, seq };
                    let _: ScreenOutcome = screen.update(tick, &mut ctx!());
                }
            }
        }
    }

    let (w, h) = scene.size;
    let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("test backend");
    terminal
        .draw(|f| {
            let area = f.area();
            screen.render(f, area, &mut ctx!());
        })
        .expect("render");

    let frame = svg::Frame {
        title: scene.title.to_string(),
        // A Mono palette resolves to `Color::Reset`, so fall back to a
        // neutral terminal ground rather than leaving the page unpainted.
        page: hex(theme, Token::Background, tier)
            .map_or_else(|| "#101010".to_string(), |c| shade(&c, 0.72)),
        bg: hex(theme, Token::Background, tier).unwrap_or_else(|| "#16181a".to_string()),
        fg: hex(theme, Token::Text, tier).unwrap_or_else(|| "#e6e6e6".to_string()),
    };
    svg::render(terminal.backend().buffer(), &frame)
}

/// Resolve a theme token to a `#rrggbb` string, if it is an RGB color.
fn hex(theme: &arcade_ui::Theme, token: Token, tier: ColorTier) -> Option<String> {
    match theme.color(token, tier) {
        ratatui::style::Color::Rgb(r, g, b) => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

/// Multiply a `#rrggbb` color's channels by `f`, for the window surround.
fn shade(hex: &str, f: f32) -> String {
    let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    let m = |v: u8| (f32::from(v) * f).clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", m(p(1)), m(p(3)), m(p(5)))
}

fn repo_root() -> PathBuf {
    // CARGO_MANIFEST_DIR is crates/arcade-shots; the repo root is two up.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("manifest dir has a grandparent")
        .to_path_buf()
}

fn display_path(p: &Path) -> String {
    p.strip_prefix(repo_root())
        .unwrap_or(p)
        .display()
        .to_string()
}
