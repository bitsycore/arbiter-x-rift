//! Playing a card in steps: play windows, sources, steps, answers, feasibility.

use super::*;

/// The open window a card is played in, read from the state (the decision its play started
/// from): Closed → priority, a showdown → Focus, else the Main Phase action.
pub(super) fn play_window(state: &GameState) -> Decision {
	if state.is_closed() {
		Decision::Priority
	} else if let Some(showdown) = &state.showdown {
		Decision::Focus {
			battlefield: showdown.battlefield,
		}
	} else {
		Decision::MainAction
	}
}

pub(super) fn effect_draft(
	player: PlayerId,
	card: ObjectId,
	cost: PlayCost,
	to_base: bool,
) -> PlayDraft {
	let mut draft = PlayDraft::new(player, card);
	draft.by_effect = Some(cost);
	if to_base {
		draft.to = Some(Location::Base(player));
	}
	draft
}

/// Whether an effect's play can be made and finished.
pub(super) fn effect_playable(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	draft_playable(pool, state, draft).is_some_and(|how| feasible(pool, state, draft, how))
}

/// Where a dig's cards are: the top of its player's Main Deck, or the hand it looks at.
pub(super) fn dig_zone(digging: &Digging) -> Zone {
	match digging.owner {
		Some(owner) => Zone::Hand(owner),
		None => Zone::MainDeck(digging.deck.unwrap_or(digging.player)),
	}
}

/// The cards a dig may take: still on top of the deck, of its kind, passing its filter, and
/// playable if it plays them.
pub(super) fn dig_choices(pool: &CardPool, state: &GameState, digging: &Digging) -> Vec<ObjectId> {
	digging
		.cards
		.iter()
		.copied()
		.filter(|card| state.object(*card).zone == dig_zone(digging))
		.filter(|card| {
			let Some(def) = pool.get(&state.object(*card).card) else {
				return false;
			};
			of_kind(def, digging.what)
				&& digging
					.filter
					.is_none_or(|filter| passes(pool, state, filter, *card))
				&& digging
					.max_might
					.is_none_or(|most| def.might.unwrap_or(0) <= most)
		})
		.filter(|card| {
			let cost = match digging.take {
				DigTake::Play => PlayCost::Pay,
				DigTake::PlayIgnoringEnergy => PlayCost::IgnoreEnergy,
				DigTake::PlayFree => PlayCost::Ignore,
				_ => return true,
			};
			let mut draft = effect_draft(digging.player, *card, cost, false);
			draft.reduce = digging.reduce;
			draft.also = digging.also;
			effect_playable(pool, state, &draft)
		})
		.collect()
}

/// How the card of a draft may be played now: at any speed when an effect plays it (rules:
/// play.by-effect; "can't play" still holds), else as `playable` in the open window.
pub(super) fn draft_playable(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
) -> Option<Playable> {
	arbiter_x_kernel::prof!("draft_playable");
	if draft.by_effect.is_none() {
		return playable(pool, state, draft.player, draft.card, &play_window(state));
	}
	let card = pool.get(&state.object(draft.card).card)?;
	let flags = &state.player(draft.player).this_turn;
	let blocked = flags.cant_play_cards
		|| (flags.cant_play_spells && card.card_type == CardType::Spell)
		|| (card.card_type == CardType::Spell && card.effect.is_none())
		|| !matches!(
			card.card_type,
			CardType::Unit | CardType::Gear | CardType::Spell
		);
	(!blocked).then_some(Playable {
		hidden_at: None,
		normal: true,
		ambush: false,
	})
}

/// Whether `card_object` may be played in `window`, and how (speed, Ambush, Hidden). Units,
/// gear and spells with an effect only.
pub(crate) fn playable(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card_object: ObjectId,
	window: &Decision,
) -> Option<Playable> {
	let card = pool.get(&state.object(card_object).card)?;
	let playable_type = match card.card_type {
		CardType::Unit | CardType::Gear => true,
		CardType::Spell => card.effect.is_some(),
		_ => false,
	};
	// "Opponents can't play spells (cards) this turn."
	let flags = &state.player(player).this_turn;
	if !playable_type
		|| flags.cant_play_cards
		|| (flags.cant_play_spells && card.card_type == CardType::Spell)
	{
		return None;
	}
	// rules: keyword.hidden. A card hidden on an earlier turn is played at Reaction speed, at
	// the battlefield it was hidden at; its optional costs are offered as from the hand.
	let hidden_at = match state.object(card_object).zone {
		Zone::Facedown(index) => Some(index),
		_ => None,
	};
	// rules: keyword.hidden-blocked. "Your opponents' [Hidden] cards can't be revealed here."
	if let Some(index) = hidden_at
		&& prohibited(pool, state, Act::RevealHidden, player, None, Some(index))
	{
		return None;
	}
	// rules: prohibition.named. "Opponents can't play spells with that name."
	if card.card_type == CardType::Spell
		&& prohibited(pool, state, Act::PlayNamed, player, Some(card_object), None)
	{
		return None;
	}
	// rules: prohibition.be-played. "I can't be played on your first, second, or third turns."
	if !card.prohibitions.is_empty()
		&& prohibited(pool, state, Act::BePlayed, player, Some(card_object), None)
	{
		return None;
	}
	let reaction = speed_allowed(window, Speed::Reaction);
	// rules: keyword.ambush. "I may be played to a battlefield where you control units, with
	// Reaction speed when played there."
	let ambush = hidden_at.is_none()
		&& card.card_type == CardType::Unit
		&& card.has_keyword(Keyword::Ambush)
		&& reaction;
	// rules: aura.hand. Its speed with what auras give it in hand ("… have [Action]").
	let speed = effective_card(pool, state, card_object).map_or(card.speed(), |card| card.speed());
	let normal = match hidden_at {
		Some(_) => reaction,
		None => speed_allowed(window, speed),
	};
	(normal || ambush).then_some(Playable {
		hidden_at,
		normal,
		ambush,
	})
}

/// rules: play.opened-here. The battlefields whose own "play … here" cost change opens them to
/// `card` (of `def`), played by `player`.
fn opened_here(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: ObjectId,
	def: &CardDef,
) -> Vec<u8> {
	if !pool.changes_costs() {
		return Vec::new();
	}
	board_cost_changes(pool, state)
		.iter()
		.filter(|(_, change)| change.of == CostOf::Play && change.here && change.opens)
		.filter(|(source, change)| {
			let side = static_side(state, *source);
			let fits = match change.whose {
				Side::Any => true,
				Side::Friendly => side == Some(player),
				Side::Enemy => side.is_some_and(|side| side != player),
			};
			fits && change.what.is_none_or(|what| what.fits(def))
				&& passes(pool, state, change.filter, card)
		})
		.filter_map(|(source, _)| battlefield_of(state, *source))
		.collect()
}

/// The Power it costs more to play `card` to the battlefield `index`, which its own words open
/// to it (rules: play.opened-here), as a host says it.
pub fn opened_power(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: ObjectId,
	index: u8,
) -> u32 {
	let opened = pool
		.get(&state.object(card).card)
		.is_some_and(|def| opened_here(pool, state, player, card, def).contains(&index));
	if !opened {
		return 0;
	}
	board_cost_changes(pool, state)
		.iter()
		.filter(|(source, change)| change.opens && battlefield_of(state, *source) == Some(index))
		.map(|(_, change)| change.power.max(0) as u32)
		.sum()
}

