//! Riftbound for the kernel's search (`arbiter_x_kernel::search`): how good a position is
//! ([`RiftEvaluator`]), which answers to try first ([`RiftPrior`]: the tactical bot's habits)
//! and the searching bots built on them, by level.

use std::sync::Arc;

use arbiter_x_kernel::search::{Budget, Evaluator, Level, Prior, SearchBot};
use arbiter_x_kernel::{ObjectId, Pending, PlayerId, Ruleset, Viewer};
use arbiter_x_kernel_rift::state::GameState;
use arbiter_x_kernel_rift::view::can_see;
use arbiter_x_kernel_rift::{CardPool, CardType, Choice, Decision, Riftbound, is_unit, might};

use crate::{TacticalBot, Tuning};

/// What each part of a position is worth. Points first: a point is worth more than anything a
/// turn can build, and a battlefield held scores one at its controller's next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weights {
	pub point: i32,
	/// A battlefield controlled.
	pub field: i32,
	/// A unit on the board, whatever its Might.
	pub unit: i32,
	/// One Might of a unit on the board.
	pub might: i32,
	/// A unit at a battlefield, more than in a base. Measured: any bonus loses, the
	/// battlefield it holds is counted already.
	pub forward: i32,
	/// A card in hand.
	pub card: i32,
	/// A permanent that is no unit and no rune (gear).
	pub gear: i32,
	/// More for each of the first three cards in hand: a card is worth more to an empty hand
	/// than to a full one.
	pub scarce: i32,
	/// A card facedown at a battlefield: a card kept, already paid for.
	pub hidden: i32,
	/// A rune in play: what a recycled rune costs the turns to come.
	pub rune: i32,
	/// More for a battlefield whose controller has at least as much Might there as all the
	/// other players' units together: it will still be held when it scores.
	pub safe: i32,
	/// More for each point among the last three before the victory score: the race is short.
	pub race: i32,
	/// More for a battlefield whose controller is one point from the victory score: holding it
	/// is the last point (a conquest gives it only with every battlefield scored).
	pub last: i32,
}

impl Weights {
	/// Sets one by its name; false, and nothing changed, if there is none of that name.
	pub fn set(&mut self, name: &str, value: i32) -> bool {
		*match name {
			"point" => &mut self.point,
			"field" => &mut self.field,
			"unit" => &mut self.unit,
			"might" => &mut self.might,
			"forward" => &mut self.forward,
			"card" => &mut self.card,
			"gear" => &mut self.gear,
			"scarce" => &mut self.scarce,
			"hidden" => &mut self.hidden,
			"rune" => &mut self.rune,
			"safe" => &mut self.safe,
			"race" => &mut self.race,
			"last" => &mut self.last,
			_ => return false,
		} = value;
		true
	}
}

impl Default for Weights {
	fn default() -> Self {
		Weights {
			point: 1000,
			field: 350,
			unit: 40,
			might: 25,
			forward: 0,
			card: 30,
			gear: 30,
			scarce: 0,
			hidden: 40,
			rune: 40,
			safe: 0,
			race: 0,
			last: 0,
		}
	}
}

/// A position's worth for a player: its lead over the other players, part by part. Only what
/// the player sees of the state is read (`can_see`): nothing hidden weighs.
pub struct RiftEvaluator {
	rules: Riftbound,
	weights: Weights,
}

impl RiftEvaluator {
	pub fn new(pool: Arc<CardPool>) -> Self {
		RiftEvaluator {
			rules: Riftbound::new(pool),
			weights: Weights::default(),
		}
	}

	#[must_use]
	pub fn with_weights(mut self, weights: Weights) -> Self {
		self.weights = weights;
		self
	}

