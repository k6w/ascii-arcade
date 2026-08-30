//! `arcade` — the ASCII Arcade command-line entry point.
//!
//! Subcommand surface (no flags):
//!
//! ```text
//! arcade                    boot the hub menu
//! arcade list               list every registered game
//! arcade play <id>          launch a single game directly
//! arcade scores [<id>]      print leaderboards (one game or all)
//! arcade doctor             report capabilities, paths, theme info
//! arcade --version | -V     print version
//! arcade --help    | -h     print this usage
//! ```
//!
//! Argument parsing is hand-rolled because the surface is small and we
//! want to keep the dependency tree (and binary size) tight. Clap can
//! land later if we grow flags.

use std::io::{self, Write};
use std::process::ExitCode;

use arcade_core::Rng;
use arcade_games::GAMES;
use arcade_ui::{
    Capabilities, ColorOverride, GameFactory, HubMenu, Paths, Runtime, RuntimeConfig, Settings,
    State, ThemeRegistry,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let head = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or(&[]);

    let result: io::Result<()> = match head {
        None => run_hub(),
        Some("list") => {
            list_games();
            Ok(())
        }
        Some("play") => {
            if let Some(id) = rest.first() {
                play_game(id)
            } else {
                eprintln!("usage: arcade play <id>");
                eprintln!("run `arcade list` to see registered ids");
                return ExitCode::from(2);
            }
        }
        Some("scores") => {
            print_scores(rest.first().map(String::as_str));
            Ok(())
        }
        Some("doctor") => {
            doctor();
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("arcade {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "-h" | "help") => {
            print_usage();
            Ok(())
        }
        Some(other) => {
            eprintln!("arcade: unknown command '{other}'");
            print_usage_to_stderr();
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("arcade: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_hub() -> io::Result<()> {
    let runtime = Runtime::new(RuntimeConfig::default())?;
    let hub = Box::new(HubMenu::new(GAMES));
    runtime.run(hub)
}

fn play_game(id: &str) -> io::Result<()> {
    let Some(factory) = find_game(id) else {
        eprintln!("arcade: unknown game '{id}'");
        eprintln!("run `arcade list` to see registered ids");
        return Err(io::Error::new(io::ErrorKind::NotFound, "no such game"));
    };
    let runtime = Runtime::new(RuntimeConfig::default())?;
    let mut bootstrap = Rng::from_entropy();
    let screen = (factory.create)(&mut bootstrap);
    runtime.run(screen)
}

fn find_game(id: &str) -> Option<&'static GameFactory> {
    GAMES.iter().find(|g| g.id.as_str() == id)
}

fn list_games() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "ASCII Arcade — {} games registered", GAMES.len());
    let _ = writeln!(out);
    let id_width = GAMES.iter().map(|g| g.id.as_str().len()).max().unwrap_or(8);
    let title_width = GAMES.iter().map(|g| g.title.len()).max().unwrap_or(8);
    for g in GAMES {
        let _ = writeln!(
            out,
            "  {id:<id_w$}  {title:<title_w$}  ({tier:?})  {blurb}",
            id = g.id.as_str(),
            id_w = id_width,
            title = g.title,
            title_w = title_width,
            tier = g.tier,
            blurb = g.blurb,
        );
    }
}

fn print_scores(id: Option<&str>) {
    let paths = match Paths::resolve() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("arcade: could not resolve config dir: {e}");
            return;
        }
    };
    let state = match State::load(&paths) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("arcade: could not load state.json: {e}");
            return;
        }
    };
    let _ = paths;

    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut printed_any = false;

    let targets: Vec<&str> = match id {
        Some(target) => {
            if find_game(target).is_none() {
                eprintln!("arcade: unknown game '{target}'");
                return;
            }
            vec![target]
        }
        None => GAMES.iter().map(|g| g.id.as_str()).collect(),
    };

    for game_id in targets {
        let Some(lb) = state.scores.get(game_id) else {
            continue;
        };
        if lb.is_empty() {
            continue;
        }
        printed_any = true;
        let title = find_game(game_id).map_or(game_id, |g| g.title);
        let _ = writeln!(out, "{title} ({game_id})");
        for (i, hs) in lb.entries.iter().take(10).enumerate() {
            let result = match hs.result {
                arcade_core::SessionResult::Won => "won",
                arcade_core::SessionResult::Lost => "lost",
            };
            let _ = writeln!(
                out,
                "  {rank:>2}. {score:>10}  {result:<4}  {name}",
                rank = i + 1,
                score = hs.score,
                result = result,
                name = hs.name,
            );
        }
        let _ = writeln!(out);
    }

    if !printed_any {
        let _ = writeln!(out, "No scores recorded yet.");
    }
}