/// The battlefields an effect "at a battlefield" may choose: any, or "where you have units".
pub(super) fn battlefield_choices(
	pool: &CardPool,
	state: &GameState,
	effect: Option<&Effect>,
	player: PlayerId,
) -> Vec<Location> {
	let yours = effect.is_some_and(|effect| {
		effect.parts().iter().any(|part| {
			matches!(
				part,
				Effect::AtBattlefield {
					with_your_units: true,
					..
				}
			)
		})
	});
	let enemy = effect.is_some_and(|effect| {
		effect
			.parts()
			.iter()
			.any(|part| matches!(part, Effect::AtBattlefield { enemy: true, .. }))
	});
	(0..state.battlefields.len() as u8)
		.filter(|index| !enemy || enemy_battlefield(state, player, *index))
		.map(Location::Battlefield)
		.filter(|location| !yours || !units_of_at(pool, state, player, *location).is_empty())
		.collect()
}

/// Whether a combat between two other players is going on there: `player` can play no unit to it
/// (rule 464.2).
fn others_fight(state: &GameState, player: PlayerId, index: u8) -> bool {
	state.showdown.as_ref().is_some_and(|showdown| {
		showdown.battlefield == index
			&& showdown
				.combat
				.as_ref()
				.is_some_and(|combat| combat.attacker != player && combat.defender != player)
	})
}

/// The battlefield a spell on the chain was hidden at, when it was played from face down: what
/// it plays goes there (rules: hidden.plays-there).
pub(super) fn hidden_place(state: &GameState, item: &ChainItem) -> Option<u8> {
	item.here
		.filter(|_| item.ability.is_none() && state.object(item.card).from_facedown)
}

/// Where the controller of `item` may play a unit token with no place named: its base, or a
/// battlefield it controls where units can be played (rules: token.place); from a hidden spell,
/// the battlefield it was hidden at.
pub(crate) fn token_places(pool: &CardPool, state: &GameState, item: &ChainItem) -> Vec<Location> {
	let player = item.controller;
	if let Some(at) = hidden_place(state, item) {
		return (!units_forbidden_at(pool, state, player, at))
			.then_some(Location::Battlefield(at))
			.into_iter()
			.collect();
	}
	std::iter::once(Location::Base(player))
		.chain(
			state
				.battlefields
				.iter()
				.enumerate()
				.filter(|(index, battlefield)| {
					battlefield.controller == Some(player)
						&& !others_fight(state, player, *index as u8)
						&& !units_forbidden_at(pool, state, player, *index as u8)
				})
				.map(|(index, _)| Location::Battlefield(index as u8)),
		)
		.collect()
}

/// A card in the trash given [Flow] equal to its cost this turn (rules: keyword.flow).
pub(crate) fn given_flow(state: &GameState, card: ObjectId) -> bool {
	let name = Keyword::Flow.name();
	state
		.object(card)
		.turn_keywords
		.iter()
		.any(|keyword| keyword == name)
}

/// Whether a unit played by `draft` may pay Accelerate: its own, or "Friendly units played from
/// anywhere other than a player's hand have [Accelerate]." (rules: keyword.accelerate).
pub(super) fn may_accelerate(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	def: &CardDef,
) -> bool {
	if def.has_keyword(Keyword::Accelerate) {
		return true;
	}
	// "The next unit you play this turn has [Accelerate]." (rules: effect.next-has).
	if next_costs(pool, state, draft.player, draft.card)
		.iter()
		.any(|next| {
			next.keywords
				.iter()
				.any(|name| name == Keyword::Accelerate.name())
		}) {
		return true;
	}
	def.card_type == CardType::Unit
		&& !matches!(state.object(draft.card).zone, Zone::Hand(_))
		&& board_units(pool, state).into_iter().any(|unit| {
			unit != draft.card
				&& state.object(unit).controller == draft.player
				&& effective_card(pool, state, unit)
					.is_some_and(|card| card.has_keyword(Keyword::AccelerateNotFromHand))
		})
}

/// A card with [Flow] in the trash of a player who "may play cards from your trash": it is played
/// for its Flow cost or for its own, as the player chooses (rules: play.from-trash-any). So is
/// one given "[Flow] equal to its cost" this turn: it has two Flow costs.
pub(super) fn flow_or_own(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	let Some(card) = pool.get(&state.object(draft.card).card) else {
		return false;
	};
	draft.by_effect.is_none()
		&& card.flow.is_some()
		&& matches!(state.object(draft.card).zone, Zone::Trash(_))
		&& (permanent_has(pool, state, draft.player, Keyword::PlayFromTrash)
			|| given_flow(state, draft.card))
		&& (card.card_type == CardType::Spell || card.flow_if.is_some())
		&& card.flow_if.as_ref().is_none_or(|condition| {
			let facts = Facts {
				source: draft.card,
				it: None,
				from_hand: false,
				paid: false,
				shown: false,
			};
			holds(pool, state, draft.player, facts, condition)
		})
}

/// "If you've spent {4} or more to play a spell this turn, you may play me for [Mind].": a card
/// played from the hand, not by an effect, while its condition holds (rules: cost.alternative).
pub(super) fn alternative_allowed(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	arbiter_x_kernel::prof!("alternative_allowed");
	let Some(card) = pool.get(&state.object(draft.card).card) else {
		return false;
	};
	if flow_or_own(pool, state, draft) {
		return true;
	}
	card.alternative.is_some()
		&& draft.by_effect.is_none()
		&& matches!(state.object(draft.card).zone, Zone::Hand(_))
		&& card.alternative_if.as_ref().is_none_or(|condition| {
			let facts = Facts {
				source: draft.card,
				it: None,
				from_hand: true,
				paid: false,
				shown: false,
			};
			holds(pool, state, draft.player, facts, condition)
		})
}

