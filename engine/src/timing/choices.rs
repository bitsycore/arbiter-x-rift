//! Legal choices: trigger and activation targets, recycling, abilities, `timing_choices`.

use super::*;

/// Legal targets of a triggered ability: at its battlefield if limited, and only those whose
/// Deflect cost its controller can pay (rules: keyword.deflect).
///
/// A trigger with several targets asks them in turn (`PendingTrigger::targets` holds the answers
/// so far): the answers to its next slot, `None` if that one may be left out. A later target is
/// never an earlier one again unless it may be the same; "up to N" closes once one is left out.
pub(crate) fn trigger_targets(
	pool: &CardPool,
	state: &GameState,
	trigger: &PendingTrigger,
) -> Vec<Option<ObjectId>> {
	let player = trigger.controller;
	let mut targets = next_targets(
		pool,
		state,
		player,
		trigger.source,
		&trigger.effect,
		&trigger.targets,
		|_| trigger.here,
		trigger_battlefield(state, trigger),
		|targets| {
			let power = deflect_power(pool, state, player, targets.iter().copied());
			power.is_empty() || affordable(pool, state, player, &(0, power, Vec::new()))
		},
	);
	// "they may move another unit they control here": for a battlefield, "another" is not
	// the unit it triggered for.
	if card_type(pool, state, trigger.source) == Some(CardType::Battlefield)
		&& trigger
			.effect
			.slots()
			.get(trigger.targets.len())
			.is_some_and(|slot| slot.kind.other)
		&& let Some(it) = trigger.it
	{
		targets.retain(|target| *target != Some(it));
	}
	// "As this is attached to a unit, choose another friendly unit": not the equipped one.
	if matches!(trigger.effect, Effect::BecomeCopy { attached: true, .. })
		&& let Some(bearer) = state.object(trigger.source).attached_to
	{
		targets.retain(|target| *target != Some(bearer));
	}
	// A "you may" ability was declined or not already.
	if !trigger.optional
		&& !targets.is_empty()
		&& !targets.contains(&None)
		&& trigger
			.effect
			.slots()
			.get(trigger.targets.len())
			.is_some_and(|slot| private(slot.kind))
	{
		targets.push(None);
	}
	targets
}

/// An action on a card of a hand that names a kind of card may always be declined: the hand is
/// private (rule 128.6).
fn private(kind: TargetKind) -> bool {
	kind.place == TargetPlace::Hand && kind.what != Chooses::Card
}

/// Whether what an instruction chooses as it resolves is in a private hand (see `private`).
pub(super) fn from_private_hand(effect: &Effect) -> bool {
	effect
		.slots()
		.first()
		.is_some_and(|slot| private(slot.kind))
}

/// The units the next point of split damage may go to (rules: damage.split): the targets
/// chosen as it was played that are still legal (rule 355.14), each given 1 at least, so
/// only those with none once no more is left than they are.
pub(super) fn split_candidates(
	pool: &CardPool,
	state: &GameState,
	item: &ChainItem,
	effect: &Effect,
	left: u32,
	split: &[ObjectId],
) -> Vec<ObjectId> {
	let Effect::Split { from, target, .. } = effect else {
		return Vec::new();
	};
	// "Enemy units here": at the source's battlefield (a trigger has no `here` of its own).
	let here = item.here.or_else(|| battlefield_of(state, item.card));
	let legal = targets_at(pool, state, item.controller, *target, here, item.card);
	let mut chosen: Vec<ObjectId> = Vec::new();
	for unit in item
		.chosen()
		.skip(usize::from(*from != TargetKind::ME))
		.flatten()
	{
		if legal.contains(&unit) && !chosen.contains(&unit) {
			chosen.push(unit);
		}
	}
	let unserved: Vec<ObjectId> = chosen
		.iter()
		.copied()
		.filter(|unit| !split.contains(unit))
		.collect();
	if !unserved.is_empty() && left as usize <= unserved.len() {
		unserved
	} else {
		chosen
	}
}

/// The Equipment attached to `unit` (rules: attachment).
pub(crate) fn equipment_of(state: &GameState, unit: ObjectId) -> Vec<ObjectId> {
	state
		.objects
		.iter()
		.filter(|object| object.attached_to == Some(unit) && object.zone.is_board())
		.map(|object| object.id)
		.collect()
}

/// Whether an Equipment attached to `unit` gives it `tag` ("I am a Mech."; rules: tag).
pub(crate) fn granted_tag(pool: &CardPool, state: &GameState, unit: ObjectId, tag: &str) -> bool {
	// "I gain that tag.": the one named as it was played (rules: play.gains-tag).
	let object = state.object(unit);
	if let Some(named) = &object.named_tag
		&& named.eq_ignore_ascii_case(tag)
		&& pool
			.get(&object.card)
			.is_some_and(|card| !card.gains_tag.is_empty())
	{
		return true;
	}
	pool.grants_tags()
		&& equipment_of(state, unit).into_iter().any(|gear| {
			pool.get(&state.object(gear).card)
				.and_then(|card| card.equipment.as_ref())
				.is_some_and(|grant| grant.tags.iter().any(|own| own.eq_ignore_ascii_case(tag)))
		})
}

/// The gear a Detach instruction may take from `target`: itself if attached, else its Equipment.
/// "Detach me" in a trigger an Equipment gives (`kind` is `ME`, the unit): only Equipment that
/// give triggers (`unl-019-219`), never other gear.
pub(crate) fn detach_choices(
	pool: &CardPool,
	state: &GameState,
	target: ObjectId,
	kind: TargetKind,
) -> Vec<ObjectId> {
	if state.object(target).attached_to.is_some() {
		return vec![target];
	}
	let mut gear = equipment_of(state, target);
	if kind == TargetKind::ME {
		gear.retain(|object| {
			pool.get(&state.object(*object).card).is_some_and(|card| {
				card.equipment
					.as_ref()
					// "unattach this": the Equipment whose ability says so.
					.is_some_and(|grant| {
						grant.triggers.iter().any(|trigger| {
							trigger
								.effect
								.parts()
								.iter()
								.any(|part| matches!(part, Effect::Detach { .. }))
						})
					})
			})
		});
	}
	gear
}

/// "Players can't score here until their third turn." (rules: score.from-third-turn): no conquer
/// and no hold there before it.
pub(crate) fn cant_score_at(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	index: u8,
) -> bool {
	prohibited(pool, state, Act::Score, player, None, Some(index))
}

