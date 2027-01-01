//! Resource abilities: what adds to the rune pool (a Seal, a Gold token), and what a
//! player could pay with them.

use super::*;
use crate::cards::AddOnly;

/// rules: keyword.gold-adds-more. "Your Gold [Add] an additional {1}.": `card` is a Gold of
/// `player`, who is within 3 points of winning with such a legend.
pub(super) fn gold_adds_more(
	pool: &CardPool,
	state: &GameState,
	card: ObjectId,
	player: PlayerId,
) -> bool {
	pool.get(&state.object(card).card)
		.is_some_and(|card| card.card_type == CardType::Gear && card.name == "Gold")
		&& state.player(player).points + 3 >= state.victory_score
		&& legend_has(pool, state, player, |legend| {
			legend.has_keyword(Keyword::GoldAddsMore)
		})
}

/// [Add]: Energy and Power go to the rune pool, kept apart when only some costs may use them.
pub(super) fn add_to_pool(
	pool: &mut crate::state::RunePool,
	energy: u32,
	power: &[Power],
	only: Option<AddOnly>,
) {
	match only {
		Some(AddOnly::Spells) => pool.spell_energy += energy,
		Some(AddOnly::Showdowns) => pool.showdown_energy += energy,
		Some(AddOnly::Units) => pool.unit_energy += energy,
		_ => pool.energy += energy,
	}
	for symbol in power {
		match (symbol, only) {
			(Power::Any | Power::Card, Some(AddOnly::Spells)) => pool.spell_any += 1,
			(Power::Any | Power::Card, Some(AddOnly::Gear)) => pool.gear_any += 1,
			(Power::Any | Power::Card, Some(AddOnly::UnitsOrGear)) => pool.unit_gear_any += 1,
			(Power::Domain(domain), _) => *pool.power.entry(*domain).or_default() += 1,
			(Power::Any | Power::Card, None | Some(AddOnly::Showdowns | AddOnly::Units)) => {
				pool.any += 1
			}
		}
	}
}

/// A resource ability a player can use while paying (rules: cost.pay-with-abilities): an
/// ability that only Adds and costs nothing but its own card (Exhaust, "Kill this"), with
/// what it would add now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Source {
	pub object: ObjectId,
	pub index: u8,
	pub energy: u32,
	pub power: Vec<Power>,
	pub only: Option<AddOnly>,
	/// Using it kills its card (a Gold): what counts that card changes with it.
	pub kills: bool,
}

/// A state's revision, the player and the card left out.
type PotentialKey = (u64, PlayerId, Option<ObjectId>);

thread_local! {
	// Set while the sources are listed: the abilities' own costs are checked without them.
	static READING_SOURCES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	// A player's sources, kept for one content of a state.
	static KEPT_SOURCES: Kept<(u64, PlayerId), std::rc::Rc<[Source]>> = const { Kept::new() };
	// The state with every source's resources added, kept for one content of a state.
	static KEPT_POTENTIAL: Kept<PotentialKey, Option<std::rc::Rc<GameState>>> =
		const { Kept::new() };
}

/// What `effect` would add for `source` now: an `add`, or the branch of an "if" that holds.
fn yield_of(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	effect: &Effect,
) -> Option<(u32, Vec<Power>, Option<AddOnly>)> {
	match effect {
		Effect::Add {
			energy,
			power,
			only,
		} => Some((
			*energy + u32::from(gold_adds_more(pool, state, source, player)),
			power.clone(),
			*only,
		)),
		Effect::If {
			condition,
			effect,
			otherwise,
		} => {
			let object = state.object(source);
			let facts = Facts {
				source,
				it: None,
				from_hand: false,
				paid: object.paid_additional,
				shown: object.shown.is_some(),
			};
			if holds(pool, state, player, facts, condition) {
				yield_of(pool, state, player, source, effect)
			} else {
				otherwise
					.as_ref()
					.and_then(|other| yield_of(pool, state, player, source, other))
			}
		}
		_ => None,
	}
}

/// The resource abilities `player` can use now (see `Source`).
pub(crate) fn resource_sources(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
) -> std::rc::Rc<[Source]> {
	if !pool.adds_by_ability() || READING_SOURCES.get() {
		return std::rc::Rc::new([]);
	}
	let read = || read_sources(pool, state, player).into();
	if !super::keeps() {
		return read();
	}
	KEPT_SOURCES.with(|kept| kept.get_or((state.revision.id(), player), read))
}

