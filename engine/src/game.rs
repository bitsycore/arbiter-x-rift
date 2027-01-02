//! Riftbound implementation of the engine kernel's `Ruleset`.

use std::sync::Arc;

use arbiter_x_kernel::{
	GameRng, Issue, Pending, PlayerId, RuleError, RuleKey, Ruleset, TableOp, Viewer,
};

use crate::cards::CardPool;
use crate::decision::{Choice, Decision};
use crate::event::Event;
use crate::rules;
use crate::setup::{GameSetup, SetupError, validate_deck};
use crate::state::{GameState, Phase, PlayerState, TurnInfo};
use crate::timing::PlayAnswer;
use crate::view::{self, GameView};

/// Riftbound rules (Core Rules 2026-10-09) over a card pool.
#[derive(Debug, Clone)]
pub struct Riftbound {
	pool: Arc<CardPool>,
	ruleset_id: String,
}

impl Riftbound {
	pub fn new(pool: Arc<CardPool>) -> Self {
		Riftbound {
			pool,
			ruleset_id: "core-2026-10-09".to_string(),
		}
	}

	pub fn pool(&self) -> &CardPool {
		&self.pool
	}
}

impl Ruleset for Riftbound {
	type Setup = GameSetup;
	type State = GameState;
	type Decision = Decision;
	type Choice = Choice;
	type Event = Event;
	type View = GameView;
	type SetupError = SetupError;

