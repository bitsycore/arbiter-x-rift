//! `TacticalBot`: a bot that picks a play with a target or a place in mind, then answers
//! its steps with it.

use arbiter_x_kernel::{Decider, ObjectId, Pending, PlayerId, Viewer};
use arbiter_x_kernel_rift::cards::Keyword;
use arbiter_x_kernel_rift::{Choice, Decision, GameView, Location, PlayStep, Riftbound};

use crate::reads::{
	buffs, chosen_player, controller_of, fights_with, first_side_fits, harms_some, helps,
	kill_amount, other, plain,
};
use crate::tuning::Tuning;

/// A bot with simple tactics, reading only its own view:
/// - casts damage spells when they kill an enemy unit (biggest first), card draw when idle;
/// - plays its most expensive affordable unit;
/// - takes empty battlefields with its smallest ready unit, and attacks when its ready units
///   outweigh the defenders (counting Assault and Shield);
/// - assigns combat damage to the biggest unit it can kill;
/// - reacts with spells only when they kill.
pub struct TacticalBot {
	pool: std::sync::Arc<arbiter_x_kernel_rift::CardPool>,
	/// Units chosen for the Standard Move in progress.
	plan: Vec<ObjectId>,
	/// What the card it started playing is for (its steps are answered with it).
	intent: Option<Intent>,
	/// The turn a planned move could not start (none of its units could go): no more moves
	/// are planned that turn, so it doesn't start and cancel the same move forever.
	stalled_move: Option<u32>,
	tuning: Tuning,
}

/// What a play the bot starts is meant to do: its first target, or where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Intent {
	card: ObjectId,
	target: Option<ObjectId>,
	to: Option<Location>,
}

impl Intent {
	fn target(card: ObjectId, target: ObjectId) -> Self {
		Intent {
			card,
			target: Some(target),
			to: None,
		}
	}

	fn to(card: ObjectId, to: Location) -> Self {
		Intent {
			card,
			target: None,
			to: Some(to),
		}
	}
}

/// The cards `legal` offers to start playing, with their index.
fn plays(legal: &[Choice]) -> impl Iterator<Item = (usize, ObjectId)> + '_ {
	legal
		.iter()
		.enumerate()
		.filter_map(|(index, choice)| match choice {
			Choice::Play { card } => Some((index, *card)),
			_ => None,
		})
}

impl TacticalBot {
	pub fn new(pool: std::sync::Arc<arbiter_x_kernel_rift::CardPool>) -> Self {
		TacticalBot {
			pool,
			plan: Vec::new(),
			intent: None,
			stalled_move: None,
			tuning: Tuning::default(),
		}
	}

	#[must_use]
	pub fn with_tuning(mut self, tuning: Tuning) -> Self {
		self.tuning = tuning;
		self
	}

	/// A spell or ability to use before ending the turn (`Tuning::spend_spells` and
	/// `spend_abilities`): (index, what it is for).
	fn spend(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
	) -> Option<(usize, Option<Intent>)> {
		let units = self.units(view);
		// The best unit of the right side for an effect, if there is one.
		let best_unit = |effect: &arbiter_x_kernel_rift::Effect| {
			let mine = helps(effect);
			units
				.iter()
				.filter(|(_, unit)| (unit.controller == me) == mine)
				.max_by_key(|(_, unit)| self.target_score(view, me, effect, unit.id))
				.map(|(_, unit)| unit.id)
		};
		if self.tuning.spend_spells {
			for (index, card) in plays(legal) {
				let Some(def) = self.card_in_hand(view, me, card) else {
					continue;
				};
				let Some(effect) = def.effect.as_ref() else {
					continue;
				};
				if def.card_type != arbiter_x_kernel_rift::CardType::Spell || fights_with(effect) {
					continue;
				}
				if self.tuning.cull && self.cull_pays(view, me, effect) {
					return Some((index, None));
				}
				if self.tuning.recursion
					&& let Some(target) = self.trash_return(view, me, effect)
				{
					return Some((index, Some(Intent::target(card, target))));
				}
				match effect.slots().first() {
					None if !harms_some(effect) => return Some((index, None)),
					None => {}
					Some(slot) => {
						use arbiter_x_kernel_rift::cards::Chooses;
						if !matches!(slot.kind.what, Chooses::Unit | Chooses::UnitOrGear) {
							continue;
						}
						let wanted = if helps(effect) { me } else { other(view, me) };
						if !first_side_fits(effect, wanted, me) {
							continue;
						}
						if let Some(target) = best_unit(effect) {
							return Some((index, Some(Intent::target(card, target))));
						}
					}
				}
			}
		}
		if self.tuning.spend_abilities {
			for (index, choice) in legal.iter().enumerate() {
				let Choice::Activate {
					source,
					index: ability,
					target,
				} = choice
				else {
					continue;
				};
				let Some(def) = self.ability_def(view, me, *source, *ability) else {
					continue;
				};
				// Empower and Equip are used before attacking (or kept where they are).
				if matches!(
					def.effect,
					arbiter_x_kernel_rift::Effect::Empower { .. }
						| arbiter_x_kernel_rift::Effect::Equip { .. }
				) || def.kill_self
					|| def.recycle > 0
					|| def.discard > 0
					|| def.exhaust_units > 0
					|| def.kill_units > 0
					|| def.disempower
					|| def.spend_buff
					|| def.xp > 0
				{
					continue;
				}
				let fits = match target {
					Some(target) => {
						let score = self.target_score(view, me, &def.effect, *target);
						score >= 1000 || score == 500
					}
					None => !harms_some(&def.effect),
				};
				if fits {
					return Some((index, None));
				}
			}
		}
		None
	}

	/// "Each player kills one of their units" (each chooses their weakest): worth it when my
	/// weakest unit has less Might than the weakest enemy one.
	fn cull_pays(
		&self,
		view: &GameView,
		me: PlayerId,
		effect: &arbiter_x_kernel_rift::Effect,
	) -> bool {
		let arbiter_x_kernel_rift::Effect::EachPlayer { effect, .. } = effect else {
			return false;
		};
		if !matches!(**effect, arbiter_x_kernel_rift::Effect::Kill { .. }) {
			return false;
		}
		let units = self.units(view);
		let weakest = |mine: bool| {
			units
				.iter()
				.filter(|(_, unit)| (unit.controller == me) == mine)
				.map(|(_, unit)| unit.might.unwrap_or(0))
				.min()
		};
		matches!((weakest(true), weakest(false)), (Some(mine), Some(theirs)) if mine < theirs)
	}