fn read_sources(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<Source> {
	arbiter_x_kernel::prof!("read_sources");
	// Most boards hold nothing that adds: no need to list what can be activated.
	let some = board_ids(state).into_iter().any(|id| {
		let object = state.object(id);
		object.controller == player
			&& pool.get(&object.card).is_some()
			&& activated_abilities(pool, state, object.id)
				.iter()
				.any(|ability| matches!(ability.effect, Effect::Add { .. } | Effect::If { .. }))
	});
	if !some {
		return Vec::new();
	}
	READING_SOURCES.set(true);
	let choices = activate_choices(pool, state, player, &Decision::Priority);
	READING_SOURCES.set(false);
	choices
		.into_iter()
		.filter_map(|choice| {
			let Choice::Activate {
				source,
				index,
				target: None,
			} = choice
			else {
				return None;
			};
			let abilities = activated_abilities(pool, state, source);
			let ability = abilities.get(index as usize)?;
			let plain = ability.xp == 0
				&& !ability.spend_buff
				&& ability.recycle == 0
				&& !ability.banish
				&& ability.discard == 0
				&& ability.exhaust_units == 0
				&& ability.kill_units == 0
				&& !ability.disempower
				&& !ability.any_player
				&& ability.effect.slots().is_empty()
				&& ability.effect.player_choice().is_none()
				&& activate_cost(pool, state, player, source, index, None)
					.is_some_and(|(energy, power, _)| energy == 0 && power.is_empty());
			if !plain {
				return None;
			}
			let (energy, power, only) = yield_of(pool, state, player, source, &ability.effect)?;
			(energy > 0 || !power.is_empty()).then_some(Source {
				object: source,
				index,
				energy,
				power,
				only,
				kills: ability.kill_self,
			})
		})
		.collect()
}

/// The state as it would be with every resource ability of `player` used (not `except`'s:
/// the card whose own ability is being paid), or `None` without any.
fn potential(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	except: Option<ObjectId>,
) -> Option<std::rc::Rc<GameState>> {
	if !pool.adds_by_ability() || READING_SOURCES.get() {
		return None;
	}
	arbiter_x_kernel::prof!("potential");
	let all = resource_sources(pool, state, player);
	// Leaving out a card that is no source changes nothing: one kept state serves them all.
	let except = except.filter(|card| all.iter().any(|source| source.object == *card));
	if all.iter().all(|source| Some(source.object) == except) {
		return None;
	}
	let read = || {
		Some(std::rc::Rc::new(with_sources(
			state,
			player,
			all.iter().filter(|source| Some(source.object) != except),
		)))
	};
	if !super::keeps() {
		return read();
	}
	KEPT_POTENTIAL.with(|kept| kept.get_or((state.revision.id(), player, except), read))
}

/// `state` with `sources` used: what they add is in the pool, and a card its own ability
/// kills is off the board (a cost counted by such cards is read again there).
fn with_sources<'a>(
	state: &GameState,
	player: PlayerId,
	sources: impl Iterator<Item = &'a Source>,
) -> GameState {
	let mut more = state.clone();
	let mut killed = false;
	for source in sources {
		add_to_pool(
			&mut more.player_mut(player).rune_pool,
			source.energy,
			&source.power,
			source.only,
		);
		if source.kills {
			let zone = more.object(source.object).zone;
			if let Some(list) = more.zone_list_mut(zone) {
				list.retain(|id| *id != source.object);
			}
			more.object_mut(source.object).zone = Zone::Gone;
			killed = true;
		}
	}
	// Another board: nothing kept for `state` is read for it.
	if killed {
		more.touch();
	}
	more
}

/// A cost can be paid in a state the player's resource abilities lead to (rules:
/// cost.pay-with-abilities): with all of them used, else with fewer of those that kill
/// their own card (killing a Gold can raise a cost counted by gear). `cost_in` reads the
/// cost in such a state, `pays` whether that state pays it; `except`: the card whose own
/// ability is being paid.
pub(super) fn pays_with_sources(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	except: Option<ObjectId>,
	cost_in: impl Fn(&GameState) -> Option<TotalCost>,
	pays: impl Fn(&GameState, &TotalCost) -> bool,
) -> bool {
	let Some(all) = potential(pool, state, player, except) else {
		return false;
	};
	let tries = |more: &GameState| cost_in(more).is_some_and(|cost| pays(more, &cost));
	if tries(&all) {
		return true;
	}
	let sources = resource_sources(pool, state, player);
	let usable = |source: &&Source| Some(source.object) != except;
	let killers = sources
		.iter()
		.filter(usable)
		.filter(|source| source.kills)
		.count();
	(0..killers).rev().any(|kept| {
		let mut left = kept;
		let chosen = sources.iter().filter(usable).filter(|source| {
			if !source.kills {
				return true;
			}
			let takes = left > 0;
			left = left.saturating_sub(1);
			takes
		});
		tries(&with_sources(state, player, chosen))
	})
}

