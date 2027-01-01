//! Deaths: lethal damage, replacements, killing and countering.

use super::*;

impl Ctx<'_> {
	/// Kills every unit with lethal damage (non-zero damage ≥ Might). Returns true if any died,
	/// had its death replaced or waits for a replacement question. A death is replaced once
	/// (`replaced`): a unit still lethal after its replacement dies. `combat`: the rest of a
	/// combat, kept while a question is open.
	pub(super) fn kill_lethal(
		&mut self,
		replaced: &mut Vec<ObjectId>,
		combat: Option<CombatRest>,
	) -> bool {
		let lethal: Vec<ObjectId> = board_units(self.pool, &self.state)
			.into_iter()
			.filter(|unit| {
				let object = self.state.object(*unit);
				let damage = object.damage;
				damage > 0
					&& (damage >= might(self.pool, &self.state, *unit)
						// rules: damage.any-kills. Any amount of that player's damage is lethal.
						|| (object.damaged_by != 0
							&& self.state.players.iter().any(|player| {
								player.id != object.controller
									&& object.damaged_by & (1 << player.id.0) != 0
									&& any_damage_kills(self.pool, &self.state, player.id)
							})))
			})
			.collect();
		if lethal.is_empty() {
			return false;
		}
		self.kill_batch(lethal, replaced, combat);
		true
	}

	/// Units die at once (rules: replacement.die, replacement.optional): replacements first,
	/// then the others die together. A "you may … instead" replacement is asked
	/// (`Prompt::Replace`) when no other question is open; the deaths then wait for the answers
	/// and `true` is returned. A kill while deaths wait joins them.
	pub(super) fn kill_batch(
		&mut self,
		units: Vec<ObjectId>,
		replaced: &mut Vec<ObjectId>,
		combat: Option<CombatRest>,
	) -> bool {
		let zones: Vec<(ObjectId, Zone)> = units
			.iter()
			.map(|unit| (*unit, self.state.object(*unit).zone))
			.collect();
		if !self.settling
			&& let Some(Prompt::Replace(deaths)) = &mut self.state.prompt
		{
			for (unit, zone) in zones {
				if !deaths.units.iter().any(|(id, _)| *id == unit) {
					deaths.units.push((unit, zone));
				}
			}
			return true;
		}
		if self.settling || self.state.prompt.is_some() {
			// Another question is open: the first replacement that can be used is taken.
			let mut dead = Vec::new();
			for unit in units {
				if !replaced.contains(&unit) && self.replace_death(unit) {
					replaced.push(unit);
				} else {
					dead.push(unit);
				}
			}
			self.die_at_once(&dead);
			return false;
		}
		self.state.prompt = Some(Prompt::Replace(Box::new(Deaths {
			units: zones,
			declined: Vec::new(),
			replaced: replaced.clone(),
			asking: None,
			first: None,
			combat,
		})));
		match self.settle_deaths() {
			Some(deaths) => {
				*replaced = deaths.replaced;
				false
			}
			None => true,
		}
	}

	/// Goes on with the deaths of `Prompt::Replace`: replacements that are not asked are used,
	/// the next "you may" one is asked (`None`: the prompt stays open), or every unit left dies
	/// at once and the finished deaths are returned.
	pub(super) fn settle_deaths(&mut self) -> Option<Deaths> {
		let Some(Prompt::Replace(mut deaths)) = self.state.prompt.take() else {
			return None;
		};
		deaths.asking = None;
		let mut index = 0;
		while index < deaths.units.len() {
			let (unit, zone) = deaths.units[index];
			if self.state.object(unit).zone != zone {
				deaths.units.remove(index);
				continue;
			}
			if deaths.replaced.contains(&unit) {
				index += 1;
				continue;
			}
			let found: Vec<DeathReplacement> = self
				.death_replacements(unit)
				.into_iter()
				.filter(|found| !deaths.declined.contains(&(unit, found.source)))
				.collect();
			// rules: replacement.order. Several: the unit's controller chooses the first.
			let mut sources: Vec<ObjectId> = Vec::new();
			for found in &found {
				if !sources.contains(&found.source) {
					sources.push(found.source);
				}
			}
			let first = deaths
				.first
				.filter(|(of, _)| *of == unit)
				.and_then(|(_, source)| found.iter().find(|found| found.source == source));
			if first.is_none() && sources.len() > 1 {
				deaths.asking = Some(DeathQuestion {
					unit,
					source: sources[0],
					player: self.state.object(unit).controller,
					victims: Vec::new(),
					order: sources,
					ways: Vec::new(),
				});
				self.state.prompt = Some(Prompt::Replace(deaths));
				return None;
			}
			// The replacements of this death that must apply and kill their source.
			let must_apply = sources
				.iter()
				.filter(|source| {
					found.iter().any(|other| {
						other.source == **source
							&& !other.optional
							&& uses_its_source(&other.instead)
					})
				})
				.count();
			let Some(found) = first.or(found.first()) else {
				index += 1;
				continue;
			};
			deaths.first = None;
			// rules: replacement.which. "If a friendly unit would die, kill this instead" with
			// several dying: its controller chooses the unit. Asked unit by unit; the last one
			// it could save gets it.
			// It must apply to one of them: it can be kept for a later unit only while
			// there are at least as many of those as such replacements left for this one,
			// or one of them would go unused.
			let kept_for = deaths.units[index + 1..]
				.iter()
				.filter(|(other, zone)| {
					self.state.object(*other).zone == *zone
						&& !deaths.replaced.contains(other)
						&& !deaths.declined.contains(&(*other, found.source))
						&& self
							.death_replacements(*other)
							.iter()
							.any(|later| later.source == found.source)
				})
				.count();
			if !found.optional && uses_its_source(&found.instead) && kept_for >= must_apply.max(1) {
				deaths.asking = Some(DeathQuestion {
					unit,
					source: found.source,
					player: found.controller,
					victims: Vec::new(),
					order: Vec::new(),
					ways: Vec::new(),
				});
				self.state.prompt = Some(Prompt::Replace(deaths));
				return None;
			}
			if !found.optional {
				self.settling = true;
				self.apply_replacement(unit, found, None, None);
				self.settling = false;
				deaths.replaced.push(unit);
				deaths.units.remove(index);
				continue;
			}
			let dying: Vec<ObjectId> = deaths.units.iter().map(|(id, _)| *id).collect();
			let victims = if found.kill_other {
				self.victims(unit, found.controller, &dying)
			} else {
				Vec::new()
			};
			if found.kill_other && victims.is_empty() {
				deaths.declined.push((unit, found.source));
				continue;
			}
			deaths.asking = Some(DeathQuestion {
				unit,
				source: found.source,
				player: found.controller,
				victims,
				order: Vec::new(),
				ways: self.ways_to_pay(found),
			});
			self.state.prompt = Some(Prompt::Replace(deaths));
			return None;
		}
		let dead: Vec<ObjectId> = deaths.units.iter().map(|(id, _)| *id).collect();
		self.die_at_once(&dead);
		Some(*deaths)
	}

	/// rules: replacement.paid. The ways to pay a replacement's Power, when there are several.
	fn ways_to_pay(&self, found: &DeathReplacement) -> Vec<Vec<Domain>> {
		let Effect::Pay { power, .. } = &found.instead else {
			return Vec::new();
		};
		let domains = card_domains(self.pool, &self.state, found.source);
		let ways = power_options(self.pool, &self.state, found.controller, power, &domains);
		if ways.len() > 1 { ways } else { Vec::new() }
	}

	/// The units that may die for "you may kill a friendly unit to …": the other friendly units
	/// on the board, except those dying with it.
	pub(super) fn victims(
		&self,
		unit: ObjectId,
		controller: PlayerId,
		dying: &[ObjectId],
	) -> Vec<ObjectId> {
		board_units(self.pool, &self.state)
			.into_iter()
			.filter(|other| {
				*other != unit
					&& !dying.contains(other)
					&& self.state.object(*other).controller == controller
			})
			.collect()
	}

	/// Whether a death replacement question is open (`Prompt::Replace`).
	pub(crate) fn replacing(&self) -> bool {
		matches!(
			&self.state.prompt,
			Some(Prompt::Replace(deaths)) if deaths.asking.is_some()
		)
	}

	/// The pending `Decision::UseReplacement`.
	pub(super) fn replace_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Replace(deaths)) = &self.state.prompt else {
			return None;
		};
		let question = deaths.asking.as_ref()?;
		let decision = if question.order.is_empty() {
			Decision::UseReplacement {
				unit: question.unit,
				source: question.source,
				victims: question.victims.clone(),
				ways: question.ways.clone(),
			}
		} else {
			Decision::OrderReplacements {
				unit: question.unit,
				sources: question.order.clone(),
			}
		};
		Some(Pending::Awaiting {
			player: question.player,
			decision,
		})
	}

	/// The answer to `Decision::OrderReplacements` (rules: replacement.order): the replacement
	/// of `source` is applied first, or asked first if it is a "you may" one.
	pub(crate) fn order_replacement(&mut self, source: ObjectId) {
		let Some(Prompt::Replace(mut deaths)) = self.state.prompt.take() else {
			return;
		};
		if let Some(question) = &deaths.asking
			&& question.order.contains(&source)
		{
			deaths.first = Some((question.unit, source));
		}
		self.state.prompt = Some(Prompt::Replace(deaths));
		self.deaths_go_on();
	}

	/// The deaths go on after an answer; once they are over, the combat or the effect they
	/// interrupted.
	fn deaths_go_on(&mut self) {
		if let Some(deaths) = self.settle_deaths() {
			if let Some(rest) = deaths.combat {
				self.state.killer = None;
				self.finish_combat(rest);
			}
			self.resume();
			self.cleanup_from(deaths.replaced);
		}
	}

	/// The answer to `Decision::UseReplacement` (rules: replacement.optional): use it (killing
	/// `victim` first for "you may kill a friendly unit to …", recycling `recycle` for its
	/// Power when there are several ways) or not; then the deaths go on.
	pub(crate) fn answer_replacement(
		&mut self,
		use_it: bool,
		victim: Option<ObjectId>,
		recycle: Option<Vec<Domain>>,
	) {
		let Some(Prompt::Replace(mut deaths)) = self.state.prompt.take() else {
			return;
		};
		let Some(question) = deaths.asking.take_if(|question| question.order.is_empty()) else {
			self.state.prompt = Some(Prompt::Replace(deaths));
			return;
		};
		let recycle = recycle.filter(|recycle| question.ways.contains(recycle));
		let found = self
			.death_replacements(question.unit)
			.into_iter()
			.find(|found| {
				found.source == question.source
					&& (found.optional || uses_its_source(&found.instead))
			});
		match found {
			Some(found)
				if use_it
					&& (!found.kill_other
						|| victim.is_some_and(|victim| question.victims.contains(&victim))) =>
			{
				self.settling = true;
				self.apply_replacement(question.unit, &found, victim, recycle);
				self.settling = false;
				deaths.replaced.push(question.unit);
				deaths.units.retain(|(id, _)| *id != question.unit);
			}
			_ => deaths.declined.push((question.unit, question.source)),
		}
		self.state.prompt = Some(Prompt::Replace(deaths));
		self.deaths_go_on();
	}

	/// Units die at once: their "when … dies" abilities first (rule 383.2.c.3: deathknells are
	/// processed just before the units leave the board), then they go to the trash.
	pub(super) fn die_at_once(&mut self, dead: &[ObjectId]) {
		if dead.is_empty() {
			return;
		}
		// rules: effect.banish-kept. The Equipment a unit wore as it died.
		for unit in dead {
			let wore: Vec<ObjectId> = self
				.state
				.objects
				.iter()
				.filter(|gear| gear.attached_to == Some(*unit) && gear.zone.is_board())
				.map(|gear| gear.id)
				.collect();
			self.state.object_mut(*unit).wore = wore;
		}
		self.happened(On::Dies, dead);
		// rules: trigger.you-kill. By the effect resolving, or in a combat by the other side.
		if let Some((by, spell)) = self.state.killer {
			for player in self.state.turn_order.clone() {
				let killed: Vec<ObjectId> = dead
					.iter()
					.copied()
					.filter(|unit| match by {
						Some(by) => by == player,
						None => self.state.object(*unit).controller != player,
					})
					.collect();
				if killed.is_empty() {
					continue;
				}
				self.happened_by(On::YouKill, &killed, Some(player));
				if spell {
					self.happened_by(On::YouKillWithSpell, &killed, Some(player));
				}
			}
		}
		for unit in dead {
			self.fire_later(None, Moment::ItDies, |_| true, Some(*unit));
		}
		self.died_here(dead);
		for unit in dead {
			self.remove_dead(*unit);
		}
	}

	/// rules: replacement.die. If something replaces `unit`'s death, the first that can be used
	/// happens instead (at once, off the chain; a "you may" one is taken) and `true` is
	/// returned. Used when no question can be asked.
	pub(super) fn replace_death(&mut self, unit: ObjectId) -> bool {
		let Some(found) = self.death_replacements(unit).into_iter().next() else {
			return false;
		};
		self.apply_replacement(unit, &found, None, None);
		true
	}

	/// Uses a replacement of `unit`'s death: its cost first ("you may kill a friendly unit to
	/// …": `victim`, else the one with the least Might; "you may pay …": the runes of `recycle`,
	/// else the first way that works), then its instructions, "it" being the unit.
	pub(super) fn apply_replacement(
		&mut self,
		unit: ObjectId,
		found: &DeathReplacement,
		victim: Option<ObjectId>,
		recycle: Option<Vec<Domain>>,
	) {
		let source = found.source;
		let controller = found.controller;
		if found.shield && !self.state.object(unit).shields.is_empty() {
			self.state.object_mut(unit).shields.remove(0);
		}
		let card = self.state.object(source).card.clone();
		self.events
			.push(Event::DeathReplaced { unit, source, card });
		if found.once_per_turn {
			self.state
				.player_mut(controller)
				.this_turn
				.used
				.push((source, REPLACEMENT_USE));
		}
		// rules: replacement.paid. "You may kill a friendly unit to …": paid first.
		if found.kill_other {
			let victim = victim.or_else(|| {
				self.victims(unit, controller, &[])
					.into_iter()
					.min_by_key(|other| (might(self.pool, &self.state, *other), *other))
			});
			if let Some(victim) = victim {
				self.kill(victim);
			}
		}
		let item = ChainItem::new(source, controller, Some(unit), Some(found.instead.clone()));
		// rules: replacement.paid. Paid at once: the way chosen, else the first that works.
		if let Effect::Pay {
			energy,
			power,
			exhaust,
			effect,
			..
		} = &found.instead
		{
			let domains = card_domains(self.pool, &self.state, source);
			let recycle = recycle.unwrap_or_else(|| {
				power_options(self.pool, &self.state, controller, power, &domains)
					.into_iter()
					.next()
					.unwrap_or_default()
			});
			self.pay_cost(controller, *energy, power, &domains, &recycle);
			if *exhaust {
				self.exhaust(source);
			}
			self.execute(&item, Some(effect));
			return;
		}
		self.execute(&item, Some(&found.instead));
	}

	/// The replacements of `unit`'s death that can be used now, in order: a shield on the unit,
	/// then its own ("If I would die"), its Equipment's, then those of the objects watching it
	/// ("The next time a friendly unit would die"). Units only, except shields.
	pub(super) fn death_replacements(&self, unit: ObjectId) -> Vec<DeathReplacement> {
		let mut found = Vec::new();
		// "The next time it dies this turn, you may pay [Fury] to …": only while it can be paid.
		if let Some(shield) = self.state.object(unit).shields.first()
			&& self.payable(shield.source, shield.controller, &shield.instead)
		{
			found.push(DeathReplacement {
				source: shield.source,
				controller: shield.controller,
				instead: shield.instead.clone(),
				once_per_turn: false,
				kill_other: false,
				shield: true,
				optional: matches!(shield.instead, Effect::Pay { .. }),
			});
		}
		let Some(own) = effective_card(self.pool, &self.state, unit) else {
			return found;
		};
		if own.card_type != CardType::Unit {
			return found;
		}
		let controller = self.state.object(unit).controller;
		for replacement in own
			.replacements
			.iter()
			.filter(|replacement| !replacement.attached && replacement.who == TargetKind::ME)
		{
			if replacement.once_per_turn
				&& self
					.state
					.player(controller)
					.this_turn
					.used
					.contains(&(unit, REPLACEMENT_USE))
			{
				continue;
			}
			// "You may kill a friendly unit to …": only with another friendly unit.
			if replacement.kill_other && self.victims(unit, controller, &[]).is_empty() {
				continue;
			}
			if !self.payable(unit, controller, &replacement.instead) {
				continue;
			}
			found.push(DeathReplacement {
				source: unit,
				controller,
				instead: replacement.instead.clone(),
				once_per_turn: replacement.once_per_turn,
				kill_other: replacement.kill_other,
				shield: false,
				optional: replacement.optional(),
			});
		}
		for object in &self.state.objects {
			if object.attached_to == Some(unit)
				&& object.zone.is_board()
				&& let Some(card) = self.pool.get(&object.card)
				&& let Some(replacement) = card
					.replacements
					.iter()
					.find(|replacement| replacement.attached)
			{
				found.push(DeathReplacement {
					source: object.id,
					controller: object.controller,
					instead: replacement.instead.clone(),
					once_per_turn: false,
					kill_other: false,
					shield: false,
					optional: replacement.optional(),
				});
			}
		}
		for object in &self.state.objects {
			if object.id == unit
				|| !(object.zone.is_board() || matches!(object.zone, Zone::LegendZone(_)))
			{
				continue;
			}
			let Some(card) = effective_card(self.pool, &self.state, object.id) else {
				continue;
			};
			for replacement in &card.replacements {
				if replacement.attached || replacement.who == TargetKind::ME {
					continue;
				}
				// "its controller may pay …": the dying unit's controller decides and pays.
				let payer = if replacement.its_controller {
					controller
				} else {
					object.controller
				};
				let query = Query::from(replacement.who);
				if in_query(
					self.pool,
					&self.state,
					object.controller,
					object.id,
					battlefield_of(&self.state, object.id),
					&query,
					unit,
				) && passes(self.pool, &self.state, replacement.filter, unit)
					// rules: replacement.weaker. "If it has less Might than me".
					&& (!replacement.weaker
						|| might(self.pool, &self.state, unit)
							< might(self.pool, &self.state, object.id))
					&& self.payable(object.id, payer, &replacement.instead)
				{
					found.push(DeathReplacement {
						source: object.id,
						controller: payer,
						instead: replacement.instead.clone(),
						once_per_turn: false,
						kill_other: false,
						shield: false,
						optional: replacement.optional(),
					});
				}
			}
		}
		found
	}

	/// Whether `player` can pay what a replacement costs ("you may pay [Rainbow] and exhaust
	/// me"), `source` exhausting.
	pub(super) fn payable(&self, source: ObjectId, player: PlayerId, instead: &Effect) -> bool {
		trigger_cost(instead).is_none_or(|(energy, power, exhaust)| {
			can_pay(
				self.pool,
				&self.state,
				player,
				source,
				energy,
				power,
				exhaust,
			)
		})
	}

	/// Counters a chain item chosen as `kind` by `player` (rule 426): a spell goes to its owner's trash (hand
	/// with `to_hand`); an ability (chosen by its source's id, the newest that fits) just leaves
	/// the chain.
	pub(super) fn counter(
		&mut self,
		spell: ObjectId,
		kind: TargetKind,
		player: PlayerId,
		to_hand: bool,
	) {
		let what = kind.selector().what;
		let Some(index) = self.state.chain.iter().rposition(|item| {
			item.card == spell && counterable(self.pool, &self.state, item, what, player)
		}) else {
			return;
		};
		let item = self.state.chain.remove(index);
		if item.ability.is_some() {
			let card = self.state.object(spell).card.clone();
			self.events.push(Event::Countered {
				object: spell,
				card,
				ability: true,
			});
			return;
		}
		let owner = self.state.object(spell).owner;
		let card = self.state.object(spell).card.clone();
		// rule 829.1.b.1: a spell played for its Flow cost is banished when it leaves the
		// chain, countered or not.
		let zone = if item.flow {
			Zone::Banishment(owner)
		} else if to_hand {
			Zone::Hand(owner)
		} else {
			Zone::Trash(owner)
		};
		self.move_object(spell, zone, Position::Bottom);
		self.events.push(Event::Countered {
			object: spell,
			card,
			ability: false,
		});
	}

	pub(super) fn kill(&mut self, unit: ObjectId) {
		// rules: replacement.die, replacement.optional.
		self.kill_batch(vec![unit], &mut Vec::new(), None);
	}

	/// rules: trigger.dies-here. "When a unit dies here": the battlefield's triggers, for the
	/// controller of each unit dying there.
	pub(super) fn died_here(&mut self, dead: &[ObjectId]) {
		for unit in dead {
			if let Zone::Battlefield(index) = self.state.object(*unit).zone {
				let player = self.state.object(*unit).controller;
				self.queue_here(On::DiesHere, index, *unit, player);
			}
		}
	}

	/// Something happened to `subjects` at once (rules: trigger.queue, trigger.watch): first
	/// their own abilities on it ("When I attack"), then, for each of them, the abilities of the
	/// objects watching ("When a friendly unit dies", "When an enemy unit here dies"), then once
	/// for all of them, "one or more" watchers ("When one or more enemy units die"). Watchers are
	/// on the board or in a legend zone, and see the subjects as they are now (a dying unit is
	/// still on the board).
	/// "When you choose me": the objects of `player` that its spell or ability just chose
	/// (rules: trigger.chosen).
	/// The gear `source` made a unit stops being one (rules: effect.unit-gear).
	pub(super) fn stop_unit_gear(&mut self, source: ObjectId) {
		let gear: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| object.unit_by == Some(source))
			.map(|object| object.id)
			.collect();
		for id in gear {
			self.state.object_mut(id).unit_by = None;
			if self.state.object(id).zone.is_board() {
				let card = self.state.object(id).card.clone();
				self.events.push(Event::BecameUnit {
					object: id,
					card,
					unit: false,
				});
			}
		}
	}
}

/// Whether a replacement uses up its source ("kill this instead"): it saves one unit only.
pub(super) fn uses_its_source(instead: &Effect) -> bool {
	instead.parts().iter().any(|part| {
		matches!(
			part,
			Effect::KillSelf
				| Effect::BanishSelf
				| Effect::Kill {
					target: TargetKind::ME
				}
		)
	})
}
