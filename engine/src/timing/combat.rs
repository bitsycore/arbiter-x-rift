//! Showdowns, fights, combat damage and conquering.

use super::*;

/// Battlefields with a staged showdown or combat (Contested, no fight there yet, contester present).
pub(crate) fn staged_fights(pool: &CardPool, state: &GameState) -> Vec<u8> {
	state
		.battlefields
		.iter()
		.enumerate()
		.filter(|(index, battlefield)| {
			let ongoing = state
				.showdown
				.as_ref()
				.is_some_and(|showdown| showdown.battlefield == *index as u8)
				|| state
					.combat_ending
					.as_ref()
					.is_some_and(|ending| ending.rest.battlefield == *index as u8);
			match battlefield.contested_by {
				Some(contester) => {
					!ongoing
						&& !units_of_at(pool, state, contester, Location::Battlefield(*index as u8))
							.is_empty()
				}
				None => false,
			}
		})
		.map(|(index, _)| index as u8)
		.collect()
}

/// Lethal damage still needed by a unit (non-zero and ≥ Might, minus damage already marked),
/// plus the damage that will be prevented, halved when its damage is doubled (rules:
/// combat.damage.assignment, rules 467.2.c.4.a and 467.2.c.5). None for a unit that cannot be
/// dealt damage: it is left out of what must be assigned (rule 467.2.c.10).
pub fn lethal_needed(pool: &CardPool, state: &GameState, unit: ObjectId) -> u32 {
	let object = state.object(unit);
	let controller = object.controller;
	if object.prevent_next
		|| prohibited(
			pool,
			state,
			Act::BeDealtDamage,
			controller,
			Some(unit),
			battlefield_of(state, unit),
		) {
		return 0;
	}
	// rules: damage.any-kills.
	let lethal = if state
		.players
		.iter()
		.any(|player| player.id != controller && any_damage_kills(pool, state, player.id))
	{
		1
	} else {
		might(pool, state, unit)
			.saturating_sub(object.damage)
			.max(1)
	};
	let needed = lethal + object.prevent;
	// rules: damage.double.
	if object.double_damage {
		needed.div_ceil(2)
	} else {
		needed
	}
}

/// "Any amount of your damage is enough to kill enemy units.": `player` controls such a
/// permanent (rules: damage.any-kills).
pub(super) fn any_damage_kills(pool: &CardPool, state: &GameState, player: PlayerId) -> bool {
	state.objects.iter().any(|object| {
		object.controller == player
			&& object.zone.is_board()
			&& effective_card(pool, state, object.id)
				.is_some_and(|card| card.has_keyword(Keyword::AnyDamageKills))
	})
}

/// Units the assigner may pick next (rules: combat.damage.assignment): lethal in full, Tank
/// first, Backline last; once every unit has lethal assigned, any unit (overkill).
pub(crate) fn damage_candidates(
	pool: &CardPool,
	state: &GameState,
	targets: &[ObjectId],
	assigned: &[(ObjectId, u32)],
) -> Vec<ObjectId> {
	let got = |unit: ObjectId| {
		assigned
			.iter()
			.filter(|(id, _)| *id == unit)
			.map(|(_, amount)| amount)
			.sum::<u32>()
	};
	let unfinished: Vec<ObjectId> = targets
		.iter()
		.copied()
		.filter(|unit| got(*unit) < lethal_needed(pool, state, *unit))
		.collect();
	if unfinished.is_empty() {
		return targets.to_vec();
	}
	// rules: combat.ignore-tank. "You ignore [Tank] while assigning combat damage here."
	let ignore_tank = targets.first().is_some_and(|first| {
		let defender = state.object(*first).controller;
		let zone = state.object(*first).zone;
		board_units(pool, state).into_iter().any(|unit| {
			let object = state.object(unit);
			object.controller != defender
				&& object.zone == zone
				&& effective_card(pool, state, unit)
					.is_some_and(|card| card.has_keyword(Keyword::IgnoreTankHere))
		})
	});
	let has = |unit: &ObjectId, keyword: Keyword| {
		!(ignore_tank && keyword == Keyword::Tank)
			&& effective_card(pool, state, *unit).is_some_and(|card| card.has_keyword(keyword))
	};
	// A unit with both [Tank] and [Backline]: the assigner applies one of them (rule
	// 467.2.c.8), so it may be picked first, or left for last.
	let both = |unit: &ObjectId| has(unit, Keyword::Tank) && has(unit, Keyword::Backline);
	let either: Vec<ObjectId> = unfinished.iter().copied().filter(both).collect();
	let tanks: Vec<ObjectId> = unfinished
		.iter()
		.copied()
		.filter(|unit| has(unit, Keyword::Tank) && !both(unit))
		.collect();
	if !tanks.is_empty() {
		return tanks.into_iter().chain(either).collect();
	}
	let front: Vec<ObjectId> = unfinished
		.iter()
		.copied()
		.filter(|unit| !has(unit, Keyword::Backline))
		.collect();
	if !front.is_empty() {
		return front.into_iter().chain(either).collect();
	}
	unfinished
}