	fn game_name(&self) -> &'static str {
		"riftbound"
	}

	fn ruleset_id(&self) -> &str {
		&self.ruleset_id
	}

	fn setup(
		&self,
		setup: GameSetup,
		rng: &mut GameRng,
		events: &mut Vec<Event>,
	) -> Result<GameState, SetupError> {
		let player_count = setup.mode.player_count();
		if setup.decks.len() != player_count {
			return Err(SetupError::WrongPlayerCount {
				expected: player_count,
				actual: setup.decks.len(),
			});
		}
		for (seat, deck) in setup.decks.iter().enumerate() {
			if !setup.overrides.skip_deck_validation {
				validate_deck(&self.pool, PlayerId(seat as u8), deck)?;
			}
			let all_cards = [&deck.legend, &deck.champion]
				.into_iter()
				.chain(&deck.main_deck)
				.chain(&deck.rune_deck)
				.chain(&deck.battlefields)
				.chain(&deck.extra_legends);
			for card in all_cards {
				if self.pool.get(card).is_none() {
					return Err(SetupError::UnknownCard(card.0.to_string()));
				}
			}
		}
		let o = &setup.overrides;
		let override_cards = o
			.hand
			.values()
			.chain(o.base.values())
			.chain(o.deck_top.values())
			.chain(
				o.battlefield_units
					.values()
					.flat_map(|by_player| by_player.values()),
			)
			.flatten();
		for card in override_cards {
			if self.pool.get(card).is_none() {
				return Err(SetupError::UnknownCard(card.0.to_string()));
			}
		}
		let players: Vec<PlayerId> = (0..player_count).map(|seat| PlayerId(seat as u8)).collect();
		let mut state = GameState {
			mode: setup.mode,
			victory_score: setup.mode.victory_score(),
			turn_order: players.clone(),
			turn: TurnInfo {
				number: 0,
				player: players[0],
				phase: Phase::Setup,
			},
			players: players
				.iter()
				.map(|id| {
					let mut player = PlayerState::new(*id);
					player.ask_single = crate::state::AskSingle(setup.ask_single.contains(id));
					player
				})
				.collect(),
			battlefields: Vec::new(),
			objects: Vec::new(),
			winner: None,
			chain_cards: Vec::new(),
			chain: Vec::new(),
			priority: None,
			passes: 0,
			chain_from_play: false,
			showdown: None,
			combat_ending: None,
			pending_triggers: Vec::new(),
			delayed: Vec::new(),
			until_hold: Vec::new(),
			dug: None,
			permits: Vec::new(),
			replays: Vec::new(),
			peeked: false,
			less_power: crate::state::AskSingle(false),
			mech_instead: None,
			turn_after_extra: None,
			conquer_activated: false,
			spell_hits: Vec::new(),
			shown_might: Vec::new(),
			weaponmaster: None,
			killer: None,
			borrowed: Vec::new(),
			if_kills: Vec::new(),
			extra_turns: Vec::new(),
			expiring: false,
			expirations: 0,
			might_seen: Vec::new(),
			might_reached: Vec::new(),
			prompt: None,
			fresh_mode: None,
			resume: None,
			revision: arbiter_x_kernel::Revision::fresh(),
		};
		Ctx {
			pool: &self.pool,
			state: Tracked::new(&mut state),
			rng,
			events,
			settling: false,
			member: None,
			left: MOST_STEPS,
		}
		.perform_setup(&setup);
		Ok(state)
	}

	fn advance(
		&self,
		state: &mut GameState,
		rng: &mut GameRng,
		events: &mut Vec<Event>,
	) -> Pending<Decision> {
		Ctx {
			pool: &self.pool,
			state: Tracked::new(state),
			rng,
			events,
			settling: false,
			member: None,
			left: MOST_STEPS,
		}
		.advance()
	}

	fn legal_choices(
		&self,
		state: &GameState,
		player: PlayerId,
		decision: &Decision,
	) -> Vec<Choice> {
		match decision {
			Decision::Mulligan { max } => {
				let hand = &state.player(player).hand;
				let mut choices = vec![Choice::Mulligan {
					set_aside: Vec::new(),
				}];
				if *max >= 1 {
					for card in hand {
						choices.push(Choice::Mulligan {
							set_aside: vec![*card],
						});
					}
				}
				if *max >= 2 {
					for first in 0..hand.len() {
						for second in first + 1..hand.len() {
							choices.push(
								Choice::Mulligan {
									set_aside: vec![hand[first], hand[second]],
								}
								.normalized(),
							);
						}
					}
				}
				choices
			}
			other => crate::timing::timing_choices(&self.pool, state, player, other),
		}
	}

	fn normalize(&self, choice: Choice) -> Choice {
		choice.normalized()
	}

	fn rule_for(&self, decision: &Decision) -> RuleKey {
		match decision {
			Decision::Mulligan { .. } => rules::SETUP_MULLIGAN,
			Decision::MainAction => rules::TURN_MAIN,
			Decision::Priority => rules::CHAIN_PRIORITY,
			Decision::Focus { .. } => rules::SHOWDOWN_FOCUS,
			Decision::SelectMovers { .. } => rules::MOVE_STANDARD,
			Decision::ChooseFight { .. } => rules::SHOWDOWN_STAGING,
			Decision::AssignDamage { .. } => rules::COMBAT_DAMAGE,
			Decision::OrderTriggers { .. } => rules::TRIGGER_ORDER,
			Decision::ChooseTarget { .. } => rules::TRIGGER_TARGET,
			Decision::ChooseDestination { .. } => rules::MOVE_DESTINATION,
			Decision::UseAbility { .. } => rules::TRIGGER_OPTIONAL,
			Decision::ChooseMode { .. } => rules::EFFECT_MODES,
			Decision::ChoosePlayer { .. } => rules::EFFECT_CHOSEN_PLAYER,
			Decision::Predict { .. } => rules::VISION,
			Decision::PayUnless { .. } => rules::COUNTER_UNLESS,
			Decision::UseReplacement { .. } => rules::REPLACEMENT_OPTIONAL,
			Decision::OrderReplacements { .. } => rules::REPLACEMENT_ORDER,
			Decision::Dig { .. } => rules::EFFECT_DIG,
			Decision::PayPower { .. } => rules::COST_PAY,
			Decision::Discard { .. } => rules::DISCARD,
			Decision::Play { .. } => rules::PLAY_STEPS,
		}
	}

	fn apply_choice(
		&self,
		state: &mut GameState,
		rng: &mut GameRng,
		player: PlayerId,
		choice: Choice,
		events: &mut Vec<Event>,
	) {
		arbiter_x_kernel::prof!("apply_choice");
		let mut ctx = Ctx {
			pool: &self.pool,
			state: Tracked::new(state),
			rng,
			events,
			settling: false,
			member: None,
			left: MOST_STEPS,
		};
		match choice {
			Choice::Mulligan { set_aside } => ctx.mulligan(player, &set_aside),
			Choice::Use if ctx.replacing() => ctx.answer_replacement(true, None, None),
			Choice::Target { unit } if ctx.replacing() => {
				ctx.answer_replacement(true, Some(unit), None);
			}
			Choice::PayPower { recycle, .. } if ctx.replacing() => {
				ctx.answer_replacement(true, None, Some(recycle));
			}
			Choice::Decline if ctx.replacing() => ctx.answer_replacement(false, None, None),
			Choice::Replacement { source } => ctx.order_replacement(source),
			Choice::EndTurn => {
				ctx.events.push(Event::TurnEnded { player });
				ctx.enter_phase(Phase::Ending);
			}
			Choice::Pass => {
				if ctx.state.is_closed() {
					ctx.pass_priority(player);
				} else {
					ctx.pass_focus(player);
				}
			}
			Choice::Play { card } => ctx.start_play(player, card),
			Choice::NoTarget if ctx.playing() => ctx.answer_play(PlayAnswer::Target(None)),
			Choice::Player { player } if ctx.activating() => {
				ctx.answer_activation(Some(player), None)
			}
			Choice::NoTarget if ctx.activating() => ctx.answer_activation(None, None),
			Choice::Target { unit } if ctx.activating() => ctx.answer_activation(None, Some(unit)),
			Choice::Target { unit } if ctx.rechoosing() => ctx.answer_rechoose(Some(unit)),
			Choice::NoTarget if ctx.rechoosing() => ctx.answer_rechoose(None),
			Choice::Target { unit } if ctx.resolving() => ctx.answer_resolve(unit),
			Choice::NoTarget if ctx.resolving() => ctx.decline_resolve(),
			Choice::Player { player } if ctx.playing() => {
				ctx.answer_play(PlayAnswer::Player(player))
			}
			Choice::Player { player } => ctx.choose_trigger_player(player),
			Choice::NoTarget => ctx.choose_trigger_target(None),
			Choice::OptionalCost { pay } => ctx.answer_play(PlayAnswer::Pay(pay)),
			Choice::CancelPlay => ctx.cancel_play(),
			Choice::Activate { source, index, .. } if ctx.paying() => {
				ctx.use_source(player, source, index)
			}
			Choice::Activate {
				source,
				index,
				target,
			} => ctx.activate(player, source, index, target),
			Choice::StartMove { to } => ctx.start_move(player, to),
			Choice::SelectMover { unit } => ctx.select_mover(unit),
			Choice::ConfirmMove => ctx.confirm_move(),
			Choice::CancelMove => ctx.cancel_move(),
			Choice::ChooseFight { battlefield } => ctx.start_fight(battlefield),
			Choice::AssignTo { unit } => ctx.assign_damage(unit),
			Choice::PutTrigger { source, nth } => ctx.put_trigger(player, source, nth),
			Choice::Target { unit } if ctx.playing() => {
				ctx.answer_play(PlayAnswer::Target(Some(unit)))
			}
			Choice::Destination { to } if ctx.playing() => ctx.answer_play(PlayAnswer::To(to)),
			Choice::Target { unit } => ctx.choose_trigger_target(Some(unit)),
			Choice::Destination { to } if ctx.placing_token() => ctx.place_token(to),
			Choice::Destination { to } => ctx.choose_destination(to),
			Choice::Use if ctx.pay_or_open() => ctx.answer_pay_or(true),
			Choice::Decline if ctx.pay_or_open() => ctx.answer_pay_or(false),
			Choice::Use if ctx.unless_open() => ctx.answer_unless(true),
			Choice::Decline if ctx.unless_open() => ctx.answer_unless(false),
			Choice::Use => ctx.answer_optional(true),
			Choice::Decline => ctx.answer_optional(false),
			Choice::Mode { index } if ctx.playing() => ctx.answer_play(PlayAnswer::Mode(index)),
			Choice::NameTag { tag } => ctx.answer_play(PlayAnswer::Tag(tag)),
			Choice::Mode { index } if ctx.picking() => ctx.answer_pick(index),
			Choice::Mode { index } if ctx.rechoosing() => ctx.answer_rechoose_mode(index),
			Choice::Mode { index } => ctx.answer_mode(index),
			Choice::Take { card } => ctx.answer_dig(Some(card)),
			Choice::TakeNone => ctx.answer_dig(None),
			Choice::Recycle => ctx.answer_predict(true),
			Choice::KeepOnTop => ctx.answer_predict(false),
			Choice::PayPower {
				recycle,
				less_power,
			} => ctx.answer_payment(&recycle, less_power),
			Choice::Discard { card } => ctx.answer_discard(card),
			Choice::Hide { card, battlefield } => ctx.hide(player, card, battlefield),
		}
	}

	fn concede(
		&self,
		state: &mut GameState,
		rng: &mut GameRng,
		player: PlayerId,
		events: &mut Vec<Event>,
	) -> Result<(), RuleError> {
		if state.player(player).conceded {
			return Err(RuleError::Illegal {
				rule: rules::CONCESSION,
				reason: format!("{player} already conceded"),
			});
		}
		// Not yet, with 3 or more players (rule 652; docs/TODO.md, "Modes and formats"): the player's
		// objects banished, their battlefield blank, their chain items countered.
		events.push(Event::Conceded { player });
		state.touch();
		state.player_mut(player).conceded = true;
		let remaining: Vec<PlayerId> = state.active_players().collect();
		let mut ctx = Ctx {
			pool: &self.pool,
			state: Tracked::new(state),
			rng,
			events,
			settling: false,
			member: None,
			left: MOST_STEPS,
		};
		if remaining.len() == 1 {
			ctx.declare_winner(remaining[0]);
		} else if ctx.state.turn.player == player {
			ctx.enter_phase(Phase::Ending);
		}
		Ok(())
	}

	fn active_players(&self, state: &GameState) -> Vec<PlayerId> {
		state.active_players().collect()
	}

	fn view(&self, state: &GameState, pending: &Pending<Decision>, viewer: Viewer) -> GameView {
		view::build(&self.pool, state, pending, viewer)
	}

	fn imagine(&self, state: &GameState, viewer: PlayerId, seed: u64) -> Option<GameState> {
		Some(view::imagine(state, &self.pool, viewer, seed))
	}

	fn redact(&self, event: &Event, viewer: Viewer) -> Event {
		view::redact_event(event, viewer)
	}

	fn apply_table_op(
		&self,
		state: &mut GameState,
		rng: &mut GameRng,
		player: PlayerId,
		op: &TableOp,
		events: &mut Vec<Event>,
	) -> Result<(), RuleError> {
		crate::table::apply(
			&mut Ctx {
				pool: &self.pool,
				state: Tracked::new(state),
				rng,
				events,
				settling: false,
				member: None,
				left: MOST_STEPS,
			},
			player,
			op,
		)
	}

	fn validate(&self, state: &GameState) -> Vec<Issue> {
		arbiter_x_kernel::prof!("validate");
		crate::validate::check(&self.pool, state)
	}

	fn resync(
		&self,
		state: &mut GameState,
		rng: &mut GameRng,
		events: &mut Vec<Event>,
	) -> Pending<Decision> {
		let mut ctx = Ctx {
			pool: &self.pool,
			state: Tracked::new(state),
			rng,
			events,
			settling: false,
			member: None,
			left: MOST_STEPS,
		};
		ctx.cleanup();
		ctx.advance()
	}
}

