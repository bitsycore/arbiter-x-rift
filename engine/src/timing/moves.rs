//! Standard Moves and moving units.

use super::*;

/// "It can't move this turn" (rules: move.cant-move): no move at all, standard or by an effect.
pub(super) fn cant_move(pool: &CardPool, state: &GameState, unit: ObjectId) -> bool {
	prohibited(
		pool,
		state,
		Act::Move,
		state.object(unit).controller,
		Some(unit),
		battlefield_of(state, unit),
	)
}

/// Can `unit` take a Standard Move to `to`? (ready, controlled, valid route; rules: move.standard)
pub(crate) fn can_move(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	unit: ObjectId,
	to: Location,
) -> bool {
	let object = state.object(unit);
	if object.controller != player
		|| object.exhausted
		|| !is_unit(pool, state, unit)
		|| cant_move(pool, state, unit)
	{
		return false;
	}
	let Some(from) = object.zone.location() else {
		return false;
	};
	if from == to {
		return false;
	}
	match (from, to) {
		(Location::Base(_), Location::Battlefield(_)) => true,
		// "I can't move to base.", "Units can't move from here to base." (the battlefield).
		(Location::Battlefield(index), Location::Base(owner)) => {
			owner == player
				&& !prohibited(
					pool,
					state,
					Act::MoveToBase,
					player,
					Some(unit),
					Some(index),
				)
		}
		// rules: move.from-anywhere. "Units can move here from anywhere." (the destination).
		(Location::Battlefield(_), Location::Battlefield(index)) => {
			effective_card(pool, state, unit).is_some_and(|card| card.has_keyword(Keyword::Ganking))
				|| state
					.battlefields
					.get(index as usize)
					.is_some_and(|battlefield| {
						effective_card(pool, state, battlefield.object)
							.is_some_and(|card| card.has_keyword(Keyword::MoveHereFromAnywhere))
					})
		}
		(Location::Base(_), Location::Base(_)) => false,
	}
}

/// The units `player` could take on a Standard Move to `to` now (hosts: which units a drag to
/// that place may start a move with).
pub fn standard_movers(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	to: Location,
) -> Vec<ObjectId> {
	eligible_movers(pool, state, player, to, &[])
}

/// Units `player` may add to a Standard Move to `to` that already takes `selected` (hosts:
/// which units may still join a move being planned).
pub fn eligible_movers(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	to: Location,
	selected: &[ObjectId],
) -> Vec<ObjectId> {
	// One more unit must still be payable for.
	let (energy, tax) = move_tax(pool, state, player, to, selected.len() as u32 + 1);
	if (energy > 0 || !tax.is_empty())
		&& !affordable(pool, state, player, &(energy, tax, Vec::new()))
	{
		return Vec::new();
	}
	board_units(pool, state)
		.into_iter()
		.filter(|unit| !selected.contains(unit) && can_move(pool, state, player, *unit, to))
		.collect()
}

/// rules: move.tax. "Opponents must pay [Rainbow] for each unit beyond the first to move
/// multiple units to my battlefield": [A] per unit beyond the first, for each such enemy unit
/// at the destination.
pub(crate) fn move_tax(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	to: Location,
	count: u32,
) -> (u32, Vec<Power>) {
	let Location::Battlefield(index) = to else {
		return (0, Vec::new());
	};
	let (mut energy, mut power) = (0, Vec::new());
	for (source, change) in cost_changes(pool, state, player, CostOf::Move)
		.iter()
		.map(|(source, change)| (*source, change))
	{
		if change.here && battlefield_of(state, source) != Some(index) {
			continue;
		}
		let times = if change.beyond_first {
			count.saturating_sub(1)
		} else {
			1
		};
		change_cost(change, &mut energy, &mut power, times, state.less_power.0);
	}
	(energy, power)
}

/// rules: play.adds-battlefield. The battlefield token `card` adds as it is played, if it is
/// not on the board already.
pub(crate) fn adds_battlefield<'a>(
	pool: &CardPool,
	state: &GameState,
	card: &'a CardDef,
) -> Option<&'a CardId> {
	let added = card.adds_battlefield.as_ref()?;
	let there = state
		.battlefields
		.iter()
		.any(|battlefield| state.object(battlefield.object).card == *added);
	(!there && pool.get(added).is_some()).then_some(added)
}