/// The cards `player` may start playing from: hand, Champion Zone, spells with Flow in the trash
/// (rules: keyword.flow), cards hidden facedown on an earlier turn (rules: keyword.hidden).
pub(super) fn play_sources(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<ObjectId> {
	let flow_spells = state.player(player).trash.iter().filter(|id| {
		pool.get(&state.object(**id).card).is_some_and(|card| {
			(card.card_type == CardType::Spell
				&& (card.flow.is_some() || given_flow(state, **id)))
				// rules: play.from-trash. "[Legion] You may play me from your trash for …".
				|| (card.flow.is_some()
					&& card.flow_if.as_ref().is_some_and(|condition| {
						let facts = Facts {
							source: **id,
							it: None,
							from_hand: false,
							paid: false,
							shown: false,
						};
						holds(pool, state, player, facts, condition)
					}))
		})
	});
	// rules: play.permit. "Until your next Ending Phase, you may play that card."
	let permitted = state.permits.iter().filter_map(|(owner, card)| {
		(*owner == player && state.object(*card).zone == Zone::Banishment(player)).then_some(card)
	});
	let facedown = state.battlefields.iter().flat_map(|battlefield| {
		battlefield.facedown.iter().filter(|id| {
			let object = state.object(**id);
			object.owner == player
				&& object
					.hidden_turn
					.is_some_and(|turn| turn < state.turn.number)
		})
	});
	let mut sources: Vec<ObjectId> = state
		.player(player)
		.hand
		.iter()
		.chain(&state.player(player).champion_zone)
		.chain(flow_spells)
		.chain(permitted)
		.chain(facedown)
		.copied()
		.collect();
	// rules: play.from-trash-any. "You may play cards from your trash."
	if permanent_has(pool, state, player, Keyword::PlayFromTrash) {
		for card in &state.player(player).trash {
			if !sources.contains(card) {
				sources.push(*card);
			}
		}
	}
	sources
}

/// True if a unit of `player`'s on the board has `keyword` ("Friendly units may be played to
/// open battlefields.").
fn friend_has(pool: &CardPool, state: &GameState, player: PlayerId, keyword: Keyword) -> bool {
	pool.gives_play_places()
		&& board_units(pool, state).into_iter().any(|unit| {
			state.object(unit).controller == player
				&& effective_card(pool, state, unit).is_some_and(|card| card.has_keyword(keyword))
		})
}

/// Why a card is not offered to be played, for a host to say (it changes no rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyNot {
	/// Not a card that is played (a rune, a legend, a battlefield, a spell with no effect).
	NotPlayed,
	/// An effect forbids playing it now.
	Forbidden,
	/// Not at this moment: its speed, for the host to name what would be.
	Speed(Speed),
	/// Its cost can't be paid.
	Cost,
	/// It could be paid, but has nothing to choose or nowhere to go.
	NoChoice,
}

/// Why `card` is not among `play_choices` in this window (`None` when it is).
pub fn why_not_play(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: ObjectId,
	decision: &Decision,
) -> Option<WhyNot> {
	let def = pool.get(&state.object(card).card)?;
	let played = match def.card_type {
		CardType::Unit | CardType::Gear => true,
		CardType::Spell => def.effect.is_some(),
		_ => false,
	};
	if !played {
		return Some(WhyNot::NotPlayed);
	}
	let Some(how) = playable(pool, state, player, card, decision) else {
		let flags = &state.player(player).this_turn;
		let forbidden = flags.cant_play_cards
			|| (flags.cant_play_spells && def.card_type == CardType::Spell)
			|| (def.card_type == CardType::Spell
				&& prohibited(pool, state, Act::PlayNamed, player, Some(card), None))
			|| (!def.prohibitions.is_empty()
				&& prohibited(pool, state, Act::BePlayed, player, Some(card), None))
			|| matches!(state.object(card).zone, Zone::Facedown(index)
				if prohibited(pool, state, Act::RevealHidden, player, None, Some(index)));
		let speed = effective_card(pool, state, card).map_or(def.speed(), |card| card.speed());
		return Some(if forbidden {
			WhyNot::Forbidden
		} else {
			WhyNot::Speed(speed)
		});
	};
	let draft = PlayDraft::new(player, card);
	if feasible(pool, state, &draft, how) {
		return None;
	}
	let payable = play_affordable(pool, state, &draft);
	Some(if payable {
		WhyNot::NoChoice
	} else {
		WhyNot::Cost
	})
}

/// The cards `player` may start playing in this window: those with at least one way to finish
/// the play and pay for it (`Choice::Play`).
pub(crate) fn play_choices(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	decision: &Decision,
) -> Vec<Choice> {
	arbiter_x_kernel::prof!("play_choices");
	play_sources(pool, state, player)
		.into_iter()
		.filter(|&card| {
			playable(pool, state, player, card, decision)
				.is_some_and(|how| feasible(pool, state, &PlayDraft::new(player, card), how))
		})
		.map(|card| Choice::Play { card })
		.collect()
}

/// The next choice a draft needs (rules: play.steps, rule 355): location; each target in turn;
/// a move's destination; Accelerate; Repeat and its target; the additional cost. `None` once it
/// is complete.
pub(crate) fn next_step(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> Option<PlayStep> {
	arbiter_x_kernel::prof!("next_step");
	let card = pool.get(&state.object(draft.card).card)?;
	// rules: cost.action. What the cost acts on first, when the rest reads it.
	if card.has_keyword(Keyword::CostFirst) && cost_open(card, draft) {
		return Some(PlayStep::CostAction);
	}
	// rules: filter.or-paid. An additional cost its targets read, first too.
	if card.has_keyword(Keyword::CostFirst)
		&& card.additional.is_some()
		&& card.additional_if.is_none()
		&& draft.additional.is_none()
	{
		return Some(PlayStep::Additional);
	}
	match card.card_type {
		CardType::Unit | CardType::Gear => {
			if (card.name_tag || card.name_spell || !card.gains_tag.is_empty())
				&& draft.named_tag.is_none()
			{
				return Some(PlayStep::NameTag);
			}
			if draft.to.is_none() {
				return Some(PlayStep::Location);
			}
			if card.card_type == CardType::Unit
				&& may_accelerate(pool, state, draft, card)
				&& draft.accelerate.is_none()
			{
				return Some(PlayStep::Accelerate);
			}
		}
		CardType::Spell => {
			// rules: play.mode. "Choose one —" first: its modes are the spell's instruction.
			if let Some(Effect::Choose { count, .. }) = &card.effect
				&& draft.modes.len() < *count as usize
			{
				return Some(PlayStep::Mode);
			}
			let effect = card.effect.as_ref()?.mode(&draft.modes)?;
			if effect.player_choice().is_some() && draft.chosen_player.is_none() {
				return Some(PlayStep::Player);
			}
			let slots = effect.slots().len();
			if draft.targets.len() < slots {
				return Some(PlayStep::Target {
					slot: draft.targets.len() as u8,
				});
			}
			if place_open(&effect, draft) {
				return Some(PlayStep::Destination);
			}
			// rules: keyword.repeat. Each Repeat cost in turn; a paid one asks its own mode and
			// targets before the next cost.
			if let Some(last) = draft.repeats.last() {
				if let Some(Effect::Choose { count, .. }) = &card.effect
					&& last.modes.len() < *count as usize
				{
					return Some(PlayStep::Mode);
				}
				// Not modal: the same instruction as the spell's.
				let modal = match &card.effect {
					Some(modal @ Effect::Choose { .. }) => Some(modal.mode(&last.modes)),
					_ => None,
				};
				let again = modal.unwrap_or_else(|| Some(effect.clone()));
				if last.targets.len() < again.as_ref().map_or(0, |effect| effect.slots().len()) {
					return Some(PlayStep::RepeatTarget);
				}
				if again.is_some_and(|effect| place_open(&effect, &draft.asked())) {
					return Some(PlayStep::Destination);
				}
			}
			if draft.repeat.len() < repeat_costs(pool, state, draft).len() {
				return Some(PlayStep::Repeat);
			}
		}
		_ => return None,
	}
	if card.show_off.is_some() && draft.shown.is_none() {
		return Some(PlayStep::ShowOff);
	}
	if cost_open(card, draft) {
		return Some(PlayStep::CostAction);
	}
	// rules: cost.additional-if. "If you've played a spell this turn, you may pay …".
	let offered = card.additional_if.as_ref().is_none_or(|condition| {
		let facts = Facts {
			source: draft.card,
			it: None,
			from_hand: false,
			paid: false,
			shown: false,
		};
		holds(pool, state, draft.player, facts, condition)
	});
	if card.additional.is_some() && draft.additional.is_none() && offered {
		return Some(PlayStep::Additional);
	}
	// rules: cost.any-amount. "As an additional cost to play this, pay any amount of Power."
	if card.any_power && draft.amount.is_none() {
		return Some(PlayStep::Amount);
	}
	if draft.alternative.is_none() && alternative_allowed(pool, state, draft) {
		return Some(PlayStep::Alternative);
	}
	if card.card_type == CardType::Spell
		&& draft.by_effect.is_none()
		&& let Some((_, cost)) = spell_exhaust(pool, state, draft.player)
	{
		if draft.exhaust.is_none() {
			return Some(PlayStep::Exhaust);
		}
		if draft.exhaust == Some(true) && draft.exhausted.len() < cost.units as usize {
			return Some(PlayStep::ExhaustUnit);
		}
	}
	None
}

/// Whether `effect` still asks where: a move's destination, or the battlefield it is about.
fn place_open(effect: &Effect, draft: &PlayDraft) -> bool {
	// "Move a friendly unit, then move an enemy unit.": one destination per move, each for the
	// unit it moves (rule 355.4).
	if effect.chooses_destination() && draft.destination_unit(Some(effect)).is_some() {
		return true;
	}
	// "… then play a Bomb gear token to a battlefield": after the moves' destinations.
	let answered = usize::from(draft.to.is_some()) + draft.later_to.len();
	effect.chooses_battlefield()
		&& if effect.battlefield_apart() {
			answered == effect.destination_slots().len()
		} else {
			draft.to.is_none()
		}
}

/// The legend of `player` whose "exhaust me and three friendly units" cost applies to their
/// spells, and that cost (rules: cost.exhaust-units).
pub(crate) fn spell_exhaust(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
) -> Option<(ObjectId, crate::cards::SpellExhaust)> {
	state.player(player).legend_zone.iter().find_map(|legend| {
		pool.get(&state.object(*legend).card)
			.and_then(|def| def.spell_exhaust)
			.map(|cost| (*legend, cost))
	})
}

/// Can this play still pay its legend's exhaust cost: a spell not played by an effect, the
/// legend ready, and enough ready friendly units?
pub(super) fn exhaust_payable(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	arbiter_x_kernel::prof!("exhaust_payable");
	draft.by_effect.is_none()
		&& pool
			.get(&state.object(draft.card).card)
			.is_some_and(|card| card.card_type == CardType::Spell)
		&& spell_exhaust(pool, state, draft.player).is_some_and(|(legend, cost)| {
			!state.object(legend).exhausted
				&& exhaust_candidates(pool, state, draft).len() >= cost.units as usize
		})
}

/// The ready friendly units the exhaust cost may still take, chosen in any order.
pub(super) fn exhaust_candidates(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
) -> Vec<ObjectId> {
	board_units(pool, state)
		.into_iter()
		.filter(|unit| {
			let object = state.object(*unit);
			object.controller == draft.player
				&& !object.exhausted
				&& !draft.exhausted.contains(unit)
		})
		.collect()
}

/// The action a play's cost does: its additional cost's, or its repeat's once repeated.
pub(super) fn draft_cost_action<'a>(
	card: &'a CardDef,
	draft: &PlayDraft,
) -> Option<&'a crate::cards::CostAction> {
	card.cost_action.as_ref().or(if draft.repeated() {
		card.repeat_action.as_ref()
	} else {
		None
	})
}

