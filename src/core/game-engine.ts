import blessed from 'blessed';

export interface EngineContext {
  screen: blessed.Widgets.Screen;
}

export interface Game {
  name: string;
  init(ctx: EngineContext): Promise<void> | void;
  update(dt: number): void;
  render(): void;
  onInput?(key: string): void;
  dispose?(): void;
}

export class GameEngine {
  private intervalId: ReturnType<typeof setInterval> | null = null;
  private lastTs = Date.now();
  private running = false;
  private readonly ctx: EngineContext;

  constructor(public screen: blessed.Widgets.Screen, private tickMs = 100) {
    this.ctx = { screen };
  }

  async run(game: Game) {
    if (this.running) return;
    this.running = true;
    await game.init(this.ctx);
    this.lastTs = Date.now();
    this.intervalId = setInterval(() => {
      const now = Date.now();
      const dt = now - this.lastTs;
      this.lastTs = now;
      try {
        game.update(dt);
        game.render();
      } catch (err) {
        // eslint-disable-next-line no-console
        console.error('Game loop error:', err);
        this.stop(game);
      }
    }, this.tickMs);
  }

  stop(game?: Game) {
    if (this.intervalId) clearInterval(this.intervalId);
    this.intervalId = null;
    this.running = false;
    try {
      game?.dispose?.();
    } catch {}
    try {
      this.screen.destroy();
    } catch {}
  }
}
