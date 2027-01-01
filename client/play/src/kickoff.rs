//! Who goes first: before a game, a blue die (you) and a red die (the opponent) are rolled; the
//! higher one chooses who starts (ties roll again). The game is made once the choice is known,
//! with `TestOverrides.first_player`, so the saved game replays the same.
//!
//! A match of several games (`Series`, a best of three) asks one thing more before each game:
//! each player chooses the battlefield they bring, of their three, less those they brought to
//! a game that was won or lost (a best of one takes one at random). Both choose without seeing
//! the other's. From the second game on, the loser of the game before chooses who goes first,
//! in place of the dice. Between the battlefields and that choice, the players sideboard
//! (`siding.rs`).
//!
//! `Kickoff` is made (`against_bot`, `with_person`, `next`), shown, given the player's choices
//! (`bring`, the sideboarding's, `choose_first`) and moved on by `tick`, until `start` gives the
//! game.

use std::sync::Arc;
use std::time::Duration;

use arbiter_x_kernel::{CardId, PlayerId};
use arbiter_x_kernel_rift::{CardPool, DeckList, GameSetup};
use arbiter_x_play::time::Instant;

use crate::Series;
use crate::lan::{Link, Message};
use crate::session::{BotKind, Session, me, set_opponent, set_seat, them};

mod siding;

use siding::Siding;

/// The battlefields of a game being chosen (a match of several games).
struct Fields {
	/// Those each seat may not bring again.
	used: [Vec<CardId>; 2],
	/// What each seat chose.
	picks: [Option<CardId>; 2],
	/// The game's number in the match, and the games won so far, by seat.
	game: u8,
	wins: [u8; 2],
	best_of: u8,
}

/// How long the dice are shown to tumble before they settle.
pub const ROLL: Duration = Duration::from_millis(1300);
/// When the bot won, how long its choice shows before the game starts by itself.
pub const BOT_PICK: Duration = Duration::from_millis(1900);

/// A game about to start: its setup, and the dice that decide who goes first.
pub struct Kickoff {
	setup: GameSetup,
	names: [String; 2],
	bot: BotKind,
	seed: u64,
	/// The dice, yours first (1 to 6, never equal).
	pub rolls: [u8; 2],
	/// How many times the dice were rolled (ties roll again).
	pub tries: u32,
	since: Instant,
	/// The other player on the local network (who picks when they won), and your seat.
	pub link: Option<Link>,
	seat: PlayerId,
	/// The other player's name ("Opponent" against a bot).
	opponent: String,
	/// A match of several games: the battlefields are chosen first.
	fields: Option<Fields>,
	/// Who chooses who goes first without the dice: the loser of the game before.
	chooser: Option<PlayerId>,
	/// The sideboarding before this game, when a deck may (`siding.rs`).
	siding: Option<Siding>,
	/// The decks this game's choices started from (those of the game before).
	decks: Vec<DeckList>,
	/// Counts the choices made and made again, of either player (`changes`).
	changes: u64,
}

impl Kickoff {
	/// The dice for `seed`; `seat` is yours (both players of a game on the local network roll
	/// the same dice from the same seed, P1's first).
	fn new(
		mut setup: GameSetup,
		names: [String; 2],
		bot: BotKind,
		seed: u64,
		seat: PlayerId,
	) -> Kickoff {
		setup.overrides.first_player = None;
		setup.overrides.battlefields.clear();
		let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
		let mut die = || {
			state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
			let mut z = state;
			z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
			z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
			(z ^ (z >> 31)) % 6 + 1
		};
		let mut tries = 0;
		let rolls = loop {
			tries += 1;
			let (first, second) = (die() as u8, die() as u8);
			if first != second {
				break if seat == PlayerId(0) {
					[first, second]
				} else {
					[second, first]
				};
			}
		};
		Kickoff {
			decks: setup.decks.clone(),
			setup,
			names,
			bot,
			seed,
			rolls,
			tries,
			since: Instant::now(),
			link: None,
			seat,
			opponent: "Opponent".into(),
			fields: None,
			chooser: None,
			siding: None,
			changes: 0,
		}
	}

