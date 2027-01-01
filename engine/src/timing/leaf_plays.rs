//! Effects that do one thing: plays by an effect, counters, runes and Power, costs.

use super::*;
use crate::state::Picking;

impl Ctx<'_> {
	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_plays(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			Effect::CantPlay { spells, who } => {
				for opponent in self.state.players.iter_mut() {
					if who.fits(opponent.id, item.controller) {
						if *spells {
							opponent.this_turn.cant_play_spells = true;
						} else {
							opponent.this_turn.cant_play_cards = true;
						}
					}
				}
				self.events.push(Event::Promised {
					player: item.controller,
					unit: None,
					effect: Box::new(effect.clone()),
				});
			}
			Effect::FreeHides => {
				self.state.player_mut(item.controller).this_turn.free_hides = true;
			}
			Effect::Counter {
				target: kind,
				to_hand,
				unless_pays,
				chooses,
			} => {
				let (kind, player, source) = (*kind, item.controller, item.card);
				let (to_hand, energy) = (*to_hand, *unless_pays);
				// rules: counter.chooses-only. The spell is the second target.
				let item = &match chooses {
					Some(_) => item.second(),
					None => item.clone(),
				};
				ignored = self.on_target(item, kind, |this, spell| {
					// rules: counter.unless. Its controller may pay to keep it.
					let owner = this
						.state
						.chain
						.iter()
						.rfind(|other| other.card == spell)
						.map(|other| other.controller);
					match owner {
						Some(owner)
							if energy > 0
								&& energy_available(this.pool, &this.state, owner) >= energy =>
						{
							this.state.prompt = Some(Prompt::Unless(crate::state::Unless {
								player: owner,
								source,
								spell,
								kind,
								by: player,
								energy,
								to_hand,
							}));
						}
						_ => this.counter(spell, kind, player, to_hand),
					}
				})
			}
			Effect::Play { target: kind, .. } => {
				let Some(how) = self.how_played(item, effect) else {
					return false;
				};
				ignored = !self.play_by_effect(item, *kind, how);
			}
			// rules: effect.ready-runes. Asked how many ("up to") and of which domains, when it
			// matters: one mode per answer, the most runes first.
			Effect::ReadyRunes {
				count: Some(count),
				up_to,
				domains,
			} if domains.is_empty() => {
				let player = item.controller;
				let exhausted = self.exhausted_runes(player);
				let most = (exhausted.len() as u32).min(*count);
				let fewest = if *up_to { 1 } else { most };
				let mut modes: Vec<Effect> = (fewest..=most)
					.rev()
					.flat_map(|count| {
						rune_mixes(&exhausted, count as usize)
							.into_iter()
							.map(move |domains| Effect::ReadyRunes {
								count: Some(count),
								up_to: false,
								domains,
							})
					})
					.collect();
				if most == 0 {
					ignored = true;
				} else if !*up_to && modes.len() == 1 {
					for (rune, _) in exhausted.into_iter().take(most as usize) {
						self.ready_rune(rune);
					}
				} else {
					if *up_to {
						modes.push(Effect::Then { steps: Vec::new() });
					}
					self.state.prompt = Some(Prompt::Pick(Box::new(Picking {
						item: item.clone(),
						player,
						modes,
						amounts: false,
					})));
				}
			}
			Effect::ReadyRunes { count, domains, .. } => {
				let mut left = domains.clone();
				let runes: Vec<ObjectId> = self
					.exhausted_runes(item.controller)
					.into_iter()
					.filter(|(_, domain)| {
						count.is_none()
							|| left
								.iter()
								.position(|wanted| Some(*wanted) == *domain)
								.map(|at| left.remove(at))
								.is_some()
					})
					.map(|(rune, _)| rune)
					.collect();
				if runes.is_empty() {
					ignored = true;
				}
				for rune in runes {
					self.ready_rune(rune);
				}
			}
			Effect::PlayAnywhere => {
				self.state
					.player_mut(item.controller)
					.this_turn
					.play_anywhere = true;
			}
			// rules: effect.recycle-runes.
			Effect::RecycleRunes { one: false } => {
				let player = item.controller;
				let runes: Vec<ObjectId> = self
					.state
					.player(player)
					.base
					.iter()
					.copied()
					.filter(|rune| card_type(self.pool, &self.state, *rune) == Some(CardType::Rune))
					.collect();
				for rune in runes {
					self.recycle_rune(player, rune);
				}
			}
			// rules: effect.recycle-rune. Asked which one when they differ.
			Effect::RecycleRunes { one: true } => {
				match rune_choices(self.pool, &self.state, item.controller).as_slice() {
					[] => ignored = true,
					[only] => self.recycle_rune(item.controller, *only),
					_ => {
						self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
							item: item.clone(),
							effect: Effect::RecycleRunes { one: true },
							players: Vec::new(),
							left: 0,
							split: Vec::new(),
							only: Vec::new(),
						})));
					}
				}
			}
			// rules: cost.next.
			Effect::NextCostsLess {
				energy,
				power,
				play,
				this_turn,
				keywords,
			} => {
				let next = crate::state::NextCost {
					energy: *energy,
					power: power.clone(),
					play: *play,
					keywords: keywords.clone(),
				};
				let player = self.state.player_mut(item.controller);
				if *this_turn {
					player.this_turn.next_costs.push(next);
				} else {
					player.next_costs.push(next);
				}
			}
			Effect::Add {
				energy,
				power,
				only,
			} => {
				let more = gold_adds_more(self.pool, &self.state, item.card, item.controller);
				let energy = *energy + u32::from(more);
				let pool = &mut self.state.player_mut(item.controller).rune_pool;
				add_to_pool(pool, energy, power, *only);
				self.events.push(Event::Added {
					player: item.controller,
					energy,
					power: power.clone(),
					only: *only,
				});
			}
			Effect::Channel { count, exhausted } => {
				self.channel(item.controller, *count, *exhausted);
			}
			Effect::Replay { cost, by_target } => {
				// "Its controller may play this spell again": of the unit it chose.
				let player = match by_target {
					true => item
						.chosen()
						.flatten()
						.next()
						.map(|unit| self.state.object(became(&self.state, unit)).controller),
					false => Some(item.controller),
				};
				match player {
					Some(player)
						if item.ability.is_none()
							&& self.state.object(item.card).zone == Zone::Chain =>
					{
						self.state.replays.push((player, item.card, *cost));
					}
					_ => ignored = true,
				}
			}
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}