/// A battlefield makes what is played there cheaper ("the first unit or gear they play here
/// costs {1} less").
pub(super) fn location_discounts(pool: &CardPool, state: &GameState) -> bool {
	arbiter_x_kernel::prof!("location_discounts");
	board_cost_changes(pool, state)
		.iter()
		.any(|(_, change)| change.of == CostOf::Play && change.here)
}

/// "Units can't be played here." (rules: play.forbidden-here).
pub fn units_forbidden_at(pool: &CardPool, state: &GameState, player: PlayerId, index: u8) -> bool {
	prohibited(pool, state, Act::PlayUnits, player, None, Some(index))
		// rules: prohibition.play-to-battlefield.
		|| prohibited(pool, state, Act::PlayToBattlefield, player, None, Some(index))
}

/// The runes `player` may recycle (rules: effect.recycle-rune): one of each kind, ready or
/// exhausted.
pub(crate) fn rune_choices(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<ObjectId> {
	let mut seen: Vec<(&CardId, bool)> = Vec::new();
	let mut runes = Vec::new();
	for object in &state.objects {
		if object.zone == Zone::Base(player)
			&& object.controller == player
			&& card_type(pool, state, object.id) == Some(CardType::Rune)
			&& !seen.contains(&(&object.card, object.exhausted))
		{
			seen.push((&object.card, object.exhausted));
			runes.push(object.id);
		}
	}
	runes
}

/// The units of `player` on the board that have a buff to spend (rules: buff.spend).
pub(crate) fn buffed_units(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<ObjectId> {
	board_units(pool, state)
		.into_iter()
		.filter(|unit| {
			let object = state.object(*unit);
			object.controller == player && object.buffed
		})
		.collect()
}

/// A trigger's "you may spend a buff to …", "you may spend 2 XP to …" that can't be paid now.
pub(super) fn unspendable(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	effect: &Effect,
) -> bool {
	match effect {
		Effect::IfYouDo {
			action, cost: true, ..
		} if **action == Effect::SpendBuff => buffed_units(pool, state, player).is_empty(),
		Effect::Pay { xp, .. } if *xp > 0 => state.player(player).xp < *xp,
		Effect::If { effect, .. } | Effect::May { effect } => {
			unspendable(pool, state, player, effect)
		}
		_ => false,
	}
}

/// The targets a player may choose for an instruction resolving (rules: effect.each-player).
/// The answers for the next target of a spell chosen again (rules: control.spell).
pub(crate) fn rechoose_targets(
	pool: &CardPool,
	state: &GameState,
	rechoose: &crate::state::Rechoose,
) -> Vec<Option<ObjectId>> {
	slot_targets(
		pool,
		state,
		rechoose.player,
		&rechoose.effect,
		&rechoose.chosen,
		rechoose.chosen.len(),
		rechoose.here,
	)
}

pub(crate) fn resolve_targets(
	pool: &CardPool,
	state: &GameState,
	resolving: &Resolving,
) -> Vec<ObjectId> {
	let item = &resolving.item;
	if !resolving.only.is_empty() {
		return resolving.only.clone();
	}
	if resolving.effect == Effect::SpendBuff {
		return buffed_units(pool, state, item.controller);
	}
	if let Effect::RecycleRunes { one: true } = resolving.effect {
		return rune_choices(pool, state, item.controller);
	}
	if let Effect::Split { .. } = resolving.effect {
		return split_candidates(
			pool,
			state,
			item,
			&resolving.effect,
			resolving.left,
			&resolving.split,
		);
	}
	// "Detach an Equipment from it": one of its Equipment ("detach it": that one).
	if let Effect::Detach { target: kind, .. } = resolving.effect
		&& let Some(target) = if kind == TargetKind::ME {
			Some(item.card)
		} else {
			item.target
		} {
		return detach_choices(pool, state, target, kind);
	}
	resolving
		.effect
		.slots()
		.first()
		.map(|slot| {
			targets_at(
				pool,
				state,
				item.controller,
				slot.kind,
				item.here,
				item.card,
			)
		})
		.unwrap_or_default()
}

/// The answers to the next target of an activated ability being finalized (rules:
/// ability.activated): its slot's targets whose cost, with the earlier ones' Deflect, can be paid.
pub(crate) fn activation_targets(
	pool: &CardPool,
	state: &GameState,
	activation: &Activation,
) -> Vec<Option<ObjectId>> {
	let Some(effect) = activation_effect(pool, state, activation) else {
		return Vec::new();
	};
	let source = activation.source;
	let player = activation.player;
	// rules: cost.recycle. After its targets, the trash cards its cost recycles.
	if activation.targets.len() >= effect.slots().len() {
		return recycle_choices(pool, state, activation)
			.into_iter()
			.map(Some)
			.collect();
	}
	next_targets(
		pool,
		state,
		player,
		source,
		&effect,
		&activation.targets,
		|kind| kind.here().then(|| battlefield_of(state, source)).flatten(),
		battlefield_of(state, source),
		|targets| {
			payable_for(
				pool,
				state,
				player,
				|state| {
					activate_cost(
						pool,
						state,
						player,
						source,
						activation.index,
						targets.iter().copied(),
					)
				},
				Paying::ability(pool, state, source),
				Some(source),
			)
		},
	)
}

/// The effect of the ability being activated.
pub(super) fn activation_effect(
	pool: &CardPool,
	state: &GameState,
	activation: &Activation,
) -> Option<Effect> {
	activated_abilities(pool, state, activation.source)
		.get(activation.index as usize)
		.map(|ability| ability.effect.clone())
}

/// The trash cards of a player a recycle cost may take ("Recycle a unit from your trash").
pub(super) fn recyclable(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	what: Option<Chooses>,
) -> Vec<ObjectId> {
	state
		.player(player)
		.trash
		.iter()
		.copied()
		.filter(|card| {
			pool.get(&state.object(*card).card)
				.is_some_and(|def| of_kind(def, what))
		})
		.collect()
}

/// The cards of a player's hand a discard cost may take ("Discard a spell").
pub(super) fn discardable(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	what: Option<Chooses>,
) -> Vec<ObjectId> {
	state
		.player(player)
		.hand
		.iter()
		.copied()
		.filter(|card| {
			pool.get(&state.object(*card).card)
				.is_some_and(|def| of_kind(def, what))
		})
		.collect()
}

/// The cards an ability's cost takes (trash cards it recycles or hand cards it discards) and
/// how many.
pub(super) fn cost_card_pool(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	ability: &Activated,
) -> (Vec<ObjectId>, u32) {
	arbiter_x_kernel::prof!("cost_card_pool");
	if ability.discard > 0 {
		(
			discardable(pool, state, player, ability.discard_what),
			ability.discard,
		)
	} else if ability.kill_units > 0 {
		// rules: cost.action. Friendly units (or gear) on the board, the source too: a cost is
		// no target, and it is exhausted before it is killed (rules 355.10.c, 357.2).
		let objects = match ability.kill_what {
			Some(Chooses::Gear) => board_gear(pool, state),
			// "Kill a friendly unit or gear".
			Some(Chooses::UnitOrGear) => {
				let mut both = board_units(pool, state);
				both.extend(board_gear(pool, state));
				both
			}
			_ => board_units(pool, state),
		};
		(
			objects
				.into_iter()
				.filter(|unit| state.object(*unit).controller == player)
				.collect(),
			ability.kill_units,
		)
	} else if ability.exhaust_units > 0 {
		// rules: cost.exhaust-unit. Ready friendly units on the board ("a friendly [Mighty]
		// unit": passing the filter).
		(
			board_units(pool, state)
				.into_iter()
				.filter(|unit| {
					let object = state.object(*unit);
					object.controller == player
						&& !object.exhausted
						&& ability
							.exhaust_what
							.is_none_or(|filter| passes(pool, state, filter, *unit))
				})
				.collect(),
			ability.exhaust_units,
		)
	} else {
		(
			recyclable(pool, state, player, ability.recycle_what),
			ability.recycle,
		)
	}
}

/// The cards an activation's cost may still take (none once it has them all).
pub(super) fn recycle_choices(
	pool: &CardPool,
	state: &GameState,
	activation: &Activation,
) -> Vec<ObjectId> {
	let Some(ability) = activated_abilities(pool, state, activation.source)
		.get(activation.index as usize)
		.cloned()
	else {
		return Vec::new();
	};
	let (cards, needed) = cost_card_pool(pool, state, activation.player, &ability);
	if activation.cost_cards.len() as u32 >= needed {
		return Vec::new();
	}
	let different = moves_to_paid(&ability.effect);
	cards
		.into_iter()
		.filter(|card| !activation.cost_cards.contains(card))
		.filter(|card| !different || !activation.targets.contains(&Some(*card)))
		.collect()
}

/// An ability whose controller is still choosing (`open_activation`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenActivation {
	pub source: ObjectId,
	pub effect: Effect,
	/// Its targets chosen so far, in order (`None`: an optional one left out).
	pub targets: Vec<Option<ObjectId>>,
	/// The part of its cost that takes chosen cards, when it has one.
	pub cost: Option<CostCards>,
}

/// The cards an ability's cost takes: killed, exhausted, discarded, recycled or banished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostCards {
	/// "Kill a friendly unit".
	pub text: String,
	/// "Kill".
	pub verb: &'static str,
	pub needed: u32,
	/// Those chosen so far.
	pub cards: Vec<ObjectId>,
	/// The open question asks for one of them, not for a target.
	pub asked: bool,
}

