import blessed from 'blessed';
import { createScreen, createCenteredBox } from './core/ui.js';
import { GameEngine } from './core/game-engine.js';
import { createSnake } from './games/snake.js';
import { createPong } from './games/pong.js';
import { createDodger } from './games/dodger.js';

export interface GameFactory { key: string; title: string; create: () => any }

export const games: GameFactory[] = [
  { key: 'snake', title: 'Snake', create: createSnake },
  { key: 'pong', title: 'Pong', create: createPong },
  { key: 'dodger', title: 'Dodger', create: createDodger },
];

export async function showHub() {
  const screen = createScreen('ASCII Arcade');
  const box = createCenteredBox(screen, { label: ' ASCII Arcade ' });
  const list = blessed.list({
    parent: box,
    width: '100%-2',
    height: '100%-2',
    top: 1,
    left: 1,
    keys: true,
    vi: true,
    mouse: true,
    border: 'line',
    style: {
      selected: { bg: 'cyan', fg: 'black' },
    },
    items: [
      '{bold}Select a Game{/bold}',
      ...games.map((g) => `  • ${g.title}`),
      '  —',
      '  Quit',
    ],
  });

  list.focus();
  screen.render();

  list.on('select', async (_item: any, index: number) => {
    if (index === 0) return; // header
    const isQuit = index === games.length + 2; // header + divider offset
    if (isQuit) {
      screen.destroy();
      return;
    }
    const selected = games[index - 1]!;
    await launchGame(selected.key);
  });

  screen.key(['q', 'C-c', 'escape'], () => screen.destroy());
}

export async function launchGame(gameKey: string) {
  const found = games.find((g) => g.key === gameKey);
  if (!found) {
    // eslint-disable-next-line no-console
    console.error(`Unknown game: ${gameKey}`);
    process.exitCode = 1;
    return;
  }
  const screen = createScreen(`${found.title}`);
  const engine = new GameEngine(screen, 100); // 10 FPS initial
  const game = found.create();
  await engine.run(game);

  // input: quit keys handled by game; also global
  screen.key(['q', 'C-c', 'escape'], () => engine.stop(game));
}
