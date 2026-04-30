# ASCII Arcade

A professional, cross-platform terminal arcade with a growing library of
polished ASCII games. Written in Rust on top of
[ratatui](https://ratatui.rs) and
[crossterm](https://github.com/crossterm-rs/crossterm).

One static binary, no runtime to install, six bundled themes (including a
colorblind-safe palette), persistent per-game high scores, full
keyboard remapping, ASCII fallback for terminals without Unicode.

## Quick start

Build from source — Rust 1.82+ required:

```sh
git clone https://github.com/k6w/ascii-arcade
cd ascii-arcade
cargo build --release -p arcade-cli
./target/release/arcade
```

Or run via `cargo run` while developing:

```sh
cargo run -p arcade-cli            # launch the hub
cargo run -p arcade-cli -- list    # list every registered game
cargo run -p arcade-cli -- doctor  # capability + paths report
```

Pre-built distribution (Homebrew, Scoop, winget, cargo install) lands
with v1.0.0; until then, build from source.

## Games (12 today)

| id | title | genre |
|---|---|---|
| `snake` | Snake | Arcade |
| `tetris` | Tetris | Puzzle / Arcade |
| `2048` | 2048 | Puzzle |
| `minesweeper` | Minesweeper | Puzzle (Easy/Medium/Hard) |
| `sudoku` | Sudoku | Puzzle |
| `mastermind` | Mastermind | Puzzle |
| `wordle` | Wordle | Word |
| `hangman` | Hangman | Word |
| `connect-four` | Connect Four | Board (vs CPU) |
| `reversi` | Reversi (Othello) | Board (vs CPU) |
| `blackjack` | Black Jack | Card |
| `life` | Conway's Game of Life | Simulation / Sandbox |

Phase 7 polish + Tier-2 games (Chess, Pong, Breakout, Asteroids, Frogger,
Lunar Lander, Bejeweled, Tower of Hanoi, Klondike Solitaire, mini-Roguelike,
Typing Test, Pipes, Battleship) are on the roadmap.

## CLI

```text
arcade                    boot the hub menu (default)
arcade list               list every registered game
arcade play <id>          launch a single game directly
arcade scores [<id>]      print leaderboards (one game or all)
arcade doctor             report capabilities, paths, theme info
arcade --help             usage
arcade --version          print version
```

## Controls

Default keymap (every game; rebindable via `keymap.toml`):

| Action | Bindings |
|---|---|
| Move | Arrow keys / `WASD` / `hjkl` |
| Confirm | `Enter`, `Space` |
| Cancel / Quit game | `Esc`, `q` |
| Pause | `p` |
| Restart | `r` |
| Help | `?`, `F1` |
| Quit arcade | `Ctrl+C` |
| Rotate (Tetris) | `x` (CW), `z` (CCW) |
| Hard drop (Tetris) | `Space` |

Game-specific scope overrides the default scope (e.g. `[snake]` can
remap any action without affecting other games).

## Themes

Six themes ship in the binary; switch via `settings.toml` or the in-hub
theme picker (Phase 9):

- `solarized-dark`, `solarized-light` — Ethan Schoonover's classics
- `gruvbox-dark` — warm earth-tone (default)
- `dracula` — purple/pink high-contrast
- `okabe-ito` — colorblind-safe (Okabe & Ito 2008)
- `mono` — no foreground color, for screen-reader/broken-color terminals

Each theme defines a palette per color tier (truecolor / 256 / 16-color /
mono) so the same theme renders sensibly on any terminal. Capability
detection is automatic.

## Per-OS data + config

Resolved via the [`directories`](https://docs.rs/directories) crate:

| OS | config | data |
|---|---|---|
| Linux | `~/.config/ascii-arcade` | `~/.local/share/ascii-arcade` |
| macOS | `~/Library/Application Support/dev.ascii-arcade/` | (same dir) |
| Windows | `%APPDATA%\ascii-arcade\config\` | `%APPDATA%\ascii-arcade\data\` |

Files: `settings.toml`, `keymap.toml`, `state.json` (high scores,
achievements, stats). All writes are atomic (`tmp` → `fsync` → rename).

## Layout

```
crates/
  arcade-core/    Game trait, fixed-step loop, RNG, events, scores — no UI deps
  arcade-ui/     ratatui + crossterm runtime, theme, hub, persistence
  arcade-games/  game modules + GAMES registry
  arcade-cli/    arcade binary (clap-free, hand-rolled subcommand parser)

assets/themes/   bundled .toml palettes (embedded via include_str!)
```

## Status

Active rewrite. Engine, hub, persistence, theming, and 12 games are
playable; CI runs fmt + clippy `-D warnings` + tests on Ubuntu/macOS/Windows
on every push. The previous TypeScript prototype is preserved on the
`legacy-ts` branch.

## License

[MIT](LICENSE).
