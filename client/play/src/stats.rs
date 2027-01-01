//! What a finished game says in numbers. A game is played again from its record, and its
//! events are counted for both sides (`Reader`); a few of the numbers of every game are kept
//! apart from the games themselves (`Summary`, one line each in `statistics.jsonl` beside the
//! player's decks), so they still count once the game left the history. They stay on the
//! device: nothing here is sent.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use arbiter_x_kernel::search::Evaluator;
use arbiter_x_kernel::{CardId, JournalEntry, ObjectId, Pending, PlayerId, Policy};
use arbiter_x_kernel_rift::cards::CardType;
use arbiter_x_kernel_rift::event::PointReason;
use arbiter_x_kernel_rift::{CardPool, Choice, Decision, Event, Game, GameState, Location};
use arbiter_x_kernel_rift_bots::search::RiftEvaluator;
use arbiter_x_play::summaries::Summed;
pub use arbiter_x_play::summaries::{add, path};
use arbiter_x_play::{journal, summaries};
use serde::{Deserialize, Serialize};

use crate::history::GameRecord;
use arbiter_x_play::tally;
use arbiter_x_play::words::plural;

/// The worth of one point to the evaluation: a lead is told in points.
pub const POINT: f32 = 1000.0;

// ==================
// MARK: One game
// ==================

/// What one card did in a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardCount {
	pub card: CardId,
	pub played: u32,
	/// Enemy units its spell or ability killed, or that died in a combat it was in.
	pub kills: u32,
	/// Damage dealt by its spell or ability (a combat's is its side's).
	pub damage: u32,
	/// Points its side took from a battlefield it stood at.
	pub points: u32,
}

/// One side of a game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Side {
	pub conquer: u32,
	pub hold: u32,
	/// Points from card effects, and from the other side's empty deck.
	pub other: u32,
	pub energy: u32,
	pub power: u32,
	pub recycled: u32,
	/// Runes still ready as this side's next turn came: Energy not used, all turns together.
	pub unused: u32,
	/// Cards drawn, the opening hand among them.
	pub drawn: u32,
	pub units: u32,
	pub spells: u32,
	pub gear: u32,
	/// The printed Energy costs of the cards played, together.
	pub cost: u32,
	pub left: u32,
	pub lost: u32,
	pub damage: u32,
	pub conquered: u32,
	pub cards: Vec<CardCount>,
}

impl Side {
	pub fn played(&self) -> u32 {
		self.units + self.spells + self.gear
	}

	/// The average printed Energy cost of the cards played.
	pub fn average_cost(&self) -> f32 {
		self.cost as f32 / self.played().max(1) as f32
	}

	fn card(&mut self, card: &CardId) -> &mut CardCount {
		let at = self
			.cards
			.iter()
			.position(|count| count.card == *card)
			.unwrap_or_else(|| {
				self.cards.push(CardCount {
					card: card.clone(),
					played: 0,
					kills: 0,
					damage: 0,
					points: 0,
				});
				self.cards.len() - 1
			});
		&mut self.cards[at]
	}
}

/// One turn. What is counted by side has yours first.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
	pub number: u32,
	pub mine: bool,
	/// The journal's length as it began: where a replay shows it.
	pub at: usize,
	/// Your lead as it ended, in points (`RiftEvaluator`), less what the turn itself gives.
	pub lead: f32,
	pub points: [u32; 2],
	pub lost: [u32; 2],
	/// Its player could play a card and did nothing with the turn's cards.
	pub idle: bool,
	/// The runes its player still had ready when their next turn came.
	pub unused: u32,
	pub played: u32,
}

impl Turn {
	/// How much the lead moved, `before` being the turn before's.
	pub fn swing(&self, before: f32) -> f32 {
		self.lead - before
	}
}

/// A whole game in numbers.
#[derive(Debug, Clone, Default)]
pub struct GameStats {
	/// Yours, then theirs.
	pub sides: [Side; 2],
	pub turns: Vec<Turn>,
	/// It ended as it did when it was played.
	pub exact: bool,
}