	/// The terms as they were first read: from the player's view of the state.
	#[cfg(test)]
	fn terms_by_view(&self, state: &GameState, player: PlayerId) -> Vec<(&'static str, i32)> {
		let weights = &self.weights;
		let view = self.rules.view(
			state,
			&Pending::GameOver { winner: None },
			Viewer::Player(player),
		);
		// Mine count for, the others' against.
		let side = |owner: PlayerId| if owner == player { 1 } else { -1 };
		let (mut points, mut fields, mut board, mut cards, mut gear) = (0, 0, 0, 0, 0);
		let pool = self.rules.pool();
		// Each player's Might on the whole board (`Weights::safe`).
		let mut mights: Vec<(PlayerId, i32)> = Vec::new();
		let mut permanent = |card: &arbiter_x_kernel_rift::view::CardView, forward: bool| {
			let side = side(card.controller);
			match card.might {
				Some(might) => {
					match mights
						.iter_mut()
						.find(|(owner, _)| *owner == card.controller)
					{
						Some((_, total)) => *total += might as i32,
						None => mights.push((card.controller, might as i32)),
					}
					board += side
						* (weights.unit
							+ weights.might * might as i32
							+ if forward { weights.forward } else { 0 });
				}
				None => {
					let is_gear = pool.get(&card.card).is_some_and(|def| {
						def.card_type == arbiter_x_kernel_rift::cards::CardType::Gear
					});
					let kind = pool.get(&card.card).map(|def| def.card_type);
					if is_gear {
						gear += side * weights.gear;
					} else if kind == Some(arbiter_x_kernel_rift::cards::CardType::Rune) {
						gear += side * weights.rune;
					}
				}
			}
		};
		for (name, seat) in &view.players {
			let Some(owner) = PlayerId::parse(name) else {
				continue;
			};
			points += side(owner) * weights.point * seat.points as i32;
			let close = (seat.points as i32 + 3 - view.victory_score as i32).clamp(0, 3);
			points += side(owner) * weights.race * close;
			let held = seat.hand.count as i32;
			cards += side(owner) * (weights.card * held + weights.scarce * held.min(3));
			for card in &seat.base.cards {
				permanent(card, false);
			}
		}
		for field in &view.battlefields {
			if let Some(controller) = field.controller {
				fields += side(controller) * weights.field;
				let at_last = view
					.players
					.get(&controller.to_string())
					.is_some_and(|seat| seat.points + 1 >= view.victory_score);
				if at_last {
					fields += side(controller) * weights.last;
				}
			}
			for card in &field.units.cards {
				permanent(card, true);
			}
			for card in &field.facedown.cards {
				cards += side(card.controller) * weights.hidden;
			}
		}
		drop(permanent);
		if weights.safe != 0 {
			for field in &view.battlefields {
				let Some(controller) = field.controller else {
					continue;
				};
				let there: i32 = field
					.units
					.cards
					.iter()
					.filter(|card| card.controller == controller)
					.filter_map(|card| card.might)
					.sum::<u32>() as i32;
				let others: i32 = mights
					.iter()
					.filter(|(owner, _)| *owner != controller)
					.map(|(_, total)| *total)
					.sum();
				if there > 0 && there >= others {
					fields += side(controller) * weights.safe;
				}
			}
		}
		vec![
			("points", points),
			("battlefields", fields),
			("board", board),
			("cards", cards),
			("gear", gear),
		]
	}
}

impl Evaluator<Riftbound> for RiftEvaluator {
	fn score(&self, state: &GameState, player: PlayerId) -> i32 {
		arbiter_x_kernel::prof!("search.score");
		self.terms(state, player)
			.iter()
			.map(|(_, value)| value)
			.sum()
	}