/// What the cost of ability `index` of `source` does to the cards chosen to pay it: "Kill".
pub fn cost_verb(
	pool: &CardPool,
	state: &GameState,
	source: ObjectId,
	index: u8,
) -> Option<&'static str> {
	activated_abilities(pool, state, source)
		.get(usize::from(index))
		.and_then(crate::narrate::cost_cards_verb)
}

/// What the cost of ability `index` of `source` does to the source: "kill this".
pub fn cost_of_itself(
	pool: &CardPool,
	state: &GameState,
	source: ObjectId,
	index: u8,
) -> Option<&'static str> {
	let abilities = activated_abilities(pool, state, source);
	let ability = abilities.get(usize::from(index))?;
	if ability.kill_self {
		Some("kill this")
	} else if ability.banish_self {
		Some("banish this")
	} else {
		None
	}
}

/// The ability being chosen for, if one is (activated, triggered, or a spell chosen again by
/// its new controller): what it does, what was chosen, and what its cost takes, so a question
/// for the cost never reads as one for a target.
pub fn open_activation(pool: &CardPool, state: &GameState) -> Option<OpenActivation> {
	let activation = match &state.prompt {
		Some(Prompt::Activate(activation)) => activation,
		Some(Prompt::Target(trigger)) => {
			return Some(OpenActivation {
				source: trigger.source,
				effect: trigger.effect.clone(),
				targets: trigger.targets.clone(),
				cost: None,
			});
		}
		Some(Prompt::Rechoose(rechoose)) if rechoose.modes.is_empty() => {
			return Some(OpenActivation {
				source: rechoose.spell,
				effect: rechoose.effect.clone(),
				targets: rechoose.chosen.clone(),
				cost: None,
			});
		}
		_ => return None,
	};
	let abilities = activated_abilities(pool, state, activation.source);
	let ability = abilities.get(usize::from(activation.index))?;
	let chosen = activation.targets.len() >= ability.effect.slots().len()
		&& (activation.chosen_player.is_some() || ability.effect.player_choice().is_none());
	let cost = crate::narrate::cost_cards_verb(ability).map(|verb| CostCards {
		text: crate::narrate::cost_cards_text(ability).unwrap_or_default(),
		verb,
		needed: cost_card_pool(pool, state, activation.player, ability).1,
		cards: activation.cost_cards.clone(),
		asked: chosen,
	});
	Some(OpenActivation {
		source: activation.source,
		effect: ability.effect.clone(),
		targets: activation.targets.clone(),
		cost,
	})
}

/// The Bonus Damage the spell being played, or the ability being chosen for, would deal now,
/// that of the battlefield it is dealt at left out (rules: damage.bonus).
pub fn open_bonus_damage(pool: &CardPool, state: &GameState) -> u32 {
	let of = |player: PlayerId, source: ObjectId, ability: bool| {
		super::actions::units_bonus_damage(pool, state, player, source, ability)
	};
	match &state.prompt {
		Some(Prompt::Play(draft))
			if pool
				.get(&state.object(draft.card).card)
				.is_some_and(|card| card.card_type == CardType::Spell) =>
		{
			let next: u32 = super::costs::next_costs(pool, state, draft.player, draft.card)
				.iter()
				.map(|next| super::actions::given_bonus_damage(&next.keywords))
				.sum();
			next + of(draft.player, draft.card, false)
		}
		Some(Prompt::Activate(activation)) => of(activation.player, activation.source, true),
		Some(Prompt::Target(trigger)) => of(trigger.controller, trigger.source, true),
		_ => 0,
	}
}

/// The Energy and Power the card being played costs with what was chosen for it so far.
pub fn open_play_cost(pool: &CardPool, state: &GameState) -> Option<(u32, Vec<Power>)> {
	let Some(Prompt::Play(draft)) = &state.prompt else {
		return None;
	};
	super::costs::play_cost(pool, state, draft).map(|(energy, power, _)| (energy, power))
}