	/// "Return a unit from your trash to your hand": the most expensive unit in my trash.
	fn trash_return(
		&self,
		view: &GameView,
		me: PlayerId,
		effect: &arbiter_x_kernel_rift::Effect,
	) -> Option<ObjectId> {
		use arbiter_x_kernel_rift::cards::{PutTo, TargetPlace};
		let arbiter_x_kernel_rift::Effect::Put { target, to } = plain(effect) else {
			return None;
		};
		if target.place != TargetPlace::Trash || *to != PutTo::Hand {
			return None;
		}
		view.players
			.get(&me.to_string())?
			.trash
			.cards
			.iter()
			.filter_map(|card| {
				let def = self.def(&card.card)?;
				(def.card_type == arbiter_x_kernel_rift::CardType::Unit)
					.then_some((card.id, def.energy_cost + def.power_cost))
			})
			.max_by_key(|(_, cost)| *cost)
			.map(|(id, _)| id)
	}

	/// Activated ability `index` of `source`, one of my permanents in base or my legend.
	fn ability_def(
		&self,
		view: &GameView,
		me: PlayerId,
		source: ObjectId,
		index: u8,
	) -> Option<&arbiter_x_kernel_rift::cards::Activated> {
		let player = view.players.get(&me.to_string())?;
		let card = player
			.base
			.cards
			.iter()
			.chain(&player.legend.cards)
			.find(|card| card.id == source)?;
		self.pool.get(&card.card)?.activated.get(index as usize)
	}

	fn def(&self, card: &arbiter_x_kernel::CardId) -> Option<&arbiter_x_kernel_rift::CardDef> {
		self.pool.get(card)
	}