	/// The game is part of `series`: its battlefields are chosen, and from the second game on
	/// the loser of the game before chooses who goes first.
	fn in_series(&mut self, series: &Series) {
		self.fields = Some(Fields {
			used: series.used.clone(),
			picks: [None, None],
			game: series.wins[0] + series.wins[1] + 1,
			wins: series.wins,
			best_of: series.best_of,
		});
		self.chooser = series.loser;
		// rules: deck.sideboard. From the second game on, not after a drawn game.
		if series.wins[0] + series.wins[1] > 0
			&& !series.drawn
			&& let Some(registered) = &series.registered
		{
			self.siding = Siding::new(registered);
		}
	}

	/// The other player is met through the common server, which keeps a seat.
	pub fn online(&self) -> bool {
		self.link.as_ref().is_some_and(|link| link.kept().is_some())
	}

	/// The choices before this game are made again from nothing (one of the two players
	/// came back from the game they saved, and holds none of them).
	fn again(&mut self, series: &Series) {
		self.setup.overrides.battlefields.clear();
		self.setup.decks.clone_from(&self.decks);
		self.siding = None;
		self.changes += 1;
		self.in_series(series);
		self.since = Instant::now();
	}

	/// The battlefields are still being chosen.
	pub fn choosing(&self) -> bool {
		self.fields
			.as_ref()
			.is_some_and(|fields| fields.picks.iter().any(Option::is_none))
	}

	/// The battlefields of `seat`'s deck, and whether each may be brought to this game (all of
	/// them once none is left).
	pub fn fields_of(&self, seat: PlayerId) -> Vec<(CardId, bool)> {
		let deck = &self.setup.decks[usize::from(seat.0)].battlefields;
		let used = self
			.fields
			.as_ref()
			.map(|fields| fields.used[usize::from(seat.0)].clone())
			.unwrap_or_default();
		let none_left = deck.iter().all(|card| used.contains(card));
		deck.iter()
			.map(|card| (card.clone(), none_left || !used.contains(card)))
			.collect()
	}

	/// `seat` brings `card`, if it may. Once both have chosen, the game's setup holds the two
	/// and who goes first is next. True when the choice was taken.
	pub fn pick_field(&mut self, seat: PlayerId, card: &CardId) -> bool {
		if !self
			.fields_of(seat)
			.iter()
			.any(|(each, free)| each == card && *free)
		{
			return false;
		}
		let Some(fields) = &mut self.fields else {
			return false;
		};
		if fields.picks[usize::from(seat.0)].is_some() {
			return false;
		}
		fields.picks[usize::from(seat.0)] = Some(card.clone());
		self.changes += 1;
		if let [Some(first), Some(second)] = &fields.picks {
			self.setup.overrides.battlefields =
				[(PlayerId(0), first.clone()), (PlayerId(1), second.clone())].into();
			self.since = Instant::now();
		}
		true
	}