	fn terms(&self, state: &GameState, player: PlayerId) -> Vec<(&'static str, i32)> {
		let weights = &self.weights;
		let pool = self.rules.pool();
		let viewer = Viewer::Player(player);
		// Mine count for, the others' against.
		let side = |owner: PlayerId| if owner == player { 1 } else { -1 };
		let (mut points, mut fields, mut board, mut cards, mut gear) = (0, 0, 0, 0, 0);
		// Each player's Might on the whole board (`Weights::safe`).
		let mut mights: Vec<(PlayerId, i32)> = Vec::new();
		let mut permanent = |id: ObjectId, forward: bool| {
			let object = state.object(id);
			if !can_see(viewer, object) {
				return;
			}
			let side = side(object.controller);
			if is_unit(pool, state, id) {
				let might = might(pool, state, id) as i32;
				match mights
					.iter_mut()
					.find(|(owner, _)| *owner == object.controller)
				{
					Some((_, total)) => *total += might,
					None => mights.push((object.controller, might)),
				}
				board += side
					* (weights.unit
						+ weights.might * might
						+ if forward { weights.forward } else { 0 });
			} else {
				match pool.get(&object.card).map(|def| def.card_type) {
					Some(CardType::Gear) => gear += side * weights.gear,
					Some(CardType::Rune) => gear += side * weights.rune,
					_ => {}
				}
			}
		};
		for seat in &state.players {
			let owner = seat.id;
			points += side(owner) * weights.point * seat.points as i32;
			let close = (seat.points as i32 + 3 - state.victory_score as i32).clamp(0, 3);
			points += side(owner) * weights.race * close;
			let held = seat.hand.len() as i32;
			cards += side(owner) * (weights.card * held + weights.scarce * held.min(3));
			for card in &seat.base {
				permanent(*card, false);
			}
		}
		for field in &state.battlefields {
			if let Some(controller) = field.controller {
				fields += side(controller) * weights.field;
				let at_last = state
					.players
					.iter()
					.find(|seat| seat.id == controller)
					.is_some_and(|seat| seat.points + 1 >= state.victory_score);
				if at_last {
					fields += side(controller) * weights.last;
				}
			}
			for card in &field.units {
				permanent(*card, true);
			}
			// A facedown card weighs for who sees it only.
			for card in &field.facedown {
				let object = state.object(*card);
				if can_see(viewer, object) {
					cards += side(object.controller) * weights.hidden;
				}
			}
		}
		drop(permanent);
		if weights.safe != 0 {
			for field in &state.battlefields {
				let Some(controller) = field.controller else {
					continue;
				};
				let there: i32 = field
					.units
					.iter()
					.filter(|card| {
						let object = state.object(**card);
						can_see(viewer, object) && object.controller == controller
					})
					.filter(|card| is_unit(pool, state, **card))
					.map(|card| might(pool, state, *card))
					.sum::<u32>() as i32;
				let others: i32 = mights
					.iter()
					.filter(|(owner, _)| *owner != controller)
					.map(|(_, total)| *total)
					.sum();
				if there > 0 && there >= others {
					fields += side(controller) * weights.safe;
				}
			}
		}
		vec![
			("points", points),
			("battlefields", fields),
			("board", board),
			("cards", cards),
			("gear", gear),
		]
	}

	fn turn(&self, state: &GameState) -> u64 {
		u64::from(state.turn.number)
	}
}

/// The tactical bot's habits as an order of answers: what it would play comes first, the rest
/// as the rules list them. In the searched turn the other players are taken to pass; in the
/// turns after it (`Prior::reply`) every player answers as the tactical bot would.
pub struct RiftPrior {
	pool: Arc<CardPool>,
	rules: Riftbound,
	tuning: Tuning,
}

impl RiftPrior {
	pub fn new(pool: Arc<CardPool>) -> Self {
		RiftPrior {
			rules: Riftbound::new(pool.clone()),
			pool,
			tuning: Tuning::default(),
		}
	}

	/// The same with other habits (to measure them).
	pub fn with_tuning(mut self, tuning: Tuning) -> Self {
		self.tuning = tuning;
		self
	}
}

impl RiftPrior {
	/// Equip used on equipment already attached, onto the unit that holds it or a second
	/// time in a turn: nothing a search should spend a cost on.
	fn equips_again(&self, state: &GameState, choice: &Choice) -> bool {
		let Choice::Activate {
			source,
			index,
			target,
		} = choice
		else {
			return false;
		};
		let gear = state.object(*source);
		let equip = self
			.pool
			.get(&gear.card)
			.and_then(|def| def.activated.get(*index as usize))
			.is_some_and(|ability| {
				matches!(ability.effect, arbiter_x_kernel_rift::Effect::Equip { .. })
			});
		equip
			&& gear.attached_to.is_some()
			&& (gear.attached_to == *target || gear.attached_turn == Some(state.turn.number))
	}
}

impl Prior<Riftbound> for RiftPrior {
	fn order(
		&self,
		state: &GameState,
		me: PlayerId,
		player: PlayerId,
		decision: &Decision,
		legal: &[Choice],
	) -> Vec<usize> {
		arbiter_x_kernel::prof!("search.order");
		if player != me
			&& let Some(quiet) = legal
				.iter()
				.position(|choice| matches!(choice, Choice::Pass))
				.or_else(|| {
					legal
						.iter()
						.position(|choice| matches!(choice, Choice::EndTurn))
				}) {
			return vec![quiet];
		}
		let view = self.rules.view(
			state,
			&Pending::Awaiting {
				player,
				decision: decision.clone(),
			},
			Viewer::Player(player),
		);
		let first = TacticalBot::new(self.pool.clone())
			.with_tuning(self.tuning)
			.pick(&view, legal)
			.min(legal.len().saturating_sub(1));
		let mut order = vec![first];
		order.extend((0..legal.len()).filter(|index| *index != first));
		// Equipment that is where it should be stays there: when every line is worth the
		// same (a lost game), a search would else move it again and again, a rune each time.
		if order
			.iter()
			.any(|index| !self.equips_again(state, &legal[*index]))
		{
			order.retain(|index| !self.equips_again(state, &legal[*index]));
		}
		order
	}
}

