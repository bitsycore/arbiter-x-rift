//! Queries, conditions (`holds`) and the players and battlefields they read.

use super::*;

/// Whether object `id` on the board matches a query, for `player`'s card `source` ("here" =
/// battlefield `here`). Tags, keywords, token and champion are printed ones (an aura changes the
/// others).
pub(crate) fn in_query(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	here: Option<u8>,
	query: &Query,
	id: ObjectId,
) -> bool {
	arbiter_x_kernel::prof!("in_query");
	let object = state.object(id);
	let Some(card) = pool.get(&object.card) else {
		return false;
	};
	let what = match query.what {
		Chooses::Source => id == source,
		Chooses::Earlier | Chooses::First => false,
		what => what.fits(card),
	};
	let zone = place_of(state, id);
	let place = match query.place {
		TargetPlace::Board => zone.is_board(),
		TargetPlace::Base => matches!(zone, Zone::Base(_)),
		TargetPlace::Battlefield => matches!(zone, Zone::Battlefield(_)),
		// rules: target.here-base. "Here" on a permanent in a base is that base.
		TargetPlace::Here | TargetPlace::There => match here {
			Some(index) => zone == Zone::Battlefield(index),
			None => {
				query.place == TargetPlace::Here
					&& matches!(zone, Zone::Base(_))
					&& zone == state.object(source).zone
			}
		},
		TargetPlace::Elsewhere => zone.is_board() && zone != state.object(source).zone,
		TargetPlace::Combat => in_combat(state, id),
		TargetPlace::Moved => moved_place(state, source, zone),
		// rules: aura.hand. "Your gear with [Deploy] have [Action]": cards in a hand (counts and
		// groups only look at the board).
		TargetPlace::Hand => matches!(zone, Zone::Hand(_)),
		TargetPlace::Everywhere => true,
		TargetPlace::Chain | TargetPlace::Trash | TargetPlace::Chosen => false,
	};
	what && place
		&& query.whose.fits(object.controller, player)
		&& !(query.other && id == source)
		&& (query.tags.is_empty()
			|| query
				.tags
				.iter()
				.any(|tag| card.tags.contains(tag) || granted_tag(pool, state, id, tag)))
		&& passes(pool, state, query.filter, id)
}

/// The units and gear on the board matching a query, for `player`'s card `source` ("here" =
/// `here`): a group's members, what a count counts.
pub(crate) fn query_members(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	here: Option<u8>,
	query: &Query,
) -> Vec<ObjectId> {
	board_objects(pool, state)
		.into_iter()
		.filter(|id| in_query(pool, state, player, source, here, query, *id))
		.collect()
}

/// Whether a condition holds for `controller` (rules 135.2.b.5, 383.2.a.1).
pub(crate) fn holds(
	pool: &CardPool,
	state: &GameState,
	controller: PlayerId,
	facts: Facts,
	condition: &Condition,
) -> bool {
	arbiter_x_kernel::prof!("holds");
	condition.eval(&mut |check| check_holds(pool, state, controller, facts, check))
}

