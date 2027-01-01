//! Short effects on the table, from the events of each change: damage rises from a unit as a
//! red number, a unit that dies fades and shrinks where it stood under a red cross, a fight
//! starting rings its battlefield and stamps "FIGHT" (or "SHOWDOWN") across it, "END" when the
//! showdown ends, a point gained flies a diamond from the battlefield conquered to its player's
//! plate and rises there as "+1 CONQUER" (or HOLD), and a card
//! played, triggered or used on a target draws an arrow from its source to each target (so a
//! target chosen by itself, or by the opponent, is seen). Cards that change zones fly as small
//! cards between the piles beside each base and the hands: a draw from the deck, a discard,
//! burn or kill to the trash, a recycle or mulligan to the deck, a return to the hand (face up
//! when the viewer may see the card, else a back).

use arbiter_x_kernel::{CardId, ObjectId, PlayerId};
use arbiter_x_kernel_rift::Event;
use skia_safe::{Canvas, Point, Rect};

use super::App;
use crate::cardkit::fx::{Effect, Lanes, Waits};
use crate::riftbound::board::{self, Board, Key};
use crate::riftbound::paint::{self, CardSize};
use arbiter_x_kernel_rift::Location;

/// A player's plate, bar and piles as they were, while cards fly to or from them.
pub type HeldInfo = Waits<PlayerId, board::HeroInfo>;

/// The table's motion. A card in an effect: its name when the viewer may see it, else a
/// back. An effect on a card, a battlefield or a plate follows it by its key, an arrow or a
/// gain starts where its source is drawn now, and your new hand card waits for the card
/// flying to it.
pub type Stage = crate::cardkit::stage::Stage<Key, Option<CardId>>;

/// Where a player's pile is on `board` (`Key::Pile`): 0 the Main Deck, 1 the trash, 2 the
/// runes (on a wide window's plate).
fn pile_spot(board: &Board, player: PlayerId, row: u8) -> Option<Rect> {
	if row == 2 && !board.layout.compact {
		return board.element(Key::Hero(player)).map(|element| element.rect);
	}
	board.element(Key::Piles(player)).and_then(|element| {
		board::pile_spots(element.rect)
			.get(usize::from(row))
			.copied()
	})
}

impl App {
	/// The effects of `events`, placed with the board before (`old`: where a dead unit stood)
	/// and after the change.
	pub(super) fn add_fx(&mut self, events: &[Event], old: Option<&Board>, next: &Board) {
		let rect_of = |key: Key| {
			next.element(key)
				.or_else(|| old.and_then(|old| old.element(key)))
				.map(|element| element.rect)
		};
		self.add_flights(events, old, next);
		// The battlefield conquered just before a point is gained for it.
		let mut conquered: Option<u8> = None;
		for event in events {
			// Targets: from the source (a spell: its player's plate) to each target.
			let aimed = match event {
				Event::Played {
					player,
					target,
					later_targets,
					..
				} => Some((Key::Hero(*player), target, later_targets)),
				Event::Triggered {
					source,
					target,
					later_targets,
					..
				}
				| Event::Activated {
					source,
					target,
					later_targets,
					..
				} => Some((Key::Object(*source), target, later_targets)),
				_ => None,
			};
			if let Some((source, target, later)) = aimed {
				let from = rect_of(source).map(|rect| rect.center());
				for target in std::iter::once(target).chain(later).flatten() {
					let key = Key::Object(*target);
					if let (Some(from), Some(rect)) = (from, rect_of(key))
						&& rect.center() != from
					{
						self.stage
							.fx
							.add_from(Some(source), Some(key), Effect::Aim(from), rect);
					}
				}
				continue;
			}
			// What it shows, what it follows (a card, a battlefield, a plate), what it comes
			// from, and where.
			let mut from_key = None;
			let on_key = |key: Key| (Some(key), rect_of(key));
			let (kind, (on, rect)) = match event {
				Event::DamageDealt { unit, amount, .. } if *amount > 0 => {
					(Effect::Damage(*amount), on_key(Key::Object(*unit)))
				}
				// It has left the table: it dies where it stood.
				Event::UnitKilled { unit, card } => (
					Effect::Kill(Some(card.clone())),
					(
						None,
						old.and_then(|old| old.element(Key::Object(*unit)))
							.map(|element| element.rect),
					),
				),
				Event::CombatStarted { battlefield, .. } => (
					Effect::Stamp("Fight"),
					on_key(Key::Place(Location::Battlefield(*battlefield))),
				),
				Event::ShowdownStarted { battlefield, .. } => (
					Effect::Stamp("Showdown"),
					on_key(Key::Place(Location::Battlefield(*battlefield))),
				),
				// The showdown is over: its kills and the conquest come with it.
				Event::ShowdownEnded { battlefield } => (
					Effect::Stamp("End"),
					on_key(Key::Place(Location::Battlefield(*battlefield))),
				),
				Event::Conquered { battlefield, .. } => {
					conquered = Some(*battlefield);
					continue;
				}
				Event::PointsGained {
					player,
					amount,
					reason,
					..
				} => {
					let (word, from) = match reason {
						arbiter_x_kernel_rift::event::PointReason::Conquer => {
							from_key = conquered
								.take()
								.map(|index| Key::Place(Location::Battlefield(index)));
							(
								"Conquer",
								from_key.and_then(rect_of).map(|rect| rect.center()),
							)
						}
						arbiter_x_kernel_rift::event::PointReason::Hold => ("Hold", None),
						arbiter_x_kernel_rift::event::PointReason::BurnOut => ("Burn out", None),
						arbiter_x_kernel_rift::event::PointReason::Effect => ("", None),
					};
					(
						Effect::Gain(*amount, word, from),
						on_key(Key::Hero(*player)),
					)
				}
				_ => continue,
			};
			if let Some(rect) = rect {
				match kind {
					Effect::Stamp(word) => self.stage.fx.stamp_on(on, word, rect),
					kind => self.stage.fx.add_from(from_key, on, kind, rect),
				}
			}
		}
	}