/// The most a level's mistake on purpose may lose: less than a point, so a bot made weak
/// still takes the point it sees, and never gives the game away.
pub const SLIP: i32 = 600;

/// Level 1: the same bot seeing a small part of its turn, and taking the second best answer
/// it sees more often than the best. (A smaller budget is no level: under about a hundred
/// positions the only line it sees to its end is "end the turn", and it does nothing.)
pub const NOVICE: Level = Level {
	noise: 60,
	slip: SLIP,
	..Level::new("novice", Budget::within(250, 4, 40))
};

/// Level 2: the same small part of its turn seen, the second best answer about one time in
/// three.
pub const CASUAL: Level = Level {
	noise: 30,
	slip: SLIP,
	..Level::new("casual", Budget::within(250, 4, 40))
};

/// Level 3: the turn searched on one imagined world, a small budget.
pub const SKILLED: Level = Level {
	slip: SLIP,
	..Level::new("skilled", Budget::within(1_500, 6, 40))
};

/// Level 4: four times the budget, and it thinks again at every answer; both were measured
/// to play better, and the judge (`arbiter-x-kernel-rift-cli judge`) finds its answer the best
/// one nearly every time. Weighing the other player's next turn (`Level::reply`) was measured too and
/// is off: with this evaluation it gains nothing.
pub const EXPERT: Level = Level {
	slip: SLIP,
	rethink: true,
	..Level::new("expert", Budget::within(6_000, 6, 40))
};

/// The levels a player picks from, the weakest first: one bot, weakened (the kernel's search: `docs/kernel/ARCHITECTURE.md`
/// at the root, section 3.3).
pub const LEVELS: [Level; 4] = [NOVICE, CASUAL, SKILLED, EXPERT];

pub type RiftSearchBot = SearchBot<Riftbound, RiftEvaluator, RiftPrior>;

/// A searching bot of `level`; where the host gives it no world to search, the tactical bot
/// answers.
pub fn search_bot(pool: &Arc<CardPool>, level: Level, seed: u64) -> RiftSearchBot {
	search_bot_weighing(pool, level, Weights::default(), seed)
}

/// The same with other weights (to measure them).
pub fn search_bot_weighing(
	pool: &Arc<CardPool>,
	level: Level,
	weights: Weights,
	seed: u64,
) -> RiftSearchBot {
	search_bot_tuned(pool, level, weights, Tuning::default(), seed)
}

