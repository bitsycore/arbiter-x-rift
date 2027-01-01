//! Effects that do one thing: cards that change zone: draws, discards, reveals, digs, `put`.

use super::*;

impl Ctx<'_> {
	/// The opponent whose deck "each opponent's Main Deck" is: the next one with a card there
	/// (rules: effect.dig-opponent).
	pub(super) fn opponents_deck(&self, player: PlayerId) -> Option<PlayerId> {
		self.state.turn_order.iter().copied().find(|other| {
			*other != player
				&& !self.state.player(*other).conceded
				&& !self.state.player(*other).main_deck.is_empty()
		})
	}

	/// The instructions of this family (`execute_leaf` sends them here); `true` if Ignored.
	pub(super) fn leaf_cards(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		let mut ignored = false;
		match effect {
			Effect::Draw { count } => self.draw(item.controller, *count),
			// rules: effect.return-champion.
			Effect::ReturnChampion => {
				let player = item.controller;
				let state = self.state.player(player);
				let champion = state.chosen_champion.clone();
				let found = state
					.trash
					.iter()
					.copied()
					.find(|card| Some(&self.state.object(*card).card) == champion.as_ref())
					.filter(|_| state.champion_zone.is_empty());
				match found {
					Some(card) => {
						let name = self.state.object(card).card.clone();
						self.move_object(card, Zone::ChampionZone(player), Position::Bottom);
						self.events.push(Event::Put {
							object: card,
							card: name,
							player,
							to: crate::cards::PutTo::ChampionZone,
						});
					}
					None => ignored = true,
				}
			}
			Effect::Burn { count, unit: None } => self.burn(item.controller, *count),
			// rules: burn.unit. "When you burn a unit this way, do this: …".
			Effect::Burn {
				count,
				unit: Some(effect),
			} => {
				let player = item.controller;
				for _ in 0..*count {
					let events = self.events.len();
					self.burn(player, 1);
					let burned = self.events[events..].iter().find_map(|event| match event {
						Event::Burned { card, .. } => self.pool.get(card),
						_ => None,
					});
					let Some(unit) = burned.filter(|card| card.card_type == CardType::Unit) else {
						continue;
					};
					self.state.player_mut(player).this_turn.noted.burned_might =
						unit.might.unwrap_or(0);
					self.each_player(item, effect, vec![player]);
					if self.state.prompt.is_some() {
						break;
					}
				}
			}
			Effect::Predict { count } => {
				// Predict N (rule 437): each of the top N cards, from the top, recycled or kept;
				// an empty deck means nothing to look at, no Burn Out.
				let player = item.controller;
				let count = self.amount(item, count).unwrap_or(0);
				let cards: Vec<ObjectId> = self
					.state
					.player(player)
					.main_deck
					.iter()
					.take(count as usize)
					.copied()
					.collect();
				if let Some((&card, next)) = cards.split_first() {
					for card in &cards {
						self.state.object_mut(*card).known_to |= 1 << player.0;
					}
					self.state.prompt = Some(Prompt::Predict {
						player,
						card,
						next: next.to_vec(),
						kept: Vec::new(),
					});
					self.events.push(Event::Predicted {
						player,
						count: cards.len() as u32,
						of: None,
					});
				}
			}
			// rules: control.spell.
			Effect::TakeSpell { target: kind } => {
				let player = item.controller;
				ignored = self.on_target(item, *kind, |this, spell| this.take_spell(spell, player));
			}
			Effect::Dig {
				count,
				what,
				filter,
				may,
				take,
				rest,
				reveal,
				reduce,
				here,
				opponent,
				they_reveal,
				might_over_it,
			} => {
				let player = item.controller;
				// rules: effect.dig-opponent. The top of an opponent's Main Deck.
				let deck = match opponent {
					true => self.opponents_deck(player),
					false => Some(player),
				};
				let cards: Vec<ObjectId> = deck
					.map(|deck| {
						let deck = &self.state.player(deck).main_deck;
						deck.iter().take(*count as usize).copied().collect()
					})
					.unwrap_or_default();
				// "Might up to 1 more than the killed unit": as it last was.
				let max_might = might_over_it.and_then(|over| {
					item.target
						.map(|it| might(self.pool, &self.state, it) + over)
				});
				let also = here
					.then(|| item.here.or_else(|| battlefield_of(&self.state, item.card)))
					.flatten();
				if cards.is_empty() {
					self.state.dug = None;
					ignored = true;
				} else {
					for card in &cards {
						let object = self.state.object_mut(*card);
						object.known_to |= if *reveal { u8::MAX } else { 1 << player.0 };
						if *reveal {
							let name = object.card.clone();
							self.events.push(Event::Revealed {
								by: deck.filter(|_| *they_reveal).unwrap_or(player),
								object: *card,
								card: name,
							});
							self.revealed_from_deck(*card);
						}
					}
					let looked = cards
						.iter()
						.map(|card| (*card, self.state.object(*card).card.clone()))
						.collect();
					self.events.push(Event::Dug {
						player,
						count: cards.len() as u32,
						looked,
						deck: deck.filter(|deck| *deck != player),
						revealed: *reveal,
					});
					self.dig_or_ask(Digging {
						player,
						cards,
						what: *what,
						filter: *filter,
						may: *may,
						take: *take,
						rest: *rest,
						revealed: *reveal,
						owner: None,
						reduce: *reduce,
						source: Some(item.card),
						deck: deck.filter(|deck| *deck != player),
						also,
						max_might,
					});
				}
			}
			Effect::RevealHand {
				again,
				what,
				filter,
				may,
				take,
			} => {
				// "They reveal their hand": the controller here is the chosen player.
				let owner = item.controller;
				let cards = self.state.player(owner).hand.clone();
				for card in cards.iter().filter(|_| !again) {
					let object = self.state.object_mut(*card);
					object.known_to = u8::MAX;
					let name = object.card.clone();
					self.events.push(Event::Revealed {
						by: owner,
						object: *card,
						card: name,
					});
				}
				match take {
					_ if cards.is_empty() => ignored = true,
					// "Choose a card from it": the source's controller ("you").
					Some(take) => self.dig_or_ask(Digging {
						player: self.state.object(item.card).controller,
						cards,
						what: *what,
						filter: *filter,
						may: *may,
						take: *take,
						rest: DigRest::Recycle,
						revealed: true,
						owner: Some(owner),
						reduce: 0,
						source: Some(item.card),
						deck: None,
						also: item.here.filter(|_| *take == DigTake::OwnerPlays),
						max_might: None,
					}),
					None => {}
				}
			}
			// rules: effect.reveal-until.
			Effect::RevealUntil { what } => {
				let player = item.controller;
				let deck = self.state.player(player).main_deck.clone();
				let mut rest = Vec::new();
				let mut found = None;
				for card in deck {
					let name = self.state.object(card).card.clone();
					self.state.object_mut(card).known_to = u8::MAX;
					self.events.push(Event::Revealed {
						by: player,
						object: card,
						card: name.clone(),
					});
					self.revealed_from_deck(card);
					if self.pool.get(&name).is_some_and(|def| what.fits(def)) {
						found = Some(card);
						break;
					}
					rest.push(card);
				}
				let how = EffectPlay {
					cost: PlayCost::Ignore,
					..EffectPlay::pay()
				};
				// "… until you reveal a unit and banish it. Play it" (as errata'd).
				let found = found.map(|card| {
					self.put(card, PutTo::Banishment, player);
					became(&self.state, card)
				});
				// One that cannot be played stays banished.
				if let Some(card) = found {
					self.start_effect_play(player, card, how, None);
				}
				let names: Vec<CardId> = rest
					.iter()
					.map(|card| self.state.object(*card).card.clone())
					.collect();
				self.random_order(&mut rest);
				let rest: Vec<ObjectId> = rest
					.into_iter()
					.map(|card| self.move_object(card, Zone::MainDeck(player), Position::Bottom))
					.collect();
				if !names.is_empty() {
					self.recycled(player, names, true);
					// rules: trigger.you-recycle.
					self.you_did_once(player, When::YOU_RECYCLE);
				}
				// rules: trigger.seen. "As you look at or reveal me from the top of your deck".
				self.seen_on_top(player, &rest);
			}
			// rules: effect.kill-rest.
			Effect::Spare { target: kind } => {
				let source = item.card;
				ignored = self.on_target(item, *kind, |this, unit| {
					this.state.object_mut(unit).chosen_by = Some(source);
				});
			}
			// rules: effect.kill-rest.
			Effect::TheRest { recycle: false } => {
				for unit in board_units(self.pool, &self.state) {
					if self.state.object(unit).chosen_by == Some(item.card) {
						self.state.object_mut(unit).chosen_by = None;
					} else {
						self.kill(unit);
					}
				}
			}
			// rules: effect.recycle-rest.
			Effect::TheRest { recycle: true } => {
				let mut rest = board_objects(self.pool, &self.state);
				rest.extend(board_runes(self.pool, &self.state));
				for player in &self.state.players {
					rest.extend(player.hand.iter().copied());
				}
				self.random_order(&mut rest);
				for object in rest {
					if self.state.object(object).chosen_by == Some(item.card) {
						self.state.object_mut(object).chosen_by = None;
						continue;
					}
					let owner = self.state.object(object).owner;
					if card_type(self.pool, &self.state, object) == Some(CardType::Rune) {
						self.recycle_rune(owner, object);
					} else {
						self.put(object, PutTo::DeckBottom, owner);
					}
				}
			}
			// rules: effect.banish-with-me. The spell that made this trigger is marked while it is
			// still on the chain; it is banished with the source as it finishes resolving
			// (`resolve_newest`). A spell already countered is gone: Ignored.
			Effect::BanishWithMe { .. } => match item.target {
				Some(spell)
					if self.state.object(spell).zone == Zone::Chain
						&& self.state.chain.iter().any(|on| on.card == spell) =>
				{
					self.state.object_mut(spell).banished_with = Some(item.card);
				}
				// The spell has resolved: banished from its owner's trash.
				Some(spell) => {
					let spell = became(&self.state, spell);
					match self.state.object(spell).zone {
						Zone::Trash(owner) => {
							let moved =
								self.move_object(spell, Zone::Banishment(owner), Position::Bottom);
							self.banished(owner, item.controller);
							self.banish_with(item.card, moved);
						}
						_ => ignored = true,
					}
				}
				_ => ignored = true,
			},
			Effect::Put { target: kind, to } => {
				// "Banish this" on a spell: the spell itself, as it resolves.
				let spell_itself = *kind == TargetKind::ME
					&& item.ability.is_none()
					&& self.state.object(item.card).zone == Zone::Chain;
				// "[Deathknell] — Recycle me": the dead unit, from the trash.
				let dead = became(&self.state, item.card);
				let dead_itself = *kind == TargetKind::ME
					&& item.ability.is_some()
					&& matches!(self.state.object(dead).zone, Zone::Trash(_));
				match self
					.effect_target(item, *kind)
					.or(spell_itself.then_some(item.card))
					.or(dead_itself.then_some(dead))
					.or_else(|| self.dead_it(item, effect))
				{
					Some(card) => {
						if *to == PutTo::Hand && self.spurned(item, card) {
							return false;
						}
						// rules: effect.recycle. The unit as it was, for "the unit you recycled".
						if *to == PutTo::DeckBottom && self.state.object(card).zone.is_board() {
							self.state
								.player_mut(item.controller)
								.this_turn
								.last_recycled = Some(card);
						}
						// rules: effect.returned-might. "less Might than that unit had".
						if *to == PutTo::Hand
							&& self.state.object(card).zone.is_board()
							&& is_unit(self.pool, &self.state, card)
						{
							self.state
								.player_mut(item.controller)
								.this_turn
								.noted
								.returned_might = might(self.pool, &self.state, card);
						}
						self.put(card, *to, item.controller);
						// A dead unit banished by its Equipment's Deathknell ("[Deathknell] — Banish
						// me.") is kept by that Equipment ("units banished with this").
						let worn = self
							.state
							.object(item.card)
							.wore
							.iter()
							.copied()
							.find(|gear| self.state.object(*gear).zone.is_board())
							.filter(|_| dead_itself);
						// rules: effect.banish-kept. The source may play it later.
						if (*to == PutTo::BanishmentKept
							|| (*to == PutTo::Banishment && worn.is_some()))
							&& let Some(kept) = self.state.object(card).moved_to
						{
							self.state.object_mut(kept).chosen_by = Some(worn.unwrap_or(item.card));
						}
					}
					None => ignored = true,
				}
			}
			Effect::Discard { count } => {
				let player = item.controller;
				// "Discard 1. Deal its Energy cost …": what this discard discards.
				self.state.player_mut(player).this_turn.last_discarded = None;
				// Inside a group or a repeat, discards add up to one choice (not overwritten).
				let pending = match &self.state.prompt {
					Some(Prompt::Discard(discarding)) if discarding.player == player => {
						discarding.count
					}
					_ => 0,
				};
				let count = pending + count;
				let hand = self.state.player(player).hand.clone();
				if hand.len() as u32 <= count {
					if pending > 0 {
						self.state.prompt = None;
					}
					for card in hand {
						self.discard(player, card);
					}
				} else if count > 0 {
					self.state.prompt = Some(Prompt::Discard(Discarding { player, count }));
				}
			}
			Effect::DiscardCard { target: kind } => {
				let player = item.controller;
				ignored = self.on_target(item, *kind, |this, card| this.discard(player, card));
			}
			// rules: effect.guess. The type guessed: recycled if it is that, drawn otherwise.
			Effect::Guess { what } => {
				let player = item.controller;
				match self.state.player(player).main_deck.first().copied() {
					None => ignored = true,
					Some(top) => {
						let name = self.state.object(top).card.clone();
						self.state.object_mut(top).known_to = u8::MAX;
						self.events.push(Event::Revealed {
							by: player,
							object: top,
							card: name.clone(),
						});
						self.revealed_from_deck(top);
						if self.state.object(top).zone != Zone::MainDeck(player) {
							// A rune-like card added itself as it was revealed.
						} else if self.pool.get(&name).is_some_and(|def| what.fits(def)) {
							let top =
								self.move_object(top, Zone::MainDeck(player), Position::Bottom);
							self.recycled(player, vec![name], true);
							self.you_did_once(player, When::YOU_RECYCLE);
							self.seen_on_top(player, &[top]);
						} else {
							let object =
								self.move_object(top, Zone::Hand(player), Position::Bottom);
							self.events.push(Event::Drew {
								player,
								object,
								card: Some(name),
							});
							self.counted_draw(player);
						}
					}
				}
			}
			// rules: effect.reveal-top. Counted, then all recycled.
			Effect::RevealTop { count, filter } => {
				let player = item.controller;
				let cards: Vec<ObjectId> = self
					.state
					.player(player)
					.main_deck
					.iter()
					.take(*count as usize)
					.copied()
					.collect();
				let mut counted = 0;
				for card in &cards {
					let name = self.state.object(*card).card.clone();
					self.state.object_mut(*card).known_to = u8::MAX;
					self.events.push(Event::Revealed {
						by: player,
						object: *card,
						card: name,
					});
					self.revealed_from_deck(*card);
					if filter.is_none_or(|filter| passes(self.pool, &self.state, filter, *card)) {
						counted += 1;
					}
				}
				self.state.player_mut(player).this_turn.noted.revealed = counted;
				let mut recycled = Vec::new();
				let names: Vec<CardId> = cards
					.iter()
					.filter(|card| self.state.object(**card).zone == Zone::MainDeck(player))
					.map(|card| self.state.object(*card).card.clone())
					.collect();
				let mut cards = cards;
				self.random_order(&mut cards);
				for card in cards {
					if self.state.object(card).zone == Zone::MainDeck(player) {
						recycled.push(self.move_object(
							card,
							Zone::MainDeck(player),
							Position::Bottom,
						));
					}
				}
				if !recycled.is_empty() {
					self.recycled(player, names, true);
					self.you_did_once(player, When::YOU_RECYCLE);
					self.seen_on_top(player, &recycled);
				}
			}
			// rules: effect.reveal-contest. Each player's top card; the controller draws theirs
			// if none costs less Energy; the others go to the bottom of their decks.
			Effect::RevealContest => {
				let player = item.controller;
				let tops: Vec<(PlayerId, ObjectId, u32)> = self
					.state
					.turn_order
					.clone()
					.into_iter()
					.filter(|seat| !self.state.player(*seat).conceded)
					.filter_map(|seat| {
						let top = self.state.player(seat).main_deck.first().copied()?;
						let cost = self
							.pool
							.get(&self.state.object(top).card)
							.map_or(0, |def| def.energy_cost);
						Some((seat, top, cost))
					})
					.collect();
				for (seat, top, _) in &tops {
					let name = self.state.object(*top).card.clone();
					self.state.object_mut(*top).known_to = u8::MAX;
					self.events.push(Event::Revealed {
						by: *seat,
						object: *top,
						card: name,
					});
					self.revealed_from_deck(*top);
				}
				let lowest = tops.iter().map(|(_, _, cost)| *cost).min();
				for (seat, top, cost) in tops {
					if self.state.object(top).zone != Zone::MainDeck(seat) {
						continue;
					}
					if seat == player && Some(cost) == lowest {
						let name = self.state.object(top).card.clone();
						let object = self.move_object(top, Zone::Hand(player), Position::Bottom);
						self.events.push(Event::Drew {
							player,
							object,
							card: Some(name),
						});
						self.counted_draw(player);
					} else {
						let name = self.state.object(top).card.clone();
						let top = self.move_object(top, Zone::MainDeck(seat), Position::Bottom);
						self.recycled(seat, vec![name], true);
						self.seen_on_top(seat, &[top]);
					}
				}
			}
			// rules: effect.replay. Offered once the spell is in the trash.
			// rules: effect.pick-up. Chosen as it resolves when there are several.
			Effect::PickUp { tags } => {
				let player = item.controller;
				let tagged = |card: ObjectId| {
					self.state.object(card).owner == player
						&& effective_card(self.pool, &self.state, card).is_some_and(|def| {
							def.card_type == CardType::Unit
								&& def.tags.iter().any(|tag| tags.contains(tag))
						})
				};
				let candidates: Vec<ObjectId> = board_units(self.pool, &self.state)
					.into_iter()
					.filter(|unit| self.state.object(*unit).controller == player)
					.chain(self.state.player(player).champion_zone.iter().copied())
					.filter(|card| tagged(*card))
					.collect();
				let chosen = match candidates.as_slice() {
					[only] if !self.asks_single(player) => Some(*only),
					_ => item.target.filter(|target| candidates.contains(target)),
				};
				match chosen {
					Some(card) if self.state.object(card).zone.is_board() => {
						let put = Effect::Put {
							target: TargetKind::FRIENDLY_UNIT,
							to: crate::cards::PutTo::Hand,
						};
						let theirs = ChainItem {
							target: Some(card),
							..item.clone()
						};
						ignored = self.execute_leaf(&theirs, &put);
					}
					Some(card) => {
						let name = self.state.object(card).card.clone();
						let object = self.move_object(card, Zone::Hand(player), Position::Bottom);
						self.events.push(Event::Put {
							object,
							card: name,
							player,
							to: crate::cards::PutTo::Hand,
						});
					}
					None if candidates.is_empty() => ignored = true,
					None => {
						self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
							item: item.clone(),
							effect: effect.clone(),
							players: Vec::new(),
							left: 0,
							split: Vec::new(),
							only: candidates,
						})));
					}
				}
			}
			_ => unreachable!("not an instruction of this family"),
		}
		ignored
	}
}