	/// Cards changing zones: each flies from where it was to where it goes.
	fn add_flights(&mut self, events: &[Event], old: Option<&Board>, next: &Board) {
		let compact = next.layout.compact;
		let size = if compact { (30.0, 42.0) } else { (46.0, 64.0) };
		let at = |point: Point| {
			Rect::from_xywh(
				point.x - size.0 / 2.0,
				point.y - size.1 / 2.0,
				size.0,
				size.1,
			)
		};
		// A player's pile: 0 the Main Deck, 1 the trash, 2 the runes (on a wide window's plate).
		let pile = |player: PlayerId, row: u8| {
			pile_spot(next, player, row)
				.or_else(|| old.and_then(|old| pile_spot(old, player, row)))
				.map(|spot| at(spot.center()))
		};
		// A hand: yours along the bottom; theirs at the top (a phone: their bar).
		let hand = |player: PlayerId| {
			let layout = next.layout;
			let rect = if player == crate::riftbound::session::me() {
				layout.hand
			} else if compact {
				layout.bars[0]
			} else {
				layout.their_hand
			};
			Some(at(rect.center()))
		};
		// Where an object stood before the change (a card in the hand, a unit on the board).
		let was = |object: ObjectId| {
			old.and_then(|old| old.element(Key::Object(object)))
				.map(|element| at(element.rect.center()))
		};
		let mine = crate::riftbound::session::me();
		// From, to, the card if it shows, whose piles or hand it changes, your hand card that
		// waits for it, and the pile's spot it leaves, which it follows.
		type Flight = (
			Option<Rect>,
			Option<Rect>,
			Option<CardId>,
			PlayerId,
			Option<Key>,
			Option<Key>,
		);
		let mut flights: Vec<Flight> = Vec::new();
		for event in events {
			match event {
				Event::Drew {
					player,
					object,
					card,
				} => flights.push((
					pile(*player, 0),
					// Your card lands where it now stands in your hand.
					next.element(Key::Object(*object))
						.map(|element| element.rect)
						.or_else(|| hand(*player)),
					card.clone().filter(|_| *player == mine),
					*player,
					next.element(Key::Object(*object))
						.filter(|_| *player == mine)
						.map(|element| element.key),
					Some(Key::Pile(*player, 0)),
				)),
				Event::Burned { player, card, .. } => {
					flights.push((
						pile(*player, 0),
						pile(*player, 1),
						Some(card.clone()),
						*player,
						None,
						Some(Key::Pile(*player, 0)),
					));
				}
				Event::Discarded {
					player,
					object,
					card,
				} => flights.push((
					was(*object).or_else(|| hand(*player)),
					pile(*player, 1),
					Some(card.clone()),
					*player,
					None,
					None,
				)),
				Event::Put {
					object,
					card,
					player,
					to,
				} => {
					let to = match to {
						arbiter_x_kernel_rift::cards::PutTo::Trash
						| arbiter_x_kernel_rift::cards::PutTo::Banishment
						| arbiter_x_kernel_rift::cards::PutTo::BanishmentKept => pile(*player, 1),
						arbiter_x_kernel_rift::cards::PutTo::DeckTop
						| arbiter_x_kernel_rift::cards::PutTo::DeckBottom
						| arbiter_x_kernel_rift::cards::PutTo::DeckTopOrBottom => pile(*player, 0),
						// Your own card glides to its place in your hand by itself
						// (`Moves::follow`): a second one flying beside it would be one too many.
						arbiter_x_kernel_rift::cards::PutTo::Hand if *player != mine => {
							hand(*player)
						}
						_ => None,
					};
					flights.push((was(*object), to, Some(card.clone()), *player, None, None));
				}
				Event::UnitKilled { unit, card } => {
					// To its owner's trash (tokens leave none: the pile simply stays).
					let owner = old
						.and_then(|old| old.element(Key::Object(*unit)))
						.and_then(|element| element.card_view().map(|view| view.controller));
					if let Some(owner) = owner {
						flights.push((
							was(*unit),
							pile(owner, 1),
							Some(card.clone()),
							owner,
							None,
							None,
						));
					}
				}
				// Yours glides to its place in your hand by itself, as above.
				Event::ReturnedToHand { unit, player } if *player != mine => {
					flights.push((was(*unit), hand(*player), None, *player, None, None));
				}
				Event::Mulliganed { player, count } => {
					for _ in 0..*count {
						flights.push((hand(*player), pile(*player, 0), None, *player, None, None));
					}
				}
				_ => {}
			}
		}
		// Cards flying the same way leave one after the other.
		let mut lanes = Lanes::default();
		for (from, to, card, player, waits, source) in flights {
			let (Some(from), Some(to)) = (from, to) else {
				continue;
			};
			// A card to your hand lands in its own place there: the hand is where it goes, so
			// that cards drawn together leave in turn.
			let lane = match waits {
				Some(_) => hand(player).unwrap_or(to),
				None => to,
			};
			// Your new hand card is not drawn until it lands (else it would be there twice),
			// and the flight is how it comes: it does not also glide from where a card of the
			// same name just left (the one played that drew it, a unit that died).
			let lands = self
				.stage
				.fly(&mut lanes, waits, source, from, lane, to, card);
			// Until then the piles and hand show what they held before.
			let before = old
				.and_then(|old| old.element(Key::Piles(player)))
				.and_then(|element| match &element.kind {
					board::Kind::Piles(info) => Some(info.clone()),
					_ => None,
				});
			if let Some(before) = before {
				self.held_info.wait(player, before, lands);
			}
		}
	}