/// Whether one check of a condition holds for `controller`.
pub(super) fn check_holds(
	pool: &CardPool,
	state: &GameState,
	controller: PlayerId,
	facts: Facts,
	condition: &Check,
) -> bool {
	let Facts {
		source,
		it,
		from_hand,
		paid,
		shown,
	} = facts;
	let named = condition.subject().and_then(|who| match who {
		Subject::Me => Some(source),
		Subject::It => it,
	});
	let subject = named.filter(|unit| state.object(*unit).zone.is_board());
	// No other friendly unit at its location (rule 740.2.a: "alone").
	let alone = |unit: ObjectId| {
		let object = state.object(unit);
		object.zone.location().is_some_and(|location| {
			units_of_at(pool, state, object.controller, location)
				.iter()
				.all(|other| *other == unit)
		})
	};
	match condition {
		Check::PlayedFromHand => from_hand,
		Check::PaidAdditional => paid,
		Check::ShowedOff => shown,
		Check::Alone { .. } => subject.is_some_and(alone),
		// rules: combat.one-on-one. In the combat, alone on its side, against one unit.
		Check::OneOnOne { .. } => subject.is_some_and(|unit| {
			alone(unit)
				&& in_combat(state, unit)
				&& state.object(unit).zone.location().is_some_and(|location| {
					units_at(pool, state, location)
						.iter()
						.filter(|other| {
							state.object(**other).controller != state.object(unit).controller
						})
						.count()
						== 1
				})
		}),
		Check::Kind { what, .. } => subject
			.and_then(|id| pool.get(&state.object(id).card))
			.is_some_and(|card| what.fits(card)),
		// "if it had 3 Might or less": a unit that just left the board too, as it was.
		Check::Passes { filter, .. } => named.is_some_and(|id| passes(pool, state, *filter, id)),
		// rule 708: Mighty while its Might is 5 or more.
		Check::Mighty { .. } => subject.is_some_and(|unit| might(pool, state, unit) >= 5),
		// rules: condition.mightiest.
		Check::Mightiest { .. } => subject.is_some_and(|unit| {
			let mine = might(pool, state, unit);
			board_units(pool, state)
				.into_iter()
				.all(|other| other == unit || might(pool, state, other) < mine)
		}),
		// rules: condition.might.
		Check::Might { bounds, .. } => {
			subject.is_some_and(|unit| bounds.contains(might(pool, state, unit)))
		}
		Check::Empowered { .. } => subject.is_some_and(|unit| state.object(unit).empowered),
		// "here" is the source's battlefield, else the battlefield of "it" (a legend's conquest).
		Check::Count { count, bounds } => {
			let here = battlefield_of(state, source)
				.or_else(|| facts.it.and_then(|it| battlefield_of(state, it)));
			bounds.contains(counted_at(pool, state, controller, source, here, count))
		}
		Check::Legion => state
			.player(controller)
			.this_turn
			.played
			.iter()
			// rule 812.1.c: another card; a token is not one.
			.any(|played| {
				*played != source
					&& !pool
						.get(&state.object(*played).card)
						.is_some_and(|card| card.token)
			}),
		Check::Level { xp } => state.player(controller).xp >= *xp,
		// Counts of objects on the board.
		Check::StunnedEnemyHere
		| Check::ReadyEnemyHere
		| Check::EnemyAloneHere
		| Check::NoOtherUnits => condition.as_count().is_some_and(|(query, bounds)| {
			let here = battlefield_of(state, source);
			let found = query_members(pool, state, controller, source, here, &query);
			bounds.contains(found.len() as u32)
		}),
		Check::Tag { tag } => board_objects(pool, state)
			.into_iter()
			.filter(|id| state.object(*id).controller == controller)
			.any(|id| {
				effective_card(pool, state, id)
					.is_some_and(|card| card.tags.iter().any(|own| own.eq_ignore_ascii_case(tag)))
			}),
		Check::OtherMight { min } => {
			board_units(pool, state)
				.into_iter()
				.filter(|unit| *unit != source && state.object(*unit).controller == controller)
				.map(|unit| might(pool, state, unit))
				.sum::<u32>()
				>= *min
		}
		Check::PlayedFromFacedown => state.object(facts.source).from_facedown,
		Check::Facedown => state.objects.iter().any(|object| {
			matches!(object.zone, Zone::Facedown(_)) && object.controller == controller
		}),
		Check::OpponentControlsBattlefield => state.battlefields.iter().any(|battlefield| {
			battlefield
				.controller
				.is_some_and(|owner| owner != controller)
		}),
		Check::OpponentNearVictory { within } => state
			.players
			.iter()
			.any(|player| player.id != controller && player.points + within >= state.victory_score),
		Check::NotNearVictory { within } => {
			state.player(controller).points + within < state.victory_score
		}
		Check::NotYourTurn => state.turn.player != controller,
		// rules: count.spent. The card a watcher saw, else the source.
		Check::Spent { min } => state.object(it.unwrap_or(source)).spent >= *min,
		// The battlefield itself, or a gear there ("if you control this battlefield").
		Check::ControlsThisBattlefield => {
			let at = battlefield_of(state, source);
			state
				.battlefields
				.iter()
				.enumerate()
				.any(|(index, battlefield)| {
					(battlefield.object == source || at == Some(index as u8))
						&& battlefield.controller == Some(controller)
				})
		}
		Check::PlayedToBattlefield => state.player(controller).this_turn.played_to_battlefield,
		Check::AttachedThisTurn => state.object(source).attached_turn == Some(state.turn.number),
		Check::FirstTurn => state.player(controller).turns_taken <= 1,
		Check::BeginningPhase => {
			state.turn.player == controller && state.turn.phase == crate::state::Phase::Beginning
		}
		Check::PlayedThisTurn {
			what,
			non_token,
			opponent,
			min,
		} => state
			.players
			.iter()
			.filter(|player| (player.id == controller) != *opponent)
			.any(|player| {
				player
					.this_turn
					.played
					.iter()
					.filter(|card| {
						pool.get(&state.object(**card).card)
							.is_some_and(|card| what.fits(card) && !(*non_token && card.token))
					})
					.count()
					>= (*min).max(1) as usize
			}),
		Check::Discarded => state.player(controller).this_turn.discarded > 0,
		// rules: condition.fewer-runes.
		Check::FewerRunes => {
			let runes = |player: PlayerId| {
				state
					.objects
					.iter()
					.filter(|object| object.zone.is_board() && object.controller == player)
					.filter(|object| {
						pool.get(&object.card)
							.is_some_and(|card| card.card_type == CardType::Rune)
					})
					.count()
			};
			let mine = runes(controller);
			state
				.players
				.iter()
				.any(|player| player.id != controller && runes(player.id) > mine)
		}
		Check::DiscardedType { card_type } => state
			.player(controller)
			.this_turn
			.last_discarded
			.and_then(|card| pool.get(&state.object(card).card))
			.is_some_and(|def| def.is(*card_type)),
		Check::DiedThisTurn {
			beginning: true, ..
		} => state.player(controller).this_turn.died_in_beginning,
		Check::DiedThisTurn {
			friendly,
			enemy,
			gear,
			..
		} => state.players.iter().any(|other| {
			let mine = other.id == controller;
			let counted =
				other.this_turn.units_died + if *gear { other.this_turn.gear_died } else { 0 };
			counted > 0 && (mine && *friendly || !mine && *enemy)
		}),
		// Printed tags: an aura condition never reads granted ones (an aura changes them).
		Check::AnotherTag { tag } => board_objects(pool, state)
			.into_iter()
			.filter(|id| *id != source && state.object(*id).controller == controller)
			.any(|id| {
				pool.get(&state.object(id).card)
					.is_some_and(|card| card.tags.iter().any(|own| own.eq_ignore_ascii_case(tag)))
			}),
		Check::InCombat { .. } => subject.is_some_and(|unit| in_combat(state, unit)),
		Check::Defending { .. } => subject.is_some_and(|unit| {
			in_combat(state, unit)
				&& combat_sides(state)
					.is_some_and(|(_, _, defender)| state.object(unit).controller == defender)
		}),
		Check::Buffed { .. } => subject.is_some_and(|unit| state.object(unit).buffed),
		Check::Stunned { .. } => subject.is_some_and(|unit| state.object(unit).stunned),
		Check::Damaged { .. } => subject.is_some_and(|unit| state.object(unit).damaged),
		// Off the board too: "If it was an enemy unit" reads a unit that just died.
		Check::Enemy { who } => match who {
			Subject::Me => Some(source),
			Subject::It => it,
		}
		.is_some_and(|unit| state.object(unit).controller != controller),
		Check::Conquered { .. } => subject.is_some_and(|unit| state.object(unit).conquered),
		// rules: condition.left-battlefield.
		Check::EnemyAloneThere { .. } => subject.is_some_and(|unit| {
			let Some(Zone::Battlefield(index)) = state.object(unit).left_from else {
				return false;
			};
			units_at(pool, state, Location::Battlefield(index))
				.iter()
				.filter(|other| state.object(**other).controller != controller)
				.count()
				== 1
		}),
		Check::LeftMyPlace { .. } => subject.is_some_and(|unit| {
			unit != source && state.object(unit).left_from == Some(state.object(source).zone)
		}),
		Check::LeftBattlefield { .. } => subject
			.is_some_and(|unit| matches!(state.object(unit).left_from, Some(Zone::Battlefield(_)))),
		Check::Moves {
			times, at_least, ..
		} => subject.is_some_and(|unit| {
			let moves = state.object(unit).moves;
			moves == *times || (*at_least && moves > *times)
		}),
		// rules: pair. It and exactly one other unit of its controller at its battlefield.
		Check::Paired { .. } => subject.is_some_and(|unit| {
			let object = state.object(unit);
			matches!(object.zone, Zone::Battlefield(_))
				&& object.zone.location().is_some_and(|location| {
					units_at(pool, state, location)
						.iter()
						.filter(|other| state.object(**other).controller == object.controller)
						.count()
						== 2
				})
		}),
		Check::PairedBattlefield => {
			state
				.battlefields
				.iter()
				.enumerate()
				.any(|(index, battlefield)| {
					battlefield.controller == Some(controller)
						&& units_at(pool, state, Location::Battlefield(index as u8)).len() == 2
				})
		}
		// rules: condition.dug.
		Check::Dug { tags } => state.dug.is_some_and(|card| {
			pool.get(&state.object(card).card).is_some_and(|card| {
				tags.is_empty()
					|| tags
						.iter()
						.any(|tag| card.tags.iter().any(|have| have.eq_ignore_ascii_case(tag)))
			})
		}),
		Check::TopOfDeck { what } => state
			.player(controller)
			.main_deck
			.first()
			.and_then(|card| pool.get(&state.object(*card).card))
			.is_some_and(|card| what.fits(card)),
		Check::AtBattlefield { controlled, .. } => subject.is_some_and(|unit| {
			battlefield_of(state, unit).is_some_and(|index| {
				!controlled || state.battlefields[index as usize].controller == Some(controller)
			})
		}),
		// rules: condition.showdown-here.
		Check::ShowdownHere => state
			.showdown
			.as_ref()
			.is_some_and(|showdown| battlefield_of(state, source) == Some(showdown.battlefield)),
		Check::FacedownHere => battlefield_of(state, source).is_some_and(|index| {
			state.objects.iter().any(|object| {
				object.zone == Zone::Facedown(index) && object.controller == controller
			})
		}),
	}
}