/// What the triggered ability whose target is asked does to its own card after, when that is
/// sure now ("then recycle me if I was played from face down").
pub fn open_aftermath(pool: &CardPool, state: &GameState) -> Option<Effect> {
	let Some(Prompt::Target(trigger)) = &state.prompt else {
		return None;
	};
	let Effect::Then { steps } = &trigger.effect else {
		return None;
	};
	let Some(Effect::If {
		condition: condition @ Condition::Is(Check::PlayedFromFacedown),
		effect,
		..
	}) = steps.last()
	else {
		return None;
	};
	let facts = ability_facts(state, trigger.source);
	holds(pool, state, trigger.controller, facts, condition).then(|| (**effect).clone())
}

/// What the open question asks a place for (`open_place`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenPlace {
	/// These units move there together.
	Move { units: Vec<ObjectId> },
	/// The next token is played there; `left` counts it and those after it.
	Token {
		token: CardId,
		left: usize,
		/// It is one of those readied after.
		readied: bool,
		/// It is the additional copy this unit gives (rules: token.double).
		doubler: Option<ObjectId>,
	},
	/// A battlefield is chosen for `effect`, of the instruction `whole`; the units chosen
	/// before it move there first.
	Battlefield {
		whole: Box<Effect>,
		effect: Box<Effect>,
		moves: Vec<ObjectId>,
	},
}

/// What a place is being chosen for, by a card being played or an ability, if one is.
pub fn open_place(pool: &CardPool, state: &GameState) -> Option<OpenPlace> {
	let battlefield = |effect: &Effect, moves: Vec<ObjectId>| {
		effect.parts().iter().find_map(|part| match part {
			Effect::AtBattlefield { effect, .. } => Some(OpenPlace::Battlefield {
				whole: Box::new((*part).clone()),
				effect: effect.clone(),
				moves: moves.clone(),
			}),
			_ => None,
		})
	};
	match &state.prompt {
		Some(Prompt::Token(placing)) => Some(OpenPlace::Token {
			token: placing.token.clone(),
			left: placing.exhausted.len(),
			readied: (placing.to_ready.len() as u32) < placing.ready_first,
			doubler: placing.doubler.filter(|_| placing.exhausted.len() == 1),
		}),
		Some(Prompt::Destination(index)) => {
			let item = state.chain.get(*index)?;
			let effect = item.ability.as_ref()?;
			if effect.moves_me() {
				return Some(OpenPlace::Move {
					units: vec![item.card],
				});
			}
			if !effect.chooses_destination() {
				return battlefield(effect, Vec::new());
			}
			let targets: Vec<Option<ObjectId>> = std::iter::once(item.target)
				.chain(item.later_targets.iter().copied())
				.collect();
			Some(OpenPlace::Move {
				units: moved_together(effect, &targets, 0),
			})
		}
		Some(Prompt::Play(draft))
			if next_step(pool, state, draft) == Some(PlayStep::Destination) =>
		{
			let draft = &*draft.asked();
			let def = pool.get(&state.object(draft.card).card)?;
			let effect = def.effect.as_ref()?.mode(&draft.modes)?;
			if draft.destination_unit(Some(&effect)).is_some()
				&& (!effect.chooses_battlefield() || effect.battlefield_apart())
			{
				let nth = match draft.to {
					None => 0,
					Some(_) => 1 + draft.later_to.len(),
				};
				return Some(OpenPlace::Move {
					units: moved_together(&effect, &draft.targets, nth),
				});
			}
			let moves = match draft.destination_unit(Some(&effect)) {
				Some(_) => moved_together(&effect, &draft.targets, 0),
				None => Vec::new(),
			};
			battlefield(&effect, moves)
		}
		_ => None,
	}
}

/// Where an instruction plays its tokens: "here" (the source's battlefield, else its player's
/// base), "there" (where the source was before it moved; rules: token.there), or that base.
pub(super) fn token_location(
	state: &GameState,
	item: &ChainItem,
	here: bool,
	there: bool,
) -> Location {
	let battlefield = if there {
		match state.object(item.card).left_from {
			Some(Zone::Battlefield(index)) => Some(index),
			_ => None,
		}
	} else if here {
		item.here.or_else(|| battlefield_of(state, item.card))
	} else {
		None
	};
	battlefield.map_or(Location::Base(item.controller), Location::Battlefield)
}

/// "You may play a 3 Might Mech unit token to that same location instead" as it is asked (rules:
/// token.instead).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTokenInstead {
	/// The unit whose replacement it is, and the card whose tokens it would replace.
	pub source: ObjectId,
	pub of: ObjectId,
	/// The token replaced and the one played instead, `count` times.
	pub token: CardId,
	pub instead: CardId,
	pub count: u32,
	/// Where they are played; `None`: their player chooses once this is answered.
	pub place: Option<Location>,
}

/// The tokens a "you may play … instead" is asked about, if one is.
pub fn open_token_instead(pool: &CardPool, state: &GameState) -> Option<OpenTokenInstead> {
	let Some(Prompt::Resolve(resolving)) = &state.prompt else {
		return None;
	};
	let Effect::Token {
		token,
		count,
		here,
		there,
		choose,
		per,
		..
	} = &resolving.effect
	else {
		return None;
	};
	let item = &resolving.item;
	let source = *resolving.only.first()?;
	let instead = pool
		.get(&state.object(source).card)?
		.token_instead
		.as_ref()?;
	let asked = *choose && !*here && !*there && token_places(pool, state, item).len() > 1;
	Some(OpenTokenInstead {
		source,
		of: item.card,
		token: token.card_id(),
		instead: instead.card_id(),
		count: per.as_ref().map_or(*count, |per| {
			count * counted(pool, state, item.controller, item.card, per)
		}),
		place: (!asked).then(|| token_location(state, item, *here, *there)),
	})
}

/// The units the `nth` destination of `effect` is for: its target, and the others of the same
/// "up to N units".
pub(crate) fn moved_together(
	effect: &Effect,
	targets: &[Option<ObjectId>],
	nth: usize,
) -> Vec<ObjectId> {
	let Some(first) = effect.destination_slots().get(nth).copied() else {
		return Vec::new();
	};
	effect
		.slots()
		.iter()
		.zip(targets)
		.enumerate()
		.skip(first)
		.take_while(|(at, (slot, _))| *at == first || slot.group)
		.filter_map(|(_, (_, target))| *target)
		.collect()
}

