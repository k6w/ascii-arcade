import blessed from 'blessed';

export type KeyHandler = (key: string) => void;

export function wireInput(screen: blessed.Widgets.Screen, onKey: KeyHandler) {
  screen.key(['escape', 'q', 'C-c'], () => onKey('quit'));
  screen.key(['up', 'k'], () => onKey('up'));
  screen.key(['down', 'j'], () => onKey('down'));
  screen.key(['left', 'h'], () => onKey('left'));
  screen.key(['right', 'l'], () => onKey('right'));
  screen.key(['space', 'p'], () => onKey('space'));
  screen.key(['enter'], () => onKey('enter'));
}
