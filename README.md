ASCII Arcade
============

Terminal-based hub where you can play multiple ASCII games (Snake, Tetris, etc.). Built with TypeScript and Node.js.

Install (from source)
---------------------

```bash
git clone <this repo>
cd ascii-arcade
npm install
npm run build
npm link
```

Usage
-----

```bash
ascii-arcade            # open hub menu
ascii-arcade play snake # run Snake directly
ascii-arcade scores snake
ascii-arcade list       # list available games

# Use unicode or ascii glyph theme
ascii-arcade --theme unicode play snake
ASCII_ARCADE_THEME=ascii ascii-arcade play pong
```

Development
-----------

```bash
npm install
npm run dev # runs the CLI via ts-node
```

Project Structure
-----------------

```text
src/
  cli.ts
  hub.ts
  core/
    game-engine.ts
    input.ts
    ui.ts
    scores.ts
  games/
    snake.ts
```

Themes
------

- `--theme unicode` (default): uses Unicode shapes (●, ◉, ┃, │, ◆, ▲). Best look if your terminal supports them.
- `--theme ascii`: traditional ASCII fallbacks (o, O, |, x, A), best compatibility.

Games and controls
------------------

- Snake: arrows to move, Space to pause, Q to quit.
- Pong (single-player): Up/Down to move, Space to pause, Q to quit.
- Dodger: Left/Right to move, Space to pause, Q to quit.

Add a game
----------

1. Create a new file in `src/games/<your-game>.ts` exporting a `create<GameName>()` function returning a `Game` implementation.
2. Register it in `src/hub.ts` (add to `games`) and it will appear in the hub and be runnable via `ascii-arcade play <key>`.
3. Implement the `Game` interface methods (`init`, `update`, `render`, optional `onInput`, `dispose`).

License
-------

MIT
