//! Playing cards and activating abilities; priority after a play.

use super::*;

impl Ctx<'_> {
	/// Starts playing a card (choice already validated): what it needs is then asked one step
	/// at a time (`Decision::Play`), and it is paid and played once complete.
	pub(crate) fn start_play(&mut self, player: PlayerId, card: ObjectId) {
		self.state.prompt = Some(Prompt::Play(Box::new(PlayDraft::new(player, card))));
		self.advance_play();
	}

	/// The answer to the open `Decision::Play`.
	pub(crate) fn answer_play(&mut self, answer: PlayAnswer) {
		if let Some(Prompt::Play(draft)) = &self.state.prompt
			&& let Some(step) = next_step(self.pool, &self.state, draft)
		{
			self.state.prompt = Some(Prompt::Play(Box::new(with_answer(draft, step, answer))));
		}
		self.advance_play();
	}

	/// Stops playing the card: nothing was paid or moved.
	pub(crate) fn cancel_play(&mut self) {
		if self.paying() {
			self.give_up_payment();
			return;
		}
		take_prompt!(self.state, Prompt::Play(draft) => draft);
	}

	/// Whether a card is being played (its steps answer `Choice::Target` and
	/// `Choice::Destination`).
	pub(crate) fn playing(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Play(_)))
	}

	/// Answers the steps with a single possible answer; a complete draft is paid and played.
	pub(super) fn advance_play(&mut self) {
		loop {
			let Some(Prompt::Play(draft)) = &self.state.prompt else {
				return;
			};
			let draft = (**draft).clone();
			if next_step(self.pool, &self.state, &draft).is_none() {
				self.state.prompt = None;
				self.play(draft);
				return;
			}
			match play_answers(self.pool, &self.state, &draft) {
				// A person sees a lone target or player, the lone place a move or an effect has,
				// and the lone object a cost acts on (the one unit to kill): the single place a
				// permanent can enter is just taken.
				Some((
					PlayStep::Target { .. }
					| PlayStep::RepeatTarget
					| PlayStep::Destination
					| PlayStep::Player
					| PlayStep::CostAction,
					answers,
				)) if answers.len() == 1
					&& answers[0] != PlayAnswer::Target(None)
					&& self.asks_single(draft.player)
					&& !battlefield_given(self.pool, &self.state, &draft) =>
				{
					return;
				}
				Some((step, answers)) if answers.len() == 1 => {
					self.state.prompt = Some(Prompt::Play(Box::new(with_answer(
						&draft,
						step,
						answers[0].clone(),
					))));
				}
				Some((_, answers)) if !answers.is_empty() => return,
				// No way to finish it (validated choices never get here).
				_ => {
					self.state.prompt = None;
					return;
				}
			}
		}
	}

	/// The pending `Decision::Play`, if a card is being played.
	pub(super) fn play_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Play(draft)) = &self.state.prompt else {
			return None;
		};
		let step = next_step(self.pool, &self.state, draft)?;
		// A repeat's destination is asked for its own targets.
		let asked = match step {
			PlayStep::Destination => draft.asked(),
			_ => std::borrow::Cow::Borrowed(&**draft),
		};
		Some(Pending::Awaiting {
			player: draft.player,
			decision: Decision::Play {
				card: draft.card,
				step,
				to: asked.to,
				targets: asked.targets.clone(),
			},
		})
	}

	/// Plays a complete draft: pays, or asks how to pay first.
	pub(super) fn play(&mut self, draft: PlayDraft) {
		if let Some(recycle) =
			self.start_payment(draft.player, PaidAction::Play(Box::new(draft.clone())))
		{
			self.play_paid(draft, &recycle);
		}
	}

	/// Plays a card, its Power paid by recycling runes of the `recycle` domains.
	pub(super) fn play_paid(&mut self, draft: PlayDraft, recycle: &[Domain]) {
		let (player, card_object, to, target) =
			(draft.player, draft.card, draft.to, draft.target());
		let card = self
			.pool
			.get(&self.state.object(card_object).card)
			.cloned()
			.expect("validated card");
		let by_effect = draft.by_effect.is_some();
		// A card played from the trash by "You may play cards from your trash." is not played
		// for a Flow cost.
		let flow = matches!(self.state.object(card_object).zone, Zone::Trash(_))
			&& if by_effect {
				matches!(draft.by_effect, Some(PlayCost::For { .. }))
			} else {
				let own = draft.alternative != Some(true)
					&& permanent_has(self.pool, &self.state, player, Keyword::PlayFromTrash);
				(card.flow.is_some() && !own) || given_flow(&self.state, card_object)
			};
		let from_hand = matches!(self.state.object(card_object).zone, Zone::Hand(_));
		let from_trash = matches!(self.state.object(card_object).zone, Zone::Trash(_));
		let hidden_at = match self.state.object(card_object).zone {
			Zone::Facedown(index) => Some(index),
			_ => None,
		};
		let hidden = hidden_at.is_some();
		let (mut energy, power, domains) =
			play_cost(self.pool, &self.state, &draft).expect("validated cost");
		let spent = energy;
		// rules: add.spells-only. Energy that only plays spells goes first.
		if is_spell(self.pool, &self.state, draft.card) {
			let pool = &mut self.state.player_mut(player).rune_pool;
			let used = pool.spell_energy.min(energy);
			pool.spell_energy -= used;
			energy -= used;
			if used > 0 {
				self.events.push(Event::Paid {
					player,
					energy: used,
				});
			}
		}
		let paying = Paying::play(self.pool, &self.state, card_object);
		self.pay_cost_for(player, energy, &power, &domains, recycle, paying);
		// rules: cost.xp. The XP part of an optional additional cost.
		if draft.additional == Some(true) && card.additional_xp > 0 {
			let spender = self.state.player_mut(player);
			spender.xp = spender.xp.saturating_sub(card.additional_xp);
			let total = spender.xp;
			self.events.push(Event::XpSpent {
				player,
				amount: card.additional_xp,
				total,
			});
		}
		// rules: cost.action. "Kill a friendly unit" as an additional cost, done as it is paid.
		if let Some(cost) = draft_cost_action(&card, &draft) {
			for object in draft.cost_objects().collect::<Vec<_>>() {
				let item =
					ChainItem::new(card_object, player, Some(object), Some(cost.action.clone()));
				self.state.player_mut(player).this_turn.cost_card =
					Some(self.state.object(object).card.clone());
				self.execute(&item, Some(&cost.action));
			}
		}
		// rules: cost.exhaust-units. The legend and the units, all at the same time.
		if draft.exhaust == Some(true)
			&& let Some((legend, _)) = spell_exhaust(self.pool, &self.state, player)
		{
			let mut exhausted = vec![legend];
			exhausted.extend(draft.exhausted.iter().copied());
			self.exhaust_all(&exhausted);
		}
		// rules: keyword.show-off. A card shown from the hand is revealed.
		let shown = draft.shown.flatten();
		// Its Might is the one it has as it is shown (rule 832.1.d.1).
		if let Some(shown) = shown
			&& self.state.object(shown).zone.is_board()
		{
			let value = might(self.pool, &self.state, shown);
			self.state.shown_might.retain(|(card, _)| *card != shown);
			self.state.shown_might.push((shown, value));
		}
		if let Some(shown) = shown
			&& matches!(self.state.object(shown).zone, Zone::Hand(_))
		{
			let object = self.state.object_mut(shown);
			object.known_to = u8::MAX;
			let name = object.card.clone();
			self.events.push(Event::Revealed {
				by: player,
				object: shown,
				card: name,
			});
		}
		if let Some(showdown) = &mut self.state.showdown
			&& !by_effect
		{
			showdown.focus_passes = 0;
		}
		// rules: cost.next. The reductions waiting for this card are used.
		let opponent_turn = self.state.turn.player != player;
		let showdown = self.state.showdown.is_some();
		let owner = self.state.player_mut(player);
		// rules: effect.next-has. What the card was promised: its keywords this turn.
		let mut promised: Vec<String> = Vec::new();
		for list in [&mut owner.next_costs, &mut owner.this_turn.next_costs] {
			for next in list.iter() {
				if next.play.is_none_or(|play| {
					play.passes(&card, hidden, opponent_turn, from_hand, showdown)
				}) {
					promised.extend(next.keywords.iter().cloned());
				}
			}
			list.retain(|next| {
				!next.play.is_none_or(|play| {
					play.passes(&card, hidden, opponent_turn, from_hand, showdown)
				})
			});
		}
		match card.card_type {
			CardType::Spell => {
				let on_chain = self.move_object(card_object, Zone::Chain, Position::Bottom);
				if self.state.chain.is_empty() {
					self.state.chain_from_play = true;
				}
				self.state.chain.push(ChainItem {
					repeats: draft.repeats.clone(),
					recycle: draft.recycle,
					flow,
					// rules: keyword.hidden. Its choices are made at that battlefield.
					here: hidden_at,
					to,
					later_to: draft.later_to.clone(),
					from_hand,
					paid_additional: draft.paid_additional(),
					shown,
					later_targets: draft.later_targets(),
					chosen_player: draft.chosen_player,
					modes: draft.modes.clone(),
					amount: draft.amount.unwrap_or(0),
					..ChainItem::new(on_chain, player, target, None)
				});
				self.chose(
					player,
					on_chain,
					draft
						.targets
						.iter()
						.flatten()
						.copied()
						.chain(draft.repeat_targets()),
				);
				// rules: chain.finalize → the controller of the newest item gets priority.
				self.state.priority = Some(player);
				self.state.passes = 0;
				self.state
					.player_mut(player)
					.this_turn
					.played
					.push(on_chain);
				self.events.push(Event::Played {
					player,
					object: on_chain,
					card: card.id.clone(),
					// A move spell's destination (rule 355.4).
					to,
					target,
					accelerated: false,
					repeated: draft.repeated(),
					repeat_targets: draft
						.repeats
						.iter()
						.map(|repeat| repeat.targets.iter().copied().flatten().collect())
						.collect(),
					later_targets: draft.later_targets(),
					flow,
					additional: draft.paid_additional(),
					hidden,
					from_trash: from_trash && !flow,
					named: draft.named_tag.clone(),
				});
				// "Choose one —": what was chosen, for the spell and for each repeat.
				if let Some(Effect::Choose { one, .. }) = &card.effect {
					for mode in draft.taken_modes() {
						let Some(effect) = one.get(usize::from(mode)) else {
							continue;
						};
						self.events.push(Event::ModeChosen {
							source: on_chain,
							card: card.id.clone(),
							mode,
							effect: Box::new(effect.clone()),
							by: None,
						});
					}
				}
				self.state.object_mut(on_chain).from_facedown = hidden;
				self.state
					.object_mut(on_chain)
					.turn_keywords
					.extend(promised);
				// rules: count.spent. Kept even if the spell is countered (Unleashed FAQ).
				self.state.object_mut(on_chain).spent = spent;
				let flags = &mut self.state.player_mut(player).this_turn;
				flags.spell_spent = flags.spell_spent.max(spent);
				// "When you play a spell" waits for the spell to resolve (rules 350.1,
				// 420.4.a): `resolve_newest`.
			}
			_ => {
				// Permanents finalize and resolve immediately (rules: chain.finalize).
				let mut location = to.unwrap_or(Location::Base(player));
				// rules: play.adds-battlefield. "If you do, I enter there."
				if let Some(added) = adds_battlefield(self.pool, &self.state, &card).cloned() {
					location = Location::Battlefield(self.add_battlefield(player, added));
				}
				let entered = self.move_object(card_object, location.zone(), Position::Bottom);
				self.state.object_mut(entered).controller = player;
				self.state
					.object_mut(entered)
					.turn_keywords
					.extend(promised);
				self.state.object_mut(entered).paid_additional = draft.paid_additional();
				self.state.object_mut(entered).shown = shown;
				self.state.object_mut(entered).named_tag = draft.named_tag.clone();
				self.state.object_mut(entered).from_facedown = hidden;
				self.state.object_mut(entered).spent = spent;
				// "The next unit you play this turn can be played to any battlefield": used.
				if card.card_type == CardType::Unit {
					self.state.player_mut(player).this_turn.play_anywhere = false;
				}
				// Units enter exhausted, unless they say "I enter ready" or Accelerate was paid
				// (rules: keyword.accelerate, a replacement: they never were exhausted).
				if card.card_type == CardType::Unit
					&& !effective_card(self.pool, &self.state, entered)
						.is_some_and(|card| card.has_keyword(Keyword::EntersReady))
					&& !draft.accelerated()
					&& !self.state.player(player).this_turn.units_enter_ready
					&& !self.ready_at_held(player, location)
				{
					self.state.object_mut(entered).exhausted = true;
				}
				// "This enters exhausted." (gear).
				if effective_card(self.pool, &self.state, entered)
					.is_some_and(|card| card.has_keyword(Keyword::EntersExhausted))
				{
					self.state.object_mut(entered).exhausted = true;
				}
				self.state.player_mut(player).this_turn.played.push(entered);
				// rules: condition.played-to-battlefield.
				if let Location::Battlefield(index) = location {
					let flags = &mut self.state.player_mut(player).this_turn;
					flags.played_to_battlefield = true;
					flags.played_at.push(index);
				}
				self.events.push(Event::Played {
					player,
					object: entered,
					card: card.id.clone(),
					to: Some(location),
					target: None,
					accelerated: draft.accelerated(),
					repeated: false,
					repeat_targets: Vec::new(),
					later_targets: Vec::new(),
					flow: false,
					additional: draft.paid_additional(),
					hidden,
					from_trash,
					named: draft.named_tag.clone(),
				});
				self.queue_triggers(entered, When::PLAYED);
				self.queue_played_here(entered);
				if hidden {
					self.queue_triggers(entered, When::PLAYED_FROM_FACEDOWN);
				}
				self.queue_play_watchers(player, entered, &card, hidden, from_hand);
				// rules: keyword.hidden. Its play effects choose only at that battlefield.
				if let Some(index) = hidden_at {
					for trigger in &mut self.state.pending_triggers {
						if trigger.source == entered {
							trigger.here = Some(index);
						}
					}
				}
				if by_effect {
					// Played as an effect resolves: priority and Focus stay as they are.
				} else if self.state.chain.is_empty() {
					self.pass_focus_after_play();
				} else {
					let newest = self
						.state
						.chain
						.last()
						.map(|item| item.controller)
						.unwrap_or(player);
					self.state.priority = Some(newest);
					self.state.passes = 0;
				}
			}
		}
		// The rest of the sequence that played it.
		if by_effect {
			self.resume();
		}
		self.cleanup();
	}

	/// Activates an ability (choice already validated, with its first target): the player it
	/// chooses and its later targets are asked one at a time (`Prompt::Activate`), then it is
	/// paid, exhausts and goes on the chain (rules: ability.activated).
	pub(crate) fn activate(
		&mut self,
		player: PlayerId,
		source: ObjectId,
		index: u8,
		target: Option<ObjectId>,
	) {
		let chooses = activated_abilities(self.pool, &self.state, source)
			.get(index as usize)
			.is_some_and(|ability| !ability.effect.slots().is_empty());
		self.advance_activation(Activation {
			player,
			source,
			index,
			targets: if chooses { vec![target] } else { Vec::new() },
			chosen_player: None,
			cost_cards: Vec::new(),
		});
	}

	/// Whether an activated ability is being finalized (its choices answer `Choice::Target`,
	/// `Choice::NoTarget` and `Choice::Player`).
	pub(crate) fn activating(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Activate(_)))
	}

	/// The answer to the open activation's question: its player or its next target.
	pub(crate) fn answer_activation(&mut self, player: Option<PlayerId>, target: Option<ObjectId>) {
		if let Some(mut activation) =
			take_prompt!(self.state, Prompt::Activate(activation) => activation)
		{
			let slots = activation_effect(self.pool, &self.state, &activation)
				.map_or(0, |effect| effect.slots().len());
			match (player, target) {
				(Some(player), _) => activation.chosen_player = Some(player),
				// rules: cost.recycle. Its targets are chosen: the card answers the recycle.
				(None, Some(card)) if activation.targets.len() >= slots => {
					activation.cost_cards.push(card)
				}
				(None, target) => activation.targets.push(target),
			}
			self.advance_activation(activation);
		}
	}

	/// Answers what has one answer, asks the rest; complete, pays and activates.
	pub(super) fn advance_activation(&mut self, mut activation: Activation) {
		loop {
			let Some(effect) = activation_effect(self.pool, &self.state, &activation) else {
				return;
			};
			if let Some(side) = effect.player_choice()
				&& activation.chosen_player.is_none()
			{
				let asks = self.asks_single(activation.player);
				match choosable_players(&self.state, activation.player, side).as_slice() {
					[] => return,
					[only] if !asks => activation.chosen_player = Some(*only),
					_ => {
						self.state.prompt = Some(Prompt::Activate(activation));
						return;
					}
				}
				continue;
			}
			if activation.targets.len() < effect.slots().len() {
				let asks = self.asks_single(activation.player);
				match activation_targets(self.pool, &self.state, &activation).as_slice() {
					[] => return,
					[only] if only.is_none() || !asks => activation.targets.push(*only),
					_ => {
						self.state.prompt = Some(Prompt::Activate(activation));
						return;
					}
				}
				continue;
			}
			let asks = self.asks_single(activation.player);
			match recycle_choices(self.pool, &self.state, &activation).as_slice() {
				[] => {}
				// A person is asked: never a unit killed that they did not click.
				[only] if !asks => {
					activation.cost_cards.push(*only);
					continue;
				}
				_ => {
					self.state.prompt = Some(Prompt::Activate(activation));
					return;
				}
			}
			break;
		}
		let Activation {
			player,
			source,
			index,
			targets,
			chosen_player,
			cost_cards,
		} = activation;
		let mut targets = targets.into_iter();
		let choices = ActivationChoices {
			target: targets.next().flatten(),
			later_targets: targets.collect(),
			chosen_player,
			cost_cards: cost_cards.clone(),
		};
		let action = PaidAction::Activate {
			source,
			index,
			target: choices.target,
			later_targets: choices.later_targets.clone(),
			chosen_player,
			cost_cards,
		};
		if let Some(recycle) = self.start_payment(player, action) {
			self.activate_paid(player, source, index, choices, &recycle);
		}
	}

	/// The open activation's question, if any.
	pub(super) fn activation_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Activate(activation)) = &self.state.prompt else {
			return None;
		};
		let effect = activation_effect(self.pool, &self.state, activation)?;
		let source = activation.source;
		let decision = if effect.player_choice().is_some() && activation.chosen_player.is_none() {
			Decision::ChoosePlayer { source, effect }
		} else {
			Decision::ChooseTarget { source, effect }
		};
		Some(Pending::Awaiting {
			player: activation.player,
			decision,
		})
	}

	/// Activates an ability, its Power paid by recycling runes of the `recycle` domains.
	pub(super) fn activate_paid(
		&mut self,
		player: PlayerId,
		source: ObjectId,
		index: u8,
		choices: ActivationChoices,
		recycle: &[Domain],
	) {
		let ActivationChoices {
			target,
			later_targets,
			chosen_player,
			cost_cards,
		} = choices;
		let paid_with = cost_cards.first().copied();
		let card = self
			.pool
			.get(&self.state.object(source).card)
			.cloned()
			.expect("validated card");
		let ability = activated_abilities(self.pool, &self.state, source)[index as usize].clone();
		let (energy, power, domains) = activate_cost(
			self.pool,
			&self.state,
			player,
			source,
			index,
			target
				.into_iter()
				.chain(later_targets.iter().copied().flatten()),
		)
		.expect("validated cost");
		let paying = Paying::ability(self.pool, &self.state, source);
		self.pay_cost_for(player, energy, &power, &domains, recycle, paying);
		if ability.exhaust {
			self.exhaust(source);
		}
		if ability.xp > 0 {
			let spender = self.state.player_mut(player);
			spender.xp -= ability.xp;
			let total = spender.xp;
			self.events.push(Event::XpSpent {
				player,
				amount: ability.xp,
				total,
			});
		}
		if ability.spend_buff {
			self.spend_buff(source);
		}
		// rules: cost.action. "Discard 1" (an Empower cost).
		if ability.discard > 0 {
			for card in cost_cards {
				self.discard(player, card);
			}
		// rules: cost.action. "Kill a friendly unit".
		} else if ability.kill_units > 0 {
			for unit in cost_cards {
				self.kill(unit);
			}
		// rules: cost.exhaust-unit.
		} else if ability.exhaust_units > 0 {
			self.exhaust_all(&cost_cards);
		// rules: cost.banish.
		} else if ability.banish {
			for card in cost_cards {
				let name = self.state.object(card).card.clone();
				self.move_object(card, Zone::Banishment(player), Position::Bottom);
				self.events.push(Event::Put {
					object: card,
					card: name,
					player,
					to: crate::cards::PutTo::Banishment,
				});
			}
		// rules: cost.recycle.
		} else if !cost_cards.is_empty() {
			let mut cost_cards = cost_cards;
			let names: Vec<CardId> = cost_cards
				.iter()
				.map(|card| self.state.object(*card).card.clone())
				.collect();
			self.random_order(&mut cost_cards);
			for card in cost_cards {
				self.move_object(card, Zone::MainDeck(player), Position::Bottom);
			}
			self.recycled(player, names, true);
			// rules: trigger.you-recycle.
			self.you_did_once(player, When::YOU_RECYCLE);
		}
		// rules: keyword.empower. "Disempower me".
		if ability.disempower {
			self.disempower(source);
		}
		if ability.once_per_turn {
			self.state
				.player_mut(player)
				.this_turn
				.used
				.push((source, index));
		}
		if ability.kill_self {
			self.kill(source);
		}
		// rules: cost.banish-self.
		if ability.banish_self {
			self.put(source, crate::cards::PutTo::Banishment, player);
		}
		// rules: keyword.weaponmaster. The Equip cost is paid: the Equipment is attached at once,
		// and the rest of what was resolving goes on.
		if let Some((_, unit)) = self.state.weaponmaster.take_if(|(gear, _)| *gear == source) {
			let gear = became(&self.state, source);
			if self.state.object(gear).zone.is_board()
				&& self.state.object(unit).zone.is_board()
				&& !is_unit(self.pool, &self.state, gear)
			{
				self.attach(gear, unit);
			}
			self.resume();
			self.cleanup();
			return;
		}
		// rules 430.2: abilities that Add finalize and resolve at once; priority doesn't move.
		if ability.effect.adds() {
			self.events.push(Event::Activated {
				player,
				source,
				card: card.id.clone(),
				target,
				later_targets: later_targets.clone(),
			});
			let item = ChainItem {
				later_targets,
				chosen_player,
				..ChainItem::new(source, player, target, Some(ability.effect.clone()))
			};
			// "[Legion] — [Add] …" with no other card played: said, as it adds nothing.
			let said = self.events.len();
			let ignored = self.execute(&item, Some(&ability.effect));
			// One that asks first has not done nothing.
			let nothing = self.events.len() == said && self.state.prompt.is_none();
			if ignored || nothing {
				self.events.push(Event::Resolved {
					object: source,
					card: card.id.clone(),
					ignored: true,
					target_gone: false,
				});
			}
			self.ability_used(player, source, ability.energy);
			self.cleanup();
			return;
		}
		if let Some(showdown) = &mut self.state.showdown {
			showdown.focus_passes = 0;
		}
		if self.state.chain.is_empty() {
			self.state.chain_from_play = true;
		}
		let here = ability
			.effect
			.target()
			.filter(|kind| kind.here())
			.and_then(|_| battlefield_of(&self.state, source));
		// "Play a Bomb gear token to a battlefield": the battlefield is chosen as it goes on the
		// chain, like a move's destination.
		let destination = if ability.effect.moves_me() {
			me_destination(self.pool, &self.state, source, &ability.effect, player)
		} else {
			(ability.effect.chooses_destination() && target.is_some())
				|| ability.effect.chooses_battlefield()
		};
		let paid_with = paid_with.filter(|_| ability.exhaust_units > 0);
		self.state.chain.push(ChainItem {
			here,
			later_targets: later_targets.clone(),
			chosen_player,
			paid_with,
			activated: Some(ability.energy),
			..ChainItem::new(source, player, target, Some(ability.effect))
		});
		self.chose(
			player,
			source,
			target
				.into_iter()
				.chain(later_targets.iter().copied().flatten()),
		);
		if destination {
			self.state.prompt = Some(Prompt::Destination(self.state.chain.len() - 1));
		}
		self.state.priority = Some(player);
		self.state.passes = 0;
		self.events.push(Event::Activated {
			player,
			source,
			card: card.id.clone(),
			target,
			later_targets,
		});
		// rules: cost.first-gear.
		if card.is_gear() {
			self.state.player_mut(player).this_turn.gear_abilities += 1;
		}
		self.cleanup();
	}

	/// "When you use an ability" triggers once the ability has resolved (rule 377.2.a), an
	/// ability that adds resources too.
	pub(super) fn ability_used(&mut self, player: PlayerId, source: ObjectId, energy: u32) {
		let source = became(&self.state, source);
		self.queue_ability_watchers(player, source, energy);
		// rules: trigger.you-use-gear.
		if card_type(self.pool, &self.state, source) == Some(CardType::Gear) {
			self.happened_by(On::YouUseGear, &[source], Some(player));
		}
	}

	/// "When you play a unit, gear, or activated ability with Energy cost {7} or more": the
	/// player's "you play" watchers that take abilities (rules: trigger.you-play).
	pub(super) fn queue_ability_watchers(
		&mut self,
		player: PlayerId,
		source: ObjectId,
		energy: u32,
	) {
		let watchers: Vec<(ObjectId, When)> = board_objects(self.pool, &self.state)
			.into_iter()
			.chain(self.state.player(player).legend_zone.iter().copied())
			.filter(|id| *id != source && self.state.object(*id).controller == player)
			.flat_map(|id| {
				effective_card(self.pool, &self.state, id)
					.map(|card| {
						card.triggers
							.iter()
							.filter_map(|trigger| match trigger.when.on {
								On::YouPlay(filter) if filter.passes_ability(energy) => {
									Some((id, trigger.when))
								}
								_ => None,
							})
							.collect::<Vec<_>>()
					})
					.unwrap_or_default()
			})
			.collect();
		for (watcher, when) in watchers {
			self.queue_triggers_for(watcher, when, player);
		}
	}

	/// After a chain started by a played card empties during a showdown, Focus passes.
	pub(super) fn pass_focus_after_play(&mut self) {
		let next = self
			.state
			.showdown
			.as_ref()
			.map(|showdown| self.state.next_active_after(showdown.focus));
		if let (Some(showdown), Some(next)) = (&mut self.state.showdown, next) {
			let from = showdown.focus;
			showdown.focus = next;
			showdown.focus_passes = 0;
			self.events.push(Event::FocusPassed {
				player: from,
				to: next,
			});
		}
	}

	/// The player with priority passes (rules: chain.priority). Everyone passed → resolve newest.
	pub(crate) fn pass_priority(&mut self, player: PlayerId) {
		self.events.push(Event::PriorityPassed { player });
		self.state.passes += 1;
		if self.state.passes as usize >= self.state.active_players().count() {
			self.resolve_newest();
		} else {
			self.state.priority = Some(self.state.next_active_after(player));
		}
	}
}