/// The state the rules work on: they only change a state through this, so what was kept about
/// the board is read again after a change (`timing`).
pub(crate) type Tracked<'a> = arbiter_x_kernel::Tracked<'a, GameState>;

/// Mutable access to one game while applying rules.
pub(crate) struct Ctx<'a> {
	pub pool: &'a CardPool,
	pub state: Tracked<'a>,
	pub rng: &'a mut GameRng,
	pub events: &'a mut Vec<Event>,
	/// A death's replacement is being applied: deaths it causes are not asked about (rules:
	/// replacement.optional).
	pub settling: bool,
	/// The member of a group ("all enemy units") an instruction is being done to: it was not
	/// chosen (rule 355.9.b).
	pub member: Option<arbiter_x_kernel::ObjectId>,
	/// The instructions that may still be carried out before a player is asked something.
	pub left: u32,
}

/// The most instructions carried out between two decisions, each token played being one: far more
/// than a game has, so that no card, a stranger's maybe, keeps the game busy for hours. The rest
/// of what was resolving is not done.
pub(crate) const MOST_STEPS: u32 = 2000;

/// Where a moved object goes in an ordered zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
	Top,
	Bottom,
}

#[cfg(all(test, feature = "test-cards"))]
mod tests {
	use super::*;
	use crate::setup::{DeckList, TestOverrides};
	use crate::state::Mode;
	use arbiter_x_kernel::{CardId, EngineError, Policy};

