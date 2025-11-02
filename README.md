# ASCII Arcade

A professional, cross-platform terminal arcade with a large library of polished
ASCII games. Written in Rust on top of [ratatui](https://ratatui.rs) and
[crossterm](https://github.com/crossterm-rs/crossterm).

> **Status:** active rewrite. The previous TypeScript prototype is preserved
> on the `legacy-ts` branch. The `main` branch tracks the Rust rewrite, which
> is being landed one logical change at a time.

## Goals

- One static binary per OS — no Node, no Python, no runtime
- First-class Windows / macOS / Linux support (Windows Terminal, conhost,
  iTerm2, Terminal.app, kitty, alacritty, wezterm, gnome-terminal, tmux)
- 25+ games at v1.0: Snake, Tetris, 2048, Minesweeper, Sudoku, Wordle, Chess,
  Roguelike, and more
- Themable (Solarized, Gruvbox, Dracula, Okabe-Ito colorblind, Mono),
  remappable keys (arrows / WASD / vim hjkl), unicode/ASCII glyph fallback
- Per-game high scores + global achievements + reduced-motion + screen-reader
  modes

## Install

Once v1.0.0 is published the install matrix will be:

```sh
# macOS / Linux (Homebrew)
brew install k6w/tap/ascii-arcade

# Windows (winget)
winget install k6w.ascii-arcade

# Windows (Scoop)
scoop bucket add k6w https://github.com/k6w/scoop-bucket
scoop install ascii-arcade

# Any platform (Cargo)
cargo install ascii-arcade
```

Until then, build from source:

```sh
git clone https://github.com/k6w/ascii-arcade
cd ascii-arcade
cargo run -p arcade-cli
```

## Layout

```
crates/
  arcade-core/    # Game trait, fixed-step loop, headless types
  arcade-ui/      # ratatui+crossterm runtime, theme, widgets, hub
  arcade-games/   # 25+ game modules + static registry
  arcade-cli/     # clap binary: `arcade play|list|scores|theme|doctor`
assets/themes/    # bundled palette files
docs/             # ARCHITECTURE, ADDING_A_GAME, THEMES, KEYBINDINGS
```

## License

[MIT](LICENSE).
