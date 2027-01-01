//! Cost changes: what the board and a card's own text add to or take off a cost, and
//! discounts.

use super::*;

/// The side a static ability's source is on (rules: cost.change, prohibition): a
/// battlefield's controller (nobody while no one controls it), else the object's controller.
pub(super) fn static_side(state: &GameState, source: ObjectId) -> Option<PlayerId> {
	match state
		.battlefields
		.iter()
		.find(|battlefield| battlefield.object == source)
	{
		Some(battlefield) => battlefield.controller,
		None => Some(state.object(source).controller),
	}
}

/// The cost changes of objects on the board, as they are now (rules: cost.change), with their
/// sources, in board order. Only objects that may have one are looked at closely.
pub(super) fn board_cost_changes(
	pool: &CardPool,
	state: &GameState,
) -> std::rc::Rc<Vec<(ObjectId, CostChange)>> {
	if !super::keeps() {
		return std::rc::Rc::new(read_board_cost_changes(pool, state));
	}
	super::KEPT_COST_CHANGES.with(|kept| {
		kept.get_or(state.revision.id(), || {
			std::rc::Rc::new(read_board_cost_changes(pool, state))
		})
	})
}

fn read_board_cost_changes(pool: &CardPool, state: &GameState) -> Vec<(ObjectId, CostChange)> {
	let mut found = Vec::new();
	if !pool.changes_costs() {
		return found;
	}
	let wanted = |grant: &Grant| !grant.cost_changes.is_empty();
	let granters = if pool.grants_cost_changes() {
		granters(pool, state, wanted)
	} else {
		Vec::new()
	};
	for object in state.objects.iter().filter(|object| object.zone.is_board()) {
		let Some(printed) = pool.get(&object.card) else {
			continue;
		};
		let may = !printed.cost_changes.is_empty()
			|| object.copy_of.is_some()
			|| !object.turn_grant.cost_changes.is_empty()
			|| !object.grant.cost_changes.is_empty()
			|| (object.empowered
				&& printed
					.empowered
					.as_ref()
					.is_some_and(|grant| !grant.cost_changes.is_empty()))
			|| (!granters.is_empty() && granted_by(pool, state, object.id, &granters, wanted));
		if !may {
			continue;
		}
		if let Some(card) = effective_card(pool, state, object.id) {
			found.extend(
				card.cost_changes
					.iter()
					.map(|change| (object.id, change.clone())),
			);
		}
	}
	found
}

/// The cost changes of kind `of` that apply to what `player` pays (rules: cost.change), with
/// their sources: those whose side fits and whose condition holds for their source, increases
/// first. The caller checks what is paid for.
pub(crate) fn cost_changes(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	of: CostOf,
) -> std::rc::Rc<Vec<(ObjectId, CostChange)>> {
	// Most boards change no cost: nothing to filter or keep.
	let board = board_cost_changes(pool, state);
	if board.is_empty() {
		return board;
	}
	let read = || std::rc::Rc::new(read_cost_changes(pool, state, player, of));
	if !super::keeps() {
		return read();
	}
	KEPT_CHANGES.with(|kept| kept.get_or(state.revision, (player, of), read))
}

thread_local! {
	// By player and kind of cost, the changes that apply, for one content of a state.
	static KEPT_CHANGES: KeptAll<(PlayerId, CostOf), CostChanges> = const { KeptAll::new() };
}

fn read_cost_changes(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	of: CostOf,
) -> Vec<(ObjectId, CostChange)> {
	let mut found: Vec<(ObjectId, CostChange)> = board_cost_changes(pool, state)
		.iter()
		.filter(|(source, change)| {
			let side = static_side(state, *source);
			let fits = match change.whose {
				Side::Any => true,
				Side::Friendly => side == Some(player),
				Side::Enemy => side.is_some_and(|side| side != player),
			};
			change.of == of
				&& fits
				&& change.condition.as_ref().is_none_or(|condition| {
					let facts = Facts {
						source: *source,
						it: None,
						from_hand: false,
						paid: false,
						shown: false,
					};
					let controller = side.unwrap_or(state.object(*source).controller);
					holds(pool, state, controller, facts, condition)
				})
		})
		.cloned()
		.collect();
	found.sort_by_key(|(_, change)| !change.raises());
	found
}

