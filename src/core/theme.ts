export type ThemeName = 'ascii' | 'unicode';

export interface ThemeGlyphs {
  snake: { head: string; body: string; food: string };
  pong: { ball: string; paddle: string; center: string };
  dodger: { player: string; rock: string };
  common: { empty: string };
}

const ascii: ThemeGlyphs = {
  snake: { head: 'O', body: 'o', food: '*'},
  pong: { ball: 'o', paddle: '|', center: '|' },
  dodger: { player: 'A', rock: 'x' },
  common: { empty: ' ' },
};

const unicode: ThemeGlyphs = {
  snake: { head: '◉', body: '•', food: '●' },
  pong: { ball: '●', paddle: '┃', center: '│' },
  dodger: { player: '▲', rock: '◆' },
  common: { empty: ' ' },
};

const THEMES: Record<ThemeName, ThemeGlyphs> = { ascii, unicode };

let currentTheme: ThemeName = (process.env.ASCII_ARCADE_THEME === 'ascii') ? 'ascii' : 'unicode';

export function setTheme(name?: string) {
  if (!name) return;
  const n = name.toLowerCase();
  if (n === 'ascii' || n === 'unicode') currentTheme = n;
}

export function getThemeName(): ThemeName { return currentTheme; }

export function getGlyphs(): ThemeGlyphs { return THEMES[currentTheme]; }