/// What happens instead of the death a player is asked about (`Decision::UseReplacement`): the
/// effect, its price included.
pub fn open_replacement(pool: &CardPool, state: &GameState) -> Option<Effect> {
	let Some(Prompt::Replace(deaths)) = &state.prompt else {
		return None;
	};
	let question = deaths
		.asking
		.as_ref()
		.filter(|asking| asking.order.is_empty())?;
	let unit = state.object(question.unit);
	if let Some(shield) = unit
		.shields
		.first()
		.filter(|shield| shield.source == question.source)
	{
		return Some(shield.instead.clone());
	}
	let own = question.source == question.unit;
	let worn = state.object(question.source).attached_to == Some(question.unit);
	let card = effective_card(pool, state, question.source)?;
	card.replacements
		.iter()
		.filter(|other| other.attached == worn && (worn || own == (other.who == TargetKind::ME)))
		.find(|other| other.optional() || deaths::uses_its_source(&other.instead))
		.map(|other| other.instead.clone())
}

/// "Move a different unit you control to the location of the unit you exhausted": the unit
/// exhausted to pay is not one of its targets.
pub(super) fn moves_to_paid(effect: &Effect) -> bool {
	effect.parts().iter().any(|part| {
		matches!(
			part,
			Effect::Move {
				to: MoveTo::Paid,
				..
			}
		)
	})
}

/// Whether an activation started with its first target can be finished: a player to choose and
/// an answer for each later target (the first answer is tried; costs are checked as each is).
pub(super) fn activation_feasible(
	pool: &CardPool,
	state: &GameState,
	mut activation: Activation,
) -> bool {
	let Some(effect) = activation_effect(pool, state, &activation) else {
		return false;
	};
	if let Some(side) = effect.player_choice()
		&& choosable_players(state, activation.player, side).is_empty()
	{
		return false;
	}
	while activation.targets.len() < effect.slots().len() {
		match activation_targets(pool, state, &activation).first() {
			Some(target) => activation.targets.push(*target),
			None => return false,
		}
	}
	// "a different unit": enough units left to exhaust once the targets are left out.
	if moves_to_paid(&effect)
		&& let Some(ability) =
			activated_abilities(pool, state, activation.source).get(activation.index as usize)
	{
		let (cards, needed) = cost_card_pool(pool, state, activation.player, ability);
		let left = cards
			.iter()
			.filter(|card| !activation.targets.contains(&Some(**card)))
			.count();
		return left as u32 >= needed;
	}
	true
}

/// The answers to the next target slot of `effect` (from `source`, controlled by `player`)
/// after `chosen`: its kind (at the battlefield `here` gives for it), filter and pairing with
/// the earlier targets, only those `payable` with them; `None` for an optional one. `arrival`:
/// the battlefield a move "here" goes to.
#[expect(
	clippy::too_many_arguments,
	reason = "each caller has its own place, arrival and payment: no two of them travel together"
)]
pub(super) fn next_targets(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	effect: &Effect,
	chosen: &[Option<ObjectId>],
	here: impl Fn(TargetKind) -> Option<u8>,
	arrival: Option<u8>,
	payable: impl Fn(&[ObjectId]) -> bool,
) -> Vec<Option<ObjectId>> {
	let slots = effect.slots();
	let Some(slot) = slots.get(chosen.len()) else {
		return Vec::new();
	};
	if slot.group && chosen.last() == Some(&None) {
		return vec![None];
	}
	let mut targets = targets_at(pool, state, player, slot.kind, here(slot.kind), source);
	if let Some(filter) = slot.filter {
		targets.retain(|id| passes(pool, state, filter, *id));
		retain_from(pool, state, filter, source, &mut targets);
	}
	// rule 355.4.a: a unit that is there already can't move there.
	if let Some(to) = slot.arrives {
		leave_out_arrived(state, to, arrival, &mut targets);
	}
	if !chosen.is_empty() {
		if slot.pairing != Pairing::MaySame {
			targets.retain(|id| !chosen.contains(&Some(*id)));
		}
		if matches!(
			slot.pairing,
			Pairing::SameBattlefield | Pairing::SameLocation
		) {
			let place = chosen
				.first()
				.copied()
				.flatten()
				.map(|first| place_of(state, first));
			let anywhere = slot.pairing == Pairing::SameLocation;
			targets.retain(|id| {
				Some(place_of(state, *id)) == place
					&& (anywhere || matches!(place, Some(Zone::Battlefield(_))))
			});
		}
		if slot.pairing == Pairing::OtherLocation
			&& let Some(first) = chosen.first().copied().flatten()
		{
			let place = state.object(first).zone;
			targets.retain(|id| state.object(*id).zone != place);
		}
		// rules: target.each-location.
		if slot.pairing == Pairing::EachLocation {
			let places: Vec<Zone> = chosen
				.iter()
				.flatten()
				.map(|id| state.object(*id).zone)
				.collect();
			targets.retain(|id| !places.contains(&state.object(*id).zone));
		}
		// rules: target.less-might.
		if slot.pairing == Pairing::LessMight
			&& let Some(first) = chosen.first().copied().flatten()
		{
			let most = might(pool, state, first);
			targets.retain(|id| might(pool, state, *id) < most);
		}
		// rules: attachment.attach-or-detach.
		if slot.pairing == Pairing::SameController
			&& let Some(first) = chosen.first().copied().flatten()
		{
			let controller = state.object(first).controller;
			targets.retain(|id| state.object(*id).controller == controller);
		}
		// rules: counter.chooses-only.
		if slot.pairing == Pairing::ChoosesFirst
			&& let Some(first) = chosen.first().copied().flatten()
		{
			targets.retain(|id| chooses_only(pool, state, *id, first));
		}
	}
	// rules: target.total-might.
	if let Pairing::TotalMight(most) = slot.pairing {
		let at_one = slot.kind.place == TargetPlace::Battlefield;
		total_might(pool, state, most, at_one, chosen, &mut targets);
	}
	// Only targets whose cost, with the earlier ones', can be paid.
	let earlier: Vec<ObjectId> = chosen.iter().copied().flatten().collect();
	let mut out: Vec<Option<ObjectId>> = targets
		.into_iter()
		.filter(|target| {
			let mut all = earlier.clone();
			all.push(*target);
			payable(&all)
		})
		.map(Some)
		.collect();
	if slot.optional {
		out.push(None);
	}
	// "Recycle 3 from your trash" with 2 cards there: as many as there are.
	if slot.group && !slot.optional && out.is_empty() {
		out.push(None);
	}
	out
}

