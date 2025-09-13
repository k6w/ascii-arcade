import { promises as fs } from 'fs';
import path from 'path';
import os from 'os';

export interface ScoreEntry {
  name: string; // player or anonymous
  score: number;
  at: string; // ISO timestamp
}

function scoresDir() {
  return path.join(os.homedir(), '.ascii-arcade');
}

function gameScoresPath(game: string) {
  return path.join(scoresDir(), `${game}-scores.json`);
}

export async function loadScores(game: string): Promise<ScoreEntry[]> {
  try {
    const p = gameScoresPath(game);
    const data = await fs.readFile(p, 'utf8');
    const parsed = JSON.parse(data) as ScoreEntry[];
    return parsed.sort((a, b) => b.score - a.score).slice(0, 100);
  } catch {
    return [];
  }
}

export async function saveScore(game: string, entry: ScoreEntry) {
  const dir = scoresDir();
  await fs.mkdir(dir, { recursive: true });
  const existing = await loadScores(game);
  existing.push(entry);
  const p = gameScoresPath(game);
  await fs.writeFile(p, JSON.stringify(existing.sort((a, b) => b.score - a.score).slice(0, 100), null, 2));
}
