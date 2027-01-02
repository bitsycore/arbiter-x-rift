//! Timing: playing cards, the chain and priority, Standard Moves, showdowns and Focus, combat,
//! conquering, and cleanups (state-based checks).
//!
//! Rule keys: chain.*, priority, focus, cleanup.*, move.standard, showdown.*, combat.*,
//! scoring.conquer, scoring.final-point. See `games/riftbound/data/docs/core-rules-summary.md` §4–§6.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::cards::Side;
use arbiter_x_kernel::{CardId, Kept, KeptAll, ObjectId, Pending, PlayerId};

use crate::cards::{
	Act, Activated, Amount, CardDef, CardPool, CardType, Check, Chooses, Condition, CostChange,
	CostOf, Count, DigRest, DigTake, Domain, Effect, Grant, Keyword, Moment, MoveTo, On, Pairing,
	PlayCost, PlayFilter, Power, PutTo, Query, Selector, Speed, Subject, TargetFilter, TargetKind,
	TargetPlace, Trigger, When,
};
use crate::decision::{Choice, Decision, PlayStep};
use crate::event::{Event, PointReason, Until};
use crate::game::{Ctx, Position};
use crate::state::{
	Activation, ChainItem, Combat, CombatEnding, CombatRest, CombatStage, DamageStep,
	DeathQuestion, Deaths, Digging, Discarding, GameObject, GameState, Location, MoveDraft, Paid,
	PaidAction, Payment, PendingTrigger, PlayDraft, Prompt, Resolving, Resume, Showdown,
	TokenPlacing, Zone,
};

// =====================================================================================
// Read-only queries (shared by legal_choices, views and the state machine)
// =====================================================================================

/// Takes the open prompt if it matches the pattern (its value given by the expression), else
/// leaves it open and gives `None`.
macro_rules! take_prompt {
	($state:expr, $pattern:pat => $value:expr) => {
		match $state.prompt.take() {
			Some($pattern) => Some($value),
			other => {
				$state.prompt = other;
				None
			}
		}
	};
}

/// What "Your Equipment each give [Assault]." gives for each Equipment.
static EQUIPMENT_ASSAULT: std::sync::LazyLock<Grant> = std::sync::LazyLock::new(|| Grant {
	keywords: vec!["assault".into()],
	..Grant::default()
});

// The auras whose conditions are being checked: while one is, it grants nothing ("While
// I'm [Mighty], I have [Shield]": Mighty is read without the Shield it gives).
thread_local! {
	static CHECKING_AURAS: std::cell::RefCell<Vec<AuraKey>> =
		const { std::cell::RefCell::new(Vec::new()) };
	// How many were looked at to check another, since a card began to be read.
	static NESTED_AURAS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// An aura: its source, and its place among the auras of the source's card.
type AuraKey = (ObjectId, usize);

/// How deep auras are checked to check one another, and how many are looked at for that in one
/// card read: ten that each read Might would be checked in every order, millions of times. Past it
/// they grant nothing to one another. Games of random cards reach a depth of 4, and 460.
const DEEPEST_AURA: usize = 8;
const MOST_NESTED_AURAS: usize = 1000;

/// A card begins to be read: what its auras may ask of others is counted from here.
fn begin_auras() {
	if keeps() {
		NESTED_AURAS.set(0);
	}
}

/// Whether `count` auras more may be looked at: any number for the card being read itself, a limited
/// one to check an aura.
fn may_look_at(count: usize) -> bool {
	let deep = CHECKING_AURAS.with_borrow(Vec::len);
	let nested = NESTED_AURAS.get() + count;
	if deep == 0 {
		return true;
	}
	if deep >= DEEPEST_AURA || nested > MOST_NESTED_AURAS {
		return false;
	}
	NESTED_AURAS.set(nested);
	true
}

/// What `read` says of the aura `key`, which grants nothing meanwhile; none while it is being checked
/// already.
fn checking_aura<T>(key: AuraKey, read: impl FnOnce() -> T) -> Option<T> {
	if CHECKING_AURAS.with_borrow(|checking| checking.contains(&key)) {
		return None;
	}
	CHECKING_AURAS.with_borrow_mut(|checking| checking.push(key));
	let said = read();
	CHECKING_AURAS.with_borrow_mut(Vec::pop);
	Some(said)
}

// What is costly to read from the board, kept for one content of a state (its `Revision`): the
// rules read the same cards again and again between two changes (the choices of a decision,
// listed for the host and once more to check its answer, each player's view, a cleanup).
// `Tracked` gives the state a new revision whenever the rules ask to change it.
thread_local! {
	static KEPT_AURA_BEARERS: Kept<u64, AuraBearers> = const { Kept::new() };
	static KEPT_COST_CHANGES: Kept<u64, CostChanges> = const { Kept::new() };
	static KEPT_BOARD_UNITS: Kept<u64, std::rc::Rc<Vec<ObjectId>>> = const { Kept::new() };
	static KEPT_TARGETS: KeptAll<(PlayerId, TargetKind), std::rc::Rc<Vec<ObjectId>>> =
		const { KeptAll::new() };
	// By object id: the revision it was read at, and the card then.
	static KEPT_CARDS: std::cell::RefCell<Vec<(u64, KeptCard)>> =
		const { std::cell::RefCell::new(Vec::new()) };
}

/// A card as it is now (`effective_card`), kept until the state changes.
#[derive(Clone)]
enum KeptCard {
	/// Not a loaded card.
	None,
	/// Nothing granted: the object's own card.
	Own,
	/// Nothing granted: the card of the pool it copies.
	Printed(arbiter_x_kernel::CardId),
	Changed(std::rc::Rc<crate::cards::CardDef>),
}

/// The objects on the board with an aura, those of them with an aura on cards in a hand, and
/// the gear in a base that is attached, with its unit.
type AuraBearers = std::rc::Rc<(Vec<ObjectId>, Vec<ObjectId>, Vec<(ObjectId, ObjectId)>)>;

/// Cost changes with their sources.
type CostChanges = std::rc::Rc<Vec<(ObjectId, crate::cards::CostChange)>>;

/// True if what is read from a state now may be kept and reused: no aura's condition is being
/// checked (the board is read without what that aura gives then).
fn keeps() -> bool {
	CHECKING_AURAS.with(|checking| checking.borrow().is_empty())
}

/// What a cost pays for: restricted Power of the pool pays only some (rules: add.spells-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Paying {
	Spell,
	/// Using a gear's ability.
	Gear,
	/// Playing a gear.
	GearPlay,
	/// Playing a unit (rules: add.units-or-gear).
	Unit,
	/// Using a unit's ability (rules: add.units-only).
	UnitAbility,
	/// Playing a unit that is also gear: what pays for either pays for it (rules:
	/// card.unit-gear).
	UnitGear,
	/// Using an ability of a unit that is also gear.
	UnitGearAbility,
	Other,
}

