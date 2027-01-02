//! Effects that do one thing: Might, buffs, keywords and Empower.

use super::*;

impl Ctx<'_> {
	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_might(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			Effect::Might {
				amount,
				target: kind,
				..
			} if *amount >= 0 => {
				ignored = self.on_target(item, *kind, |this, target| {
					this.state.object_mut(target).add_might(i64::from(*amount));
					this.events.push(Event::Buffed {
						unit: target,
						amount: amount.unsigned_abs(),
						until: Until::Turn,
					});
				})
			}
			// rules: effect.might-of. "+Might equal to its Might": the unit `of` is bound first
			// (`it` may have died since: its last Might, without auras), the one given it second.
			Effect::DoubleMight {
				target: kind,
				of: Some(of),
			} => {
				let source = if *of == TargetKind::IT {
					item.target
				} else {
					self.effect_target(item, *of)
				};
				match (source, self.effect_target(&item.second(), *kind)) {
					(Some(source), Some(target)) => {
						let amount = might(self.pool, &self.state, source);
						self.state.object_mut(target).add_might(i64::from(amount));
						self.events.push(Event::Buffed {
							unit: target,
							amount,
							until: Until::Turn,
						});
					}
					_ => ignored = true,
				}
			}
			Effect::DoubleMight {
				target: kind,
				of: None,
			} => {
				ignored = self.on_target(item, *kind, |this, target| {
					let amount = might(this.pool, &this.state, target);
					this.state.object_mut(target).add_might(i64::from(amount));
					this.events.push(Event::Buffed {
						unit: target,
						amount,
						until: Until::Turn,
					});
				})
			}
			Effect::RemoveBuff { target: kind } => {
				let unit = self.effect_target(item, *kind);
				match unit {
					Some(unit) if self.state.object(unit).buffed => self.spend_buff(unit),
					_ => ignored = true,
				}
			}
			Effect::BaseMight {
				amount,
				target: kind,
			} => {
				let amount = self.amount(item, amount).unwrap_or(0);
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state.object_mut(unit).base_might = Some(amount);
					let might = might(this.pool, &this.state, unit);
					this.events.push(Event::BaseMightSet { unit, might });
				})
			}
			Effect::Disempower { target: kind } => {
				ignored = self.on_target(item, *kind, |this, object| {
					this.disempower(object);
				})
			}
			Effect::Empower { target: kind } => {
				// rules: keyword.empower. Only while the source (or the target) is still that
				// object.
				let object = match *kind {
					TargetKind::ME => Some(item.card),
					kind => self.effect_target(item, kind),
				};
				match object.filter(|object| self.state.object(*object).zone.is_board()) {
					Some(object) => {
						let was = self.state.object(object).empowered;
						// rules: keyword.empower-thrice.
						if was && empower_again(self.pool, &self.state, object) {
							self.state.object_mut(object).empowered_more += 1;
						}
						self.state.object_mut(object).empowered = true;
						self.events.push(Event::Empowered { object });
						// "When you empower something else, empower me." (`ven-151-166`)
						self.you_did_except(item.controller, When::YOU_EMPOWER_OTHER, object);
						// rules: trigger.empowered.
						if !was {
							self.queue_triggers(object, When::BECOMES_EMPOWERED);
						}
					}
					None => ignored = true,
				}
			}
			Effect::Might {
				amount,
				target: kind,
				minimum,
			} => {
				// rules: effect.might-more. "it gives an additional -1 Might" to a unit it chooses.
				let chosen = *kind != TargetKind::ME && *kind != TargetKind::IT;
				let more = chosen
					&& controls_keyword(
						self.pool,
						&self.state,
						item.controller,
						Keyword::ChosenMinusMightMore,
					);
				let amount = amount.unsigned_abs() + u32::from(more);
				let controller = item.controller;
				ignored = self.on_target(item, *kind, |this, target| {
					if this.spurned(item, target) {
						return;
					}
					// "To a minimum of N Might": no more than what leaves it N.
					let amount = if *minimum > 0 {
						let room = might(this.pool, &this.state, target).saturating_sub(*minimum);
						amount.min(room)
					} else {
						amount
					};
					this.state.object_mut(target).add_might(-i64::from(amount));
					this.events.push(Event::Weakened {
						unit: target,
						amount,
						until: Until::Turn,
					});
					if amount > 0 {
						// "When you reduce the Might of an enemy unit" (rules: trigger.by-you).
						this.happened_by(On::YouWeaken, &[target], Some(controller));
					}
				})
			}
			Effect::GiveKeywords {
				keywords,
				target: kind,
				lasting,
				cost_changes,
				prohibitions,
				triggers,
				activated,
				amount,
				mine,
			} => {
				// "my keywords": the source's, as it has them now.
				let own: Vec<String> = match mine {
					true => effective_card(self.pool, &self.state, item.card)
						.map(|card| card.keywords.clone())
						.unwrap_or_default(),
					false => Vec::new(),
				};
				ignored = self.on_target(item, *kind, |this, unit| {
					// "[Assault] this turn equal to its Might": the value, read now.
					let mut keywords: Vec<String> = match amount {
						Some(amount) => {
							let value = this.amount(item, amount).unwrap_or(0);
							keywords
								.iter()
								.map(|keyword| format!("{keyword}:{value}"))
								.collect()
						}
						None => keywords.clone(),
					};
					keywords.extend(own);
					let keywords = &keywords;
					let object = this.state.object_mut(unit);
					// "Give it [Temporary].": no end; otherwise this turn.
					let (given, granted) = if *lasting {
						(&mut object.keywords, &mut object.grant)
					} else {
						(&mut object.turn_keywords, &mut object.turn_grant)
					};
					let room = MOST_KEYWORDS.saturating_sub(given.len());
					given.extend(keywords.iter().take(room).cloned());
					// rules: cost.change. Cost changes given with them last as long.
					granted.cost_changes.extend(cost_changes.iter().cloned());
					// rules: prohibition. "It can't be chosen … this turn."
					granted.prohibitions.extend(prohibitions.iter().cloned());
					// rules: ability.granted. "This turn, that unit has "When I conquer, …"".
					granted.triggers.extend(triggers.iter().cloned());
					granted.activated.extend(activated.iter().cloned());
					this.events
						.push(if keywords.is_empty() && prohibitions.is_empty() {
							Event::Promised {
								player: item.controller,
								unit: Some(unit),
								effect: Box::new(effect.clone()),
							}
						} else {
							Event::KeywordsGiven {
								unit,
								keywords: keywords.clone(),
								prohibitions: prohibitions.iter().map(|given| given.cant).collect(),
								until: if *lasting {
									Until::Lasting
								} else {
									Until::Turn
								},
							}
						});
				})
			}
			// rules: effect.double-keyword. As much again this turn as it has now.
			Effect::DoubleKeyword {
				keyword,
				target: kind,
			} => {
				ignored = self.on_target(item, *kind, |this, unit| {
					let value = effective_card(this.pool, &this.state, unit)
						.map_or(0, |card| card.keyword_value(*keyword));
					if value > 0 {
						let given = vec![format!("{}:{value}", keyword.name())];
						this.state
							.object_mut(unit)
							.turn_keywords
							.extend(given.iter().cloned());
						this.events.push(Event::KeywordsGiven {
							unit,
							keywords: given,
							prohibitions: Vec::new(),
							until: Until::Turn,
						});
					}
				})
			}
			// rules: target.less-might. Checked again as it resolves.
			// rules: effect.might-to.
			Effect::MightTo { target, from } => {
				let first = self.effect_target(item, *target);
				let second = self.effect_target(&item.second(), *from);
				match (first, second) {
					(Some(first), Some(second)) if first != second => {
						let gap = might(self.pool, &self.state, second).saturating_sub(might(
							self.pool,
							&self.state,
							first,
						));
						if gap > 0 {
							self.state.object_mut(first).add_might(i64::from(gap));
							self.events.push(Event::Buffed {
								unit: first,
								amount: gap,
								until: Until::Turn,
							});
						}
					}
					_ => ignored = true,
				}
			}
			Effect::SwapMight { target } => {
				let first = self.effect_target(item, *target);
				let second = self.effect_target(&item.second(), *target);
				match (first, second) {
					(Some(first), Some(second))
						if first != second
							&& self.state.object(first).zone == self.state.object(second).zone =>
					{
						// Both Mights are read before either changes.
						let (a, b) = (
							might(self.pool, &self.state, first) as i32,
							might(self.pool, &self.state, second) as i32,
						);
						self.state.object_mut(first).add_might(i64::from(b - a));
						self.state.object_mut(second).add_might(i64::from(a - b));
						self.events.push(Event::MightsSwapped {
							first,
							second,
							first_might: b as u32,
							second_might: a as u32,
						});
					}
					_ => ignored = true,
				}
			}
			Effect::Weaponmaster { target: kind } => {
				// rules: keyword.weaponmaster. The unit must still be on the board, and the cost
				// is paid now (its controller chooses how to pay the Power); otherwise nothing
				// happens.
				let unit = item.card;
				let player = item.controller;
				let gear = self
					.effect_target(item, *kind)
					.filter(|_| self.state.object(unit).zone.is_board());
				// Its Equip ability is paid as one is, [A] less, with every other cost it has
				// ("Kill a friendly unit", "Spend 1 XP"; rule 821.1.c).
				let equip = gear.and_then(|gear| {
					activated_abilities(self.pool, &self.state, gear)
						.iter()
						.position(|ability| matches!(ability.effect, Effect::Equip { .. }))
						.map(|index| (gear, index as u8))
				});
				ignored = true;
				// Equipment without an Equip ability costs nothing.
				if let Some(gear) = gear
					&& equip.is_none()
				{
					let paid = Paid::Equip { gear, unit };
					ignored = false;
					self.pay_resolving(item, 0, Vec::new(), Vec::new(), false, paid);
				}
				if let Some((gear, index)) = equip {
					self.state.weaponmaster = Some((gear, unit));
					let activation = Activation {
						player,
						source: gear,
						index,
						targets: vec![Some(unit)],
						chosen_player: None,
						cost_cards: Vec::new(),
					};
					let ability =
						activated_abilities(self.pool, &self.state, gear)[index as usize].clone();
					let (cards, needed) = cost_card_pool(self.pool, &self.state, player, &ability);
					let payable = self.state.player(player).xp >= ability.xp
						&& cards.len() as u32 >= needed
						&& activate_cost(self.pool, &self.state, player, gear, index, [unit])
							.is_some_and(|cost| affordable(self.pool, &self.state, player, &cost));
					if payable {
						ignored = false;
						self.advance_activation(activation);
					} else {
						self.state.weaponmaster = None;
					}
				}
			}
			Effect::GiveBuff { target: kind } => {
				let unit = self
					.effect_target(item, *kind)
					.filter(|unit| is_unit(self.pool, &self.state, *unit));
				match unit {
					// rules: buff. One buff at most: buffing a buffed unit does nothing.
					Some(unit) if !self.state.object(unit).buffed => {
						self.state.object_mut(unit).buffed = true;
						self.events.push(Event::BuffGiven { unit });
						// "When you buff a friendly unit" (rules: trigger.buffed).
						if self.state.object(unit).controller == item.controller {
							self.happened(On::Buffed, &[unit]);
						}
					}
					// rules: buff.many. "I can have any number of buffs."
					Some(unit)
						if effective_card(self.pool, &self.state, unit)
							.is_some_and(|card| card.has_keyword(Keyword::ManyBuffs)) =>
					{
						self.state.object_mut(unit).buffs_more += 1;
						self.events.push(Event::BuffGiven { unit });
						if self.state.object(unit).controller == item.controller {
							self.happened(On::Buffed, &[unit]);
						}
					}
					Some(_) => {}
					None => ignored = true,
				}
			}
			Effect::BuffsGiveMore { amount } => {
				self.state.player_mut(item.controller).this_turn.buff_bonus += amount;
			}
			// "+Might equal to that spell's Energy cost": `from` is read even once it has left.
			Effect::MightFrom {
				from,
				value,
				target: kind,
			} => {
				let from = if *from == TargetKind::IT {
					item.target
				} else {
					self.effect_target(item, *from)
				};
				let amount = from
					.and_then(|from| self.pool.get(&self.state.object(from).card))
					.map(|card| match value {
						crate::cards::ShownValue::Might => card.might.unwrap_or(0),
						crate::cards::ShownValue::Power => card.power_cost,
						crate::cards::ShownValue::Energy => card.energy_cost,
					});
				match (amount, self.effect_target(&item.second(), *kind)) {
					(Some(amount), Some(target)) => {
						self.state.object_mut(target).add_might(i64::from(amount));
						self.events.push(Event::Buffed {
							unit: target,
							amount,
							until: Until::Turn,
						});
					}
					_ => ignored = true,
				}
			}
			// rules: effect.might-by.
			Effect::MightBy {
				amount,
				target: kind,
			} => match (self.amount(item, amount), self.effect_target(item, *kind)) {
				(Some(amount), Some(target)) => {
					self.state.object_mut(target).add_might(i64::from(amount));
					self.events.push(Event::Buffed {
						unit: target,
						amount,
						until: Until::Turn,
					});
				}
				_ => ignored = true,
			},
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}
