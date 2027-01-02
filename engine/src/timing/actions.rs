//! What effects do to cards and players: battlefields, tokens, zone changes, discards,
//! damage and control.

use super::*;

impl Ctx<'_> {
	/// rules: play.adds-battlefield. Adds a battlefield token to the board (no controller);
	/// its index.
	pub(super) fn add_battlefield(&mut self, player: PlayerId, card: CardId) -> u8 {
		let index = self.state.battlefields.len() as u8;
		let id = ObjectId(self.state.objects.len() as u32);
		self.state.objects.push(
			crate::state::GameObject::new(
				id,
				self.pool.intern(&card),
				player,
				player,
				Zone::Battlefield(index),
			)
			.shared(),
		);
		self.state
			.battlefields
			.push(crate::state::BattlefieldState {
				object: id,
				controller: None,
				units: Vec::new(),
				scored_this_turn: Vec::new(),
				contested_by: None,
				facedown: Vec::new(),
				replaced: None,
			});
		self.events.push(Event::BattlefieldAdded {
			player,
			battlefield: id,
			card,
		});
		index
	}

	/// rules: battlefield.replace. Battlefield `index` gets `with` in its place (a token; `None`:
	/// the battlefield it replaced, back from banishment). The place keeps its controller, units,
	/// facedown card and scores; the new card inherits the effects on the old one, which goes to
	/// banishment (a token ceases to exist). False if there is nothing to swap back.
	pub(super) fn replace_battlefield(&mut self, index: u8, with: Option<CardId>) -> bool {
		let at = index as usize;
		let old = self.state.battlefields[at].object;
		let owner = self.state.object(old).owner;
		let new = match &with {
			Some(card) => {
				let id = ObjectId(self.state.objects.len() as u32);
				self.state.objects.push(
					crate::state::GameObject::new(
						id,
						self.pool.intern(card),
						owner,
						owner,
						Zone::Battlefield(index),
					)
					.shared(),
				);
				id
			}
			None => {
				let Some(replaced) = self.state.battlefields[at].replaced else {
					return false;
				};
				if !matches!(self.state.object(replaced).zone, Zone::Banishment(_)) {
					return false;
				}
				let back = self.move_object(replaced, Zone::Battlefield(index), Position::Bottom);
				// A battlefield is not a unit there.
				self.state.battlefields[at]
					.units
					.retain(|unit| *unit != back);
				back
			}
		};
		let from = self.state.object(old).clone();
		let object = self.state.object_mut(new);
		object.grant = from.grant;
		object.turn_grant = from.turn_grant;
		object.keywords = from.keywords;
		object.turn_keywords = from.turn_keywords;
		// The new card is the battlefield from here on: the old one is only leaving.
		self.state.battlefields[at].object = new;
		let gone = self.move_object(old, Zone::Banishment(owner), Position::Bottom);
		// A Brush that replaces a Brush keeps the first battlefield to come back (rule 439.7.b.1).
		let first = self.state.battlefields[at].replaced;
		self.state.battlefields[at].replaced = with.is_some().then(|| first.unwrap_or(gone));
		self.events.push(Event::BattlefieldReplaced {
			battlefield: new,
			card: self.state.object(new).card.clone(),
			replaced: from.card,
		});
		true
	}

	/// rules: keyword.empower. Disempowers an object: one Empowered status is removed (rule
	/// 443.1.b), the last one last.
	pub(super) fn disempower(&mut self, object: ObjectId) {
		let state = self.state.object(object);
		if !state.empowered {
			return;
		}
		if state.empowered_more > 0 {
			self.state.object_mut(object).empowered_more -= 1;
		} else {
			self.state.object_mut(object).empowered = false;
		}
		self.events.push(Event::Disempowered { object });
	}

	/// rule 715.3: Bonus Damage is added to an amount of damage that will be split.
	pub(super) fn split_amount(&self, item: &ChainItem, amount: u32) -> u32 {
		if amount == 0 {
			return 0;
		}
		let here = item.here.or_else(|| battlefield_of(&self.state, item.card));
		amount + self.bonus_damage(item, here)
	}

	/// rules: play.ready-at-held. "Units you play to battlefields you control enter ready."
	pub(super) fn ready_at_held(&self, player: PlayerId, location: Location) -> bool {
		let Location::Battlefield(index) = location else {
			return false;
		};
		self.state.battlefields[index as usize].controller == Some(player)
			&& self
				.state
				.objects
				.iter()
				.filter(|object| object.controller == player && object.zone.is_board())
				.any(|object| {
					effective_card(self.pool, &self.state, object.id)
						.is_some_and(|card| card.has_keyword(Keyword::ReadyAtHeldBattlefields))
				})
	}

	/// rules: token.instead. "If you would play a unit token … while I'm at a battlefield, you
	/// may play a 3 Might Mech unit token … instead": the unit of `player` that says so, and
	/// its token.
	pub(super) fn mech_instead(
		&self,
		player: PlayerId,
	) -> Option<(ObjectId, crate::cards::TokenSpec)> {
		board_units(self.pool, &self.state)
			.into_iter()
			.filter(|id| {
				self.state.object(*id).controller == player
					&& battlefield_of(&self.state, *id).is_some()
			})
			.find_map(|id| {
				self.pool
					.get(&self.state.object(id).card)
					.and_then(|def| def.token_instead.clone())
					.map(|token| (id, token))
			})
	}

	/// "It" for the instructions that follow is the token played last (rules: token.it).
	pub(super) fn token_is_it(&mut self, source: ObjectId, objects: usize) {
		let last = ObjectId(self.state.objects.len() as u32 - 1);
		if self.state.objects.len() > objects
			&& let Some(resume) = &mut self.state.resume
			&& resume.players.is_empty()
			&& resume.item.card == source
		{
			let named = [TargetKind::IT, TargetKind::ME, TargetKind::FIRST];
			let chosen = resume
				.steps
				.iter()
				.flat_map(Effect::kinds)
				.any(|kind| !named.contains(&kind));
			if !chosen {
				resume.item.target = Some(last);
			}
		}
	}

	/// Plays a token (rules 179-187): a new object on the board, played by `player`.
	pub(super) fn create_token(
		&mut self,
		player: PlayerId,
		card: CardId,
		to: Location,
		exhausted: bool,
	) {
		if self.left == 0 || board_ids(&self.state).len() >= MOST_ON_BOARD {
			return;
		}
		self.left -= 1;
		let unit = self
			.pool
			.get(&card)
			.is_some_and(|def| def.card_type == CardType::Unit);
		let id = ObjectId(self.state.objects.len() as u32);
		self.state.objects.push(
			crate::state::GameObject::new(id, self.pool.intern(&card), player, player, to.zone())
				.shared(),
		);
		if let Some(list) = self.state.zone_list_mut(to.zone()) {
			list.push(id);
		}
		// "Your tokens enter ready" (an aura; gear tokens too, and one "played exhausted").
		let enters_ready = Keyword::EntersReady.name();
		let ready = effective_card(self.pool, &self.state, id)
			.is_some_and(|card| card.has_keyword(Keyword::EntersReady))
			|| aura_grants(self.pool, &self.state, id)
				.iter()
				.any(|grant| grant.keywords.iter().any(|keyword| keyword == enters_ready))
			|| (self.state.player(player).this_turn.units_enter_ready
				&& self
					.pool
					.get(&self.state.object(id).card)
					.is_some_and(|card| card.card_type == CardType::Unit));
		self.state.object_mut(id).exhausted = exhausted && !ready;
		self.state.player_mut(player).this_turn.played.push(id);
		self.events.push(Event::TokenPlayed {
			player,
			object: id,
			card,
			to,
		});
		self.queue_triggers(id, When::PLAYED);
		self.queue_played_here(id);
		// A token played is a unit or a gear played (rule 185.2).
		if let Some(def) = self.pool.get(&self.state.object(id).card) {
			self.queue_play_watchers(player, id, def, false, false);
		}
		// rules: trigger.you-play-token.
		if unit {
			self.you_did(player, When::YOU_PLAY_TOKEN);
		}
	}

	/// "When a player plays a unit here" (rules: trigger.played-here): the battlefield a unit is
	/// played to triggers for the player who played it.
	pub(super) fn queue_played_here(&mut self, unit: ObjectId) {
		let Zone::Battlefield(index) = self.state.object(unit).zone else {
			return;
		};
		// Gear too ("the first time they play a unit or gear here"); the opening's kind filters.
		if !matches!(
			card_type(self.pool, &self.state, unit),
			Some(CardType::Unit | CardType::Gear)
		) {
			return;
		}
		let player = self.state.object(unit).controller;
		self.queue_here(On::PlayedHere, index, unit, player);
	}

	/// A battlefield's triggers on something that happened to a unit there ("When a player plays
	/// a unit here", "When a unit here is returned to a player's hand"): `player` controls them
	/// and "it" is the unit.
	pub(super) fn queue_here(&mut self, on: On, index: u8, unit: ObjectId, player: PlayerId) {
		let battlefield = self.state.battlefields[index as usize].object;
		let Some(card) = effective_card(self.pool, &self.state, battlefield) else {
			return;
		};
		let mut whens: Vec<When> = Vec::new();
		for trigger in &card.triggers {
			if trigger.when.on == on
				&& !whens.contains(&trigger.when)
				&& passes(self.pool, &self.state, trigger.when.filter, unit)
			{
				whens.push(trigger.when);
			}
		}
		for when in whens {
			self.queue_triggers_seen(battlefield, when, player, Some(unit));
		}
	}

	/// Puts a card from `player`'s hand into their trash.
	/// Puts a card in a zone (rules: zone.put): not a move and not a death. `by`: the player
	/// whose effect puts it.
	/// Cards recycled together go to the bottom in a random order (rules: recycle.order).
	pub(super) fn random_order(&mut self, cards: &mut [ObjectId]) {
		if cards.len() > 1 {
			self.rng.shuffle(cards);
		}
	}

	pub(super) fn put(&mut self, card: ObjectId, to: PutTo, by: PlayerId) {
		let owner = self.state.object(card).owner;
		let zone = match to {
			PutTo::Base => {
				// rules: recall. Not a move: no move triggers.
				let base = Location::Base(self.state.object(card).controller);
				if self.state.object(card).zone != base.zone() {
					self.relocate(card, base);
					self.events.push(Event::Recalled { unit: card });
				}
				return;
			}
			PutTo::Hand => {
				let from = self.state.object(card).zone;
				let unit = is_unit(self.pool, &self.state, card);
				let returned = self.move_object(card, Zone::Hand(owner), Position::Bottom);
				self.events.push(Event::ReturnedToHand {
					unit: card,
					player: owner,
				});
				// "When a unit here is returned to a player's hand" (rules: trigger.returned-here).
				if let Zone::Battlefield(index) = from
					&& unit
				{
					self.queue_here(On::ReturnedHere, index, returned, owner);
				}
				return;
			}
			PutTo::Trash => Zone::Trash(owner),
			PutTo::Banishment | PutTo::BanishmentKept => Zone::Banishment(owner),
			PutTo::DeckTop | PutTo::DeckBottom | PutTo::DeckTopOrBottom => Zone::MainDeck(owner),
			PutTo::ChampionZone => Zone::ChampionZone(owner),
		};
		let position = if matches!(to, PutTo::DeckTop | PutTo::DeckTopOrBottom) {
			Position::Top
		} else {
			Position::Bottom
		};
		let name = self.state.object(card).card.clone();
		// A card from a hand to a deck is never shown.
		let hidden = matches!(self.state.object(card).zone, Zone::Hand(_))
			&& matches!(zone, Zone::MainDeck(_));
		// Banishment is public: a card from a hand is shown as it goes there.
		if matches!(self.state.object(card).zone, Zone::Hand(_))
			&& matches!(zone, Zone::Banishment(_))
		{
			self.events.push(Event::Revealed {
				by: owner,
				object: card,
				card: name.clone(),
			});
		}
		let placed = self.move_object(card, zone, position);
		// rules: zone.put-top-or-bottom. Its owner chooses: recycle it or keep it on top.
		let asked = to == PutTo::DeckTopOrBottom && self.state.prompt.is_none();
		let to_shown = match to {
			PutTo::DeckTopOrBottom if !asked => PutTo::DeckTop,
			PutTo::BanishmentKept => PutTo::Banishment,
			to => to,
		};
		self.events.push(match hidden {
			true => Event::PutFromHand {
				player: owner,
				to: to_shown,
			},
			false => Event::Put {
				object: card,
				card: name,
				player: owner,
				to: to_shown,
			},
		});
		if asked {
			self.state.object_mut(placed).known_to |= 1 << owner.0;
			self.state.prompt = Some(Prompt::Predict {
				player: owner,
				card: placed,
				next: Vec::new(),
				kept: Vec::new(),
			});
		}
		if matches!(to, PutTo::Banishment | PutTo::BanishmentKept) {
			self.banished(owner, by);
		}
		// rules: trigger.you-recycle.
		if to == PutTo::DeckBottom {
			self.you_did_once(by, When::YOU_RECYCLE);
		}
	}

	/// Tells that `player` recycled these cards, in the order they were looked at or chosen.
	pub(super) fn recycled(&mut self, player: PlayerId, cards: Vec<CardId>, public: bool) {
		self.events.push(Event::Recycled {
			player,
			count: cards.len() as u32,
			cards,
			public,
		});
	}

	/// Whether every player may see a card where it is.
	pub(super) fn known_to_all(&self, card: ObjectId) -> bool {
		let object = self.state.object(card);
		self.state
			.turn_order
			.iter()
			.all(|player| crate::view::can_see(arbiter_x_kernel::Viewer::Player(*player), object))
	}

	/// "When you banish a card you own" (rules: trigger.you-banish): `by` banished a card of
	/// `owner`'s.
	pub(super) fn banished(&mut self, owner: PlayerId, by: PlayerId) {
		if owner != by {
			return;
		}
		self.you_did(by, When::YOU_BANISH);
	}

	/// rules: add.revealed. "As I'm revealed from your deck, [Add] {2}.": its owner adds it.
	pub(super) fn revealed_from_deck(&mut self, card: ObjectId) {
		let energy = self
			.pool
			.get(&self.state.object(card).card)
			.map_or(0, |def| def.keyword_value(Keyword::RevealAdds));
		if energy == 0 {
			return;
		}
		let owner = self.state.object(card).owner;
		self.state.player_mut(owner).rune_pool.energy += energy;
		self.events.push(Event::Added {
			player: owner,
			energy,
			power: Vec::new(),
			only: None,
		});
	}

	/// Fires `when` ("When you banish …", "When you hide a card") on the board objects `player`
	/// controls.
	pub(super) fn you_did(&mut self, player: PlayerId, when: When) {
		self.you_did_except(player, when, ObjectId(u32::MAX));
	}

	/// Same, for watchers other than `except` ("something else").
	pub(super) fn you_did_except(&mut self, player: PlayerId, when: When, except: ObjectId) {
		let watchers: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| {
				(object.zone.is_board() || object.zone == Zone::LegendZone(player))
					&& object.controller == player
					&& object.id != except
			})
			.map(|object| object.id)
			.filter(|id| {
				effective_card(self.pool, &self.state, *id)
					.is_some_and(|card| card.triggers.iter().any(|trigger| trigger.when == when))
			})
			.collect();
		for watcher in watchers {
			self.queue_triggers(watcher, when);
		}
	}

	/// `you_did`, once for all that one cost or effect does ("When you discard one or more
	/// cards"): a watcher whose trigger already waits does not trigger again.
	pub(crate) fn you_did_once(&mut self, player: PlayerId, when: When) {
		let watchers: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| object.zone.is_board() && object.controller == player)
			.map(|object| object.id)
			.filter(|id| {
				effective_card(self.pool, &self.state, *id).is_some_and(|card| {
					card.triggers_on(when).next().is_some()
						&& !card.triggers_on(when).any(|trigger| {
							self.state.pending_triggers.iter().any(|pending| {
								pending.source == *id && pending.effect == trigger.effect
							})
						})
				})
			})
			.collect();
		for watcher in watchers {
			self.queue_triggers(watcher, when);
		}
	}

	pub(super) fn discard(&mut self, player: PlayerId, card: ObjectId) {
		self.state.player_mut(player).this_turn.discarded += 1;
		let owner = self.state.object(card).owner;
		let id = self.state.object(card).card.clone();
		let object = self.move_object(card, Zone::Trash(owner), Position::Bottom);
		self.state.player_mut(player).this_turn.last_discarded = Some(object);
		self.events.push(Event::Discarded {
			player,
			object,
			card: id,
		});
		// "When you discard me" (rules: trigger.discarded).
		self.happened(On::Discarded, &[object]);
		// rules: trigger.you-discard.
		self.you_did_once(player, When::YOU_DISCARD);
	}

	/// The answer to `Decision::Discard`: one card; after the last one, the instructions that
	/// followed the discard run.
	pub(crate) fn answer_discard(&mut self, card: ObjectId) {
		let Some(mut discarding) =
			take_prompt!(self.state, Prompt::Discard(discarding) => discarding)
		else {
			return;
		};
		self.discard(discarding.player, card);
		discarding.count -= 1;
		if discarding.count > 0 && !self.state.player(discarding.player).hand.is_empty() {
			self.state.prompt = Some(Prompt::Discard(discarding));
			return;
		}
		self.resume();
		self.cleanup();
	}

	/// The answer to `Prompt::Token`: the next token enters at `to`; after the last one, the
	/// instructions that followed run, "it" being that token (rules: token.place, token.it).
	pub(crate) fn place_token(&mut self, to: Location) {
		let Some(mut placing) = take_prompt!(self.state, Prompt::Token(placing) => placing) else {
			return;
		};
		if placing.exhausted.is_empty() {
			return;
		}
		let exhausted = placing.exhausted.remove(0);
		let player = placing.item.controller;
		let objects = self.state.objects.len();
		self.create_token(player, placing.token.clone(), to, exhausted);
		if (placing.to_ready.len() as u32) < placing.ready_first {
			placing.to_ready.push(ObjectId(objects as u32));
		}
		if !placing.exhausted.is_empty() && self.state.prompt.is_none() {
			self.state.prompt = Some(Prompt::Token(placing));
			return;
		}
		for token in std::mem::take(&mut placing.to_ready) {
			self.ready_by_effect(player, token);
		}
		self.token_is_it(placing.item.card, objects);
		self.resume();
		self.cleanup();
	}

	/// Whether a player chooses where a unit token enters (`Prompt::Token`).
	pub(crate) fn placing_token(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Token(_)))
	}

	/// The pending `Decision::ChooseDestination` of unit tokens being played.
	pub(super) fn token_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Token(placing)) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: placing.item.controller,
			decision: Decision::ChooseDestination {
				source: placing.item.card,
				unit: placing.item.card,
			},
		})
	}

	/// The pending `Decision::Discard`.
	pub(super) fn discard_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Discard(discarding)) = &self.state.prompt else {
			return None;
		};
		Some(Pending::Awaiting {
			player: discarding.player,
			decision: Decision::Discard {
				count: discarding.count,
			},
		})
	}

	/// Damage a spell or ability deals: "Spells and abilities affecting units here each deal 1
	/// Bonus Damage." adds 1 to each instance at such a battlefield, and each "Your spells and
	/// abilities deal 1 Bonus Damage." of the dealer's units 1 more, and each "Abilities of
	/// friendly gear deal 1 Bonus Damage." 1 more for a gear's ability (rules: damage.bonus).
	pub(super) fn effect_damage(&mut self, item: &ChainItem, unit: ObjectId, amount: u32) {
		self.effect_damage_of(item, unit, amount, false);
	}

	/// Same; `split`: a share of damage split among units, whose Bonus Damage was added to the
	/// amount split (rule 715.3).
	pub(super) fn effect_damage_of(
		&mut self,
		item: &ChainItem,
		unit: ObjectId,
		amount: u32,
		split: bool,
	) {
		let dealer = item.controller;
		if self.spell_damage_prevented(unit, amount) {
			return;
		}
		// rules: damage.ward-effects. "Prevent all damage that enemy spells and abilities would
		// deal to me."
		if amount > 0
			&& self.state.object(unit).controller != dealer
			&& effective_card(self.pool, &self.state, unit)
				.is_some_and(|card| card.has_keyword(Keyword::WardEnemyEffects))
		{
			self.events.push(Event::DamagePrevented { unit, amount });
			return;
		}
		// rules: effect.spell-hits. "For each time this spell has dealt damage this turn".
		if amount > 0 && item.ability.is_none() {
			let card = self.state.object(item.card).card.clone();
			match self
				.state
				.spell_hits
				.iter_mut()
				.find(|(other, _)| *other == card)
			{
				Some((_, times)) => *times += 1,
				None => self.state.spell_hits.push((card, 1)),
			}
		}
		let bonus = if split || amount == 0 {
			0
		} else {
			let here = match self.state.object(unit).zone {
				Zone::Battlefield(index) => Some(index),
				_ => None,
			};
			self.bonus_damage(item, here)
		};
		self.deal(unit, amount + bonus, Some(dealer));
	}

	/// rules: damage.bonus. The Bonus Damage a spell or an ability of `item` deals to a unit at
	/// the battlefield `here` (`None`: not at one).
	pub(super) fn bonus_damage(&self, item: &ChainItem, here: Option<u8>) -> u32 {
		let yours = units_bonus_damage(
			self.pool,
			&self.state,
			item.controller,
			item.card,
			item.ability.is_some(),
		);
		// "The next spell you play this turn deals 1 Bonus Damage.": the spell's own.
		let spell = item.ability.is_none()
			&& self
				.pool
				.get(&self.state.object(item.card).card)
				.is_some_and(|card| card.card_type == CardType::Spell);
		let own: u32 = match spell {
			true => given_bonus_damage(&self.state.object(item.card).turn_keywords),
			false => 0,
		};
		let at = here.is_some_and(|index| {
			let battlefield = self.state.battlefields[index as usize].object;
			self.pool
				.get(&self.state.object(battlefield).card)
				.is_some_and(|card| card.has_keyword(Keyword::BonusDamageHere))
		});
		yours + own + u32::from(at)
	}

	/// "Prevent all spell and ability damage this turn" (rules: damage.prevent-spells): the
	/// whole amount is prevented.
	pub(super) fn spell_damage_prevented(&mut self, unit: ObjectId, amount: u32) -> bool {
		let prevented = self
			.state
			.players
			.iter()
			.any(|player| player.this_turn.spell_damage_prevented);
		if prevented && amount > 0 {
			self.events.push(Event::DamagePrevented { unit, amount });
		}
		prevented
	}

	/// `player` takes control of the permanent `object`, which goes to their base, detached
	/// (rules: control.until-leaves).
	pub(crate) fn take_control(&mut self, object: ObjectId, player: PlayerId) {
		let zone = self.state.object(object).zone;
		if let Some(list) = self.state.zone_list_mut(zone) {
			list.retain(|other| *other != object);
		}
		let base = Zone::Base(player);
		if let Some(list) = self.state.zone_list_mut(base) {
			list.push(object);
		}
		let moved = self.state.object_mut(object);
		moved.zone = base;
		moved.controller = player;
		if moved.attached_to.take().is_some() {
			self.events.push(Event::Detached { gear: object });
		}
		self.events.push(Event::ControlTaken { object, player });
	}

	/// rules: control.take-here. `unit` stays where it is under `player`: its battlefield
	/// becomes contested by them (a combat if other enemies are there, else a conquest).
	pub(crate) fn take_control_here(&mut self, unit: ObjectId, player: PlayerId) {
		self.state.object_mut(unit).controller = player;
		self.events.push(Event::ControlTaken {
			object: unit,
			player,
		});
		if let Zone::Battlefield(index) = self.state.object(unit).zone {
			self.contest(index, player);
		}
	}

	/// rules: replacement.chosen-to-might. "If a spell or ability that chooses me would stun
	/// me, give me -Might, or return me to hand, give me +3 Might instead.": `true` if `unit`,
	/// chosen by `item`, got the Might instead.
	pub(super) fn spurned(&mut self, item: &ChainItem, unit: ObjectId) -> bool {
		let chosen = unit != item.card && item.chosen().any(|target| target == Some(unit));
		if chosen
			&& self.state.object(unit).zone.is_board()
			&& effective_card(self.pool, &self.state, unit)
				.is_some_and(|card| card.has_keyword(Keyword::Unshaken))
		{
			self.state.object_mut(unit).add_might(3);
			self.events.push(Event::Buffed {
				unit,
				amount: 3,
				until: Until::Turn,
			});
			true
		} else {
			false
		}
	}

	pub(super) fn deal(&mut self, unit: ObjectId, amount: u32, dealer: Option<PlayerId>) {
		// rules: damage.prevent. "I can't be dealt damage unless I'm in combat."
		if amount > 0
			&& prohibited(
				self.pool,
				&self.state,
				Act::BeDealtDamage,
				self.state.object(unit).controller,
				Some(unit),
				battlefield_of(&self.state, unit),
			) {
			self.events.push(Event::DamagePrevented { unit, amount });
			return;
		}
		// rules: damage.prevent-next.
		if amount > 0 && self.state.object(unit).prevent_next {
			self.state.object_mut(unit).prevent_next = false;
			self.events.push(Event::DamagePrevented { unit, amount });
			return;
		}
		// rules: damage.double.
		let amount = if self.state.object(unit).double_damage {
			amount * 2
		} else {
			amount
		};
		// rules: damage.prevent.
		let prevented = amount.min(self.state.object(unit).prevent);
		if prevented > 0 {
			self.state.object_mut(unit).prevent -= prevented;
			self.events.push(Event::DamagePrevented {
				unit,
				amount: prevented,
			});
		}
		let amount = amount - prevented;
		if amount == 0 {
			return;
		}
		let object = self.state.object_mut(unit);
		object.damage = object.damage.saturating_add(amount);
		object.damaged = true;
		let total = object.damage;
		// rule 142.3: whose damage it is (rules: damage.any-kills, read as lethal damage is
		// checked).
		if let Some(dealer) = dealer {
			self.state.object_mut(unit).damaged_by |= 1 << dealer.0;
		}
		self.events.push(Event::DamageDealt {
			unit,
			amount,
			total,
		});
		// "When any unit takes damage this turn, kill it."
		self.fire_later(None, Moment::UnitDamaged, |_| true, Some(unit));
		// "Kill it the next time it takes damage this turn."
		self.fire_later(None, Moment::ItDamaged, |_| true, Some(unit));
	}
}

/// The Bonus Damage keywords given to a spell add up to ("bonus-damage:1").
pub(super) fn given_bonus_damage(keywords: &[String]) -> u32 {
	keywords
		.iter()
		.filter_map(|keyword| keyword.split_once(':'))
		.filter(|(name, _)| *name == Keyword::BonusDamage.name())
		.filter_map(|(_, value)| value.parse::<u32>().ok())
		.sum()
}

/// The Bonus Damage the units of `dealer` give to the spell `source`, or to an `ability` of it.
pub(super) fn units_bonus_damage(
	pool: &CardPool,
	state: &GameState,
	dealer: PlayerId,
	source: ObjectId,
	ability: bool,
) -> u32 {
	let gear_ability = ability
		&& pool
			.get(&state.object(source).card)
			.is_some_and(crate::cards::CardDef::is_gear);
	board_units(pool, state)
		.into_iter()
		.filter(|unit| state.object(*unit).controller == dealer)
		.filter_map(|unit| effective_card(pool, state, unit))
		.map(|card| {
			card.keyword_value(Keyword::BonusDamage)
				+ u32::from(gear_ability && card.has_keyword(Keyword::GearBonusDamage))
		})
		.sum()
}