impl Paying {
	/// Playing this card.
	fn play(pool: &CardPool, state: &GameState, card: ObjectId) -> Paying {
		if is_gear(pool, state, card) && card_type(pool, state, card) == Some(CardType::Unit) {
			return Paying::UnitGear;
		}
		match card_type(pool, state, card) {
			Some(CardType::Spell) => Paying::Spell,
			Some(CardType::Gear) => Paying::GearPlay,
			Some(CardType::Unit) => Paying::Unit,
			_ => Paying::Other,
		}
	}

	/// Using an ability of this source.
	fn ability(pool: &CardPool, state: &GameState, source: ObjectId) -> Paying {
		if is_gear(pool, state, source) && card_type(pool, state, source) == Some(CardType::Unit) {
			return Paying::UnitGearAbility;
		}
		match card_type(pool, state, source) {
			Some(CardType::Gear) => Paying::Gear,
			Some(CardType::Unit) => Paying::UnitAbility,
			_ => Paying::Other,
		}
	}

	/// A unit, played or used.
	pub(crate) fn unit(self) -> bool {
		matches!(
			self,
			Paying::Unit | Paying::UnitAbility | Paying::UnitGear | Paying::UnitGearAbility
		)
	}

	/// A gear, played or used.
	pub(crate) fn gear(self) -> bool {
		matches!(
			self,
			Paying::Gear | Paying::GearPlay | Paying::UnitGear | Paying::UnitGearAbility
		)
	}

	/// The Energy of the pool only this may use (rules: add.units-only).
	fn own_energy(self, state: &GameState, player: PlayerId) -> u32 {
		if self.unit() {
			state.player(player).rune_pool.unit_energy
		} else {
			0
		}
	}

	/// What a pending payment is for.
	fn of(pool: &CardPool, state: &GameState, action: &PaidAction) -> Paying {
		match action {
			PaidAction::Play(draft) => Paying::play(pool, state, draft.card),
			PaidAction::Activate { source, .. } => Paying::ability(pool, state, *source),
			_ => Paying::Other,
		}
	}
}

/// A total cost: (Energy, Power symbols, the paying card's domains for [C]).
pub(crate) type TotalCost = (u32, Vec<Power>, Vec<Domain>);

/// The `used` mark of a replacement used this turn ("Once each turn, if I would die").
const REPLACEMENT_USE: u8 = u8::MAX;
/// The same list's mark for "once each turn … an additional copy of it" (rules: token.double).
const DOUBLE_TOKEN_USE: u8 = u8::MAX - 1;

