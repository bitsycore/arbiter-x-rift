//! Effects that hold other effects (`then`, `each`, `may`, `if`, `pay`, `times`, `choose`, …): `execute`.

use super::*;
use crate::state::Picking;

impl Ctx<'_> {
	/// Executes one effect of a chain item; `true` if its instruction was Ignored (no legal
	/// target). Its targets are in place: `target` (and `target2` for `trade`) are the objects
	/// its written target kinds name, in order.
	pub(super) fn execute(&mut self, item: &ChainItem, effect: Option<&Effect>) -> bool {
		if self.left == 0 {
			return true;
		}
		self.left -= 1;
		let mut ignored = false;
		let effect_whole = effect;
		// The player whose instruction this is kills what it kills (rules 412.1 and 429.5.b),
		// after a question asked as it resolved too. A combat's deaths stay each side's.
		if !matches!(self.state.killer, Some((None, _))) {
			let spell = item.ability.is_none()
				&& card_type(self.pool, &self.state, item.card) == Some(CardType::Spell);
			let killer = Some((Some(item.controller), spell));
			if self.state.killer != killer {
				self.state.killer = killer;
			}
		}
		// rules: replacement.peek-before-reveal. "If you would reveal cards from a deck, look at
		// the top card first. You may recycle it. Then reveal those cards."
		if let Some(
			reveal @ (Effect::RevealTop { .. }
			| Effect::RevealUntil { .. }
			| Effect::RevealContest
			| Effect::Dig { reveal: true, .. }),
		) = effect
		{
			// Whose deck it is, and who reveals its cards ("each opponent reveals …": they do).
			let (deck, player) = match reveal {
				Effect::Dig {
					opponent: true,
					they_reveal,
					..
				} => {
					let deck = self.opponents_deck(item.controller);
					(
						deck,
						deck.filter(|_| *they_reveal).unwrap_or(item.controller),
					)
				}
				_ => (Some(item.controller), item.controller),
			};
			if std::mem::take(&mut self.state.peeked) {
				// Looked at: the reveal itself.
			} else if controls_keyword(self.pool, &self.state, player, Keyword::PeekBeforeReveal)
				&& let Some(card) = deck
					.and_then(|deck| self.state.player(deck).main_deck.first())
					.copied()
			{
				self.state.object_mut(card).known_to |= 1 << player.0;
				self.state.peeked = true;
				self.state.prompt = Some(Prompt::Predict {
					player,
					card,
					next: Vec::new(),
					kept: Vec::new(),
				});
				self.events.push(Event::Predicted {
					player,
					count: 1,
					of: deck.filter(|deck| *deck != player),
				});
				self.keep_rest(item, vec![reveal.clone()]);
				return false;
			}
		}
		match effect {
			// Each time on its own target, in the order chosen.
			Some(Effect::Times {
				count: Amount::Fixed(count),
				effect,
			}) => {
				let mut all_ignored = true;
				let per_time = effect.kinds().len();
				for time in 0..*count as usize {
					if self.left == 0 {
						break;
					}
					all_ignored &= self.execute(&item.shifted(time * per_time), Some(effect));
					// A question asked on the way ("each player chooses …", twice): the other
					// times wait for its answer.
					let left = *count - time as u32 - 1;
					if self.asked_apart() && left > 0 && per_time == 0 {
						let rest = Effect::Times {
							count: Amount::Fixed(left),
							effect: effect.clone(),
						};
						self.keep_rest(item, vec![rest]);
						break;
					}
				}
				ignored = all_ignored;
			}
			// Each chosen target in turn; one left out does nothing (it is not Ignored).
			Some(whole @ Effect::UpTo { count, effect, .. }) => {
				// rule 355.11.b: a group that no longer meets its restriction is narrowed to a
				// legal subset by its controller (asked: the rest waits for the answers).
				if let Some(item) = self.group_narrowed(item, whole, Vec::new()) {
					let mut all_ignored = true;
					let per_time = effect.kinds().len();
					for time in 0..*count as usize {
						let one = item.shifted(time * per_time);
						if one.target.is_some() {
							all_ignored &= self.execute(&one, Some(effect));
						}
						// A question asked on the way ("play up to 3 units": where one goes): the
						// other targets wait for its answer.
						let left = *count as usize - time - 1;
						let next = item.shifted((time + 1) * per_time);
						if self.asked_apart()
							&& left > 0
							&& next.chosen().any(|target| target.is_some())
						{
							let mut rest = whole.clone();
							if let Effect::UpTo { count, .. } = &mut rest {
								*count = left as u32;
							}
							self.keep_rest(&next, vec![rest]);
							all_ignored = false;
							break;
						}
					}
					ignored = all_ignored && item.chosen().any(|target| target.is_some());
				}
			}
			// Counted as it resolves, on no target of its own.
			Some(Effect::Times { count, effect }) => {
				let times = self.amount(item, count).unwrap_or(0).min(TIMES_MAX);
				for time in 0..times {
					if self.left == 0 {
						break;
					}
					self.execute(item, Some(effect));
					// A question asked on the way: the other times wait for its answer.
					let left = times - time - 1;
					if self.asked_apart() && left > 0 {
						let rest = Effect::Times {
							count: Amount::Fixed(left),
							effect: effect.clone(),
						};
						self.keep_rest(item, vec![rest]);
						break;
					}
				}
			}
			Some(Effect::Where { filter, effect }) => {
				// The chosen object must still be there (a moved card is a new object) and pass
				// the filter, or the instruction is Ignored.
				// rules: filter.or-paid. Not checked once the additional cost was paid.
				let lifted = filter.or_paid && item.paid_additional;
				let legal = item.target.is_some_and(|target| {
					self.state.object(target).zone != Zone::Gone
						&& (lifted || passes(self.pool, &self.state, *filter, target))
				});
				ignored = !legal || self.execute(item, Some(effect));
			}
			// rules: cost.pay-or. Asked as it resolves; the other branch if it can't be paid.
			Some(
				whole @ Effect::PayOr {
					energy,
					power,
					xp,
					otherwise,
					..
				},
			) => {
				if self.state.player(item.controller).xp >= *xp
					&& can_pay(
						self.pool,
						&self.state,
						item.controller,
						item.card,
						*energy,
						power,
						false,
					) {
					self.state.prompt = Some(Prompt::PayOr {
						item: Box::new(item.clone()),
						effect: whole.clone(),
					});
				} else {
					ignored = self.execute(item, Some(otherwise));
				}
			}
			Some(Effect::Pay {
				energy,
				power,
				exhaust,
				xp,
				effect,
			}) => {
				let player = item.controller;
				if self.state.player(player).xp >= *xp
					&& can_pay(
						self.pool,
						&self.state,
						player,
						item.card,
						*energy,
						power,
						*exhaust,
					) {
					if *xp > 0 {
						let spender = self.state.player_mut(player);
						spender.xp -= *xp;
						let total = spender.xp;
						self.events.push(Event::XpSpent {
							player,
							amount: *xp,
							total,
						});
					}
					let domains = card_domains(self.pool, &self.state, item.card);
					let paid = Paid::Effect(effect.clone());
					ignored = self
						.pay_resolving(item, *energy, power.clone(), domains, *exhaust, paid)
						.unwrap_or(false);
				} else {
					ignored = true;
				}
			}
			// rules: buff.spend. Asked which unit when several have a buff.
			// rules: effect.this-combat. The Might and the keywords it gives last until the
			// combat ends.
			Some(Effect::ThisCombat { effect }) => {
				let before: Vec<(i32, usize)> = self
					.state
					.objects
					.iter()
					.map(|object| (object.might_bonus, object.turn_keywords.len()))
					.collect();
				let told = self.events.len();
				ignored = self.execute(item, Some(effect));
				for event in &mut self.events[told..] {
					if let Event::Buffed { until, .. }
					| Event::Weakened { until, .. }
					| Event::KeywordsGiven { until, .. } = event
					{
						*until = Until::Combat;
					}
				}
				for (object, (might, keywords)) in self.state.objects.iter_mut().zip(before) {
					if object.might_bonus == might && object.turn_keywords.len() <= keywords {
						continue;
					}
					let object = std::sync::Arc::make_mut(object).change();
					let gained = object.might_bonus - might;
					object.might_bonus = might;
					object.combat_bonus += gained;
					if object.turn_keywords.len() > keywords {
						let given = object.turn_keywords.split_off(keywords);
						object.combat_keywords.extend(given);
					}
				}
			}
			Some(Effect::SpendBuff) => {
				match buffed_units(self.pool, &self.state, item.controller).as_slice() {
					[] => ignored = true,
					[only] => self.spend_buff(*only),
					_ => {
						self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
							item: item.clone(),
							effect: Effect::SpendBuff,
							players: Vec::new(),
							left: 0,
							split: Vec::new(),
							only: Vec::new(),
						})));
					}
				}
			}
			// rules: trigger.cost. Paid as it went on the chain: the rest is what it bought.
			Some(Effect::IfYouDo {
				action,
				effect,
				cost: true,
			}) if item.cost_paid => {
				let (mut cursor, mut last) = (0, None);
				bind(item, &action.kinds(), &mut cursor, &mut last);
				let mut bound = bind(item, &handed_kinds(effect), &mut cursor, &mut last);
				bound.cost_paid = false;
				self.execute(&bound, Some(effect));
			}
			Some(Effect::IfYouDo { action, effect, .. }) => {
				let (mut cursor, mut last) = (0, None);
				let bound = bind(item, &action.kinds(), &mut cursor, &mut last);
				// "Kill a unit. If you do, …" (rules: effect.if-you-do): only if it died (a
				// replaced death is not a kill), and "its Might" is its Might as it last was on
				// the board. A replacement is not asked when that Might is read: the first that
				// can be used is taken.
				let victim = match action.as_ref() {
					Effect::Kill { target } => self
						.effect_target(&bound, *target)
						.map(|unit| (unit, might(self.pool, &self.state, unit))),
					_ => None,
				};
				let its_might = matches!(
					effect.as_ref(),
					Effect::DoubleMight { of: Some(of), .. } if *of == TargetKind::IT
				);
				let events = self.events.len();
				let settling = self.settling;
				self.settling |= victim.is_some() && its_might;
				ignored = self.execute(&bound, Some(action));
				self.settling = settling;
				if let Some((unit, _)) = victim
					&& !matches!(self.state.prompt, Some(Prompt::Replace(_)))
				{
					ignored |= !self.events[events..].iter().any(
						|event| matches!(event, Event::UnitKilled { unit: dead, .. } if *dead == unit),
					);
				}
				if !ignored {
					let bound = bind(item, &handed_kinds(effect), &mut cursor, &mut last);
					match (victim, effect.as_ref()) {
						(Some((unit, amount)), Effect::DoubleMight { target, .. })
							if its_might && bound.target == Some(unit) =>
						{
							if let Some(target) = self.effect_target(&bound.second(), *target) {
								self.state.object_mut(target).add_might(i64::from(amount));
								self.events.push(Event::Buffed {
									unit: target,
									amount,
									until: Until::Turn,
								});
							}
						}
						_ => {
							self.execute(&bound, Some(effect));
						}
					}
				}
			}
			Some(Effect::SameBattlefield { effect }) => ignored = self.execute(item, Some(effect)),
			// rules: effect.picks. A player chooses which of them happens.
			Some(Effect::Picks { by, one }) => match self.picker(item, *by) {
				Some(player) if !one.is_empty() => {
					self.state.prompt = Some(Prompt::Pick(Box::new(Picking {
						item: item.clone(),
						player,
						modes: one.clone(),
						amounts: false,
					})));
				}
				_ => ignored = true,
			},
			// rules: cost.any-amount. One mode per amount that can be paid; none is paying 0.
			Some(Effect::PayAny { power, effect }) => {
				let player = item.controller;
				let mut modes = vec![Effect::Then { steps: Vec::new() }];
				for amount in 1..=20u32 {
					let (energy, symbols) = match power {
						true => (0, vec![Power::Any; amount as usize]),
						false => (amount, Vec::new()),
					};
					if !can_pay(
						self.pool,
						&self.state,
						player,
						item.card,
						energy,
						&symbols,
						false,
					) {
						break;
					}
					modes.push(Effect::Pay {
						energy,
						power: symbols,
						exhaust: false,
						xp: 0,
						effect: effect.clone(),
					});
				}
				self.state.player_mut(player).this_turn.noted.paid = 0;
				if modes.len() > 1 {
					self.state.prompt = Some(Prompt::Pick(Box::new(Picking {
						item: item.clone(),
						player,
						modes,
						amounts: true,
					})));
				}
			}
			// rules: effect.reveal-rune. The top rune is shown and recycled; its domain's case.
			Some(Effect::RevealRune { cases }) => {
				let player = item.controller;
				match self.state.player(player).rune_deck.first().copied() {
					None => ignored = true,
					Some(rune) => {
						let domain = rune_domain(self.pool, &self.state, rune);
						let name = self.state.object(rune).card.clone();
						self.events.push(Event::Revealed {
							by: player,
							object: rune,
							card: name,
						});
						self.recycle_rune(player, rune);
						let case = cases.iter().find(|case| Some(case.domain) == domain);
						if let Some(case) = case {
							ignored = self.execute(item, Some(&case.effect));
						}
					}
				}
			}
			Some(Effect::May { effect }) => {
				// Played with no target: nothing to do, and nothing was Ignored.
				if item.target.is_some() || effect.target().is_none() {
					ignored = self.execute(item, Some(effect));
				}
			}
			Some(Effect::If {
				condition,
				effect,
				otherwise,
			}) => {
				// Checks filter "it" to the board themselves ("If it was an enemy unit" does not).
				let facts = Facts {
					source: item.card,
					it: item.target,
					from_hand: item.from_hand,
					// A permanent's play trigger: the cost it was played with.
					paid: item.paid_additional || self.state.object(item.card).paid_additional,
					shown: item.shown.is_some(),
				};
				let branch = if holds(self.pool, &self.state, item.controller, facts, condition) {
					Some(effect.as_ref())
				} else {
					otherwise.as_deref()
				};
				if let Some(branch) = branch {
					ignored = self.execute(item, Some(branch));
				}
			}
			// rules: effect.each-player.
			Some(Effect::EachPlayer {
				effect,
				from_next,
				opponents,
			}) => {
				let order = &self.state.turn_order;
				let start = match from_next {
					true => {
						let at = order.iter().position(|player| *player == item.controller);
						at.map_or(0, |at| (at + 1) % order.len())
					}
					false => {
						let turn = self.state.turn.player;
						order.iter().position(|player| *player == turn).unwrap_or(0)
					}
				};
				let players = order[start..]
					.iter()
					.chain(&order[..start])
					.copied()
					.filter(|player| !opponents || *player != item.controller)
					.collect();
				ignored = self.each_player(item, effect, players);
			}
			// rules: effect.choose-on-resolve.
			// "For each friendly unit, you may spend its buff to ready it": one after the other,
			// until one is refused; what is done to a unit takes it out of the group.
			Some(Effect::ChooseOnResolve { effect }) if matches!(**effect, Effect::UpTo { .. }) => {
				if let Effect::UpTo {
					count, effect: one, ..
				} = &**effect
					&& *count > 0
				{
					let may = Effect::May {
						effect: one.clone(),
					};
					ignored = self.each_player(item, &may, vec![item.controller]);
					if self.asked_apart() {
						let mut next = (**effect).clone();
						if let Effect::UpTo { count, .. } = &mut next {
							*count -= 1;
						}
						let next = Effect::ChooseOnResolve {
							effect: Box::new(next),
						};
						self.keep_rest(item, vec![next]);
					}
				}
			}
			Some(Effect::ChooseOnResolve { effect }) => {
				ignored = self.each_player(item, effect, vec![item.controller]);
			}
			// "Choose an opponent. They …": done by the chosen player.
			Some(Effect::ChosenPlayer { effect, .. }) => match item.chosen_player {
				Some(player) if !self.state.player(player).conceded => {
					let theirs = ChainItem {
						controller: player,
						..item.clone()
					};
					ignored = self.execute(&theirs, Some(effect));
				}
				_ => ignored = true,
			},
			// rules: trigger.combat-start-here. The attacker, then the defender, of the combat
			// at the source's battlefield.
			// rules: effect.at-battlefield. The battlefield chosen as it was played is "here".
			Some(Effect::AtBattlefield { effect, .. }) => match item.to {
				Some(Location::Battlefield(index)) => {
					let there = ChainItem {
						here: Some(index),
						..item.clone()
					};
					self.execute(&there, Some(effect));
				}
				_ => ignored = true,
			},
			Some(Effect::Combatants { effect }) => {
				let here = item.here.or_else(|| battlefield_of(&self.state, item.card));
				let combat = self.state.showdown.as_ref().and_then(|showdown| {
					showdown
						.combat
						.as_ref()
						.filter(|_| here.is_none_or(|here| here == showdown.battlefield))
						.map(|combat| [combat.attacker, combat.defender])
				});
				match combat {
					Some(players) => {
						for player in players {
							let theirs = ChainItem {
								controller: player,
								..item.clone()
							};
							self.execute(&theirs, Some(effect));
						}
					}
					None => ignored = true,
				}
			}
			Some(Effect::ItsController { effect, owner }) => match item.target {
				// The chosen object's last controller, even once it left the board; or its owner.
				Some(target) => {
					let object = self.state.object(target);
					let theirs = ChainItem {
						controller: if *owner {
							object.owner
						} else {
							object.controller
						},
						..item.clone()
					};
					ignored = self.execute(&theirs, Some(effect));
				}
				None => ignored = true,
			},
			Some(Effect::Each {
				group,
				effect,
				weaker_than,
			}) => {
				// "Here" is where the source is (or where it was played from facedown); for a spell,
				// where its target is ("If you have exactly two units there, they each …").
				let here = item
					.here
					.or_else(|| battlefield_of(&self.state, item.card))
					.or_else(|| item.target.and_then(|it| battlefield_of(&self.state, it)));
				let mut members = query_members(
					self.pool,
					&self.state,
					item.controller,
					item.card,
					here,
					group,
				);
				// "banish all units from your trash": the controller's cards there, of that kind.
				if group.place == TargetPlace::Trash {
					members = self
						.state
						.player(item.controller)
						.trash
						.iter()
						.copied()
						.filter(|card| {
							self.pool
								.get(&self.state.object(*card).card)
								.is_some_and(|def| group.what.fits(def))
						})
						.collect();
				}
				// "Play all units banished with this": the cards this source keeps (rules:
				// effect.banish-kept); "banish your hand": the controller's cards there.
				let kept = group.place == TargetPlace::Chosen;
				if kept {
					members = self
						.state
						.players
						.iter()
						.flat_map(|owner| owner.banishment.iter().copied())
						.filter(|card| self.state.object(*card).chosen_by == Some(item.card))
						.filter(|card| {
							self.pool
								.get(&self.state.object(*card).card)
								.is_some_and(|def| group.what.fits(def))
						})
						.collect();
				}
				if group.place == TargetPlace::Hand {
					members = self.state.player(item.controller).hand.clone();
					members.retain(|card| {
						self.pool
							.get(&self.state.object(*card).card)
							.is_some_and(|def| group.what.fits(def))
					});
				}
				// "… and 1 to each other enemy unit there": for a spell, other than its target; a
				// unit's "all other enemy units here" too (it is no enemy unit itself).
				if group.other
					&& (!self.state.object(item.card).zone.is_board() || group.whose == Side::Enemy)
				{
					members.retain(|unit| Some(*unit) != item.target);
				}
				// rules: target.less-might. "with less Might than the chosen unit": read as it
				// resolves; nothing if that unit is gone.
				// The unit is chosen anywhere: the chosen battlefield is only the group's "here".
				if let Some(than) = weaker_than {
					let anywhere = ChainItem {
						here: None,
						..item.clone()
					};
					match self.effect_target(&anywhere, *than) {
						Some(chosen) => {
							let most = might(self.pool, &self.state, chosen);
							members.retain(|unit| might(self.pool, &self.state, *unit) < most);
						}
						None => {
							members.clear();
							ignored = true;
						}
					}
				}
				// "Deal damage equal to its Might to all enemy units …": the unit chosen deals it
				// to each member.
				let dealer = matches!(
					&**effect,
					Effect::Deal { amount: Amount::MightOf { might_of }, .. }
						if *might_of != TargetKind::ME
				);
				// "Exhaust all friendly units": at the same time (rules: trigger.exhausted).
				if matches!(**effect, Effect::Exhaust { .. }) {
					self.exhaust_said(&members);
					members.clear();
				}
				for unit in members {
					let one = match dealer {
						true => ChainItem {
							later_targets: vec![Some(unit)],
							here: None,
							..item.clone()
						},
						false => ChainItem {
							target: Some(unit),
							here: None,
							..item.clone()
						},
					};
					// rule 355.9.b: a member of a group is not chosen.
					let outer = self.member.replace(unit);
					self.execute(&one, Some(effect));
					self.member = outer;
					// A kept card being played asks something: the others follow its answer.
					if kept && self.state.prompt.is_some() {
						if let Some(whole) = effect_whole {
							self.keep_rest(item, vec![whole.clone()]);
						}
						break;
					}
				}
			}
			Some(Effect::Then { steps }) => {
				ignored = !steps.is_empty();
				let (mut cursor, mut last) = (0, None);
				let mut moves = 0;
				// Targets that were no longer legal as their instruction resolved.
				let mut illegal: Vec<ObjectId> = Vec::new();
				for (index, step) in steps.iter().enumerate() {
					// A step that hands its own parts their targets ("Kill a unit. If you do, give
					// its Might to another unit") gets only the targets it chose: its "it" is
					// found again inside, from the first of them.
					let mut kinds = step.kinds();
					let named = [TargetKind::IT, TargetKind::ME, TargetKind::FIRST];
					if binds_itself(step) && kinds.first().is_some_and(|kind| !named.contains(kind))
					{
						kinds.retain(|kind| !named.contains(kind));
					}
					let mut bound = bind(item, &kinds, &mut cursor, &mut last);
					// "Move a friendly unit, then move an enemy unit.": each its destination.
					if step.chooses_destination() {
						if moves > 0 {
							bound.to = item.later_to.get(moves - 1).copied();
						}
						moves += 1;
					} else if step.battlefield_apart() && moves > 0 {
						bound.to = item.later_to.get(moves - 1).copied();
					}
					// rules 359.3.e.5, 359.3.e.14.a: an instruction whose target is no longer legal
					// is ignored, and so is a later one that refers to that target ("Kill a unit
					// at a battlefield. Its controller draws 2.").
					let gone = bound.target.is_some_and(|it| illegal.contains(&it));
					match kinds.first() {
						Some(kind) if !named.contains(kind) => {
							if let Some(target) = bound.target
								&& self.effect_target(&bound, *kind).is_none()
							{
								illegal.push(target);
							}
						}
						// "It", not "me".
						Some(kind) if *kind != TargetKind::ME && gone => continue,
						None if matches!(step, Effect::ItsController { .. }) && gone => continue,
						_ => {}
					}
					let waited = self.state.resume.is_some();
					let objects = self.state.objects.len();
					ignored &= self.execute(&bound, Some(step));
					// "Play a … token. You may pay [Order] to ready it.": "it" is the token
					// played last (rules: token.it).
					if matches!(step, Effect::Token { .. }) && self.state.objects.len() > objects {
						last = Some(Some(ObjectId(self.state.objects.len() as u32 - 1)));
					}
					// "It becomes a copy of that unit. Give it [Temporary].": "it" is still the copy.
					if matches!(
						step,
						Effect::BecomeCopy {
							attached: false,
							..
						}
					) {
						last = Some(bound.target);
					}
					// A discard waits for its cards, a payment for how to pay, a prediction for
					// its answer: the rest runs after the choice.
					if self.state.prompt.is_some() {
						let rest = &steps[index + 1..];
						match &mut self.state.resume {
							None if !rest.is_empty() => {
								self.state.resume = Some(Resume {
									item: item.clone(),
									steps: rest.to_vec(),
									players: Vec::new(),
								});
							}
							// "Each player …" waits for a player, or this step kept its own
							// rest: the rest of the sequence follows it.
							Some(resume) if !resume.players.is_empty() || !waited => {
								resume.steps.extend(rest.iter().cloned());
							}
							_ => {}
						}
						break;
					}
				}
			}
			Some(leaf) => ignored = self.execute_leaf(item, leaf),
			None => {}
		}
		ignored
	}
}
