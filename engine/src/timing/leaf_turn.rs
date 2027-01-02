//! Effects that do one thing: the turn and the game: points, XP, legends, waiting instructions.

use super::*;
use crate::Phase;

impl Ctx<'_> {
	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_turn(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			// rules: trigger.conquer-effects.
			Effect::ConquerEffects => {
				let here = item.here.or_else(|| {
					self.state
						.battlefields
						.iter()
						.position(|battlefield| battlefield.object == item.card)
						.map(|index| index as u8)
						.or_else(|| battlefield_of(&self.state, item.card))
				});
				match here {
					Some(index) => {
						let location = Location::Battlefield(index);
						// rule 383.4.g.2: nothing conquered, so "conquer effects trigger an
						// additional time" does not apply.
						self.state.conquer_activated = true;
						for unit in units_of_at(self.pool, &self.state, item.controller, location) {
							self.queue_triggers(unit, When::CONQUER);
						}
						self.state.conquer_activated = false;
					}
					None => ignored = true,
				}
			}
			Effect::UnitsEnterReady => {
				self.state
					.player_mut(item.controller)
					.this_turn
					.units_enter_ready = true;
			}
			Effect::ExtraTurn => self.state.extra_turns.push(item.controller),
			// rules: win.effect.
			Effect::WinGame => self.declare_winner(item.controller),
			Effect::Score { points } => {
				self.gain_points(item.controller, *points, PointReason::Effect);
			}
			Effect::GainXp { amount } => {
				let player = self.state.player_mut(item.controller);
				player.xp += amount;
				player.this_turn.xp_gained += amount;
				let total = player.xp;
				self.events.push(Event::XpGained {
					player: item.controller,
					amount: *amount,
					total,
				});
			}
			// rules: effect.ready-legend.
			Effect::ExhaustLegend => {
				let legends: Vec<ObjectId> = self
					.state
					.player(item.controller)
					.legend_zone
					.iter()
					.copied()
					.filter(|legend| !self.state.object(*legend).exhausted)
					.collect();
				ignored = legends.is_empty();
				self.exhaust_said(&legends);
			}
			// Asked as modes when its trigger goes on the chain.
			Effect::ChooseLegend => ignored = true,
			// rules: effect.add-legend. Only while its source is still on the board.
			Effect::AddLegend { card } => {
				let player = item.controller;
				if self.state.object(item.card).zone.is_board()
					&& self.pool.get(card).is_some()
					&& self.state.player(player).legend_zone.len() < MOST_ON_BOARD
				{
					let id = ObjectId(self.state.objects.len() as u32);
					let mut legend = crate::state::GameObject::new(
						id,
						card.clone(),
						player,
						player,
						Zone::LegendZone(player),
					);
					legend.chosen_by = Some(item.card);
					self.state.objects.push(legend.shared());
					self.state.player_mut(player).legend_zone.push(id);
					self.events.push(Event::LegendAdded {
						player,
						object: id,
						card: card.clone(),
					});
				} else {
					ignored = true;
				}
			}
			// rules: effect.ready-legend.
			Effect::ReadyLegend => {
				let legends: Vec<ObjectId> = self
					.state
					.player(item.controller)
					.legend_zone
					.iter()
					.copied()
					.filter(|legend| self.state.object(*legend).exhausted)
					.collect();
				// One that is ready already stays ready: its instruction is done (rule 416.1.c).
				ignored = self.state.player(item.controller).legend_zone.is_empty();
				for legend in legends {
					self.state.object_mut(legend).exhausted = false;
					self.events.push(Event::Readied { unit: legend });
				}
			}
			Effect::Later { at, .. } => {
				if *at == Moment::ItDamaged && item.target.is_some() {
					self.events.push(Event::Promised {
						player: item.controller,
						unit: item.target,
						effect: Box::new(effect.clone()),
					});
				}
				// Waits whole: `fire_later` takes the instruction out when its moment comes.
				self.waits_later(PendingTrigger {
					source: item.card,
					controller: item.controller,
					effect: effect.clone(),
					optional: false,
					here: None,
					it: item.target,
					targets: Vec::new(),
					chosen_player: item.chosen_player,
				});
			}
			// rules: trigger.reflexive. A new ability, put on the chain after this one.
			Effect::DoThis { effect, optional } => {
				let it = self.effect_target(item, TargetKind::IT);
				// "Empower it" with nothing played before: no ability is made.
				if it.is_none() && effect.target() == Some(TargetKind::IT) {
					return false;
				}
				self.triggers(PendingTrigger {
					source: item.card,
					controller: item.controller,
					effect: (**effect).clone(),
					optional: *optional,
					here: item.here,
					it,
					targets: Vec::new(),
					chosen_player: item.chosen_player,
				});
			}
			// "At end of turn" made once the Ending Phase has begun is not made (rule
			// 359.3.e.16).
			Effect::AtEndOfTurn { .. }
				if matches!(self.state.turn.phase, Phase::Ending | Phase::Expiration) => {}
			Effect::AtEndOfTurn { effect } => {
				// "It" stays the unit chosen before (the last target).
				// rules: effect.killed-count. "That many" is counted now.
				let mut later = (**effect).clone();
				self.freeze(item, &mut later);
				// "Play that many Bomb tokens to a single battlefield" with none killed: no
				// battlefield to choose.
				if let Effect::AtBattlefield { effect, .. } = &later
					&& matches!(
						**effect,
						Effect::Times {
							count: Amount::Fixed(0),
							..
						}
					) {
					return ignored;
				}
				// "Kill it at end of turn.": nothing on the board says so.
				if later.target_kind() == Some(TargetKind::IT)
					&& let Some(unit) = item.target
				{
					self.events.push(Event::Promised {
						player: item.controller,
						unit: Some(unit),
						effect: Box::new(Effect::AtEndOfTurn {
							effect: Box::new(later.clone()),
						}),
					});
				}
				self.waits_later(PendingTrigger {
					source: item.card,
					controller: item.controller,
					effect: later,
					optional: false,
					here: None,
					it: item.target,
					targets: Vec::new(),
					chosen_player: item.chosen_player,
				});
			}
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}