/// A replacement of a unit's death that can be used now (rules: replacement.die).
#[derive(Debug, Clone)]
struct DeathReplacement {
	source: ObjectId,
	/// Who decides and pays: the source's controller, or the dying unit's ("its controller may
	/// pay").
	controller: PlayerId,
	instead: Effect,
	/// "Once each turn": marked used for the turn.
	once_per_turn: bool,
	/// "You may kill a friendly unit to …": another friendly unit dies first.
	kill_other: bool,
	/// A shield on the unit (the first one), used up.
	shield: bool,
	/// "You may …": asked (rules: replacement.optional).
	optional: bool,
}

/// What a condition may look at besides the board: "I", "it", and how the card was played.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Facts {
	pub source: ObjectId,
	pub it: Option<ObjectId>,
	pub from_hand: bool,
	pub paid: bool,
	/// "If you showed off".
	pub shown: bool,
}

/// What an activation chose: passed on to its payment and its chain item.
pub(crate) struct ActivationChoices {
	pub target: Option<ObjectId>,
	pub later_targets: Vec<Option<ObjectId>>,
	pub chosen_player: Option<PlayerId>,
	pub cost_cards: Vec<ObjectId>,
}

/// How a card may be played in a window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Playable {
	/// Hidden at this battlefield on an earlier turn (rules: keyword.hidden).
	hidden_at: Option<u8>,
	/// At its own speed (else only to a battlefield, as Ambush).
	normal: bool,
	ambush: bool,
}

/// The draft of a card an effect plays (rules: play.by-effect).
/// How an effect plays a card (`Effect::Play`; rules: play.by-effect).
#[derive(Debug, Clone, Copy)]
struct EffectPlay {
	cost: PlayCost,
	to_base: bool,
	anywhere: bool,
	reduce: u32,
	recycle: bool,
	same_place: bool,
	or_base: bool,
	to_yours: bool,
	/// "… play it here": a unit may also go to this battlefield.
	here: Option<u8>,
}

impl EffectPlay {
	/// Its own cost, anywhere it may go.
	fn pay() -> Self {
		EffectPlay {
			cost: PlayCost::Pay,
			to_base: false,
			anywhere: false,
			reduce: 0,
			recycle: false,
			same_place: false,
			or_base: false,
			to_yours: false,
			here: None,
		}
	}
}

/// An answer to a step of a card being played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayAnswer {
	/// A location (`PlayStep::Location`) or a move's destination (`PlayStep::Destination`).
	To(Location),
	/// A target, `None` to leave an optional one out.
	Target(Option<ObjectId>),
	/// Pay an optional cost or not.
	Pay(bool),
	/// The player the spell chooses.
	Player(PlayerId),
	/// The mode of a spell's "Choose one —".
	Mode(u8),
	/// The tag it names (rules: play.name-tag).
	Tag(String),
}

impl PlayAnswer {
	/// The choice that gives this answer.
	pub fn choice(self) -> Choice {
		match self {
			PlayAnswer::To(to) => Choice::Destination { to },
			PlayAnswer::Target(Some(unit)) => Choice::Target { unit },
			PlayAnswer::Target(None) => Choice::NoTarget,
			PlayAnswer::Pay(pay) => Choice::OptionalCost { pay },
			PlayAnswer::Player(player) => Choice::Player { player },
			PlayAnswer::Mode(index) => Choice::Mode { index },
			PlayAnswer::Tag(tag) => Choice::NameTag { tag },
		}
	}
}

impl PlayDraft {
	/// The next step and the answers it may get (see `play_answers`); `None` once complete, or
	/// if the card can't be played now. Lets a host check a whole play before making it.
	pub fn answers(
		&self,
		pool: &CardPool,
		state: &GameState,
	) -> Option<(PlayStep, Vec<PlayAnswer>)> {
		play_answers(pool, state, self)
	}

	/// The draft with `answer` given to its next step.
	pub fn answered(&self, pool: &CardPool, state: &GameState, answer: PlayAnswer) -> PlayDraft {
		match next_step(pool, state, self) {
			Some(step) => with_answer(self, step, answer),
			None => self.clone(),
		}
	}
}

// =====================================================================================
// State machine
// =====================================================================================

mod actions;
mod board;
mod checks;
mod choices;
mod cleanup;
mod combat;
mod cost_changes;
mod costs;
mod deaths;
mod effects;
mod flow;
mod leaf_board;
mod leaf_cards;
mod leaf_damage;
mod leaf_might;
mod leaf_plays;
mod leaf_turn;
mod leaves;
mod moves;
mod pay;
mod play;
mod play_steps;
mod power;
mod resolve;
mod resources;
mod targets;
mod triggers;
mod turn;
mod wrappers;

