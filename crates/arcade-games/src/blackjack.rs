//! Black Jack — single-deck, dealer hits soft 17, no splits or doubles.
//!
//! Player starts with 1000 chips, places a 50-chip bet per round, sees
//! their two cards plus the dealer's up-card, and chooses Hit or Stand.
//! Dealer plays to 17+ (hitting on soft 17). Standard 3:2 blackjack
//! payout. Phase 7's polish commit will add splits, doubles, and a
//! configurable bet size.

use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Rect};
use arcade_ui::ratatui::style::Style;
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::Paragraph;
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
use arcade_ui::widgets::{self, hint, stat, stat_in, Chrome, Overlay, Ui};
use arcade_ui::{record_session, RuntimeCtx, Screen, ScreenOutcome};

const STARTING_CHIPS: i64 = 1000;
const BET: i64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

impl Suit {
    fn glyph(self) -> &'static str {
        match self {
            Suit::Spades => "♠",
            Suit::Hearts => "♥",
            Suit::Diamonds => "♦",
            Suit::Clubs => "♣",
        }
    }

    fn ascii(self) -> &'static str {
        match self {
            Suit::Spades => "S",
            Suit::Hearts => "H",
            Suit::Diamonds => "D",
            Suit::Clubs => "C",
        }
    }

    fn token(self) -> Token {
        match self {
            Suit::Hearts | Suit::Diamonds => Token::Slot1, // red
            Suit::Spades | Suit::Clubs => Token::Text,     // black/text
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Card {
    rank: u8, // 1 (Ace) .. 13 (King)
    suit: Suit,
}

impl Card {
    fn rank_label(self) -> String {
        match self.rank {
            1 => "A".to_string(),
            11 => "J".to_string(),
            12 => "Q".to_string(),
            13 => "K".to_string(),
            n => n.to_string(),
        }
    }

    fn point_value(self) -> u8 {
        match self.rank {
            1 => 11, // ace high; downgraded to 1 if needed
            2..=10 => self.rank,
            _ => 10,
        }
    }
}

fn fresh_deck() -> Vec<Card> {
    let mut d = Vec::with_capacity(52);
    for suit in [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs] {
        for rank in 1..=13u8 {
            d.push(Card { rank, suit });
        }
    }
    d
}

fn hand_value(hand: &[Card]) -> (u8, bool) {
    // Returns (best_value, is_soft). Aces count as 11 unless it would bust.
    let mut total: u8 = 0;
    let mut aces = 0u8;
    for c in hand {
        total = total.saturating_add(c.point_value());
        if c.rank == 1 {
            aces += 1;
        }
    }
    while total > 21 && aces > 0 {
        total -= 10;
        aces -= 1;
    }
    let is_soft = aces > 0 && total <= 21;
    (total, is_soft)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    PlayerTurn,
    DealerTurn,
    Settled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    None,
    PlayerBlackjack, // 3:2 payout
    PlayerWin,
    Push,
    DealerWin,
    PlayerBust,
}

#[derive(Debug)]
pub struct BlackJack {
    deck: Vec<Card>,
    player: Vec<Card>,
    dealer: Vec<Card>,
    phase: Phase,
    outcome: Outcome,
    chips: i64,
    seed: u64,
    /// Best chip total seen across the run; recorded on quit/exit so the
    /// leaderboard tracks "highest chip stack ever reached this session".
    peak_chips: i64,
}

impl BlackJack {
    pub fn new(rng: &mut Rng) -> Self {
        let seed = rng.seed();
        let mut g = Self {
            deck: Vec::new(),
            player: Vec::new(),
            dealer: Vec::new(),
            phase: Phase::PlayerTurn,
            outcome: Outcome::None,
            chips: STARTING_CHIPS,
            seed,
            peak_chips: STARTING_CHIPS,
        };
        g.start_round(rng);
        g
    }

    fn shuffle_new_deck(&mut self, rng: &mut Rng) {
        self.deck = fresh_deck();
        rng.shuffle(&mut self.deck);
    }

    fn draw(&mut self, rng: &mut Rng) -> Card {
        if self.deck.len() < 8 {
            self.shuffle_new_deck(rng);
        }
        self.deck.pop().unwrap_or(Card {
            rank: 1,
            suit: Suit::Spades,
        })
    }

    fn start_round(&mut self, rng: &mut Rng) {
        if self.chips < BET {
            self.phase = Phase::Settled;
            self.outcome = Outcome::None;
            return;
        }
        self.chips -= BET;
        self.player.clear();
        self.dealer.clear();
        if self.deck.len() < 16 {
            self.shuffle_new_deck(rng);
        }
        // Deal: player, dealer, player, dealer.
        let p1 = self.draw(rng);
        let d1 = self.draw(rng);
        let p2 = self.draw(rng);
        let d2 = self.draw(rng);
        self.player.push(p1);
        self.player.push(p2);
        self.dealer.push(d1);
        self.dealer.push(d2);
        self.phase = Phase::PlayerTurn;
        self.outcome = Outcome::None;

        // Natural blackjacks resolve immediately.
        let (pv, _) = hand_value(&self.player);
        let (dv, _) = hand_value(&self.dealer);
        if pv == 21 || dv == 21 {
            self.phase = Phase::Settled;
            self.outcome = match (pv == 21, dv == 21) {
                (true, true) => {
                    self.chips += BET; // push: bet returned
                    Outcome::Push
                }
                (true, false) => {
                    // 3:2 payout: bet * 2.5
                    self.chips += (BET * 5) / 2;
                    Outcome::PlayerBlackjack
                }
                (false, true) => Outcome::DealerWin,
                _ => Outcome::None,
            };
        }
    }

    fn hit(&mut self, rng: &mut Rng) {
        if self.phase != Phase::PlayerTurn {
            return;
        }
        let c = self.draw(rng);
        self.player.push(c);
        let (v, _) = hand_value(&self.player);
        if v > 21 {
            self.phase = Phase::Settled;
            self.outcome = Outcome::PlayerBust;
        } else if v == 21 {
            self.stand(rng);
        }
    }

    fn stand(&mut self, rng: &mut Rng) {
        if self.phase != Phase::PlayerTurn {
            return;
        }
        self.phase = Phase::DealerTurn;
        // Dealer plays out: hit until 17+ (hits soft 17 too).
        loop {
            let (v, is_soft) = hand_value(&self.dealer);
            if v > 21 {
                break;
            }
            if v >= 17 && !(is_soft && v == 17) {
                break;
            }
            let c = self.draw(rng);
            self.dealer.push(c);
        }
        self.settle();
    }

    fn settle(&mut self) {
        let (pv, _) = hand_value(&self.player);
        let (dv, _) = hand_value(&self.dealer);
        self.outcome = if pv > 21 {
            Outcome::PlayerBust
        } else if dv > 21 || pv > dv {
            self.chips += BET * 2;
            Outcome::PlayerWin
        } else if pv == dv {
            self.chips += BET;
            Outcome::Push
        } else {
            Outcome::DealerWin
        };
        self.phase = Phase::Settled;
        if self.chips > self.peak_chips {
            self.peak_chips = self.chips;
        }
    }

    fn next_round(&mut self, rng: &mut Rng) {
        self.start_round(rng);
        if self.chips > self.peak_chips {
            self.peak_chips = self.chips;
        }
    }

    fn record_on_exit(&self, ctx: &mut RuntimeCtx<'_>) {
        if self.peak_chips == STARTING_CHIPS && self.chips == STARTING_CHIPS {
            // Player opened it and quit — nothing to record.
            return;
        }
        let result = if self.peak_chips > STARTING_CHIPS {
            SessionResult::Won
        } else {
            SessionResult::Lost
        };
        record_session(ctx, "blackjack", self.peak_chips, result, Some(self.seed));
    }
}

impl Screen for BlackJack {
    fn tick_hz(&self) -> Option<NonZeroU32> {
        None
    }

    fn handle_event(&mut self, event: &AppEvent, ctx: &mut RuntimeCtx<'_>) -> ScreenOutcome {
        let AppEvent::Key(k) = event else {
            return ScreenOutcome::Continue;
        };
        if matches!(k.code, KeyCode::Char('c')) && k.modifiers.ctrl {
            return ScreenOutcome::Quit;
        }
        match k.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => {
                self.record_on_exit(ctx);
                ScreenOutcome::Pop
            }
            KeyCode::Char('h' | 'H') if self.phase == Phase::PlayerTurn => {
                self.hit(ctx.rng);
                ScreenOutcome::Continue
            }
            KeyCode::Char('s' | 'S') if self.phase == Phase::PlayerTurn => {
                self.stand(ctx.rng);
                ScreenOutcome::Continue
            }
            KeyCode::Enter | KeyCode::Char(' ') if self.phase == Phase::Settled => {
                if self.chips < BET {
                    return ScreenOutcome::Continue;
                }
                self.next_round(ctx.rng);
                ScreenOutcome::Continue
            }
            KeyCode::Char('r' | 'R') if self.chips < BET => {
                self.chips = STARTING_CHIPS;
                self.next_round(ctx.rng);
                ScreenOutcome::Continue
            }
            _ => ScreenOutcome::Continue,
        }
    }

    fn render(&mut self, frame: &mut Frame<'_>, area: Rect, ctx: &mut RuntimeCtx<'_>) {
        let ui = Ui::new(ctx);
        let stage_h = HAND_H * 2 + 3;
        if widgets::too_small(frame, area, &ui, 46, stage_h + 4) {
            return;
        }

        let hide_hole = self.phase == Phase::PlayerTurn;
        let (player_val, player_soft) = hand_value(&self.player);
        let (dealer_val, _) = hand_value(&self.dealer);

        let mut chrome = Chrome::new("Black Jack")
            .stats(vec![
                stat_in(
                    "chips",
                    self.chips,
                    if self.chips >= STARTING_CHIPS {
                        Token::Success
                    } else {
                        Token::Text
                    },
                ),
                stat("bet", BET),
                stat("peak", self.peak_chips),
            ])
            .hints(match self.phase {
                Phase::PlayerTurn => vec![hint("h", "hit"), hint("s", "stand"), hint("q", "quit")],
                _ => vec![
                    hint("enter", "next hand"),
                    hint("r", "rebuy"),
                    hint("q", "quit"),
                ],
            });
        if let Some((label, token)) = outcome_chip(self.phase, self.outcome) {
            chrome = chrome.status(label, token);
        }
        let content = chrome.render(frame, area, &ui);

        let stage = widgets::center(content, content.width, stage_h);
        let dealer_area = Rect {
            height: HAND_H + 1,
            ..stage
        };
        let player_area = Rect {
            y: stage.y + HAND_H + 2,
            height: HAND_H + 1,
            ..stage
        };
        render_hand(
            frame,
            dealer_area,
            &ui,
            "DEALER",
            &self.dealer,
            hide_hole,
            if hide_hole { None } else { Some(dealer_val) },
            false,
        );
        render_hand(
            frame,
            player_area,
            &ui,
            "YOU",
            &self.player,
            false,
            Some(player_val),
            player_soft,
        );

        if self.phase == Phase::Settled {
            let (title, token, body) = settle_text(self.outcome, self.chips);
            Overlay::new(title, token)
                .line(body, ui.bold(Token::Accent))
                .line(format!("Chips: {}", self.chips), ui.fg(Token::Text))
                .line("", ui.fg(Token::Text))
                .line(
                    if self.chips < BET {
                        "R to rebuy  ·  Q to quit"
                    } else {
                        "Enter for the next hand  ·  Q to quit"
                    },
                    ui.fg(Token::TextMuted),
                )
                .render(frame, content, &ui);
        }
    }
}

/// Card art size: five columns wide, four rows tall.
const CARD_W: usize = 7;
const CARD_H: u16 = 5;
const HAND_H: u16 = CARD_H + 1;

/// One labelled hand: a caption line, then the cards drawn as small framed
/// rectangles rather than `[3♦]` text.
#[allow(clippy::too_many_arguments)]
fn render_hand(
    frame: &mut Frame<'_>,
    area: Rect,
    ui: &Ui<'_>,
    label: &str,
    hand: &[Card],
    hide_second: bool,
    value: Option<u8>,
    soft: bool,
) {
    let mut caption = vec![
        Span::styled(format!("{label}  "), ui.bold(Token::TextMuted)),
        Span::styled(
            value.map_or_else(|| "?".to_string(), |v| v.to_string()),
            ui.bold(match value {
                Some(v) if v > 21 => Token::Hazard,
                Some(21) => Token::Success,
                _ => Token::Accent,
            }),
        ),
    ];
    if soft && value.is_some_and(|v| v <= 21) {
        caption.push(Span::styled("  soft", ui.fg(Token::TextMuted)));
    }
    frame.render_widget(
        Paragraph::new(Line::from(caption)).alignment(Alignment::Center),
        Rect { height: 1, ..area },
    );

    // Compose all cards side by side, row band by row band.
    let arts: Vec<(Vec<String>, Token)> = hand
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if hide_second && i == 1 {
                (card_back(ui), Token::TextMuted)
            } else {
                (card_face(*c, ui), c.suit.token())
            }
        })
        .collect();

    let mut lines: Vec<Line<'_>> = Vec::with_capacity(usize::from(CARD_H));
    for row in 0..usize::from(CARD_H) {
        let mut spans: Vec<Span<'_>> = Vec::with_capacity(arts.len() * 2);
        for (art, token) in &arts {
            spans.push(Span::styled(
                art[row].clone(),
                Style::default()
                    .fg(ui.color(*token))
                    .bg(ui.color(Token::Surface)),
            ));
            spans.push(Span::raw(" "));
        }
        spans.pop();
        lines.push(Line::from(spans));
    }
    frame.render_widget(
        Paragraph::new(lines).alignment(Alignment::Center),
        Rect {
            y: area.y + 1,
            height: CARD_H,
            ..area
        },
    );
}

