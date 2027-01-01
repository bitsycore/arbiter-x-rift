//! Targets: speeds, valid targets, candidates, filters.

use super::*;

pub(super) fn speed_allowed(decision: &Decision, speed: Speed) -> bool {
	match decision {
		Decision::MainAction => true,
		Decision::Focus { .. } => speed >= Speed::Action,
		Decision::Priority => speed >= Speed::Reaction,
		_ => false,
	}
}

/// Valid targets for a target kind, from `player`'s point of view.
pub(crate) fn valid_targets(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	kind: TargetKind,
) -> Vec<ObjectId> {
	arbiter_x_kernel::prof!("valid_targets");
	if !super::keeps() {
		return read_valid_targets(pool, state, player, kind);
	}
	super::KEPT_TARGETS
		.with(|kept| {
			kept.get_or(state.revision, (player, kind), || {
				std::rc::Rc::new(read_valid_targets(pool, state, player, kind))
			})
		})
		.to_vec()
}

fn read_valid_targets(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	kind: TargetKind,
) -> Vec<ObjectId> {
	let mut targets = candidates(pool, state, player, kind);
	// rule 355.9.b: "I can't be chosen by enemy spells and abilities." (An ability on the chain
	// is chosen by its source's id, not its source.)
	if !kind.spell() {
		targets
			.retain(|id| state.object(*id).controller == player || !unchoosable(pool, state, *id));
	}
	targets
}

/// Where a move effect may send `unit` (rule 355.4.a): its controller's base or a battlefield,
/// never where it is.
pub(crate) fn effect_destinations(
	pool: &CardPool,
	state: &GameState,
	unit: ObjectId,
	rule: MoveTo,
	player: PlayerId,
) -> Vec<Location> {
	let object = state.object(unit);
	std::iter::once(Location::Base(object.controller))
		.chain((0..state.battlefields.len()).map(|index| Location::Battlefield(index as u8)))
		.filter(|location| location.zone() != object.zone)
		.filter(|location| match (rule, location) {
			// "a battlefield you control".
			(MoveTo::YourBattlefield, Location::Battlefield(index)) => {
				state.battlefields[*index as usize].controller == Some(player)
			}
			// "a battlefield where you have units".
			(MoveTo::WithYourUnits, Location::Battlefield(_)) => units_at(pool, state, *location)
				.iter()
				.any(|other| state.object(*other).controller == player),
			// "to an open battlefield".
			(MoveTo::Open, Location::Battlefield(index)) => open_battlefield(pool, state, *index),
			// "where there's a unit with the same controller": the base too.
			(MoveTo::WithAllies, _) => units_at(pool, state, *location).iter().any(|other| {
				*other != unit && state.object(*other).controller == object.controller
			}),
			// rules: battlefield.enemy.
			(MoveTo::Enemy, Location::Battlefield(index)) => {
				enemy_battlefield(state, player, *index)
			}
			// rules: move.outmatched.
			(MoveTo::Outmatched, Location::Battlefield(index)) => {
				let enemies: u32 = units_at(pool, state, *location)
					.iter()
					.filter(|other| state.object(**other).controller != object.controller)
					.map(|other| might(pool, state, *other))
					.sum();
				enemy_battlefield(state, player, *index) && might(pool, state, unit) > enemies
			}
			// "to or from your base": from a battlefield only to the base.
			(MoveTo::ToOrFromBase, Location::Battlefield(_)) => {
				matches!(object.zone, Zone::Base(_))
			}
			(
				MoveTo::YourBattlefield
				| MoveTo::WithYourUnits
				| MoveTo::Open
				| MoveTo::Battlefield
				| MoveTo::Enemy
				| MoveTo::Outmatched,
				Location::Base(_),
			) => false,
			_ => true,
		})
		.collect()
}

/// An open battlefield: no player controls it and no unit is there.
/// rules: battlefield.enemy. A battlefield an opponent of `player` controls.
pub(crate) fn enemy_battlefield(state: &GameState, player: PlayerId, index: u8) -> bool {
	state.battlefields[index as usize]
		.controller
		.is_some_and(|controller| controller != player)
}