	/// The bot's choice: one of those it may bring, by the seed.
	fn bot_field(&self, seat: PlayerId) -> Option<CardId> {
		let free: Vec<CardId> = self
			.fields_of(seat)
			.into_iter()
			.filter_map(|(card, free)| free.then_some(card))
			.collect();
		let at =
			((self.seed ^ u64::from(seat.0)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 33) as usize;
		(!free.is_empty()).then(|| free[at % free.len()].clone())
	}

	/// Moves the roll's clock back by `by` (tests).
	#[cfg(any(test, feature = "testing"))]
	pub fn age(&mut self, by: Duration) {
		self.since -= by;
	}

	/// You choose who goes first: your die is higher, or you lost the game before.
	pub fn you_won(&self) -> bool {
		match self.chooser {
			Some(chooser) => chooser == me(),
			None => self.rolls[0] > self.rolls[1],
		}
	}

	pub fn settled(&self) -> bool {
		self.chooser.is_some() || self.since.elapsed() >= ROLL
	}

	/// Something shown moves by itself: the dice roll, or the bot's choice counts down.
	pub fn moving(&self) -> bool {
		let counts = self.link.is_none() && !self.you_won();
		!self.choosing()
			&& !self.siding()
			&& (!self.settled() || (counts && self.since.elapsed() < ROLL + BOT_PICK))
	}

	/// Goes up when a player's choice is made, or all are made again: what is shown changed.
	pub fn changes(&self) -> u64 {
		self.changes
	}

	/// Who the bot sends first when it wins: itself, but a novice leaves it to chance.
	pub fn bot_pick(&self) -> PlayerId {
		match self.bot {
			BotKind::Novice => PlayerId((self.seed % 2) as u8),
			_ => them(),
		}
	}

	/// Whether the loser of the game before chooses who goes first, in place of the dice.
	pub fn by_loser(&self) -> bool {
		self.chooser.is_some()
	}

	/// How long the dice have been shown.
	pub fn rolling(&self) -> Duration {
		self.since.elapsed()
	}

	/// In a match: this game's number in it, how many games it is the best of, and the games
	/// won so far, by seat.
	pub fn in_match(&self) -> Option<(u8, u8, [u8; 2])> {
		let fields = self.fields.as_ref()?;
		Some((fields.game, fields.best_of, fields.wins))
	}

	/// What `seat` chose, if they have.
	pub fn picked(&self, seat: PlayerId) -> Option<&CardId> {
		self.fields.as_ref()?.picks[usize::from(seat.0)].as_ref()
	}

	// ==================
	// MARK: Starting
	// ==================

	/// Before a game against a bot, `names` and seat yours first. In a match (`series`) the
	/// bot has chosen its battlefield, and keeps its deck; with `watch`, so does the bot in
	/// your seat (nothing is asked: `start` with who `you_won` says).
	pub fn against_bot(
		setup: GameSetup,
		names: [String; 2],
		bot: BotKind,
		seed: u64,
		series: Option<&mut Series>,
		watch: bool,
	) -> Kickoff {
		set_seat(PlayerId(0));
		set_opponent("Opponent");
		let mut kickoff = Kickoff::new(setup, names, bot, seed, PlayerId(0));
		if let Some(series) = series {
			kickoff.join_series(series);
			let bots = if watch {
				vec![them(), me()]
			} else {
				vec![them()]
			};
			for seat in bots {
				kickoff.side_done(seat);
				if let Some(card) = kickoff.bot_field(seat) {
					kickoff.pick_field(seat, &card);
				}
			}
		}
		kickoff
	}

	/// Before a game with the player at the other end of `link`; `names` yours first, `seat`
	/// yours.
	pub fn with_person(
		setup: GameSetup,
		names: [String; 2],
		seed: u64,
		seat: PlayerId,
		link: Link,
		opponent: String,
		series: Option<&mut Series>,
	) -> Kickoff {
		set_seat(seat);
		set_opponent(&opponent);
		let mut kickoff = Kickoff::new(setup, names, BotKind::Tactical, seed, seat);
		kickoff.link = Some(link);
		kickoff.opponent = opponent;
		if let Some(series) = series {
			kickoff.join_series(series);
		}
		kickoff
	}

	/// The next game of a match with a person: the same decks and players, the next seed, the
	/// link taken from `session` with the battlefield they may have chosen already. None when
	/// the game has no link.
	pub fn next(session: &mut Session, series: Option<&mut Series>) -> Option<Kickoff> {
		let link = session.link.take()?;
		let mut kickoff = Kickoff::with_person(
			session.setup.clone(),
			session.deck_names.clone(),
			session.seed + 1,
			session.seat,
			link,
			session.opponent_name.clone(),
			series,
		);
		if let Some(card) = session.early_battlefield.take() {
			kickoff.pick_field(them(), &card);
		}
		Some(kickoff)
	}

	fn join_series(&mut self, series: &mut Series) {
		series
			.registered
			.get_or_insert_with(|| self.setup.decks.clone());
		self.in_series(series);
	}

	// ==================
	// MARK: Going on
	// ==================

	/// You bring the battlefield `card`, if you may; the other player is told.
	pub fn bring(&mut self, card: &CardId) {
		if self.pick_field(me(), card)
			&& let Some(link) = &mut self.link
		{
			link.send(&Message::Battlefield { card: card.clone() });
		}
	}

	/// You chose who goes first (`you_won`): the other player is told. `start` is next.
	pub fn choose_first(&mut self, first: PlayerId) {
		if let Some(link) = &mut self.link {
			link.send(&Message::Pick { first: first.0 });
		}
	}

	/// The game, with `first` going first.
	pub fn start(self, pool: Arc<CardPool>, first: PlayerId) -> Result<Session, String> {
		let mut setup = self.setup;
		setup.overrides.first_player = Some(first);
		match self.link {
			Some(link) => Session::lan(
				pool,
				setup,
				self.seed,
				self.seat,
				self.names,
				link,
				self.opponent,
			),
			None => Session::new(pool, setup, self.seed, self.bot, self.names),
		}
	}

	/// Hears the other player, and lets a bot's choice start the game after a moment. `pool`
	/// is asked for only when their deck came.
	pub fn tick(&mut self, pool: impl FnOnce() -> Arc<CardPool>, series: Option<&Series>) -> Step {
		if self.choosing() || self.siding() {
			// The other player's battlefield, then their deck for this game, when they come.
			self.side_send();
			let message = self.poll(series);
			let left = self.left();
			match message {
				Some(Message::Battlefield { card }) => {
					self.pick_field(them(), &card);
				}
				Some(Message::Sideboard { deck }) => {
					if !self.side_from(&pool(), them(), deck) {
						return Step::Left(
							"The other player left (their deck for this game is not their registered one)."
								.into(),
						);
					}
				}
				_ => {}
			}
			return left.map_or(Step::Waits, Step::Left);
		}
		if self.link.is_none() {
			return if !self.you_won() && self.since.elapsed() >= ROLL + BOT_PICK {
				Step::Starts(self.bot_pick())
			} else {
				Step::Waits
			};
		}
		if !self.settled() {
			return Step::Waits;
		}
		match self.poll(series) {
			Some(Message::Pick { first }) if !self.you_won() && first < 2 => {
				Step::Starts(PlayerId(first))
			}
			_ => self.left().map_or(Step::Waits, Step::Left),
		}
	}

	/// What the other player sent. When one of the two came back from the game they saved
	/// (the match's last), the choices of this game are made again and the other is told
	/// this side waits at this game.
	fn poll(&mut self, series: Option<&Series>) -> Option<Message> {
		let link = self.link.as_mut()?;
		let message = link.poll();
		if link.take_reset() {
			link.send(&Message::Sync {
				game: self.seed,
				len: 0,
				hash: 0,
			});
			if let Some(series) = series {
				self.again(series);
			}
		}
		message
	}

	/// What to say of a link that ended before the game: the other player's leaving, or this
	/// side's connection.
	fn left(&self) -> Option<String> {
		let link = self.link.as_ref()?;
		let reason = link.lost.as_deref()?;
		Some(if link.other_left() {
			format!("The other player left ({reason}).")
		} else {
			format!("The connection was lost ({reason}).")
		})
	}
}

/// What `Kickoff::tick` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
	/// Nothing to do yet: a choice, the dice or the other player are waited for.
	Waits,
	/// The game starts, with this player going first (`Kickoff::start`).
	Starts(PlayerId),
	/// There is no game: why, in words.
	Left(String),
}