	/// Every visible unit on the board with where it is.
	fn units<'v>(
		&self,
		view: &'v GameView,
	) -> Vec<(Location, &'v arbiter_x_kernel_rift::view::CardView)> {
		let mut units = Vec::new();
		for (name, player) in &view.players {
			let Some(owner) = PlayerId::parse(name) else {
				continue;
			};
			units.extend(
				player
					.base
					.cards
					.iter()
					.filter(|card| card.might.is_some())
					.map(|card| (Location::Base(owner), card)),
			);
		}
		for (index, battlefield) in view.battlefields.iter().enumerate() {
			units.extend(
				battlefield
					.units
					.cards
					.iter()
					.map(|card| (Location::Battlefield(index as u8), card)),
			);
		}
		units
	}

	/// Damage still needed to kill a unit.
	fn toughness(card: &arbiter_x_kernel_rift::view::CardView) -> u32 {
		card.might.unwrap_or(0).saturating_sub(card.damage).max(1)
	}

	/// Damage my own chain items will deal to `unit` (so two spells don't kill it twice).
	fn pending_damage(&self, view: &GameView, me: PlayerId, unit: ObjectId) -> u32 {
		view.chain
			.iter()
			.filter(|item| item.controller == me && item.target == Some(unit))
			.map(|item| {
				let Some(card) = self.pool.get(&item.card) else {
					return 0;
				};
				let effects = card
					.effect
					.iter()
					.filter(|_| !item.ability)
					.chain(card.triggers.iter().map(|trigger| &trigger.effect))
					.chain(card.activated.iter().map(|ability| &ability.effect));
				effects
					.filter_map(|effect| match plain(effect) {
						arbiter_x_kernel_rift::Effect::Deal { amount, .. } => amount.fixed(),
						_ => None,
					})
					.max()
					.unwrap_or(0)
			})
			.sum()
	}

	/// A counter on an enemy spell or ability that chooses one of my things to harm it (not a
	/// spell that buffs it).
	fn best_counter(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
	) -> Option<(usize, Intent)> {
		plays(legal).find_map(|(index, card)| {
			let counters =
				self.card_in_hand(view, me, card)
					.and_then(|def| def.effect.as_ref())
					.is_some_and(|effect| {
						effect.parts().iter().any(|part| {
							matches!(part, arbiter_x_kernel_rift::Effect::Counter { .. })
						})
					});
			if !counters {
				return None;
			}
			view.chain
				.iter()
				.find(|item| {
					item.controller != me
						&& item
							.target
							.is_some_and(|chosen| controller_of(view, chosen) == Some(me))
						&& !(!item.ability
							&& self
								.def(&item.card)
								.and_then(|def| def.effect.as_ref())
								.is_some_and(helps))
				})
				.map(|item| (index, Intent::target(card, item.id)))
		})
	}

	/// A spell that kills an enemy gear (gear works for its controller every turn).
	fn gear_kill(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
	) -> Option<(usize, Intent)> {
		let units = self.units(view);
		let gear: Vec<ObjectId> = view
			.players
			.values()
			.flat_map(|player| &player.base.cards)
			.chain(
				view.battlefields
					.iter()
					.flat_map(|field| &field.units.cards),
			)
			.filter(|card| {
				card.controller != me
					&& !units.iter().any(|(_, unit)| unit.id == card.id)
					&& self
						.def(&card.card)
						.is_some_and(|def| def.card_type == arbiter_x_kernel_rift::CardType::Gear)
			})
			.map(|card| card.id)
			.collect();
		let target = *gear.first()?;
		plays(legal).find_map(|(index, card)| {
			let kills = self
				.card_in_hand(view, me, card)
				.and_then(|def| def.effect.as_ref())
				.is_some_and(|effect| {
					effect.slots().first().is_some_and(|slot| {
						slot.kind.what == arbiter_x_kernel_rift::cards::Chooses::Gear
							|| slot.kind.what == arbiter_x_kernel_rift::cards::Chooses::UnitOrGear
					}) && effect
						.parts()
						.iter()
						.any(|part| matches!(part, arbiter_x_kernel_rift::Effect::Kill { .. }))
				});
			kills.then(|| (index, Intent::target(card, target)))
		})
	}

	/// Best killing spell or ability: (index, what it is for). Spells name their target in the
	/// intent; abilities are complete choices.
	fn best_kill(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
		only_here: Option<u8>,
	) -> Option<(usize, Option<Intent>)> {
		let units = self.units(view);
		let mut best: Option<(usize, Option<Intent>, u32)> = None;
		for (index, choice) in legal.iter().enumerate() {
			// Damage from a spell in hand (on any enemy unit it could kill) or an activated
			// ability of a permanent (on its chosen target).
			let (effect, card, targets): (_, _, Vec<ObjectId>) = match choice {
				Choice::Play { card } => (
					self.card_in_hand(view, me, *card)
						.and_then(|spell| spell.effect.clone()),
					Some(*card),
					units.iter().map(|(_, unit)| unit.id).collect(),
				),
				Choice::Activate {
					source,
					index,
					target: Some(target),
				} => (
					self.ability_of(view, me, *source, *index),
					None,
					vec![*target],
				),
				_ => continue,
			};
			let Some(effect) = effect else {
				continue;
			};
			let Some(amount) = kill_amount(&effect, self.tuning.sequence_kills) else {
				continue;
			};
			for target in targets {
				let Some((location, unit)) = units.iter().find(|(_, unit)| unit.id == target)
				else {
					continue;
				};
				if unit.controller == me
					|| only_here.is_some_and(|here| *location != Location::Battlefield(here))
					|| (card.is_some() && !first_side_fits(&effect, unit.controller, me))
				{
					continue;
				}
				let toughness = Self::toughness(unit);
				// A plain kill is spent on a big unit only.
				if amount == u32::MAX && unit.might.unwrap_or(0) < 4 {
					continue;
				}
				let pending = self.pending_damage(view, me, unit.id);
				// Already dead once my chain resolves, or this one finishes the job.
				if pending < toughness && amount.saturating_add(pending) >= toughness {
					let value = unit.might.unwrap_or(0) * 10
						+ u32::from(matches!(location, Location::Battlefield(_)));
					if best.as_ref().is_none_or(|(_, _, current)| value > *current) {
						let intent = card.map(|card| Intent::target(card, unit.id));
						best = Some((index, intent, value));
					}
				}
			}
		}
		best.map(|(index, intent, _)| (index, intent))
	}

	/// In a fight: play an Ambush unit into it.
	fn best_ambush(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
		here: u8,
	) -> Option<(usize, Intent)> {
		plays(legal).find_map(|(index, card)| {
			self.card_in_hand(view, me, card)
				.filter(|def| {
					def.card_type == arbiter_x_kernel_rift::CardType::Unit
						&& def.has_keyword(Keyword::Ambush)
				})
				.map(|_| (index, Intent::to(card, Location::Battlefield(here))))
		})
	}

	/// In a fight: give "+Might this turn" to my mightiest unit there that isn't stunned.
	fn best_buff(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
		here: u8,
	) -> Option<(usize, Intent)> {
		let units = self.units(view);
		let location = Location::Battlefield(here);
		let here_units = || units.iter().filter(|(at, _)| *at == location);
		let total = |mine: bool| -> u32 {
			here_units()
				.filter(|(_, unit)| (unit.controller == me) == mine && !unit.stunned)
				.map(|(_, unit)| unit.might.unwrap_or(0))
				.sum()
		};
		let enemy_toughness: u32 = here_units()
			.filter(|(_, unit)| unit.controller != me)
			.map(|(_, unit)| Self::toughness(unit))
			.sum();
		if enemy_toughness == 0 {
			return None;
		}
		// Worth it only if the enemy survives as things stand, or hits hard enough to kill.
		let my_biggest = here_units()
			.filter(|(_, unit)| unit.controller == me)
			.map(|(_, unit)| Self::toughness(unit))
			.max()
			.unwrap_or(0);
		if total(true) >= enemy_toughness && total(false) < my_biggest {
			return None;
		}
		let (_, target) = here_units()
			.filter(|(_, unit)| unit.controller == me && !unit.stunned)
			.max_by_key(|(_, unit)| unit.might.unwrap_or(0))?;
		plays(legal).find_map(|(index, card)| {
			let effect = self.card_in_hand(view, me, card)?.effect.as_ref()?;
			(buffs(effect) && first_side_fits(effect, me, me))
				.then(|| (index, Intent::target(card, target.id)))
		})
	}

	/// In a fight: stun the mightiest enemy unit there that isn't stunned yet.
	fn best_stun(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
		here: u8,
	) -> Option<(usize, Intent)> {
		let units = self.units(view);
		let (_, target) = units
			.iter()
			.filter(|(location, unit)| {
				unit.controller != me && !unit.stunned && *location == Location::Battlefield(here)
			})
			.max_by_key(|(_, unit)| unit.might.unwrap_or(0))?;
		plays(legal).find_map(|(index, card)| {
			let def = self.card_in_hand(view, me, card)?;
			matches!(def.effect, Some(arbiter_x_kernel_rift::Effect::Stun { .. }))
				.then(|| (index, Intent::target(card, target.id)))
		})
	}

	/// How much a target suits an effect: damage kills the biggest enemy it can, else hits the
	/// biggest enemy; help goes on its own biggest unit; a gear or spell: the enemy's to harm,
	/// ours to help.
	fn target_score(
		&self,
		view: &GameView,
		me: PlayerId,
		effect: &arbiter_x_kernel_rift::Effect,
		target: ObjectId,
	) -> u32 {
		let amount = match plain(effect) {
			arbiter_x_kernel_rift::Effect::Deal { amount, .. } => amount.fixed().unwrap_or(0),
			_ => 0,
		};
		let helps = helps(effect);
		self.units(view)
			.iter()
			.find(|(_, card)| card.id == target)
			.map(|(_, card)| {
				let might = card.might.unwrap_or(0);
				if (card.controller != me) == helps {
					// The wrong side ("kill one of your units"): the weakest loses least.
					return 99u32.saturating_sub(might);
				}
				let kill = u32::from(amount >= Self::toughness(card)) * 100;
				1000 + kill + might
			})
			.unwrap_or_else(|| {
				let theirs =
					controller_of(view, target).is_some_and(|owner| (owner != me) != helps);
				u32::from(theirs) * 500
			})
	}

	/// The answer to a step of a card it is playing: what it meant (`intent`), else the best
	/// target or place; optional costs: Accelerate and additional costs paid, Repeat not. Never
	/// takes the play back unless that is all it can do.
	fn play_step(
		&self,
		view: &GameView,
		me: PlayerId,
		legal: &[Choice],
		card: ObjectId,
		step: PlayStep,
		targets: &[Option<ObjectId>],
	) -> usize {
		let find = |wanted: &Choice| legal.iter().position(|choice| choice == wanted);
		let intent = self.intent.filter(|intent| intent.card == card);
		let first_answer = legal
			.iter()
			.position(|choice| *choice != Choice::CancelPlay)
			.unwrap_or(0);
		match step {
			PlayStep::Location => intent
				.and_then(|intent| intent.to)
				.and_then(|to| find(&Choice::Destination { to }))
				.or_else(|| {
					find(&Choice::Destination {
						to: Location::Base(me),
					})
				})
				.unwrap_or(first_answer),
			PlayStep::Destination => {
				// An enemy unit goes home; one of mine goes to a battlefield I don't hold.
				let unit = targets.first().copied().flatten();
				let enemy = unit
					.is_some_and(|unit| controller_of(view, unit).is_some_and(|owner| owner != me));
				let held = |at: u8| {
					view.battlefields
						.get(at as usize)
						.is_some_and(|battlefield| battlefield.controller == Some(me))
				};
				legal
					.iter()
					.position(|choice| match choice {
						Choice::Destination { to } if enemy => matches!(to, Location::Base(_)),
						Choice::Destination {
							to: Location::Battlefield(at),
						} => !held(*at),
						_ => false,
					})
					.unwrap_or(first_answer)
			}
			PlayStep::Target { .. } | PlayStep::RepeatTarget => {
				let meant = intent
					.and_then(|intent| intent.target)
					.filter(|_| targets.is_empty() || step == PlayStep::RepeatTarget)
					.and_then(|unit| find(&Choice::Target { unit }));
				if let Some(index) = meant {
					return index;
				}
				let effect = self
					.card_in_hand(view, me, card)
					.and_then(|def| def.effect.clone());
				legal
					.iter()
					.enumerate()
					.filter(|(_, choice)| **choice != Choice::CancelPlay)
					.max_by_key(|(_, choice)| match (choice, &effect) {
						(Choice::Target { unit }, Some(effect)) => {
							self.target_score(view, me, effect, *unit) + 1
						}
						(Choice::Target { .. }, None) => 1,
						(Choice::NoTarget, _) => LEAVE_OUT,
						_ => 0,
					})
					.map(|(index, _)| index)
					.unwrap_or(first_answer)
			}
			PlayStep::Accelerate | PlayStep::Additional | PlayStep::Alternative => {
				find(&Choice::OptionalCost { pay: true }).unwrap_or(first_answer)
			}
			PlayStep::Player => {
				let effect = self
					.card_in_hand(view, me, card)
					.and_then(|def| def.effect.clone());
				chosen_player(legal, me, effect.as_ref()).unwrap_or(first_answer)
			}
			PlayStep::Repeat => find(&Choice::OptionalCost { pay: false }).unwrap_or(first_answer),
			PlayStep::Mode | PlayStep::ExhaustUnit => first_answer,
			// As much as it can use: one Power for each of its units.
			PlayStep::Amount => {
				let units = self
					.units(view)
					.iter()
					.filter(|(_, unit)| unit.controller == me)
					.count() as u8;
				legal
					.iter()
					.rposition(|choice| matches!(choice, Choice::Mode { index } if *index <= units))
					.unwrap_or(first_answer)
			}
			// The tag most enemy units on the board carry.
			PlayStep::NameTag => {
				let units = self.units(view);
				legal
					.iter()
					.enumerate()
					.max_by_key(|(index, choice)| {
						let Choice::NameTag { tag } = choice else {
							return (0, usize::MAX - index);
						};
						let count = units
							.iter()
							.filter(|(_, unit)| unit.controller != me)
							.filter(|(_, unit)| {
								self.def(&unit.card).is_some_and(|def| {
									def.tags.iter().any(|own| own.eq_ignore_ascii_case(tag))
								})
							})
							.count();
						(count + 1, usize::MAX - index)
					})
					.map_or(first_answer, |(index, _)| index)
			}
			// Exhausting units costs attackers: only when the spell can't be paid otherwise.
			PlayStep::Exhaust => find(&Choice::OptionalCost { pay: false }).unwrap_or(first_answer),
			// An optional action cost is left unpaid; a required one takes the first object, or
			// its weakest unit (`Tuning::cheap_costs`).
			PlayStep::CostAction => {
				let units = self.units(view);
				let might = |unit: ObjectId| {
					units
						.iter()
						.find(|(_, card)| card.id == unit)
						.map_or(u32::MAX, |(_, card)| card.might.unwrap_or(0))
				};
				legal
					.iter()
					.position(|choice| matches!(choice, Choice::NoTarget))
					.or_else(|| {
						self.tuning
							.cheap_costs
							.then(|| {
								legal
									.iter()
									.enumerate()
									.filter_map(|(index, choice)| match choice {
										Choice::Target { unit } => Some((index, might(*unit))),
										_ => None,
									})
									.min_by_key(|(_, might)| *might)
									.map(|(index, _)| index)
							})
							.flatten()
					})
					.unwrap_or(first_answer)
			}
			// Showing off costs nothing.
			PlayStep::ShowOff => legal
				.iter()
				.position(|choice| matches!(choice, Choice::Target { .. }))
				.unwrap_or(first_answer),
		}
	}

	/// The effect of activated ability `index` of `source`, one of my permanents in base or my
	/// legend.
	fn ability_of(
		&self,
		view: &GameView,
		me: PlayerId,
		source: ObjectId,
		index: u8,
	) -> Option<arbiter_x_kernel_rift::Effect> {
		let player = view.players.get(&me.to_string())?;
		let card = player
			.base
			.cards
			.iter()
			.chain(&player.legend.cards)
			.find(|card| card.id == source)?;
		let def = self.pool.get(&card.card)?;
		Some(def.activated.get(index as usize)?.effect.clone())
	}

	fn card_in_hand(
		&self,
		view: &GameView,
		me: PlayerId,
		object: ObjectId,
	) -> Option<&arbiter_x_kernel_rift::CardDef> {
		let player = view.players.get(&me.to_string())?;
		let facedown = view
			.battlefields
			.iter()
			.flat_map(|battlefield| &battlefield.facedown.cards)
			.filter(|card| self.tuning.facedown && card.controller == me);
		let card = player
			.hand
			.cards
			.iter()
			.chain(&player.champion_zone.cards)
			.chain(facedown)
			.find(|card| card.id == object)?;
		self.def(&card.card)
	}

	/// What an Action or a Reaction I can play now would add to a fight: the most Might one
	/// gives my units, and whether one stuns.
	fn tricks(&self, view: &GameView, me: PlayerId, legal: &[Choice]) -> (u32, bool) {
		let (mut might, mut stun) = (0, false);
		for (_, card) in plays(legal) {
			let Some(def) = self.card_in_hand(view, me, card) else {
				continue;
			};
			let Some(effect) = &def.effect else {
				continue;
			};
			if !def.has_keyword(Keyword::Action) && !def.has_keyword(Keyword::Reaction) {
				continue;
			}
			for part in effect.parts() {
				match part {
					arbiter_x_kernel_rift::Effect::Might { amount: 0.., .. }
						if first_side_fits(effect, me, me) =>
					{
						if let arbiter_x_kernel_rift::Effect::Might { amount, .. } = part {
							might = might.max(u32::try_from(*amount).unwrap_or(0));
						}
					}
					arbiter_x_kernel_rift::Effect::Stun { .. }
						if first_side_fits(effect, other(view, me), me) =>
					{
						stun = true;
					}
					_ => {}
				}
			}
		}
		(might, stun)
	}

	/// Might a unit would have attacking (`attack`) or defending at a battlefield.
	fn fight_might(&self, card: &arbiter_x_kernel_rift::view::CardView, attack: bool) -> u32 {
		let printed = self.def(&card.card).and_then(|def| def.might).unwrap_or(0);
		let base = match card.might {
			Some(now) if self.tuning.real_might => now,
			_ => printed,
		};
		let bonus = self
			.def(&card.card)
			.map(|def| {
				def.keyword_value(if attack {
					Keyword::Assault
				} else {
					Keyword::Shield
				})
			})
			.unwrap_or(0);
		base + bonus
	}

	/// The combat damage a unit would deal attacking (`attack`) or defending: none while
	/// stunned.
	fn strike(&self, card: &arbiter_x_kernel_rift::view::CardView, attack: bool) -> u32 {
		if self.tuning.real_might && card.stunned {
			0
		} else {
			self.fight_might(card, attack)
		}
	}

	/// The units at the base that can make a Standard Move, the weakest in a fight first.
	fn ready_movers<'a>(
		&self,
		units: &[(Location, &'a arbiter_x_kernel_rift::view::CardView)],
		me: PlayerId,
	) -> Vec<&'a arbiter_x_kernel_rift::view::CardView> {
		let mut ready: Vec<&arbiter_x_kernel_rift::view::CardView> = units
			.iter()
			.filter(|(location, unit)| {
				*location == Location::Base(me)
					&& unit.controller == me
					&& !unit.exhausted
					&& !unit
						.turn_prohibitions
						.contains(&arbiter_x_kernel_rift::cards::Act::Move)
			})
			.map(|(_, unit)| *unit)
			.collect();
		ready.sort_by_key(|unit| self.fight_might(unit, true));
		ready
	}

	/// The units to send to a battlefield that is not the bot's, and what the move is worth.
	/// With the turn's answers (`legal`), `None` when the fight would be lost even with the
	/// tricks in hand; without them the move is already chosen, and the group is whatever
	/// comes closest.
	fn attack_group(
		&self,
		view: &GameView,
		me: PlayerId,
		field: u8,
		ready: &[&arbiter_x_kernel_rift::view::CardView],
		legal: Option<&[Choice]>,
	) -> Option<(Vec<ObjectId>, i64)> {
		let battlefield = &view.battlefields[field as usize];
		let defenders: Vec<_> = battlefield
			.units
			.cards
			.iter()
			.filter(|unit| unit.controller != me)
			.collect();
		if defenders.is_empty() {
			// Empty: the smallest unit is enough to conquer.
			return Some((
				vec![ready[0].id],
				100 - i64::from(self.fight_might(ready[0], true)),
			));
		}
		// Defenders deal `defense`; killing them all needs `needed` damage (Shield included).
		let defense: u32 = defenders.iter().map(|unit| self.strike(unit, false)).sum();
		let needed: u32 = defenders
			.iter()
			.map(|unit| {
				self.fight_might(unit, false)
					.saturating_sub(unit.damage)
					.max(1)
			})
			.sum();
		// Add units from the strongest down until we kill every defender and at least one
		// attacker survives (our total Might exceeds their damage).
		let mut group = Vec::new();
		let (mut attack, mut stands) = (0, 0);
		for unit in ready.iter().rev() {
			group.push(unit.id);
			attack += self.strike(unit, true);
			stands += self.fight_might(unit, true);
			if attack >= needed && stands > defense {
				break;
			}
		}
		if let Some(legal) = legal
			&& (attack < needed || stands <= defense)
		{
			if !self.tuning.tricks {
				return None;
			}
			let (might, stun) = self.tricks(view, me, legal);
			let hardest = defenders
				.iter()
				.map(|unit| self.strike(unit, false))
				.max()
				.unwrap_or(0);
			let buffed = might > 0 && attack + might >= needed && stands + might > defense;
			let stunned = stun && attack >= needed && stands > defense - hardest;
			if !buffed && !stunned {
				return None;
			}
		}
		let held = self.tuning.deny && battlefield.controller.is_some();
		Some((group, if held { 150 } else { 50 } + i64::from(defense)))
	}

	/// The units of a Standard Move to `to` for a bot that did not choose it (a search asks a
	/// new bot at every step): those it would have planned.
	fn movers_to(&self, view: &GameView, me: PlayerId, to: Location) -> Vec<ObjectId> {
		let Location::Battlefield(field) = to else {
			return Vec::new();
		};
		let units = self.units(view);
		let ready = self.ready_movers(&units, me);
		if ready.is_empty() {
			return Vec::new();
		}
		if view.battlefields[field as usize].controller == Some(me) {
			return ready.iter().map(|unit| unit.id).collect();
		}
		self.attack_group(view, me, field, &ready, None)
			.map_or_else(Vec::new, |(group, _)| group)
	}

	/// Chooses a Standard Move: returns the menu index of StartMove and remembers the units.
	fn plan_move(&mut self, view: &GameView, me: PlayerId, legal: &[Choice]) -> Option<usize> {
		if self.stalled_move == Some(view.turn) {
			return None;
		}
		let units = self.units(view);
		let ready = self.ready_movers(&units, me);
		if ready.is_empty() {
			return None;
		}
		let mut best: Option<(usize, Vec<ObjectId>, i64)> = None;
		for (index, choice) in legal.iter().enumerate() {
			let Choice::StartMove {
				to: Location::Battlefield(field),
			} = choice
			else {
				continue;
			};
			if view.battlefields[*field as usize].controller == Some(me) {
				continue;
			}
			let Some((group, score)) = self.attack_group(view, me, *field, &ready, Some(legal))
			else {
				continue;
			};
			if best.as_ref().is_none_or(|(_, _, current)| score > *current) {
				best = Some((index, group, score));
			}
		}
		if best.is_none() && self.tuning.reinforce {
			let held = legal
				.iter()
				.enumerate()
				.filter_map(|(index, choice)| match choice {
					Choice::StartMove {
						to: Location::Battlefield(field),
					} => {
						let battlefield = &view.battlefields[*field as usize];
						let units = &battlefield.units.cards;
						(battlefield.controller == Some(me)
							&& units.iter().all(|unit| unit.controller == me))
						.then(|| {
							let might: u32 =
								units.iter().map(|unit| self.fight_might(unit, false)).sum();
							(index, might)
						})
					}
					_ => None,
				})
				.min_by_key(|(_, might)| *might);
			if let Some((index, _)) = held {
				self.plan = ready.iter().map(|unit| unit.id).collect();
				return Some(index);
			}
		}
		let (index, group, _) = best?;
		self.plan = group;
		Some(index)
	}
}