fn doctor() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "arcade doctor — environment report");
    let _ = writeln!(out);
    let _ = writeln!(out, "version          : {}", env!("CARGO_PKG_VERSION"));

    let caps = Capabilities::detect();
    let _ = writeln!(out, "color tier       : {:?}", caps.color);
    let _ = writeln!(out, "unicode-capable  : {}", caps.unicode);
    let _ = writeln!(out, "no_color env     : {}", caps.no_color);
    let _ = writeln!(out, "windows host     : {}", caps.windows);
    let _ = writeln!(out);

    match Paths::resolve() {
        Ok(paths) => {
            let _ = writeln!(out, "config dir       : {}", paths.config_dir.display());
            let _ = writeln!(out, "data dir         : {}", paths.data_dir.display());
            let _ = writeln!(out, "cache dir        : {}", paths.cache_dir.display());
            let _ = writeln!(
                out,
                "settings.toml    : {}",
                paths.settings_file().display()
            );
            let _ = writeln!(out, "keymap.toml      : {}", paths.keymap_file().display());
            let _ = writeln!(out, "state.json       : {}", paths.state_file().display());
            let _ = writeln!(out);

            let settings = Settings::load(&paths)
                .map_err(|e| io::Error::other(e.to_string()))
                .unwrap_or_default();
            let _ = writeln!(out, "active theme     : {}", settings.theme);
            let _ = writeln!(out, "glyph mode       : {:?}", settings.glyphs);
            let _ = writeln!(out, "color override   : {:?}", settings.color_override);
            let resolved = settings.color_override.resolve(caps.color);
            let _ = writeln!(out, "resolved color   : {resolved:?}");
            let _ = writeln!(out, "render fps cap   : {}", settings.render_fps);
            let _ = writeln!(out, "reduced motion   : {}", settings.reduced_motion);
            let _ = writeln!(out, "screen reader    : {}", settings.screen_reader);
            // Make doctor reference the override resolver so the field
            // is meaningful in the report below as well.
            let _ = ColorOverride::Auto;
        }
        Err(e) => {
            let _ = writeln!(out, "paths            : <unresolved> ({e})");
        }
    }
    let _ = writeln!(out);

    let registry = ThemeRegistry::bundled();
    let _ = writeln!(out, "themes bundled   : {}", registry.all().len());
    for theme in registry.all() {
        // Print the slug alongside the display name: the slug is what goes
        // in `settings.toml`, so it should be copy-pasteable from here.
        let _ = writeln!(out, "  - {:<16} {}", theme.slug(), theme.name);
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "games registered : {}", GAMES.len());
    let mut tier1 = 0usize;
    let mut tier2 = 0usize;
    for g in GAMES {
        match g.tier {
            arcade_core::Tier::One => tier1 += 1,
            arcade_core::Tier::Two => tier2 += 1,
        }
    }
    let _ = writeln!(out, "  tier 1         : {tier1}");
    let _ = writeln!(out, "  tier 2         : {tier2}");
}

fn print_usage() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{USAGE}");
}

fn print_usage_to_stderr() {
    let stderr = io::stderr();
    let mut out = stderr.lock();
    let _ = writeln!(out, "{USAGE}");
}

const USAGE: &str = concat!(
    "ASCII Arcade — terminal game collection\n",
    "\n",
    "USAGE:\n",
    "  arcade                  boot the hub menu (default)\n",
    "  arcade list             list every registered game\n",
    "  arcade play <id>        launch a single game directly\n",
    "  arcade scores [<id>]    print leaderboards (one game or all)\n",
    "  arcade doctor           report capabilities, paths, theme info\n",
    "  arcade --help           this message\n",
    "  arcade --version        print version",
);