	fn test_deck() -> DeckList {
		DeckList {
			sideboard: Vec::new(),
			extra_legends: Vec::new(),
			legend: CardId::new("test:legend"),
			champion: CardId::new("test:champion"),
			main_deck: vec![CardId::new("test:filler-unit"); 39],
			rune_deck: (0..12)
				.map(|index| {
					CardId::new(if index % 2 == 0 {
						"test:rune-fury"
					} else {
						"test:rune-calm"
					})
				})
				.collect(),
			battlefields: (1..=3)
				.map(|index| CardId::new(format!("test:battlefield-{index}")))
				.collect(),
		}
	}

	fn new_game(seed: u64, overrides: TestOverrides) -> crate::Game {
		let setup = GameSetup {
			ask_single: Vec::new(),
			mode: Mode::Duel,
			decks: vec![test_deck(), test_deck()],
			overrides,
		};
		crate::new_game(setup, Arc::new(CardPool::test_pool()), seed, Policy::solo())
			.expect("valid setup")
	}

	#[test]
	fn filler_deck_is_rejected_by_copy_limit() {
		let setup = GameSetup {
			ask_single: Vec::new(),
			mode: Mode::Duel,
			decks: vec![test_deck(), test_deck()],
			overrides: TestOverrides::default(),
		};
		let result = crate::new_game(setup, Arc::new(CardPool::test_pool()), 1, Policy::solo());
		assert!(matches!(result, Err(SetupError::InvalidDeck { .. })));
	}