/// Destinations where a Standard Move could start.
pub(crate) fn move_destinations(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
) -> Vec<Location> {
	let mut destinations = vec![Location::Base(player)];
	destinations
		.extend((0..state.battlefields.len()).map(|index| Location::Battlefield(index as u8)));
	destinations
		.into_iter()
		.filter(|to| !eligible_movers(pool, state, player, *to, &[]).is_empty())
		.collect()
}

impl Ctx<'_> {
	pub(crate) fn start_move(&mut self, player: PlayerId, to: Location) {
		self.state.prompt = Some(Prompt::Move(MoveDraft {
			player,
			to,
			selected: Vec::new(),
		}));
	}

	pub(crate) fn select_mover(&mut self, unit: ObjectId) {
		if let Some(Prompt::Move(draft)) = &mut self.state.prompt {
			draft.selected.push(unit);
		}
	}

	pub(crate) fn cancel_move(&mut self) {
		take_prompt!(self.state, Prompt::Move(draft) => draft);
	}

	/// Exhausts the selected units and moves them (rules: move.standard). Moves don't use the
	/// chain; the destination becomes Contested if its controller isn't the mover.
	pub(crate) fn confirm_move(&mut self) {
		let Some(draft) = take_prompt!(self.state, Prompt::Move(draft) => draft) else {
			return;
		};
		let (energy, tax) = move_tax(
			self.pool,
			&self.state,
			draft.player,
			draft.to,
			draft.selected.len() as u32,
		);
		if energy == 0 && tax.is_empty() {
			self.move_paid(draft, &[]);
		} else if let Some(recycle) =
			self.start_payment(draft.player, PaidAction::Move(draft.clone()))
		{
			self.move_paid(draft, &recycle);
		}
	}

	/// The Standard Move, its tax paid by recycling runes of the `recycle` domains.
	pub(super) fn move_paid(&mut self, draft: MoveDraft, recycle: &[Domain]) {
		let (energy, tax) = move_tax(
			self.pool,
			&self.state,
			draft.player,
			draft.to,
			draft.selected.len() as u32,
		);
		if energy > 0 || !tax.is_empty() {
			self.pay_cost(draft.player, energy, &tax, &[], recycle);
		}
		self.exhaust_all(&draft.selected);
		let from: Vec<Zone> = draft
			.selected
			.iter()
			.map(|unit| self.state.object(*unit).zone)
			.collect();
		for unit in &draft.selected {
			self.relocate(*unit, draft.to);
			self.state.object_mut(*unit).moves += 1;
		}
		self.events.push(Event::Moved {
			player: draft.player,
			units: draft.selected.clone(),
			to: draft.to,
		});
		for (unit, from) in draft.selected.iter().zip(from) {
			self.happened(On::Move, &[*unit]);
			if matches!(draft.to, Location::Battlefield(_)) {
				self.happened(On::MoveToBattlefield, &[*unit]);
			}
			self.moved_from(*unit, from);
		}
		// rules: trigger.move-together. Once for the units that moved there together.
		if matches!(draft.to, Location::Battlefield(_)) {
			self.happened(On::MoveTogether, &draft.selected);
		}
		if let Location::Battlefield(index) = draft.to {
			self.contest(index, draft.player);
		}
		self.cleanup();
	}

	/// rules: attachment.detach. The Equipment is no longer attached; it stays in its base.
	pub(super) fn detach(&mut self, gear: ObjectId) {
		if self.state.object_mut(gear).attached_to.take().is_some() {
			self.events.push(Event::Detached { gear });
		}
	}

	/// rules: trigger.mighty. Units whose Might went from less than 5 to 5 or more since the last
	/// cleanup "become Mighty" (one entering the board is not: its Might did not change).
	pub(super) fn check_mighty(&mut self) {
		if !self.pool.watches_mighty() {
			return;
		}
		let now: Vec<(ObjectId, bool)> = board_units(self.pool, &self.state)
			.into_iter()
			.map(|unit| (unit, might(self.pool, &self.state, unit) >= 5))
			.collect();
		let became: Vec<ObjectId> = now
			.iter()
			.filter(|(unit, mighty)| *mighty && self.state.might_seen.contains(&(*unit, false)))
			.map(|(unit, _)| *unit)
			.collect();
		// Written only when it differs: a write gives the state a new revision, and what was
		// read of the board would be read again.
		if self.state.might_seen != now {
			self.state.might_seen = now;
		}
		if !became.is_empty() {
			self.happened(On::BecameMighty, &became);
		}
		// rules: trigger.might-reached. "When my Might becomes 10 or more".
		let mut reached = Vec::new();
		let mut fired = Vec::new();
		for unit in board_units(self.pool, &self.state) {
			let Some(card) = self.pool.get(&self.state.object(unit).card) else {
				continue;
			};
			let marks: Vec<u32> = card
				.triggers
				.iter()
				.filter_map(|trigger| match trigger.when.on {
					On::MightReached(mark) if trigger.when == When::me(trigger.when.on) => {
						Some(mark)
					}
					_ => None,
				})
				.collect();
			if marks.is_empty() {
				continue;
			}
			let now = might(self.pool, &self.state, unit);
			let before = self
				.state
				.might_reached
				.iter()
				.find(|(seen, _)| *seen == unit)
				.map(|(_, before)| *before);
			reached.push((unit, now));
			if let Some(before) = before {
				for mark in marks {
					if before < mark && now >= mark {
						fired.push((unit, mark));
					}
				}
			}
		}
		if self.state.might_reached != reached {
			self.state.might_reached = reached;
		}
		for (unit, mark) in fired {
			self.queue_triggers(unit, When::me(On::MightReached(mark)));
		}
	}

	/// rule 452: a battlefield `player` doesn't control becomes contested by them, if it isn't.
	/// The excess damage of the last combat counts until another battlefield is contested ("if
	/// you assigned 5 or more excess damage …, deal that much"; rules: combat.excess).
	pub(super) fn forget_excess(&mut self) {
		for player in &mut self.state.players {
			player.this_turn.excess_damage = 0;
		}
	}

	pub(super) fn contest(&mut self, index: u8, player: PlayerId) {
		let battlefield = &mut self.state.battlefields[index as usize];
		if battlefield.controller != Some(player) && battlefield.contested_by.is_none() {
			battlefield.contested_by = Some(player);
			self.forget_excess();
			self.events.push(Event::Contested {
				battlefield: index,
				player,
			});
		}
	}

	/// A move caused by an effect of `by` (rule 451): no exhaust, move triggers, the destination may
	/// become contested. The cleanup comes after the effect.
	pub(super) fn move_unit(&mut self, by: PlayerId, unit: ObjectId, to: Location) {
		let player = self.state.object(unit).controller;
		let from = self.state.object(unit).zone;
		self.relocate(unit, to);
		self.state.object_mut(unit).moves += 1;
		self.events.push(Event::Moved {
			player: by,
			units: vec![unit],
			to,
		});
		self.happened(On::Move, &[unit]);
		if let Location::Battlefield(index) = to {
			self.happened(On::MoveToBattlefield, &[unit]);
			self.contest(index, player);
		}
		self.moved_from(unit, from);
	}

	/// "When a unit moves from here" (rules: trigger.move-from-here): the battlefield it left.
	pub(super) fn moved_from(&mut self, unit: ObjectId, from: Zone) {
		if let Zone::Battlefield(index) = from
			&& self.state.object(unit).zone != from
		{
			let player = self.state.object(unit).controller;
			self.queue_here(On::MoveFromHere, index, unit, player);
		}
	}

	/// Moves a permanent between board locations, keeping its identity, damage and status.
	pub(crate) fn relocate(&mut self, unit: ObjectId, to: Location) {
		let from = self.state.object(unit).zone;
		if from != to.zone() {
			self.state.object_mut(unit).left_from = Some(from);
		}
		if let Some(list) = self.state.zone_list_mut(from) {
			list.retain(|other| *other != unit);
		}
		self.state.object_mut(unit).zone = to.zone();
		if let Some(list) = self.state.zone_list_mut(to.zone()) {
			list.push(unit);
		}
	}
}
