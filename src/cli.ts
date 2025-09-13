#!/usr/bin/env node
import { Command } from 'commander';
import { showHub, launchGame, games } from './hub.js';
import { setTheme, getThemeName } from './core/theme.js';
import { loadScores } from './core/scores.js';

const program = new Command();
program
  .name('ascii-arcade')
  .description('Terminal ASCII game hub')
  .version('0.1.0')
  .option('--theme <name>', 'glyph theme: ascii|unicode', process.env.ASCII_ARCADE_THEME || 'unicode')
  .hook('preAction', (thisCommand) => {
    const opts = thisCommand.opts<{ theme?: string }>();
    setTheme(opts.theme);
  });

program
  .command('play')
  .argument('<game>', 'game key to play (e.g., snake)')
  .action(async (game: string) => {
    // theme is already set via preAction hook
    await launchGame(game);
  });

program
  .command('scores')
  .argument('<game>', 'game key to show scores for')
  .action(async (game: string) => {
    const scores = await loadScores(game);
    if (!scores.length) {
      // eslint-disable-next-line no-console
      console.log(`No scores for ${game} yet.`);
      return;
    }
    // eslint-disable-next-line no-console
    console.log(`Top scores for ${game}:`);
    for (const [i, s] of scores.entries()) {
      // eslint-disable-next-line no-console
      console.log(`${i + 1}. ${s.name} - ${s.score} (${s.at})`);
    }
  });

program
  .command('list')
  .description('List available games')
  .action(() => {
    // eslint-disable-next-line no-console
    console.log(`Available games (theme: ${getThemeName()}):`);
    for (const g of games) console.log(`- ${g.key} (${g.title})`);
  });

program
  .action(async () => {
    await showHub();
  });

program.parseAsync(process.argv);
