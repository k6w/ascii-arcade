//! `arcade` — the ASCII Arcade command-line entry point.
//!
//! This binary is intentionally thin: subcommand parsing (`play`, `list`,
//! `scores`, `theme`, `doctor`, `export-saves`/`import-saves`) lives in
//! `commands/` and is added in Phase 5. For now it launches Snake
//! directly so the engine can be exercised end-to-end while the hub
//! state machine lands.

use std::io;

use arcade_core::Rng;
use arcade_games::snake::Snake;
use arcade_ui::{Runtime, RuntimeConfig};

fn main() -> io::Result<()> {
    let runtime = Runtime::new(RuntimeConfig::default())?;
    let mut bootstrap_rng = Rng::from_entropy();
    let snake = Box::new(Snake::new(&mut bootstrap_rng));
    runtime.run(snake)
}