impl Decider<Riftbound> for TacticalBot {
	fn decide(&mut self, view: &GameView, legal: &[Choice]) -> usize {
		self.pick(view, legal)
	}
}

impl TacticalBot {
	pub(crate) fn pick(&mut self, view: &GameView, legal: &[Choice]) -> usize {
		let me = match view.viewer {
			Viewer::Player(player) => player,
			_ => PlayerId(0),
		};
		let Pending::Awaiting { decision, .. } = &view.pending else {
			return 0;
		};
		let find = |keep: &dyn Fn(&Choice) -> bool| legal.iter().position(keep);
		let quiet = find(&|choice| matches!(choice, Choice::EndTurn | Choice::Pass)).unwrap_or(0);
		match decision {
			Decision::Mulligan { max } => {
				let mut costly: Vec<(u32, ObjectId)> = view
					.players
					.get(&me.to_string())
					.map(|player| {
						player
							.hand
							.cards
							.iter()
							.filter_map(|card| Some((self.def(&card.card)?.energy_cost, card.id)))
							.collect()
					})
					.unwrap_or_default();
				// A hand with a unit to play early is kept.
				let early = view.players.get(&me.to_string()).is_some_and(|player| {
					player.hand.cards.iter().any(|card| {
						self.def(&card.card).is_some_and(|def| {
							def.might.is_some() && def.energy_cost <= self.tuning.mulligan
						})
					})
				});
				if self.tuning.mulligan == 0 || early {
					costly.clear();
				}
				costly.sort_by_key(|(cost, _)| std::cmp::Reverse(*cost));
				costly.truncate(usize::from(*max));
				let mut aside: Vec<ObjectId> = costly.into_iter().map(|(_, card)| card).collect();
				aside.sort();
				find(&|choice| {
					matches!(choice, Choice::Mulligan { set_aside } if {
						let mut listed = set_aside.clone();
						listed.sort();
						listed == aside
					})
				})
				.or_else(|| {
					find(
						&|choice| matches!(choice, Choice::Mulligan { set_aside } if set_aside.is_empty()),
					)
				})
				.unwrap_or(0)
			}
			Decision::MainAction => {
				if let Some((index, intent)) = self.best_kill(view, me, legal, None) {
					self.intent = intent;
					return index;
				}
				if let Some((index, intent)) = self.gear_kill(view, me, legal) {
					self.intent = Some(intent);
					return index;
				}
				// Most expensive unit we can play, to base. A Legion unit waits until another
				// card was played this turn.
				let played = view
					.players
					.get(&me.to_string())
					.map_or(0, |player| player.played_this_turn);
				let unit = plays(legal)
					.filter_map(|(index, card)| {
						self.card_in_hand(view, me, card)
							.filter(|def| def.might.is_some())
							.map(|def| {
								let waiting = played == 0
									&& def.triggers.iter().any(|trigger| {
										arbiter_x_kernel_rift::cards::mentions(
											trigger.condition.as_ref(),
											&arbiter_x_kernel_rift::cards::Check::Legion,
										)
									});
								(index, card, (!waiting, def.energy_cost))
							})
					})
					.max_by_key(|(_, _, key)| *key);
				if let Some((index, card, _)) = unit {
					self.intent = Some(Intent::to(card, Location::Base(me)));
					return index;
				}
				// Then gear (it works for us every turn).
				let gear = plays(legal).find(|(_, card)| {
					self.card_in_hand(view, me, *card)
						.is_some_and(|def| def.card_type == arbiter_x_kernel_rift::CardType::Gear)
				});
				if let Some((index, card)) = gear {
					self.intent = Some(Intent::to(card, Location::Base(me)));
					return index;
				}
				// Empower our things, and equip our biggest unit, before attacking.
				let units = self.units(view);
				let upgrade = legal
					.iter()
					.enumerate()
					.filter_map(|(index, choice)| match choice {
						Choice::Activate {
							source,
							index: ability,
							target,
						} => match self.ability_of(view, me, *source, *ability) {
							Some(arbiter_x_kernel_rift::Effect::Empower { .. }) => Some((index, 0)),
							Some(arbiter_x_kernel_rift::Effect::Equip { .. }) => {
								// Not onto the unit it is already attached to.
								let attached = view.players.values().any(|player| {
									player.base.cards.iter().any(|card| {
										card.id == *source && card.attached_to.is_some()
									})
								});
								if attached {
									return None;
								}
								let might = units
									.iter()
									.find(|(_, card)| Some(card.id) == *target)
									.map_or(0, |(_, card)| card.might.unwrap_or(0));
								Some((index, might))
							}
							_ => None,
						},
						_ => None,
					})
					.max_by_key(|(_, might)| *might);
				if let Some((index, _)) = upgrade {
					return index;
				}
				if let Some(index) = self.plan_move(view, me, legal) {
					return index;
				}
				let draw = plays(legal)
					.find(|(_, card)| {
						self.card_in_hand(view, me, *card).is_some_and(|def| {
							matches!(def.effect, Some(arbiter_x_kernel_rift::Effect::Draw { .. }))
						})
					})
					.map(|(index, _)| index);
				// Last: card draw from an activated ability (the legend).
				let ability_draw = legal.iter().position(|choice| {
					matches!(choice, Choice::Activate { source, index, target: None }
						if matches!(self.ability_of(view, me, *source, *index), Some(arbiter_x_kernel_rift::Effect::Draw { .. })))
				});
				if let Some(index) = draw.or(ability_draw) {
					return index;
				}
				let spent = self.spend(view, me, legal);
				self.with_intent(spent).unwrap_or(quiet)
			}
			Decision::SelectMovers { selected, to } => {
				// No plan left: this bot did not start the move, or all it planned is
				// selected (and nothing is left of what it would plan again).
				if self.plan.is_empty() && self.tuning.resume_moves {
					self.plan = self.movers_to(view, me, *to);
					self.plan.retain(|unit| !selected.contains(unit));
				}
				let next = legal.iter().position(
					|choice| matches!(choice, Choice::SelectMover { unit } if self.plan.contains(unit)),
				);
				if let Some(index) = next {
					if let Choice::SelectMover { unit } = &legal[index] {
						let unit = *unit;
						self.plan.retain(|planned| *planned != unit);
					}
					return index;
				}
				self.plan.clear();
				if selected.is_empty() {
					self.stalled_move = Some(view.turn);
				}
				find(&|choice| matches!(choice, Choice::ConfirmMove))
					.or_else(|| find(&|choice| matches!(choice, Choice::CancelMove)))
					.unwrap_or(0)
			}
			Decision::Priority => {
				let picked = self
					.best_counter(view, me, legal)
					.map(|(index, intent)| (index, Some(intent)))
					.or_else(|| self.best_kill(view, me, legal, None));
				self.with_intent(picked).unwrap_or(quiet)
			}
			Decision::Focus { battlefield } => {
				let here = *battlefield;
				let some = |found: Option<(usize, Intent)>| {
					found.map(|(index, intent)| (index, Some(intent)))
				};
				let picked = some(self.best_counter(view, me, legal))
					.or_else(|| self.best_kill(view, me, legal, Some(here)))
					.or_else(|| some(self.best_stun(view, me, legal, here)))
					.or_else(|| some(self.best_buff(view, me, legal, here)))
					.or_else(|| some(self.best_ambush(view, me, legal, here)));
				self.with_intent(picked).unwrap_or(quiet)
			}
			Decision::Play {
				card,
				step,
				targets,
				..
			} => self.play_step(view, me, legal, *card, *step, targets),
			Decision::AssignDamage { .. } => {
				let units = self.units(view);
				legal
					.iter()
					.enumerate()
					.max_by_key(|(_, choice)| match choice {
						Choice::AssignTo { unit } => units
							.iter()
							.find(|(_, card)| card.id == *unit)
							.map(|(_, card)| card.might.unwrap_or(0))
							.unwrap_or(0),
						_ => 0,
					})
					.map(|(index, _)| index)
					.unwrap_or(0)
			}
			Decision::ChooseFight { .. }
			| Decision::OrderTriggers { .. }
			| Decision::OrderReplacements { .. } => 0,
			Decision::PayPower { .. } => {
				// Keep the runes the rest of the hand needs: recycle the domains with the least
				// Power demand in hand, then the ones we have the most runes of.
				let player = view.players.get(&me.to_string());
				let mut demand: std::collections::BTreeMap<arbiter_x_kernel_rift::Domain, i64> =
					Default::default();
				let mut runes: std::collections::BTreeMap<arbiter_x_kernel_rift::Domain, i64> =
					Default::default();
				for card in player
					.map(|player| player.hand.cards.as_slice())
					.unwrap_or(&[])
				{
					if let Some(def) = self.def(&card.card) {
						for domain in &def.domains {
							*demand.entry(*domain).or_default() += 1 + i64::from(def.power_cost);
						}
					}
				}
				for card in player
					.map(|player| player.base.cards.as_slice())
					.unwrap_or(&[])
				{
					if let Some(def) = self
						.def(&card.card)
						.filter(|def| def.card_type == arbiter_x_kernel_rift::CardType::Rune)
						&& let Some(domain) = def.domains.first()
					{
						*runes.entry(*domain).or_default() += 1;
					}
				}
				legal
					.iter()
					.enumerate()
					.min_by_key(|(_, choice)| match choice {
						Choice::PayPower { recycle, .. } => recycle
							.iter()
							.map(|domain| {
								10 * demand.get(domain).copied().unwrap_or(0)
									- runes.get(domain).copied().unwrap_or(0)
							})
							.sum::<i64>(),
						_ => i64::MAX,
					})
					.map(|(index, _)| index)
					.unwrap_or(0)
			}
			Decision::Predict { card } => {
				// Recycle a card that costs more than all our runes (not playable soon).
				let player = view.players.get(&me.to_string());
				let runes = player.map_or(0, |player| {
					player
						.base
						.cards
						.iter()
						.filter(|card| {
							self.def(&card.card).is_some_and(|def| {
								def.card_type == arbiter_x_kernel_rift::CardType::Rune
							})
						})
						.count() as u32
				});
				let cost = player
					.and_then(|player| player.main_deck.cards.iter().find(|seen| seen.id == *card))
					.and_then(|seen| self.def(&seen.card))
					.map_or(0, |def| def.energy_cost);
				let wanted = if cost > runes {
					Choice::Recycle
				} else {
					Choice::KeepOnTop
				};
				find(&|choice| *choice == wanted).unwrap_or(0)
			}
			Decision::Discard { .. } => {
				// Discard the card hardest to play: the highest Energy cost.
				let hand = view
					.players
					.get(&me.to_string())
					.map(|player| player.hand.cards.clone())
					.unwrap_or_default();
				legal
					.iter()
					.enumerate()
					.max_by_key(|(_, choice)| match choice {
						Choice::Discard { card } => hand
							.iter()
							.find(|seen| seen.id == *card)
							.and_then(|seen| self.def(&seen.card))
							.map_or(0, |def| def.energy_cost + def.power_cost),
						_ => 0,
					})
					.map(|(index, _)| index)
					.unwrap_or(0)
			}
			// A card from the top of the deck: the first one it may take, never none.
			Decision::Dig { .. } => legal
				.iter()
				.position(|choice| matches!(choice, Choice::Take { .. }))
				.unwrap_or(0),
			Decision::ChoosePlayer { effect, .. } => {
				chosen_player(legal, me, Some(effect)).unwrap_or(0)
			}
			Decision::ChooseMode { modes, .. } => {
				// The first mode that costs nothing as it resolves, else the first.
				let free = modes
					.iter()
					.position(|mode| !matches!(mode, arbiter_x_kernel_rift::Effect::Pay { .. }))
					.unwrap_or(0) as u8;
				find(&|choice| *choice == Choice::Mode { index: free }).unwrap_or(0)
			}
			// Keep the spell if paying is possible (it was asked only then).
			Decision::PayUnless { .. } => find(&|choice| *choice == Choice::Use).unwrap_or(0),
			// A "you may … instead" replacement is used: "Use", or the weakest unit to kill for
			// it.
			Decision::UseReplacement { .. } => {
				let units = self.units(view);
				let might = |unit: ObjectId| {
					units
						.iter()
						.find(|(_, card)| card.id == unit)
						.map_or(u32::MAX, |(_, card)| card.might.unwrap_or(0))
				};
				legal
					.iter()
					.enumerate()
					.filter_map(|(index, choice)| match choice {
						Choice::Target { unit } => Some((index, might(*unit))),
						_ => None,
					})
					.min_by_key(|(_, might)| *might)
					.map(|(index, _)| index)
					.or_else(|| find(&|choice| *choice == Choice::Use))
					.unwrap_or(0)
			}
			Decision::UseAbility { effect, .. } => {
				// Asked before targeting: a damage ability is used only if an enemy unit exists.
				let damage = matches!(plain(effect), arbiter_x_kernel_rift::Effect::Deal { .. });
				let enemy = self
					.units(view)
					.iter()
					.any(|(_, card)| card.controller != me);
				let wanted = if damage && !enemy {
					Choice::Decline
				} else {
					Choice::Use
				};
				find(&|choice| *choice == wanted).unwrap_or(0)
			}
			// A unit token of mine (rules: token.place): to a battlefield I control.
			Decision::ChooseDestination { unit, source }
				if self.tuning.token_places && unit == source =>
			{
				legal
					.iter()
					.position(|choice| {
						matches!(
							choice,
							Choice::Destination {
								to: Location::Battlefield(_)
							}
						)
					})
					.unwrap_or(0)
			}
			Decision::ChooseDestination { unit, .. } => {
				// An enemy unit goes home; one of mine goes to a battlefield I don't hold.
				let enemy = controller_of(view, *unit).is_some_and(|owner| owner != me);
				let held = |at: u8| {
					view.battlefields
						.get(at as usize)
						.is_some_and(|battlefield| battlefield.controller == Some(me))
				};
				legal
					.iter()
					.position(|choice| match choice {
						Choice::Destination { to } if enemy => matches!(to, Location::Base(_)),
						Choice::Destination {
							to: Location::Battlefield(at),
						} => !held(*at),
						_ => false,
					})
					.unwrap_or(0)
			}
			Decision::ChooseTarget { effect, .. } => legal
				.iter()
				.enumerate()
				.max_by_key(|(_, choice)| match choice {
					Choice::Target { unit } => self.target_score(view, me, effect, *unit),
					Choice::NoTarget => LEAVE_OUT,
					_ => 0,
				})
				.map(|(index, _)| index)
				.unwrap_or(0),
		}
	}