/// Whether a unit takes combat damage before the others of its side ([Tank]: true) or after
/// them ([Backline]: false); `None` for one with neither, or both.
pub fn damage_turn(pool: &CardPool, state: &GameState, unit: ObjectId) -> Option<bool> {
	let card = effective_card(pool, state, unit)?;
	match (
		card.has_keyword(Keyword::Tank),
		card.has_keyword(Keyword::Backline),
	) {
		(true, false) => Some(true),
		(false, true) => Some(false),
		_ => None,
	}
}

/// The answers to `Decision::AssignDamage` that deal `plan` (the damage still to assign, by
/// unit), or the units the rules want lethal damage on where it cannot be dealt. An answer
/// gives a unit all it still needs, a unit alone to take the rest is not asked about, and past
/// lethal damage on every unit the excess belongs to none: any plan that kills them all fits.
pub fn damage_answers(
	pool: &CardPool,
	state: &GameState,
	plan: &[(ObjectId, u32)],
) -> Result<Vec<ObjectId>, Vec<ObjectId>> {
	let Some((showdown, combat, step)) = state.showdown.as_ref().and_then(|showdown| {
		let combat = showdown.combat.as_ref()?;
		Some((showdown, combat, combat.damage.as_ref()?))
	}) else {
		return Err(Vec::new());
	};
	let opponent = if step.assigner == combat.attacker {
		combat.defender
	} else {
		combat.attacker
	};
	let location = Location::Battlefield(showdown.battlefield);
	let targets = units_of_at(pool, state, opponent, location);
	let mut assigned = step.assigned.clone();
	let mut remaining = step.remaining;
	let sum = |of: &[(ObjectId, u32)], unit: ObjectId| -> u32 {
		of.iter()
			.filter(|(id, _)| *id == unit)
			.map(|(_, amount)| amount)
			.sum()
	};
	let mut answers = Vec::new();
	while remaining > 0 {
		let needs =
			|unit: ObjectId| lethal_needed(pool, state, unit).saturating_sub(sum(&assigned, unit));
		if targets.iter().all(|unit| needs(*unit) == 0) {
			break;
		}
		let candidates = damage_candidates(pool, state, &targets, &assigned);
		let fits = candidates.iter().copied().find_map(|unit| {
			let amount = needs(unit).min(remaining);
			let dealt = sum(&assigned, unit) - sum(&step.assigned, unit);
			(sum(plan, unit) >= dealt + amount).then_some((unit, amount))
		});
		let Some((unit, amount)) = fits else {
			return Err(candidates);
		};
		if candidates.len() > 1 {
			answers.push(unit);
		}
		assigned.push((unit, amount));
		remaining -= amount;
	}
	Ok(answers)
}