/// Whether the draft's cost action still asks for an object: none chosen yet, or "any number"
/// and the player has not stopped (rules: cost.any-number).
pub(super) fn cost_open(card: &CardDef, draft: &PlayDraft) -> bool {
	draft_cost_action(card, draft).is_some_and(|cost| match draft.cost_object {
		None => true,
		Some(None) => false,
		Some(Some(_)) => cost.any_number && !draft.cost_done,
	})
}

/// Whether a card is of a kind (`None`: any card).
pub(super) fn of_kind(def: &CardDef, what: Option<Chooses>) -> bool {
	match what {
		None => true,
		Some(Chooses::Unit) => def.card_type == CardType::Unit,
		Some(Chooses::Gear) => def.is_gear(),
		Some(Chooses::Equipment) => def.card_type == CardType::Gear,
		Some(Chooses::UnitOrGear) => matches!(def.card_type, CardType::Unit | CardType::Gear),
		Some(Chooses::Spell) => def.card_type == CardType::Spell,
		Some(_) => false,
	}
}

/// The cards `player` may show off as it plays `card` (rules: keyword.show-off): one of their
/// hand or another friendly unit or gear on the board, of the kind and passing the filter.
pub(super) fn show_off_cards(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: ObjectId,
	show: crate::cards::ShowOff,
) -> Vec<ObjectId> {
	let mut cards = state.player(player).hand.clone();
	cards.extend(
		board_objects(pool, state)
			.into_iter()
			.filter(|id| state.object(*id).controller == player),
	);
	cards.retain(|id| {
		*id != card
			&& pool
				.get(&state.object(*id).card)
				.is_some_and(|def| of_kind(def, show.what))
			&& show
				.filter
				.is_none_or(|filter| passes(pool, state, filter, *id))
	});
	cards
}

/// Whether the targets a draft chose already say which battlefield it is for: only one is left
/// to choose (`chosen_battlefield`).
pub(super) fn battlefield_given(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	let asked = draft.asked();
	pool.get(&state.object(draft.card).card)
		.and_then(|card| card.effect.as_ref()?.mode(&asked.modes))
		.is_some_and(|effect| {
			effect.chooses_battlefield()
				&& chosen_battlefield(state, &effect.slots(), &asked.targets).is_some()
		})
}

/// The battlefield of the first target chosen "there" ("damage split among units at a single
/// battlefield"; rules: effect.at-battlefield).
fn chosen_battlefield(
	state: &GameState,
	slots: &[crate::cards::TargetSlot],
	chosen: &[Option<ObjectId>],
) -> Option<Zone> {
	slots
		.iter()
		.zip(chosen)
		.filter(|(slot, _)| slot.kind.here())
		.find_map(|(_, target)| *target)
		.map(|target| place_of(state, target))
		.filter(|place| matches!(place, Zone::Battlefield(_)))
}