pub use self::board::*;
pub(crate) use self::checks::*;
pub use self::choices::units_forbidden_at;
pub(crate) use self::choices::*;
pub use self::choices::{
	AbilityLine, CostCards, OpenActivation, OpenPlace, OpenTokenInstead, WhyNotUse, ability_lines,
	cost_of_itself, cost_verb, open_activation, open_bonus_damage, open_place, open_replacement,
	open_token_instead,
};
pub(crate) use self::combat::*;
pub use self::combat::{damage_answers, damage_turn, lethal_needed};
pub(crate) use self::cost_changes::*;
pub(crate) use self::costs::*;
pub use self::costs::{CostSource, REPEAT_OWN_COST, cost_now, deflect_added, repeat_price};
pub use self::moves::*;
pub(crate) use self::play_steps::*;
pub use self::play_steps::{WhyNot, opened_power, why_not_play};
pub(crate) use self::power::*;
pub use self::resources::payment_price;
pub(crate) use self::resources::*;
pub(crate) use self::targets::*;

/// The most times something counted on the board repeats an effect, a grant or a change of
/// cost: far more than a game has, so that no count runs for hours.
const TIMES_MAX: u32 = 1000;

/// The same for a grant counted on the board, which each card it reaches has in full.
const GRANTS_MAX: u32 = 99;

/// The most objects on the board for a token to be played, and the most abilities that wait at
/// once: each one more makes the others slower to read.
const MOST_ON_BOARD: usize = 200;
const MOST_WAITING: usize = 250;

/// The most Might a unit has, and the most an amount read from the game is ("as many as its
/// Might"): doubled again and again, both would pass any number.
pub(crate) const MIGHT_MAX: u32 = 9_999;

/// The most keywords given to one card that it keeps.
const MOST_KEYWORDS: usize = 200;

/// The most drafts looked at to know whether a card can be played, and the most answers one
/// draft is followed for: each way to choose several things, in every order, would be tried.
const MOST_DRAFTS: u32 = 3000;

#[cfg(test)]
mod tests {
	use super::*;

	/// "You may stun an enemy unit. Then give it +1 Might.": with the optional target left out,
	/// "it" sees nothing (not the spell's first target).
	#[test]
	fn it_after_a_skipped_target_sees_nothing() {
		let item = ChainItem::new(ObjectId(1), PlayerId(0), None, None);
		let (mut cursor, mut last) = (0, None);
		let first = bind(&item, &[TargetKind::ENEMY_UNIT], &mut cursor, &mut last);
		assert_eq!(first.target, None);
		let then = bind(&item, &[TargetKind::IT], &mut cursor, &mut last);
		assert_eq!(then.target, None);
		// With a target chosen, "it" is that target, and "me" keeps seeing it too.
		let item = ChainItem::new(ObjectId(1), PlayerId(0), Some(ObjectId(7)), None);
		let (mut cursor, mut last) = (0, None);
		bind(&item, &[TargetKind::ENEMY_UNIT], &mut cursor, &mut last);
		let then = bind(&item, &[TargetKind::IT], &mut cursor, &mut last);
		assert_eq!(then.target, Some(ObjectId(7)));
		// No slot reached yet: an instruction that chooses nothing sees the item's target.
		let (mut cursor, mut last) = (0, None);
		let draw = bind(&item, &[], &mut cursor, &mut last);
		assert_eq!(draw.target, Some(ObjectId(7)));
	}

	/// Whatever a pack makes an effect count, its number stays a number and the effect ends.
	#[test]
	#[cfg(feature = "test-cards")]
	fn a_huge_count_neither_wraps_nor_runs_for_hours() {
		use arbiter_x_kernel::{GameRng, Policy, Tracked};

		let pool = std::sync::Arc::new(CardPool::test_pool());
		let deck = crate::setup::mixed_test_deck();
		let setup = crate::setup::GameSetup {
			ask_single: Vec::new(),
			mode: crate::state::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: crate::setup::TestOverrides {
				skip_deck_validation: true,
				..Default::default()
			},
		};
		let game = crate::new_game(setup, pool.clone(), 7, Policy::solo()).expect("a game");
		let mut state = game.state().clone();
		let (mut rng, mut events) = (GameRng::from_seed(1), Vec::new());
		let me = PlayerId(0);
		let source = state.player(me).hand[0];
		state.player_mut(me).this_turn.xp_gained = 1 << 30;
		let mut ctx = Ctx {
			pool: &pool,
			state: Tracked::new(&mut state),
			rng: &mut rng,
			events: &mut events,
			settling: false,
			member: None,
			left: crate::game::MOST_STEPS,
		};
		let item = ChainItem::new(source, me, None, None);
		let count = Count::XpGained;
		let each = Amount::Each {
			each: 99,
			count: count.clone(),
		};
		assert_eq!(ctx.amount(&item, &each), Some(MIGHT_MAX));
		let times = Effect::Times {
			count: Amount::Count(count),
			effect: Box::new(Effect::GainXp { amount: 1 }),
		};
		ctx.execute(&item, Some(&times));
		assert_eq!(ctx.state.player(me).xp, 1000);
	}
}