impl GameStats {
	pub fn went_first(&self) -> Option<bool> {
		self.turns.first().map(|turn| turn.mine)
	}

	/// The turns the lead moved most in (a point's worth and a half at least), the largest
	/// first, by their place in `turns`.
	pub fn turning_points(&self, most: usize) -> Vec<usize> {
		let leads = self.turns.iter().map(|turn| turn.lead);
		tally::turning_points(leads, 1.5, most)
	}

	pub fn swing(&self, index: usize) -> f32 {
		let before = index
			.checked_sub(1)
			.map_or(0.0, |before| self.turns[before].lead);
		self.turns[index].swing(before)
	}

	/// The end panel's short line: what stood out most, two or three facts.
	pub fn highlights(&self, pool: &CardPool) -> Vec<String> {
		let mine = &self.sides[0];
		let mut found = Vec::new();
		let name = |card: &CardId| pool.get(card).map(|card| card.name.clone());
		let best = |of: fn(&CardCount) -> u32| {
			mine.cards
				.iter()
				.filter(|count| of(count) >= 2)
				.max_by_key(|count| of(count))
		};
		if let Some(count) = best(|count| count.points)
			&& let Some(name) = name(&count.card)
		{
			found.push(format!("{name} helped score {}", count.points));
		}
		if let Some(count) = best(|count| count.kills)
			&& let Some(name) = name(&count.card)
		{
			found.push(format!("{name}: {} kills", count.kills));
		}
		if let Some(turn) = self.turning_points(1).first() {
			found.push(format!("Turning point: turn {}", self.turns[*turn].number));
		}
		if found.len() < 2 {
			found.push(format!("{} played", plural(mine.played(), "card")));
		}
		found
	}
}

/// What hit a unit last.
#[derive(Clone)]
enum Hit {
	Combat,
	/// A spell or an ability of this card, of this side.
	Card(CardId, usize),
}

/// Plays a finished game again and counts it, an answer at a time (`step`).
pub struct Reader {
	game: Game,
	journal: Vec<JournalEntry<Choice>>,
	at: usize,
	seat: PlayerId,
	hash: Option<u64>,
	evaluator: RiftEvaluator,
	stats: GameStats,
	/// The events counted.
	seen: usize,
	/// Damage and deaths of the spell or ability resolving, until the log names it.
	open_damage: Vec<(ObjectId, u32)>,
	open_kills: Vec<ObjectId>,
	/// The units that take combat damage in this answer.
	assigned: HashSet<ObjectId>,
	hit_by: HashMap<ObjectId, Hit>,
	/// The turn's player could play a card; they played, hid or used one.
	could: bool,
	acted: bool,
}

impl Reader {
	pub fn new(pool: Arc<CardPool>, record: &GameRecord) -> Result<Reader, String> {
		let game = arbiter_x_kernel_rift::new_game(
			record.setup.clone(),
			pool.clone(),
			record.seed,
			Policy::solo(),
		)
		.map_err(|error| error.to_string())?;
		Ok(Reader {
			seen: game.log().len(),
			game,
			journal: record.journal.clone(),
			at: 0,
			seat: PlayerId(record.seat),
			hash: record.state_hash,
			evaluator: RiftEvaluator::new(pool),
			stats: GameStats::default(),
			open_damage: Vec::new(),
			open_kills: Vec::new(),
			assigned: HashSet::new(),
			hit_by: HashMap::new(),
			could: false,
			acted: false,
		})
	}

	/// The whole game at once.
	pub fn read(pool: Arc<CardPool>, record: &GameRecord) -> Result<GameStats, String> {
		let mut reader = Reader::new(pool, record)?;
		while reader.step()? {}
		Ok(reader.finish())
	}

