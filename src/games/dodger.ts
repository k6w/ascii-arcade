import blessed from 'blessed';
import { Game, EngineContext } from '../core/game-engine.js';
import { wireInput } from '../core/input.js';
import { saveScore } from '../core/scores.js';
import { getGlyphs } from '../core/theme.js';

interface Rock { x: number; y: number }

export function createDodger(): Game {
  let screen: blessed.Widgets.Screen;
  let box: blessed.Widgets.BoxElement;
  const w = 32;
  const h = 18;
  let px = Math.floor(w / 2);
  const py = h - 1;
  const rocks: Rock[] = [];
  let spawnAcc = 0;
  let fallAcc = 0;
  let score = 0;
  let alive = true;
  let paused = false;

  function draw() {
    const g = getGlyphs();
    const grid: string[][] = Array.from({ length: h }, () => Array.from({ length: w }, () => g.common.empty));
    for (const r of rocks) {
      if (r.y >= 0 && r.y < h && r.x >= 0 && r.x < w) grid[r.y][r.x] = `{red-fg}${g.dodger.rock}{/red-fg}`;
    }
    grid[py][px] = `{green-fg}${g.dodger.player}{/green-fg}`;
    const lines = grid.map((row) => row.join(''));
    const hud = `Dodger  Score: ${score}  ${paused ? '[PAUSED]' : ''}  (←/→ to move, Space pause, Q quit)`;
    box.setContent(`${hud}\n${lines.join('\n')}`);
  }

  function spawnRock() {
    rocks.push({ x: Math.floor(Math.random() * w), y: 0 });
  }

  function stepFall() {
    for (const r of rocks) r.y += 1;
    // collision
    if (rocks.some((r) => r.x === px && r.y === py)) alive = false;
    // cleanup
    while (rocks.length && rocks[0].y >= h + 2) rocks.shift();
    score += 1;
  }

  return {
    name: 'dodger',
    init({ screen: scr }: EngineContext) {
      screen = scr;
      box = blessed.box({ parent: screen, top: 'center', left: 'center', width: w + 4, height: h + 4, border: { type: 'line' }, tags: true, style: { border: { fg: 'magenta' } } });
      wireInput(screen, (k) => {
        if (k === 'quit') { alive = false; return; }
        if (k === 'space') { paused = !paused; return; }
        if (k === 'left') px = Math.max(0, px - 1);
        if (k === 'right') px = Math.min(w - 1, px + 1);
      });
      draw();
      screen.render();
    },
    update(dt: number) {
      if (!alive || paused) return;
      spawnAcc += dt;
      fallAcc += dt;
      if (spawnAcc >= 600) { spawnAcc = 0; spawnRock(); }
      if (fallAcc >= 120) { fallAcc = 0; stepFall(); }
    },
    render() {
      if (!alive) {
        box.setContent(`Game Over! Score: {yellow-fg}${score}{/yellow-fg}\nPress Q to quit.`);
        screen.render();
        return;
      }
      draw();
      screen.render();
    },
    async dispose() {
      try { await saveScore('dodger', { name: 'player', score, at: new Date().toISOString() }); } catch {}
    },
  };
}
