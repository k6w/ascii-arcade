//! `arcade` — the ASCII Arcade command-line entry point.
//!
//! This binary is intentionally thin: subcommand parsing (`play`, `list`,
//! `scores`, `theme`, `doctor`, `export-saves`/`import-saves`) lives in
//! `commands/` and is added in Phase 5. For now it boots straight into
//! the hub menu, which is enough to prove the full stack works
//! end-to-end.

use std::io;

use arcade_games::GAMES;
use arcade_ui::{HubMenu, Runtime, RuntimeConfig};

fn main() -> io::Result<()> {
    let runtime = Runtime::new(RuntimeConfig::default())?;
    let hub = Box::new(HubMenu::new(GAMES));
    runtime.run(hub)
}
