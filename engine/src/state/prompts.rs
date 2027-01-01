//! What the game holds while a player answers: the open question (`Prompt`), the drafts of
//! a play, a move, an activation and a payment, a trigger waiting for its choices, and what
//! an instruction keeps while it waits (`Resolving`, `Resume`).

use super::*;

/// A triggered ability waiting to be put on the chain (rules: trigger.queue).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PendingTrigger {
	/// The object whose ability triggered (it may have left the board, e.g. "when I die").
	pub source: ObjectId,
	pub controller: PlayerId,
	pub effect: crate::cards::Effect,
	#[serde(default)]
	pub optional: bool,
	/// Its targets must be at this battlefield ("here", or played from facedown there).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub here: Option<u8>,
	/// "It": the card that made it trigger ("When an opponent plays a unit, [Stun] it.").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub it: Option<ObjectId>,
	/// Its targets chosen so far, in order (`None`: an optional one left out).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub targets: Vec<Option<ObjectId>>,
	/// The player it chose ("When you play me, choose an opponent. They …").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub chosen_player: Option<PlayerId>,
}

/// A dig waiting for its card (rules: effect.dig; `Effect::Dig`): the cards looked at, in
/// order from the top, and what may be taken.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Digging {
	pub player: PlayerId,
	pub cards: Vec<ObjectId>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub what: Option<crate::cards::Chooses>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub filter: Option<crate::cards::TargetFilter>,
	#[serde(default)]
	pub may: bool,
	#[serde(default)]
	pub take: crate::cards::DigTake,
	#[serde(default)]
	pub rest: crate::cards::DigRest,
	/// Every card was revealed (no need to reveal the one taken).
	#[serde(default)]
	pub revealed: bool,
	/// The cards are this player's revealed hand (`Effect::RevealHand`), not the top of
	/// `player`'s Main Deck.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub owner: Option<PlayerId>,
	/// "reducing its cost by {2}": the Energy taken off the card played (rules: effect.dig).
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub reduce: u32,
	/// The card whose effect digs (`DigTake::Keep` marks the card it chooses with it).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub source: Option<ObjectId>,
	/// The cards are the top of this player's Main Deck, not `player`'s (rules:
	/// effect.dig-opponent).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub deck: Option<PlayerId>,
	/// "If the played card is a unit, you may play it here.": this battlefield too.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub also: Option<u8>,
	/// "that has Might up to 1 more than the killed unit": the most printed Might it may have.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_might: Option<u32>,
}

/// An in-progress multi-unit Standard Move (units are selected one by one).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MoveDraft {
	pub player: PlayerId,
	pub to: Location,
	pub selected: Vec<ObjectId>,
}

/// An activated ability whose controller is still choosing (rules: ability.activated;
/// `Prompt::Activate`): the player it chooses and its targets after the first (which comes with
/// `Choice::Activate`), asked one at a time; paid once all are chosen.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Activation {
	pub player: PlayerId,
	pub source: ObjectId,
	pub index: u8,
	/// Its targets chosen so far, in order (`None`: an optional one left out).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub targets: Vec<Option<ObjectId>>,
	/// The player it chose ("Choose an opponent. They …").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub chosen_player: Option<PlayerId>,
	/// The cards its cost recycles (trash) or discards (hand), chosen after its targets (rules:
	/// cost.recycle, cost.action).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub cost_cards: Vec<ObjectId>,
}

/// A card being played or an ability being activated, waiting for its controller to choose how
/// to pay its Power (rules: cost.pay).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Payment {
	pub player: PlayerId,
	pub action: PaidAction,
}

/// One paid repeat of a spell (rules: keyword.repeat): the mode of its "Choose one —", if it
/// has one, and its targets in order (`None`: an optional one left out).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Repeat {
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modes: Vec<u8>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub targets: Vec<Option<ObjectId>>,
	/// Where its moves send their targets, in order (rule 820: its own choices).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub to: Vec<Location>,
}