	/// Plays the next answer and counts what it did; false: the journal has no more.
	pub fn step(&mut self) -> Result<bool, String> {
		if self.at >= self.journal.len() {
			return Ok(false);
		}
		self.look_before();
		let before = self.game.state().clone();
		journal::apply(&mut self.game, &self.journal[self.at])
			.map_err(|error| format!("step {}: {error}", self.at + 1))?;
		self.at += 1;
		self.count(&before);
		Ok(true)
	}

	/// What the counted game says, played to its end.
	pub fn finish(mut self) -> GameStats {
		let state = self.game.state();
		let lead = self.lead(state);
		for side in 0..2 {
			self.stats.sides[side].left = state.player(self.player(side)).hand.len() as u32;
		}
		self.end_turn(lead);
		self.level_leads();
		self.stats.exact = matches!(self.game.pending(), Pending::GameOver { .. })
			&& self.hash.is_none_or(|kept| kept == self.game.state_hash());
		self.stats
	}

	/// A board looks best to who just played: what the lead gains on average by whose turn
	/// ends is taken off, so the curve moves with the game and not with every turn.
	fn level_leads(&mut self) {
		let average = |mine: bool| {
			let leads = self.stats.turns.iter().filter(|turn| turn.mine == mine);
			let count = leads.clone().count();
			(count > 1).then(|| leads.map(|turn| turn.lead).sum::<f32>() / count as f32)
		};
		let (Some(mine), Some(theirs)) = (average(true), average(false)) else {
			return;
		};
		let gain = (mine - theirs) / 2.0;
		for turn in &mut self.stats.turns {
			turn.lead += if turn.mine { -gain } else { gain };
		}
	}

	fn side(&self, player: PlayerId) -> usize {
		usize::from(player != self.seat)
	}

	fn player(&self, side: usize) -> PlayerId {
		if side == 0 {
			self.seat
		} else {
			PlayerId(1 - self.seat.0)
		}
	}

	fn lead(&self, state: &GameState) -> f32 {
		self.evaluator.score(state, self.seat) as f32 / POINT
	}

	/// Whether the turn's player has a card to play at this decision.
	fn look_before(&mut self) {
		if self.could || self.acted {
			return;
		}
		if let Pending::Awaiting {
			player,
			decision: Decision::MainAction,
		} = self.game.pending()
			&& *player == self.game.state().turn.player
		{
			self.could = self
				.game
				.legal_choices(*player)
				.iter()
				.any(|choice| matches!(choice, Choice::Play { .. }));
		}
	}

	/// Closes the turn being counted.
	fn end_turn(&mut self, lead: f32) {
		let idle = self.could && !self.acted;
		if let Some(turn) = self.stats.turns.last_mut() {
			turn.lead = lead;
			turn.idle = idle;
		}
		self.could = false;
		self.acted = false;
		self.hit_by.clear();
		self.open_damage.clear();
	}

	/// Counts the events of one answer, `before` being the game it was given in.
	fn count(&mut self, before: &GameState) {
		let events: Vec<Event> = self.game.log()[self.seen..].to_vec();
		self.seen = self.game.log().len();
		self.open_kills.clear();
		self.assigned = events
			.iter()
			.filter_map(|event| match event {
				Event::DamageAssigned { unit, .. } => Some(*unit),
				_ => None,
			})
			.collect();
		// The battlefields a hold scores, in the order they score.
		let mut held = (0..before.battlefields.len())
			.collect::<Vec<_>>()
			.into_iter();
		let mut conquered = None;
		for event in &events {
			self.count_one(before, event, &mut held, &mut conquered);
		}
	}