pub(super) fn open_battlefield(pool: &CardPool, state: &GameState, index: u8) -> bool {
	state.battlefields[index as usize].controller.is_none()
		&& units_at(pool, state, Location::Battlefield(index)).is_empty()
}

/// The combat going on, its Resolution Step included (rules: combat.resolution; rule
/// 468.7.a: attackers and defenders keep their designations until the combat ends): its
/// battlefield, attacker and defender.
pub(crate) fn combat_sides(state: &GameState) -> Option<(u8, PlayerId, PlayerId)> {
	let fought = state.showdown.as_ref().and_then(|showdown| {
		showdown
			.combat
			.as_ref()
			.map(|combat| (showdown.battlefield, combat.attacker, combat.defender))
	});
	fought.or_else(|| {
		state.combat_ending.as_ref().map(|ending| {
			(
				ending.rest.battlefield,
				ending.rest.attacker,
				ending.rest.defender,
			)
		})
	})
}

/// In combat (rule 740.2.c): at the battlefield where combat is ongoing.
pub(crate) fn in_combat(state: &GameState, id: ObjectId) -> bool {
	combat_sides(state)
		.is_some_and(|(battlefield, ..)| state.object(id).zone == Zone::Battlefield(battlefield))
}

/// Can't be chosen by enemy spells and abilities now (rules: prohibition; "unless I'm in
/// combat" is its condition).
pub(crate) fn unchoosable(pool: &CardPool, state: &GameState, id: ObjectId) -> bool {
	prohibited(
		pool,
		state,
		Act::BeChosen,
		state.object(id).controller,
		Some(id),
		battlefield_of(state, id),
	)
}

/// Keeps the `targets` that, with the earlier `chosen` ones, add up to at most `most` Might
/// ("any number of enemy Order units with total Might 5 or less") and, with `at_one`, stay at
/// one battlefield ("any number of units at a battlefield with total Might 4 or less"; rules:
/// target.total-might).
pub(super) fn total_might(
	pool: &CardPool,
	state: &GameState,
	most: u32,
	at_one: bool,
	chosen: &[Option<ObjectId>],
	targets: &mut Vec<ObjectId>,
) {
	let earlier: Vec<ObjectId> = chosen.iter().copied().flatten().collect();
	let spent: u32 = earlier.iter().map(|id| might(pool, state, *id)).sum();
	let place = earlier.first().map(|first| state.object(*first).zone);
	targets.retain(|id| {
		let zone = state.object(*id).zone;
		(!at_one
			|| (matches!(zone, Zone::Battlefield(_)) && place.is_none_or(|place| place == zone)))
			&& spent + might(pool, state, *id) <= most
	});
}

/// Whether the chain item of `spell` chooses `unit` and no other unit of `unit`'s
/// controller (rules: counter.chooses-only).
pub(super) fn chooses_only(
	pool: &CardPool,
	state: &GameState,
	spell: ObjectId,
	unit: ObjectId,
) -> bool {
	let owner = state.object(unit).controller;
	state
		.chain
		.iter()
		.rfind(|item| item.card == spell)
		.is_some_and(|item| {
			let chosen: Vec<ObjectId> = item
				.chosen()
				.flatten()
				.chain(item.repeat_targets())
				.collect();
			chosen.contains(&unit)
				&& chosen.iter().all(|other| {
					*other == unit || {
						let object = state.object(*other);
						!(object.zone.is_board()
							&& object.controller == owner
							&& is_unit(pool, state, *other))
					}
				})
		})
}

/// A chain item `what` may choose, for `player`: a spell, or for "spell or ability that
/// chooses a friendly unit or gear" also an ability, if one of its targets is `player`'s unit or
/// gear on the board.
pub(super) fn counterable(
	pool: &CardPool,
	state: &GameState,
	item: &ChainItem,
	what: Chooses,
	player: PlayerId,
) -> bool {
	match what {
		Chooses::Spell => item.ability.is_none(),
		Chooses::SpellOrAbilityOnFriendly => item
			.chosen()
			.flatten()
			.chain(item.repeat_targets())
			.any(|chosen| {
				let object = state.object(chosen);
				object.zone.is_board()
					&& object.controller == player
					&& pool
						.get(&object.card)
						.is_some_and(|card| Chooses::UnitOrGear.fits(card))
			}),
		_ => false,
	}
}

