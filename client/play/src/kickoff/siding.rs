//! Sideboarding between two games of a match (rules: deck.sideboard). Once both battlefields
//! are chosen, face down, a player whose deck has a sideboard may swap cards of the Main Deck
//! with cards of the sideboard, one for one, and take another champion of the Main Deck as the
//! Chosen Champion; then the battlefields show and who goes first is decided. Not before the
//! first game, and not after a drawn game.
//!
//! Only the deck of the game about to start changes: the player's saved deck is never written,
//! the match keeps the decks as they were registered (Reset goes back to them), and a new match
//! starts from them again. A bot does not sideboard.

use super::*;

/// The sideboarding of one game.
pub struct Siding {
	/// The decks as the match started with them, by seat.
	registered: Vec<DeckList>,
	/// Who has finished, by seat (a deck without a sideboard has nothing to do).
	done: [bool; 2],
	/// The deck was sent to the other player (the local network).
	sent: bool,
	/// The first row of a swap: whether it is in the sideboard, and its card.
	picked: Option<(bool, CardId)>,
	/// Why the last swap was refused.
	note: Option<String>,
}

impl Siding {
	/// The sideboarding of a game whose players registered `registered`; none when no deck has
	/// a sideboard.
	pub(super) fn new(registered: &[DeckList]) -> Option<Siding> {
		let done = [0, 1].map(|seat| {
			registered
				.get(seat)
				.is_none_or(|deck| deck.sideboard.is_empty())
		});
		(!(done[0] && done[1])).then(|| Siding {
			registered: registered.to_vec(),
			done,
			sent: false,
			picked: None,
			note: None,
		})
	}

	fn over(&self) -> bool {
		self.done[0] && self.done[1]
	}
}

impl Kickoff {
	/// The players are sideboarding (the battlefields are chosen, face down).
	pub fn siding(&self) -> bool {
		!self.choosing() && self.siding.as_ref().is_some_and(|siding| !siding.over())
	}

	/// `seat` has finished sideboarding.
	pub fn sided(&self, seat: PlayerId) -> bool {
		self.siding
			.as_ref()
			.is_none_or(|siding| siding.done[usize::from(seat.0)])
	}

	/// The deck `seat` brings to this game.
	pub fn deck_of(&self, seat: PlayerId) -> &DeckList {
		&self.setup.decks[usize::from(seat.0)]
	}

	/// The first row of your swap, if one is picked.
	pub fn side_picked(&self) -> Option<&(bool, CardId)> {
		self.siding.as_ref()?.picked.as_ref()
	}

	/// A row of your deck (`side`: of its sideboard) is tapped: the first is picked, a second
	/// one in the other part swaps a copy of each, if the deck stays legal.
	pub fn side_pick(&mut self, pool: &CardPool, side: bool, card: &CardId) {
		let seat = usize::from(me().0);
		let Some(siding) = &mut self.siding else {
			return;
		};
		if siding.done[seat] {
			return;
		}
		siding.note = None;
		let (out, into) = match siding.picked.take() {
			Some((picked_side, picked)) if picked_side == side => {
				if picked != *card {
					siding.picked = Some((side, card.clone()));
				}
				return;
			}
			Some((_, picked)) if side => (picked, card.clone()),
			Some((_, picked)) => (card.clone(), picked),
			None => {
				siding.picked = Some((side, card.clone()));
				return;
			}
		};
		let mut deck = self.setup.decks[seat].clone();
		if !deck.swap_in(&out, &into) {
			return;
		}
		match crate::deckbuild::check(pool, &deck) {
			Ok(()) => self.setup.decks[seat] = deck,
			Err(error) => siding.note = Some(format!("Not legal: {error}.")),
		}
	}

	/// Says why a tap changed nothing.
	pub fn side_note(&mut self, note: &str) {
		if let Some(siding) = &mut self.siding {
			siding.picked = None;
			siding.note = Some(note.into());
		}
	}

	/// The champions your deck could start with, by name, and which one is chosen.
	pub fn side_champions(&self, pool: &CardPool) -> (Vec<CardId>, usize) {
		let deck = self.deck_of(me());
		let mut champions = deck.champions(pool);
		champions.sort_by_key(|id| pool.get(id).map(|card| card.name.clone()));
		let chosen = champions
			.iter()
			.position(|id| *id == deck.champion)
			.unwrap_or(0);
		(champions, chosen)
	}

	/// The next champion of your Main Deck becomes the Chosen Champion.
	pub fn side_champion(&mut self, pool: &CardPool) {
		let seat = usize::from(me().0);
		if self.sided(me()) {
			return;
		}
		let (champions, chosen) = self.side_champions(pool);
		if champions.len() > 1 {
			let next = champions[(chosen + 1) % champions.len()].clone();
			self.setup.decks[seat].choose_champion(&next);
		}
	}

	/// Your deck as it was registered.
	pub fn side_reset(&mut self) {
		let seat = usize::from(me().0);
		if let Some(siding) = &mut self.siding
			&& !siding.done[seat]
			&& let Some(deck) = siding.registered.get(seat)
		{
			self.setup.decks[seat] = deck.clone();
			siding.picked = None;
			siding.note = None;
		}
	}

	/// `seat` has finished; once both have, who goes first is next.
	pub fn side_done(&mut self, seat: PlayerId) {
		let Some(siding) = &mut self.siding else {
			return;
		};
		siding.done[usize::from(seat.0)] = true;
		self.changes += 1;
		if seat == me() {
			siding.picked = None;
			siding.note = None;
		}
		if siding.over() {
			self.since = Instant::now();
		}
	}

	/// The other player's deck for this game came: taken if it is their registered deck
	/// sideboarded and legal. False if it is not.
	pub(super) fn side_from(&mut self, pool: &CardPool, seat: PlayerId, deck: DeckList) -> bool {
		let at = usize::from(seat.0);
		let known = self
			.siding
			.as_ref()
			.and_then(|siding| siding.registered.get(at))
			.is_some_and(|registered| deck.same_cards(registered));
		if !known || crate::deckbuild::check(pool, &deck).is_err() {
			return false;
		}
		self.setup.decks[at] = deck;
		self.side_done(seat);
		true
	}

	/// On the local network, your finished deck goes to the other player, once.
	pub fn side_send(&mut self) {
		let me = me();
		let deck = self.deck_of(me).clone();
		if let (Some(siding), Some(link)) = (&mut self.siding, &mut self.link)
			&& siding.done[usize::from(me.0)]
			&& !siding.sent
			&& siding
				.registered
				.get(usize::from(me.0))
				.is_some_and(|registered| !registered.sideboard.is_empty())
		{
			siding.sent = true;
			link.send(&Message::Sideboard { deck });
		}
	}

	/// How many more copies of `card` this part of your deck holds than it registered (`side`:
	/// the sideboard).
	pub fn side_gain(&self, side: bool, card: &CardId) -> usize {
		let me = me();
		let part = |deck: &DeckList| {
			let cards = if side {
				&deck.sideboard
			} else {
				&deck.main_deck
			};
			cards.iter().filter(|each| *each == card).count()
		};
		let before = self
			.siding
			.as_ref()
			.and_then(|siding| siding.registered.get(usize::from(me.0)))
			.map_or(0, part);
		part(self.deck_of(me)).saturating_sub(before)
	}

	/// Why the last swap was refused.
	pub fn side_refused(&self) -> Option<&str> {
		self.siding.as_ref()?.note.as_deref()
	}
}