impl Ctx<'_> {
	/// The exhausted runes of `player`, with their domains.
	fn exhausted_runes(&self, player: PlayerId) -> Vec<(ObjectId, Option<Domain>)> {
		self.state
			.player(player)
			.base
			.iter()
			.copied()
			.filter(|id| {
				card_type(self.pool, &self.state, *id) == Some(CardType::Rune)
					&& self.state.object(*id).exhausted
			})
			.map(|id| (id, rune_domain(self.pool, &self.state, id)))
			.collect()
	}

	fn ready_rune(&mut self, rune: ObjectId) {
		self.state.object_mut(rune).exhausted = false;
		self.events.push(Event::Readied { unit: rune });
	}
}

/// The ways to choose `count` of `runes` that differ by their domains; one empty way when
/// there is nothing to choose.
fn rune_mixes(runes: &[(ObjectId, Option<Domain>)], count: usize) -> Vec<Vec<Domain>> {
	let mut kinds: Vec<(Domain, usize)> = Vec::new();
	for (_, domain) in runes {
		let Some(domain) = domain else {
			return vec![Vec::new()];
		};
		match kinds.iter_mut().find(|(kind, _)| kind == domain) {
			Some((_, number)) => *number += 1,
			None => kinds.push((*domain, 1)),
		}
	}
	let mut mixes: Vec<Vec<Domain>> = vec![Vec::new()];
	for (at, (domain, number)) in kinds.iter().enumerate() {
		let after: usize = kinds[at + 1..].iter().map(|(_, number)| number).sum();
		mixes = mixes
			.into_iter()
			.flat_map(|mix| {
				let most = (count - mix.len()).min(*number);
				let fewest = (count - mix.len()).saturating_sub(after).min(most);
				(fewest..=most).rev().map(move |taken| {
					let mut mix = mix.clone();
					mix.extend(std::iter::repeat_n(*domain, taken));
					mix
				})
			})
			.collect();
	}
	if mixes.len() == 1 {
		return vec![Vec::new()];
	}
	mixes
}