	fn count_one(
		&mut self,
		before: &GameState,
		event: &Event,
		held: &mut std::vec::IntoIter<usize>,
		conquered: &mut Option<u8>,
	) {
		match event {
			Event::TurnStarted { player, number } => {
				let lead = self.lead(before);
				self.end_turn(lead);
				let (mine, side) = (*player == self.seat, self.side(*player));
				if self.stats.turns.is_empty() {
					for side in 0..2 {
						let hand = before.player(self.player(side)).hand.len();
						self.stats.sides[side].drawn += hand as u32;
					}
				}
				let ready = self.ready_runes(before, *player);
				if let Some(turn) = self
					.stats
					.turns
					.iter_mut()
					.rev()
					.find(|turn| turn.mine == mine)
				{
					turn.unused = ready;
					self.stats.sides[side].unused += ready;
				}
				self.stats.turns.push(Turn {
					number: *number,
					mine,
					at: self.at,
					lead,
					points: [0, 0],
					lost: [0, 0],
					idle: false,
					unused: 0,
					played: 0,
				});
			}
			Event::Drew { player, .. } if !self.stats.turns.is_empty() => {
				let side = self.side(*player);
				self.stats.sides[side].drawn += 1;
			}
			Event::Paid { player, energy } => {
				let side = self.side(*player);
				self.stats.sides[side].energy += energy;
			}
			Event::PaidPower { player, power } => {
				let side = self.side(*player);
				self.stats.sides[side].power += power.len() as u32;
			}
			Event::RuneRecycled { player, .. } => {
				let side = self.side(*player);
				self.stats.sides[side].recycled += 1;
			}
			Event::Played { player, card, .. } => self.played(*player, card),
			Event::Activated { player, .. } | Event::Hid { player, .. } => {
				self.acted |= *player == self.game.state().turn.player;
			}
			Event::Conquered {
				battlefield,
				player,
			} => {
				let side = self.side(*player);
				self.stats.sides[side].conquered += 1;
				*conquered = Some(*battlefield);
			}
			Event::PointsGained {
				player,
				amount,
				reason,
				..
			} => {
				let side = self.side(*player);
				if let Some(turn) = self.stats.turns.last_mut() {
					turn.points[side] += amount;
				}
				let tally = &mut self.stats.sides[side];
				let place = match reason {
					PointReason::Conquer => {
						tally.conquer += amount;
						conquered.take().map(usize::from)
					}
					PointReason::Hold => {
						tally.hold += amount;
						held.find(|index| before.battlefields[*index].controller == Some(*player))
					}
					PointReason::BurnOut | PointReason::Effect => {
						tally.other += amount;
						None
					}
				};
				if let Some(place) = place {
					for card in self.cards_at(self.game.state(), place, side) {
						self.stats.sides[side].card(&card).points += amount;
					}
				}
			}
			Event::DamageDealt { unit, amount, .. } => {
				let victim = self.side_of(*unit);
				if self.assigned.contains(unit) {
					self.hit_by.insert(*unit, Hit::Combat);
					self.stats.sides[1 - victim].damage += amount;
				} else {
					self.open_damage.push((*unit, *amount));
				}
			}
			Event::Resolved { object, card, .. } => {
				let by = self.side_of(*object);
				for (unit, amount) in std::mem::take(&mut self.open_damage) {
					self.hit_by.insert(unit, Hit::Card(card.clone(), by));
					self.stats.sides[by].damage += amount;
					self.stats.sides[by].card(card).damage += amount;
				}
				for unit in std::mem::take(&mut self.open_kills) {
					self.credit(unit, card, by);
				}
			}
			Event::UnitKilled { unit, .. } => self.killed(before, *unit),
			_ => {}
		}
	}

	fn played(&mut self, player: PlayerId, card: &CardId) {
		self.acted |= player == self.game.state().turn.player;
		let side = self.side(player);
		if let Some(turn) = self.stats.turns.last_mut()
			&& turn.mine == (side == 0)
		{
			turn.played += 1;
		}
		let Some((kind, cost)) = self
			.game
			.rules()
			.pool()
			.get(card)
			.map(|def| (def.card_type, def.energy_cost))
		else {
			return;
		};
		let tally = &mut self.stats.sides[side];
		match kind {
			CardType::Unit => tally.units += 1,
			CardType::Spell => tally.spells += 1,
			CardType::Gear => tally.gear += 1,
			_ => return,
		}
		tally.cost += cost;
		tally.card(card).played += 1;
	}

