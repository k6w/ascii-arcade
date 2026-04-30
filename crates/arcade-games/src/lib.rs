//! Game implementations for ASCII Arcade.
//!
//! Each game is a module under this crate. They are statically registered
//! into a single `GameFactory` table consumed by the hub and CLI; see the
//! `registry` module (added in Phase 6) for the discovery mechanism.
//!
//! # Tier 1 (16 games — Phase 7)
//!
//! Snake, Tetris, 2048, Minesweeper, Sudoku, Mastermind, Connect Four,
//! Reversi, Hangman, Wordle, Typing Test, Pipes, Battleship, Klondike,
//! Black Jack, Conway's Life.
//!
//! # Tier 2 (10 games — Phase 8)
//!
//! Chess, Checkers, Breakout, Asteroids, Pong, Frogger, Lunar Lander,
//! Bejeweled, Tower of Hanoi, mini-Roguelike.
//!
//! # Adding a game
//!
//! See `docs/ADDING_A_GAME.md` for the template and registration walkthrough
//! (added in Phase 6).

pub mod blackjack;
pub mod connect_four;
pub mod hangman;
pub mod life;
pub mod mastermind;
pub mod minesweeper;
pub mod registry;
pub mod reversi;
pub mod snake;
pub mod sudoku;
pub mod tetris;
pub mod twenty_forty_eight;
pub mod wordle;

pub use registry::GAMES;