/// What `kind` names on the board, before "can't be chosen" is checked.
pub(super) fn candidates(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	kind: TargetKind,
) -> Vec<ObjectId> {
	arbiter_x_kernel::prof!("candidates");
	let Selector {
		what, whose, place, ..
	} = kind.selector();
	let fits = |id: &ObjectId| {
		pool.get(&state.object(*id).card)
			.is_some_and(|card| what.fits(card))
	};
	match place {
		// The card a dig chose and left on top of the player's Main Deck (the source is checked
		// by `targets_at`).
		// A card banished and kept by a source (rules: effect.banish-kept) too, in any player's
		// banishment.
		TargetPlace::Chosen => state
			.player(player)
			.main_deck
			.iter()
			.copied()
			.chain(
				state
					.players
					.iter()
					.flat_map(|other| other.banishment.iter().copied()),
			)
			.filter(|card| state.object(*card).chosen_by.is_some())
			.filter(fits)
			.collect(),
		// Cards in the player's own hand.
		TargetPlace::Hand => state
			.player(player)
			.hand
			.iter()
			.copied()
			.filter(fits)
			.collect(),
		// Cards in the player's own trash, or any trash ("a card from any trash").
		TargetPlace::Trash => state
			.players
			.iter()
			.flat_map(|other| other.trash.iter().copied())
			.filter(|card| whose.fits(state.object(*card).owner, player))
			.filter(fits)
			.collect(),
		// Spells on the chain (abilities too for "spell or ability", chosen by their source's
		// id): the spell being played is not there yet.
		TargetPlace::Chain => state
			.chain
			.iter()
			.filter(|item| counterable(pool, state, item, what, player))
			.filter(|item| whose.fits(item.controller, player))
			// "This can't be countered." (counters are the only effects that choose spells),
			// "Your spells and abilities can't be countered."
			.filter(|item| {
				!prohibited(
					pool,
					state,
					Act::BeCountered,
					item.controller,
					Some(item.card),
					None,
				)
			})
			.map(|item| item.card)
			.fold(Vec::new(), |mut ids, id| {
				if !ids.contains(&id) {
					ids.push(id);
				}
				ids
			}),
		// "a unit in your base" (friendly), "an enemy unit in a base".
		TargetPlace::Base => state
			.players
			.iter()
			.flat_map(|owner| owner.base.iter())
			.copied()
			.filter(|id| whose.fits(state.object(*id).controller, player) && fits(id))
			.filter(|id| matches!(place_of(state, *id), Zone::Base(_)))
			.collect(),
		// "Here" is limited to one battlefield by `targets_at`; "another" leaves out the source
		// there too.
		TargetPlace::Board
		| TargetPlace::Battlefield
		| TargetPlace::Here
		| TargetPlace::There
		| TargetPlace::Elsewhere
		| TargetPlace::Moved
		| TargetPlace::Everywhere
		| TargetPlace::Combat => {
			let objects = match what {
				Chooses::Unit => board_units(pool, state),
				Chooses::Gear => board_gear(pool, state),
				// "You may attach an Equipment with the same controller to it."
				Chooses::Equipment => board_gear(pool, state)
					.into_iter()
					.filter(|gear| {
						pool.get(&state.object(*gear).card)
							.is_some_and(CardDef::is_equipment)
					})
					.collect(),
				Chooses::UnitOrGear => board_objects(pool, state),
				// rules: target.rune.
				Chooses::Rune => board_runes(pool, state),
				Chooses::Permanent => {
					let mut objects = board_objects(pool, state);
					objects.extend(board_runes(pool, state));
					objects
				}
				Chooses::Something => {
					let mut objects = board_objects(pool, state);
					objects.extend(board_runes(pool, state));
					objects.extend(
						state
							.players
							.iter()
							.flat_map(|owner| owner.legend_zone.iter().copied()),
					);
					objects
				}
				// rules: target.legend-unit-gear.
				Chooses::LegendUnitOrGear => {
					let mut objects = board_objects(pool, state);
					objects.extend(
						state
							.players
							.iter()
							.flat_map(|owner| owner.legend_zone.iter().copied()),
					);
					objects
				}
				// "another friendly gear, unit, or [Hidden] card": the facedown cards too
				// (rules: keyword.hidden).
				Chooses::Card if place == TargetPlace::Board => {
					let mut objects = board_objects(pool, state);
					objects.extend(
						state
							.battlefields
							.iter()
							.flat_map(|battlefield| battlefield.facedown.iter().copied()),
					);
					objects
				}
				// The source and "it" are never chosen (see `Effect::target`).
				Chooses::Spell
				| Chooses::Card
				| Chooses::SpellOrAbilityOnFriendly
				| Chooses::Source
				| Chooses::Earlier
				| Chooses::First => Vec::new(),
			};
			objects
				.into_iter()
				.filter(|id| {
					let object = state.object(*id);
					whose.fits(object.controller, player)
						&& match place {
							// "Here" is one battlefield or one base (`targets_at`).
							TargetPlace::Board | TargetPlace::Elsewhere | TargetPlace::Here => true,
							TargetPlace::Combat => in_combat(state, *id),
							_ => matches!(place_of(state, *id), Zone::Battlefield(_)),
						}
				})
				.collect()
		}
	}
}

