//! Riftbound decisions and choices.
//!
//! Complex actions are decomposed into small decisions, each with a finite, enumerable list of
//! legal choices, so bots and AI agents only ever pick from a list.

use arbiter_x_kernel::ObjectId;
use serde::{Deserialize, Serialize};

use crate::cards::{Domain, Effect, Power};
use crate::state::Location;

/// What a player is asked.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Decision {
	/// Choose up to `max` cards from hand to set aside and redraw.
	Mulligan { max: u8 },
	/// Neutral Open state in your Main Phase: play a card, start a Standard Move, or end the turn.
	MainAction,
	/// Closed state (a chain exists) and you have priority: play a Reaction or pass.
	Priority,
	/// Showdown Open state and you have Focus: play an Action/Reaction or pass.
	Focus { battlefield: u8 },
	/// Selecting the units of a Standard Move.
	SelectMovers {
		to: Location,
		selected: Vec<ObjectId>,
	},
	/// Several showdowns/combats are staged: the turn player picks which starts.
	ChooseFight { battlefields: Vec<u8> },
	/// Combat damage: pick the next enemy unit to assign damage to.
	AssignDamage { battlefield: u8, remaining: u32 },
	/// Several of your abilities triggered at once: pick which goes on the chain next
	/// (the last one put on resolves first).
	OrderTriggers { sources: Vec<ObjectId> },
	/// Choose the target of a triggered ability as it goes on the chain.
	ChooseTarget { source: ObjectId, effect: Effect },
	/// A triggered or activated ability of `source` moves `unit`: choose where (rule 355.4).
	ChooseDestination { source: ObjectId, unit: ObjectId },
	/// An ability of yours that chooses a player ("choose an opponent") is going on the chain:
	/// choose one (`Choice::Player`).
	ChoosePlayer { source: ObjectId, effect: Effect },
	/// You looked at the top cards of your Main Deck (`cards`, from the top): take one of them
	/// (`Choice::Take`), into your hand or to play it (`take`); `may`: or none
	/// (`Choice::TakeNone`).
	Dig {
		cards: Vec<ObjectId>,
		take: crate::cards::DigTake,
		may: bool,
	},
	/// An optional ("you may") ability of yours triggered: use it or not.
	UseAbility { source: ObjectId, effect: Effect },
	/// An ability of yours with modes ("choose one —") is going on the chain: choose one.
	ChooseMode {
		source: ObjectId,
		modes: Vec<Effect>,
	},
	/// "Counter a spell unless its controller pays {2}.": your `spell` is countered unless you pay
	/// `energy` (`Choice::Use` pays, `Choice::Decline` lets it be countered).
	PayUnless {
		source: ObjectId,
		spell: ObjectId,
		energy: u32,
	},
	/// `unit` would die and `source` has a "you may … instead" replacement for it (rules:
	/// replacement.optional): use it (`Choice::Use`, or `Choice::Target` naming one of `victims`
	/// for "you may kill a friendly unit to …") or let it die (`Choice::Decline`). A Power cost
	/// with several ways to pay it (`ways`): one `Choice::PayPower` for each uses it.
	UseReplacement {
		unit: ObjectId,
		source: ObjectId,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		victims: Vec<ObjectId>,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		ways: Vec<Vec<Domain>>,
	},
	/// Several replacements apply to the death of your `unit` (rules: replacement.order): choose
	/// the one applied first, by its source (`Choice::Replacement`).
	OrderReplacements {
		unit: ObjectId,
		sources: Vec<ObjectId>,
	},
	/// Predict: you looked at the top card of your Main Deck (`card`); recycle it or keep it.
	Predict { card: ObjectId },
	/// A cost is paid (rules: cost.pay, cost.pay-with-abilities): `energy` and the symbols
	/// `power` (what is in the pool is spent first). The answers: the runes to recycle for the
	/// Power, one `Choice::PayPower` for each way, or first an ability that adds Energy or
	/// Power (`Choice::Activate`: a Seal, a Gold token), after which the payment is asked again.
	PayPower {
		#[serde(default, skip_serializing_if = "crate::cards::is_zero")]
		energy: u32,
		power: Vec<Power>,
	},
	/// Discard: pick a card from your hand (`count` still to discard).
	Discard { count: u32 },
	/// A card being played, one choice at a time (rules: play.steps): `step` is the next one.
	/// `to` and `targets` are what was chosen so far.
	Play {
		card: ObjectId,
		step: PlayStep,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		to: Option<Location>,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		targets: Vec<Option<ObjectId>>,
	},
}