	/// What a plate, bar or piles column shows for this player: as before a card still flying
	/// to or from them.
	pub(super) fn shown_info<'a>(&'a self, info: &'a board::HeroInfo) -> &'a board::HeroInfo {
		self.held_info.shown(&info.player).unwrap_or(info)
	}

	/// A card waiting for the card flying to it (not drawn until it lands).
	pub(crate) fn awaits_flight(&self, key: Key) -> bool {
		self.stage.waiting(key)
	}

	/// The effects playing, by name (tests).
	#[cfg(test)]
	pub fn fx_names(&self) -> Vec<&'static str> {
		self.stage.fx.iter().map(|fx| fx.effect.name()).collect()
	}

	/// The most stamps showing on one place at the same time.
	#[cfg(test)]
	pub fn stamps_at_once(&self) -> usize {
		let showing: Vec<Rect> = self
			.stage
			.fx
			.iter()
			.filter(|fx| matches!(fx.effect, Effect::Stamp(_)) && fx.span.progress().is_some())
			.map(|fx| fx.rect)
			.collect();
		showing
			.iter()
			.map(|rect| showing.iter().filter(|other| *other == rect).count())
			.max()
			.unwrap_or(0)
	}

	#[cfg(test)]
	pub fn age_fx(&mut self, by: std::time::Duration) {
		self.stage.age(by);
		self.held_info.age(by);
	}

	pub(crate) fn prune_fx(&mut self) {
		self.stage.tick();
		self.held_info.prune();
	}

	pub(super) fn draw_fx(&self, canvas: &Canvas) {
		let Some(session) = self.session.as_ref() else {
			return;
		};
		let painter = &self.painter;
		// An effect on a card still on the table plays where the card is drawn now, and a
		// flight leaves a pile from where its spot is now.
		let place = |key: &Key| {
			let board = self.board.as_ref()?;
			match *key {
				Key::Pile(player, row) => pile_spot(board, player, row),
				key => Some(board.shown_rect(board.element(key)?, self.list.offset())),
			}
		};
		self.stage
			.draw(painter, canvas, place, |canvas, rect, card| {
				match card.as_ref().and_then(|card| session.pool.get(card)) {
					Some(def) => {
						paint::card_face(painter, canvas, rect, def, None, CardSize::Small)
					}
					None => paint::card_back(canvas, rect),
				}
			});
	}
}