/// True if a unit passes an effect's filter ("with 3 Might or less", "a Chaos unit").
pub(crate) fn passes(
	pool: &CardPool,
	state: &GameState,
	filter: TargetFilter,
	id: ObjectId,
) -> bool {
	let card = pool.get(&state.object(id).card);
	// Costs: the printed ones, or the copied ones (rule 206).
	let priced = cost_card(pool, state, id);
	let energy = priced.map_or(0, |card| card.energy_cost);
	let power = priced.map_or(0, |card| card.power_cost);
	filter
		.max_might
		.is_none_or(|most| might(pool, state, id) <= most)
		&& filter
			.domain
			.is_none_or(|domain| card.is_some_and(|card| card.domains.contains(&domain)))
		&& filter.max_energy.is_none_or(|most| energy <= most)
		&& filter.min_energy.is_none_or(|least| energy >= least)
		&& filter
			.not_type
			.is_none_or(|kind| card.is_some_and(|card| !card.is(kind)))
		&& filter.max_power.is_none_or(|most| power <= most)
		&& filter.min_power.is_none_or(|least| power >= least)
		&& (!filter.damaged || state.object(id).damage > 0)
		&& filter
			.threatened_by
			.is_none_or(|domain| threatened(pool, state, id, domain))
		&& (!filter.token || card.is_some_and(|card| card.token))
		&& (!filter.non_token || card.is_some_and(|card| !card.token))
		&& (!filter.attacking || attacking(state, id))
		&& (!filter.moved || state.object(id).moves > 0)
		&& (!filter.in_showdown
			|| state.showdown.as_ref().is_some_and(|showdown| {
				state.object(id).zone == Zone::Battlefield(showdown.battlefield)
			}))
		&& (!filter.in_combat || in_combat(state, id))
		&& (!filter.champion || card.is_some_and(|card| card.champion))
		// rules: filter.keyword. The keywords it has now, given ones included.
		&& filter.keyword.is_none_or(|keyword| {
			effective_card(pool, state, id).is_some_and(|card| card.has_keyword(keyword))
		})
		&& filter.lacks.is_none_or(|keyword| {
			effective_card(pool, state, id).is_some_and(|card| !card.has_keyword(keyword))
		})
		&& filter
			.min_might
			.is_none_or(|least| might(pool, state, id) >= least)
		&& filter
			.exhausted
			.is_none_or(|exhausted| state.object(id).exhausted == exhausted)
		&& (!filter.stunned || state.object(id).stunned)
		&& (!filter.buffed || state.object(id).buffed)
		&& (!filter.empowered || state.object(id).empowered)
		&& (!filter.equipped || !equipment_of(state, id).is_empty())
		&& filter
			.attached
			.is_none_or(|attached| state.object(id).attached_to.is_some() == attached)
		&& filter.tag.is_none_or(|tag| {
			granted_tag(pool, state, id, tag.as_str())
				|| card.is_some_and(|card| {
					card.tags
						.iter()
						.any(|own| own.eq_ignore_ascii_case(tag.as_str()))
				})
		})
		&& filter.not_tag.is_none_or(|tag| {
			card.is_none_or(|card| {
				!card
					.tags
					.iter()
					.any(|own| own.eq_ignore_ascii_case(tag.as_str()))
			})
		})
		&& (!filter.pet
			|| card.is_some_and(|card| {
				card.tags.iter().any(|own| {
					Count::PET_TAGS
						.iter()
						.any(|pet| own.eq_ignore_ascii_case(pet))
				})
			}))
		&& (!filter.units_at_battlefield
			|| card.is_none_or(|card| card.card_type != CardType::Unit)
			|| matches!(state.object(id).zone, Zone::Battlefield(_)))
		&& filter.min_units_there.is_none_or(|least| {
			let at = state.object(id).zone;
			board_units(pool, state)
				.into_iter()
				.filter(|unit| state.object(*unit).zone == at)
				.count()
				>= least as usize
		})
}