	#[test]
	fn same_seed_same_game() {
		let overrides = TestOverrides {
			skip_deck_validation: true,
			..Default::default()
		};
		let a = new_game(7, overrides.clone());
		let b = new_game(7, overrides);
		assert_eq!(a.state_hash(), b.state_hash());
	}

	/// A battlefield chosen before the game is the one its player brings, whatever the seed;
	/// the other player's is still picked at random.
	#[test]
	fn a_chosen_battlefield_is_brought() {
		let brought = |seed: u64, player: u8| {
			let chosen = test_deck().battlefields[2].clone();
			let game = new_game(
				seed,
				TestOverrides {
					skip_deck_validation: true,
					battlefields: [(PlayerId(player), chosen.clone())].into(),
					..Default::default()
				},
			);
			let state = game.state();
			let card = |index: usize| state.object(state.battlefields[index].object).card.clone();
			assert_eq!(state.battlefields.len(), 2);
			assert_eq!(card(usize::from(player)), chosen);
			card(usize::from(1 - player))
		};
		let others: std::collections::BTreeSet<CardId> = (0..20)
			.flat_map(|seed| [brought(seed, 0), brought(seed, 1)])
			.collect();
		assert!(others.len() > 1);
	}

	#[test]
	fn mulligan_then_first_turn() {
		let mut game = new_game(
			3,
			TestOverrides {
				skip_deck_validation: true,
				first_player: Some(PlayerId(0)),
				..Default::default()
			},
		);
		assert_eq!(
			game.pending(),
			&Pending::Awaiting {
				player: PlayerId(0),
				decision: Decision::Mulligan { max: 2 }
			}
		);
		assert_eq!(game.legal_choices(PlayerId(0)).len(), 11); // keep + 4 singles + 6 pairs
		assert_eq!(
			game.apply(PlayerId(1), Choice::EndTurn),
			Err(EngineError::NotYourDecision {
				expected: PlayerId(0)
			})
		);
		let hand = game.state().player(PlayerId(0)).hand.clone();
		game.apply(
			PlayerId(0),
			Choice::Mulligan {
				set_aside: vec![hand[1], hand[0]],
			},
		)
		.unwrap();
		game.apply(PlayerId(1), Choice::Mulligan { set_aside: vec![] })
			.unwrap();
		let state = game.state();
		assert_eq!(state.turn.phase, Phase::Main);
		assert_eq!(state.player(PlayerId(0)).hand.len(), 5);
		assert_eq!(state.player(PlayerId(0)).base.len(), 2);
	}

	#[test]
	fn second_player_channels_extra_rune_on_first_turn() {
		let mut game = new_game(
			5,
			TestOverrides {
				skip_deck_validation: true,
				skip_mulligan: true,
				first_player: Some(PlayerId(0)),
				..Default::default()
			},
		);
		game.apply(PlayerId(0), Choice::EndTurn).unwrap();
		assert_eq!(game.state().player(PlayerId(1)).base.len(), 3);
		game.apply(PlayerId(1), Choice::EndTurn).unwrap();
		game.apply(PlayerId(0), Choice::EndTurn).unwrap();
		assert_eq!(game.state().player(PlayerId(1)).base.len(), 5);
	}

	#[test]
	fn opponent_hand_is_hidden_in_view() {
		let game = new_game(
			9,
			TestOverrides {
				skip_deck_validation: true,
				skip_mulligan: true,
				first_player: Some(PlayerId(0)),
				..Default::default()
			},
		);
		let view = game.view(Viewer::Player(PlayerId(1)));
		let p1 = &view.players["P1"];
		assert_eq!(p1.hand.count, 5);
		assert!(p1.hand.cards.is_empty());
		let own = game.view(Viewer::Player(PlayerId(0)));
		assert_eq!(own.players["P1"].hand.cards.len(), 5);
	}
}
