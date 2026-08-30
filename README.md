<div align="center">

# ASCII Arcade

**A cross-platform terminal arcade with twelve polished ASCII games.**
One static binary, no runtime to install.

Built in Rust on [ratatui](https://ratatui.rs) and [crossterm](https://github.com/crossterm-rs/crossterm).

<img src="docs/screenshots/hub.png" alt="The ASCII Arcade hub: a game library on the left, details and personal bests on the right" width="820">

</div>

## Quick start

Rust 1.82+ required.

```sh
git clone https://github.com/k6w/ascii-arcade
cd ascii-arcade
cargo run --release -p arcade-cli
```

Or work with it directly:

```sh
cargo run -p arcade-cli            # launch the hub
cargo run -p arcade-cli -- list    # list every registered game
cargo run -p arcade-cli -- doctor  # capability + paths report
```

Pre-built distribution (Homebrew, Scoop, winget, `cargo install`) lands with
v1.0.0; until then, build from source.

## The games

Every screen shares the same frame: a header carrying the live score, a
centred play field, and a footer that always shows the keys that work
*right now*. Twelve games ship today.

### Arcade & puzzle

| | |
|:--:|:--:|
| <img src="docs/screenshots/tetris.png" alt="Tetris" width="420"><br>**Tetris** — 7-bag randomiser, ghost piece, live scoring table | <img src="docs/screenshots/snake.png" alt="Snake" width="420"><br>**Snake** — toroidal board at a steady 12 Hz |
| <img src="docs/screenshots/2048.png" alt="2048" width="420"><br>**2048** — tile colours walk the theme's slot ramp | <img src="docs/screenshots/minesweeper.png" alt="Minesweeper" width="420"><br>**Minesweeper** — Easy / Medium / Hard, first reveal is always safe |
| <img src="docs/screenshots/sudoku.png" alt="Sudoku" width="420"><br>**Sudoku** — peer highlighting, conflict marking, remaining-digit tally | <img src="docs/screenshots/life.png" alt="Conway's Game of Life" width="420"><br>**Conway's Life** — 64×24 torus you can edit, seed and run |

### Word, board & card

| | |
|:--:|:--:|
| <img src="docs/screenshots/wordle.png" alt="Wordle" width="420"><br>**Wordle** — six tries, keyboard tracks what you've ruled out | <img src="docs/screenshots/hangman.png" alt="Hangman" width="420"><br>**Hangman** — six wrong letters and the gallows fills |
| <img src="docs/screenshots/connect-four.png" alt="Connect Four" width="420"><br>**Connect Four** — ghost disc previews the drop, CPU opponent | <img src="docs/screenshots/reversi.png" alt="Reversi" width="420"><br>**Reversi** — legal moves marked, corner-weighted CPU |
| <img src="docs/screenshots/blackjack.png" alt="Black Jack" width="420"><br>**Black Jack** — single deck, dealer hits soft 17 | <img src="docs/screenshots/mastermind.png" alt="Mastermind" width="420"><br>**Mastermind** — crack the 4-peg code in ten guesses |

<details>
<summary>Game ids, for <code>arcade play &lt;id&gt;</code></summary>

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

</details>

Tier-2 games (Chess, Pong, Breakout, Asteroids, Frogger, Lunar Lander,
Bejeweled, Tower of Hanoi, Klondike Solitaire, mini-Roguelike, Typing Test,
Pipes, Battleship) are on the roadmap.

## Themes

Six themes are compiled into the binary. Set one in `settings.toml`:

```toml
theme = "dracula"
```

<table>
<tr>
<td width="50%"><img src="docs/screenshots/hub-dracula.png" alt="Dracula theme"><br><code>dracula</code></td>
<td width="50%"><img src="docs/screenshots/hub-solarized-light.png" alt="Solarized Light theme"><br><code>solarized-light</code></td>
</tr>
<tr>
<td><img src="docs/screenshots/hub-okabe-ito.png" alt="Okabe-Ito colourblind-safe theme"><br><code>okabe-ito</code> — colourblind-safe (Okabe &amp; Ito 2008)</td>
<td><img src="docs/screenshots/hub.png" alt="Gruvbox Dark theme"><br><code>gruvbox-dark</code> — the default</td>
</tr>
</table>

Also bundled: `solarized-dark` and `mono`. Run `arcade doctor` to print every
theme's id.

Each theme defines a full palette per colour tier — truecolor, 256-colour,
16-colour, and monochrome — so the same theme renders sensibly anywhere.
Capability detection is automatic; `NO_COLOR` is honoured.

## Accessibility

`glyphs = "ascii"` swaps every Unicode glyph in the arcade for an ASCII
equivalent, and the `mono` theme drops colour entirely. Both are real render
paths, not a degraded afterthought:

<img src="docs/screenshots/ascii-mono.png" alt="Tetris rendered with ASCII glyphs and the monochrome palette" width="620">

Every screen also guards its minimum size and shows the required dimensions
rather than a mangled board when the terminal is too small.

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

Default keymap, rebindable via `keymap.toml`:

| Action | Bindings |
|---|---|
| Move | Arrow keys / `WASD` / `hjkl` |
| Confirm | `Enter`, `Space` |
| Cancel / quit game | `Esc`, `q` |
| Pause | `p` |
| Restart | `r` |
| Help | `?`, `F1` |
| Quit arcade | `Ctrl+C` |
| Rotate (Tetris) | `x` (CW), `z` (CCW) |
| Soft / hard drop (Tetris) | `↓` / `Space` |

The footer bar in every game lists that game's live bindings, so the table
above is a reference rather than something to memorise.

A game-specific scope overrides the default scope. Tetris uses this to bind
`Space` to hard drop while `Space` stays "confirm" everywhere else:

```toml
[default]
confirm = ["Enter", "Space"]

[tetris]
hard_drop = ["Space"]
```

Binding one key to two actions inside a single scope is reported as a config
error rather than silently resolved.

## Per-OS data + config

Resolved via the [`directories`](https://docs.rs/directories) crate; run
`arcade doctor` to print the exact paths on your machine.

| OS | config | data |
|---|---|---|
| Linux | `~/.config/ascii-arcade` | `~/.local/share/ascii-arcade` |
| macOS | `~/Library/Application Support/dev.ascii-arcade.ascii-arcade` | (same dir) |
| Windows | `%APPDATA%\ascii-arcade\config\` | `%APPDATA%\ascii-arcade\data\` |

Files: `settings.toml`, `keymap.toml`, `state.json` (high scores,
achievements, stats). All writes are atomic (`tmp` → `fsync` → rename).

## Layout

```
crates/
  arcade-core/    Game trait, fixed-step loop, RNG, events, scores — no UI deps
  arcade-ui/      ratatui + crossterm runtime, theme, widgets, hub, persistence
  arcade-games/   game modules + GAMES registry
  arcade-cli/     arcade binary (clap-free, hand-rolled subcommand parser)
  arcade-shots/   dev tool: renders screens headlessly to SVG (see below)

assets/themes/    bundled .toml palettes (embedded via include_str!)
docs/screenshots/ generated — do not edit by hand
```

`arcade-ui::widgets` holds the shared chrome — header bar, footer hints,
bordered panels, the cell-grid `Board`, and modal overlays. A game's `render`
describes only its own board; the frame around it comes from one place.

## Screenshots

Every image in this README is generated, not captured. `arcade-shots` drives
each screen through the real `Screen::render` path into a ratatui
`TestBackend`, then serialises the resulting cell grid to SVG. Scenes pin an
RNG seed and a scripted key sequence, so re-running the tool reproduces
byte-identical output.

```sh
./scripts/screenshots.sh          # regenerate every scene
./scripts/screenshots.sh tetris   # only scenes matching "tetris"
```

SVGs need nothing beyond `cargo`. PNGs (what the README embeds) additionally
need `rsvg-convert` — `brew install librsvg` or `apt install librsvg2-bin`.

## Status

Engine, hub, persistence, theming, and twelve games are playable. CI runs
`cargo fmt --check`, `clippy -D warnings`, and the test suite on Ubuntu,
macOS, and Windows for every push. The previous TypeScript prototype is
preserved on the `legacy-ts` branch.

## License

[MIT](LICENSE).