/// Every legal Play choice for this decision.
/// Every legal Activate choice for this decision: ready (if exhausting) permanents of `player` on
/// the board whose cost can be paid, one choice per legal target.
pub(crate) fn activate_choices(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	decision: &Decision,
) -> Vec<Choice> {
	arbiter_x_kernel::prof!("activate_choices");
	let mut choices = Vec::new();
	for id in board_ids(state) {
		let object = state.object(id);
		if pool.get(&object.card).is_none() {
			continue;
		}
		// rules 135.4, 721.2: the Rules Text of an attached Equipment is inactive, its Equip
		// too: its abilities cannot be activated.
		if object.attached_to.is_some() {
			continue;
		}
		for (index, ability) in activated_abilities(pool, state, object.id)
			.iter()
			.enumerate()
		{
			// rules: ability.any-player. "Each player may use this ability once on their turn."
			if object.controller != player && !(ability.any_player && state.turn.player == player) {
				continue;
			}
			if why_not_use(
				pool,
				state,
				player,
				decision,
				object.id,
				index as u8,
				ability,
			)
			.is_some()
			{
				continue;
			}
			// Abilities that choose more (a player, later targets) must be finishable
			// (and "a different unit" than the one exhausted to pay).
			let more = ability.effect.slots().len() > 1
				|| ability.effect.player_choice().is_some()
				|| moves_to_paid(&ability.effect);
			for target in first_targets(pool, state, player, object.id, ability) {
				let affordable = payable_for(
					pool,
					state,
					player,
					|state| activate_cost(pool, state, player, object.id, index as u8, target),
					Paying::ability(pool, state, object.id),
					Some(object.id),
				);
				let finishable = !more
					|| activation_feasible(
						pool,
						state,
						Activation {
							player,
							source: object.id,
							index: index as u8,
							targets: if ability.effect.slots().is_empty() {
								Vec::new()
							} else {
								vec![target]
							},
							chosen_player: None,
							cost_cards: Vec::new(),
						},
					);
				if affordable && finishable {
					choices.push(Choice::Activate {
						source: object.id,
						index: index as u8,
						target,
					});
				}
			}
		}
	}
	choices
}

/// Why an activated ability is not offered, for a host to say (it changes no rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyNotUse {
	/// Not at this moment (its speed, or another player's turn).
	Speed,
	/// Its source is exhausted and it would exhaust it.
	Exhausted,
	/// Already used this turn.
	Used,
	/// "Empower me" while Empowered.
	Empowered,
	NotEmpowered,
	NotBuffed,
	/// Not enough XP.
	Xp,
	/// Its "use only while" does not hold.
	Condition,
	/// No card to discard, kill, exhaust or recycle for its cost.
	NoCostCard,
	/// Nothing to choose, or nowhere to go.
	NoTarget,
	/// Its cost can't be paid.
	Cost,
}

/// What the condition of an activated ability of `source` reads.
fn ability_facts(state: &GameState, source: ObjectId) -> Facts {
	let object = state.object(source);
	Facts {
		source,
		it: None,
		from_hand: false,
		paid: object.paid_additional,
		shown: object.shown.is_some(),
	}
}

/// Why `player` cannot use the ability `index` of `source` now, before its targets and its
/// price are looked at (`None`: nothing of the ability itself stands in the way).
pub(crate) fn why_not_use(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	decision: &Decision,
	source: ObjectId,
	index: u8,
	ability: &Activated,
) -> Option<WhyNotUse> {
	let object = state.object(source);
	if !speed_allowed(decision, ability.speed()) {
		return Some(WhyNotUse::Speed);
	}
	if ability.exhaust && object.exhausted {
		return Some(WhyNotUse::Exhausted);
	}
	if ability.once_per_turn
		&& state
			.player(player)
			.this_turn
			.used
			.contains(&(source, index))
	{
		return Some(WhyNotUse::Used);
	}
	// rules: keyword.empower. "Play only if not Empowered."
	if matches!(ability.effect, Effect::Empower { .. })
		&& object.empowered
		&& !empower_again(pool, state, source)
	{
		return Some(WhyNotUse::Empowered);
	}
	if ability.disempower && !object.empowered {
		return Some(WhyNotUse::NotEmpowered);
	}
	if ability.spend_buff && !object.buffed {
		return Some(WhyNotUse::NotBuffed);
	}
	if state.player(player).xp < ability.xp {
		return Some(WhyNotUse::Xp);
	}
	if ability.banish_self && object.attached_to.is_some() {
		return Some(WhyNotUse::Condition);
	}
	// "Use this ability only while I'm at a battlefield."
	if let Some(condition) = &ability.condition
		&& !holds(pool, state, player, ability_facts(state, source), condition)
	{
		return Some(WhyNotUse::Condition);
	}
	let (cards, needed) = cost_card_pool(pool, state, player, ability);
	if (cards.len() as u32) < needed {
		return Some(WhyNotUse::NoCostCard);
	}
	// "Move me to …": only with somewhere to go.
	if ability.effect.moves_me() && !me_destination(pool, state, source, &ability.effect, player) {
		return Some(WhyNotUse::NoTarget);
	}
	// rules 355.4, 403.3: "They must move a unit … to my battlefield" while at none.
	if ability.effect.moves_here() && battlefield_of(state, source).is_none() {
		return Some(WhyNotUse::NoTarget);
	}
	None
}

/// The first targets an ability of `source` may be used on (`None`: it names none, or its
/// first one may be left out).
fn first_targets(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	ability: &Activated,
) -> Vec<Option<ObjectId>> {
	let mut targets: Vec<Option<ObjectId>> = match ability.effect.target() {
		Some(kind) => {
			let here = battlefield_of(state, source).filter(|_| kind.here());
			let mut targets = targets_at(pool, state, player, kind, here, source);
			if let Some(to) = ability.effect.slots().first().and_then(|slot| slot.arrives) {
				leave_out_arrived(state, to, battlefield_of(state, source), &mut targets);
			}
			narrowed(pool, state, &ability.effect, source, targets)
				.into_iter()
				.map(Some)
				.collect()
		}
		None => vec![None],
	};
	if ability.effect.optional_target() {
		targets.push(None);
	}
	targets
}

/// One activated ability of a card, as a menu shows it: its cost and effect in rules text
/// (`{1}, Exhaust: Ready a gear`) and, when it cannot be used now, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityLine {
	pub index: u8,
	pub text: String,
	pub why: Option<WhyNotUse>,
	/// Its printed "use only while" in words, when that does not hold now ("I'm at a
	/// battlefield"), whatever else stands in the way.
	pub unmet: Option<String>,
}

