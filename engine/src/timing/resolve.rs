//! Answers while resolving: optional effects, Predict, effect plays, dig, rechoosing.

use super::*;
use crate::state::Picking;

impl Ctx<'_> {
	/// The answer to `Decision::UseAbility`, asked as an optional trigger is finalized
	/// (rules: trigger.optional, 383.3.a). Declined, it leaves and is considered not triggered.
	pub(crate) fn answer_optional(&mut self, use_it: bool) {
		let Some(trigger) = take_prompt!(self.state, Prompt::UseAbility(trigger) => trigger) else {
			return;
		};
		if use_it {
			// rules: trigger.seen. From a deck too, an ability's source is known to all.
			if matches!(self.state.object(trigger.source).zone, Zone::MainDeck(_)) {
				self.state.object_mut(trigger.source).known_to = u8::MAX;
			}
			self.finalize_trigger(trigger);
		} else {
			// rules 383.3.e.2.b, 386.2.b: declined, a "once each turn" ability was not used
			// and may be for a later event this turn.
			if let Some(card) = effective_card(self.pool, &self.state, trigger.source) {
				let declined: Vec<u8> = card
					.triggers
					.iter()
					.enumerate()
					.filter(|(_, other)| other.once_per_turn && other.effect == trigger.effect)
					.map(|(index, _)| index as u8)
					.collect();
				self.state
					.player_mut(trigger.controller)
					.this_turn
					.fired
					.retain(|(object, index)| {
						*object != trigger.source || !declined.contains(index)
					});
			}
			let card = self.state.object(trigger.source).card.clone();
			self.events.push(Event::AbilityDeclined {
				source: trigger.source,
				card,
			});
		}
	}

	/// rules: trigger.seen. "As you look at or reveal me from the top of your deck, you may
	/// banish me. If you do, you may play me for [Rainbow].": `cards` were looked at or
	/// revealed by `player`, their owner; one still in the deck or the trash triggers.
	pub(super) fn seen_on_top(&mut self, player: PlayerId, cards: &[ObjectId]) {
		for card in cards {
			let now = became(&self.state, *card);
			let object = self.state.object(now);
			let seen = object.owner == player
				&& matches!(object.zone, Zone::MainDeck(_) | Zone::Trash(_))
				&& self
					.pool
					.get(&object.card)
					.is_some_and(|def| def.has_keyword(Keyword::SeenPlays));
			if !seen {
				continue;
			}
			// Its player knows it wherever it went.
			self.state.object_mut(now).known_to |= 1 << player.0;
			let play = Effect::Play {
				or_base: false,
				target: TargetKind::ME,
				cost: PlayCost::Ignore,
				to_base: false,
				anywhere: false,
				reduce: None,
				recycle: false,
				same_place: false,
				to_yours: false,
				here: false,
				under: None,
			};
			self.state.pending_triggers.push(PendingTrigger {
				source: now,
				controller: player,
				// "If you do, you may play me": banished and played, or banished only.
				effect: Effect::Choose {
					one: vec![
						Effect::Then {
							steps: vec![
								Effect::BanishSelf,
								Effect::Pay {
									energy: 0,
									power: vec![Power::Any],
									exhaust: false,
									xp: 0,
									effect: Box::new(play),
								},
							],
						},
						Effect::BanishSelf,
					],
					count: 1,
					fresh: false,
				},
				optional: true,
				here: None,
				it: None,
				targets: Vec::new(),
				chosen_player: None,
			});
		}
	}

	/// The answer to `Decision::Predict` (rules: keyword.vision).
	pub(crate) fn answer_predict(&mut self, recycle: bool) {
		let Some((player, card, next, mut kept)) = take_prompt!(
			self.state,
			Prompt::Predict { player, card, next, kept } => (player, card, next, kept)
		) else {
			return;
		};
		if recycle {
			let object = self.state.object(card);
			let (owner, name) = (object.owner, object.card.clone());
			let public = self.known_to_all(card);
			self.move_object(card, Zone::MainDeck(owner), Position::Bottom);
			self.recycled(player, vec![name], public);
			// rules: trigger.you-recycle.
			self.you_did_once(player, When::YOU_RECYCLE);
		}
		if !recycle {
			kept.push(card);
		}
		self.seen_on_top(player, &[card]);
		// "[Predict N]": the next card is asked; the rest of the effect waits for the last.
		if let Some((&card, next)) = next.split_first() {
			self.state.prompt = Some(Prompt::Predict {
				player,
				card,
				next: next.to_vec(),
				kept,
			});
			return;
		}
		// rules: keyword.predict-order. The cards kept go back in any order.
		if self.ask_top_order(player, kept) {
			return;
		}
		self.resume();
		self.cleanup();
	}

	/// Starts playing the card an instruction names (rules: play.by-effect): "it" or "me" may
	/// have just changed zones ("Banish it, then play it"), so the card it became is played.
	/// Its choices are asked as for any play; the rest of the sequence waits for it. `false`
	/// if it can't be played.
	pub(super) fn play_by_effect(
		&mut self,
		item: &ChainItem,
		kind: TargetKind,
		how: EffectPlay,
	) -> bool {
		let mut how = how;
		let named = match kind {
			TargetKind::ME => Some(item.card),
			TargetKind::IT => item.target,
			_ => self.effect_target(item, kind),
		};
		let Some(card) = named.map(|card| became(&self.state, card)) else {
			return false;
		};
		let zone = self.state.object(card).zone;
		if zone.is_board() || matches!(zone, Zone::Chain | Zone::Gone) {
			return false;
		}
		// "… to the same location": where the object named was before it left the board.
		let to = if how.same_place {
			// The object named may be the card as it is now, away from the board: where the
			// object it was left from.
			let left = named.and_then(|named| {
				self.state.object(named).left_from.or_else(|| {
					self.state
						.objects
						.iter()
						.find(|object| object.moved_to == Some(named))
						.and_then(|object| object.left_from)
				})
			});
			match left {
				// "… or to their base": its player chooses between the two.
				Some(Zone::Battlefield(index)) if how.or_base => {
					how.here = Some(index);
					None
				}
				Some(Zone::Battlefield(index)) => Some(Location::Battlefield(index)),
				_ => Some(Location::Base(item.controller)),
			}
		} else {
			// "If it's a unit, play it here."; rules: hidden.plays-there. A unit a hidden spell
			// plays goes where it was hidden.
			how.here
				.or_else(|| hidden_place(&self.state, item))
				.filter(|_| !how.to_base && is_unit(self.pool, &self.state, card))
				.map(Location::Battlefield)
		};
		self.start_effect_play(item.controller, card, how, to)
	}

	/// How a "play" instruction plays its card: at what cost, and where.
	pub(super) fn how_played(&self, item: &ChainItem, effect: &Effect) -> Option<EffectPlay> {
		let Effect::Play {
			target: _,
			cost,
			to_base,
			anywhere,
			reduce,
			recycle,
			same_place,
			or_base,
			to_yours,
			here,
			under: _,
		} = effect
		else {
			return None;
		};
		Some(EffectPlay {
			cost: *cost,
			to_base: *to_base,
			anywhere: *anywhere,
			reduce: reduce
				.as_ref()
				.map_or(0, |amount| self.amount(item, amount).unwrap_or(0)),
			recycle: *recycle,
			same_place: *same_place,
			or_base: *or_base,
			to_yours: *to_yours,
			here: here
				.then(|| item.here.or_else(|| battlefield_of(&self.state, item.card)))
				.flatten(),
		})
	}

	/// Starts playing `card` for `player` as an effect resolves (rules: play.by-effect), to
	/// `to` if it is set; `false` if it can't be played.
	pub(super) fn start_effect_play(
		&mut self,
		player: PlayerId,
		card: ObjectId,
		how: EffectPlay,
		to: Option<Location>,
	) -> bool {
		let mut draft = drafted(player, card, how);
		if to.is_some() {
			draft.to = to;
		}
		// rules: play.forbidden-here. A place the effect names where units can't be played:
		// the card is not played, and stays where it is.
		if let Some(Location::Battlefield(index)) = draft.to
			&& is_unit(self.pool, &self.state, card)
			&& units_forbidden_at(self.pool, &self.state, player, index)
		{
			return false;
		}
		if !effect_playable(self.pool, &self.state, &draft) {
			return false;
		}
		self.state.prompt = Some(Prompt::Play(Box::new(draft)));
		self.advance_play();
		true
	}

	/// Asks which card a dig takes, unless there is no choice to make.
	pub(super) fn dig_or_ask(&mut self, digging: Digging) {
		let choices = dig_choices(self.pool, &self.state, &digging);
		match choices.as_slice() {
			[] => self.finish_dig(digging, None),
			[only] if !digging.may && !self.asks_single(digging.player) => {
				self.finish_dig(digging, Some(*only));
			}
			_ => self.state.prompt = Some(Prompt::Dig(digging)),
		}
	}

	/// Asks which of the cards a Predict kept goes on top (rules: keyword.predict-order), when
	/// it matters: two or more still to place, under those placed before, not all the same card.
	/// True if asked.
	fn ask_top_order(&mut self, player: PlayerId, kept: Vec<ObjectId>) -> bool {
		let deck = &self.state.player(player).main_deck;
		let cards: Vec<ObjectId> = deck
			.iter()
			.copied()
			.skip_while(|card| !kept.contains(card))
			.take_while(|card| kept.contains(card))
			.collect();
		let differ = cards
			.iter()
			.any(|card| self.state.object(*card).card != self.state.object(cards[0]).card);
		if cards.len() < 2 || !differ || self.state.prompt.is_some() {
			return false;
		}
		self.state.prompt = Some(Prompt::Dig(Digging {
			player,
			cards,
			what: None,
			filter: None,
			may: false,
			take: DigTake::Top,
			rest: DigRest::Top,
			revealed: false,
			owner: None,
			reduce: 0,
			source: None,
			deck: None,
			also: None,
			max_might: None,
		}));
		true
	}

	/// The answer to `Decision::Dig`; the rest of the effect follows.
	pub(crate) fn answer_dig(&mut self, card: Option<ObjectId>) {
		let Some(digging) = take_prompt!(self.state, Prompt::Dig(digging) => digging) else {
			return;
		};
		// rules: keyword.predict-order. The card chosen goes above the others still to place;
		// the others are asked in turn.
		if digging.take == DigTake::Top {
			let player = digging.player;
			let rest: Vec<ObjectId> = digging
				.cards
				.iter()
				.copied()
				.filter(|other| Some(*other) != card)
				.collect();
			if let Some(card) = card {
				let deck = &mut self.state.player_mut(player).main_deck;
				let at = deck
					.iter()
					.position(|other| rest.contains(other))
					.unwrap_or(0);
				if let Some(from) = deck.iter().position(|other| *other == card)
					&& from > at
				{
					deck.remove(from);
					deck.insert(at, card);
				}
			}
			if !self.ask_top_order(player, rest) {
				self.resume();
				self.cleanup();
			}
			return;
		}
		self.finish_dig(digging, card);
		self.resume();
		self.cleanup();
	}

	/// The rest go to the bottom of the deck or the trash, then the card taken goes to the hand
	/// (a draw; revealed if only a kind of card could be taken) or is played.
	pub(super) fn finish_dig(&mut self, digging: Digging, taken: Option<ObjectId>) {
		let player = digging.player;
		// rules: effect.dig-opponent. The cards go back to the deck they came from.
		let deck = digging.deck.unwrap_or(player);
		// Named in the order they were looked at, never in the one they are put back in.
		let recycled: Vec<ObjectId> = digging
			.cards
			.iter()
			.copied()
			.filter(|card| {
				digging.rest == DigRest::Recycle
					&& Some(*card) != taken
					&& self.state.object(*card).zone == Zone::MainDeck(deck)
			})
			.collect();
		let names: Vec<CardId> = recycled
			.iter()
			.map(|card| self.state.object(*card).card.clone())
			.collect();
		let public = recycled.iter().all(|card| self.known_to_all(*card));
		// "You may banish one, then play it … Draw any you didn't banish.": banished first.
		let plays = matches!(digging.take, DigTake::Play | DigTake::PlayFree);
		let banished = taken
			.filter(|_| plays && digging.rest == DigRest::Hand)
			.map(|card| self.banish_dug(player, card, digging.revealed));
		let mut cards = digging.cards.clone();
		if digging.rest == DigRest::Recycle {
			self.random_order(&mut cards);
		}
		for card in &cards {
			if Some(*card) == taken || self.state.object(*card).zone != Zone::MainDeck(deck) {
				continue;
			}
			match digging.rest {
				DigRest::Recycle => {
					self.move_object(*card, Zone::MainDeck(deck), Position::Bottom);
				}
				DigRest::Trash => {
					let name = self.state.object(*card).card.clone();
					let moved = self.move_object(*card, Zone::Trash(deck), Position::Bottom);
					// One only looked at is known in the trash, not as the card it was in the deck.
					self.events.push(Event::Put {
						object: if digging.revealed { *card } else { moved },
						card: name,
						player: deck,
						to: PutTo::Trash,
					});
				}
				DigRest::Top => {}
				// "Draw any you did not play this way."
				DigRest::Hand => {
					let name = self.state.object(*card).card.clone();
					let object = self.move_object(*card, Zone::Hand(player), Position::Bottom);
					self.events.push(Event::Drew {
						player,
						object,
						card: Some(name),
					});
					self.counted_draw(player);
				}
				DigRest::Banish => {
					let name = self.state.object(*card).card.clone();
					// Banishment is public.
					if !digging.revealed {
						self.events.push(Event::Revealed {
							by: player,
							object: *card,
							card: name.clone(),
						});
					}
					self.move_object(*card, Zone::Banishment(player), Position::Bottom);
					self.events.push(Event::Put {
						object: *card,
						card: name,
						player,
						to: crate::cards::PutTo::Banishment,
					});
				}
			}
		}
		if !names.is_empty() {
			self.recycled(player, names, public);
			// rules: trigger.you-recycle.
			self.you_did_once(player, When::YOU_RECYCLE);
		}
		self.state.dug = None;
		self.state.player_mut(player).this_turn.noted.taken = taken;
		if digging.deck.is_none() && digging.owner.is_none() {
			let seen: Vec<ObjectId> = digging
				.cards
				.iter()
				.copied()
				.filter(|card| Some(*card) != taken)
				.collect();
			self.seen_on_top(player, &seen);
		}
		let Some(card) = taken else {
			return;
		};
		match digging.take {
			DigTake::Hand => {
				let name = self.state.object(card).card.clone();
				if digging.what.is_some() && !digging.revealed {
					self.events.push(Event::Revealed {
						by: player,
						object: card,
						card: name.clone(),
					});
					self.revealed_from_deck(card);
				}
				let object = self.move_object(card, Zone::Hand(player), Position::Bottom);
				self.state.dug = Some(object);
				self.events.push(Event::Drew {
					player,
					object,
					card: Some(name),
				});
				self.counted_draw(player);
			}
			// "You may banish one, then play it." (errata; rules: effect.dig): banished first.
			DigTake::Play => {
				let card = match banished {
					Some(card) => card,
					None => self.banish_dug(player, card, digging.revealed),
				};
				let play = EffectPlay {
					reduce: digging.reduce,
					here: digging.also,
					..EffectPlay::pay()
				};
				self.start_effect_play(player, card, play, None);
			}
			// "… and play it, ignoring its cost.": banished first.
			DigTake::PlayFree => {
				let card = match banished {
					Some(card) => card,
					None => self.banish_dug(player, card, digging.revealed),
				};
				let play = EffectPlay {
					cost: PlayCost::Ignore,
					here: digging.also,
					..EffectPlay::pay()
				};
				self.start_effect_play(player, card, play, None);
			}
			DigTake::PlayIgnoringEnergy => {
				let play = EffectPlay {
					cost: PlayCost::IgnoreEnergy,
					..EffectPlay::pay()
				};
				self.start_effect_play(player, card, play, None);
			}
			// Placed by `answer_dig`, never here.
			DigTake::Top => {}
			// rules: effect.owner-plays. Its owner plays it, at the battlefield chosen.
			DigTake::OwnerPlays => {
				let owner = self.state.object(card).owner;
				let play = EffectPlay {
					cost: PlayCost::Ignore,
					anywhere: true,
					..EffectPlay::pay()
				};
				let to = digging.also.map(Location::Battlefield);
				self.start_effect_play(owner, card, play, to);
			}
			DigTake::Recycle => {
				let object = self.state.object(card);
				let (owner, name) = (object.owner, object.card.clone());
				let public = self.known_to_all(card);
				self.move_object(card, Zone::MainDeck(owner), Position::Bottom);
				self.recycled(owner, vec![name], public);
				// rules: trigger.you-recycle.
				self.you_did_once(owner, When::YOU_RECYCLE);
			}
			DigTake::Discard => {
				let owner = self.state.object(card).owner;
				self.discard(owner, card);
			}
			// rules: effect.banish-until-hold.
			DigTake::BanishUntilHold => {
				let owner = self.state.object(card).owner;
				let name = self.state.object(card).card.clone();
				// Banishment is public: a card not revealed yet is shown as it goes there.
				if !digging.revealed {
					self.events.push(Event::Revealed {
						by: owner,
						object: card,
						card: name.clone(),
					});
				}
				let banished = self.move_object(card, Zone::Banishment(owner), Position::Bottom);
				self.events.push(Event::Put {
					object: card,
					card: name,
					player: owner,
					to: crate::cards::PutTo::Banishment,
				});
				self.state.until_hold.push(banished);
			}
			// rules: play.permit.
			DigTake::Permit => {
				let owner = self.state.object(card).owner;
				let name = self.state.object(card).card.clone();
				// Banishment is public: a card not revealed yet is shown as it goes there.
				if !digging.revealed {
					self.events.push(Event::Revealed {
						by: owner,
						object: card,
						card: name.clone(),
					});
				}
				let banished = self.move_object(card, Zone::Banishment(owner), Position::Bottom);
				self.events.push(Event::Put {
					object: card,
					card: name,
					player: owner,
					to: crate::cards::PutTo::Banishment,
				});
				self.state.permits.push((player, banished));
			}
			// rules: effect.dig-keep. Banished, marked for "those cards".
			DigTake::Keep => {
				let card = self.banish_dug(player, card, digging.revealed);
				self.state.object_mut(card).chosen_by = digging.source;
			}
		}
	}

	/// A dig banishes the card it took ("banish one, then play it"; rules: effect.dig): shown,
	/// as banishment is public, and seen by "when you banish" abilities. The card's new id.
	fn banish_dug(&mut self, player: PlayerId, card: ObjectId, revealed: bool) -> ObjectId {
		let owner = self.state.object(card).owner;
		let name = self.state.object(card).card.clone();
		if !revealed {
			self.events.push(Event::Revealed {
				by: player,
				object: card,
				card: name.clone(),
			});
		}
		let banished = self.move_object(card, Zone::Banishment(owner), Position::Bottom);
		self.events.push(Event::Put {
			object: card,
			card: name,
			player,
			to: crate::cards::PutTo::Banishment,
		});
		self.banished(owner, player);
		banished
	}

	/// The pending `Decision::Dig`.
	pub(super) fn dig_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Dig(digging)) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: digging.player,
			decision: Decision::Dig {
				cards: digging.cards.clone(),
				take: digging.take,
				may: digging.may,
			},
		})
	}

	/// Runs the rest of a sequence that a prompt interrupted, once no prompt is open.
	pub(super) fn resume(&mut self) {
		if self.state.prompt.is_none()
			&& self.state.resume.is_some()
			&& let Some(resume) = self.state.resume.take()
		{
			let mut steps = resume.steps;
			if !resume.players.is_empty()
				&& let Some(Effect::EachPlayer { effect, .. }) = steps.first().cloned()
			{
				steps.remove(0);
				self.each_player(&resume.item, &effect, resume.players);
				if self.state.prompt.is_some() {
					self.keep_rest(&resume.item, steps);
					return;
				}
			}
			self.execute(&resume.item, Some(&Effect::Then { steps }));
		}
	}

	/// Keeps `steps` to run after the open prompt (after what already waits for it).
	pub(super) fn keep_rest(&mut self, item: &ChainItem, steps: Vec<Effect>) {
		if steps.is_empty() {
			return;
		}
		match &mut self.state.resume {
			Some(resume) => resume.steps.extend(steps),
			None => {
				self.state.resume = Some(Resume {
					item: item.clone(),
					steps,
					players: Vec::new(),
				});
			}
		}
	}

	/// "Each player …" (rules: effect.each-player): `players` in turn do `effect` as its
	/// controller, each choosing its target as it resolves (asked only with two or more
	/// answers; with none, that player does nothing). `true` if no player did anything.
	pub(super) fn each_player(
		&mut self,
		item: &ChainItem,
		effect: &Effect,
		players: Vec<PlayerId>,
	) -> bool {
		let mut ignored = true;
		let mut players = players.into_iter();
		while let Some(player) = players.next() {
			if self.state.player(player).conceded {
				continue;
			}
			// "Then choose another enemy unit at its destination. They deal damage … to each
			// other.": the unit chosen before stays "it", and is not chosen again.
			let with_it = matches!(effect, Effect::Trade { other, .. } if *other == TargetKind::IT);
			let theirs = ChainItem {
				controller: player,
				target: None,
				later_targets: match with_it {
					true => vec![item.target],
					false => Vec::new(),
				},
				..item.clone()
			};
			let kind = effect.slots().first().map(|slot| slot.kind);
			let theirs = match kind {
				None => theirs,
				Some(kind) => {
					// "Enemy units here": at the source's battlefield (a trigger has no `here`).
					// A unit "here" stays one when the answer is checked.
					let here = match kind.place {
						TargetPlace::Here => {
							item.here.or_else(|| battlefield_of(&self.state, item.card))
						}
						_ => item.here,
					};
					let theirs = ChainItem { here, ..theirs };
					let mut targets =
						targets_at(self.pool, &self.state, player, kind, here, item.card);
					self.narrow(&theirs, effect, &mut targets);
					if with_it {
						let there = item.target.and_then(|it| battlefield_of(&self.state, it));
						targets.retain(|target| {
							Some(*target) != item.target
								&& battlefield_of(&self.state, *target) == there
						});
					}
					let may = matches!(effect, Effect::May { .. }) || from_private_hand(effect);
					let asks = self.asks_single(player);
					match targets.as_slice() {
						[] => continue,
						[only] if !may && !asks => ChainItem {
							target: Some(*only),
							..theirs
						},
						_ => {
							self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
								item: theirs,
								effect: effect.clone(),
								players: players.collect(),
								left: 0,
								split: Vec::new(),
								only: targets,
							})));
							return false;
						}
					}
				}
			};
			ignored &= self.run(&theirs, Some(effect));
			let left: Vec<PlayerId> = players.collect();
			if self.state.prompt.is_some() {
				if !left.is_empty() {
					let rest = self.state.resume.take();
					self.state.resume = Some(Resume {
						item: item.clone(),
						steps: std::iter::once(Effect::EachPlayer {
							effect: Box::new(effect.clone()),
							from_next: false,
							opponents: false,
						})
						.chain(rest.map(|rest| rest.steps).unwrap_or_default())
						.collect(),
						players: left,
					});
				}
				return false;
			}
			players = left.into_iter();
		}
		ignored
	}

	/// rule 355.11.b. The targets of an "up to N" group as it resolves: the item itself while
	/// those still legal meet the group's restriction ("with total Might 4 or less", "at the
	/// same location"); otherwise its controller chooses the units it still affects, one at a
	/// time (`kept` so far; `None`: the question is open), and the item comes back with only
	/// those.
	pub(super) fn group_narrowed(
		&mut self,
		item: &ChainItem,
		whole: &Effect,
		kept: Vec<ObjectId>,
	) -> Option<ChainItem> {
		let Effect::UpTo {
			count,
			effect,
			total_might,
			same_location,
			..
		} = whole
		else {
			return Some(item.clone());
		};
		let kinds = effect.kinds();
		let ([kind], true) = (kinds.as_slice(), total_might.is_some() || *same_location) else {
			return Some(item.clone());
		};
		let legal: Vec<ObjectId> = (0..*count as usize)
			.filter_map(|time| {
				let one = item.shifted(time);
				one.target
					.filter(|_| self.effect_target(&one, *kind).is_some())
			})
			.collect();
		let fits = |this: &Self, units: &[ObjectId]| {
			total_might.is_none_or(|most| {
				units
					.iter()
					.map(|unit| might(this.pool, &this.state, *unit))
					.sum::<u32>()
					<= most
			}) && (!*same_location
				|| units
					.windows(2)
					.all(|pair| this.state.object(pair[0]).zone == this.state.object(pair[1]).zone))
		};
		if kept.is_empty() && fits(self, &legal) {
			return Some(item.clone());
		}
		// The most units a legal group holding `base` can have (0: `base` is not one): the
		// smallest first, at one location when the group must share it.
		let most_with = |this: &Self, base: &[ObjectId]| -> usize {
			if !fits(this, base) {
				return 0;
			}
			let grown = |place: Option<Zone>| {
				let mut group = base.to_vec();
				let mut others: Vec<ObjectId> = legal
					.iter()
					.copied()
					.filter(|unit| !base.contains(unit))
					.filter(|unit| place.is_none_or(|place| this.state.object(*unit).zone == place))
					.collect();
				others.sort_by_key(|unit| might(this.pool, &this.state, *unit));
				for unit in others {
					group.push(unit);
					if !fits(this, &group) {
						group.pop();
					}
				}
				group.len()
			};
			match (same_location, base.first()) {
				(false, _) => grown(None),
				(true, Some(first)) => grown(Some(this.state.object(*first).zone)),
				(true, None) => legal
					.iter()
					.map(|unit| grown(Some(this.state.object(*unit).zone)))
					.max()
					.unwrap_or(0),
			}
		};
		// rule 355.11.b: the group kept is one with the most legal targets, so a unit is
		// offered only while such a group can still hold it.
		let most = most_with(self, &[]);
		let candidates: Vec<ObjectId> = legal
			.iter()
			.copied()
			.filter(|unit| !kept.contains(unit))
			.filter(|unit| {
				let mut with = kept.clone();
				with.push(*unit);
				// No legal group at all (`most` is 0): no unit is offered.
				most > 0 && most_with(self, &with) == most
			})
			.collect();
		if candidates.is_empty() {
			let keep = |target: Option<ObjectId>| target.filter(|unit| kept.contains(unit));
			return Some(ChainItem {
				target: keep(item.target),
				later_targets: item
					.later_targets
					.iter()
					.map(|target| keep(*target))
					.collect(),
				..item.clone()
			});
		}
		self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
			item: item.clone(),
			effect: whole.clone(),
			players: Vec::new(),
			left: 0,
			split: kept,
			only: candidates,
		})));
		None
	}

	/// rules: damage.split. Asks where the next point of damage goes, or deals it all once none
	/// is left (with one unit to give it to, all of it goes there).
	pub(super) fn split_step(
		&mut self,
		item: &ChainItem,
		effect: &Effect,
		left: u32,
		mut split: Vec<ObjectId>,
	) {
		let Effect::Split { per_kill, .. } = effect else {
			return;
		};
		let candidates = split_candidates(self.pool, &self.state, item, effect, left, &split);
		if left > 0 {
			match candidates.as_slice() {
				[] => {}
				[only] => split.extend(std::iter::repeat_n(*only, left as usize)),
				_ => {
					self.state.prompt = Some(Prompt::Resolve(Box::new(Resolving {
						item: item.clone(),
						effect: effect.clone(),
						players: Vec::new(),
						left,
						split,
						only: Vec::new(),
					})));
					return;
				}
			}
		}
		let mut dealt: Vec<(ObjectId, u32)> = Vec::new();
		for unit in split {
			match dealt.iter_mut().find(|(seen, _)| *seen == unit) {
				Some((_, amount)) => *amount += 1,
				None => dealt.push((unit, 1)),
			}
		}
		for (unit, amount) in dealt {
			if !self.state.object(unit).zone.is_board() {
				continue;
			}
			self.effect_damage_of(item, unit, amount, true);
			// "Then for each unit this kills, do this: …".
			if let Some(effect) = per_kill {
				self.state.if_kills.push(PendingTrigger {
					source: item.card,
					controller: item.controller,
					effect: (**effect).clone(),
					optional: false,
					here: None,
					it: Some(unit),
					targets: Vec::new(),
					chosen_player: item.chosen_player,
				});
			}
		}
	}

	/// Removes a unit's buff (rules: buff.spend).
	/// Recycles one of `player`'s runes to the bottom of its owner's Rune Deck (rules:
	/// effect.recycle-rune).
	pub(super) fn recycle_rune(&mut self, player: PlayerId, rune: ObjectId) {
		let Some(domain) = rune_domain(self.pool, &self.state, rune) else {
			return;
		};
		let owner = self.state.object(rune).owner;
		self.move_object(rune, Zone::RuneDeck(owner), Position::Bottom);
		self.events.push(Event::RuneReturned { player, domain });
	}

	pub(super) fn spend_buff(&mut self, unit: ObjectId) {
		if self.state.object(unit).buffed {
			// rules: buff.many. One of its buffs.
			match self.state.object(unit).buffs_more {
				0 => self.state.object_mut(unit).buffed = false,
				_ => self.state.object_mut(unit).buffs_more -= 1,
			}
			self.events.push(Event::BuffSpent { unit });
			// rules: trigger.you-spend-buff.
			let controller = self.state.object(unit).controller;
			self.you_did(controller, When::YOU_SPEND_BUFF);
		}
	}

	/// Whether a player chooses a target as an instruction resolves (`Choice::Target`).
	pub(crate) fn resolving(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Resolve(_)))
	}

	/// The answer to `Prompt::Resolve`: the instruction is done on `unit`, then by the next
	/// players, then the rest of the sequence.
	pub(crate) fn answer_resolve(&mut self, unit: ObjectId) {
		let Some(resolving) = take_prompt!(self.state, Prompt::Resolve(resolving) => resolving)
		else {
			return;
		};
		let Resolving {
			item,
			effect,
			players,
			left,
			mut split,
			..
		} = *resolving;
		if let Effect::Split { .. } = &effect {
			split.push(unit);
			self.split_step(&item, &effect, left.saturating_sub(1), split);
		} else if let Effect::UpTo { .. } = &effect {
			// rule 355.11.b. One more unit of the group it still affects.
			split.push(unit);
			if let Some(narrowed) = self.group_narrowed(&item, &effect, split) {
				self.execute(&narrowed, Some(&effect));
			}
		} else if effect == Effect::SpendBuff {
			self.spend_buff(unit);
		} else if let Effect::Detach { to_me, .. } = &effect {
			self.take_gear(unit, to_me.then_some(item.card));
		} else if let Effect::RecycleRunes { one: true } = &effect {
			self.recycle_rune(item.controller, unit);
		} else if let Effect::Token { .. } = &effect {
			// rules: token.instead. The Mech, chosen by its unit.
			self.play_tokens(&item, &effect, true);
		} else {
			self.run(
				&ChainItem {
					target: Some(unit),
					..item.clone()
				},
				Some(&effect),
			);
		}
		if self.state.prompt.is_some() {
			if !players.is_empty() {
				let rest = self.state.resume.take();
				self.state.resume = Some(Resume {
					item: item.clone(),
					steps: std::iter::once(Effect::EachPlayer {
						effect: Box::new(effect),
						from_next: false,
						opponents: false,
					})
					.chain(rest.map(|rest| rest.steps).unwrap_or_default())
					.collect(),
					players,
				});
			}
			return;
		}
		self.each_player(&item, &effect, players);
		self.resume();
		self.cleanup();
	}

	/// "You may detach it", "each player may return a unit", declined: the instruction does
	/// nothing for this player; the next players and the rest go on.
	pub(crate) fn decline_resolve(&mut self) {
		if let Some(resolving) = take_prompt!(self.state, Prompt::Resolve(resolving) => resolving) {
			let Resolving {
				item,
				effect,
				players,
				split,
				..
			} = *resolving;
			// rule 355.11.b. No more of the group: it affects the units kept so far.
			if let Effect::UpTo { .. } = &effect {
				let keep = |target: Option<ObjectId>| target.filter(|unit| split.contains(unit));
				let narrowed = ChainItem {
					target: keep(item.target),
					later_targets: item
						.later_targets
						.iter()
						.map(|target| keep(*target))
						.collect(),
					..item.clone()
				};
				self.execute(&narrowed, Some(&effect));
				self.resume();
				self.cleanup();
				return;
			}
			// "Any number" chosen as it resolves: no more of them.
			if let Some(resume) = &mut self.state.resume
				&& matches!(
					resume.steps.first(),
					Some(Effect::ChooseOnResolve { effect }) if matches!(**effect, Effect::UpTo { .. })
				) {
				resume.steps.remove(0);
			}
			// rules: token.instead. Declined: the tokens the instruction names.
			if let Effect::Token { .. } = &effect {
				self.play_tokens(&item, &effect, false);
				if self.state.prompt.is_some() {
					return;
				}
			}
			self.each_player(&item, &effect, players);
			self.resume();
			self.cleanup();
		}
	}

	/// The tokens of an instruction, once "a Mech instead?" is answered (rules: token.instead).
	fn play_tokens(&mut self, item: &ChainItem, effect: &Effect, mech: bool) {
		self.state.mech_instead = Some(mech);
		let objects = self.state.objects.len();
		self.run(item, Some(effect));
		self.state.mech_instead = None;
		if self.state.prompt.is_none() {
			self.token_is_it(item.card, objects);
		}
	}

	/// The pending `Decision::ChooseTarget` of an instruction resolving.
	pub(super) fn resolve_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Resolve(resolving)) = &self.state.prompt else {
			return None;
		};
		// rules: token.instead. Asked as its unit's own: "play a 3 Might Mech unit token".
		if let (Effect::Token { .. }, [source]) = (&resolving.effect, resolving.only.as_slice())
			&& let Some((_, mech)) = self.mech_instead(resolving.item.controller)
		{
			let mut effect = resolving.effect.clone();
			if let Effect::Token { token, .. } = &mut effect {
				*token = mech;
			}
			return Some(Pending::Awaiting {
				player: resolving.item.controller,
				decision: Decision::ChooseTarget {
					source: *source,
					effect,
				},
			});
		}
		Some(Pending::Awaiting {
			player: resolving.item.controller,
			decision: Decision::ChooseTarget {
				source: resolving.item.card,
				effect: resolving.effect.clone(),
			},
		})
	}

	/// The targets an instruction may still take as it resolves: its filter ("a card with
	/// [Hidden]") and "a unit with less Might than that unit had".
	fn narrow(&self, item: &ChainItem, effect: &Effect, targets: &mut Vec<ObjectId>) {
		match effect {
			// "Chooses 2 units": not one this source already kept.
			Effect::Spare { .. } => {
				targets.retain(|target| self.state.object(*target).chosen_by != Some(item.card));
			}
			Effect::May { effect } => self.narrow(item, effect, targets),
			// What its first instruction may choose.
			Effect::Then { steps } => {
				if let Some(first) = steps.first() {
					self.narrow(item, first, targets);
				}
			}
			// rule 355.4.a: "They must move a unit they control to my battlefield": not one there.
			Effect::Move {
				to: to @ (MoveTo::Here | MoveTo::Base),
				..
			} => {
				let here = item.here.or_else(|| battlefield_of(&self.state, item.card));
				leave_out_arrived(&self.state, *to, here, targets);
			}
			Effect::Where { filter, effect } => {
				targets.retain(|target| passes(self.pool, &self.state, *filter, *target));
				self.narrow(item, effect, targets);
			}
			Effect::Play {
				under,
				target: kind,
				..
			} => {
				if let Some(amount) = under {
					let limit = self.amount(item, amount).unwrap_or(0);
					targets.retain(|target| {
						self.pool
							.get(&self.state.object(*target).card)
							.is_some_and(|def| def.might.unwrap_or(0) < limit)
					});
				}
				// rules: play.by-effect. "(You must pay its costs.)": a card that can't be paid
				// for can't be played.
				if matches!(
					kind.place,
					TargetPlace::Hand | TargetPlace::Trash | TargetPlace::Chosen
				) && let Some(how) = self.how_played(item, effect)
				{
					targets.retain(|target| {
						let draft = drafted(item.controller, *target, how);
						effect_playable(self.pool, &self.state, &draft)
					});
				}
			}
			_ => {}
		}
	}

	/// Detaches an Equipment, or attaches it to `to` instead ("you may attach one of its
	/// Equipment to me"; rules: attachment.take): nothing if that unit left the board.
	pub(super) fn take_gear(&mut self, gear: ObjectId, to: Option<ObjectId>) {
		match to {
			None => self.detach(gear),
			Some(unit) if self.state.object(unit).zone.is_board() => self.attach(gear, unit),
			Some(_) => {}
		}
	}

	/// Attaches an Equipment to a unit: "When you attach an Equipment to me" on the unit
	/// (rules: trigger.equipped), "As this is attached to a unit" on the Equipment (rules:
	/// trigger.attached).
	pub(super) fn attach(&mut self, gear: ObjectId, unit: ObjectId) {
		self.equip(gear, unit);
		self.queue_triggers(gear, When::ATTACHED);
	}

	/// Attaches an Equipment by its own Equip ability, which holds what it does "as this is
	/// attached" (chosen with the unit, with no ability of its own on the chain).
	pub(super) fn equip(&mut self, gear: ObjectId, unit: ObjectId) {
		self.state.object_mut(gear).attached_to = Some(unit);
		self.state.object_mut(gear).attached_turn = Some(self.state.turn.number);
		self.events.push(Event::Equipped { gear, unit });
		self.queue_triggers(unit, When::EQUIPPED);
	}

	/// The player who chooses for a `picks` (rules: effect.picks): its controller, or an
	/// opponent: the controller of its enemy target, the player it chose, else the next one.
	pub(super) fn picker(&self, item: &ChainItem, by: Side) -> Option<PlayerId> {
		if by != Side::Enemy {
			return Some(item.controller);
		}
		let other = |player: &PlayerId| *player != item.controller;
		item.target
			.map(|target| self.state.object(target).controller)
			.filter(other)
			.or(item.chosen_player.filter(other))
			.or_else(|| {
				let order = &self.state.turn_order;
				let at = order.iter().position(|player| *player == item.controller)?;
				(1..order.len())
					.map(|step| order[(at + step) % order.len()])
					.find(|player| !self.state.player(*player).conceded)
			})
	}

	/// Whether a player chooses one of several effects as an instruction resolves.
	pub(crate) fn picking(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Pick(_)))
	}

	/// The pending `Decision::ChooseMode` of a `picks`.
	pub(super) fn pick_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Pick(picking)) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: picking.player,
			decision: Decision::ChooseMode {
				source: picking.item.card,
				modes: picking.modes.clone(),
			},
		})
	}

	/// The answer to a `picks` (rules: effect.picks): that effect is done for the item's
	/// controller, then the rest of the sequence.
	pub(crate) fn answer_pick(&mut self, index: u8) {
		let Some(picking) = take_prompt!(self.state, Prompt::Pick(picking) => picking) else {
			return;
		};
		let Picking {
			item,
			modes,
			amounts,
			player,
		} = *picking;
		let Some(mode) = modes.get(index as usize) else {
			return;
		};
		if amounts {
			let noted = &mut self.state.player_mut(item.controller).this_turn.noted;
			noted.paid = u32::from(index);
		}
		let card = self.state.object(item.card).card.clone();
		self.events.push(Event::ModeChosen {
			source: item.card,
			card,
			mode: index,
			effect: Box::new(mode.clone()),
			by: (player != item.controller).then_some(player),
		});
		// rules 430.2: an ability that Adds resolved at once: priority did not move.
		let adds = modes.iter().any(Effect::adds);
		self.execute(&item, Some(mode));
		self.resume();
		self.cleanup();
		if self.state.prompt.is_none() && !adds {
			self.chain_changed();
		}
	}

	/// Whether a spell's controller decides to pay to keep it (`Prompt::Unless`).
	pub(crate) fn unless_open(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Unless(_)))
	}

	/// The answer to `Decision::PayUnless`: pay to keep the spell, or let it be countered.
	pub(crate) fn answer_unless(&mut self, pay: bool) {
		let Some(unless) = take_prompt!(self.state, Prompt::Unless(unless) => unless) else {
			return;
		};
		if pay && energy_available(self.pool, &self.state, unless.player) >= unless.energy {
			self.pay_energy(unless.player, unless.energy, &[]);
			self.events.push(Event::PaidUnless {
				player: unless.player,
				spell: unless.spell,
				energy: unless.energy,
			});
		} else {
			self.counter(unless.spell, unless.kind, unless.by, unless.to_hand);
		}
		self.resume();
		self.cleanup();
		if self.state.prompt.is_none() {
			self.chain_changed();
		}
	}

	/// Whether a player decides to pay or not as an instruction resolves (`Prompt::PayOr`).
	pub(crate) fn pay_or_open(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::PayOr { .. }))
	}

	/// The pending `Decision::UseAbility` of a `pay_or`.
	pub(super) fn pay_or_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::PayOr { item, effect }) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: item.controller,
			decision: Decision::UseAbility {
				source: item.card,
				effect: effect.clone(),
			},
		})
	}

	/// The answer to a `pay_or` (rules: cost.pay-or): pay and do its effect, or do the other.
	pub(crate) fn answer_pay_or(&mut self, pay: bool) {
		let Some((item, effect)) =
			take_prompt!(self.state, Prompt::PayOr { item, effect } => (item, effect))
		else {
			return;
		};
		let Effect::PayOr {
			energy,
			power,
			xp,
			effect,
			otherwise,
		} = effect
		else {
			return;
		};
		let player = item.controller;
		if pay
			&& self.state.player(player).xp >= xp
			&& can_pay(
				self.pool,
				&self.state,
				player,
				item.card,
				energy,
				&power,
				false,
			) {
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
			let domains = card_domains(self.pool, &self.state, item.card);
			let paid = Paid::Effect(effect);
			self.pay_resolving(&item, energy, power, domains, false, paid);
		} else {
			self.execute(&item, Some(&otherwise));
		}
		self.resume();
		self.cleanup();
		if self.state.prompt.is_none() {
			self.chain_changed();
		}
	}

	/// Whether a spell's new controller is choosing its targets again (`Prompt::Rechoose`).
	pub(crate) fn rechoosing(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Rechoose(_)))
	}

	/// The pending `Decision::ChooseTarget` of a spell whose targets are chosen again.
	pub(super) fn rechoose_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Rechoose(rechoose)) = &self.state.prompt else {
			return None;
		};
		// rules: control.spell. Its mode first.
		if !rechoose.modes.is_empty() {
			return Some(Pending::Awaiting {
				player: rechoose.player,
				decision: Decision::ChooseMode {
					source: rechoose.spell,
					modes: rechoose.modes.clone(),
				},
			});
		}
		Some(Pending::Awaiting {
			player: rechoose.player,
			decision: Decision::ChooseTarget {
				source: rechoose.spell,
				effect: rechoose.effect.clone(),
			},
		})
	}

	/// "Gain control of a spell. You may make new choices for it." (rules: control.spell).
	pub(super) fn take_spell(&mut self, spell: ObjectId, player: PlayerId) {
		let Some(index) = self.state.chain.iter().rposition(|item| item.card == spell) else {
			return;
		};
		let item = &mut self.state.chain[index];
		item.controller = player;
		let item = item.clone();
		self.events.push(Event::SpellTaken { spell, player });
		let effect = item.ability.clone().or_else(|| {
			self.pool
				.get(&self.state.object(spell).card)
				.and_then(|card| card.effect.as_ref())
				.and_then(|effect| effect.mode(&item.modes))
				.map(Cow::into_owned)
		});
		// "Choose an opponent": one of the new controller's. The player it had stays only
		// while the new controller may choose them.
		if let Some(side) = effect.as_ref().and_then(Effect::player_choice) {
			let players = choosable_players(&self.state, player, side);
			let chosen = item
				.chosen_player
				.filter(|old| players.contains(old))
				.or(players.first().copied());
			self.state.chain[index].chosen_player = chosen;
		}
		// A "Choose one —" spell: its mode is a choice too (not a repeated one's).
		let modes = match self
			.pool
			.get(&self.state.object(spell).card)
			.and_then(|card| card.effect.as_ref())
		{
			Some(Effect::Choose { one, count: 1, .. })
				if item.ability.is_none() && item.repeats.is_empty() && one.len() > 1 =>
			{
				one.clone()
			}
			_ => Vec::new(),
		};
		let Some(effect) = effect.filter(|effect| !effect.slots().is_empty() || !modes.is_empty())
		else {
			return;
		};
		self.state.prompt = Some(Prompt::Rechoose(Box::new(crate::state::Rechoose {
			spell,
			player,
			effect,
			old: item.chosen().collect(),
			chosen: Vec::new(),
			here: item.here,
			modes,
		})));
		self.advance_rechoose();
	}

	/// The answer to the mode of a spell taken: that mode's targets are chosen next (the old
	/// ones are kept only for the mode it had).
	pub(crate) fn answer_rechoose_mode(&mut self, index: u8) {
		let Some(Prompt::Rechoose(rechoose)) = &mut self.state.prompt else {
			return;
		};
		let Some(effect) = rechoose.modes.get(index as usize).cloned() else {
			return;
		};
		rechoose.modes.clear();
		rechoose.effect = effect;
		let spell = rechoose.spell;
		if let Some(item) = self.state.chain.iter_mut().rfind(|item| item.card == spell)
			&& item.modes != [index]
		{
			item.modes = vec![index];
			if let Some(Prompt::Rechoose(rechoose)) = &mut self.state.prompt {
				rechoose.old.clear();
			}
		}
		self.advance_rechoose();
		self.resume();
		self.cleanup();
		if self.state.prompt.is_none() {
			self.chain_changed();
		}
	}

	/// Fills the slots with a single answer (a slot with none keeps its old target), stops at
	/// the next one with a choice, and writes the targets to the spell once all are chosen.
	pub(super) fn advance_rechoose(&mut self) {
		loop {
			let Some(Prompt::Rechoose(rechoose)) = &self.state.prompt else {
				return;
			};
			if !rechoose.modes.is_empty() {
				return;
			}
			let index = rechoose.chosen.len();
			if index >= rechoose.effect.slots().len() {
				let Some(rechoose) =
					take_prompt!(self.state, Prompt::Rechoose(rechoose) => rechoose)
				else {
					return;
				};
				if let Some(item) = self
					.state
					.chain
					.iter_mut()
					.rfind(|item| item.card == rechoose.spell)
				{
					let mut chosen = rechoose.chosen.clone().into_iter();
					item.target = chosen.next().flatten();
					item.later_targets = chosen.collect();
				}
				let before: Vec<ObjectId> = rechoose.old.iter().copied().flatten().collect();
				let units: Vec<ObjectId> = rechoose.chosen.iter().copied().flatten().collect();
				if units != before && !units.is_empty() {
					self.events.push(Event::Rechosen {
						spell: rechoose.spell,
						player: rechoose.player,
						units,
					});
				}
				// rules: control.spell. What it chooses now is chosen: "when chosen" triggers.
				self.chose(
					rechoose.player,
					rechoose.spell,
					rechoose.chosen.into_iter().flatten(),
				);
				return;
			}
			let answers = rechoose_targets(self.pool, &self.state, rechoose);
			let answer = match answers.as_slice() {
				[] => rechoose.old.get(index).copied().flatten(),
				[only] => *only,
				_ => return,
			};
			if let Some(Prompt::Rechoose(rechoose)) = &mut self.state.prompt {
				rechoose.chosen.push(answer);
			}
		}
	}

	/// The answer to `Prompt::Rechoose`: the next target of the spell.
	pub(crate) fn answer_rechoose(&mut self, answer: Option<ObjectId>) {
		if let Some(Prompt::Rechoose(rechoose)) = &mut self.state.prompt {
			rechoose.chosen.push(answer);
		}
		self.advance_rechoose();
		self.resume();
		self.cleanup();
		if self.state.prompt.is_none() {
			self.chain_changed();
		}
	}

	/// The pending `Decision::PayUnless`.
	pub(super) fn unless_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Unless(unless)) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: unless.player,
			decision: Decision::PayUnless {
				source: unless.source,
				spell: unless.spell,
				energy: unless.energy,
			},
		})
	}

	/// The pending `Decision::Predict`, if a player is predicting.
	pub(super) fn predict_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Predict { player, card, .. }) = self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player,
			decision: Decision::Predict { card },
		})
	}
}

/// The play of `card` an effect starts for `player`.
fn drafted(player: PlayerId, card: ObjectId, how: EffectPlay) -> PlayDraft {
	let mut draft = effect_draft(player, card, how.cost, how.to_base);
	draft.reduce = how.reduce;
	draft.anywhere = how.anywhere;
	draft.to_yours = how.to_yours;
	draft.also = how.here;
	draft.only_also = how.same_place && how.or_base;
	draft.recycle = how.recycle;
	draft
}