/// A card being played, its choices made one at a time (rules: play.steps; `Decision::Play`).
/// `None` in an optional cost: not decided yet. Complete, it is what gets paid and played.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayDraft {
	pub player: PlayerId,
	pub card: ObjectId,
	/// Where a unit or gear goes, or where a move spell sends its first target (rule 355.4).
	pub to: Option<Location>,
	/// Where its later moves send their targets, in order.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub later_to: Vec<Location>,
	/// The targets chosen so far, in order (`None`: an optional one left out).
	pub targets: Vec<Option<ObjectId>>,
	pub accelerate: Option<bool>,
	/// The answers to the card's Repeat costs so far, in order (`true`: paid).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub repeat: Vec<bool>,
	/// The paid repeats, in order: each one's mode and targets, chosen after it is paid (they
	/// may be the first ones again, unless "Choose one you haven't already chosen").
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub repeats: Vec<Repeat>,
	/// The card's optional additional cost (`CardDef::additional`).
	pub additional: Option<bool>,
	/// The amount of Power its "pay any amount of Power" cost takes (`CardDef::any_power`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub amount: Option<u8>,
	/// Played for its alternative cost (`CardDef::alternative`; rules: cost.alternative).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub alternative: Option<bool>,
	/// The player it chooses ("Choose an opponent. They …").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub chosen_player: Option<PlayerId>,
	/// Played by an effect as it resolves (rules: play.by-effect), with this cost: from any
	/// zone, at any speed, not Flow, and it can't be taken back.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub by_effect: Option<crate::cards::PlayCost>,
	/// The object its additional cost acts on (`Some(None)`: not paid; rules: cost.action).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cost_object: Option<Option<ObjectId>>,
	/// "any number of friendly units": the objects after the first, and whether the player
	/// stopped (rules: cost.any-number).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub cost_more: Vec<ObjectId>,
	#[serde(default, skip_serializing_if = "is_false")]
	pub cost_done: bool,
	/// The card shown off (`Some(None)`: none; rules: keyword.show-off).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub shown: Option<Option<ObjectId>>,
	/// The tag named as it is played (rules: play.name-tag).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub named_tag: Option<String>,
	/// Played by an effect with its Energy cost reduced by this much.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub reduce: u32,
	/// The modes of a spell's "Choose one —" (rules: play.mode).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modes: Vec<u8>,
	/// Whether the legend's "exhaust me and three friendly units" cost is paid (rules:
	/// cost.exhaust-units), and the units chosen for it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub exhaust: Option<bool>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub exhausted: Vec<ObjectId>,
	/// "… plays it to any battlefield" (rules: play.by-effect): a unit may go to any
	/// battlefield.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub anywhere: bool,
	/// "… to a battlefield you control" (rules: play.by-effect): only there.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub to_yours: bool,
	/// "… play it here": a unit may also go to this battlefield (rules: play.by-effect).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub also: Option<u8>,
	/// "… back to the same location or to their base": only to `also` or its player's base.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub only_also: bool,
	/// "Recycle that spell after you play it." (rules: play.by-effect).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub recycle: bool,
}

impl PlayDraft {
	pub fn new(player: PlayerId, card: ObjectId) -> Self {
		PlayDraft {
			only_also: false,
			player,
			card,
			to: None,
			later_to: Vec::new(),
			targets: Vec::new(),
			accelerate: None,
			repeat: Vec::new(),
			repeats: Vec::new(),
			additional: None,
			amount: None,
			alternative: None,
			chosen_player: None,
			by_effect: None,
			cost_object: None,
			cost_more: Vec::new(),
			cost_done: false,
			shown: None,
			named_tag: None,
			reduce: 0,
			modes: Vec::new(),
			exhaust: None,
			exhausted: Vec::new(),
			anywhere: false,
			to_yours: false,
			also: None,
			recycle: false,
		}
	}

	/// The first target.
	pub fn target(&self) -> Option<ObjectId> {
		self.targets.first().copied().flatten()
	}