/// `affordable_for`, counting what the player's resource abilities can add while paying
/// (rules: cost.pay-with-abilities); `source`: the card whose ability this pays for.
pub(super) fn payable_for(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	cost_in: impl Fn(&GameState) -> Option<TotalCost>,
	paying: Paying,
	source: Option<ObjectId>,
) -> bool {
	let payable = |state: &GameState| {
		cost_in(state).is_some_and(|cost| affordable_for(pool, state, player, &cost, paying))
			|| pays_with_sources(pool, state, player, source, &cost_in, |more, cost| {
				affordable_for(pool, more, player, cost, paying)
			})
	};
	// rules: cost.either.
	payable(state) || less_power(pool, state, player).is_some_and(|other| payable(&other))
}

/// The ways to pay `payment` with "{1} or [Rainbow] less" taken off its Power, when that is
/// another price than with the Energy taken off (rules: cost.either).
pub(crate) fn less_power_options(
	pool: &CardPool,
	state: &GameState,
	payment: &Payment,
) -> Vec<Vec<Domain>> {
	let Some(other) = less_power(pool, state, payment.player) else {
		return Vec::new();
	};
	let (_, now, _) = payment_cost(pool, state, payment);
	let (_, symbols, domains) = payment_cost(pool, &other, payment);
	if symbols.len() >= now.len() || !payment_ready(pool, &other, payment) {
		return Vec::new();
	}
	let paying = Paying::of(pool, &other, &payment.action);
	power_options_for(pool, &other, payment.player, &symbols, &domains, paying)
}

/// The Energy and Power the open payment takes, with "{1} or [Rainbow] less" taken off the one
/// or the other (rules: cost.either).
pub fn payment_price(
	pool: &CardPool,
	state: &GameState,
	less_power: bool,
) -> Option<(u32, Vec<Power>)> {
	let Some(Prompt::Pay(payment)) = &state.prompt else {
		return None;
	};
	let (energy, power, _) = match less_power {
		false => payment_cost(pool, state, payment),
		true => payment_cost(
			pool,
			&super::cost_changes::less_power(pool, state, payment.player)?,
			payment,
		),
	};
	Some((energy, power))
}

/// The resource abilities that can help pay `payment`: those adding Energy while it costs
/// some, or Power while symbols are left after the pool's, that this cost may spend.
pub(crate) fn payment_sources(
	pool: &CardPool,
	state: &GameState,
	payment: &Payment,
) -> Vec<Source> {
	let sources = resource_sources(pool, state, payment.player);
	if sources.is_empty() {
		return Vec::new();
	}
	let (energy, symbols, domains) = payment_cost(pool, state, payment);
	let paying = Paying::of(pool, state, &payment.action);
	let (_, _, rest) = pool_power(state, payment.player, &symbols, &domains, paying);
	let except = match &payment.action {
		PaidAction::Activate { source, .. } => Some(*source),
		_ => None,
	};
	sources
		.iter()
		.filter(|source| {
			let for_energy = match source.only {
				Some(AddOnly::Spells) => paying == Paying::Spell,
				Some(AddOnly::Showdowns) => state.showdown.is_some(),
				Some(AddOnly::Units) => paying.unit(),
				_ => true,
			};
			let for_power = source
				.power
				.iter()
				.any(|symbol| match (symbol, source.only) {
					(Power::Domain(domain), _) => {
						rest.iter().any(|left| left.accepts(*domain, &domains))
					}
					(_, Some(AddOnly::Spells)) => paying == Paying::Spell,
					(_, Some(AddOnly::Gear)) => paying.gear(),
					(_, Some(AddOnly::UnitsOrGear)) => {
						matches!(paying, Paying::GearPlay | Paying::Unit | Paying::UnitGear)
					}
					_ => true,
				});
			Some(source.object) != except
				&& (source.energy > 0 && energy > 0 && for_energy || !rest.is_empty() && for_power)
		})
		.cloned()
		.collect()
}

/// The Energy of a pending payment can be paid now (its Power is `power_options_for`).
pub(crate) fn payment_ready(pool: &CardPool, state: &GameState, payment: &Payment) -> bool {
	let (energy, _, _) = payment_cost(pool, state, payment);
	let paying = Paying::of(pool, state, &payment.action);
	let spell_energy = if paying == Paying::Spell {
		state.player(payment.player).rune_pool.spell_energy
	} else {
		0
	};
	energy
		<= energy_available(pool, state, payment.player)
			+ spell_energy
			+ paying.own_energy(state, payment.player)
}