/// The activated abilities of `source` that `player` may ever use, in the card's order. One
/// is usable exactly when `legal` holds an `Activate` of it; the others say why not.
pub fn ability_lines(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	decision: &Decision,
	legal: &[Choice],
) -> Vec<AbilityLine> {
	let object = state.object(source);
	let Some(def) = pool.get(&object.card) else {
		return Vec::new();
	};
	// rules 135.4, 721.2: an attached Equipment's abilities are off.
	if object.attached_to.is_some() || !board_ids(state).contains(&source) {
		return Vec::new();
	}
	activated_abilities(pool, state, source)
		.iter()
		.enumerate()
		.filter(|(_, ability)| object.controller == player || ability.any_player)
		.map(|(index, ability)| {
			let index = index as u8;
			let usable = legal.iter().any(|choice| {
				matches!(choice, Choice::Activate { source: from, index: nth, .. }
					if *from == source && *nth == index)
			});
			let why = (!usable).then(|| {
				if state.turn.player != player && object.controller != player {
					return WhyNotUse::Speed;
				}
				why_not_use(pool, state, player, decision, source, index, ability).unwrap_or_else(
					|| {
						if first_targets(pool, state, player, source, ability).is_empty() {
							WhyNotUse::NoTarget
						} else {
							WhyNotUse::Cost
						}
					},
				)
			});
			// What it costs now ("costs {1} less for each rune you control").
			let mut now = ability.clone();
			if let Some((energy, power, _)) =
				activate_cost(pool, state, player, source, index, std::iter::empty())
			{
				(now.energy, now.power) = (energy, power);
			}
			// rules: keyword.gold-adds-more. "Your Gold [Add] an additional {1}."
			if let Effect::Add { energy, .. } = &mut now.effect
				&& super::resources::gold_adds_more(pool, state, source, player)
			{
				*energy += 1;
			}
			let unmet = ability
				.condition
				.as_ref()
				.filter(|condition| {
					!holds(pool, state, player, ability_facts(state, source), condition)
				})
				.map(crate::narrate::condition_text);
			let mut text = crate::narrate::said_by(
				def.card_type,
				&crate::narrate::ability_text(&now, &def.domains),
			);
			// The tag named as it was played.
			if let Some(named) = &object.named_tag {
				text = text.replace("the named tag", &format!("the {named} tag"));
			}
			text.push_str(&crate::narrate::use_limits(
				ability,
				why != Some(WhyNotUse::Condition),
			));
			AbilityLine {
				index,
				text,
				why,
				unmet,
			}
		})
		.collect()
}

/// True if the source of a "Move me to …" effect has a place to go: its destination is asked
/// only then (the move does nothing otherwise).
pub(super) fn me_destination(
	pool: &CardPool,
	state: &GameState,
	source: ObjectId,
	effect: &Effect,
	player: PlayerId,
) -> bool {
	!effect_destinations(pool, state, source, effect.destination_rule(), player).is_empty()
}

