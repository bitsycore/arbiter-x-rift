//! What happened (watchers), removing the dead and cleanups.

use super::*;

impl Ctx<'_> {
	pub(super) fn chose(
		&mut self,
		player: PlayerId,
		source: ObjectId,
		targets: impl IntoIterator<Item = ObjectId>,
	) {
		let targets: Vec<ObjectId> = targets.into_iter().collect();
		// rules: count.chose-enemies. A spell or a unit's ability that chose enemy units or gear.
		let by_spell_or_unit = is_unit(self.pool, &self.state, source)
			|| matches!(
				card_type(self.pool, &self.state, source),
				Some(CardType::Spell | CardType::Unit)
			);
		let enemies = targets.iter().any(|id| {
			let object = self.state.object(*id);
			object.controller != player
				&& object.zone.is_board()
				&& (is_unit(self.pool, &self.state, *id)
					|| card_type(self.pool, &self.state, *id) == Some(CardType::Gear))
		});
		if by_spell_or_unit && enemies {
			self.state.player_mut(player).this_turn.chose_enemies += 1;
		}
		// rules: count.chose-enemy-units. Whatever chose them: a legend's or a gear's ability too.
		if targets.iter().any(|id| {
			let object = self.state.object(*id);
			object.controller != player
				&& object.zone.is_board()
				&& is_unit(self.pool, &self.state, *id)
		}) {
			self.state.player_mut(player).this_turn.chose_enemy_units.0 += 1;
		}
		let mine: Vec<ObjectId> = targets
			.into_iter()
			.filter(|id| {
				let object = self.state.object(*id);
				object.controller == player && object.zone.is_board()
			})
			.collect();
		if !mine.is_empty() {
			self.happened(On::Chosen, &mine);
			// rules: trigger.chosen-by-spell. "When you choose me with a spell".
			if card_type(self.pool, &self.state, source) == Some(CardType::Spell) {
				// rules: trigger.chosen-here. "When a player chooses a friendly unit here with a
				// spell for the first time each turn": the battlefield's, for that player.
				for unit in &mine {
					if let Zone::Battlefield(index) = self.state.object(*unit).zone
						&& is_unit(self.pool, &self.state, *unit)
						&& !self
							.state
							.player(player)
							.this_turn
							.chose_at
							.contains(&index)
					{
						self.state.player_mut(player).this_turn.chose_at.push(index);
						self.queue_here(On::ChosenBySpell, index, *unit, player);
					}
				}
				self.happened(On::ChosenBySpell, &mine);
			}
		}
	}

	pub(crate) fn happened(&mut self, on: On, subjects: &[ObjectId]) {
		self.happened_by(on, subjects, None);
	}

	/// `happened`, seen only by the objects `by` controls when set ("When you [Stun] an enemy
	/// unit": the player whose effect did it; rules: trigger.by-you).
	pub(crate) fn happened_by(&mut self, on: On, subjects: &[ObjectId], by: Option<PlayerId>) {
		arbiter_x_kernel::prof!("happened");
		for subject in subjects {
			self.queue_triggers(*subject, When::me(on));
		}
		let watchers: Vec<(ObjectId, Vec<When>)> = self
			.state
			.objects
			.iter()
			.filter(|object| {
				object.zone.is_board()
					|| matches!(object.zone, Zone::LegendZone(_) | Zone::Trash(_))
			})
			.filter(|object| by.is_none_or(|by| object.controller == by))
			// rule 383.2.c.2: a unit that dies with others does not see them die.
			.filter(|object| on != On::Dies || !subjects.contains(&object.id))
			.filter_map(|object| {
				let card = effective_card(self.pool, &self.state, object.id)?;
				let mut whens: Vec<When> = Vec::new();
				// rules: trigger.from-trash. A card in a trash watches with its triggers from there.
				let triggers = match object.zone {
					Zone::Trash(_) => &card.trash_triggers,
					_ => &card.triggers,
				};
				for trigger in triggers {
					if trigger.when.on == on
						&& !trigger.when.is_mine()
						&& !whens.contains(&trigger.when)
					{
						whens.push(trigger.when);
					}
				}
				(!whens.is_empty()).then_some((object.id, whens))
			})
			.collect();
		if watchers.is_empty() {
			return;
		}
		for subject in subjects {
			for (watcher, whens) in &watchers {
				for when in whens.iter().filter(|when| when.together == 0) {
					if self.sees(*watcher, *when, *subject) {
						let controller = self.state.object(*watcher).controller;
						self.queue_triggers_seen(*watcher, *when, controller, Some(*subject));
					}
				}
			}
		}
		for (watcher, whens) in &watchers {
			for when in whens.iter().filter(|when| when.together > 0) {
				let seen: Vec<ObjectId> = subjects
					.iter()
					.copied()
					.filter(|subject| self.sees(*watcher, *when, *subject))
					.collect();
				if seen.len() >= when.together as usize {
					// "When you defend at a battlefield, you may move me there.": the first
					// of them is "it".
					let controller = self.state.object(*watcher).controller;
					self.queue_triggers_seen(*watcher, *when, controller, seen.first().copied());
				}
			}
		}
	}

	/// Whether `watcher` sees what happened to `subject` as `when` describes it ("a friendly
	/// unit", "an enemy unit here": from the watcher's controller and battlefield).
	pub(super) fn sees(&self, watcher: ObjectId, when: When, subject: ObjectId) -> bool {
		let query = Query::from(when.who).filtered(when.filter);
		in_query(
			self.pool,
			&self.state,
			self.state.object(watcher).controller,
			watcher,
			battlefield_of(&self.state, watcher),
			&query,
			subject,
		)
	}

	/// A dead unit goes to its owner's trash (its "when I die" abilities already triggered).
	pub(super) fn remove_dead(&mut self, unit: ObjectId) {
		let owner = self.state.object(unit).owner;
		let card = self.state.object(unit).card.clone();
		// "If a unit died this turn" counts by the controller at death.
		let controller = self.state.object(unit).controller;
		match effective_card(self.pool, &self.state, unit).map(|card| card.card_type) {
			Some(CardType::Unit) => {
				let beginning = self.state.turn.phase == crate::Phase::Beginning
					&& self.state.turn.player == controller;
				// rules: card.unit-gear. A gear died too.
				let gear = is_gear(self.pool, &self.state, unit);
				let flags = &mut self.state.player_mut(controller).this_turn;
				flags.units_died += 1;
				flags.died_in_beginning |= beginning;
				flags.gear_died += u32::from(gear);
			}
			Some(CardType::Gear) => self.state.player_mut(controller).this_turn.gear_died += 1,
			_ => {}
		}
		self.move_object(unit, Zone::Trash(owner), Position::Bottom);
		self.events.push(Event::UnitKilled { unit, card });
		// rules: trigger.if-kills. "If this kills it": the reflexive ability triggers.
		let (killed, waiting): (Vec<PendingTrigger>, Vec<PendingTrigger>) =
			std::mem::take(&mut self.state.if_kills)
				.into_iter()
				.partition(|trigger| trigger.it == Some(unit));
		self.state.if_kills = waiting;
		for trigger in killed {
			self.triggers(trigger);
		}
	}

	/// State-based checks, repeated until nothing changes (rules: cleanup). Implemented steps:
	/// 1 win, 3a lethal damage, 4 control loss, 8 remove Contested, 8a apply Contested.
	/// Staging (6–7) is derived on demand by `staged_fights`; 9–10 happen in `main_phase_step`.
	pub(crate) fn cleanup(&mut self) {
		arbiter_x_kernel::prof!("cleanup");
		self.cleanup_from(Vec::new());
		self.forget_killer();
	}

	/// Once an effect has resolved, with nothing of it left to ask or to do, what dies next is
	/// not its kill (rules: trigger.you-kill).
	pub(super) fn forget_killer(&mut self) {
		if matches!(self.state.killer, Some((Some(_), _)))
			&& self.state.prompt.is_none()
			&& self.state.resume.is_none()
		{
			self.state.killer = None;
		}
	}

	/// `cleanup`, with the units whose death was already replaced in it (`replaced`). It stops
	/// while deaths wait for a replacement question (rules: replacement.optional).
	pub(super) fn cleanup_from(&mut self, mut replaced: Vec<ObjectId>) {
		for _ in 0..64 {
			if matches!(self.state.prompt, Some(Prompt::Replace(_))) {
				return;
			}
			self.check_win();
			if self.state.winner.is_some() {
				return;
			}
			let mut changed = self.kill_lethal(&mut replaced, None);
			let open = !self.state.is_closed();
			for index in 0..self.state.battlefields.len() {
				let location = Location::Battlefield(index as u8);
				let fight_here = self
					.state
					.showdown
					.as_ref()
					.is_some_and(|showdown| showdown.battlefield == index as u8)
					|| self
						.state
						.combat_ending
						.as_ref()
						.is_some_and(|ending| ending.rest.battlefield == index as u8);
				// 4: lose control of a battlefield where you have no units (Open state, no fight).
				if let Some(controller) = self.state.battlefields[index].controller
					&& open
					&& !fight_here
					&& units_of_at(self.pool, &self.state, controller, location).is_empty()
				{
					self.state.battlefields[index].controller = None;
					self.events.push(Event::ControlChanged {
						battlefield: index as u8,
						controller: None,
					});
					changed = true;
				}
				// Facedown cards whose owner doesn't control the battlefield are trashed (rule 107.3.d).
				let controller = self.state.battlefields[index].controller;
				let lost: Vec<ObjectId> = self.state.battlefields[index]
					.facedown
					.iter()
					.copied()
					.filter(|card| Some(self.state.object(*card).owner) != controller)
					.collect();
				for card in lost {
					let owner = self.state.object(card).owner;
					let name = self.state.object(card).card.clone();
					self.move_object(card, Zone::Trash(owner), Position::Bottom);
					self.events.push(Event::FacedownTrashed {
						battlefield: index as u8,
						card: name,
					});
					changed = true;
				}
				// More facedown cards than the zone now holds (an extra slot gone): the last ones
				// hidden are trashed (rule 107.3.b.2; rules: hide.extra).
				if let Some(controller) = controller {
					let slots = hide_slots(self.pool, &self.state, controller, index as u8);
					while self.state.battlefields[index].facedown.len() > slots {
						let Some(&card) = self.state.battlefields[index].facedown.last() else {
							break;
						};
						let owner = self.state.object(card).owner;
						let name = self.state.object(card).card.clone();
						self.move_object(card, Zone::Trash(owner), Position::Bottom);
						self.events.push(Event::FacedownTrashed {
							battlefield: index as u8,
							card: name,
						});
						changed = true;
					}
				}
				// 5: unattached non-unit gear at a battlefield is recalled to its controller's
				// base, unless it has Deploy (rules: cleanup.recall-gear; 149.3): a gear that
				// stopped being a unit there (rules: effect.unit-gear).
				let stray: Vec<ObjectId> = self
					.state
					.objects_at(location)
					.iter()
					.copied()
					.filter(|id| {
						let object = self.state.object(*id);
						card_type(self.pool, &self.state, *id) == Some(CardType::Gear)
							&& !is_unit(self.pool, &self.state, *id)
							&& object.attached_to.is_none()
							&& !self
								.pool
								.get(&object.card)
								.is_some_and(|card| card.has_keyword(Keyword::Deploy))
					})
					.collect();
				for gear in stray {
					let base = Location::Base(self.state.object(gear).controller);
					self.relocate(gear, base);
					self.events.push(Event::Recalled { unit: gear });
					changed = true;
				}
				// 8: remove Contested if the contester has no units there and no fight is ongoing.
				if let Some(contester) = self.state.battlefields[index].contested_by
					&& !fight_here
					&& units_of_at(self.pool, &self.state, contester, location).is_empty()
				{
					self.state.battlefields[index].contested_by = None;
					changed = true;
				}
				// 8a: units at an uncontested battlefield their controller doesn't control → Contested.
				if self.state.battlefields[index].contested_by.is_none() && !fight_here {
					let controller = self.state.battlefields[index].controller;
					let intruder = self.state.active_players().find(|player| {
						Some(*player) != controller
							&& !units_of_at(self.pool, &self.state, *player, location).is_empty()
					});
					if let Some(intruder) = intruder {
						self.state.battlefields[index].contested_by = Some(intruder);
						self.forget_excess();
						self.events.push(Event::Contested {
							battlefield: index as u8,
							player: intruder,
						});
						changed = true;
					}
				}
			}
			// rules: showdown.becomes-combat.
			self.showdown_becomes_combat();
			// rules: combat.join. Units that joined an ongoing combat are designated.
			self.designate_joined();
			if !changed {
				// "If this kills it" waits for one cleanup only.
				if !self.state.if_kills.is_empty() {
					self.state.if_kills.clear();
				}
				self.check_mighty();
				return;
			}
		}
		// State-based checks that never settle are an engine bug: fail loudly in tests and
		// fuzz runs (debug builds); a release game keeps the state as it is.
		debug_assert!(false, "cleanup did not settle after 64 passes");
	}
}