/// The object a card became after moving zones (a move makes a new object): the end of its
/// chain of moves (`GameObject.moved_to`), if still somewhere; itself if it hasn't moved.
pub(super) fn became(state: &GameState, id: ObjectId) -> ObjectId {
	let mut current = id;
	while let Some(next) = state.object(current).moved_to {
		current = next;
	}
	if state.object(current).zone == Zone::Gone {
		id
	} else {
		current
	}
}

/// The players `player` may choose for a "choose an opponent / a player" (rules:
/// effect.chosen-player): those of `side`, still in the game, in turn order.
pub(crate) fn choosable_players(state: &GameState, player: PlayerId, side: Side) -> Vec<PlayerId> {
	state
		.active_players()
		.filter(|other| side.fits(*other, player))
		.collect()
}

/// The battlefield an object is at, if any.
pub(super) fn battlefield_of(state: &GameState, id: ObjectId) -> Option<u8> {
	arbiter_x_kernel::prof!("battlefield_of");
	match state.object(id).zone {
		Zone::Battlefield(index) => Some(index),
		_ => None,
	}
}

/// What a "for each …" counts for `player`.
pub(crate) fn counted(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	count: &Count,
) -> u32 {
	arbiter_x_kernel::prof!("counted");
	counted_at(
		pool,
		state,
		player,
		source,
		battlefield_of(state, source),
		count,
	)
}