/// Four rows of art for a face-up card.
fn card_face(c: Card, ui: &Ui<'_>) -> Vec<String> {
    let (tl, tr, bl, br, h, v) = if ui.unicode() {
        ("╭", "╮", "╰", "╯", "─", "│")
    } else {
        ("+", "+", "+", "+", "-", "|")
    };
    let rank = c.rank_label();
    let suit = if ui.unicode() {
        c.suit.glyph()
    } else {
        c.suit.ascii()
    };
    let inner = CARD_W - 2;
    let pip = format!("{rank}{suit}");
    let pad = inner - pip.chars().count();
    vec![
        format!("{tl}{}{tr}", h.repeat(inner)),
        format!("{v}{pip}{}{v}", " ".repeat(pad)),
        format!("{v}{}{v}", widgets::pad_center(suit, inner as u16)),
        format!("{v}{}{pip}{v}", " ".repeat(pad)),
        format!("{bl}{}{br}", h.repeat(inner)),
    ]
}

/// Four rows of art for the dealer's hole card.
fn card_back(ui: &Ui<'_>) -> Vec<String> {
    let (tl, tr, bl, br, h, v) = if ui.unicode() {
        ("╭", "╮", "╰", "╯", "─", "│")
    } else {
        ("+", "+", "+", "+", "-", "|")
    };
    let inner = CARD_W - 2;
    let fill = ui.pick("▚", "x").repeat(inner);
    vec![
        format!("{tl}{}{tr}", h.repeat(inner)),
        format!("{v}{fill}{v}"),
        format!("{v}{fill}{v}"),
        format!("{v}{fill}{v}"),
        format!("{bl}{}{br}", h.repeat(inner)),
    ]
}

