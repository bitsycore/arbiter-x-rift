//! Executing effects: amounts, targets, the chain, every instruction.

use super::*;
use crate::state::Picking;

impl Ctx<'_> {
	/// The number an amount stands for as `item` resolves: written, counted, or the Might of a
	/// unit (`None` if that unit has left the board). `MIGHT_MAX` at most.
	pub(super) fn amount(&self, item: &ChainItem, amount: &Amount) -> Option<u32> {
		(self.amount_read(item, amount)).map(|amount| amount.min(MIGHT_MAX))
	}

	fn amount_read(&self, item: &ChainItem, amount: &Amount) -> Option<u32> {
		match amount {
			Amount::Fixed(amount) => Some(*amount),
			Amount::Plus { plus, count } => self
				.amount(item, &Amount::Count(count.clone()))
				.map(|counted| counted.saturating_add(*plus)),
			Amount::Each { each, count } => self
				.amount(item, &Amount::Count(count.clone()))
				.map(|counted| counted.saturating_mul(*each)),
			// "for each enemy unit there": at the chosen unit's battlefield.
			Amount::Count(count)
				if count
					.query()
					.is_some_and(|query| query.place == TargetPlace::There) =>
			{
				let there = item
					.target
					.and_then(|target| battlefield_of(&self.state, target));
				Some(counted_at(
					self.pool,
					&self.state,
					item.controller,
					item.card,
					there,
					count,
				))
			}
			Amount::Count(count) => Some(counted(
				self.pool,
				&self.state,
				item.controller,
				item.card,
				count,
			)),
			Amount::MightOf { might_of } => self
				.effect_target(item, *might_of)
				.map(|unit| might(self.pool, &self.state, unit)),
			// rules: discard. The card discarded last by this effect's controller.
			Amount::Discarded { discarded } => {
				let card = self
					.state
					.player(item.controller)
					.this_turn
					.last_discarded?;
				let def = self.pool.get(&self.state.object(card).card)?;
				Some(match discarded {
					crate::cards::ShownValue::Might => def.might.unwrap_or(0),
					crate::cards::ShownValue::Power => def.power_cost,
					crate::cards::ShownValue::Energy => def.energy_cost,
				})
			}
			// rules: keyword.value.
			Amount::KeywordOf {
				keyword_of,
				keyword,
			} => self
				.effect_target(item, *keyword_of)
				.and_then(|unit| effective_card(self.pool, &self.state, unit))
				.map(|card| card.keyword_value(*keyword)),
			Amount::DamageOn { damage_on } => self
				.effect_target(item, *damage_on)
				.map(|unit| self.state.object(unit).damage),
			Amount::EnergyCost { energy_cost } => self
				.effect_target(item, *energy_cost)
				.and_then(|card| cost_card(self.pool, &self.state, card))
				.map(|def| def.energy_cost),
			// rules: effect.recycle. Its Might as it last was on the board.
			Amount::Recycled { recycled } => {
				let unit = self.state.player(item.controller).this_turn.last_recycled?;
				let def = self.pool.get(&self.state.object(unit).card)?;
				Some(match recycled {
					crate::cards::ShownValue::Might => might(self.pool, &self.state, unit),
					crate::cards::ShownValue::Power => def.power_cost,
					crate::cards::ShownValue::Energy => def.energy_cost,
				})
			}
			// The card shown off by this spell, or by the permanent whose ability this is.
			Amount::Shown { shown } => {
				let card = item.shown.or(self.state.object(item.card).shown)?;
				let def = self.pool.get(&self.state.object(card).card)?;
				let kept = self
					.state
					.shown_might
					.iter()
					.find(|(seen, _)| *seen == card)
					.map(|(_, value)| *value);
				Some(match shown {
					crate::cards::ShownValue::Might if kept.is_some() => kept.unwrap_or(0),
					crate::cards::ShownValue::Might if self.state.object(card).zone.is_board() => {
						might(self.pool, &self.state, card)
					}
					crate::cards::ShownValue::Might => def.might.unwrap_or(0),
					crate::cards::ShownValue::Power => def.power_cost,
					crate::cards::ShownValue::Energy => def.energy_cost,
				})
			}
		}
	}

	/// The unit an effect applies to on resolution: its source for `me` (if still on the board),
	/// else the chosen target if it is still legal. `None` = the instruction is Ignored.
	/// True if a question is open that the next repeat of an instruction can't add to (a
	/// discard waits for all its cards: "discard 1" three times asks for three at once).
	pub(super) fn asked_apart(&self) -> bool {
		self.state
			.prompt
			.as_ref()
			.is_some_and(|prompt| !matches!(prompt, Prompt::Discard(_)))
	}

	pub(super) fn effect_target(&self, item: &ChainItem, kind: TargetKind) -> Option<ObjectId> {
		if kind == TargetKind::ME {
			return Some(item.card).filter(|source| self.state.object(*source).zone.is_board());
		}
		// "It": the target chosen by an earlier instruction, still on the board.
		if kind == TargetKind::IT || kind == TargetKind::FIRST {
			// A card an earlier instruction played is found where it is now.
			let taken = self.state.player(item.controller).this_turn.noted.taken;
			return item
				.target
				.or(taken)
				.map(|target| became(&self.state, target))
				.filter(|target| self.state.object(*target).zone.is_board());
		}
		// A member of a group was not chosen: what can't be chosen is one too (rule 355.9.b).
		if self.member.is_some() && self.member == item.target {
			return self.member.filter(|unit| {
				candidates(self.pool, &self.state, item.controller, kind).contains(unit)
			});
		}
		item.target.filter(|target| {
			(kind.spell()
				|| self.state.object(*target).zone.is_board()
				|| self.state.object(*target).zone == Zone::Chain
				|| matches!(self.state.object(*target).zone, Zone::Trash(_))
				|| matches!(self.state.object(*target).zone, Zone::Facedown(_))
				|| (kind.place == TargetPlace::Hand
					&& self.state.object(*target).zone == Zone::Hand(item.controller))
				|| (kind.place == TargetPlace::Chosen
					&& (self.state.object(*target).zone == Zone::MainDeck(item.controller)
						|| matches!(self.state.object(*target).zone, Zone::Banishment(_)))))
				&& targets_at(
					self.pool,
					&self.state,
					item.controller,
					kind,
					item.here,
					item.card,
				)
				.contains(target)
		})
	}

	/// "When a friendly gear dies, … return it to its owner's hand": the card that died, in
	/// the trash since. Only for a trigger about that death: any other "it" that has left the
	/// board is lost.
	pub(super) fn dead_it(&self, item: &ChainItem, effect: &Effect) -> Option<ObjectId> {
		if effect.target_kind() != Some(TargetKind::IT) || item.ability.is_none() {
			return None;
		}
		let about_deaths = self
			.pool
			.get(&self.state.object(item.card).card)?
			.triggers
			.iter()
			.filter(|trigger| trigger.when.on == On::Dies)
			.any(|trigger| trigger.effect.parts().contains(&effect));
		let dead = self.state.object(item.target?).moved_to?;
		(about_deaths && matches!(self.state.object(dead).zone, Zone::Trash(_))).then_some(dead)
	}

	/// Resolves the newest chain item (rules: chain.resolve).
	pub(super) fn resolve_newest(&mut self) {
		let Some(item) = self.state.chain.pop() else {
			return;
		};
		self.state.player_mut(item.controller).this_turn.noted.taken = None;
		self.state
			.player_mut(item.controller)
			.this_turn
			.noted
			.killed = 0;
		let card = self
			.pool
			.get(&self.state.object(item.card).card)
			.cloned()
			.expect("card on chain");
		let is_ability = item.ability.is_some();
		// rules: cost.any-amount. What was paid as it was played is what its text counts.
		if card.any_power && !is_ability {
			self.state.player_mut(item.controller).this_turn.noted.paid = u32::from(item.amount);
		}
		let from_facedown = self.state.object(item.card).from_facedown;
		let spent = self.state.object(item.card).spent;
		self.state.killer = Some((
			Some(item.controller),
			item.ability.is_none() && card.card_type == CardType::Spell,
		));
		let effect = item.ability.clone().or_else(|| {
			card.effect
				.as_ref()
				.and_then(|effect| effect.mode(&item.modes))
				.map(std::borrow::Cow::into_owned)
		});
		let mut ignored = self.run(&item, effect.as_ref());
		// rules: keyword.repeat. The instructions run once more per repeat paid, each with its
		// own mode (if the spell has modes) and targets.
		for repeat in &item.repeats {
			let again = ChainItem {
				target: repeat.targets.first().copied().flatten(),
				later_targets: repeat.targets.iter().skip(1).copied().collect(),
				modes: if repeat.modes.is_empty() {
					item.modes.clone()
				} else {
					repeat.modes.clone()
				},
				repeats: Vec::new(),
				to: repeat.to.first().copied().or(item.to),
				later_to: if repeat.to.is_empty() {
					item.later_to.clone()
				} else {
					repeat.to.iter().skip(1).copied().collect()
				},
				..item.clone()
			};
			let effect = if repeat.modes.is_empty() {
				effect.clone()
			} else {
				card.effect
					.as_ref()
					.and_then(|effect| effect.mode(&repeat.modes))
					.map(std::borrow::Cow::into_owned)
			};
			match &effect {
				// A choice is open ("unless its controller pays"): the repeat waits for it.
				Some(effect) if self.state.prompt.is_some() && self.state.resume.is_none() => {
					self.state.resume = Some(Resume {
						item: again,
						steps: vec![effect.clone()],
						players: Vec::new(),
					});
				}
				_ => ignored &= self.run(&again, effect.as_ref()),
			}
		}
		let mut replay_offer = None;
		let mut recycled = false;
		// A spell that put itself somewhere as it resolved ("Banish this.") stays there.
		if !is_ability && self.state.object(item.card).zone == Zone::Chain {
			// rules: keyword.flow. A spell played for its Flow cost is banished instead.
			let owner = self.state.object(item.card).owner;
			// rules: effect.banish-with-me. "You may banish it": banished with that source.
			let with = self.state.object(item.card).banished_with;
			let to = if item.flow || with.is_some() {
				Zone::Banishment(owner)
			} else if item.recycle {
				// "Recycle that spell after you play it."
				Zone::MainDeck(owner)
			} else {
				Zone::Trash(owner)
			};
			let moved = self.move_object(item.card, to, Position::Bottom);
			recycled = to == Zone::MainDeck(owner);
			if item.flow || with.is_some() {
				self.banished(owner, item.controller);
			}
			if let Some(source) = with {
				self.banish_with(source, moved);
			}
			// rules: effect.replay. "You may play this from your trash for [Rainbow]."
			let replay = self
				.state
				.replays
				.iter()
				.position(|(_, spell, _)| *spell == item.card)
				.map(|at| self.state.replays.remove(at));
			if let Some((player, _, cost)) = replay
				&& to == Zone::Trash(owner)
				&& self.state.prompt.is_none()
			{
				let play = Effect::Play {
					or_base: false,
					target: TargetKind::ME,
					cost,
					to_base: false,
					anywhere: false,
					reduce: None,
					recycle: false,
					same_place: false,
					to_yours: false,
					here: false,
					under: None,
				};
				let mut draft = effect_draft(player, moved, cost, false);
				draft.also = None;
				if effect_playable(self.pool, &self.state, &draft) {
					self.state.prompt = Some(Prompt::Pick(Box::new(Picking {
						item: ChainItem::new(moved, player, None, Some(play.clone())),
						player,
						modes: vec![play, Effect::Then { steps: Vec::new() }],
						amounts: false,
					})));
					replay_offer = Some(draft);
				}
			}
		}
		self.state
			.replays
			.retain(|(_, spell, _)| *spell != item.card);
		self.events.push(Event::Resolved {
			object: item.card,
			card: card.id.clone(),
			ignored,
			target_gone: ignored
				&& item
					.chosen()
					.flatten()
					.any(|target| self.state.object(target).zone == Zone::Gone),
		});
		if recycled {
			self.recycled(item.controller, vec![card.id.clone()], true);
			// rules: trigger.you-recycle.
			self.you_did_once(item.controller, When::YOU_RECYCLE);
		}
		// rules 350.1, 420.4.a, 426.1.b: a spell is played once it has resolved; "when you
		// play a spell" triggers then, and never for a countered one.
		if !is_ability {
			let played = became(&self.state, item.card);
			// "If you spent {4} or more" reads what the spell cost.
			if self.state.object(played).spent != spent {
				self.state.object_mut(played).spent = spent;
			}
			self.queue_play_watchers(
				item.controller,
				played,
				&card,
				from_facedown,
				item.from_hand,
			);
		}
		if let Some(energy) = item.activated {
			self.ability_used(item.controller, item.card, energy);
		}
		self.cleanup();
		// The only unit it could choose died of its damage: nothing to play it again on.
		if let Some(draft) = replay_offer
			&& matches!(self.state.prompt, Some(Prompt::Pick(_)))
			&& !effect_playable(self.pool, &self.state, &draft)
		{
			self.state.prompt = None;
		}
		self.chain_changed();
	}

	/// rules: effect.banish-with-me. `spell`, just banished, is banished with `source`; as the
	/// `at`th spell is, they all go to their owners' trashes and the source's `effect` runs.
	pub(super) fn banish_with(&mut self, source: ObjectId, spell: ObjectId) {
		let controller = self.state.object(source).controller;
		self.state.object_mut(spell).banished_with = Some(source);
		self.events.push(Event::Put {
			object: spell,
			card: self.state.object(spell).card.clone(),
			player: controller,
			to: crate::cards::PutTo::Banishment,
		});
		let Some((at, effect)) = effective_card(self.pool, &self.state, source).and_then(|def| {
			def.triggers
				.iter()
				.flat_map(|trigger| trigger.effect.parts())
				.find_map(|part| match part {
					Effect::BanishWithMe { at, effect } => Some((*at, (**effect).clone())),
					_ => None,
				})
		}) else {
			return;
		};
		let with: Vec<ObjectId> = self
			.state
			.players
			.iter()
			.flat_map(|seat| seat.banishment.iter().copied())
			.filter(|card| self.state.object(*card).banished_with == Some(source))
			.collect();
		if with.len() < at as usize {
			return;
		}
		// "Put each in its trash, channel 4 runes, and draw 1."
		for card in with {
			let owner = self.state.object(card).owner;
			let name = self.state.object(card).card.clone();
			let object = self.move_object(card, Zone::Trash(owner), Position::Bottom);
			self.events.push(Event::Put {
				object,
				card: name,
				player: controller,
				to: crate::cards::PutTo::Trash,
			});
		}
		let item = ChainItem::new(source, controller, None, Some(effect.clone()));
		self.run(&item, Some(&effect));
	}

	/// After a resolution (or a counter that waited for a payment): the newest item's
	/// controller gets priority, or the chain is over (rules: chain.priority).
	pub(super) fn chain_changed(&mut self) {
		// Each written only when it differs (a write gives the state a new revision).
		self.forget_killer();
		let priority = self.state.chain.last().map(|newest| newest.controller);
		if self.state.priority != priority {
			self.state.priority = priority;
		}
		if self.state.passes != 0 {
			self.state.passes = 0;
		}
		if self.state.chain.is_empty() && self.state.chain_from_play {
			self.state.chain_from_play = false;
			self.pass_focus_after_play();
		}
	}

	/// Executes a whole effect: its chosen targets (`target`, `target2`, in order) are given to
	/// the instructions that choose them (`bind`).
	pub(super) fn run(&mut self, item: &ChainItem, effect: Option<&Effect>) -> bool {
		match effect {
			None => self.execute(item, effect),
			Some(effect) if binds_itself(effect) => self.execute(item, Some(effect)),
			// A trade with "it", chosen as it resolves: the item already holds both units.
			Some(effect @ Effect::Trade { other, .. })
				if *other == TargetKind::IT && !item.later_targets.is_empty() =>
			{
				self.execute(item, Some(effect))
			}
			Some(effect) => {
				let bound = bind(item, &effect.kinds(), &mut 0, &mut None);
				self.execute(&bound, Some(effect))
			}
		}
	}

	/// Runs `act` on the object `kind` names for this item (see `effect_target`). `true` if
	/// there is none: the instruction is Ignored (mistargeted).
	/// An effect that waits keeps the counts its controller noted as it was made ("At end of
	/// turn, play that many Bomb tokens": rules: effect.killed-count).
	pub(super) fn freeze(&self, item: &ChainItem, effect: &mut Effect) {
		match effect {
			Effect::Times { count, effect } => {
				if matches!(count, Amount::Count(Count::Killed)) {
					*count = Amount::Fixed(self.amount(item, count).unwrap_or(0));
				}
				self.freeze(item, effect);
			}
			Effect::AtBattlefield { effect, .. } => self.freeze(item, effect),
			_ => {}
		}
	}

	pub(super) fn on_target(
		&mut self,
		item: &ChainItem,
		kind: TargetKind,
		act: impl FnOnce(&mut Self, ObjectId),
	) -> bool {
		match self.effect_target(item, kind) {
			Some(target) => {
				act(self, target);
				false
			}
			None => true,
		}
	}
}