impl Ctx<'_> {
	/// Starts the staged showdown (or combat) at a battlefield.
	pub(crate) fn start_fight(&mut self, index: u8) {
		let Some(contester) = self.state.battlefields[index as usize].contested_by else {
			return;
		};
		let location = Location::Battlefield(index);
		let defender = self.state.active_players().find(|player| {
			*player != contester
				&& !units_of_at(self.pool, &self.state, *player, location).is_empty()
		});
		let combat = defender.map(|defender| Combat {
			attacker: contester,
			defender,
			damage: None,
			designated: Vec::new(),
		});
		self.events.push(Event::ShowdownStarted {
			battlefield: index,
			focus: contester,
		});
		if let Some(combat) = &combat {
			self.events.push(Event::CombatStarted {
				battlefield: index,
				attacker: combat.attacker,
				defender: combat.defender,
			});
		}
		// rules: trigger.showdown-start. Start-of-showdown (and start-of-combat) effects of the
		// units there happen first (466.2.b); attackers and defenders are designated after they
		// are on the chain (`designate`).
		for unit in units_at(self.pool, &self.state, location) {
			self.queue_triggers(unit, When::SHOWDOWN_START);
		}
		// rules: trigger.combat-start-here. The battlefield's own "When combat starts here",
		// controlled by the attacker.
		if let Some(combat) = &combat {
			let here = self.state.battlefields[index as usize].object;
			self.queue_triggers_for(here, When::COMBAT_START, combat.attacker);
		}
		self.state.showdown = Some(Showdown {
			battlefield: index,
			focus: contester,
			focus_passes: 0,
			designation_pending: combat.is_some(),
			attacker_first: false,
			combat,
		});
		// rules: cleanup.lethal. A fight that starts can change Might ("While a unit here is
		// defending alone, it has -2 Might"): a unit it leaves with lethal damage dies before
		// anyone is asked anything.
		self.cleanup();
	}

	/// Designates attackers and defenders (466.2.c): their attack triggers (attacking player
	/// first), then defend triggers, become pending (rules: combat.triggers).
	pub(super) fn designate(&mut self) {
		let Some(showdown) = &mut self.state.showdown else {
			return;
		};
		showdown.designation_pending = false;
		let location = Location::Battlefield(showdown.battlefield);
		let Some(combat) = showdown.combat.clone() else {
			return;
		};
		for (player, on) in [(combat.attacker, On::Attack), (combat.defender, On::Defend)] {
			let units = units_of_at(self.pool, &self.state, player, location);
			if let Some(combat) = self
				.state
				.showdown
				.as_mut()
				.and_then(|showdown| showdown.combat.as_mut())
			{
				combat.designated.extend(&units);
			}
			self.happened(on, &units);
		}
		// rules: trigger.you-defend. The player defends, once a combat.
		let waiting = self.state.pending_triggers.len();
		self.you_did(combat.defender, When::YOU_DEFEND);
		if let Location::Battlefield(index) = location {
			for trigger in &mut self.state.pending_triggers[waiting..] {
				trigger.here = Some(index);
			}
		}
		// rules: trigger.defend-here. The battlefield's own "When you defend here", controlled
		// by the defender.
		let Location::Battlefield(index) = location else {
			return;
		};
		let here = self.state.battlefields[index as usize].object;
		self.queue_triggers_for(here, When::DEFEND, combat.defender);
		if !self.state.pending_triggers.is_empty()
			&& let Some(showdown) = &mut self.state.showdown
		{
			showdown.attacker_first = true;
		}
	}

	/// rules: showdown.becomes-combat. A showdown with no combat where another player's units
	/// arrive becomes a combat (rules 316.8.b.1.a, 466.2.c.1.b): the contester attacks, the
	/// Focus holder keeps Focus, and attackers and defenders are designated once the "combat
	/// starts here" trigger is on the chain.
	pub(super) fn showdown_becomes_combat(&mut self) {
		let Some(showdown) = &self.state.showdown else {
			return;
		};
		if showdown.combat.is_some() {
			return;
		}
		let index = showdown.battlefield;
		let location = Location::Battlefield(index);
		let Some(attacker) = self.state.battlefields[index as usize].contested_by else {
			return;
		};
		if units_of_at(self.pool, &self.state, attacker, location).is_empty() {
			return;
		}
		let Some(defender) = self.state.active_players().find(|player| {
			*player != attacker
				&& !units_of_at(self.pool, &self.state, *player, location).is_empty()
		}) else {
			return;
		};
		if let Some(showdown) = &mut self.state.showdown {
			showdown.combat = Some(Combat {
				attacker,
				defender,
				damage: None,
				designated: Vec::new(),
			});
			showdown.designation_pending = true;
			showdown.focus_passes = 0;
		}
		self.events.push(Event::CombatStarted {
			battlefield: index,
			attacker,
			defender,
		});
		let here = self.state.battlefields[index as usize].object;
		self.queue_triggers_for(here, When::COMBAT_START, attacker);
	}

	/// rules: combat.join. A unit that came to the battlefield of an ongoing combat (played with
	/// [Ambush], moved there) becomes an attacker or defender, by its controller's side, in the
	/// cleanup after it arrives, and its "When I attack" / "When I defend" triggers then. Each
	/// unit once per combat: one that leaves and comes back does not trigger again.
	pub(super) fn designate_joined(&mut self) {
		let Some(showdown) = &self.state.showdown else {
			return;
		};
		if showdown.designation_pending {
			return;
		}
		let Some(combat) = showdown.combat.clone() else {
			return;
		};
		let location = Location::Battlefield(showdown.battlefield);
		for (player, on) in [(combat.attacker, On::Attack), (combat.defender, On::Defend)] {
			let joined: Vec<ObjectId> = units_of_at(self.pool, &self.state, player, location)
				.into_iter()
				.filter(|unit| !combat.designated.contains(unit))
				.collect();
			if joined.is_empty() {
				continue;
			}
			if let Some(combat) = self
				.state
				.showdown
				.as_mut()
				.and_then(|showdown| showdown.combat.as_mut())
			{
				combat.designated.extend(&joined);
			}
			self.happened(on, &joined);
		}
	}

	/// The Focus holder passes. Everyone passed in sequence → the showdown ends.
	pub(crate) fn pass_focus(&mut self, player: PlayerId) {
		let players = self.state.active_players().count();
		let next = self.state.next_active_after(player);
		let Some(showdown) = &mut self.state.showdown else {
			return;
		};
		showdown.focus_passes += 1;
		if showdown.focus_passes as usize >= players {
			self.end_showdown();
		} else {
			showdown.focus = next;
			self.events.push(Event::FocusPassed { player, to: next });
		}
	}

	pub(super) fn end_showdown(&mut self) {
		let Some(showdown) = self.state.showdown.clone() else {
			return;
		};
		let index = showdown.battlefield;
		let location = Location::Battlefield(index);
		if let Some(combat) = showdown.combat {
			// rules: combat.damage. Totals use current Might; assignment is attacker first.
			// rules: stun. Stunned units add nothing to their side's damage.
			let total = |player: PlayerId| {
				units_of_at(self.pool, &self.state, player, location)
					.iter()
					.filter(|unit| !self.state.object(**unit).stunned)
					// "I don't deal combat damage.", "Enemy units here with less Might than me
					// don't deal combat damage."
					.filter(|unit| {
						!prohibited(
							self.pool,
							&self.state,
							Act::DealCombatDamage,
							player,
							Some(**unit),
							Some(index),
						)
					})
					.map(|unit| might(self.pool, &self.state, *unit))
					.sum::<u32>()
			};
			let attacker_total = total(combat.attacker);
			let defender_total = total(combat.defender);
			if let Some(Some(combat)) = self
				.state
				.showdown
				.as_mut()
				.map(|showdown| showdown.combat.as_mut())
			{
				combat.damage = Some(DamageStep {
					assigner: combat.attacker,
					remaining: attacker_total,
					defender_total,
					assigned: Vec::new(),
				});
			}
			return;
		}
		self.state.showdown = None;
		self.events
			.push(Event::ShowdownEnded { battlefield: index });
		let present: Vec<PlayerId> = self
			.state
			.active_players()
			.filter(|player| !units_of_at(self.pool, &self.state, *player, location).is_empty())
			.collect();
		if present.len() == 1
			&& self.state.battlefields[index as usize].controller != Some(present[0])
		{
			// rules: trigger.conquer-open. No fight, and nobody controlled it: it was open.
			let open = self.state.battlefields[index as usize].controller.is_none();
			self.establish_control(present[0], index, open);
		}
		self.state.battlefields[index as usize].contested_by = None;
		self.cleanup();
	}

	/// Drives combat damage assignment. Returns a decision when the assigner has a real choice.
	pub(super) fn step_combat(&mut self) -> Option<Pending<Decision>> {
		loop {
			let showdown = self.state.showdown.as_ref()?;
			let combat = showdown.combat.as_ref()?;
			let step = combat.damage.as_ref()?;
			let index = showdown.battlefield;
			let (attacker, defender) = (combat.attacker, combat.defender);
			let assigner = step.assigner;
			let opponent = if assigner == attacker {
				defender
			} else {
				attacker
			};
			let targets = units_of_at(
				self.pool,
				&self.state,
				opponent,
				Location::Battlefield(index),
			);
			if step.remaining == 0 || targets.is_empty() {
				if assigner == attacker {
					let defender_total = step.defender_total;
					let step = self.damage_step_mut()?;
					step.assigner = defender;
					step.remaining = defender_total;
					continue;
				}
				self.resolve_combat();
				// A replacement of a combat death is asked before anything else.
				return self.replace_step();
			}
			let candidates = damage_candidates(self.pool, &self.state, &targets, &step.assigned);
			// One unit to pick, or every unit has its lethal damage already: what is left is
			// excess, counted by player, not by unit, so nobody is asked where it goes.
			let lethal_done = targets.iter().all(|unit| {
				let got: u32 = step
					.assigned
					.iter()
					.filter(|(id, _)| id == unit)
					.map(|(_, amount)| amount)
					.sum();
				got >= lethal_needed(self.pool, &self.state, *unit)
			});
			if candidates.len() == 1 || lethal_done {
				self.assign_damage(candidates[0]);
				continue;
			}
			return Some(Pending::Awaiting {
				player: assigner,
				decision: Decision::AssignDamage {
					battlefield: index,
					remaining: step.remaining,
				},
			});
		}
	}

	pub(super) fn damage_step_mut(&mut self) -> Option<&mut DamageStep> {
		self.state
			.showdown
			.as_mut()?
			.combat
			.as_mut()?
			.damage
			.as_mut()
	}

	/// Assigns damage to a unit: its remaining lethal amount, or everything left (overkill).
	pub(crate) fn assign_damage(&mut self, unit: ObjectId) {
		let need = lethal_needed(self.pool, &self.state, unit);
		let Some(step) = self.damage_step_mut() else {
			return;
		};
		let got: u32 = step
			.assigned
			.iter()
			.filter(|(id, _)| *id == unit)
			.map(|(_, amount)| amount)
			.sum();
		let amount = if got < need {
			(need - got).min(step.remaining)
		} else {
			step.remaining
		};
		step.assigned.push((unit, amount));
		step.remaining -= amount;
		let by = step.assigner;
		self.events.push(Event::DamageAssigned { by, unit, amount });
	}

	/// Deals all assigned damage at once, then the combat cleanup and the combat result.
	pub(super) fn resolve_combat(&mut self) {
		// The combat stays current until its lethal damage is checked: units are still attacking
		// and defending then ("While I'm attacking alone, I have +2 Might").
		let Some(showdown) = self.state.showdown.clone() else {
			return;
		};
		let Some(combat) = showdown.combat else {
			self.state.showdown = None;
			return;
		};
		let index = showdown.battlefield;
		let location = Location::Battlefield(index);
		// rules: trigger.combat-end. The units in this combat, before damage and recalls.
		let fighters: Vec<ObjectId> =
			units_of_at(self.pool, &self.state, combat.attacker, location)
				.into_iter()
				.chain(units_of_at(
					self.pool,
					&self.state,
					combat.defender,
					location,
				))
				.collect();
		// Combine assignments per unit: all combat damage is dealt at once.
		let mut totals: Vec<(ObjectId, u32)> = Vec::new();
		for (unit, amount) in combat.damage.map(|step| step.assigned).unwrap_or_default() {
			match totals.iter_mut().find(|(id, _)| *id == unit) {
				Some((_, total)) => *total += amount,
				None => totals.push((unit, amount)),
			}
		}
		// rules: combat.excess. What each side assigned beyond lethal, for "if you assigned 3
		// or more excess damage" as the conquest triggers.
		for (unit, amount) in &totals {
			let excess = amount.saturating_sub(lethal_needed(self.pool, &self.state, *unit));
			let assigner = if self.state.object(*unit).controller == combat.defender {
				combat.attacker
			} else {
				combat.defender
			};
			self.state.player_mut(assigner).this_turn.excess_damage += excess;
		}
		for (unit, amount) in totals {
			if amount > 0 && self.state.object(unit).zone == location.zone() {
				let dealer = if self.state.object(unit).controller == combat.defender {
					combat.attacker
				} else {
					combat.defender
				};
				self.deal(unit, amount, Some(dealer));
			}
		}
		// Combat cleanup: 3a kill lethal, 3c heal all units, 3d recall attackers if defenders remain.
		let rest = CombatRest {
			battlefield: index,
			attacker: combat.attacker,
			defender: combat.defender,
			fighters,
		};
		self.state.killer = Some((None, false));
		self.kill_lethal(&mut Vec::new(), Some(rest.clone()));
		// A "you may … instead" question is open: the combat goes on after it.
		if matches!(self.state.prompt, Some(Prompt::Replace(_))) {
			return;
		}
		self.state.killer = None;
		self.finish_combat(rest);
	}

	/// The end of a combat after its lethal damage (rules: combat.resolution): heal and recall
	/// the attackers if defenders remain; the result, control and the end come one at a time,
	/// each once the chain of the one before is empty (`combat_resolution`).
	pub(super) fn finish_combat(&mut self, rest: CombatRest) {
		let location = Location::Battlefield(rest.battlefield);
		self.state.showdown = None;
		for unit in board_units(self.pool, &self.state) {
			if self.state.object(unit).damage != 0 || self.state.object(unit).damaged_by != 0 {
				let object = self.state.object_mut(unit);
				object.damage = 0;
				object.damaged_by = 0;
			}
		}
		self.events.push(Event::UnitsHealed);
		// rules: combat.no-result. Attackers recalled because defenders remain: no result.
		let mut recalled = false;
		if !units_of_at(self.pool, &self.state, rest.defender, location).is_empty() {
			for unit in units_of_at(self.pool, &self.state, rest.attacker, location) {
				self.relocate(unit, Location::Base(rest.attacker));
				self.events.push(Event::Recalled { unit });
				recalled = true;
			}
			// rules: combat.tie-recalls-all. "If a combat where you are the attacker ends in a
			// tie, recall ALL units instead."
			let all = recalled
				&& self.state.objects.iter().any(|object| {
					object.zone.is_board()
						&& object.controller == rest.attacker
						&& effective_card(self.pool, &self.state, object.id)
							.is_some_and(|card| card.has_keyword(Keyword::TieRecallsAll))
				});
			if all {
				for unit in units_at(self.pool, &self.state, location) {
					let home = self.state.object(unit).controller;
					self.relocate(unit, Location::Base(home));
					self.events.push(Event::Recalled { unit });
				}
			}
		}
		self.state.combat_ending = Some(CombatEnding {
			rest,
			next: CombatStage::Result,
			recalled,
		});
		self.cleanup();
	}

	/// The next task of a combat's Resolution Step, with the chain empty (rules:
	/// combat.resolution; rules 468.3, 468.5, 468.7).
	pub(super) fn combat_resolution(&mut self) {
		let Some(ending) = self.state.combat_ending.clone() else {
			return;
		};
		let CombatRest {
			battlefield: index,
			attacker,
			defender,
			fighters,
		} = ending.rest;
		let location = Location::Battlefield(index);
		let attackers_left = !units_of_at(self.pool, &self.state, attacker, location).is_empty();
		let defenders_left = !units_of_at(self.pool, &self.state, defender, location).is_empty();
		let next = match ending.next {
			CombatStage::Result => {
				// rules: trigger.win-combat. A side wins if only its units remain: its units
				// there, its gear there (Deploy) and its legend trigger.
				let winner = match (attackers_left, defenders_left) {
					_ if ending.recalled => None,
					(true, false) => Some(attacker),
					(false, true) => Some(defender),
					_ => None,
				};
				if let Some(winner) = winner {
					for unit in units_of_at(self.pool, &self.state, winner, location) {
						self.queue_triggers(unit, When::WIN_COMBAT);
						// "When it wins a combat this turn, gain 2 XP." (`unl-095-219`)
						self.fire_later(None, Moment::ItWinsCombat, |_| true, Some(unit));
					}
					for gear in gear_at(self.pool, &self.state, location) {
						// A unit gear won as a unit just above.
						if self.state.object(gear).controller == winner
							&& !is_unit(self.pool, &self.state, gear)
						{
							self.queue_triggers(gear, When::WIN_COMBAT);
						}
					}
					for legend in self.state.player(winner).legend_zone.clone() {
						self.queue_triggers(legend, When::WIN_COMBAT);
					}
				}
				Some(CombatStage::Control)
			}
			CombatStage::Control => {
				let controller = self.state.battlefields[index as usize].controller;
				// rules: trigger.conquer-open. "A battlefield that was uncontrolled" (errata):
				// nobody controlled it before this combat.
				let open = controller.is_none();
				match (attackers_left, defenders_left) {
					(true, false) if controller != Some(attacker) => {
						self.establish_control(attacker, index, open);
					}
					(false, true) if controller != Some(defender) => {
						self.establish_control(defender, index, open);
					}
					(false, false) if controller.is_some() => {
						self.state.battlefields[index as usize].controller = None;
						self.events.push(Event::ControlChanged {
							battlefield: index,
							controller: None,
						});
					}
					_ => {}
				}
				if !(attackers_left && defenders_left) {
					self.state.battlefields[index as usize].contested_by = None;
				}
				Some(CombatStage::End)
			}
			CombatStage::End => {
				// "When a combat that I was in ends": those still on the board (recalled ones
				// too).
				for unit in fighters {
					if self.state.object(unit).zone.is_board() {
						self.queue_triggers(unit, When::COMBAT_END);
					}
				}
				// rules: effect.this-combat. "This combat" ends with it.
				for object in &mut self.state.objects {
					if object.combat_bonus != 0 || !object.combat_keywords.is_empty() {
						let object = std::sync::Arc::make_mut(object).change();
						object.combat_bonus = 0;
						object.combat_keywords.clear();
					}
				}
				self.events
					.push(Event::ShowdownEnded { battlefield: index });
				None
			}
		};
		match (next, &mut self.state.combat_ending) {
			(Some(next), Some(ending)) => ending.next = next,
			_ => self.state.combat_ending = None,
		}
		self.cleanup();
	}

	/// Establishes control; a Conquer if the player hasn't scored this battlefield this turn.
	pub(super) fn establish_control(&mut self, player: PlayerId, index: u8, open: bool) {
		self.state.battlefields[index as usize].controller = Some(player);
		self.events.push(Event::ControlChanged {
			battlefield: index,
			controller: Some(player),
		});
		if self.state.battlefields[index as usize]
			.scored_this_turn
			.contains(&player)
		{
			return;
		}
		if cant_score_at(self.pool, &self.state, player, index) {
			self.events.push(Event::NotScored {
				player,
				battlefield: index,
			});
		} else {
			self.conquer(player, index, open);
		}
	}

	/// rules: scoring.conquer + scoring.final-point. At Victory Score − 1, a Conquer gives the
	/// final point only if the player scored every battlefield this turn; otherwise draw a card.
	pub(super) fn conquer(&mut self, player: PlayerId, index: u8, open: bool) {
		self.state.battlefields[index as usize]
			.scored_this_turn
			.push(player);
		self.events.push(Event::Conquered {
			battlefield: index,
			player,
		});
		self.state.player_mut(player).this_turn.conquered += 1;
		self.state
			.player_mut(player)
			.this_turn
			.conquered_at
			.push(index);
		// "if I didn't conquer this turn" (rules: conquer.this-turn).
		for unit in units_of_at(self.pool, &self.state, player, Location::Battlefield(index)) {
			self.state.object_mut(unit).conquered = true;
		}
		let at_final_point = self.state.player(player).points + 1 >= self.state.victory_score;
		let scored_everything = self
			.state
			.battlefields
			.iter()
			.all(|battlefield| battlefield.scored_this_turn.contains(&player));
		if at_final_point && !scored_everything {
			self.events.push(Event::FinalPointDenied { player });
			self.draw(player, 1);
		} else if self.gain_points(player, 1, PointReason::Conquer) {
			// rules: trigger.scored. "When I score".
			let there = units_of_at(self.pool, &self.state, player, Location::Battlefield(index));
			self.happened(On::Scored, &there);
		}
		// rules: trigger.conquer. Conquer abilities of the player's units there (they trigger even
		// if the point was replaced by a card draw).
		for unit in units_of_at(self.pool, &self.state, player, Location::Battlefield(index)) {
			self.queue_triggers(unit, When::CONQUER);
			// "When I conquer a battlefield that was uncontrolled" (rules: trigger.conquer-open).
			if open {
				self.queue_triggers(unit, When::CONQUER_OPEN);
			}
		}
		// "When you conquer here" on the player's gear there (rules: keyword.deploy).
		for gear in gear_at(self.pool, &self.state, Location::Battlefield(index)) {
			if self.state.object(gear).controller == player {
				self.queue_triggers(gear, When::CONQUER);
			}
		}
		// rules: trigger.battlefield. "When you conquer here".
		let battlefield = self.state.battlefields[index as usize].object;
		self.queue_triggers_for(battlefield, When::CONQUER, player);
		// A legend's "When you conquer": "it" is the battlefield conquered ("if you have 4+ units
		// at that battlefield").
		for legend in self.state.player(player).legend_zone.clone() {
			self.queue_triggers_seen(legend, When::CONQUER, player, Some(battlefield));
		}
		// rules: trigger.from-trash. "When you conquer, you may discard 1 to return this from
		// your trash to your hand."
		for card in self.state.player(player).trash.clone() {
			if self
				.pool
				.get(&self.state.object(card).card)
				.is_some_and(|def| !def.trash_triggers.is_empty())
			{
				self.queue_triggers_seen(card, When::CONQUER, player, Some(battlefield));
			}
		}
	}
}