/// The same with other habits for the bot that orders its answers (to measure them).
pub fn search_bot_tuned(
	pool: &Arc<CardPool>,
	level: Level,
	weights: Weights,
	tuning: Tuning,
	seed: u64,
) -> RiftSearchBot {
	SearchBot::new(
		RiftEvaluator::new(pool.clone()).with_weights(weights),
		RiftPrior::new(pool.clone()).with_tuning(tuning),
		level,
		seed,
	)
	.or(Box::new(TacticalBot::new(pool.clone())))
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel::bot::run_jobs;
	use arbiter_x_kernel::{Decider, Policy};
	use arbiter_x_kernel_rift::{DeckList, GameSetup, Mode, new_game};

	use super::*;
	use crate::EagerBot;

	/// Every weight counts, and no two alike.
	const ALL: Weights = Weights {
		point: 1009,
		field: 353,
		unit: 41,
		might: 23,
		forward: 19,
		card: 31,
		gear: 29,
		scarce: 7,
		hidden: 43,
		rune: 5,
		safe: 61,
		race: 97,
		last: 131,
	};

	/// Plays games of `decks` and, at every decision, compares the terms read from the state
	/// with those read from the view, for each player, on the game and on what each imagines
	/// of it. The positions compared. The games are played on every thread.
	fn compare(pool: &Arc<CardPool>, decks: &[DeckList], games: u64) -> u64 {
		let evaluators = [
			RiftEvaluator::new(pool.clone()),
			RiftEvaluator::new(pool.clone()).with_weights(ALL),
		];
		let compare = |seed: u64| {
			let mut compared = 0;
			let pick = |seat: u64| decks[((seed + seat * 7) % decks.len() as u64) as usize].clone();
			let setup = GameSetup {
				ask_single: Vec::new(),
				mode: Mode::Duel,
				decks: vec![pick(0), pick(1)],
				overrides: Default::default(),
			};
			let mut engine = new_game(setup, pool.clone(), seed, Policy::default()).expect("setup");
			let mut bots: [Box<dyn Decider<Riftbound>>; 2] = [
				Box::new(TacticalBot::new(pool.clone())),
				Box::new(EagerBot::new(seed).with_pool(pool.clone())),
			];
			for decision in 0..20_000u64 {
				let Some(player) = engine.pending().player() else {
					break;
				};
				let mut states = vec![engine.state().clone()];
				for seat in 0..2 {
					states.extend(
						engine
							.imagine(PlayerId(seat), seed ^ decision)
							.map(|sim| sim.state().clone()),
					);
				}
				for state in &states {
					for seat in 0..2 {
						for evaluator in &evaluators {
							assert_eq!(
								evaluator.terms(state, PlayerId(seat)),
								evaluator.terms_by_view(state, PlayerId(seat)),
								"seed {seed}, decision {decision}"
							);
							compared += 1;
						}
					}
				}
				let legal = engine.legal_choices(player);
				let view = engine.view(Viewer::Player(player));
				let index = bots[player.index()].decide(&view, &legal);
				engine.apply(player, legal[index].clone()).expect("legal");
			}
			compared
		};
		let threads = std::thread::available_parallelism().map_or(1, usize::from);
		let played = run_jobs(games, threads, u64::MAX, compare, |_| false);
		played.iter().map(|(_, compared)| compared).sum()
	}

	#[test]
	fn the_state_scores_as_the_view_did_on_the_fuzz_deck() {
		let pool = Arc::new(CardPool::test_pool());
		let compared = compare(&pool, &[arbiter_x_kernel_rift::mixed_test_deck()], 60);
		assert!(compared > 80_000, "{compared} positions");
	}

	/// A debug build checks, each time a search meets a state again, that its legal answers
	/// and the prior's order are those it kept (`core::search`).
	#[test]
	#[ignore = "slow (minutes): two whole games searched"]
	fn a_search_keeps_what_a_state_asks() {
		let pool = Arc::new(CardPool::test_pool());
		for seed in 0..2 {
			let deck = arbiter_x_kernel_rift::mixed_test_deck();
			let setup = GameSetup {
				ask_single: Vec::new(),
				mode: Mode::Duel,
				decks: vec![deck.clone(), deck],
				overrides: Default::default(),
			};
			let mut engine = new_game(setup, pool.clone(), seed, Policy::default()).expect("setup");
			let mut bots: [Box<dyn Decider<Riftbound>>; 2] = [
				Box::new(search_bot(&pool, SKILLED, seed)),
				Box::new(search_bot(&pool, EXPERT, seed + 1)),
			];
			let played =
				arbiter_x_kernel::bot::play(&mut engine, &mut bots, 20_000).expect("played");
			assert!(played.winner.is_some(), "seed {seed}");
		}
	}

	#[test]
	fn the_state_scores_as_the_view_did_on_real_decks() {
		use arbiter_x_kernel_rift::library::parse_deck;
		use arbiter_x_kernel_rift::pack::CardPack;
		use arbiter_x_kernel_rift::setup::validate_deck;
		let packs = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/packs"));
		let pack = CardPack::load(packs).expect("card pack");
		let library = pack.library();
		let pool = pack.pool.clone();
		let decks: Vec<DeckList> = pack
			.decks
			.iter()
			.filter_map(|entry| {
				let deck = parse_deck(&entry.text, &library).ok()?;
				validate_deck(&pool, PlayerId(0), &deck).ok()?;
				Some(deck)
			})
			.collect();
		assert!(decks.len() > 50, "{} decks", decks.len());
		let compared = compare(&pool, &decks, decks.len() as u64);
		assert!(compared > 90_000, "{compared} positions");
	}
}