	fn killed(&mut self, before: &GameState, unit: ObjectId) {
		let side = self.side_of(unit);
		self.stats.sides[side].lost += 1;
		if let Some(turn) = self.stats.turns.last_mut() {
			turn.lost[side] += 1;
		}
		match self.hit_by.remove(&unit) {
			Some(Hit::Card(card, by)) => self.credit(unit, &card, by),
			Some(Hit::Combat) => {
				let place = before
					.battlefields
					.iter()
					.position(|field| field.units.contains(&unit));
				if let Some(place) = place {
					for card in self.cards_at(before, place, 1 - side) {
						self.stats.sides[1 - side].card(&card).kills += 1;
					}
				}
			}
			// An effect that kills says so when it has resolved.
			None => self.open_kills.push(unit),
		}
	}

	/// A kill of `card`, of side `by`; its own side's units are no kill.
	fn credit(&mut self, unit: ObjectId, card: &CardId, by: usize) {
		if self.side_of(unit) != by {
			self.stats.sides[by].card(card).kills += 1;
		}
	}

	fn side_of(&self, object: ObjectId) -> usize {
		self.side(self.game.state().object(object).controller)
	}

	/// The cards of the units of `side` at a battlefield, each once.
	fn cards_at(&self, state: &GameState, place: usize, side: usize) -> Vec<CardId> {
		let mut cards: Vec<CardId> = state
			.objects_at(Location::Battlefield(place as u8))
			.iter()
			.map(|id| state.object(*id))
			.filter(|object| self.side(object.controller) == side)
			.map(|object| object.card.clone())
			.collect();
		cards.sort();
		cards.dedup();
		cards
	}

	fn ready_runes(&self, state: &GameState, player: PlayerId) -> u32 {
		state
			.player(player)
			.base
			.iter()
			.map(|id| state.object(*id))
			.filter(|object| {
				!object.exhausted
					&& self
						.game
						.rules()
						.pool()
						.get(&object.card)
						.is_some_and(|card| card.card_type == CardType::Rune)
			})
			.count() as u32
	}
}

// ==================
// MARK: Every game
// ==================

const VERSION: u32 = 1;

/// What is kept of a game for the statistics of all of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
	pub v: u32,
	pub finished: u64,
	pub seed: u64,
	/// The bot, or the other player's name.
	pub bot: String,
	pub person: bool,
	/// Deck names and legends, yours first.
	pub decks: [String; 2],
	pub legends: [CardId; 2],
	pub won: Option<bool>,
	pub turns: u32,
	pub points: [u32; 2],
	/// What was counted by playing it again; none when this version no longer can.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub counted: Option<Counted>,
}

/// Your side of a counted game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Counted {
	pub first: bool,
	pub conquer: u32,
	pub hold: u32,
	pub other: u32,
	pub energy: u32,
	pub power: u32,
	pub unused: u32,
	pub units: u32,
	pub spells: u32,
	pub gear: u32,
	pub cost: u32,
	/// The cards played and how many times.
	pub cards: Vec<(CardId, u32)>,
}

impl Counted {
	pub fn played(&self) -> u32 {
		self.units + self.spells + self.gear
	}

	/// The average printed Energy cost of the cards played.
	pub fn average_cost(&self) -> f32 {
		self.cost as f32 / self.played().max(1) as f32
	}
}

