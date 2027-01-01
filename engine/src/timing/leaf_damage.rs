//! Effects that do one thing: damage, prevention, healing, kills and stuns.

use super::*;

impl Ctx<'_> {
	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_damage(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			Effect::Deal {
				amount: Amount::MightOf { might_of: from },
				target,
			} => {
				// With `might_of: me` the item's target is the one hit; otherwise the unit
				// dealing the damage is `target` and the one hit `target2` (as `bind` gives them).
				let (source, victim) = if *from == TargetKind::ME {
					(
						self.effect_target(item, TargetKind::ME),
						self.effect_target(item, *target),
					)
				} else {
					(
						self.effect_target(item, *from),
						self.effect_target(&item.second(), *target),
					)
				};
				match (source, victim) {
					(Some(source), Some(victim)) => {
						let amount = might(self.pool, &self.state, source);
						self.effect_damage(item, victim, amount);
					}
					_ => ignored = true,
				}
			}
			// rules: keyword.value. The unit read is `target`, the one hit `target2` (as `bind`
			// gives them).
			Effect::Deal {
				amount: Amount::KeywordOf {
					keyword_of: from,
					keyword,
				},
				target,
			} if *from != TargetKind::ME => {
				let source = self.effect_target(item, *from);
				let victim = self.effect_target(&item.second(), *target);
				match (source, victim) {
					(Some(source), Some(victim)) => {
						let amount = effective_card(self.pool, &self.state, source)
							.map_or(0, |card| card.keyword_value(*keyword));
						self.effect_damage(item, victim, amount);
					}
					_ => ignored = true,
				}
			}
			// The gear read is `target`, the unit hit `target2` (as `bind` gives them).
			Effect::Deal {
				amount: Amount::EnergyCost { energy_cost: from },
				target,
			} if from.what == Chooses::Gear => {
				let source = self.effect_target(item, *from);
				let victim = self.effect_target(&item.second(), *target);
				match (source, victim) {
					(Some(source), Some(victim)) => {
						let amount = cost_card(self.pool, &self.state, source)
							.map_or(0, |card| card.energy_cost);
						self.effect_damage(item, victim, amount);
					}
					_ => ignored = true,
				}
			}
			Effect::Deal {
				amount,
				target: kind,
			} => {
				match self.effect_target(item, *kind) {
					Some(target) => {
						let amount = self.amount(item, amount).unwrap_or(0);
						self.effect_damage(item, target, amount);
					}
					None => ignored = true, // mistargeted: the instruction is Ignored
				}
			}
			// rules: trigger.seen. From its deck or its trash, where it was seen.
			Effect::BanishSelf => {
				let card = became(&self.state, item.card);
				if matches!(
					self.state.object(card).zone,
					Zone::MainDeck(_) | Zone::Trash(_)
				) {
					self.put(card, PutTo::Banishment, item.controller);
				} else {
					ignored = true;
				}
			}
			Effect::KillSelf => {
				// rules: keyword.temporary. Only if the source is still that permanent; an
				// Equipment only while unattached ("If this is unattached, kill it", `sfd-186-221`).
				let source = self.state.object(item.card);
				if source.zone.is_board() && source.attached_to.is_none() {
					self.kill(item.card);
				} else {
					ignored = true;
				}
			}
			Effect::Stun { target: kind } => {
				let controller = item.controller;
				ignored = self.on_target(item, *kind, |this, target| {
					if this.spurned(item, target) {
						return;
					}
					// rule 424.1.a.1: a stunned unit cannot be stunned again, and nothing
					// triggers.
					if this.state.object(target).stunned {
						return;
					}
					this.state.object_mut(target).stunned = true;
					this.events.push(Event::Stunned { unit: target });
					// "When you [Stun] an enemy unit" (rules: trigger.by-you).
					this.happened_by(On::YouStun, &[target], Some(controller));
				})
			}
			Effect::Kill { target: kind } => {
				let controller = item.controller;
				ignored = self.on_target(item, *kind, |this, target| {
					this.kill(target);
					// rules: effect.killed-count. "Play that many Bomb tokens".
					this.state.player_mut(controller).this_turn.noted.killed += 1;
				})
			}
			Effect::Heal { target: kind } => {
				ignored = self.on_target(item, *kind, |this, unit| {
					let object = this.state.object_mut(unit);
					object.damage = 0;
					object.damaged_by = 0;
					this.events.push(Event::Healed { unit });
				})
			}
			// rules: replacement.die. Kept on the unit until it would die or the turn ends.
			Effect::InsteadOfDying {
				target: kind,
				effect,
			} => {
				let (source, controller) = (item.card, item.controller);
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state
						.object_mut(unit)
						.shields
						.push(crate::state::Shield {
							source,
							controller,
							instead: (**effect).clone(),
						});
					this.events.push(Event::Shielded { unit });
				})
			}
			// rules: damage.double.
			Effect::DoubleDamage { target: kind } => {
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state.object_mut(unit).double_damage = true;
				})
			}
			// rules: damage.prevent-next.
			Effect::Prevent {
				amount: 0,
				target: kind,
			} => {
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state.object_mut(unit).prevent_next = true;
				})
			}
			Effect::Prevent {
				amount,
				target: kind,
			} => {
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state.object_mut(unit).prevent += *amount;
				})
			}
			Effect::KillWeaker { than, target } => {
				let first = self.effect_target(item, *than);
				let second = self.effect_target(&item.second(), *target);
				match (first, second) {
					(Some(first), Some(second))
						if might(self.pool, &self.state, second)
							< might(self.pool, &self.state, first) =>
					{
						self.kill(second);
					}
					_ => ignored = true,
				}
			}
			// rules: damage.split.
			// A spell deals its own amount: no unit deals it.
			Effect::Split {
				from,
				amount: Some(amount),
				..
			} if *from == TargetKind::ME => {
				let amount = self.split_amount(item, *amount);
				self.split_step(item, effect, amount, Vec::new());
			}
			Effect::Split { from, amount, .. } => match self.effect_target(item, *from) {
				Some(source) => {
					let amount = amount.unwrap_or_else(|| might(self.pool, &self.state, source));
					let amount = self.split_amount(item, amount);
					self.split_step(item, effect, amount, Vec::new());
				}
				None => ignored = true,
			},
			// rules: trigger.if-kills. Waits for the next cleanup.
			Effect::IfKillsIt { effect } => {
				self.state.if_kills.push(PendingTrigger {
					source: item.card,
					controller: item.controller,
					effect: (**effect).clone(),
					optional: false,
					here: None,
					it: item.target,
					targets: Vec::new(),
					chosen_player: item.chosen_player,
				});
			}
			Effect::PreventSpellDamage => {
				self.state
					.player_mut(item.controller)
					.this_turn
					.spell_damage_prevented = true;
			}
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}