/// Short status word for the footer chip.
fn outcome_chip(phase: Phase, outcome: Outcome) -> Option<(&'static str, Token)> {
    match (phase, outcome) {
        (Phase::PlayerTurn, _) => Some(("YOUR MOVE", Token::Accent)),
        (Phase::DealerTurn, _) => Some(("DEALER PLAYS", Token::TextMuted)),
        (Phase::Settled, Outcome::PlayerBlackjack) => Some(("BLACKJACK", Token::Success)),
        (Phase::Settled, Outcome::PlayerWin) => Some(("YOU WIN", Token::Success)),
        (Phase::Settled, Outcome::Push) => Some(("PUSH", Token::Warning)),
        (Phase::Settled, Outcome::DealerWin) => Some(("DEALER WINS", Token::Hazard)),
        (Phase::Settled, Outcome::PlayerBust) => Some(("BUST", Token::Hazard)),
        (Phase::Settled, Outcome::None) => None,
    }
}

/// Title, tint, and body copy for the settle overlay.
fn settle_text(outcome: Outcome, chips: i64) -> (&'static str, Token, String) {
    match outcome {
        Outcome::PlayerBlackjack => (
            "Blackjack",
            Token::Success,
            format!("Natural 21 — you win {} chips", (BET * 3) / 2),
        ),
        Outcome::PlayerWin => ("You Win", Token::Success, format!("+{BET} chips")),
        Outcome::Push => ("Push", Token::Warning, "Bet returned".to_string()),
        Outcome::DealerWin => ("Dealer Wins", Token::Hazard, format!("−{BET} chips")),
        Outcome::PlayerBust => ("Bust", Token::Hazard, format!("Over 21 — −{BET} chips")),
        Outcome::None if chips < BET => (
            "Out of Chips",
            Token::Hazard,
            "Not enough for another bet".to_string(),
        ),
        Outcome::None => ("Next Hand", Token::Accent, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: u8, suit: Suit) -> Card {
        Card { rank, suit }
    }

    #[test]
    fn deck_has_52_unique_cards() {
        let d = fresh_deck();
        assert_eq!(d.len(), 52);
        // No duplicates.
        let mut sorted: Vec<(u8, &str)> = d.iter().map(|c| (c.rank, c.suit.ascii())).collect();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 52);
    }

    #[test]
    fn ace_counts_eleven_when_safe() {
        let h = vec![card(1, Suit::Spades), card(7, Suit::Hearts)];
        let (v, soft) = hand_value(&h);
        assert_eq!(v, 18);
        assert!(soft);
    }

    #[test]
    fn ace_downgrades_to_one_to_avoid_bust() {
        let h = vec![
            card(1, Suit::Spades),
            card(13, Suit::Hearts),
            card(5, Suit::Clubs),
        ];
        let (v, soft) = hand_value(&h);
        // King = 10, Ace upgraded would be 26 -> downgrade to 16.
        assert_eq!(v, 16);
        assert!(!soft);
    }

    #[test]
    fn natural_21_is_blackjack() {
        let h = vec![card(1, Suit::Spades), card(10, Suit::Hearts)];
        let (v, _) = hand_value(&h);
        assert_eq!(v, 21);
    }

    #[test]
    fn ranks_2_through_10_have_face_value() {
        for r in 2..=10 {
            let c = card(r, Suit::Diamonds);
            assert_eq!(c.point_value(), r);
        }
    }

    #[test]
    fn face_cards_score_ten() {
        for r in 11..=13 {
            assert_eq!(card(r, Suit::Clubs).point_value(), 10);
        }
    }
}