/// Legal choices for the timing decisions (called by `Riftbound::legal_choices`).
pub(crate) fn timing_choices(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	decision: &Decision,
) -> Vec<Choice> {
	arbiter_x_kernel::prof!("timing_choices");
	match decision {
		Decision::MainAction => {
			let mut choices = vec![Choice::EndTurn];
			choices.extend(play_choices(pool, state, player, decision));
			choices.extend(activate_choices(pool, state, player, decision));
			choices.extend(hide_choices(pool, state, player));
			choices.extend(
				move_destinations(pool, state, player)
					.into_iter()
					.map(|to| Choice::StartMove { to }),
			);
			choices
		}
		Decision::Priority | Decision::Focus { .. } => {
			let mut choices = vec![Choice::Pass];
			choices.extend(play_choices(pool, state, player, decision));
			choices.extend(activate_choices(pool, state, player, decision));
			choices
		}
		Decision::SelectMovers { to, selected } => {
			let mut choices: Vec<Choice> = eligible_movers(pool, state, player, *to, selected)
				.into_iter()
				.map(|unit| Choice::SelectMover { unit })
				.collect();
			if !selected.is_empty() {
				choices.push(Choice::ConfirmMove);
			}
			choices.push(Choice::CancelMove);
			choices
		}
		Decision::ChooseFight { battlefields } => battlefields
			.iter()
			.map(|battlefield| Choice::ChooseFight {
				battlefield: *battlefield,
			})
			.collect(),
		Decision::AssignDamage { battlefield, .. } => {
			let Some(step) = state
				.showdown
				.as_ref()
				.and_then(|showdown| showdown.combat.as_ref())
				.and_then(|combat| combat.damage.as_ref())
			else {
				return Vec::new();
			};
			let combat = state
				.showdown
				.as_ref()
				.and_then(|showdown| showdown.combat.as_ref())
				.expect("combat");
			let opponent = if step.assigner == combat.attacker {
				combat.defender
			} else {
				combat.attacker
			};
			let targets = units_of_at(pool, state, opponent, Location::Battlefield(*battlefield));
			damage_candidates(pool, state, &targets, &step.assigned)
				.into_iter()
				.map(|unit| Choice::AssignTo { unit })
				.collect()
		}
		// rules: trigger.order. One answer for each ability that waits; two that are the same
		// are one answer.
		Decision::OrderTriggers { .. } => {
			let mut listed: Vec<&PendingTrigger> = Vec::new();
			let mut choices = Vec::new();
			let mut counts: Vec<(ObjectId, u8)> = Vec::new();
			for trigger in &state.pending_triggers {
				if trigger.controller != player {
					continue;
				}
				let nth = match counts
					.iter_mut()
					.find(|(source, _)| *source == trigger.source)
				{
					Some((_, count)) => {
						*count += 1;
						*count
					}
					None => {
						counts.push((trigger.source, 0));
						0
					}
				};
				if !listed.contains(&trigger) {
					listed.push(trigger);
					choices.push(Choice::PutTrigger {
						source: trigger.source,
						nth,
					});
				}
			}
			choices
		}
		// rules: token.place. A unit token with no place named.
		Decision::ChooseDestination { .. } if matches!(state.prompt, Some(Prompt::Token(_))) => {
			let item = match &state.prompt {
				Some(Prompt::Token(placing)) => &placing.item,
				_ => return Vec::new(),
			};
			token_places(pool, state, item)
				.into_iter()
				.map(|to| Choice::Destination { to })
				.collect()
		}
		Decision::ChooseDestination { unit, source } if unit == source => {
			// "Play a Bomb gear token to a battlefield": any battlefield.
			let (effect, player) = match state.prompt {
				Some(Prompt::Destination(index)) => state
					.chain
					.get(index)
					.map(|item| (item.ability.as_ref(), item.controller)),
				_ => None,
			}
			.unwrap_or((None, state.object(*source).controller));
			// "Move me to an occupied enemy battlefield": the source itself moves.
			let places = match effect.filter(|effect| effect.moves_me()) {
				Some(effect) => {
					effect_destinations(pool, state, *source, effect.destination_rule(), player)
				}
				None => battlefield_choices(pool, state, effect, player),
			};
			places
				.into_iter()
				.map(|to| Choice::Destination { to })
				.collect()
		}
		Decision::ChooseDestination { unit, .. } => {
			let (rule, player) = match state.prompt {
				Some(Prompt::Destination(index)) => state.chain.get(index).map(|item| {
					let rule = item
						.ability
						.as_ref()
						.map_or(MoveTo::Chosen, Effect::destination_rule);
					(rule, item.controller)
				}),
				_ => None,
			}
			.unwrap_or((MoveTo::Chosen, state.object(*unit).controller));
			effect_destinations(pool, state, *unit, rule, player)
				.into_iter()
				.map(|to| Choice::Destination { to })
				.collect()
		}
		Decision::ChooseTarget { .. } => match &state.prompt {
			Some(Prompt::Target(trigger)) => trigger_targets(pool, state, trigger),
			Some(Prompt::Activate(activation)) => activation_targets(pool, state, activation),
			Some(Prompt::Rechoose(rechoose)) => rechoose_targets(pool, state, rechoose),
			Some(Prompt::Resolve(resolving)) => {
				let targets = resolve_targets(pool, state, resolving)
					.into_iter()
					.map(Some);
				// "You may detach it": or none.
				match resolving.effect {
					// "You may play a 3 Might Mech unit token … instead": or the token named.
					// A group narrowed as it resolves (rule 355.11.b) is not one of them: it
					// keeps as many units as it legally can.
					Effect::Detach { may: true, .. }
					| Effect::May { .. }
					| Effect::Token { .. } => targets.chain([None]).collect(),
					ref effect if from_private_hand(effect) => targets.chain([None]).collect(),
					_ => targets.collect(),
				}
			}
			_ => Vec::new(),
		}
		.into_iter()
		.map(|target| match target {
			Some(unit) => Choice::Target { unit },
			None => Choice::NoTarget,
		})
		.collect(),
		Decision::ChoosePlayer { effect, .. } => match &state.prompt {
			Some(Prompt::Target(trigger)) => Some(trigger.controller),
			Some(Prompt::Activate(activation)) => Some(activation.player),
			_ => None,
		}
		.zip(effect.player_choice())
		.map(|(controller, side)| choosable_players(state, controller, side))
		.unwrap_or_default()
		.into_iter()
		.map(|player| Choice::Player { player })
		.collect(),
		Decision::UseAbility { .. } | Decision::PayUnless { .. } => {
			vec![Choice::Use, Choice::Decline]
		}
		// The replacement first: autopilots and scenarios take it as before.
		Decision::UseReplacement { victims, ways, .. } if victims.is_empty() && ways.len() > 1 => {
			ways.iter()
				.map(|recycle| Choice::PayPower {
					recycle: recycle.clone(),
					less_power: false,
				})
				.chain([Choice::Decline])
				.collect()
		}
		Decision::UseReplacement { victims, .. } if victims.is_empty() => {
			vec![Choice::Use, Choice::Decline]
		}
		Decision::OrderReplacements { sources, .. } => sources
			.iter()
			.map(|source| Choice::Replacement { source: *source })
			.collect(),
		Decision::UseReplacement { victims, .. } => victims
			.iter()
			.map(|unit| Choice::Target { unit: *unit })
			.chain([Choice::Decline])
			.collect(),
		Decision::ChooseMode { modes, .. } => (0..modes.len() as u8)
			.map(|index| Choice::Mode { index })
			.collect(),
		Decision::Predict { .. } => vec![Choice::Recycle, Choice::KeepOnTop],
		Decision::Dig { may, .. } => match &state.prompt {
			Some(Prompt::Dig(digging)) => dig_choices(pool, state, digging)
				.into_iter()
				.map(|card| Choice::Take { card })
				.chain(may.then_some(Choice::TakeNone))
				.collect(),
			_ => Vec::new(),
		},
		Decision::PayPower { .. } => {
			match &state.prompt {
				Some(Prompt::Pay(payment)) => {
					// rules: cost.pay-with-abilities. Pay now, one way or another, or first use an
					// ability that adds what the cost needs.
					let mut choices = Vec::new();
					if payment_ready(pool, state, payment) {
						let (_, symbols, domains) = payment_cost(pool, state, payment);
						let paying = Paying::of(pool, state, &payment.action);
						choices.extend(
							power_options_for(pool, state, player, &symbols, &domains, paying)
								.into_iter()
								.map(|recycle| Choice::PayPower {
									recycle,
									less_power: false,
								}),
						);
					}
					choices.extend(less_power_options(pool, state, payment).into_iter().map(
						|recycle| Choice::PayPower {
							recycle,
							less_power: true,
						},
					));
					choices.extend(payment_sources(pool, state, payment).into_iter().map(
						|source| Choice::Activate {
							source: source.object,
							index: source.index,
							target: None,
						},
					));
					// Using an ability can raise the cost it helps pay (a Gold killed while a
					// card costs less for each gear): nothing pays it anymore, the action is
					// given up.
					// And what a player began (a play, an ability, a move, a card hidden) may be
					// given up before it is paid (rules: cost.pay-with-abilities).
					let began = match &payment.action {
						PaidAction::Play(draft) => draft.by_effect.is_none(),
						PaidAction::Activate { .. }
						| PaidAction::Move(_)
						| PaidAction::Hide { .. } => true,
						PaidAction::Trigger { .. } | PaidAction::Resolving { .. } => false,
					};
					if choices.is_empty() || began {
						choices.push(Choice::CancelPlay);
					}
					choices
				}
				_ => Vec::new(),
			}
		}
		Decision::Mulligan { .. } => Vec::new(),
		Decision::Discard { .. } => state
			.player(player)
			.hand
			.iter()
			.map(|card| Choice::Discard { card: *card })
			.collect(),
		Decision::Play { .. } => match &state.prompt {
			Some(Prompt::Play(draft)) => {
				let mut choices: Vec<Choice> = play_answers(pool, state, draft)
					.map(|(_, answers)| answers.into_iter().map(PlayAnswer::choice).collect())
					.unwrap_or_default();
				if draft.by_effect.is_none() {
					choices.push(Choice::CancelPlay);
				}
				choices
			}
			_ => Vec::new(),
		},
	}
}
