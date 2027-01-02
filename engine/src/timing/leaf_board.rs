//! Effects that do one thing: the board: moves, control, exhausting, attachments, tokens.

use super::*;

impl Ctx<'_> {
	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_board(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			Effect::Borrow { target: kind } => {
				// rules: control.until-leaves.
				let source = item.card;
				let gear = self.effect_target(item, *kind).filter(|gear| {
					self.state.object(*gear).zone.is_board()
						&& self.state.object(source).zone.is_board()
				});
				match gear {
					Some(gear) => {
						let from = self.state.object(gear).controller;
						self.take_control(gear, item.controller);
						self.state.borrowed.push((gear, from, source));
						let equipment = self
							.pool
							.get(&self.state.object(gear).card)
							.is_some_and(CardDef::is_equipment);
						if equipment && is_unit(self.pool, &self.state, source) {
							self.attach(gear, source);
						}
					}
					None => ignored = true,
				}
			}
			Effect::BecomeCopy { attached, of } => {
				// rules: effect.copy. The copy takes what the other is printed as (or copies).
				let (subject, of) = if *attached {
					(self.state.object(item.card).attached_to, item.target)
				} else if *of == TargetKind::ME {
					// "They become copies of me."
					(item.target, Some(item.card))
				} else {
					(item.target, item.second().target)
				};
				match subject.zip(of).filter(|(subject, of)| {
					subject != of
						&& self.state.object(*subject).zone.is_board()
						&& self.state.object(*of).zone.is_board()
				}) {
					Some((subject, of)) => {
						let card = copied_card(&self.state, of)
							.unwrap_or_else(|| self.state.object(of).card.clone());
						let object = self.state.object_mut(subject);
						object.copy_of = Some(card.clone());
						object.copy_while = attached.then_some(item.card);
						self.events.push(Event::BecameCopy {
							object: subject,
							copy: card,
						});
					}
					None => ignored = true,
				}
			}
			// rules: battlefield.replace.
			Effect::ReplaceBattlefield { target: kind, with } => {
				let object = if *kind == TargetKind::ME {
					Some(item.card)
				} else {
					self.effect_target(item, *kind)
				};
				let index = object.and_then(|object| {
					self.state
						.battlefields
						.iter()
						.position(|battlefield| battlefield.object == object)
				});
				ignored =
					!index.is_some_and(|index| self.replace_battlefield(index as u8, with.clone()));
			}
			Effect::Exhaust { target: kind } => {
				ignored = self.on_target(item, *kind, |this, unit| this.exhaust_said(&[unit]))
			}
			// rules: control.take. Its Equipment stays attached, under its own controller (rule
			// 718.5.f).
			Effect::TakeControl { target: kind, stay } => {
				let player = item.controller;
				ignored = self.on_target(item, *kind, |this, unit| {
					let from = this.state.object(unit).zone;
					if !from.is_board() {
						return;
					}
					// rules: control.take-here. It stays at its battlefield.
					if *stay && matches!(from, Zone::Battlefield(_)) {
						this.take_control_here(unit, player);
						return;
					}
					if from != Zone::Base(player) {
						this.state.object_mut(unit).left_from = Some(from);
					}
					this.take_control(unit, player);
					this.events.push(Event::Recalled { unit });
				})
			}
			// rules: control.take-here. Back to its owner, in their base.
			Effect::ReturnControl { target: kind } => {
				ignored = self.on_target(item, *kind, |this, unit| {
					let object = this.state.object(unit);
					let (owner, from) = (object.owner, object.zone);
					if !from.is_board() || object.controller == owner {
						return;
					}
					this.state.object_mut(unit).left_from = Some(from);
					this.take_control(unit, owner);
					this.events.push(Event::Recalled { unit });
				})
			}
			Effect::Equip { target: kind } => {
				// rules: effect.unit-gear. A unit cannot be attached: a unit gear's Equip does
				// nothing (Radiance FAQ).
				let gear_here = self.state.object(item.card).zone.is_board()
					&& !is_unit(self.pool, &self.state, item.card);
				match self.effect_target(item, *kind).filter(|_| gear_here) {
					Some(unit) => {
						self.equip(item.card, unit);
					}
					None => ignored = true,
				}
			}
			Effect::SwapPlaces {
				target,
				other: Some(other),
				either,
			} => {
				let first = self.effect_target(item, *target);
				// "at a different location": over the place a hidden spell chooses at (rules:
				// hidden.here-exempt).
				let elsewhere = ChainItem {
					here: None,
					..item.second()
				};
				let second = self.effect_target(&elsewhere, *other);
				match (first, second) {
					(Some(first), Some(second)) if first != second => {
						let has = |unit| {
							either.is_none_or(|keyword| {
								effective_card(self.pool, &self.state, unit)
									.is_some_and(|card| card.has_keyword(keyword))
							})
						};
						let here = self.state.object(first).zone.location();
						let there = self.state.object(second).zone.location();
						if (has(first) || has(second))
							&& let (Some(here), Some(there)) = (here, there)
							&& here != there
						{
							if !cant_move(self.pool, &self.state, first) {
								self.move_unit(item.controller, first, there);
							}
							if !cant_move(self.pool, &self.state, second) {
								self.move_unit(item.controller, second, here);
							}
						}
					}
					_ => ignored = true,
				}
			}
			Effect::SwapPlaces {
				target: kind,
				other: None,
				..
			} => {
				let source = item.card;
				ignored = self.on_target(item, *kind, |this, unit| {
					let here = this.state.object(source).zone.location();
					let there = this.state.object(unit).zone.location();
					let (Some(here), Some(there)) = (here, there) else {
						return;
					};
					if here == there {
						return;
					}
					if !cant_move(this.pool, &this.state, source) {
						this.move_unit(item.controller, source, there);
					}
					if !cant_move(this.pool, &this.state, unit) {
						this.move_unit(item.controller, unit, here);
					}
				})
			}
			Effect::Move { target: kind, to } => {
				ignored = self.on_target(item, *kind, |this, unit| {
					let destination = match to {
						MoveTo::Chosen
						| MoveTo::YourBattlefield
						| MoveTo::WithYourUnits
						| MoveTo::Open
						| MoveTo::Battlefield
						| MoveTo::Enemy
						| MoveTo::Outmatched
						| MoveTo::WithAllies
						| MoveTo::ToOrFromBase => item.to,
						// rules: move.first-target.
						MoveTo::First => item
							.later_targets
							.first()
							.copied()
							.flatten()
							.filter(|first| *first != unit)
							.and_then(|first| battlefield_of(&this.state, first))
							.map(Location::Battlefield),
						MoveTo::Base => Some(Location::Base(this.state.object(unit).controller)),
						MoveTo::Here => item
							.here
							.or_else(|| battlefield_of(&this.state, item.card))
							.map(Location::Battlefield)
							// A legend's "to that battlefield" (rules: trigger.legend-there).
							.or(item.to.filter(|to| matches!(to, Location::Battlefield(_)))),
						MoveTo::There => item
							.target
							.filter(|it| *it != unit)
							.and_then(|it| battlefield_of(&this.state, it))
							.map(Location::Battlefield)
							// "They move a unit … to the same battlefield": the place chosen
							// as the spell was played.
							.or(item.to.filter(|to| matches!(to, Location::Battlefield(_))))
							// "When you defend at a battlefield, … there" (rules:
							// trigger.you-defend).
							.or(item.here.map(Location::Battlefield)),
						MoveTo::WithIt => item
							.target
							.filter(|it| *it != unit)
							.and_then(|it| this.state.object(it).zone.location()),
						MoveTo::Paid => item
							.paid_with
							.and_then(|paid| this.state.object(paid).zone.location()),
					};
					// Negated when it can't happen (rule 359.3.e.6): nowhere to go, or already
					// there.
					// A unit gear moves as a unit (rules: effect.unit-gear).
					let gear = card_type(this.pool, &this.state, unit) == Some(CardType::Gear)
						&& !is_unit(this.pool, &this.state, unit);
					// rules: prohibition.moved-by-enemy.
					let owner = this.state.object(unit).controller;
					let barred = owner != item.controller
						&& prohibited(
							this.pool,
							&this.state,
							Act::BeMovedByEnemy,
							owner,
							Some(unit),
							battlefield_of(&this.state, unit),
						);
					let destination =
						destination.filter(|to| this.state.object(unit).zone != to.zone());
					// rules: move.no-base. "Units can't move to base."
					let no_base = matches!(destination, Some(Location::Base(_)))
						&& !gear
						&& prohibited(
							this.pool,
							&this.state,
							Act::MoveToBase,
							owner,
							Some(unit),
							battlefield_of(&this.state, unit),
						);
					let stopped = if cant_move(this.pool, &this.state, unit) {
						Some(Act::Move)
					} else if barred {
						Some(Act::BeMovedByEnemy)
					} else {
						no_base.then_some(Act::MoveToBase)
					};
					let Some(destination) = destination else {
						return;
					};
					if let Some(act) = stopped {
						this.events.push(Event::MoveStopped { unit, act });
					} else if gear {
						// rules: keyword.deploy. A gear moves without contesting anything.
						this.relocate(unit, destination);
						this.events.push(Event::Moved {
							player: item.controller,
							units: vec![unit],
							to: destination,
						});
						// "When you play or move this" (`rad-146-167`).
						this.state.object_mut(unit).moves += 1;
						this.happened(On::Move, &[unit]);
					} else {
						this.move_unit(item.controller, unit, destination);
						// "When you move an enemy unit" (rules: trigger.by-you).
						this.happened_by(On::YouMove, &[unit], Some(item.controller));
					}
				})
			}
			Effect::Attach {
				target,
				to,
				or_detach,
			} => {
				let gear = self.effect_target(item, *target);
				let unit = self.effect_target(&item.second(), *to);
				let gear = gear.filter(|gear| !is_unit(self.pool, &self.state, *gear));
				match (gear, unit) {
					// rules: attachment.attach-or-detach. Both of one controller; attached to
					// that unit, it is detached.
					(Some(gear), Some(unit))
						if *or_detach
							&& self.state.object(gear).controller
								!= self.state.object(unit).controller =>
					{
						ignored = true;
					}
					(Some(gear), Some(unit))
						if *or_detach && self.state.object(gear).attached_to == Some(unit) =>
					{
						self.detach(gear);
					}
					(Some(gear), Some(unit)) => {
						self.attach(gear, unit);
					}
					_ => ignored = true,
				}
			}
			Effect::Trade { target, other } => {
				let first = self.effect_target(item, *target);
				let second = self.effect_target(&item.second(), *other);
				match (first, second) {
					(Some(first), Some(second)) if first != second => {
						// Both Mights are read before either deals damage.
						let (a, b) = (
							might(self.pool, &self.state, first),
							might(self.pool, &self.state, second),
						);
						for (unit, amount) in [(second, a), (first, b)] {
							if !self.spell_damage_prevented(unit, amount) {
								self.deal(unit, amount, Some(item.controller));
							}
						}
					}
					_ => ignored = true,
				}
			}
			Effect::LookFacedown => {
				// "You can look at their facedown cards": the controller here is "they".
				let owner = item.controller;
				let viewer = self.state.object(item.card).controller;
				let cards: Vec<ObjectId> = self
					.state
					.battlefields
					.iter()
					.flat_map(|battlefield| battlefield.facedown.iter().copied())
					.filter(|card| self.state.object(*card).controller == owner)
					.collect();
				for card in cards {
					self.state.object_mut(card).known_to |= 1 << viewer.0;
				}
			}
			Effect::Token {
				token,
				count,
				here,
				there,
				choose,
				ready,
				per,
				ready_first,
			} => {
				let player = item.controller;
				// rules: token.place. Another question is open: the place is asked after it.
				if *choose
					&& !*here
					&& !*there
					&& *count > 0
					&& self.state.prompt.is_some()
					&& token_places(self.pool, &self.state, item).len() > 1
				{
					self.keep_rest(item, vec![effect.clone()]);
					return false;
				}
				let mut location = token_location(&self.state, item, *here, *there);
				// rules: hidden.plays-there.
				if *choose
					&& !*here
					&& !*there
					&& let Some(at) = hidden_place(&self.state, item)
				{
					location = Location::Battlefield(at);
				}
				// rules: play.forbidden-here. A unit token is not played where units can't be.
				if token.card_type == CardType::Unit
					&& let Location::Battlefield(index) = location
					&& units_forbidden_at(self.pool, &self.state, player, index)
				{
					return true;
				}
				// rules 184.1: units enter exhausted and gear ready, unless the effect says.
				let exhausted = !ready.unwrap_or(token.card_type != CardType::Unit);
				let count = match per {
					Some(per) => count * counted(self.pool, &self.state, player, item.card, per),
					None => *count,
				};
				// rules: token.instead. "… you may play a 3 Might Mech unit token to that same
				// location instead": asked once for the tokens this instruction plays.
				let mech = (count > 0 && token.card_type == CardType::Unit)
					.then(|| self.mech_instead(player))
					.flatten()
					.filter(|(_, mech)| mech.card_id() != token.card_id());
				let card = match (mech, self.state.mech_instead.take()) {
					(Some((source, _)), None) if self.state.prompt.is_none() => {
						self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
							item: item.clone(),
							effect: effect.clone(),
							players: Vec::new(),
							left: 0,
							split: Vec::new(),
							only: vec![source],
						})));
						return false;
					}
					(Some((_, mech)), Some(true)) => mech.card_id(),
					_ => token.card_id(),
				};
				// rules: token.double. "Once each turn, if you would play a token unit while I'm at
				// a battlefield, you may play that token and an additional copy of it instead."
				let doubler = (count > 0 && token.card_type == CardType::Unit)
					.then(|| {
						board_units(self.pool, &self.state)
							.into_iter()
							.find(|unit| {
								let object = self.state.object(*unit);
								object.controller == player
									&& matches!(object.zone, Zone::Battlefield(_))
									&& effective_card(self.pool, &self.state, *unit)
										.is_some_and(|card| card.has_keyword(Keyword::DoubleTokens))
									&& !self
										.state
										.player(player)
										.this_turn
										.used
										.contains(&(*unit, DOUBLE_TOKEN_USE))
							})
					})
					.flatten();
				if let Some(doubler) = doubler {
					self.state
						.player_mut(player)
						.this_turn
						.used
						.push((doubler, DOUBLE_TOKEN_USE));
				}
				let count = (count + u32::from(doubler.is_some())).min(MOST_ON_BOARD as u32);
				let enters = vec![exhausted; count as usize];
				// rules: token.place. No place named: its base or a battlefield it controls,
				// asked for each token when there is a choice.
				if *choose
					&& !*here
					&& !*there
					&& !enters.is_empty()
					&& self.state.prompt.is_none()
					&& token_places(self.pool, &self.state, item).len() > 1
				{
					self.state.prompt = Some(Prompt::Token(Box::new(TokenPlacing {
						item: item.clone(),
						token: card,
						exhausted: enters,
						ready_first: *ready_first,
						to_ready: Vec::new(),
						doubler,
					})));
				} else {
					let first = self.state.objects.len() as u32;
					for exhausted in enters {
						self.create_token(player, card.clone(), location, exhausted);
					}
					for token in first..first + count.min(*ready_first) {
						self.ready_by_effect(player, ObjectId(token));
					}
				}
			}
			Effect::Ready { target: kind } => {
				let controller = item.controller;
				ignored = self.on_target(item, *kind, |this, target| {
					this.ready_by_effect(controller, target);
				})
			}
			// rules: effect.unit-gear.
			Effect::UnitGear { target: kind } => {
				let source = item.card;
				ignored = self.on_target(item, *kind, |this, target| {
					this.stop_unit_gear(source);
					if this.state.object(target).attached_to.is_some() {
						this.detach(target);
					}
					this.state.object_mut(target).unit_by = Some(source);
					let card = this.state.object(target).card.clone();
					this.events.push(Event::BecameUnit {
						object: target,
						card,
						unit: true,
					});
				})
			}
			// rules: attachment.detach.
			Effect::Detach {
				target: kind,
				may,
				to_me,
			} => match self.effect_target(item, *kind) {
				None => ignored = true,
				Some(target) => {
					let gear = detach_choices(self.pool, &self.state, target, *kind);
					match gear.as_slice() {
						[] => {}
						[only] if !*may => self.take_gear(*only, to_me.then_some(item.card)),
						_ => {
							self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
								item: item.clone(),
								effect: effect.clone(),
								players: Vec::new(),
								left: 0,
								split: Vec::new(),
								only: Vec::new(),
							})));
						}
					}
				}
			},
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}
