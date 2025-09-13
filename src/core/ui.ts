import blessed from 'blessed';

export function createScreen(title = 'ASCII Arcade') {
  const screen = blessed.screen({
    smartCSR: true,
    title,
  });
  // Hide cursor if supported by terminal program
  const prog: any = (screen as any).program;
  if (prog && typeof prog.hideCursor === 'function') prog.hideCursor();
  return screen;
}

export function createCenteredBox(screen: blessed.Widgets.Screen, opts: Partial<blessed.Widgets.BoxOptions> = {}) {
  const box = blessed.box({
    top: 'center',
    left: 'center',
    width: '90%',
    height: '90%',
    tags: true,
    border: { type: 'line' },
    style: { border: { fg: 'cyan' } },
    ...opts,
  });
  screen.append(box);
  return box;
}
