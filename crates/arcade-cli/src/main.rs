//! `arcade` — the ASCII Arcade command-line entry point.
//!
//! This binary is intentionally a thin shell: subcommand parsing lives in
//! `commands/` (Phase 5) and the actual runtime / hub lives in `arcade-ui`.
//!
//! Phase 0 ships a placeholder so the workspace produces a working executable
//! end-to-end; subsequent phases replace this with the real entry point.

fn main() {
    println!(
        "ASCII Arcade {} — runtime not yet wired up. Land Phase 1–5 commits to populate.",
        env!("CARGO_PKG_VERSION"),
    );
}