/// Takes one Power symbol off a cost: [A] first, then [C], then the last one.
pub(super) fn take_power(power: &mut Vec<Power>) {
	let symbol = power
		.iter()
		.position(|own| *own == Power::Any)
		.or_else(|| power.iter().position(|own| *own == Power::Card))
		.or(power.len().checked_sub(1));
	if let Some(symbol) = symbol {
		power.remove(symbol);
	}
}

/// A cost with a change applied `times` (rules: cost.change): Energy and [A] added, or taken
/// off ("to a minimum of {1}": never below it; "{1} or [Rainbow] less": the Energy while there
/// is some, else the Power; `less_power`: the Power while there is some, else the Energy).
pub(super) fn change_cost(
	change: &CostChange,
	energy: &mut u32,
	power: &mut Vec<Power>,
	times: u32,
	less_power: bool,
) {
	for _ in 0..times.min(TIMES_MAX) {
		let either = change.either && change.energy < 0 && change.power < 0;
		if either && less_power && !power.is_empty() {
			take_power(power);
			continue;
		}
		if change.energy > 0 {
			*energy = energy.saturating_add(change.energy as u32);
		} else if change.energy < 0 && (!either || *energy > 0) {
			let floor = (*energy).min(change.minimum);
			*energy = energy
				.saturating_sub(change.energy.unsigned_abs())
				.max(floor);
			if either {
				continue;
			}
		}
		if change.power > 0 {
			power.extend(std::iter::repeat_n(Power::Any, change.power as usize));
		} else {
			for _ in 0..change.power.unsigned_abs() {
				take_power(power);
			}
		}
	}
}

/// `state` with "{1} or [Rainbow] less" taken off the Power, when a change that says so applies
/// to what `player` pays (rules: cost.either).
pub(super) fn less_power(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
) -> Option<GameState> {
	let offered = !state.less_power.0
		&& [CostOf::Play, CostOf::Optional, CostOf::Empower]
			.into_iter()
			.any(|of| {
				cost_changes(pool, state, player, of)
					.iter()
					.any(|(_, change)| change.either)
			});
	offered.then(|| {
		let mut other = state.clone();
		other.less_power.0 = true;
		other.touch();
		other
	})
}

/// Whether a change to playing cards applies to the play `draft` of `def` (rules:
/// cost.change): the card's kind and filter, where it goes, whether it is the first such card,
/// whose turn, [Reaction], what it chooses.
pub(super) fn play_change_applies(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	def: &CardDef,
	source: ObjectId,
	change: &CostChange,
) -> bool {
	let (player, card) = (draft.player, draft.card);
	let here = battlefield_of(state, source);
	let first_of_turn = || {
		!state.player(player).this_turn.played.iter().any(|played| {
			pool.get(&state.object(*played).card)
				.is_some_and(|played_def| {
					change.what.is_none_or(|what| what.fits(played_def))
						&& passes(pool, state, change.filter, *played)
				})
		})
	};
	if change.me && source != card {
		return false;
	}
	if !change.what.is_none_or(|what| what.fits(def))
		|| !passes(pool, state, change.filter, card)
		|| (change.your_turn && state.turn.player != player)
		|| (change.from_trash
			&& !(matches!(state.object(card).zone, Zone::Trash(_)) && def.flow.is_some()))
	{
		return false;
	}
	// "Hidden cards have [Reaction]."
	if change.reaction
		&& !def.has_keyword(Keyword::Reaction)
		&& !matches!(state.object(card).zone, Zone::Facedown(_))
	{
		return false;
	}
	if change.here {
		let Some(index) = here else {
			return false;
		};
		if draft.to != Some(Location::Battlefield(index))
			|| (change.first && state.player(player).this_turn.played_at.contains(&index))
		{
			return false;
		}
	} else if change.first && !first_of_turn() {
		return false;
	}
	// "Each spell that chooses one or more units here that are friendly to it".
	if change.chooses_friendly_here {
		let Some(index) = here else {
			return false;
		};
		let chooses = draft
			.targets
			.iter()
			.flatten()
			.copied()
			.chain(draft.repeat_targets())
			.any(|target| {
				let object = state.object(target);
				object.controller == player
					&& object.zone == Zone::Battlefield(index)
					&& is_unit(pool, state, object.id)
			});
		if !chooses {
			return false;
		}
	}
	if !change.chooses_tags.is_empty()
		&& !draft
			.targets
			.iter()
			.flatten()
			.copied()
			.chain(draft.repeat_targets())
			.any(|target| {
				effective_card(pool, state, target).is_some_and(|chosen| {
					chosen.tags.iter().any(|tag| {
						change
							.chooses_tags
							.iter()
							.any(|wanted| wanted.eq_ignore_ascii_case(tag))
					})
				})
			}) {
		return false;
	}
	if change.chooses_me
		&& !draft
			.targets
			.iter()
			.flatten()
			.copied()
			.chain(draft.repeat_targets())
			.any(|target| target == source)
	{
		return false;
	}
	true
}

