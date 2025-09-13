import blessed from 'blessed';
import { Game, EngineContext } from '../core/game-engine.js';
import { wireInput } from '../core/input.js';
import { saveScore } from '../core/scores.js';
import { getGlyphs } from '../core/theme.js';

export function createPong(): Game {
  let screen: blessed.Widgets.Screen;
  let box: blessed.Widgets.BoxElement;
  const w = 48;
  const h = 20;
  let paddleY = Math.floor(h / 2);
  const paddleH = 4;
  let ballX = Math.floor(w / 2);
  let ballY = Math.floor(h / 2);
  let vx = -1;
  let vy = -1;
  let score = 0;
  let alive = true;
  let paused = false;
  let acc = 0;

  function draw() {
    const g = getGlyphs();
    const lines: string[] = [];
    for (let y = 0; y < h; y++) {
      let row = '';
      for (let x = 0; x < w; x++) {
        const inPaddle = x === 1 && y >= paddleY - Math.floor(paddleH / 2) && y < paddleY - Math.floor(paddleH / 2) + paddleH;
        if (inPaddle) row += `{cyan-fg}${g.pong.paddle}{/cyan-fg}`;
        else if (x === ballX && y === ballY) row += `{yellow-fg}${g.pong.ball}{/yellow-fg}`;
        else if (x === Math.floor(w / 2)) row += `{gray-fg}${g.pong.center}{/gray-fg}`;
        else row += g.common.empty;
      }
      lines.push(row);
    }
    const hud = `Pong  Score: ${score}  ${paused ? '[PAUSED]' : ''}  (Up/Down to move, Space to pause, Q to quit)`;
    box.setContent(`${hud}\n${lines.join('\n')}`);
  }

  function step() {
    ballX += vx;
    ballY += vy;
    // top/bottom bounce
    if (ballY < 0) { ballY = 0; vy *= -1; }
    if (ballY >= h) { ballY = h - 1; vy *= -1; }

    // paddle collision at x=1
    const pTop = paddleY - Math.floor(paddleH / 2);
    const pBot = pTop + paddleH - 1;
    if (ballX <= 1) {
      if (ballY >= pTop && ballY <= pBot) {
        ballX = 1;
        vx = 1;
        // tweak vy based on hit position
        const offset = ballY - paddleY;
        vy = offset < 0 ? -1 : offset > 0 ? 1 : vy;
        score += 1;
      } else {
        alive = false; // missed
      }
    }

    // right wall bounce
    if (ballX >= w - 1) { ballX = w - 2; vx = -1; }
  }

  return {
    name: 'pong',
    init({ screen: scr }: EngineContext) {
      screen = scr;
      box = blessed.box({
        parent: screen,
        top: 'center', left: 'center',
        width: w + 4, height: h + 4,
        border: { type: 'line' }, tags: true,
        style: { border: { fg: 'cyan' } },
      });
      wireInput(screen, (k) => {
        if (k === 'quit') { alive = false; return; }
        if (k === 'space') { paused = !paused; return; }
        if (k === 'up') paddleY = Math.max(0 + Math.floor(paddleH / 2), paddleY - 1);
        if (k === 'down') paddleY = Math.min(h - 1 - Math.floor(paddleH / 2), paddleY + 1);
      });
      draw();
      screen.render();
    },
    update(dt: number) {
      if (!alive || paused) return;
      acc += dt;
      const tick = 60; // movement every 60ms
      while (acc >= tick) {
        step();
        acc -= tick;
      }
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
      try { await saveScore('pong', { name: 'player', score, at: new Date().toISOString() }); } catch {}
    },
  };
}
