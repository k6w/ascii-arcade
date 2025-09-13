import blessed from 'blessed';
import { Game, EngineContext } from '../core/game-engine.js';
import { wireInput } from '../core/input.js';
import { saveScore } from '../core/scores.js';
import { getGlyphs } from '../core/theme.js';

type Dir = 'up' | 'down' | 'left' | 'right';

interface Point { x: number; y: number }

export function createSnake(): Game {
  let screen: blessed.Widgets.Screen;
  let box: blessed.Widgets.BoxElement;
  const gridW = 32;
  const gridH = 18;
  const cellW = 1; // render as single char for maximum compatibility
  let snake: Point[] = [{ x: 5, y: 5 }];
  let dir: Dir = 'right';
  let food: Point = { x: 10, y: 5 };
  let alive = true;
  let score = 0;
  let sinceMove = 0;
  const moveEveryMs = 150;
  let paused = false;

  function placeFood() {
    while (true) {
      const p = { x: Math.floor(Math.random() * gridW), y: Math.floor(Math.random() * gridH) };
      if (!snake.some((s) => s.x === p.x && s.y === p.y)) {
        food = p; return;
      }
    }
  }

  function setDir(next: Dir) {
    // Prevent 180 turns
    if (dir === 'up' && next === 'down') return;
    if (dir === 'down' && next === 'up') return;
    if (dir === 'left' && next === 'right') return;
    if (dir === 'right' && next === 'left') return;
    dir = next;
  }

  function draw() {
    const g = getGlyphs();
    const lines: string[] = [];
    for (let y = 0; y < gridH; y++) {
      let row = '';
      for (let x = 0; x < gridW; x++) {
        const isFood = food.x === x && food.y === y;
        const idx = snake.findIndex((s) => s.x === x && s.y === y);
        if (idx === 0) row += `{green-fg}${g.snake.head}{/green-fg}`; // head
        else if (idx > 0) row += `{green-fg}${g.snake.body}{/green-fg}`; // body
        else if (isFood) row += `{red-fg}${g.snake.food}{/red-fg}`; // food
        else row += g.common.empty;
      }
      lines.push(row);
    }
    const hud = `Snake  Score: ${score}  ${paused ? '[PAUSED]' : ''}  (Arrows to move, Space to pause, Q to quit)`;
    box.setContent(`${hud}\n${lines.join('\n')}`);
  }

  function step() {
    const head = snake[0]!;
    const next = { x: head.x, y: head.y };
    if (dir === 'up') next.y -= 1;
    else if (dir === 'down') next.y += 1;
    else if (dir === 'left') next.x -= 1;
    else if (dir === 'right') next.x += 1;

    // wrap around
    if (next.x < 0) next.x = gridW - 1;
    if (next.x >= gridW) next.x = 0;
    if (next.y < 0) next.y = gridH - 1;
    if (next.y >= gridH) next.y = 0;

    // collision with self
    if (snake.some((s) => s.x === next.x && s.y === next.y)) {
      alive = false;
      return;
    }

    snake.unshift(next);
    if (next.x === food.x && next.y === food.y) {
      score += 10;
      placeFood();
    } else {
      snake.pop();
    }
  }

  return {
    name: 'snake',
    async init({ screen: scr }: EngineContext) {
      screen = scr;
      box = blessed.box({
        parent: screen,
        top: 'center',
        left: 'center',
        width: gridW * cellW + 4,
        height: gridH + 4,
        border: { type: 'line' },
        tags: true,
        style: { border: { fg: 'green' } },
      });
      wireInput(screen, (k) => {
        if (k === 'quit') {
          alive = false;
          return;
        }
        if (k === 'space') {
          paused = !paused;
          return;
        }
        if (k === 'up' || k === 'down' || k === 'left' || k === 'right') setDir(k);
      });
      placeFood();
      draw();
      screen.render();
    },
    update(dt: number) {
      if (!alive || paused) return;
      sinceMove += dt;
      if (sinceMove >= moveEveryMs) {
        sinceMove = 0;
        step();
      }
    },
    render() {
      if (!alive) {
        box.setContent(`Game Over! Final score: {green-fg}${score}{/green-fg}\nPress Q to quit.`);
        screen.render();
        return;
      }
      draw();
      screen.render();
    },
    async dispose() {
      try {
        await saveScore('snake', { name: 'player', score, at: new Date().toISOString() });
      } catch {}
    },
  };
}