/// Whether what a play chooses may make it cheaper (rules: cost.change.chooses-me,
/// cost.change.chooses-tag): until its targets are chosen, its cost so far is no lower bound.
pub(super) fn target_discounts(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	arbiter_x_kernel::prof!("target_discounts");
	if !pool.changes_costs() {
		return false;
	}
	pool.get(&state.object(draft.card).card)
		.is_some_and(|card| {
			card.cost_changes
				.iter()
				.any(|change| change.me && !change.chooses_tags.is_empty())
		})
		|| board_cost_changes(pool, state).iter().any(|(_, change)| {
			change.of == CostOf::Play
				&& !change.raises()
				&& (change.chooses_me
					|| change.chooses_friendly_here
					|| !change.chooses_tags.is_empty())
		})
}

/// Applies a card's own cost reductions (rules: cost.discount) to a total cost: Energy down to
/// 0 (or the reduction's minimum), each Power symbol taken off a matching one. `paid`: the
/// draft paid its additional cost (an action cost counts).
#[expect(
	clippy::too_many_arguments,
	reason = "the cost is changed in place, its two halves borrowed apart"
)]
pub(super) fn discount(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: ObjectId,
	def: &CardDef,
	paid: bool,
	energy: &mut u32,
	power: &mut Vec<Power>,
) {
	let mut applied: Vec<(u32, Vec<Power>, u32)> = Vec::new();
	for discount in &def.discounts {
		// Read from the play's own cost object, where its choices are made (`cost_object`).
		if matches!(
			discount.per,
			Some(Count::CostEnergy | Count::CostPower | Count::CostCount)
		) {
			continue;
		}
		let applies = discount.condition.as_ref().is_none_or(|condition| {
			holds(
				pool,
				state,
				player,
				// "If you do, I cost {2} less": the optional additional cost paid.
				Facts {
					source: card,
					it: None,
					from_hand: matches!(state.object(card).zone, Zone::Hand(_)),
					paid,
					shown: false,
				},
				condition,
			)
		});
		if !applies {
			continue;
		}
		let times = discount
			.per
			.as_ref()
			.map_or(1, |count| counted(pool, state, player, card, count));
		// No more of a symbol than there is to take off.
		let most = (times as usize).min(power.len());
		let symbols: Vec<Power> = discount
			.power
			.iter()
			.flat_map(|symbol| std::iter::repeat_n(*symbol, most))
			.collect();
		if discount.instead {
			applied.pop();
		}
		applied.push((
			discount.energy.saturating_mul(times),
			symbols,
			discount.minimum,
		));
	}
	for (less, symbols, minimum) in applied {
		*energy = energy.saturating_sub(less).max(minimum.min(*energy));
		for symbol in symbols {
			let position = power
				.iter()
				.position(|own| *own == symbol)
				.or_else(|| power.iter().position(|own| *own == Power::Card))
				.or_else(|| power.iter().position(|own| *own == Power::Any));
			if let Some(position) = position {
				power.remove(position);
			}
		}
	}
}