/// The objects target slot `index` of `effect` may choose, after the targets `chosen` before it
/// (and `None` if the slot is optional). A later slot is never an earlier target again, unless it
/// may be the same ("Do this 2 times"); one "at the same battlefield" goes with the first.
pub(super) fn slot_targets(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	effect: &Effect,
	chosen: &[Option<ObjectId>],
	index: usize,
	here: Option<u8>,
) -> Vec<Option<ObjectId>> {
	arbiter_x_kernel::prof!("slot_targets");
	let slots = effect.slots();
	let Some(slot) = slots.get(index) else {
		return Vec::new();
	};
	// "Up to N": once one is left out, so are the rest.
	if slot.group && chosen.last() == Some(&None) {
		return vec![None];
	}
	// rules: keyword.level. Below its level, the instruction chooses nothing.
	if slot.level > state.player(player).xp {
		return vec![None];
	}
	let mut targets = valid_targets(pool, state, player, slot.kind);
	if slot.kind.here() {
		// rules: effect.at-battlefield. The first one chosen "there" says which battlefield.
		let there = chosen_battlefield(state, &slots, chosen);
		targets.retain(|id| {
			let place = place_of(state, *id);
			matches!(place, Zone::Battlefield(_)) && there.is_none_or(|there| there == place)
		});
	}
	if let Some(filter) = slot.filter {
		targets.retain(|id| passes(pool, state, filter, *id));
	}
	// "Move up to 2 friendly units to base": not one that is there (rule 355.4.a).
	if let Some(to) = slot.arrives {
		leave_out_arrived(state, to, here, &mut targets);
	}
	// A hidden spell chooses units and gear at its battlefield, except a target its own words
	// put elsewhere ("at another location", "at a different location"; rules:
	// hidden.here-exempt).
	if let Some(at) = here
		&& slot.kind.place != TargetPlace::Elsewhere
		&& slot.pairing != Pairing::OtherLocation
	{
		targets.retain(|id| slot.kind.spell() || place_of(state, *id) == Zone::Battlefield(at));
	}
	if index > 0 {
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
	let mut out: Vec<Option<ObjectId>> = targets.into_iter().map(Some).collect();
	if slot.optional || ((slot.level > 0 || slot.group) && out.is_empty()) {
		out.push(None);
	}
	out
}

/// The possible answers to `step`, before checking that the play can still be finished.
pub(super) fn step_answers(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	step: PlayStep,
	how: Playable,
) -> Vec<PlayAnswer> {
	arbiter_x_kernel::prof!("step_answers");
	let player = draft.player;
	let Some(card) = pool.get(&state.object(draft.card).card) else {
		return Vec::new();
	};
	// A repeat's destination is asked for its own targets.
	let asked = match step {
		PlayStep::Destination => draft.asked(),
		_ => std::borrow::Cow::Borrowed(draft),
	};
	let draft = &*asked;
	let effect = card
		.effect
		.as_ref()
		.and_then(|effect| effect.mode(&draft.modes));
	let effect = effect.as_deref();
	match step {
		PlayStep::Location => {
			let mut locations = Vec::new();
			match card.card_type {
				// rules: play.adds-battlefield. It enters the battlefield it adds: the location
				// asked is only its base.
				CardType::Unit if adds_battlefield(pool, state, card).is_some() => {
					locations.push(Location::Base(player));
				}
				CardType::Unit => {
					// "The next unit you play this turn (even from face down) can be played to any
					// battlefield."
					let anywhere = state.player(player).this_turn.play_anywhere || draft.anywhere;
					if let Some(at) = how.hidden_at {
						for index in 0..state.battlefields.len() as u8 {
							if index == at || anywhere {
								locations.push(Location::Battlefield(index));
							}
						}
					} else {
						// "… plays it to any battlefield": not to the base.
						if how.normal && !draft.anywhere {
							locations.push(Location::Base(player));
						}
						for (index, battlefield) in state.battlefields.iter().enumerate() {
							let location = Location::Battlefield(index as u8);
							let held = how.normal
								&& battlefield.controller == Some(player)
								&& !others_fight(state, player, index as u8);
							let ambushed = how.ambush
								&& !units_of_at(pool, state, player, location).is_empty();
							// rules: keyword.ambush. "I can be played to a battlefield where
							// there are enemy units", at either speed it may be played at.
							let to_enemies = card.has_keyword(Keyword::PlayToEnemies)
								&& units_at(pool, state, location)
									.iter()
									.any(|unit| state.object(*unit).controller != player);
							// rules: keyword.play-to-open. "You may play me to an open
							// battlefield": no controller and no unit there.
							let to_open = (card.has_keyword(Keyword::PlayToOpen)
								|| friend_has(pool, state, player, Keyword::UnitsPlayToOpen))
								&& battlefield.controller.is_none()
								&& units_at(pool, state, location).is_empty();
							// "You may play me to an occupied enemy battlefield": an opponent
							// controls it and has units there.
							let to_enemy_held = card.has_keyword(Keyword::PlayToOccupiedEnemy)
								&& battlefield
									.controller
									.is_some_and(|controller| controller != player)
								&& units_at(pool, state, location).iter().any(|unit| {
									Some(state.object(*unit).controller) == battlefield.controller
								});
							// rules: play.to-attacked. "I can be played to a battlefield you're
							// attacking."
							let to_attacked = card.has_keyword(Keyword::PlayToAttacked)
								&& state.showdown.as_ref().is_some_and(|showdown| {
									showdown.battlefield == index as u8
										&& showdown
											.combat
											.as_ref()
											.is_some_and(|combat| combat.attacker == player)
								});
							// rules: play.to-lone-enemy. "… an occupied battlefield if an enemy unit
							// is alone there": an opponent has exactly one unit there.
							let to_lone = (card.has_keyword(Keyword::PlayToLoneEnemy)
								|| friend_has(pool, state, player, Keyword::UnitsPlayToLoneEnemy))
								&& state.players.iter().any(|other| {
									other.id != player
										&& units_of_at(pool, state, other.id, location).len() == 1
								});
							if held
								|| to_attacked
								|| ambushed
								|| to_enemies
								|| to_open
								|| to_enemy_held
								|| to_lone
								|| anywhere
							{
								locations.push(location);
							}
						}
					}
				}
				// rules: keyword.deploy. "Play this only to a battlefield", any of them (rule
				// 830.1.b.1). Hidden Deploy gear stays at its battlefield.
				CardType::Gear if card.has_keyword(Keyword::Deploy) => {
					for index in 0..state.battlefields.len() as u8 {
						if how.hidden_at.is_none_or(|at| at == index) {
							locations.push(Location::Battlefield(index));
						}
					}
				}
				// A gear played from facedown enters at that battlefield (rules 152.2 and
				// 811.1.d.1.a); unattached, it is recalled at the next cleanup (rules: cleanup,
				// step 5).
				CardType::Gear => locations.push(match how.hidden_at {
					Some(at) => Location::Battlefield(at),
					None => Location::Base(player),
				}),
				_ => {}
			}
			// rules: play.opened-here. "Any player may pay [Rainbow][Rainbow] as an additional cost
			// to play a Dragon. If they do, they play it to this battlefield."
			if card.card_type == CardType::Unit && how.normal && how.hidden_at.is_none() {
				for index in opened_here(pool, state, player, draft.card, card) {
					let location = Location::Battlefield(index);
					if !locations.contains(&location) {
						locations.push(location);
					}
				}
			}
			// rules: play.by-effect. "… to a battlefield you control".
			if draft.to_yours {
				locations.retain(|location| match location {
					Location::Battlefield(index) => {
						state.battlefields[*index as usize].controller == Some(player)
					}
					Location::Base(_) => false,
				});
			}
			// rules: play.only-conquered. "Play me only to a battlefield you conquered this turn."
			if card.has_keyword(Keyword::OnlyToConquered) {
				let conquered = &state.player(player).this_turn.conquered_at;
				locations.retain(
					|location| matches!(location, Location::Battlefield(index) if conquered.contains(index)),
				);
			}
			if card.card_type == CardType::Unit && how.hidden_at.is_none() {
				// rules: play.by-effect. "… you may play it here".
				let also = draft.also.map(Location::Battlefield);
				// rules: play.to-cost-place. "You may play me to its battlefield".
				let cost_place = draft
					.cost_object
					.flatten()
					.filter(|_| card.has_keyword(Keyword::PlayToCostPlace))
					.and_then(|object| battlefield_of(state, object))
					.map(Location::Battlefield);
				for location in also.into_iter().chain(cost_place) {
					if !locations.contains(&location) {
						locations.push(location);
					}
				}
				// "… back to the same location or to their base".
				if draft.only_also {
					locations.retain(|location| {
						Some(*location) == also || matches!(location, Location::Base(_))
					});
				}
			}
			// rules: play.forbidden-here. "Units can't be played here."
			if card.card_type == CardType::Unit {
				locations.retain(|location| match location {
					Location::Battlefield(index) => {
						!units_forbidden_at(pool, state, player, *index)
					}
					Location::Base(_) => true,
				});
			}
			locations.into_iter().map(PlayAnswer::To).collect()
		}
		PlayStep::Target { slot } => match effect {
			Some(effect) => {
				// rules: filter.or-paid. The additional cost paid: any target of that kind.
				let effect = match effect {
					Effect::Where { filter, effect }
						if filter.or_paid && draft.additional == Some(true) =>
					{
						effect
					}
					effect => effect,
				};
				let mut targets = slot_targets(
					pool,
					state,
					player,
					effect,
					&draft.targets,
					slot as usize,
					how.hidden_at,
				);
				// rules: filter.within-cost. "no more Energy and no more Power than the killed
				// unit": than the object of the cost action.
				let within = effect
					.slots()
					.get(slot as usize)
					.is_some_and(|slot| slot.filter.is_some_and(|filter| filter.within_cost));
				if within {
					let limit = draft
						.cost_object
						.flatten()
						.and_then(|object| pool.get(&state.object(object).card))
						.map(|def| (def.energy_cost, def.power_cost));
					targets.retain(|target| {
						let def = target.and_then(|target| pool.get(&state.object(target).card));
						match (def, limit) {
							(Some(def), Some((energy, power))) => {
								def.energy_cost <= energy && def.power_cost <= power
							}
							_ => false,
						}
					});
				}
				targets.into_iter().map(PlayAnswer::Target).collect()
			}
			None => Vec::new(),
		},
		// rules: keyword.repeat. The repeat has its own targets (they may be the same), for its
		// own mode if the spell has modes.
		PlayStep::RepeatTarget => {
			let Some(repeat) = draft.repeats.last() else {
				return Vec::new();
			};
			let modal = card
				.effect
				.as_ref()
				.filter(|effect| matches!(effect, Effect::Choose { .. }))
				.and_then(|effect| effect.mode(&repeat.modes));
			match modal.as_deref().or(effect) {
				Some(effect) => slot_targets(
					pool,
					state,
					player,
					effect,
					&repeat.targets,
					repeat.targets.len(),
					how.hidden_at,
				)
				.into_iter()
				.map(PlayAnswer::Target)
				.collect(),
				None => Vec::new(),
			}
		}
		// "Move an enemy unit.": a destination for its target (rule 355.4).
		PlayStep::Destination => match draft.destination_unit(effect) {
			Some(unit)
				if !effect.is_some_and(Effect::chooses_battlefield)
					|| effect.is_some_and(Effect::battlefield_apart) =>
			{
				let rule = effect.map_or(MoveTo::Chosen, Effect::destination_rule);
				// "… to a single location": one that none of them is at (rule 355.4.a).
				let nth = match draft.to {
					None => 0,
					Some(_) => 1 + draft.later_to.len(),
				};
				let others = effect.map_or(Vec::new(), |effect| {
					moved_together(effect, &draft.targets, nth)
				});
				// "a unit at a different location": a hidden spell brings it to its battlefield.
				let only = how
					.hidden_at
					.map(Location::Battlefield)
					.filter(|at| place_of(state, unit) != at.zone());
				effect_destinations(pool, state, unit, rule, draft.player)
					.into_iter()
					.filter(|to| only.is_none_or(|only| *to == only))
					.filter(|to| {
						others.iter().all(|other| {
							*other == unit
								|| effect_destinations(pool, state, *other, rule, draft.player)
									.contains(to)
						})
					})
					.map(PlayAnswer::To)
					.collect()
			}
			// "… at a battlefield": any of them ("where you have units": those).
			_ if effect.is_some_and(Effect::chooses_battlefield) => {
				let there = effect
					.and_then(|effect| chosen_battlefield(state, &effect.slots(), &draft.targets));
				battlefield_choices(pool, state, effect, draft.player)
					.into_iter()
					.filter(|place| there.is_none_or(|there| there == place.zone()))
					// rules: hidden.plays-there. The battlefield a hidden spell chooses is its own.
					.filter(|place| {
						how.hidden_at
							.is_none_or(|at| *place == Location::Battlefield(at))
					})
					.map(PlayAnswer::To)
					.collect()
			}
			_ => Vec::new(),
		},
		PlayStep::Accelerate | PlayStep::Repeat | PlayStep::Additional | PlayStep::Alternative => {
			vec![PlayAnswer::Pay(true), PlayAnswer::Pay(false)]
		}
		// The legend must be ready, and enough ready friendly units there.
		PlayStep::Exhaust => {
			if exhaust_payable(pool, state, draft) {
				vec![PlayAnswer::Pay(false), PlayAnswer::Pay(true)]
			} else {
				vec![PlayAnswer::Pay(false)]
			}
		}
		PlayStep::ExhaustUnit => exhaust_candidates(pool, state, draft)
			.into_iter()
			.map(|unit| PlayAnswer::Target(Some(unit)))
			.collect(),
		// None first: showing off costs nothing, and the cheapest answer is tried first.
		PlayStep::ShowOff => match card.show_off {
			Some(show) => std::iter::once(PlayAnswer::Target(None))
				.chain(
					show_off_cards(pool, state, player, draft.card, show)
						.into_iter()
						.map(|card| PlayAnswer::Target(Some(card))),
				)
				.collect(),
			None => Vec::new(),
		},
		// rules: cost.action. Not paying first (the cheapest), then the objects it may act on.
		PlayStep::CostAction => match draft_cost_action(card, draft) {
			Some(cost) => {
				// "kill a friendly [Mighty] unit": the action's own filter too.
				let filter = cost.action.filter();
				let objects = match &cost.action {
					// "You may exhaust your legend as an additional cost": a ready one.
					Effect::ExhaustLegend => state
						.player(player)
						.legend_zone
						.iter()
						.copied()
						.filter(|legend| !state.object(*legend).exhausted)
						.collect(),
					action => action.target().map_or(Vec::new(), |kind| {
						targets_at(pool, state, player, kind, None, draft.card)
					}),
				};
				// "exhaust a friendly unit": what is exhausted to pay must be ready.
				let ready_only = matches!(cost.action, Effect::Exhaust { .. });
				// rules: cost.any-number. After the first, "no more" is always an answer.
				let more = draft.cost_object.is_some();
				(cost.optional || more)
					.then_some(PlayAnswer::Target(None))
					.into_iter()
					.chain(
						objects
							.into_iter()
							.filter(|object| {
								*object != draft.card
									&& !(ready_only && state.object(*object).exhausted)
									&& !draft.cost_objects().any(|chosen| chosen == *object)
									&& filter
										.is_none_or(|filter| passes(pool, state, filter, *object))
							})
							.map(|object| PlayAnswer::Target(Some(object))),
					)
					.collect()
			}
			None => Vec::new(),
		},
		// Different modes, in any order ("Choose two —"); a repeat's own, not one taken
		// before if "Choose one you haven't already chosen" (rules: keyword.repeat).
		PlayStep::Mode => match &card.effect {
			Some(Effect::Choose { one, fresh, .. }) => {
				let current = draft
					.repeats
					.last()
					.map_or(&draft.modes, |repeat| &repeat.modes);
				(0..one.len() as u8)
					.filter(|mode| !current.contains(mode))
					.filter(|mode| !*fresh || !draft.taken_modes().any(|taken| taken == *mode))
					.map(PlayAnswer::Mode)
					.collect()
			}
			_ => Vec::new(),
		},
		PlayStep::Amount => (0..=ANY_AMOUNT).map(PlayAnswer::Mode).collect(),
		PlayStep::NameTag if card.name_spell => pool
			.spell_names()
			.into_iter()
			.map(PlayAnswer::Tag)
			.collect(),
		PlayStep::NameTag if !card.gains_tag.is_empty() => card
			.gains_tag
			.iter()
			.cloned()
			.map(PlayAnswer::Tag)
			.collect(),
		PlayStep::NameTag => pool.tags().into_iter().map(PlayAnswer::Tag).collect(),
		PlayStep::Player => match effect.and_then(Effect::player_choice) {
			Some(side) => choosable_players(state, player, side)
				.into_iter()
				.map(PlayAnswer::Player)
				.collect(),
			None => Vec::new(),
		},
	}
}

/// The most Power a "pay any amount of Power" cost is offered.
const ANY_AMOUNT: u8 = 20;

/// The draft with `answer` given to `step`.
pub(super) fn with_answer(draft: &PlayDraft, step: PlayStep, answer: PlayAnswer) -> PlayDraft {
	arbiter_x_kernel::prof!("with_answer");
	let mut next = draft.clone();
	match (step, answer) {
		(PlayStep::Destination, PlayAnswer::To(to)) if !next.repeats.is_empty() => {
			if let Some(repeat) = next.repeats.last_mut() {
				repeat.to.push(to);
			}
		}
		(PlayStep::Destination, PlayAnswer::To(to)) if next.to.is_some() => next.later_to.push(to),
		(PlayStep::Location | PlayStep::Destination, PlayAnswer::To(to)) => next.to = Some(to),
		(PlayStep::Target { .. }, PlayAnswer::Target(target)) => next.targets.push(target),
		(PlayStep::RepeatTarget, PlayAnswer::Target(target)) => {
			if let Some(repeat) = next.repeats.last_mut() {
				repeat.targets.push(target);
			}
		}
		(PlayStep::Accelerate, PlayAnswer::Pay(pay)) => next.accelerate = Some(pay),
		(PlayStep::Repeat, PlayAnswer::Pay(pay)) => {
			next.repeat.push(pay);
			if pay {
				next.repeats.push(crate::state::Repeat::default());
			}
		}
		(PlayStep::Additional, PlayAnswer::Pay(pay)) => next.additional = Some(pay),
		(PlayStep::Alternative, PlayAnswer::Pay(pay)) => next.alternative = Some(pay),
		(PlayStep::Player, PlayAnswer::Player(player)) => next.chosen_player = Some(player),
		(PlayStep::ShowOff, PlayAnswer::Target(card)) => next.shown = Some(card),
		// rules: cost.any-number. Asked again: one more object, or no more.
		(PlayStep::CostAction, PlayAnswer::Target(object)) => match (next.cost_object, object) {
			(None, object) => next.cost_object = Some(object),
			(Some(_), Some(object)) => next.cost_more.push(object),
			(Some(_), None) => next.cost_done = true,
		},
		(PlayStep::Mode, PlayAnswer::Mode(mode)) => match next.repeats.last_mut() {
			Some(repeat) => repeat.modes.push(mode),
			None => next.modes.push(mode),
		},
		(PlayStep::NameTag, PlayAnswer::Tag(tag)) => next.named_tag = Some(tag),
		(PlayStep::Amount, PlayAnswer::Mode(amount)) => next.amount = Some(amount),
		(PlayStep::Exhaust, PlayAnswer::Pay(pay)) => next.exhaust = Some(pay),
		(PlayStep::ExhaustUnit, PlayAnswer::Target(Some(unit))) => next.exhausted.push(unit),
		_ => {}
	}
	next
}

/// Whether a draft can still be finished and paid for. A draft's cost only grows as it is
/// completed (Deflect, optional costs), so its cost so far is a lower bound, and where the
/// answers of a step don't change what later steps may choose, only the cheapest is tried.
pub(super) fn feasible(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	how: Playable,
) -> bool {
	arbiter_x_kernel::prof!("feasible");
	feasible_within(pool, state, draft, how, &mut MOST_DRAFTS.clone())
}

/// `feasible`, with `left` more drafts to look at. With none left it says no; a draft it said
/// yes to still has a way then: each next one is searched from the start of the count.
fn feasible_within(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	how: Playable,
	left: &mut u32,
) -> bool {
	if *left == 0 {
		return false;
	}
	*left -= 1;
	// rules: cost.xp. "You may spend 3 XP as an additional cost": only with that much XP.
	if draft.additional == Some(true)
		&& pool
			.get(&state.object(draft.card).card)
			.is_some_and(|card| card.additional_xp > state.player(draft.player).xp)
	{
		return false;
	}
	// rules: cost.action. Paying an action cost may lower the price ("If you do, I cost {2}
	// less"): until it is chosen, the cost so far is no lower bound.
	// rules: cost.xp. "You may spend 3 XP as an additional cost to play me. If you do, I cost
	// {3} less": the optional cost may be what makes it payable.
	let paid_discount = pool
		.get(&state.object(draft.card).card)
		.is_some_and(|card| {
			card.additional.is_some()
				&& card
					.discounts
					.iter()
					.any(|discount| discount.condition.is_some())
		});
	let cost_may_drop = (draft.additional.is_none() && paid_discount)
		|| pool
			.get(&state.object(draft.card).card)
			.is_some_and(|card| card.cost_action.is_some() && cost_open(card, draft))
			|| (draft.exhaust.is_none() && exhaust_payable(pool, state, draft))
		// rules: cost.alternative. "You may play me for [Mind]": not chosen yet.
		|| (draft.alternative.is_none() && alternative_allowed(pool, state, draft))
		// "The first unit or gear they play here costs {1} less": where it goes is not chosen.
		|| (draft.to.is_none()
			&& pool
				.get(&state.object(draft.card).card)
				.is_some_and(|card| matches!(card.card_type, CardType::Unit | CardType::Gear))
			&& location_discounts(pool, state));
	let payable = play_affordable(pool, state, draft);
	// "Your spells that choose me cost {1} or [Rainbow] less": a target may still lower it.
	let by_target = !payable && target_discounts(pool, state, draft);
	let step = next_step(pool, state, draft);
	let cost_may_drop = cost_may_drop
		|| (by_target
			&& matches!(
				step,
				Some(PlayStep::Target { .. } | PlayStep::RepeatTarget | PlayStep::Mode)
			));
	if !payable && !cost_may_drop {
		return false;
	}
	let Some(step) = step else {
		return true;
	};
	let mut answers = step_answers(pool, state, draft, step, how);
	// Where Deflect is ignored: read once for all the answers, and only for targets.
	let ignored_at = if answers
		.iter()
		.any(|answer| matches!(answer, PlayAnswer::Target(Some(_))))
	{
		deflect_ignored(pool, state, draft.player)
	} else {
		Vec::new()
	};
	// No target first: it leaves the most open ("any number of units … to a single location").
	let extra = |answer: &PlayAnswer| match answer {
		PlayAnswer::Target(Some(target)) => (
			deflect_of(pool, state, draft.player, &ignored_at, *target),
			true,
		),
		PlayAnswer::Pay(true) => (1, true),
		_ => (0, false),
	};
	answers.sort_by_cached_key(extra);
	// A target may make it cheaper ("Your spells that choose me cost {1} less"): the cheapest
	// answer first, so only that one is tried.
	if by_target && matches!(step, PlayStep::Target { .. } | PlayStep::RepeatTarget) {
		answers.sort_by_cached_key(|answer| {
			play_cost(pool, state, &with_answer(draft, step, answer.clone()))
				.map_or(u32::MAX, |cost| cost.0 + cost.1.len() as u32)
		});
	}
	// Later targets that must differ from this one, or go with it: every answer is tried.
	let linked = match step {
		PlayStep::Target { slot } => pool
			.get(&state.object(draft.card).card)
			.and_then(|card| card.effect.as_ref())
			.and_then(|effect| effect.mode(&draft.modes))
			.is_some_and(|effect| {
				// Where one unit may go, another may not.
				(effect.chooses_destination() && !effect.slots()[slot as usize].group)
					|| effect
						.slots()
						.iter()
						.skip(slot as usize + 1)
						.any(|later| later.pairing != Pairing::MaySame && !later.optional)
			}),
		// Where one unit may go, another may not.
		PlayStep::RepeatTarget => {
			let asked = draft.asked();
			pool.get(&state.object(draft.card).card)
				.and_then(|card| card.effect.as_ref())
				.and_then(|effect| effect.mode(&asked.modes))
				.is_some_and(|effect| effect.chooses_destination())
		}
		// Paying it may make the card cheaper, each mode chooses its own, and the units exhausted
		// leave fewer for the rest: every answer is tried.
		// The alternative cost may be the only one that can be paid.
		PlayStep::CostAction | PlayStep::Mode | PlayStep::Exhaust | PlayStep::Alternative => true,
		// Some locations make it cheaper.
		PlayStep::Location => location_discounts(pool, state),
		PlayStep::Additional => paid_discount,
		_ => false,
	};
	// rules: cost.any-number. One more object only makes it cheaper: the most are tried.
	if step == PlayStep::CostAction && draft.cost_object.is_some() {
		answers.reverse();
		answers.truncate(1);
	}
	// rules: cost.any-number. Counted only ("for each killed this way"), the first object is
	// any of them: the most are taken after it, so every first one ends with the same cost.
	let any_first = step == PlayStep::CostAction
		&& draft.cost_object.is_none()
		&& pool
			.get(&state.object(draft.card).card)
			.is_some_and(|card| {
				draft_cost_action(card, draft).is_some_and(|cost| cost.any_number)
					&& !card.discounts.iter().any(|discount| {
						matches!(discount.per, Some(Count::CostEnergy | Count::CostPower))
					})
			});
	if any_first {
		let mut taken = false;
		answers.retain(|answer| match answer {
			PlayAnswer::Target(Some(_)) => !std::mem::replace(&mut taken, true),
			_ => true,
		});
	}
	if !linked {
		answers.truncate(1);
	}
	answers
		.into_iter()
		.any(|answer| feasible_within(pool, state, &with_answer(draft, step, answer), how, left))
}

/// The answers a player may give to the draft's next step: those that leave a way to finish the
/// play and pay for it.
pub(crate) fn play_answers(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
) -> Option<(PlayStep, Vec<PlayAnswer>)> {
	arbiter_x_kernel::prof!("play_answers");
	let how = draft_playable(pool, state, draft)?;
	let step = next_step(pool, state, draft)?;
	let answers = step_answers(pool, state, draft, step, how)
		.into_iter()
		.filter(|answer| feasible(pool, state, &with_answer(draft, step, answer.clone()), how))
		.collect();
	Some((step, answers))
}

/// The chain item an instruction sees: its written target kinds (`kinds`) take, in order, the
/// next chosen target (`cursor` into `target` and `later_targets`), the last one chosen (`it`)
/// or the source (`me`). `target` gets the first kind's object, `later_targets` the others'. An
/// instruction that chooses nothing sees the last chosen target ("Its controller draws 2").
///
/// `last`: `None` while no target slot was reached yet; `Some(None)` once an optional target
/// was left out, so a later "it" sees nothing rather than the first target.
pub(super) fn bind(
	item: &ChainItem,
	kinds: &[TargetKind],
	cursor: &mut usize,
	last: &mut Option<Option<ObjectId>>,
) -> ChainItem {
	let chosen: Vec<Option<ObjectId>> = item.chosen().collect();
	let seen = |last: &Option<Option<ObjectId>>| last.unwrap_or(item.target);
	let mut values = Vec::new();
	for kind in kinds {
		values.push(match *kind {
			// `me` is found from the item's card; it keeps seeing the last target ("it").
			TargetKind::ME | TargetKind::IT => seen(last),
			// "Then detach an Equipment from it": the first target chosen.
			TargetKind::FIRST => chosen.first().copied().flatten(),
			_ => {
				let value = chosen.get(*cursor).copied().flatten();
				*cursor += 1;
				*last = Some(value);
				value
			}
		});
	}
	ChainItem {
		target: match values.first() {
			Some(value) => *value,
			None => seen(last),
		},
		later_targets: values.iter().skip(1).copied().collect(),
		..item.clone()
	}
}

/// The target kinds handed to the part of an `if_you_do` after its action: a sequence binds its
/// own "it" (a token it plays), so it gets only its chosen targets.
pub(super) fn handed_kinds(effect: &Effect) -> Vec<TargetKind> {
	let kinds = effect.kinds();
	match effect {
		Effect::Then { .. } => kinds
			.into_iter()
			.filter(|kind| ![TargetKind::IT, TargetKind::ME, TargetKind::FIRST].contains(kind))
			.collect(),
		_ => kinds,
	}
}

/// A sequence (`then`, `if_you_do`), maybe behind a cost or "you may": it hands its parts their
/// targets itself, "it" included.
pub(super) fn binds_itself(effect: &Effect) -> bool {
	match effect {
		Effect::Then { .. } | Effect::IfYouDo { .. } => true,
		Effect::Pay { effect, .. }
		| Effect::May { effect }
		| Effect::SameBattlefield { effect } => binds_itself(effect),
		_ => false,
	}
}
