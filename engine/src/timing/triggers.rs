//! Triggers: queueing, ordering and putting them on the chain.

use super::*;

impl Ctx<'_> {
	/// Queues the abilities of `object` that fire on `when` (rules: trigger.queue).
	pub(crate) fn queue_triggers(&mut self, object: ObjectId, when: When) {
		let controller = self.state.object(object).controller;
		self.queue_triggers_for(object, when, controller);
	}

	/// Same, with an explicit controller (a battlefield's abilities belong to the player who
	/// holds or conquers it).
	pub(crate) fn queue_triggers_for(
		&mut self,
		object: ObjectId,
		when: When,
		controller: PlayerId,
	) {
		self.queue_triggers_seen(object, when, controller, None);
	}

	/// Same, `it` being the object a watcher saw ("When a friendly unit attacks alone, give it
	/// +1 Might this turn."; rules: trigger.watch): its condition is checked with it, and the
	/// trigger keeps it.
	pub(crate) fn queue_triggers_seen(
		&mut self,
		object: ObjectId,
		when: When,
		controller: PlayerId,
		it: Option<ObjectId>,
	) {
		// rules 135.4, 721.2: the Rules Text of an attached Equipment is inactive and does not
		// trigger (an attached gear with [Temporary] stays); "as this is attached" is asked.
		if self.state.object(object).attached_to.is_some() && when != When::ATTACHED {
			return;
		}
		if self.crowded() {
			return;
		}
		let Some(mut card) = effective_card(self.pool, &self.state, object) else {
			return;
		};
		// In the trash, its triggers from there too ("When you discard me" fires there as well).
		if matches!(self.state.object(object).zone, Zone::Trash(_))
			&& !card.trash_triggers.is_empty()
		{
			let trash = card.trash_triggers.clone();
			card.to_mut().triggers.extend(trash);
		}
		// rules: trigger.hold-conquer. "My hold effects are also conquer effects, and vice
		// versa."
		if (when == When::CONQUER || when == When::HOLD) && card.has_keyword(Keyword::HoldConquer) {
			let other = if when == When::CONQUER {
				When::HOLD
			} else {
				When::CONQUER
			};
			let also: Vec<Trigger> = card
				.triggers_on(other)
				.map(|trigger| Trigger {
					when,
					..trigger.clone()
				})
				.collect();
			card.to_mut().triggers.extend(also);
		}
		// rule 383.2.a.1: an "if" right after the trigger condition is checked as it triggers.
		let conditions: Vec<bool> = card
			.triggers_on(when)
			.map(|trigger| {
				trigger.condition.as_ref().is_none_or(|condition| {
					let paid = self.state.object(object).paid_additional;
					let facts = Facts {
						source: object,
						it,
						from_hand: false,
						paid,
						shown: self.state.object(object).shown.is_some(),
					};
					holds(self.pool, &self.state, controller, facts, condition)
				})
			})
			.collect();
		let mut fired = Vec::new();
		let mut chosen = Vec::new();
		for (trigger, _) in card
			.triggers_on(when)
			.zip(conditions)
			.filter(|(_, condition)| *condition)
		{
			// rules: trigger.once. "The first time … each turn": once per turn at most.
			if trigger.once_per_turn {
				let index = card
					.triggers
					.iter()
					.position(|other| std::ptr::eq(other, trigger))
					.unwrap_or(0) as u8;
				let done = &self.state.player(controller).this_turn.fired;
				if done.contains(&(object, index)) || fired.contains(&index) {
					continue;
				}
				fired.push(index);
			}
			chosen.push((trigger.effect.clone(), trigger.optional));
		}
		for index in fired {
			self.state
				.player_mut(controller)
				.this_turn
				.fired
				.push((object, index));
		}
		// Keywords that are triggered abilities (Disarm, Quick-Draw, Weaponmaster, Vision, Hunt,
		// Temporary): after the card's own.
		let mut keyword_effects = if when.is_mine() {
			card.keyword_triggers(when.on)
		} else {
			Vec::new()
		};
		let times = if chosen.is_empty() {
			1
		} else {
			let twice = if when == When::DIES {
				deathknell_times(self.pool, &self.state, controller)
			} else {
				1
			};
			twice + self.again_here(when.on, object, controller, it)
		};
		// "Here" abilities choose at the source's battlefield.
		let here = battlefield_of(&self.state, object);
		if let Some(here) = here
			&& keyword_effects
				.iter()
				.any(|(effect, _)| matches!(effect, Effect::KillSelf))
			&& temporary_held(self.pool, &self.state, controller, here)
		{
			keyword_effects.retain(|(effect, _)| !matches!(effect, Effect::KillSelf));
		}
		// rules: trigger.legend-there. A legend's "When you conquer or hold, … there": the
		// battlefield it saw, for its "here" targets and tokens.
		let there = matches!(self.state.object(object).zone, Zone::LegendZone(_))
			.then(|| {
				it.and_then(|it| {
					self.state
						.battlefields
						.iter()
						.position(|battlefield| battlefield.object == it)
				})
			})
			.flatten()
			.map(|index| index as u8);
		let mut queue = |effect: Effect, optional: bool| {
			// "When I die, deal 4 to all units here": the group is where it died.
			let died_here = when.on == On::Dies
				&& effect.parts().iter().any(
					|part| matches!(part, Effect::Each { group, .. } if group.place == TargetPlace::Here),
				);
			let here = effect
				.target()
				.filter(|kind| kind.here())
				.and(here)
				.or_else(|| here.filter(|_| died_here))
				.or_else(|| there.filter(|_| effect.kinds().iter().any(|kind| kind.here())));
			self.triggers(PendingTrigger {
				source: object,
				controller,
				effect,
				optional,
				here,
				it,
				targets: Vec::new(),
				chosen_player: None,
			});
		};
		for (effect, optional) in chosen {
			for _ in 0..times {
				queue(effect.clone(), optional);
			}
		}
		for (effect, optional) in keyword_effects {
			queue(effect, optional);
		}
	}

	/// rules: trigger.again-here. How many more times a Deathknell, conquer or hold effect of
	/// `object` triggers: once per card of `controller` that says so where it happens (a
	/// Deathknell: at the dying card's location; a conquest or a hold: at that battlefield).
	fn again_here(
		&self,
		on: On,
		object: ObjectId,
		controller: PlayerId,
		it: Option<ObjectId>,
	) -> usize {
		let keyword = match on {
			On::Dies => Keyword::DeathknellAgainHere,
			On::Conquer | On::ConquerOpen if self.state.conquer_activated => return 0,
			On::Conquer | On::ConquerOpen => Keyword::ConquerAgainHere,
			On::Hold => Keyword::HoldAgainHere,
			_ => return 0,
		};
		let zone = match (on, self.state.object(object).zone) {
			(On::Dies, zone) => zone,
			(_, zone @ Zone::Battlefield(_)) => zone,
			_ => {
				let seen = it.and_then(|it| {
					self.state
						.battlefields
						.iter()
						.position(|battlefield| battlefield.object == it)
				});
				match seen {
					Some(index) => Zone::Battlefield(index as u8),
					None => return 0,
				}
			}
		};
		board_objects(self.pool, &self.state)
			.into_iter()
			.filter(|other| {
				let other = self.state.object(*other);
				other.controller == controller && other.zone == zone
			})
			.filter(|other| {
				effective_card(self.pool, &self.state, *other)
					.is_some_and(|card| card.has_keyword(keyword))
			})
			.count()
	}

	/// "When you play a …" (rules: trigger.you-play): the player's units, gear and legend watch
	/// every card they play (not the played card itself). "When an opponent plays a …" (rules:
	/// trigger.opponent-plays): the other players' units, gear and legends watch it, and "it" is
	/// the played card.
	pub(super) fn queue_play_watchers(
		&mut self,
		player: PlayerId,
		played: ObjectId,
		card: &CardDef,
		facedown: bool,
		from_hand: bool,
	) {
		let opponent_turn = self.state.turn.player != player;
		let showdown = self.state.showdown.is_some();
		// rules: effect.later. "The next time you play a unit this turn, …".
		self.fire_later(
			Some(player),
			Moment::YouPlay,
			|filter| match filter {
				Some(filter) => filter.passes(card, facedown, opponent_turn, from_hand, showdown),
				// "The next card you play": a token is not a card.
				None => !card.token,
			},
			Some(played),
		);
		let watchers: Vec<ObjectId> = board_objects(self.pool, &self.state)
			.into_iter()
			.chain(
				self.state
					.players
					.iter()
					.flat_map(|seat| seat.legend_zone.iter().copied()),
			)
			.chain(
				self.state
					.battlefields
					.iter()
					.map(|battlefield| battlefield.object),
			)
			// rules: trigger.from-trash. Cards of the player's trash that trigger from there.
			.chain(
				self.state
					.player(player)
					.trash
					.iter()
					.copied()
					.filter(|id| {
						self.pool
							.get(&self.state.object(*id).card)
							.is_some_and(|def| !def.trash_triggers.is_empty())
					}),
			)
			.collect();
		for watcher in watchers {
			let Some(def) = effective_card(self.pool, &self.state, watcher) else {
				continue;
			};
			let controller = self.state.object(watcher).controller;
			let battlefield = self
				.state
				.battlefields
				.iter()
				.any(|battlefield| battlefield.object == watcher);
			let mine = controller == player && !battlefield;
			let mut whens: Vec<When> = Vec::new();
			let triggers = if matches!(self.state.object(watcher).zone, Zone::Trash(_)) {
				&def.trash_triggers
			} else {
				&def.triggers
			};
			for trigger in triggers {
				// rules: trigger.you-play. A permanent sees its own play (it is on the board
				// when the trigger is checked), unless it says "another".
				if watcher == played
					&& matches!(trigger.when.on, On::YouPlay(filter) if filter.other)
				{
					continue;
				}
				let passes = match trigger.when.on {
					On::YouPlay(filter) => {
						mine && filter.passes(card, facedown, opponent_turn, from_hand, showdown)
					}
					On::OpponentPlays(filter) => {
						controller != player
							&& !battlefield
							&& filter.passes(card, facedown, opponent_turn, from_hand, showdown)
					}
					_ => false,
				};
				if passes && !whens.contains(&trigger.when) {
					whens.push(trigger.when);
				}
			}
			// rules: trigger.player-plays. A battlefield's "When a player plays a spell": that
			// player controls it.
			let controller = if battlefield {
				for trigger in triggers {
					if let On::PlayerPlays(filter) = trigger.when.on
						&& filter.passes(card, facedown, opponent_turn, from_hand, showdown)
						&& !whens.contains(&trigger.when)
					{
						whens.push(trigger.when);
					}
				}
				player
			} else {
				controller
			};
			for when in whens {
				let queued = self.state.pending_triggers.len();
				self.queue_triggers_seen(watcher, when, controller, Some(played));
				// "it" / "that card" is the card played.
				for trigger in &mut self.state.pending_triggers[queued..] {
					trigger.it = Some(played);
				}
			}
		}
	}

	/// Whether as many abilities wait, on the chain or to be put there, as the game keeps: no other
	/// one triggers then.
	fn crowded(&self) -> bool {
		self.state.chain.len() + self.state.pending_triggers.len() >= MOST_WAITING
	}

	/// Puts an ability with those that wait for the chain, while there is room (`crowded`).
	pub(super) fn triggers(&mut self, trigger: PendingTrigger) {
		if !self.crowded() {
			self.state.pending_triggers.push(trigger);
		}
	}

	/// Puts an instruction with those that wait for their moment, while there is room.
	pub(super) fn waits_later(&mut self, trigger: PendingTrigger) {
		if self.state.delayed.len() < MOST_WAITING {
			self.state.delayed.push(trigger);
		}
	}

	/// rules: effect.later. The waiting instructions of `player` for `moment` whose play filter
	/// `fits` trigger now ("it" set to `it` if given); the others keep waiting.
	pub(crate) fn fire_later(
		&mut self,
		player: Option<PlayerId>,
		moment: Moment,
		fits: impl Fn(Option<PlayFilter>) -> bool,
		it: Option<ObjectId>,
	) {
		if self.state.delayed.is_empty() {
			return;
		}
		let delayed = std::mem::take(&mut self.state.delayed);
		for mut trigger in delayed {
			match &trigger.effect {
				Effect::Later {
					at,
					play,
					times,
					effect,
				} if *at == moment
					&& player.is_none_or(|player| trigger.controller == player)
					&& (!matches!(
						moment,
						Moment::ItDies | Moment::ItWinsCombat | Moment::ItDamaged
					) || trigger.it == it)
					&& fits(*play) =>
				{
					// "When any unit takes damage this turn": it waits again, until the turn ends.
					if moment == Moment::UnitDamaged {
						self.state.delayed.push(trigger.clone());
					// "The next three times …": it waits again for the times left.
					} else if *times > 1 {
						let mut again = trigger.clone();
						again.effect = Effect::Later {
							at: *at,
							play: *play,
							times: times - 1,
							effect: effect.clone(),
						};
						self.state.delayed.push(again);
					}
					trigger.effect = (**effect).clone();
					if it.is_some() {
						trigger.it = it;
					}
					self.triggers(trigger);
				}
				_ => self.state.delayed.push(trigger),
			}
		}
	}

	/// Puts pending triggers on the chain: turn player first, then the others in turn order
	/// (rules: trigger.order); those of attackers and defenders just designated, the attacker
	/// first, then the players not in the combat in turn order, the defender last (rules:
	/// combat.triggers, 466.2.d.1). Returns a decision when a player must order triggers or choose a
	/// target. A trigger with no legal target is skipped (rules: trigger.target).
	pub(super) fn flush_triggers(&mut self) -> Option<Pending<Decision>> {
		arbiter_x_kernel::prof!("flush_triggers");
		loop {
			// A death a trigger's cost caused waits for its replacement's answer: no other
			// trigger opens a question over it.
			if self.replacing() {
				return self.replace_step();
			}
			// A trigger's Deflect cost being paid.
			if matches!(self.state.prompt, Some(Prompt::Pay(_))) {
				return self.pay_step();
			}
			// An ability on the chain waits for the destination of its move.
			if let Some(Prompt::Destination(index)) = self.state.prompt
				&& let Some(item) = self.state.chain.get(index)
				&& let Some(unit) = item.target.or_else(|| {
					// "… to a battlefield": no unit moves; the source stands for it.
					item.ability
						.as_ref()
						.filter(|effect| effect.chooses_battlefield() || effect.moves_me())
						.map(|_| item.card)
				}) {
				return Some(Pending::Awaiting {
					player: item.controller,
					decision: Decision::ChooseDestination {
						source: item.card,
						unit,
					},
				});
			}
			// "You may pay {1} to …" is asked only when it can be paid.
			if let Some(Prompt::UseAbility(trigger)) = &self.state.prompt
				&& let Some((energy, power, exhaust)) = trigger_cost(&trigger.effect)
				&& !can_pay(
					self.pool,
					&self.state,
					trigger.controller,
					trigger.source,
					energy,
					power,
					exhaust,
				) {
				self.answer_optional(false);
				continue;
			}
			if let Some(Prompt::UseAbility(trigger)) = &self.state.prompt
				&& unspendable(self.pool, &self.state, trigger.controller, &trigger.effect)
			{
				self.answer_optional(false);
				continue;
			}
			// "When you defend at a battlefield, you may move me there.": it is there already.
			if let Some(Prompt::UseAbility(trigger)) = &self.state.prompt
				&& matches!(
					trigger.effect,
					Effect::Move {
						target: TargetKind::ME,
						to: MoveTo::There,
						..
					}
				)
				&& trigger.here.is_some()
				&& battlefield_of(&self.state, trigger.source) == trigger.here
			{
				self.answer_optional(false);
				continue;
			}
			if let Some(Prompt::Mode(trigger)) = &self.state.prompt {
				let Effect::Choose { one, .. } = &trigger.effect else {
					unreachable!("a mode prompt holds an ability with modes");
				};
				return Some(Pending::Awaiting {
					player: trigger.controller,
					decision: Decision::ChooseMode {
						source: trigger.source,
						modes: one.clone(),
					},
				});
			}
			if let Some(Prompt::UseAbility(trigger)) = &self.state.prompt {
				return Some(Pending::Awaiting {
					player: trigger.controller,
					decision: Decision::UseAbility {
						source: trigger.source,
						effect: trigger.effect.clone(),
					},
				});
			}
			// rules: effect.chosen-player. The player first, then the targets.
			if let Some(Prompt::Target(trigger)) = self.state.prompt.clone()
				&& let Some(side) = trigger.effect.player_choice()
				&& trigger.chosen_player.is_none()
			{
				let players = choosable_players(&self.state, trigger.controller, side);
				match players.as_slice() {
					[] => {
						self.state.prompt = None;
						let card = self.state.object(trigger.source).card.clone();
						self.events.push(Event::TriggerSkipped {
							source: trigger.source,
							card,
						});
					}
					[only] if !self.asks_single(trigger.controller) => {
						self.state.prompt = None;
						self.answer_trigger_player(trigger, *only);
					}
					_ => {
						return Some(Pending::Awaiting {
							player: trigger.controller,
							decision: Decision::ChoosePlayer {
								source: trigger.source,
								effect: trigger.effect,
							},
						});
					}
				}
				continue;
			}
			if let Some(Prompt::Target(trigger)) = self.state.prompt.clone() {
				let options = trigger_targets(self.pool, &self.state, &trigger);
				match options.len() {
					0 => {
						self.state.prompt = None;
						let card = self.state.object(trigger.source).card.clone();
						self.events.push(Event::TriggerSkipped {
							source: trigger.source,
							card,
						});
					}
					// A lone target is shown to a person; "no target" alone is not a question.
					1 if options[0].is_none() || !self.asks_single(trigger.controller) => {
						self.state.prompt = None;
						self.answer_trigger_target(trigger, options[0]);
					}
					_ => {
						return Some(Pending::Awaiting {
							player: trigger.controller,
							decision: Decision::ChooseTarget {
								source: trigger.source,
								effect: trigger.effect,
							},
						});
					}
				}
				continue;
			}
			if self.state.winner.is_some() {
				return None;
			}
			if self.state.pending_triggers.is_empty() {
				if let Some(showdown) = &mut self.state.showdown
					&& showdown.attacker_first
				{
					showdown.attacker_first = false;
				}
				if self
					.state
					.showdown
					.as_ref()
					.is_some_and(|showdown| showdown.designation_pending)
				{
					self.designate();
					continue;
				}
				return None;
			}
			let fighters = self
				.state
				.showdown
				.as_ref()
				.filter(|showdown| showdown.attacker_first)
				.and_then(|showdown| showdown.combat.as_ref())
				.map(|combat| (combat.attacker, combat.defender));
			let mut order = Vec::new();
			let mut next = self.state.turn.player;
			for _ in self.state.active_players() {
				order.push(next);
				next = self.state.next_active_after(next);
			}
			if let Some((attacker, defender)) = fighters {
				order.retain(|player| *player != attacker && *player != defender);
				order.insert(0, attacker);
				order.push(defender);
			}
			let Some(player) = order.into_iter().find(|player| {
				self.state
					.pending_triggers
					.iter()
					.any(|trigger| trigger.controller == *player)
			}) else {
				// A trigger of a player who left the game: nothing puts it on the chain.
				self.state.pending_triggers.clear();
				continue;
			};
			let mine: Vec<ObjectId> = self
				.state
				.pending_triggers
				.iter()
				.filter(|trigger| trigger.controller == player)
				.map(|trigger| trigger.source)
				.collect();
			if mine.len() > 1 && !self.triggers_alike(player) {
				return Some(Pending::Awaiting {
					player,
					decision: Decision::OrderTriggers { sources: mine },
				});
			}
			self.put_trigger(player, mine[0], 0);
		}
	}

	/// Whether the order of `player`'s waiting triggers changes nothing: the same ability of
	/// copies of one card that nothing tells apart, on the table or gone from the same place
	/// ("when each dies").
	fn triggers_alike(&self, player: PlayerId) -> bool {
		let mut mine = self
			.state
			.pending_triggers
			.iter()
			.filter(|trigger| trigger.controller == player);
		let Some(first) = mine.next() else {
			return true;
		};
		let of = self.state.object(first.source);
		let itself = |trigger: &PendingTrigger| trigger.it.is_none_or(|it| it == trigger.source);
		// On the table, all of their state is the same too, and no Equipment is on one.
		let twins = |other: &GameObject| {
			(&other.card, other.zone, other.left_from) == (&of.card, of.zone, of.left_from)
				&& (!of.zone.is_board()
					|| *of
						== GameObject {
							id: of.id,
							..other.clone()
						}
						&& self.state.objects.iter().all(|gear| {
							gear.attached_to
								.is_none_or(|on| on != of.id && on != other.id)
						}))
		};
		itself(first)
			&& mine.all(|trigger| {
				itself(trigger)
					&& twins(self.state.object(trigger.source))
					&& (&trigger.effect, trigger.optional, trigger.here)
						== (&first.effect, first.optional, first.here)
					&& (&trigger.targets, trigger.chosen_player)
						== (&first.targets, first.chosen_player)
			})
	}

	/// Takes `player`'s pending trigger from `source` (the one at `nth` of those waiting) and
	/// puts it on the chain (or asks for a target first).
	pub(crate) fn put_trigger(&mut self, player: PlayerId, source: ObjectId, nth: u8) {
		let Some(index) = self
			.state
			.pending_triggers
			.iter()
			.enumerate()
			.filter(|(_, trigger)| trigger.controller == player && trigger.source == source)
			.map(|(index, _)| index)
			.nth(usize::from(nth))
		else {
			return;
		};
		let trigger = self.state.pending_triggers.remove(index);
		let no_target = trigger.effect.target().is_some()
			&& trigger_targets(self.pool, &self.state, &trigger).is_empty();
		// "You may move any number of your token units here" with none to move: a "you may" that
		// does nothing is not asked.
		let nothing = trigger.targets.is_empty()
			&& trigger.effect.only_acts_on_optional_targets()
			&& trigger_targets(self.pool, &self.state, &trigger) == [None];
		if trigger.optional && (no_target || nothing) {
			// Nothing to ask: it would be skipped anyway (rules: trigger.target).
			let card = self.state.object(trigger.source).card.clone();
			self.events.push(Event::TriggerSkipped {
				source: trigger.source,
				card,
			});
		} else if trigger.optional {
			// Decided first, during finalization.
			self.state.prompt = Some(Prompt::UseAbility(trigger));
		} else {
			self.finalize_trigger(trigger);
		}
	}

	/// Puts a trigger on the chain, or asks for its mode or its target first.
	pub(super) fn finalize_trigger(&mut self, trigger: PendingTrigger) {
		// rules: effect.add-legend. One mode per extra legend of the deck not already there.
		let trigger = if trigger.effect == Effect::ChooseLegend {
			let player = self.state.player(trigger.controller);
			let there: Vec<&CardId> = player
				.legend_zone
				.iter()
				.map(|legend| &self.state.object(*legend).card)
				.collect();
			let one: Vec<Effect> = player
				.extra_legends
				.iter()
				.filter(|card| !there.contains(card))
				.map(|card| Effect::AddLegend { card: card.clone() })
				.collect();
			if one.is_empty() {
				return;
			}
			PendingTrigger {
				effect: Effect::Choose {
					one,
					fresh: false,
					count: 1,
				},
				..trigger
			}
		} else {
			trigger
		};
		// rules: effect.modes. The mode first (rule 403.2), then that mode's targets.
		if let Effect::Choose { one, fresh, count } = &trigger.effect {
			// rules: effect.modes.fresh. "Choose one that hasn't been chosen this turn": the
			// modes left; with none left, nothing happens.
			if *fresh {
				let taken = &self.state.player(trigger.controller).this_turn.taken_modes;
				let left: Vec<Effect> = one
					.iter()
					.filter(|mode| !taken.contains(&(trigger.source, (*mode).clone())))
					.cloned()
					.collect();
				let effect = match left.as_slice() {
					[] => return,
					[only] => {
						self.take_mode(&trigger, only.clone());
						only.clone()
					}
					_ => Effect::Choose {
						one: left,
						fresh: false,
						count: *count,
					},
				};
				let source = trigger.source;
				let controller = trigger.controller;
				self.finalize_trigger(PendingTrigger { effect, ..trigger });
				// Asked: the mode taken is noted with the answer.
				if let Some(Prompt::Mode(_)) = &self.state.prompt {
					self.state.fresh_mode = Some((source, controller));
				}
				return;
			}
			if let [only] = one.as_slice() {
				let effect = only.clone();
				return self.finalize_trigger(PendingTrigger { effect, ..trigger });
			}
			self.state.prompt = Some(Prompt::Mode(trigger));
			return;
		}
		if trigger.effect.target().is_some() || trigger.effect.player_choice().is_some() {
			self.state.prompt = Some(Prompt::Target(trigger));
		} else {
			// Nothing to choose: its cost is still paid first.
			self.target_trigger(trigger);
		}
	}

	/// The answer to `Decision::ChooseMode`: that mode becomes the ability.
	pub(crate) fn answer_mode(&mut self, index: u8) {
		let Some(mut trigger) = take_prompt!(self.state, Prompt::Mode(trigger) => trigger) else {
			return;
		};
		let Effect::Choose { one, .. } = &trigger.effect else {
			return;
		};
		let Some(mode) = one.get(index as usize).cloned() else {
			return;
		};
		let card = self.state.object(trigger.source).card.clone();
		self.events.push(Event::ModeChosen {
			source: trigger.source,
			card,
			mode: index,
			effect: Box::new(mode.clone()),
			by: None,
		});
		if self.state.fresh_mode.take().is_some() {
			self.take_mode(&trigger, mode.clone());
		}
		trigger.effect = mode;
		self.finalize_trigger(trigger);
	}

	/// rules: effect.modes.fresh. Notes the mode a trigger took this turn.
	fn take_mode(&mut self, trigger: &PendingTrigger, mode: Effect) {
		self.state
			.player_mut(trigger.controller)
			.this_turn
			.taken_modes
			.push((trigger.source, mode));
	}

	/// A ready unit or gear becomes exhausted: "When I become exhausted" triggers (rules:
	/// trigger.exhausted). Already exhausted, nothing happens.
	pub(super) fn exhaust(&mut self, object: ObjectId) {
		self.exhaust_all(&[object]);
	}

	/// Exhausts these at the same time ("when you exhaust three or more friendly units at the
	/// same time"; rules: trigger.exhausted).
	pub(super) fn exhaust_all(&mut self, objects: &[ObjectId]) {
		let fresh: Vec<ObjectId> = objects
			.iter()
			.copied()
			.filter(|object| !self.state.object(*object).exhausted)
			.collect();
		for object in &fresh {
			self.state.object_mut(*object).exhausted = true;
		}
		if !fresh.is_empty() {
			self.happened(On::Exhausted, &fresh);
		}
	}

	/// `exhaust_all`, for an instruction or a cost that does it to these: the log says it.
	pub(super) fn exhaust_said(&mut self, objects: &[ObjectId]) {
		for unit in objects.iter().copied() {
			if !self.state.object(unit).exhausted {
				self.events.push(Event::Exhausted { unit });
			}
		}
		self.exhaust_all(objects);
	}

	/// The Equipment attached to `source` that gives it an ability doing `effect`.
	fn gear_giving(&self, source: ObjectId, effect: &Effect) -> Option<ObjectId> {
		let gives = |grant: &Grant| {
			grant
				.triggers
				.iter()
				.any(|trigger| trigger.effect.parts().contains(&effect))
		};
		let object = self.state.object(source);
		if !object.zone.is_board() {
			return None;
		}
		self.state
			.players
			.iter()
			.flat_map(|player| player.base.iter().copied())
			.filter(|gear| self.state.object(*gear).attached_to == Some(source))
			.find(|gear| {
				self.pool
					.get(&self.state.object(*gear).card)
					.and_then(|def| def.equipment.as_ref())
					.is_some_and(gives)
			})
	}

	/// An instruction of `controller` readies this (rules: prohibition.ready).
	pub(super) fn ready_by_effect(&mut self, controller: PlayerId, target: ObjectId) {
		let owner = self.state.object(target).controller;
		let here = battlefield_of(&self.state, target);
		// "… can't ready enemy units and gear": runes and legends still are.
		let unit_or_gear = matches!(
			card_type(self.pool, &self.state, target),
			Some(CardType::Unit | CardType::Gear)
		);
		if [Act::BeReadied, Act::BeReadiedByEffect]
			.into_iter()
			.filter(|act| *act == Act::BeReadied || unit_or_gear)
			.any(|act| prohibited(self.pool, &self.state, act, owner, Some(target), here))
		{
			return;
		}
		// rule 416.1.b: a ready unit cannot be readied again, and nothing triggers.
		if !self.state.object(target).exhausted {
			return;
		}
		self.state.object_mut(target).exhausted = false;
		self.events.push(Event::Readied { unit: target });
		// "When I become ready" (rules: trigger.ready).
		self.happened(On::BecameReady, &[target]);
		// "When you ready me" (rules: trigger.chosen).
		if self.state.object(target).controller == controller {
			self.happened(On::Readied, &[target]);
		}
	}

	/// Where the ability waiting for a destination moves its unit (rule 355.4).
	pub(crate) fn choose_destination(&mut self, to: Location) {
		let Some(index) = take_prompt!(self.state, Prompt::Destination(index) => index) else {
			return;
		};
		if let Some(item) = self.state.chain.get_mut(index) {
			item.to = Some(to);
			let (source, unit) = (item.card, item.target);
			if let Some(unit) = unit {
				self.events
					.push(Event::DestinationChosen { source, unit, to });
			}
		}
	}

	/// The player the trigger waiting for one chooses.
	pub(crate) fn choose_trigger_player(&mut self, player: PlayerId) {
		if let Some(trigger) = take_prompt!(self.state, Prompt::Target(trigger) => trigger) {
			self.answer_trigger_player(trigger, player);
		}
	}

	/// Records the chosen player; then the targets, if it has any.
	pub(super) fn answer_trigger_player(&mut self, mut trigger: PendingTrigger, player: PlayerId) {
		trigger.chosen_player = Some(player);
		if trigger.effect.slots().is_empty() {
			self.target_trigger(trigger);
		} else {
			self.state.prompt = Some(Prompt::Target(trigger));
		}
	}

	/// The next target of the trigger waiting for one (`None`: an optional one left out).
	pub(crate) fn choose_trigger_target(&mut self, target: Option<ObjectId>) {
		if let Some(trigger) = take_prompt!(self.state, Prompt::Target(trigger) => trigger) {
			self.answer_trigger_target(trigger, target);
		}
	}

	/// Records one target; asks the next slot, or finalizes the trigger once all are chosen.
	pub(super) fn answer_trigger_target(
		&mut self,
		mut trigger: PendingTrigger,
		target: Option<ObjectId>,
	) {
		trigger.targets.push(target);
		if trigger.targets.len() < trigger.effect.slots().len() {
			self.state.prompt = Some(Prompt::Target(trigger));
		} else {
			self.target_trigger(trigger);
		}
	}

	/// Finalizes a trigger with its targets: Deflect targets cost Power first (rules:
	/// keyword.deflect), paid now or chosen with `Decision::PayPower`.
	pub(super) fn target_trigger(&mut self, trigger: PendingTrigger) {
		let player = trigger.controller;
		let chosen: Vec<ObjectId> = trigger.targets.iter().copied().flatten().collect();
		let first = chosen.first().copied();
		let deflect = deflect_power(self.pool, &self.state, player, chosen);
		// rules 383.3.b, 740.4.a.2: the cost at the beginning of its effect is the ability's
		// cost; one that cannot be paid is not put on the chain.
		if let Some((energy, power, exhaust, xp, _)) = trigger_base(&trigger.effect) {
			let mut power = power.to_vec();
			power.extend(deflect.iter().copied());
			if self.state.player(player).xp < xp
				|| !can_pay(
					self.pool,
					&self.state,
					player,
					trigger.source,
					energy,
					&power,
					exhaust,
				) {
				let card = self.state.object(trigger.source).card.clone();
				self.events.push(Event::TriggerSkipped {
					source: trigger.source,
					card,
				});
				return;
			}
		} else if deflect.is_empty() {
			self.put_on_chain(trigger);
			return;
		}
		let action = PaidAction::Trigger {
			trigger: Box::new(trigger.clone()),
			target: first,
		};
		if let Some(recycle) = self.start_payment(player, action) {
			self.trigger_paid(trigger, first, &recycle);
		}
	}

	/// Pays the Deflect cost of a trigger for its targets (`target` for one from before
	/// triggers kept them), then puts it on the chain.
	pub(super) fn trigger_paid(
		&mut self,
		mut trigger: PendingTrigger,
		target: Option<ObjectId>,
		recycle: &[Domain],
	) {
		if trigger.targets.is_empty()
			&& let Some(target) = target
		{
			trigger.targets.push(Some(target));
		}
		let player = trigger.controller;
		let chosen: Vec<ObjectId> = trigger.targets.iter().copied().flatten().collect();
		let mut power = deflect_power(self.pool, &self.state, player, chosen);
		let base = trigger_base(&trigger.effect).map(|(energy, base, exhaust, xp, effect)| {
			power.extend(base.iter().copied());
			(energy, exhaust, xp, effect.clone())
		});
		let Some((energy, exhaust, xp, effect)) = base else {
			self.pay_cost(player, 0, &power, &[], recycle);
			self.put_on_chain(trigger);
			return;
		};
		let domains = card_domains(self.pool, &self.state, trigger.source);
		self.pay_cost(player, energy, &power, &domains, recycle);
		if exhaust {
			self.exhaust(trigger.source);
		}
		if xp > 0 {
			let spender = self.state.player_mut(player);
			spender.xp -= xp;
			let total = spender.xp;
			self.events.push(Event::XpSpent {
				player,
				amount: xp,
				total,
			});
		}
		// What is on the chain is what the cost bought.
		trigger.effect = effect;
		self.put_on_chain(trigger);
	}

	pub(super) fn put_on_chain(&mut self, trigger: PendingTrigger) {
		// "When an opponent plays a unit, [Stun] it.": "it" is the played card.
		let target = trigger.targets.first().copied().flatten().or(trigger.it);
		let later_targets: Vec<Option<ObjectId>> =
			trigger.targets.iter().skip(1).copied().collect();
		// What only made it trigger is not said as if it were chosen.
		let said = target
			.filter(|_| trigger.targets.iter().any(Option::is_some) || trigger.effect.acts_on_it());
		let gear = self.gear_giving(trigger.source, &trigger.effect);
		let card = self.state.object(trigger.source).card.clone();
		// rules: trigger.cost. "You may discard 1 to …", "kill me to …": the cost is paid now;
		// unpaid, the ability is not put on the chain.
		let mut cost_paid = false;
		if let Effect::IfYouDo {
			action, cost: true, ..
		} = &trigger.effect
		{
			let item = ChainItem {
				chosen_player: trigger.chosen_player,
				later_targets: later_targets.clone(),
				here: trigger.here,
				..ChainItem::new(
					trigger.source,
					trigger.controller,
					target,
					Some(trigger.effect.clone()),
				)
			};
			let (mut cursor, mut last) = (0, None);
			let bound = bind(&item, &action.kinds(), &mut cursor, &mut last);
			if self.execute(&bound, Some(action)) {
				self.events.push(Event::TriggerSkipped {
					source: trigger.source,
					card,
				});
				return;
			}
			cost_paid = true;
		}
		// rules 430.2: a triggered ability that Adds resolves at once, without the chain, and
		// so cannot be reacted to ("the attacker and defender each [Add] {1}" too).
		if trigger.effect.adds() {
			self.events.push(Event::Triggered {
				source: trigger.source,
				card,
				controller: trigger.controller,
				target: said,
				later_targets: later_targets.clone(),
				gear,
			});
			let item = ChainItem {
				chosen_player: trigger.chosen_player,
				cost_paid,
				..ChainItem::new(
					trigger.source,
					trigger.controller,
					target,
					Some(trigger.effect.clone()),
				)
			};
			self.execute(&item, Some(&trigger.effect));
			if cost_paid {
				self.cleanup();
			}
			return;
		}
		// "When you play me, play a Bomb gear token to a battlefield": asked as it goes on the
		// chain, like an activated ability's.
		let destination = if trigger.effect.moves_me() {
			me_destination(
				self.pool,
				&self.state,
				trigger.source,
				&trigger.effect,
				trigger.controller,
			)
		} else {
			// Asked only while the unit has somewhere to go ("to an open battlefield" with
			// none open: the move does nothing).
			(trigger.effect.chooses_destination()
				&& target.is_some_and(|unit| {
					!effect_destinations(
						self.pool,
						&self.state,
						unit,
						trigger.effect.destination_rule(),
						trigger.controller,
					)
					.is_empty()
				}))
				|| trigger.effect.chooses_battlefield()
		};
		// "it" (what a watcher saw) is named, not chosen (rules: trigger.chosen).
		// rules: effect.unit-gear. "until you choose another gear with me": the gear chosen
		// before stops being a unit as this one is chosen (Radiance FAQ).
		let unit_gear = target.is_some()
			&& trigger
				.effect
				.parts()
				.iter()
				.any(|part| matches!(part, Effect::UnitGear { .. }));
		let named = trigger
			.effect
			.slots()
			.is_empty()
			.then_some(trigger.it)
			.flatten();
		let that_battlefield = legend_there(&self.state, &trigger).map(Location::Battlefield);
		self.state.chain.push(ChainItem {
			here: trigger.here,
			to: that_battlefield,
			later_targets: later_targets.clone(),
			chosen_player: trigger.chosen_player,
			cost_paid,
			..ChainItem::new(
				trigger.source,
				trigger.controller,
				target,
				Some(trigger.effect),
			)
		});
		if unit_gear {
			self.stop_unit_gear(trigger.source);
		}
		self.chose(
			trigger.controller,
			trigger.source,
			target
				.into_iter()
				.chain(later_targets.iter().copied().flatten())
				.filter(|chosen| Some(*chosen) != named),
		);
		// What the cost left dying dies now, before anyone has priority ("disempower something
		// you control to …" on a unit its damage then kills). The ability is on the chain:
		// the state is closed, and no battlefield changes hands yet.
		if cost_paid {
			self.cleanup();
		}
		// A death that waits for its replacement's answer is asked first.
		if destination && self.state.prompt.is_none() {
			self.state.prompt = Some(Prompt::Destination(self.state.chain.len() - 1));
		}
		self.state.priority = Some(trigger.controller);
		self.state.passes = 0;
		self.events.push(Event::Triggered {
			source: trigger.source,
			card,
			controller: trigger.controller,
			target: said,
			later_targets,
			gear,
		});
	}
}