/// The next choice of a card being played (`Decision::Play`), in the order they are asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum PlayStep {
	/// Where a unit or gear goes (`Choice::Destination`).
	Location,
	/// The player the spell chooses ("Choose an opponent"; `Choice::Player`).
	Player,
	/// Target `slot` of the spell, from 0 (`Choice::Target`, or `Choice::NoTarget` if optional).
	Target { slot: u8 },
	/// Where a move spell sends its first target (`Choice::Destination`).
	Destination,
	/// Pay Accelerate or not (`Choice::OptionalCost`).
	Accelerate,
	/// Pay Repeat or not.
	Repeat,
	/// The target of the repeated effect.
	RepeatTarget,
	/// Pay the optional additional cost or not.
	Additional,
	/// Show off a card or not (`Choice::Target` or `Choice::NoTarget`; rules: keyword.show-off).
	ShowOff,
	/// The mode of a spell's "Choose one —" (`Choice::Mode`; rules: play.mode).
	Mode,
	/// Pay the legend's "exhaust me and three friendly units" cost or not
	/// (`Choice::OptionalCost`; rules: cost.exhaust-units).
	Exhaust,
	/// A unit that cost exhausts (`Choice::Target`).
	ExhaustUnit,
	/// The object an additional cost acts on ("kill a friendly unit"; `Choice::Target`, or
	/// `Choice::NoTarget` if it is optional; rules: cost.action).
	CostAction,
	/// "As you play this, name a tag." (`Choice::NameTag`; rules: play.name-tag).
	NameTag,
	/// Play it for its alternative cost or not ("you may play me for [Mind]";
	/// `Choice::OptionalCost`; rules: cost.alternative).
	Alternative,
	/// How much Power its "pay any amount of Power" cost takes (`Choice::Mode`: the amount;
	/// rules: cost.any-amount).
	Amount,
}

/// An answer to a decision.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "choice", rename_all = "snake_case")]
pub enum Choice {
	/// Cards to set aside (may be empty = keep).
	Mulligan {
		set_aside: Vec<ObjectId>,
	},
	/// Declare the end of the turn.
	EndTurn,
	/// Pass priority or Focus.
	Pass,
	/// Start playing a card from hand, the Champion Zone, facedown or (Flow) the trash. What it
	/// needs is then asked one step at a time (`Decision::Play`); costs are paid at the end,
	/// automatically unless the Power can be paid with runes of different domains (then
	/// `Decision::PayPower` follows).
	Play {
		card: ObjectId,
	},
	/// Leave out an optional target of the card being played.
	NoTarget,
	/// The tag the card being played names (`PlayStep::NameTag`).
	NameTag {
		tag: String,
	},
	/// The player a card being played or an ability going on the chain chooses.
	Player {
		player: arbiter_x_kernel::PlayerId,
	},
	/// Pay the optional cost the card being played asks about (Accelerate, Repeat, additional).
	OptionalCost {
		pay: bool,
	},
	/// Stop playing the card: nothing was paid, it stays where it was.
	CancelPlay,
	/// Start a Standard Move to a destination; units are then selected one by one.
	StartMove {
		to: Location,
	},
	SelectMover {
		unit: ObjectId,
	},
	ConfirmMove,
	CancelMove,
	/// Start the staged showdown/combat at this battlefield.
	ChooseFight {
		battlefield: u8,
	},
	/// Assign damage to this unit (lethal amount, or everything left if all are lethal).
	AssignTo {
		unit: ObjectId,
	},
	/// Put this pending trigger on the chain next: of its source's abilities that wait, the one
	/// at `nth` (from 0; rules: trigger.order).
	PutTrigger {
		source: ObjectId,
		#[serde(default, skip_serializing_if = "crate::cards::is_zero_u8")]
		nth: u8,
	},
	/// Apply this replacement (by its source) first (`Decision::OrderReplacements`).
	Replacement {
		source: ObjectId,
	},
	/// Target of the triggered ability being put on the chain, or of the card being played.
	Target {
		unit: ObjectId,
	},
	/// Where the ability being put on the chain moves its unit; where the card being played goes,
	/// or moves its target.
	Destination {
		to: Location,
	},
	/// Activate ability `index` of the permanent `source` (cost paid as for `Play`).
	Activate {
		source: ObjectId,
		index: u8,
		target: Option<ObjectId>,
	},
	/// Use the optional ability that is resolving.
	Use,
	/// Don't use it (it leaves the chain without effect).
	Decline,
	/// Take this card of a dig.
	Take {
		card: ObjectId,
	},
	/// Take none of a dig's cards ("you may").
	TakeNone,
	/// Predict: put the card on the bottom of the Main Deck.
	Recycle,
	/// Predict: leave the card on top.
	KeepOnTop,
	/// Hide a card with Hidden facedown at a battlefield you control, for [A]
	/// (rules: keyword.hidden).
	Hide {
		card: ObjectId,
		battlefield: u8,
	},
	/// Pay the Power cost by recycling runes of these domains (one per rune, sorted).
	/// `less_power`: with "{1} or [Rainbow] less" taken off the Power, not the Energy (rules:
	/// cost.either).
	PayPower {
		recycle: Vec<Domain>,
		#[serde(default, skip_serializing_if = "std::ops::Not::not")]
		less_power: bool,
	},
	/// Discard this card from your hand.
	Discard {
		card: ObjectId,
	},
	/// The mode of an ability with modes (`Decision::ChooseMode`), by its index.
	Mode {
		index: u8,
	},
}

impl Choice {
	/// Canonical form, so equivalent choices compare equal (unordered card sets are sorted).
	pub fn normalized(mut self) -> Self {
		match &mut self {
			Choice::Mulligan { set_aside } => set_aside.sort(),
			Choice::PayPower { recycle, .. } => recycle.sort(),
			_ => {}
		}
		self
	}
}