	/// Remembers what a picked play is for, and gives its index.
	fn with_intent(&mut self, picked: Option<(usize, Option<Intent>)>) -> Option<usize> {
		let (index, intent) = picked?;
		self.intent = intent;
		Some(index)
	}
}

/// The score of leaving an optional target out ("up to N"): above a target on the wrong side
/// (one of mine to harm, an enemy to help), below one on the right side (see `target_score`).
const LEAVE_OUT: u32 = 300;

#[cfg(test)]
mod tests {
	use std::sync::Arc;

	use arbiter_x_kernel::Policy;
	use arbiter_x_kernel_rift::{CardPool, GameSetup, Mode, new_game};

	use super::*;

	/// A search asks a new bot at each step of a move: it selects the units the bot that
	/// started the move selects, and never answers a move just started with Cancel.
	#[test]
	fn a_new_bot_goes_on_with_a_move_it_did_not_start() {
		let pool = Arc::new(CardPool::test_pool());
		let (mut asked, mut groups) = (0, 0);
		for seed in 0..40 {
			let deck = arbiter_x_kernel_rift::mixed_test_deck();
			let setup = GameSetup {
				ask_single: Vec::new(),
				mode: Mode::Duel,
				decks: vec![deck.clone(), deck],
				overrides: Default::default(),
			};
			let mut engine = new_game(setup, pool.clone(), seed, Policy::default()).expect("setup");
			let mut bots = [
				TacticalBot::new(pool.clone()),
				TacticalBot::new(pool.clone()),
			];
			for _ in 0..20_000 {
				let Some(player) = engine.pending().player() else {
					break;
				};
				let legal = engine.legal_choices(player);
				let view = engine.view(Viewer::Player(player));
				let moving = match &view.pending {
					Pending::Awaiting {
						decision: Decision::SelectMovers { selected, .. },
						..
					} => Some(selected.len()),
					_ => None,
				};
				let fresh = moving.map(|_| TacticalBot::new(pool.clone()).pick(&view, &legal));
				let index = bots[player.index()].decide(&view, &legal);
				if let (Some(selected), Some(fresh)) = (moving, fresh) {
					assert_eq!(
						legal[fresh], legal[index],
						"seed {seed}, {selected} selected"
					);
					asked += 1;
					groups += usize::from(selected > 0 && legal[index] != Choice::ConfirmMove);
				}
				engine.apply(player, legal[index].clone()).expect("legal");
			}
		}
		assert!(asked > 500, "{asked} steps of a move");
		assert!(groups > 20, "{groups} moves of several units");
	}
}