impl Summary {
	/// `stats`: the game counted, or none when it does not play again as it was.
	pub fn of(record: &GameRecord, stats: Option<&GameStats>) -> Option<Summary> {
		let seat = usize::from(record.seat.min(1));
		let legend = |seat: usize| Some(record.setup.decks.get(seat)?.legend.clone());
		Some(Summary {
			v: VERSION,
			finished: record.finished,
			seed: record.seed,
			bot: record.bot.clone(),
			person: record.against_person(),
			decks: record.deck_names.clone(),
			legends: [legend(seat)?, legend(1 - seat)?],
			won: record.won,
			turns: record.turns,
			points: record.points,
			counted: stats.filter(|stats| stats.exact).map(|stats| {
				let mine = &stats.sides[0];
				Counted {
					first: stats.went_first().unwrap_or(false),
					conquer: mine.conquer,
					hold: mine.hold,
					other: mine.other,
					energy: mine.energy,
					power: mine.power,
					unused: mine.unused,
					units: mine.units,
					spells: mine.spells,
					gear: mine.gear,
					cost: mine.cost,
					cards: mine
						.cards
						.iter()
						.filter(|count| count.played > 0)
						.map(|count| (count.card.clone(), count.played))
						.collect(),
				}
			}),
		})
	}
}

impl Summed for Summary {
	const VERSION: u32 = VERSION;

	fn version(&self) -> u32 {
		self.v
	}

	fn key(&self) -> (u64, u64) {
		(self.finished, self.seed)
	}
}

/// The summaries kept, oldest first.
pub fn load(user_dir: &Path) -> Vec<Summary> {
	summaries::load(user_dir)
}

/// Whether a kept game counts: one played here by the player, not one imported, watched, or
/// played by a tool (against the bot no player is offered).
pub fn counts(record: &GameRecord) -> bool {
	use crate::session::BotKind;
	record.kept == 0 && !record.watched && record.bot != BotKind::Tactical.label()
}

/// The games of `history` that `known` lacks.
pub fn missing(history: &[GameRecord], known: &[Summary]) -> Vec<GameRecord> {
	let known: HashSet<(u64, u64)> = known.iter().map(Summary::key).collect();
	history
		.iter()
		.filter(|record| counts(record) && !known.contains(&(record.finished, record.seed)))
		.cloned()
		.collect()
}

// ==================
// MARK: Together
// ==================

/// Who the games counted were against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Against {
	#[default]
	All,
	Players,
	Bots,
}

/// The games the statistics are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scope {
	pub against: Against,
	/// One level of bot (with `Against::Bots`).
	pub level: Option<crate::session::BotKind>,
	/// The last thirty days only.
	pub recent: bool,
}

impl Scope {
	pub fn holds(&self, game: &Summary, now: u64) -> bool {
		let against = match self.against {
			Against::All => true,
			Against::Players => game.person,
			Against::Bots => {
				!game.person && self.level.is_none_or(|level| level.label() == game.bot)
			}
		};
		against && (!self.recent || tally::recent(game.finished, now))
	}
}

/// Some games together.
pub type Totals = tally::Totals<Counted>;

/// The sums of `games`, oldest first.
pub fn totals<'a>(games: impl IntoIterator<Item = &'a Summary>) -> Totals {
	let mut totals = Totals::default();
	for game in games {
		totals.add(game.won == Some(true), game.turns);
		if let Some(counted) = &game.counted {
			let sums = totals.count(game.won == Some(true), counted.first);
			sums.conquer += counted.conquer;
			sums.hold += counted.hold;
			sums.other += counted.other;
			sums.energy += counted.energy;
			sums.power += counted.power;
			sums.unused += counted.unused;
			sums.units += counted.units;
			sums.spells += counted.spells;
			sums.gear += counted.gear;
			sums.cost += counted.cost;
		}
	}
	totals
}

/// A card over some games.
pub type CardUse = tally::CardUse<CardId>;

/// The cards you played over some games, the most played first; printings of one name count
/// as one card.
pub fn cards(games: &[&Summary], pool: &CardPool) -> Vec<CardUse> {
	tally::card_uses(games.iter().map(|game| {
		let cards = game.counted.iter().flat_map(|counted| &counted.cards);
		let cards = cards.filter_map(|(card, played)| {
			let def = pool.get(card)?;
			Some((def.name.as_str(), card, *played))
		});
		(game.won == Some(true), cards)
	}))
}