/// An attacker in the current combat.
pub(super) fn attacking(state: &GameState, id: ObjectId) -> bool {
	in_combat(state, id)
		&& combat_sides(state)
			.is_some_and(|(_, attacker, _)| state.object(id).controller == attacker)
}

/// "in combat with an enemy Fury unit or … being chosen by an enemy Fury spell": an enemy unit
/// of that domain fights it, or an enemy spell of that domain on the chain chose it.
pub(super) fn threatened(
	pool: &CardPool,
	state: &GameState,
	unit: ObjectId,
	domain: Domain,
) -> bool {
	let controller = state.object(unit).controller;
	let enemy_of = |object: ObjectId, kind: CardType| {
		state.object(object).controller != controller
			&& pool
				.get(&state.object(object).card)
				.is_some_and(|card| card.is(kind) && card.domains.contains(&domain))
	};
	let fought = in_combat(state, unit)
		&& board_units(pool, state).into_iter().any(|other| {
			state.object(other).zone == state.object(unit).zone
				&& in_combat(state, other)
				&& enemy_of(other, CardType::Unit)
		});
	fought
		|| state.chain.iter().any(|item| {
			item.ability.is_none()
				&& item.chosen().any(|chosen| chosen == Some(unit))
				&& enemy_of(item.card, CardType::Spell)
		})
}

/// The targets an effect may choose among `targets` (its filter, if it has one).
pub(crate) fn narrowed(
	pool: &CardPool,
	state: &GameState,
	effect: &Effect,
	source: ObjectId,
	mut targets: Vec<ObjectId>,
) -> Vec<ObjectId> {
	if let Some(filter) = effect.filter() {
		targets.retain(|id| passes(pool, state, filter, *id));
		retain_from(pool, state, filter, source, &mut targets);
	}
	targets
}

/// The parts of a filter read from the ability's source: "a unit with the named tag" (rules:
/// play.name-tag), "a gear with Energy cost no more than my Might".
pub(super) fn retain_from(
	pool: &CardPool,
	state: &GameState,
	filter: TargetFilter,
	source: ObjectId,
	targets: &mut Vec<ObjectId>,
) {
	// rules: filter.less-might.
	if filter.less_might_than_me {
		let mine = might(pool, state, source);
		targets.retain(|id| might(pool, state, *id) < mine);
	}
	if filter.named_tag {
		let named = state.object(source).named_tag.as_deref();
		targets.retain(|id| {
			named.is_some_and(|named| {
				pool.get(&state.object(*id).card)
					.is_some_and(|card| card.tags.iter().any(|tag| tag.eq_ignore_ascii_case(named)))
			})
		});
	}
	// rules: filter.below-points.
	if filter.below_points {
		let points = state.player(state.object(source).controller).points;
		targets
			.retain(|id| cost_card(pool, state, *id).is_some_and(|card| card.energy_cost < points));
	}
	if filter.max_energy_my_might {
		let most = might(pool, state, source);
		targets
			.retain(|id| cost_card(pool, state, *id).is_some_and(|card| card.energy_cost <= most));
	}
}

/// Valid targets of an ability of `source`, limited to battlefield `here` (a "here" ability, or
/// a card played from facedown there). "Here" with no battlefield (the source is in a base) has
/// no targets; "another" is never the source.
/// Where an object is: an attached card is where the unit it is attached to is (rule 719.3).
pub(crate) fn place_of(state: &GameState, id: ObjectId) -> Zone {
	let object = state.object(id);
	match object.attached_to {
		Some(unit) if object.zone.is_board() => state.object(unit).zone,
		_ => object.zone,
	}
}

