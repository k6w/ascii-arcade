//! Black Jack — single-deck, dealer hits soft 17, no splits or doubles.
//!
//! Player starts with 1000 chips, places a 50-chip bet per round, sees
//! their two cards plus the dealer's up-card, and chooses Hit or Stand.
//! Dealer plays to 17+ (hitting on soft 17). Standard 3:2 blackjack
//! payout. Phase 7's polish commit will add splits, doubles, and a
//! configurable bet size.

use std::num::NonZeroU32;

use arcade_core::{AppEvent, KeyCode, Rng, SessionResult};
use arcade_ui::ratatui::layout::{Alignment, Constraint, Direction as LayoutDir, Layout, Rect};
use arcade_ui::ratatui::style::{Modifier, Style};
use arcade_ui::ratatui::text::{Line, Span};
use arcade_ui::ratatui::widgets::{Block, Borders, Paragraph};
use arcade_ui::ratatui::Frame;
use arcade_ui::theme::Token;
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
        self.deck.pop().unwrap_or(Card { rank: 1, suit: Suit::Spades })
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
        let theme = ctx.theme;
        let tier = ctx.settings.color_override.resolve(ctx.capabilities.color);
        let unicode = matches!(ctx.settings.glyphs, arcade_ui::settings::GlyphMode::Unicode);

        let outer = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(theme.color(Token::Border, tier)))
            .title(Line::from(vec![
                Span::styled(
                    " Black Jack ",
                    Style::default()
                        .fg(theme.color(Token::Background, tier))
                        .bg(theme.color(Token::Accent, tier))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("  chips {}  bet {}  seed {}", self.chips, BET, self.seed)),
            ]));
        let inner = outer.inner(area);
        frame.render_widget(outer, area);

        let chunks = Layout::default()
            .direction(LayoutDir::Vertical)
            .constraints([
                Constraint::Length(5), // dealer
                Constraint::Length(5), // player
                Constraint::Length(2), // hud
            ])
            .split(inner);

        // Dealer hand: hide hole card if we're still on PlayerTurn.
        let dealer_lines = render_hand(
            "Dealer",
            &self.dealer,
            self.phase == Phase::PlayerTurn,
            theme,
            tier,
            unicode,
        );
        frame.render_widget(
            Paragraph::new(dealer_lines).alignment(Alignment::Center),
            chunks[0],
        );

        // Player hand always fully revealed.
        let player_lines = render_hand("You", &self.player, false, theme, tier, unicode);
        frame.render_widget(
            Paragraph::new(player_lines).alignment(Alignment::Center),
            chunks[1],
        );

        let hud_text = match (self.phase, self.outcome) {
            (Phase::PlayerTurn, _) => "[ H Hit  ·  S Stand  ·  Q Quit ]".to_string(),
            (Phase::DealerTurn, _) => "[ Dealer playing… ]".to_string(),
            (Phase::Settled, Outcome::PlayerBlackjack) => {
                format!("[ BLACKJACK!  +{} chips  ·  Enter for next hand  ·  Q quit ]", (BET * 3) / 2)
            }
            (Phase::Settled, Outcome::PlayerWin) => {
                format!("[ You win!  +{BET} chips  ·  Enter for next hand  ·  Q quit ]")
            }
            (Phase::Settled, Outcome::Push) => {
                "[ Push.  Bet returned  ·  Enter for next hand  ·  Q quit ]".to_string()
            }
            (Phase::Settled, Outcome::DealerWin) => {
                format!("[ Dealer wins.  −{BET} chips  ·  Enter for next hand  ·  Q quit ]")
            }
            (Phase::Settled, Outcome::PlayerBust) => {
                format!("[ BUST.  −{BET} chips  ·  Enter for next hand  ·  Q quit ]")
            }
            (Phase::Settled, Outcome::None) => {
                if self.chips < BET {
                    "[ Out of chips.  R rebuy ·  Q quit ]".to_string()
                } else {
                    "[ Enter for next hand  ·  Q quit ]".to_string()
                }
            }
        };
        let hud_color = match self.outcome {
            Outcome::PlayerWin | Outcome::PlayerBlackjack => theme.color(Token::Success, tier),
            Outcome::PlayerBust | Outcome::DealerWin => theme.color(Token::Hazard, tier),
            Outcome::Push => theme.color(Token::Warning, tier),
            Outcome::None => theme.color(Token::TextMuted, tier),
        };
        frame.render_widget(
            Paragraph::new(hud_text)
                .style(Style::default().fg(hud_color))
                .alignment(Alignment::Center),
            chunks[2],
        );
    }
}

fn render_hand(
    label: &str,
    hand: &[Card],
    hide_second: bool,
    theme: &arcade_ui::theme::Theme,
    tier: arcade_ui::ColorTier,
    unicode: bool,
) -> Vec<Line<'static>> {
    let (val, _) = hand_value(hand);
    let title = if hide_second {
        format!("{label}: ?")
    } else {
        format!("{label}: {val}")
    };
    let mut spans: Vec<Span<'static>> = Vec::with_capacity(hand.len() * 2);
    for (i, c) in hand.iter().enumerate() {
        if hide_second && i == 1 {
            spans.push(Span::styled(
                "[??]  ".to_string(),
                Style::default().fg(theme.color(Token::TextMuted, tier)),
            ));
            continue;
        }
        let suit_glyph = if unicode { c.suit.glyph() } else { c.suit.ascii() };
        let label = format!("[{}{}]  ", c.rank_label(), suit_glyph);
        spans.push(Span::styled(
            label,
            Style::default()
                .fg(theme.color(c.suit.token(), tier))
                .add_modifier(Modifier::BOLD),
        ));
    }
    vec![
        Line::from(Span::styled(
            title,
            Style::default()
                .fg(theme.color(Token::Accent, tier))
                .add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::from(spans),
    ]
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
        let h = vec![card(1, Suit::Spades), card(13, Suit::Hearts), card(5, Suit::Clubs)];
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