	/// The part of the play its choices are made for now: the last paid repeat's own mode,
	/// targets and places, else the play itself.
	pub fn asked(&self) -> std::borrow::Cow<'_, PlayDraft> {
		match self.repeats.last() {
			Some(last) => std::borrow::Cow::Owned(self.of_repeat(last)),
			None => std::borrow::Cow::Borrowed(self),
		}
	}

	/// The play as `repeat` does it again: its own choices.
	pub fn of_repeat(&self, repeat: &Repeat) -> PlayDraft {
		PlayDraft {
			modes: if repeat.modes.is_empty() {
				self.modes.clone()
			} else {
				repeat.modes.clone()
			},
			targets: repeat.targets.clone(),
			to: repeat.to.first().copied(),
			later_to: repeat.to.iter().skip(1).copied().collect(),
			repeats: Vec::new(),
			..self.clone()
		}
	}

	/// The unit the next destination is for: the first target, then each later move's
	/// (`Effect::destination_slots`).
	pub fn destination_unit(&self, effect: Option<&crate::cards::Effect>) -> Option<ObjectId> {
		let Some(effect) = effect else {
			return self.target();
		};
		let next = if self.to.is_none() {
			0
		} else {
			1 + self.later_to.len()
		};
		let slot = *effect.destination_slots().get(next)?;
		self.targets.get(slot).copied().flatten()
	}

	/// The targets after the first.
	pub fn later_targets(&self) -> Vec<Option<ObjectId>> {
		self.targets.iter().skip(1).copied().collect()
	}

	pub fn accelerated(&self) -> bool {
		self.accelerate == Some(true)
	}

	/// At least one Repeat cost is paid.
	pub fn repeated(&self) -> bool {
		self.repeat.contains(&true)
	}

	/// The Repeat costs paid, by their index on the card.
	pub fn paid_repeats(&self) -> impl Iterator<Item = usize> + '_ {
		self.repeat
			.iter()
			.enumerate()
			.filter(|(_, paid)| **paid)
			.map(|(index, _)| index)
	}

	/// Every object the repeats chose.
	pub fn repeat_targets(&self) -> impl Iterator<Item = ObjectId> + '_ {
		self.repeats
			.iter()
			.flat_map(|repeat| repeat.targets.iter().copied().flatten())
	}

	/// Every mode taken so far: the spell's, then its repeats'.
	pub fn taken_modes(&self) -> impl Iterator<Item = u8> + '_ {
		self.modes.iter().copied().chain(
			self.repeats
				.iter()
				.flat_map(|repeat| repeat.modes.iter().copied()),
		)
	}

	pub fn paid_additional(&self) -> bool {
		self.additional == Some(true) || self.cost_object.flatten().is_some()
	}

	/// The objects its cost action acts on, in the order chosen.
	pub fn cost_objects(&self) -> impl Iterator<Item = ObjectId> + '_ {
		self.cost_object
			.flatten()
			.into_iter()
			.chain(self.cost_more.iter().copied())
	}
}

/// What a `Payment` is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaidAction {
	Play(Box<PlayDraft>),
	Activate {
		source: ObjectId,
		index: u8,
		target: Option<ObjectId>,
		/// Its targets after the first.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		later_targets: Vec<Option<ObjectId>>,
		/// The player it chose.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		chosen_player: Option<PlayerId>,
		/// The cards its cost recycles or discards.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		cost_cards: Vec<ObjectId>,
	},
	/// A Standard Move taxed by an enemy unit there (rules: move.tax).
	Move(MoveDraft),
	/// Hide a card with Hidden facedown at a battlefield (rules: keyword.hidden).
	Hide {
		card: ObjectId,
		battlefield: u8,
	},
	/// What a trigger costs to finalize: its own cost ("you may pay {1} to …", rule 383.3.b)
	/// and the Deflect cost of its targets (rules: keyword.deflect), or of `target` for one
	/// from before triggers kept them; the trigger goes on the chain once paid.
	Trigger {
		trigger: Box<PendingTrigger>,
		target: Option<ObjectId>,
	},
	/// A cost paid as an instruction resolves ("you may pay {1} to …", Weaponmaster's Equip
	/// cost), when its Power can be paid more than one way.
	Resolving {
		item: Box<ChainItem>,
		energy: u32,
		power: Vec<crate::cards::Power>,
		/// The paying card's domains, for [C].
		domains: Vec<Domain>,
		/// Exhaust the item's card too ("exhaust me").
		exhaust: bool,
		/// What paying does.
		paid: Paid,
	},
}