/// `counted`, with "here" given.
pub(crate) fn counted_at(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	here: Option<u8>,
	count: &Count,
) -> u32 {
	if let Some(query) = count.query() {
		let members = query_members(pool, state, player, source, here, &query).len();
		// rules: condition.control. "Something you control": a legend is one too.
		let legends = if query.what == Chooses::Permanent && query.place == TargetPlace::Board {
			state
				.players
				.iter()
				.flat_map(|seat| seat.legend_zone.iter().copied())
				.filter(|id| {
					query.whose.fits(state.object(*id).controller, player)
						&& !(query.other && *id == source)
						&& passes(pool, state, query.filter, *id)
				})
				.count()
		} else {
			0
		};
		return (members + legends) as u32;
	}
	(match count {
		Count::CardsInTrash => state.player(player).trash.len(),
		// A token is not a card (rule 185).
		Count::CardsPlayed => state
			.player(player)
			.this_turn
			.played
			.iter()
			.filter(|played| {
				!pool
					.get(&state.object(**played).card)
					.is_some_and(|card| card.token)
			})
			.count(),
		Count::ChoseEnemies => state.player(player).this_turn.chose_enemies as usize,
		Count::ChoseEnemyUnits => state.player(player).this_turn.chose_enemy_units.0 as usize,
		Count::SpellSpent => state.player(player).this_turn.spell_spent as usize,
		// rules: count.pet-tags.
		Count::PetTags => {
			let units: Vec<(ObjectId, &CardDef)> = board_units(pool, state)
				.into_iter()
				.filter(|unit| state.object(*unit).controller == player)
				.filter_map(|unit| Some((unit, pool.get(&state.object(unit).card)?)))
				.collect();
			Count::PET_TAGS
				.iter()
				.filter(|tag| {
					units.iter().any(|(unit, card)| {
						card.tags.iter().any(|have| have.eq_ignore_ascii_case(tag))
							|| granted_tag(pool, state, *unit, tag)
					})
				})
				.count()
		}
		Count::Runes => state
			.objects
			.iter()
			.filter(|object| object.zone.is_board() && object.controller == player)
			.filter(|object| {
				pool.get(&object.card)
					.is_some_and(|card| card.card_type == CardType::Rune)
			})
			.count(),
		Count::Points => state.player(player).points as usize,
		Count::CardsInHand => state.player(player).hand.len(),
		Count::RunesInDeck => state.player(player).rune_deck.len(),
		Count::OpenBattlefields => (0..state.battlefields.len())
			.filter(|index| open_battlefield(pool, state, *index as u8))
			.count(),
		Count::ExcessDamage => state.player(player).this_turn.excess_damage as usize,
		// rules: count.conquered, count.hold-points.
		Count::Conquered => state.player(player).this_turn.conquered as usize,
		Count::HoldPoints => state.player(player).this_turn.hold_points as usize,
		// rules: count.power-spent, count.xp-gained.
		Count::PowerSpent => state.player(player).this_turn.power_spent as usize,
		Count::XpGained => state.player(player).this_turn.xp_gained as usize,
		// rules: count.my-equipment.
		Count::MyEquipment => state
			.objects
			.iter()
			.filter(|gear| gear.attached_to == Some(source) && gear.zone.is_board())
			.count(),
		// What an effect noted for its controller this turn.
		Count::Paid => state.player(player).this_turn.noted.paid as usize,
		Count::Revealed => state.player(player).this_turn.noted.revealed as usize,
		Count::BurnedMight => state.player(player).this_turn.noted.burned_might as usize,
		Count::ReturnedMight => state.player(player).this_turn.noted.returned_might as usize,
		Count::Killed => state.player(player).this_turn.noted.killed as usize,
		// rules: effect.spell-hits.
		Count::SpellHits => {
			let card = &state.object(source).card;
			state
				.spell_hits
				.iter()
				.find(|(other, _)| other == card)
				.map_or(0, |(_, times)| *times as usize)
		}
		// rules: cost.action. The object the last cost action of this player acted on.
		// Read as the card is paid for (`play_cost`).
		Count::CostCount => 0,
		Count::CostEnergy | Count::CostPower => {
			let card = state.player(player).this_turn.cost_card.as_ref();
			card.and_then(|card| pool.get(card))
				.map_or(0, |card| match count {
					Count::CostEnergy => card.energy_cost as usize,
					_ => card.power_cost as usize,
				})
		}
		// rules: count.same-name.
		Count::SameNameHere => {
			let name = pool.get(&state.object(source).card).map(|card| &card.name);
			let zone = state.object(source).zone;
			board_units(pool, state)
				.into_iter()
				.filter(|unit| *unit != source)
				.filter(|unit| {
					let object = state.object(*unit);
					object.controller == player
						&& object.zone == zone
						&& pool.get(&object.card).map(|card| &card.name) == name
				})
				.count()
		}
		Count::HighestMight => board_units(pool, state)
			.into_iter()
			.filter(|unit| state.object(*unit).controller == player)
			.map(|unit| might(pool, state, unit) as usize)
			.max()
			.unwrap_or(0),
		Count::TimesEmpowered => {
			let object = state.object(source);
			usize::from(object.empowered) + object.empowered_more as usize
		}
		Count::NamedInTrash => {
			let name = pool.get(&state.object(source).card).map(|card| &card.name);
			state
				.player(player)
				.trash
				.iter()
				.filter(|card| pool.get(&state.object(**card).card).map(|card| &card.name) == name)
				.count()
		}
		Count::Battlefields => state
			.battlefields
			.iter()
			.filter(|battlefield| battlefield.controller == Some(player))
			.count(),
		Count::OtherBattlefields => state
			.battlefields
			.iter()
			.filter(|battlefield| {
				battlefield.controller == Some(player) && battlefield.object != source
			})
			.count(),
		// Counts of objects are read above.
		Count::Objects(_)
		| Count::Units
		| Count::ExhaustedUnits
		| Count::OtherExhaustedUnits
		| Count::MightyUnits
		| Count::TokenUnits
		| Count::Gear
		| Count::OtherGear
		| Count::OtherUnitsInBase
		| Count::OtherUnitsHere
		| Count::MightyUnitsHere => 0,
	}) as u32
}
