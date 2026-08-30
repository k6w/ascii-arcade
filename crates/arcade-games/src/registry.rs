//! Static registry of every playable game.
//!
//! Hand-rolled `pub static GAMES: &[GameFactory]` table — the documented
//! fallback when `inventory`-based auto-registration isn't desired or
//! doesn't work on a target platform. Each entry carries a tiny named
//! `*_create` factory so the table itself is `&'static`.

use arcade_core::{GameId, Genre, Rng, Tier};
use arcade_ui::{runtime::Screen, GameFactory};

use crate::{
    blackjack, connect_four, hangman, life, mastermind, minesweeper, reversi, snake, sudoku,
    tetris, twenty_forty_eight, wordle,
};

fn snake_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(snake::Snake::new(rng))
}

fn twenty_forty_eight_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(twenty_forty_eight::TwentyFortyEight::new(rng))
}

fn minesweeper_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(minesweeper::Minesweeper::new(rng))
}

fn tetris_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(tetris::Tetris::new(rng))
}

fn hangman_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(hangman::Hangman::new(rng))
}

fn life_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(life::Life::new(rng))
}

fn connect_four_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(connect_four::ConnectFour::new(rng))
}

fn blackjack_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(blackjack::BlackJack::new(rng))
}

fn mastermind_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(mastermind::Mastermind::new(rng))
}

fn wordle_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(wordle::Wordle::new(rng))
}

fn reversi_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(reversi::Reversi::new(rng))
}

fn sudoku_create(rng: &mut Rng) -> Box<dyn Screen> {
    Box::new(sudoku::Sudoku::new(rng))
}

/// Every game in the arcade. Order is the order shown in the hub menu —
/// keep it stable so high-score files don't reshuffle.
pub static GAMES: &[GameFactory] = &[
    GameFactory {
        id: GameId("snake"),
        title: "Snake",
        blurb: "Eat the food, grow longer, never bite yourself. Toroidal board, 12 Hz.",
        tier: Tier::One,
        genres: &[Genre::Arcade],
        create: snake_create,
    },
    GameFactory {
        id: GameId("tetris"),
        title: "Tetris",
        blurb: "Stack falling tetrominoes. Clear 4 rows at once for a Tetris (800 × level).",
        tier: Tier::One,
        genres: &[Genre::Puzzle, Genre::Arcade],
        create: tetris_create,
    },
    GameFactory {
        id: GameId("2048"),
        title: "2048",
        blurb: "Slide and merge powers of two. Reach the 2048 tile to win — or chase a high score.",
        tier: Tier::One,
        genres: &[Genre::Puzzle],
        create: twenty_forty_eight_create,
    },
    GameFactory {
        id: GameId("minesweeper"),
        title: "Minesweeper",
        blurb: "Reveal every safe cell. First click is always safe. 1/2/3 picks Easy/Medium/Hard.",
        tier: Tier::One,
        genres: &[Genre::Puzzle],
        create: minesweeper_create,
    },
    GameFactory {
        id: GameId("hangman"),
        title: "Hangman",
        blurb: "Guess the secret word before the gallows fills. 6 wrong letters and you lose.",
        tier: Tier::One,
        genres: &[Genre::Word],
        create: hangman_create,
    },
    GameFactory {
        id: GameId("life"),
        title: "Conway's Life",
        blurb: "Cellular-automaton sandbox on a 64×24 torus. Edit, run, watch patterns evolve.",
        tier: Tier::One,
        genres: &[Genre::Simulation, Genre::Puzzle],
        create: life_create,
    },
    GameFactory {
        id: GameId("connect-four"),
        title: "Connect Four",
        blurb: "Drop discs into the 7×6 grid and connect four. CPU opponent with simple blocking AI.",
        tier: Tier::One,
        genres: &[Genre::Board],
        create: connect_four_create,
    },
    GameFactory {
        id: GameId("blackjack"),
        title: "Black Jack",
        blurb: "Single-deck 21. Dealer hits soft 17. Hit / Stand to make 21. Start with 1000 chips.",
        tier: Tier::One,
        genres: &[Genre::Card],
        create: blackjack_create,
    },
    GameFactory {
        id: GameId("mastermind"),
        title: "Mastermind",
        blurb: "Crack the 4-peg secret code in 10 guesses. Black = right color & spot, White = right color.",
        tier: Tier::One,
        genres: &[Genre::Puzzle],
        create: mastermind_create,
    },
    GameFactory {
        id: GameId("wordle"),
        title: "Wordle",
        blurb: "Guess the 5-letter word in 6 tries. Green = right spot, Yellow = wrong spot, Gray = absent.",
        tier: Tier::One,
        genres: &[Genre::Word],
        create: wordle_create,
    },
    GameFactory {
        id: GameId("reversi"),
        title: "Reversi",
        blurb: "Othello on 8×8. Flip discs by sandwiching them. CPU uses corner-weighted evaluation.",
        tier: Tier::One,
        genres: &[Genre::Board],
        create: reversi_create,
    },
    GameFactory {
        id: GameId("sudoku"),
        title: "Sudoku",
        blurb: "Fill the 9×9 grid so every row, column, and 3×3 box has 1-9. Conflicts highlight in red.",
        tier: Tier::One,
        genres: &[Genre::Puzzle],
        create: sudoku_create,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_non_empty() {
        assert!(!GAMES.is_empty());
    }

    #[test]
    fn ids_are_unique() {
        let mut seen: Vec<&str> = GAMES.iter().map(|g| g.id.as_str()).collect();
        seen.sort_unstable();
        let original_len = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), original_len, "duplicate GameId in GAMES");
    }

    #[test]
    fn ids_are_kebab_case_ascii() {
        for g in GAMES {
            let id = g.id.as_str();
            assert!(!id.is_empty(), "empty id");
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                "id {id} must be lowercase + digits + dashes only"
            );
        }
    }
}