/// What a cost paid while resolving buys (see `PaidAction::Resolving`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Paid {
	/// The instruction after "to" (`Effect::Pay`).
	Effect(Box<crate::cards::Effect>),
	/// Attach this gear to this unit (rules: keyword.weaponmaster).
	Equip { gear: ObjectId, unit: ObjectId },
}

/// A player choosing cards to discard.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Discarding {
	pub player: PlayerId,
	pub count: u32,
}

/// Unit tokens an instruction plays with no place named: their player chooses where each
/// enters, its base or a battlefield it controls (rules: token.place).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TokenPlacing {
	pub item: ChainItem,
	pub token: CardId,
	/// One entry for each token still to play: whether it enters exhausted.
	pub exhausted: Vec<bool>,
	/// "Then ready two of them": how many of the first ones are readied once all are played.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub ready_first: u32,
	/// Those already played that will be.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub to_ready: Vec<ObjectId>,
	/// The unit the last one is the additional copy of (rules: token.double).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub doubler: Option<ObjectId>,
}

/// The one question the game waits on (besides the turn's own decisions). Only one is open at a
/// time; each has its `Decision`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Prompt {
	/// A Standard Move choosing its units (`Decision::SelectMovers`).
	Move(MoveDraft),
	/// A card being played, its choices made one at a time (`Decision::Play`).
	Play(Box<PlayDraft>),
	/// A trigger whose controller chooses its target (`Decision::ChooseTarget`).
	Target(PendingTrigger),
	/// An activated ability whose controller chooses its player or its next target
	/// (`Decision::ChoosePlayer`, `Decision::ChooseTarget`).
	Activate(Activation),
	/// The chain item (an index) whose controller chooses where its unit moves
	/// (`Decision::ChooseDestination`).
	Destination(usize),
	/// Unit tokens being played, their player choosing where each enters (rules: token.place;
	/// `Decision::ChooseDestination`).
	Token(Box<TokenPlacing>),
	/// An optional ("you may") trigger whose controller decides, as it is finalized, whether to
	/// use it (rules: trigger.optional; `Decision::UseAbility`).
	UseAbility(PendingTrigger),
	/// A trigger with modes ("choose one —") whose controller chooses one as it is finalized
	/// (rules: effect.modes; `Decision::ChooseMode`).
	Mode(PendingTrigger),
	/// A player sees this top card of their deck and decides (rules: keyword.vision;
	/// `Decision::Predict`).
	Predict {
		player: PlayerId,
		card: ObjectId,
		/// The cards still to decide after it ("[Predict 3]"), from the top.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		next: Vec<ObjectId>,
		/// The cards kept on top so far: two or more are then put back in any order.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		kept: Vec<ObjectId>,
	},
	/// A player chooses how to pay a Power cost (`Decision::PayPower`).
	Pay(Payment),
	/// A player chooses cards to discard (`Decision::Discard`).
	Discard(Discarding),
	/// A player takes a card from the top of their Main Deck (`Decision::Dig`).
	Dig(Digging),
	/// A player chooses the target of an instruction as it resolves ("Each player kills one of
	/// their units."; `Decision::ChooseTarget`).
	Resolve(Box<Resolving>),
	/// "Counter a spell unless its controller pays {2}.": that player decides whether to pay
	/// (`Decision::PayUnless`; rules: counter.unless).
	Unless(Unless),
	/// "You may pay [Rainbow]. If you do, … Otherwise, …": the item's controller decides as it
	/// resolves (`Decision::UseAbility`; rules: cost.pay-or). `effect` is the `pay_or`.
	PayOr {
		item: Box<ChainItem>,
		effect: crate::cards::Effect,
	},
	/// "You may make new choices for it": the new controller of a spell chooses its targets
	/// again (`Decision::ChooseTarget`; rules: control.spell).
	Rechoose(Box<Rechoose>),
	/// Units dying at once, waiting for "you may … instead" questions (`Decision::UseReplacement`;
	/// rules: replacement.optional).
	Replace(Box<Deaths>),
	/// A player chooses one of several effects as an instruction resolves ("Deal 6 to it unless
	/// its controller has you draw 2.", "Pay any amount of …"; `Decision::ChooseMode`; rules:
	/// effect.picks).
	Pick(Box<Picking>),
}

