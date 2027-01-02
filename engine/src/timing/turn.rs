//! The game's course: setup and mulligans, the turn's phases, what is asked next
//! (`advance`), drawing, scoring and the end of the game.

use std::sync::Arc;

use super::*;
use crate::event::DeckKind;
use crate::setup::GameSetup;
use crate::state::{BattlefieldState, GameObject, Mode, Phase};

/// Opening hand size.
const OPENING_HAND: u32 = 4;
/// Maximum cards set aside during the mulligan.
const MULLIGAN_MAX: u8 = 2;
/// Runes channeled per Channel Phase.
const RUNES_PER_CHANNEL: u32 = 2;
/// Cards drawn per Draw Phase.
const CARDS_PER_DRAW: u32 = 1;

impl Ctx<'_> {
	// ----------------------------------------------------------------- setup

	pub(crate) fn perform_setup(&mut self, setup: &GameSetup) {
		let overrides = &setup.overrides;
		for (seat, deck) in setup.decks.iter().enumerate() {
			let player = PlayerId(seat as u8);
			self.create_object(&deck.legend, player, Zone::LegendZone(player));
			self.state.player_mut(player).extra_legends = deck.extra_legends.clone();
			self.create_object(&deck.champion, player, Zone::ChampionZone(player));
			self.state.player_mut(player).chosen_champion = Some(deck.champion.clone());
			for card in &deck.main_deck {
				self.create_object(card, player, Zone::MainDeck(player));
			}
			for card in &deck.rune_deck {
				self.create_object(card, player, Zone::RuneDeck(player));
			}
		}

		// Battlefields (Duel: each player randomly selects one of theirs, or brings the one
		// chosen before the game; the others are removed).
		for (seat, deck) in setup.decks.iter().enumerate() {
			let player = PlayerId(seat as u8);
			if deck.battlefields.is_empty() {
				continue;
			}
			let chosen = overrides
				.battlefields
				.get(&player)
				.and_then(|chosen| deck.battlefields.iter().position(|card| card == chosen));
			let pick = match chosen {
				Some(pick) => pick,
				None => self.rng.below(deck.battlefields.len() as u32) as usize,
			};
			let index = self.state.battlefields.len() as u8;
			let object =
				self.create_object(&deck.battlefields[pick], player, Zone::Battlefield(index));
			let controller = overrides.battlefield_controllers.get(&index).copied();
			self.state.battlefields.push(BattlefieldState {
				object,
				controller,
				units: Vec::new(),
				scored_this_turn: Vec::new(),
				contested_by: None,
				facedown: Vec::new(),
				replaced: None,
			});
			self.events.push(Event::BattlefieldSelected {
				player,
				battlefield: object,
				card: deck.battlefields[pick].clone(),
			});
			// "Increase the points needed to win the game by 1." (rules: victory.raise).
			if self
				.pool
				.get(&deck.battlefields[pick])
				.is_some_and(|card| card.has_keyword(Keyword::RaiseVictoryScore))
			{
				self.state.victory_score += 1;
			}
		}

		for seat in 0..setup.decks.len() {
			let player = PlayerId(seat as u8);
			let mut deck = std::mem::take(&mut self.state.player_mut(player).main_deck);
			self.rng.shuffle(&mut deck);
			self.state.player_mut(player).main_deck = deck;
			self.events.push(Event::Shuffled {
				player,
				deck: DeckKind::Main,
			});
			let mut runes = std::mem::take(&mut self.state.player_mut(player).rune_deck);
			self.rng.shuffle(&mut runes);
			self.state.player_mut(player).rune_deck = runes;
			self.events.push(Event::Shuffled {
				player,
				deck: DeckKind::Rune,
			});
		}

		let player_count = setup.decks.len();
		let first = overrides
			.first_player
			.unwrap_or_else(|| PlayerId(self.rng.below(player_count as u32) as u8));
		self.state.turn_order = (0..player_count)
			.map(|offset| PlayerId(((first.index() + offset) % player_count) as u8))
			.collect();
		self.state.turn.player = first;
		self.events.push(Event::GameStarted {
			first_player: first,
		});

		for (player, points) in &overrides.points {
			self.state.player_mut(*player).points = *points;
		}
		for (player, xp) in &overrides.xp {
			self.state.player_mut(*player).xp = *xp;
		}
		for seat in 0..player_count {
			self.draw(PlayerId(seat as u8), OPENING_HAND);
		}
		self.apply_board_overrides(overrides);
		if overrides.skip_mulligan {
			for player in &mut self.state.players {
				player.mulligan_done = true;
			}
		}
	}

	/// Test overrides that build a specific board (scenarios, puzzles).
	fn apply_board_overrides(&mut self, overrides: &crate::setup::TestOverrides) {
		for (player, cards) in &overrides.hand {
			let drawn = std::mem::take(&mut self.state.player_mut(*player).hand);
			for id in drawn {
				self.state.object_mut(id).zone = Zone::MainDeck(*player);
				self.state.player_mut(*player).main_deck.push(id);
			}
			for card in cards {
				self.create_object(card, *player, Zone::Hand(*player));
			}
		}
		for (player, cards) in &overrides.deck_top {
			for card in cards.iter().rev() {
				let id = self.create_object(card, *player, Zone::Gone);
				self.state.object_mut(id).zone = Zone::MainDeck(*player);
				self.state.player_mut(*player).main_deck.insert(0, id);
			}
		}
		for (player, cards) in &overrides.base {
			for card in cards {
				self.create_object(card, *player, Zone::Base(*player));
			}
		}
		for (player, cards) in &overrides.trash {
			for card in cards {
				self.create_object(card, *player, Zone::Trash(*player));
			}
		}
		for (player, count) in &overrides.runes {
			self.channel(*player, *count, false);
		}
		for (index, by_player) in &overrides.battlefield_units {
			if *index as usize >= self.state.battlefields.len() {
				continue;
			}
			for (player, cards) in by_player {
				for card in cards {
					let id = self.create_object(card, *player, Zone::Gone);
					self.state.object_mut(id).zone = Zone::Battlefield(*index);
					self.state.battlefields[*index as usize].units.push(id);
				}
			}
		}
	}

	/// Creates a brand-new object (setup only). Battlefield cards are not put in `units`.
	fn create_object(&mut self, card: &CardId, owner: PlayerId, zone: Zone) -> ObjectId {
		let id = ObjectId(self.state.objects.len() as u32);
		self.state
			.objects
			.push(GameObject::new(id, self.pool.intern(card), owner, owner, zone).shared());
		if !matches!(zone, Zone::Battlefield(_))
			&& let Some(list) = self.state.zone_list_mut(zone)
		{
			list.push(id);
		}
		id
	}

	// ----------------------------------------------------------------- turn machine

	/// Runs automatic steps until a player must decide or the game ends.
	/// Idempotent at decision points (required by the `Ruleset` contract).
	pub(crate) fn advance(&mut self) -> Pending<Decision> {
		arbiter_x_kernel::prof!("machine_advance");
		loop {
			if let Some(winner) = self.state.winner {
				self.state.turn.phase = Phase::GameOver;
				return Pending::GameOver {
					winner: Some(winner),
				};
			}
			let player = self.state.turn.player;
			match self.state.turn.phase {
				Phase::Setup => {
					let next = self
						.state
						.active_players()
						.find(|id| !self.state.player(*id).mulligan_done);
					if let Some(next) = next {
						return Pending::Awaiting {
							player: next,
							decision: Decision::Mulligan { max: MULLIGAN_MAX },
						};
					}
					let first = self.state.turn_order[0];
					self.begin_turn(first);
				}
				Phase::Awaken => {
					// rules: turn.awaken. Ready everything the turn player controls.
					let mut readied = Vec::new();
					// rules: prohibition.awaken. "Units don't ready during the Awaken Phase."
					// rules: prohibition.ready. "I can't be readied."
					let never: Vec<ObjectId> = crate::timing::board_objects(self.pool, &self.state)
						.into_iter()
						.filter(|object| {
							crate::timing::prohibited(
								self.pool,
								&self.state,
								Act::BeReadied,
								player,
								Some(*object),
								None,
							)
						})
						.collect();
					let kept: Vec<ObjectId> = if crate::timing::prohibited(
						self.pool,
						&self.state,
						Act::ReadyInAwaken,
						player,
						None,
						None,
					) {
						crate::timing::board_units(self.pool, &self.state)
					} else {
						Vec::new()
					};
					for object in self.state.objects.iter_mut() {
						if object.exhausted
							&& object.controller == player
							&& object.zone.is_board()
							&& !kept.contains(&object.id)
							&& !never.contains(&object.id)
						{
							readied.push(object.id);
							Arc::make_mut(object).change().exhausted = false;
						}
					}
					self.events.push(Event::ReadiedAll { player });
					// "When I become ready" (rules: trigger.ready).
					self.happened(On::BecameReady, &readied);
					// "When you ready me" (rules: trigger.chosen): the turn player readies them.
					self.happened(On::Readied, &readied);
					self.enter_phase(Phase::Beginning);
				}
				Phase::Beginning => {
					// rules: turn.beginning. "At the start of your turn" triggers (queued on entry)
					// go on the chain and resolve before Scoring.
					if let Some(pending) = self.phase_window() {
						return pending;
					}
					if self.state.winner.is_none() {
						self.enter_phase(Phase::Scoring);
					}
				}
				Phase::Scoring => {
					// rules: turn.beginning.scoring. Hold every battlefield the turn player controls.
					for index in 0..self.state.battlefields.len() {
						let battlefield = &self.state.battlefields[index];
						if battlefield.controller == Some(player)
							&& !battlefield.scored_this_turn.contains(&player)
						{
							if crate::timing::cant_score_at(
								self.pool,
								&self.state,
								player,
								index as u8,
							) {
								self.events.push(Event::NotScored {
									player,
									battlefield: index as u8,
								});
								continue;
							}
							self.state.battlefields[index].scored_this_turn.push(player);
							if self.gain_points(player, 1, PointReason::Hold) {
								// rules: trigger.scored. "When I score".
								let there = crate::timing::units_of_at(
									self.pool,
									&self.state,
									player,
									crate::Location::Battlefield(index as u8),
								);
								self.happened(On::Scored, &there);
							}
							// rules: effect.banish-until-hold. "When they hold, return it to their
							// hand."
							let back: Vec<ObjectId> = self
								.state
								.until_hold
								.iter()
								.copied()
								.filter(|card| {
									self.state.object(*card).zone == Zone::Banishment(player)
								})
								.collect();
							let waiting: Vec<ObjectId> = self
								.state
								.until_hold
								.iter()
								.copied()
								.filter(|card| {
									!back.contains(card)
										&& matches!(
											self.state.object(*card).zone,
											Zone::Banishment(_)
										)
								})
								.collect();
							self.state.until_hold = waiting;
							for card in back {
								self.move_object(card, Zone::Hand(player), Position::Bottom);
								self.events
									.push(Event::ReturnedToHand { unit: card, player });
							}
							// rules: trigger.hold. Hold abilities of the player's units there (and
							// "When you hold here" of their gear there).
							let units = self.state.battlefields[index].units.clone();
							for unit in &units {
								if self.state.object(*unit).controller == player {
									self.queue_triggers(*unit, When::HOLD);
								}
							}
							// rules: keyword.deploy. "When an opponent holds here, kill this."
							for gear in units {
								let object = self.state.object(gear);
								let controller = object.controller;
								if controller != player
									&& crate::timing::effective_card(self.pool, &self.state, gear)
										.is_some_and(|card| {
											card.card_type == CardType::Gear
												&& card.has_keyword(Keyword::Deploy)
										}) {
									self.triggers(PendingTrigger {
										source: gear,
										controller,
										effect: Effect::Kill {
											target: TargetKind::ME,
										},
										optional: false,
										here: None,
										it: None,
										targets: Vec::new(),
										chosen_player: None,
									});
								}
							}
							// rules: trigger.battlefield. "When you hold here".
							let battlefield = self.state.battlefields[index].object;
							self.queue_triggers_for(battlefield, When::HOLD, player);
							// A legend's "When you hold".
							// "it" is the battlefield held.
							for legend in self.state.player(player).legend_zone.clone() {
								self.queue_triggers_seen(
									legend,
									When::HOLD,
									player,
									Some(battlefield),
								);
							}
						}
					}
					self.cleanup();
					if let Some(pending) = self.phase_window() {
						return pending;
					}
					if self.state.winner.is_none() {
						self.enter_phase(Phase::Channel);
					}
				}
				Phase::Channel => {
					// rules: turn.channel + mode.duel.first-turn (second player channels one extra rune).
					let mut count = RUNES_PER_CHANNEL;
					if self.state.mode == Mode::Duel
						&& self.state.turn_order.get(1) == Some(&player)
						&& self.state.player(player).turns_taken == 1
					{
						count += 1;
					}
					// rules: prohibition.channel. "Players only channel 1 rune at the start of
					// their Channel Phase."
					if crate::timing::prohibited(
						self.pool,
						&self.state,
						Act::ChannelMore,
						player,
						None,
						None,
					) {
						count = 1;
					}
					self.channel(player, count, false);
					self.enter_phase(Phase::Draw);
				}
				Phase::Draw => {
					// rules: turn.draw (Burn Out first if the deck is empty); turn.skip-draw.
					if !permanent_has(self.pool, &self.state, player, Keyword::SkipDraw) {
						self.draw(player, CARDS_PER_DRAW);
					}
					self.cleanup();
					if self.state.winner.is_none() {
						self.enter_phase(Phase::Main);
						self.empty_rune_pools();
					}
				}
				Phase::Main => {
					if let Some(pending) = self.main_phase_step() {
						return pending;
					}
				}
				Phase::Ending => {
					// rules: turn.ending. "At the end of your turn" triggers (queued on entry) go on
					// the chain and resolve before Expiration.
					if let Some(pending) = self.phase_window() {
						return pending;
					}
					if self.state.winner.is_none() {
						// "This turn" instructions that still wait expire (rule 317.2.c).
						if !self.state.delayed.is_empty() {
							self.state.delayed.clear();
						}
						self.enter_phase(Phase::Expiration);
					}
				}
				Phase::Expiration => {
					// What the step put on the chain resolves first; then the step starts again.
					if self.state.expiring {
						if let Some(pending) = self.phase_window() {
							return pending;
						}
						self.state.expiring = false;
					}
					// rules: turn.ending.expiration (ending special cleanup: heal, expire, empty pools).
					// Only what has something to expire: a line a bot tries shares its objects
					// with the state it started from, and changing one copies it.
					for object in self.state.objects.iter_mut() {
						if !object.expires() {
							continue;
						}
						let object = Arc::make_mut(object).change();
						object.damage = 0;
						object.damaged_by = 0;
						// Step 3d: "this turn" effects expire (rules: stun).
						object.stunned = false;
						object.damaged = false;
						object.conquered = false;
						object.might_bonus = 0;
						object.turn_keywords.clear();
						object.combat_keywords.clear();
						object.turn_grant = Default::default();
						// rules: replacement.die. "… this turn" shields end.
						object.shields.clear();
						object.base_might = None;
						object.prevent = 0;
						object.prevent_next = false;
						object.double_damage = false;
						object.moves = 0;
					}
					self.events.push(Event::UnitsHealed);
					self.empty_rune_pools();
					self.cleanup();
					// rule 317.2.f: if anything goes on the chain during the step, the step is
					// done again after it (at most 8 times in a turn).
					let busy = self.state.prompt.is_some()
						|| !self.state.pending_triggers.is_empty()
						|| !self.state.chain.is_empty();
					if busy && self.state.winner.is_none() && self.state.expirations < 8 {
						self.state.expirations += 1;
						self.state.expiring = true;
					} else {
						self.state.expirations = 0;
						// rules: turn.extra. An extra turn comes first, the latest one first.
						// It does not change the turn order (rule 737): the player whose turn
						// would have come takes it after the extra turns.
						let after = self
							.state
							.turn_after_extra
							.take()
							.unwrap_or_else(|| self.state.next_active_after(player));
						let next = match self.state.extra_turns.pop() {
							Some(extra) if !self.state.player(extra).conceded => {
								self.state.turn_after_extra = Some(after);
								extra
							}
							_ => after,
						};
						self.begin_turn(next);
					}
				}
				Phase::GameOver => {
					return Pending::GameOver {
						winner: self.state.winner,
					};
				}
			}
		}
	}

	fn begin_turn(&mut self, player: PlayerId) {
		self.state.turn.number += 1;
		self.state.turn.player = player;
		self.state.player_mut(player).turns_taken += 1;
		for state in self.state.players.iter_mut() {
			// "this turn" (rules: keyword.legion, trigger.once, …).
			state.this_turn = crate::state::TurnFlags::default();
		}
		self.state.spell_hits.clear();
		for battlefield in &mut self.state.battlefields {
			battlefield.scored_this_turn.clear();
		}
		self.events.push(Event::TurnStarted {
			player,
			number: self.state.turn.number,
		});
		self.enter_phase(Phase::Awaken);
	}

	pub(crate) fn enter_phase(&mut self, phase: Phase) {
		self.state.turn.phase = phase;
		self.events.push(Event::PhaseEntered { phase });
		// rules: effect.later. "At the start of your next Main Phase, …".
		if phase == Phase::Main {
			let player = self.state.turn.player;
			self.fire_later(
				Some(player),
				crate::cards::Moment::MainPhase,
				|_| true,
				None,
			);
		}
		// rules: trigger.turn. Start/end of turn abilities of what the turn player controls.
		let when = match phase {
			Phase::Beginning => When::START_OF_TURN,
			Phase::Main => When::START_OF_MAIN,
			Phase::Ending => When::END_OF_TURN,
			_ => return,
		};
		let player = self.state.turn.player;
		let battlefields: Vec<(ObjectId, Option<PlayerId>)> = self
			.state
			.battlefields
			.iter()
			.map(|battlefield| (battlefield.object, battlefield.controller))
			.collect();
		let sources: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| object.controller == player && object.zone.is_board())
			.filter(|object| !battlefields.iter().any(|(id, _)| *id == object.id))
			.map(|object| object.id)
			.collect();
		for source in sources {
			self.queue_triggers(source, when);
		}
		// rule 190.6: a battlefield's "your turn" is its controller's; "each player's" is every
		// turn's, for the turn player (rules: trigger.each-turn).
		for (battlefield, controller) in battlefields {
			if controller == Some(player) {
				self.queue_triggers_for(battlefield, when, player);
			}
			if phase == Phase::Beginning {
				self.queue_triggers_for(battlefield, When::EACH_START_OF_TURN, player);
			}
		}
		// rules: effect.end-of-turn. What waited for this turn's end triggers now.
		if phase == Phase::Ending {
			// rules: play.permit. "Until your next Ending Phase": lost as it begins.
			self.state.permits.retain(|(owner, _)| *owner != player);
			// What waits for another moment stays until the Expiration step (rule 317.2.c).
			let (later, now): (Vec<_>, Vec<_>) = std::mem::take(&mut self.state.delayed)
				.into_iter()
				.partition(|trigger| matches!(trigger.effect, Effect::Later { .. }));
			for trigger in now {
				self.triggers(trigger);
			}
			if !later.is_empty() {
				self.state.delayed = later;
			}
		}
	}

	// ----------------------------------------------------------------- game actions

	/// Moves an object to another zone. The moved card becomes a new object (new id).
	pub(crate) fn move_object(&mut self, id: ObjectId, to: Zone, position: Position) -> ObjectId {
		let old = self.state.object(id).clone();
		// rules: trigger.leaves-board. "When this leaves the board", seen as it leaves.
		if old.zone.is_board() && !to.is_board() {
			self.happened(On::LeftBoard, &[id]);
		}
		// rules: control.until-leaves. What it took goes back; what was taken is no longer.
		if old.zone.is_board() && !to.is_board() {
			let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.state.borrowed)
				.into_iter()
				.partition(|(object, _, source)| *source == id || *object == id);
			self.state.borrowed = kept;
			for (object, player, source) in ended {
				if source == id && self.state.object(object).zone.is_board() {
					self.take_control(object, player);
				}
			}
		}
		// rules: effect.add-legend. "… while I'm on the board": the legend it added leaves.
		if old.zone.is_board() && !to.is_board() && old.zone != Zone::LegendZone(old.owner) {
			for player in 0..self.state.players.len() {
				let added: Vec<ObjectId> = self.state.players[player]
					.legend_zone
					.iter()
					.copied()
					.filter(|legend| self.state.object(*legend).chosen_by == Some(id))
					.collect();
				for legend in added {
					self.state.players[player]
						.legend_zone
						.retain(|other| *other != legend);
					let object = self.state.object_mut(legend);
					object.zone = Zone::Gone;
					let (owner, card) = (object.owner, object.card.clone());
					self.events.push(Event::LegendLeft {
						player: owner,
						object: legend,
						card,
					});
				}
			}
		}
		// rules 186.1: a token put into a non-board zone (other than the chain) ceases to exist.
		let token = self.pool.get(&old.card).is_some_and(|card| card.token);
		let to = match to {
			_ if token && !to.is_board() && to != Zone::Chain => Zone::Gone,
			// rules: replacement.trash-to-banish. "If a card would go to your trash from anywhere
			// other than your Main Deck, banish it instead."
			Zone::Trash(owner)
				if !matches!(old.zone, Zone::MainDeck(_) | Zone::Trash(_))
					&& permanent_has(self.pool, &self.state, owner, Keyword::TrashToBanish) =>
			{
				Zone::Banishment(owner)
			}
			_ => to,
		};
		if let Some(list) = self.state.zone_list_mut(old.zone) {
			list.retain(|other| *other != id);
		}
		self.state.object_mut(id).zone = Zone::Gone;
		if old.zone.is_board() {
			self.state.object_mut(id).left_from = Some(old.zone);
		}
		let new_id = ObjectId(self.state.objects.len() as u32);
		self.state.object_mut(id).moved_to = Some(new_id);
		let controller = if to.is_board() {
			old.controller
		} else {
			old.owner
		};
		self.state
			.objects
			.push(GameObject::new(new_id, old.card, old.owner, controller, to).shared());
		// rules: attachment. A unit leaving the board leaves its Equipment where it is,
		// detached.
		if old.zone.is_board() {
			let attached: Vec<ObjectId> = self
				.state
				.objects
				.iter()
				.filter(|object| object.attached_to == Some(id) && object.zone.is_board())
				.map(|object| object.id)
				.collect();
			for gear in attached {
				self.state.object_mut(gear).attached_to = None;
				self.events.push(Event::Detached { gear });
			}
		}
		if let Some(list) = self.state.zone_list_mut(to) {
			match position {
				Position::Top => list.insert(0, new_id),
				Position::Bottom => list.push(new_id),
			}
		}
		new_id
	}

	/// Draws `count` cards; an empty deck triggers Burn Out first (rules: burn-out).
	pub(crate) fn draw(&mut self, player: PlayerId, count: u32) {
		for _ in 0..count {
			// rules: burn-out. A Main Deck still empty after a burn out burns out again, until
			// someone wins.
			let mut repeated = false;
			while self.state.player(player).main_deck.is_empty() {
				self.burn_out(player, repeated);
				if self.state.winner.is_some() {
					return;
				}
				repeated = true;
			}
			if !self.draw_one(player) {
				continue;
			}
		}
	}

	/// Burn N: the top cards of the Main Deck to the trash, one at a time; an empty Main Deck
	/// burns out first, as for a draw.
	pub(crate) fn burn(&mut self, player: PlayerId, count: u32) {
		for _ in 0..count {
			// rules: burn-out. A Main Deck still empty after a burn out burns out again, until
			// someone wins.
			let mut repeated = false;
			while self.state.player(player).main_deck.is_empty() {
				self.burn_out(player, repeated);
				if self.state.winner.is_some() {
					return;
				}
				repeated = true;
			}
			let Some(&top) = self.state.player(player).main_deck.first() else {
				continue;
			};
			let burned = self.move_object(top, Zone::Trash(player), Position::Bottom);
			let card = self.state.object(burned).card.clone();
			self.events.push(Event::Burned {
				player,
				object: burned,
				card,
			});
		}
	}

	/// Moves the top card of the Main Deck to the hand, if any (no Burn Out).
	pub(crate) fn draw_one(&mut self, player: PlayerId) -> bool {
		let Some(&top) = self.state.player(player).main_deck.first() else {
			return false;
		};
		let drawn = self.move_object(top, Zone::Hand(player), Position::Bottom);
		let card = self.state.object(drawn).card.clone();
		self.events.push(Event::Drew {
			player,
			object: drawn,
			card: Some(card),
		});
		self.counted_draw(player);
		true
	}

	/// rules: trigger.second-draw. Counts a draw; the second one this turn triggers "When you
	/// draw your second card each turn".
	pub(crate) fn counted_draw(&mut self, player: PlayerId) {
		// rules: trigger.you-draw.
		if self.pool.watches_draws() {
			self.you_did_once(player, When::YOU_DRAW);
		}
		let flags = &mut self.state.player_mut(player).this_turn;
		flags.drawn += 1;
		if flags.drawn != 2 {
			return;
		}
		let watchers: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| object.zone.is_board() && object.controller == player)
			.map(|object| object.id)
			.filter(|id| {
				crate::timing::effective_card(self.pool, &self.state, *id).is_some_and(|card| {
					card.triggers
						.iter()
						.any(|trigger| trigger.when == When::SECOND_DRAW)
				})
			})
			.collect();
		for watcher in watchers {
			self.queue_triggers(watcher, When::SECOND_DRAW);
		}
	}

	/// Burn Out: recycle the trash into the Main Deck (randomized), then an opponent gains 1 point.
	/// The first point of a sequence wins in a cleanup, as any point; a `repeated` one wins at
	/// once (rules 432.3.c.1, 194.2).
	/// A repeated one's point can't be replaced or prevented (432.3.c): with an empty trash
	/// and a card that forbids the point, the sequence would never end.
	/// Not yet (432.2.c; docs/TODO.md, "Modes and formats"): with 3 or more players the player
	/// who burns out chooses the opponent.
	fn burn_out(&mut self, player: PlayerId, repeated: bool) {
		let mut trash = self.state.player(player).trash.clone();
		self.rng.shuffle(&mut trash);
		for id in trash {
			self.move_object(id, Zone::MainDeck(player), Position::Bottom);
		}
		self.events.push(Event::Shuffled {
			player,
			deck: DeckKind::Main,
		});
		let opponent = self.state.next_active_after(player);
		self.events.push(Event::BurnedOut {
			player,
			point_to: opponent,
		});
		self.gain_points_as(opponent, 1, PointReason::BurnOut, repeated);
		if repeated {
			self.check_win();
		}
	}

	/// Channels runes from the top of the Rune Deck to the base (rules: channel): ready, unless
	/// an effect says `exhausted`; as many as possible if the deck is short.
	pub(crate) fn channel(&mut self, player: PlayerId, count: u32, exhausted: bool) {
		// rules: channel.extra. "If you would channel runes, channel that many runes plus 1
		// exhausted rune instead.": one more for each such unit of the player's.
		let extra = if count > 0 {
			crate::timing::keyword_units(self.pool, &self.state, player, Keyword::ChannelExtra)
				.len() as u32
		} else {
			0
		};
		self.channel_runes(player, count, exhausted);
		self.channel_runes(player, extra, true);
	}

	fn channel_runes(&mut self, player: PlayerId, count: u32, exhausted: bool) {
		for _ in 0..count {
			let Some(&top) = self.state.player(player).rune_deck.first() else {
				return;
			};
			let rune = self.move_object(top, Zone::Base(player), Position::Bottom);
			self.state.object_mut(rune).exhausted = exhausted;
			let card = self.state.object(rune).card.clone();
			self.events.push(Event::Channeled {
				player,
				object: rune,
				card,
				exhausted,
			});
		}
	}

	/// Whether the points were scored (not replaced, not forbidden).
	pub(crate) fn gain_points(
		&mut self,
		player: PlayerId,
		amount: u32,
		reason: PointReason,
	) -> bool {
		self.gain_points_as(player, amount, reason, false)
	}

	/// Points gained; `sure`: nothing replaces or prevents them.
	fn gain_points_as(
		&mut self,
		player: PlayerId,
		amount: u32,
		reason: PointReason,
		sure: bool,
	) -> bool {
		// rules: scoring.early-draw. "If a player would score 1 point from conquering or holding
		// during their first or second turn, they draw 1 instead."
		if !sure
			&& amount == 1
			&& matches!(reason, PointReason::Conquer | PointReason::Hold)
			&& self.state.turn.player == player
			&& self.state.player(player).turns_taken <= 2
			&& crate::timing::board_units(self.pool, &self.state)
				.into_iter()
				.any(|unit| {
					crate::timing::effective_card(self.pool, &self.state, unit)
						.is_some_and(|card| card.has_keyword(Keyword::EarlyScoreDraws))
				}) {
			self.events.push(Event::ScoreReplaced { player });
			self.draw(player, 1);
			return false;
		}
		// rules: prohibition. "Opponents can't score points."
		if !sure
			&& crate::timing::prohibited(self.pool, &self.state, Act::Score, player, None, None)
		{
			return false;
		}
		let state = self.state.player_mut(player);
		state.points += amount;
		if reason == PointReason::Hold {
			state.this_turn.hold_points += amount;
		}
		let total = state.points;
		self.events.push(Event::PointsGained {
			player,
			amount,
			reason,
			total,
		});
		// rules: trigger.opponent-scores.
		let others: Vec<PlayerId> = self
			.state
			.active_players()
			.filter(|other| *other != player)
			.collect();
		for other in others.into_iter().filter(|_| amount > 0) {
			self.you_did_once(other, When::OPPONENT_SCORES);
		}
		amount > 0
	}

	fn empty_rune_pools(&mut self) {
		for index in 0..self.state.players.len() {
			if self.state.players[index].rune_pool != Default::default() {
				self.state.players[index].rune_pool = Default::default();
			}
		}
		self.events.push(Event::RunePoolsEmptied);
	}

	pub(crate) fn mulligan(&mut self, player: PlayerId, set_aside: &[ObjectId]) {
		// rules: setup.mulligan. Set aside up to 2, draw that many, recycle the set-aside cards
		// to the bottom of the Main Deck in random order.
		self.draw(player, set_aside.len() as u32);
		let mut recycled = set_aside.to_vec();
		self.rng.shuffle(&mut recycled);
		for id in recycled {
			self.move_object(id, Zone::MainDeck(player), Position::Bottom);
		}
		self.events.push(Event::Mulliganed {
			player,
			count: set_aside.len() as u32,
		});
		self.state.player_mut(player).mulligan_done = true;
	}

	/// rules: win.victory-score-check. Points ≥ Victory Score and strictly more than everyone else.
	pub(crate) fn check_win(&mut self) {
		if self.state.winner.is_some() {
			return;
		}
		let target = self.state.victory_score;
		let active: Vec<PlayerId> = self.state.active_players().collect();
		for candidate in &active {
			let points = self.state.player(*candidate).points;
			let strictly_most = active
				.iter()
				.filter(|other| *other != candidate)
				.all(|other| self.state.player(*other).points < points);
			if points >= target && strictly_most {
				self.declare_winner(*candidate);
				return;
			}
		}
	}

	pub(crate) fn declare_winner(&mut self, player: PlayerId) {
		self.state.winner = Some(player);
		self.state.turn.phase = Phase::GameOver;
		self.events.push(Event::GameWon { player });
	}
}