/// Leaves out the units already where the move would bring them: "here" (the battlefield
/// `here`) or their base (rule 355.4.a).
pub(super) fn leave_out_arrived(
	state: &GameState,
	to: MoveTo,
	here: Option<u8>,
	targets: &mut Vec<ObjectId>,
) {
	targets.retain(|id| {
		let place = place_of(state, *id);
		match to {
			MoveTo::Here => here.is_none_or(|here| place != Zone::Battlefield(here)),
			MoveTo::Base => place != Zone::Base(state.object(*id).controller),
			_ => true,
		}
	});
}

/// The battlefield a trigger's "here" is: the one it triggered at, its source's, or for a legend
/// ("When you play a gear with [Deploy], … move a friendly unit to that battlefield") the one the
/// card played goes to (still on the chain) or is at (rules: trigger.legend-there).
pub(super) fn trigger_battlefield(state: &GameState, trigger: &PendingTrigger) -> Option<u8> {
	trigger
		.here
		.or_else(|| battlefield_of(state, trigger.source))
		.or_else(|| legend_there(state, trigger))
}

/// "That battlefield" of a legend's trigger that moves a unit there.
pub(super) fn legend_there(state: &GameState, trigger: &PendingTrigger) -> Option<u8> {
	if !matches!(state.object(trigger.source).zone, Zone::LegendZone(_))
		|| !trigger.effect.moves_here()
	{
		return None;
	}
	let it = trigger.it?;
	state
		.chain
		.iter()
		.find(|item| item.card == it && item.ability.is_none())
		.and_then(|item| match item.to {
			Some(Location::Battlefield(index)) => Some(index),
			_ => None,
		})
		.or_else(|| battlefield_of(state, it))
}

pub(crate) fn targets_at(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	kind: TargetKind,
	here: Option<u8>,
	source: ObjectId,
) -> Vec<ObjectId> {
	if kind.here() && here.is_none() {
		// rules: target.here-base. "Here" on a permanent in a base is that base.
		let at = state.object(source).zone;
		if kind.place != TargetPlace::Here || !matches!(at, Zone::Base(_)) {
			return Vec::new();
		}
		let mut targets = valid_targets(pool, state, player, kind);
		targets.retain(|id| place_of(state, *id) == at && !(kind.other() && *id == source));
		return targets;
	}
	let mut targets = valid_targets(pool, state, player, kind);
	if kind.place == TargetPlace::Elsewhere {
		// "at a different location": the card says where, over Hidden's "here" (rule 002).
		let at = state.object(source).zone;
		targets.retain(|id| place_of(state, *id) != at);
	} else if kind.place == TargetPlace::Moved {
		targets.retain(|id| moved_place(state, source, state.object(*id).zone));
	} else if kind.place == TargetPlace::Chosen {
		// rules: effect.dig-keep. Only the card this source chose; a spell's dig chose one for
		// each player ("each player plays those cards"): each their own.
		let spell = pool
			.get(&state.object(source).card)
			.is_some_and(|card| card.card_type == CardType::Spell);
		targets.retain(|id| {
			state.object(*id).chosen_by == Some(source)
				&& (!spell || state.object(*id).owner == player)
		});
	} else if let Some(index) = here {
		targets.retain(|id| {
			kind.spell()
				|| kind.trash()
				|| kind.place == TargetPlace::Hand
				// "Choose a friendly unit in your base" beside a chosen battlefield.
				|| kind.place == TargetPlace::Base
				|| place_of(state, *id) == Zone::Battlefield(index)
		});
	}
	if kind.other() {
		targets.retain(|id| *id != source);
	}
	targets
}

/// "a battlefield I moved to or from": the battlefield `source` is at or the one it left last.
pub(super) fn moved_place(state: &GameState, source: ObjectId, zone: Zone) -> bool {
	let object = state.object(source);
	matches!(zone, Zone::Battlefield(_)) && (zone == object.zone || Some(zone) == object.left_from)
}