/// An instruction waiting for a player to choose one of `modes` (rules: effect.picks): the one
/// chosen is done for `item.controller`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Picking {
	pub item: ChainItem,
	pub player: PlayerId,
	pub modes: Vec<crate::cards::Effect>,
	/// "Pay any amount": the index chosen is the amount paid (the count `paid`).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub amounts: bool,
}

/// Units that die at once once every "you may … instead" replacement of theirs was asked
/// (rules: replacement.optional).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Deaths {
	/// The units, each with the zone it was in: one that left it since no longer dies here.
	pub units: Vec<(ObjectId, Zone)>,
	/// Replacements declined, as (unit, source).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub declined: Vec<(ObjectId, ObjectId)>,
	/// Units whose death was replaced already in this cleanup: they die if still lethal.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub replaced: Vec<ObjectId>,
	/// The replacement asked now.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub asking: Option<DeathQuestion>,
	/// The replacement a unit's controller chose to apply first, as (unit, source) (rules:
	/// replacement.order).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub first: Option<(ObjectId, ObjectId)>,
	/// The rest of a combat that waits for these deaths.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub combat: Option<CombatRest>,
}

/// One "you may … instead" replacement asked to `player`, its source's controller (or the dying
/// unit's, for "its controller may pay").
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeathQuestion {
	pub unit: ObjectId,
	pub source: ObjectId,
	pub player: PlayerId,
	/// "You may kill a friendly unit to …": the units that may die for it (one is chosen).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub victims: Vec<ObjectId>,
	/// Several replacements apply to `unit`: `player`, its controller, chooses the one applied
	/// first among these sources (rules: replacement.order). Nothing else is asked then.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub order: Vec<ObjectId>,
	/// "You may pay …" with several ways to pay its Power: the runes to recycle, for each.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub ways: Vec<Vec<Domain>>,
}

/// A spell whose new controller is choosing its targets again, slot by slot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rechoose {
	pub spell: ObjectId,
	pub player: PlayerId,
	/// The spell's instructions (its mode, if it has modes).
	pub effect: crate::cards::Effect,
	/// The targets it had, in slot order.
	pub old: Vec<Option<ObjectId>>,
	/// The targets chosen again so far.
	pub chosen: Vec<Option<ObjectId>>,
	pub here: Option<u8>,
	/// The modes of its "Choose one —", while its mode is chosen again first.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modes: Vec<crate::cards::Effect>,
}

/// A counter waiting for the countered spell's controller to pay or not.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Unless {
	/// Who may pay (the spell's controller).
	pub player: PlayerId,
	/// The card of the counter (spell or ability source).
	pub source: ObjectId,
	/// The spell to counter.
	pub spell: ObjectId,
	pub kind: crate::cards::TargetKind,
	/// The counter's controller.
	pub by: PlayerId,
	pub energy: u32,
	pub to_hand: bool,
}

/// An instruction waiting for its target, chosen by `item.controller` as it resolves; then
/// `players` do it in turn (rules: effect.each-player).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resolving {
	pub item: ChainItem,
	pub effect: crate::cards::Effect,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub players: Vec<PlayerId>,
	/// `Effect::Split`: the damage still to give, and the unit given each point so far.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub left: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub split: Vec<ObjectId>,
	/// The targets found when it was asked ("a unit with less Might than that unit had"); empty:
	/// the instruction's own.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub only: Vec<ObjectId>,
}

/// The rest of a sequence ("Discard 1, then draw 2.") that a prompt interrupted while resolving:
/// it runs once the prompt is answered.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Resume {
	pub item: ChainItem,
	pub steps: Vec<crate::cards::Effect>,
	/// "Each player …" interrupted by a player's prompt: the first step (`each_player`) is
	/// still to be done by these players, in order, before the rest.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub players: Vec<PlayerId>,
}
