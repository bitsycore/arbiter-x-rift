//! Events emitted by the engine. Use [`crate::Game::events_for`] to redact them per viewer.

use serde::{Deserialize, Serialize};

use crate::cards::Domain;
use crate::state::{Location, Phase, Zone};
use arbiter_x_kernel::{CardId, ObjectId, PlayerId};

/// Which deck a shuffle applied to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckKind {
	Main,
	Rune,
}

/// Why points were gained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointReason {
	Hold,
	Conquer,
	BurnOut,
	Effect,
}

/// How long what an effect gave lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
	/// "this turn".
	#[default]
	Turn,
	/// "this combat".
	Combat,
	/// No end: as long as it is on the board.
	Lasting,
}

impl Until {
	fn is_turn(&self) -> bool {
		*self == Until::Turn
	}
}

/// Something that happened. `card: None` means the identity is hidden from this viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
	GameStarted {
		first_player: PlayerId,
	},
	Shuffled {
		player: PlayerId,
		deck: DeckKind,
	},
	BattlefieldSelected {
		player: PlayerId,
		battlefield: ObjectId,
		card: CardId,
	},
	/// A battlefield token added to the board ("add the `unl-t01` battlefield token").
	BattlefieldAdded {
		player: PlayerId,
		battlefield: ObjectId,
		card: CardId,
	},
	/// A battlefield replaced by another in its place (a token, or the original swapped back;
	/// rules: battlefield.replace).
	BattlefieldReplaced {
		battlefield: ObjectId,
		card: CardId,
		replaced: CardId,
	},
	Drew {
		player: PlayerId,
		object: ObjectId,
		card: Option<CardId>,
	},
	/// Burn: the top card of the Main Deck went to the trash.
	Burned {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
	},
	Mulliganed {
		player: PlayerId,
		count: u32,
	},
	TurnStarted {
		player: PlayerId,
		number: u32,
	},
	PhaseEntered {
		phase: Phase,
	},
	ReadiedAll {
		player: PlayerId,
	},
	Channeled {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
		/// Channeled exhausted by an effect (ready otherwise).
		#[serde(default, skip_serializing_if = "is_false")]
		exhausted: bool,
	},
	RunePoolsEmptied,
	BurnedOut {
		player: PlayerId,
		point_to: PlayerId,
	},
	PointsGained {
		player: PlayerId,
		amount: u32,
		reason: PointReason,
		total: u32,
	},
	UnitsHealed,
	TurnEnded {
		player: PlayerId,
	},
	Conceded {
		player: PlayerId,
	},
	GameWon {
		player: PlayerId,
	},
	/// A card was played. Units/gear: `to` is where it entered.
	Played {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
		to: Option<Location>,
		target: Option<ObjectId>,
		/// Optional costs paid (Accelerate, Repeat) and Flow (played from the trash).
		#[serde(default, skip_serializing_if = "is_false")]
		accelerated: bool,
		#[serde(default, skip_serializing_if = "is_false")]
		repeated: bool,
		/// What each repeat paid chose, a repeat after the other.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		repeat_targets: Vec<Vec<ObjectId>>,
		/// The targets chosen after the first, in order (`None`: an optional one left out).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		later_targets: Vec<Option<ObjectId>>,
		#[serde(default, skip_serializing_if = "is_false")]
		flow: bool,
		/// The optional additional cost was paid.
		#[serde(default, skip_serializing_if = "is_false")]
		additional: bool,
		/// Played from facedown (Hidden), for free.
		#[serde(default, skip_serializing_if = "is_false")]
		hidden: bool,
		/// Played from the trash, not for a Flow cost.
		#[serde(default, skip_serializing_if = "is_false")]
		from_trash: bool,
		/// The tag or the spell named as it was played ("As you play this, name a tag").
		#[serde(default, skip_serializing_if = "Option::is_none")]
		named: Option<String>,
	},
	/// Runes were exhausted to pay energy.
	Paid {
		player: PlayerId,
		energy: u32,
	},
	PriorityPassed {
		player: PlayerId,
	},
	/// A triggered ability was put on the chain.
	Triggered {
		source: ObjectId,
		card: CardId,
		controller: PlayerId,
		/// What it chose, or the "it" it acts on: never what only made it trigger.
		target: Option<ObjectId>,
		/// The targets chosen after the first, in order (`None`: an optional one left out).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		later_targets: Vec<Option<ObjectId>>,
		/// The Equipment that gave the ability to its source.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		gear: Option<ObjectId>,
	},
	/// A player activated an ability of a permanent (it is now on the chain).
	Activated {
		player: PlayerId,
		source: ObjectId,
		card: CardId,
		target: Option<ObjectId>,
		/// Its targets after the first.
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		later_targets: Vec<Option<ObjectId>>,
	},
	/// A unit became stunned.
	Stunned {
		unit: ObjectId,
	},
	/// A unit's base Might became a number this turn; `might` is its Might now (rules:
	/// effect.base-might).
	BaseMightSet {
		unit: ObjectId,
		might: u32,
	},
	/// Damage that would be dealt to a unit was prevented (rules: damage.prevent).
	DamagePrevented {
		unit: ObjectId,
		amount: u32,
	},
	/// A player looked at the top `count` cards of their Main Deck (Predict); they stay hidden.
	Predicted {
		player: PlayerId,
		#[serde(default = "one", skip_serializing_if = "is_one")]
		count: u32,
		/// The other player whose deck it is, when it is not theirs.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		of: Option<PlayerId>,
	},
	/// Cards went to the bottom of a Main Deck. In the order they were looked at or chosen:
	/// their order at the bottom is random and known to no one.
	Recycled {
		player: PlayerId,
		count: u32,
		/// Which ones: for everyone if `public` (they were revealed or in a trash), else for
		/// the player who looked at them (`view.rs` empties the list for the others).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		cards: Vec<CardId>,
		#[serde(default, skip_serializing_if = "is_false")]
		public: bool,
	},
	/// A player looked at the top `count` cards of their Main Deck (rules: effect.dig); the
	/// cards stay hidden unless revealed.
	Dug {
		player: PlayerId,
		count: u32,
		/// The cards looked at, top first (only the player sees them: `view.rs` empties the
		/// list for everyone else).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		looked: Vec<(ObjectId, CardId)>,
		/// Whose Main Deck, when it is not theirs.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		deck: Option<PlayerId>,
		/// Each was revealed to everyone first (`Revealed`).
		#[serde(default, skip_serializing_if = "is_false")]
		revealed: bool,
	},
	/// A player gained XP.
	XpGained {
		player: PlayerId,
		amount: u32,
		total: u32,
	},
	/// A player spent XP (a cost).
	XpSpent {
		player: PlayerId,
		amount: u32,
		total: u32,
	},
	/// A unit got +`amount` Might.
	Buffed {
		unit: ObjectId,
		amount: u32,
		/// How long it lasts.
		#[serde(default, skip_serializing_if = "Until::is_turn")]
		until: Until,
	},
	/// A unit got a +1 Might buff (rules: buff).
	BuffGiven {
		unit: ObjectId,
	},
	/// A unit's buff was spent (rules: buff.spend).
	BuffSpent {
		unit: ObjectId,
	},
	/// A unit got keywords (and prohibitions with them; rules: prohibition).
	KeywordsGiven {
		unit: ObjectId,
		keywords: Vec<String>,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		prohibitions: Vec<crate::cards::Act>,
		/// How long it lasts.
		#[serde(default, skip_serializing_if = "Until::is_turn")]
		until: Until,
	},
	/// What an effect set up for later or for the turn, that nothing else shows: a mark ("Kill
	/// it the next time it takes damage"), an ability or a cost given. `unit` is its "it".
	Promised {
		player: PlayerId,
		unit: Option<ObjectId>,
		effect: Box<crate::cards::Effect>,
	},
	/// A conquer or a hold that gives no point: the battlefield can't be scored by them now.
	NotScored {
		player: PlayerId,
		battlefield: u8,
	},
	/// A unit got -`amount` Might (Disarm).
	Weakened {
		unit: ObjectId,
		amount: u32,
		/// How long it lasts.
		#[serde(default, skip_serializing_if = "Until::is_turn")]
		until: Until,
	},
	/// Two units swapped Mights this turn: `first` now has `first_might`, `second` has
	/// `second_might`.
	MightsSwapped {
		first: ObjectId,
		second: ObjectId,
		first_might: u32,
		second_might: u32,
	},
	/// The mode chosen for an ability with modes: its index and what it does.
	ModeChosen {
		source: ObjectId,
		card: CardId,
		mode: u8,
		effect: Box<crate::cards::Effect>,
		/// Who chose it, when it is not the controller ("its controller chooses one").
		#[serde(default, skip_serializing_if = "Option::is_none")]
		by: Option<PlayerId>,
	},
	/// An optional ability was not used.
	AbilityDeclined {
		source: ObjectId,
		card: CardId,
	},
	TriggerSkipped {
		source: ObjectId,
		card: CardId,
	},
	/// A spell or an ability resolved. `ignored`: it did nothing.
	Resolved {
		object: ObjectId,
		card: CardId,
		ignored: bool,
		/// It did nothing because a target it had left.
		#[serde(default, skip_serializing_if = "is_false")]
		target_gone: bool,
	},
	DamageDealt {
		unit: ObjectId,
		amount: u32,
		total: u32,
	},
	/// An effect readied a unit.
	Readied {
		unit: ObjectId,
	},
	/// An effect or a cost exhausted a unit, a gear or a legend.
	Exhausted {
		unit: ObjectId,
	},
	/// An effect would have moved a unit: `act` is what forbids it (rules: prohibition).
	MoveStopped {
		unit: ObjectId,
		act: crate::cards::Act,
	},
	/// A gear became a unit gear (`unit`), or stopped being one (rules: effect.unit-gear).
	BecameUnit {
		object: ObjectId,
		card: CardId,
		unit: bool,
	},
	/// A permanent or legend became Empowered.
	Empowered {
		object: ObjectId,
	},
	/// A permanent changed controller, staying where it is or going to its new controller's
	/// base (rules: control.until-leaves).
	ControlTaken {
		object: ObjectId,
		player: PlayerId,
	},
	/// A unit became a copy of a card (rules: effect.copy).
	BecameCopy {
		object: ObjectId,
		copy: CardId,
	},
	/// A permanent stopped being Empowered ("disempower it").
	Disempowered {
		object: ObjectId,
	},
	/// An Equipment was attached to a unit.
	Equipped {
		gear: ObjectId,
		unit: ObjectId,
	},
	/// An Equipment detached (its unit left the board, or an effect detached it).
	Detached {
		gear: ObjectId,
	},
	/// A player hid a card facedown at a battlefield (the card stays private).
	Hid {
		player: PlayerId,
		battlefield: u8,
	},
	/// A facedown card was trashed: its owner no longer controls the battlefield.
	FacedownTrashed {
		battlefield: u8,
		card: CardId,
	},
	/// A player recycled a rune from their base to Add one Power of its domain.
	RuneRecycled {
		player: PlayerId,
		domain: Domain,
	},
	/// A player's effect recycled one of their runes ("Recycle one of your runes."; rules:
	/// effect.recycle-rune): no Power is added.
	RuneReturned {
		player: PlayerId,
		domain: Domain,
	},
	/// A player paid Energy so that their spell is not countered (rules: counter.unless).
	PaidUnless {
		player: PlayerId,
		spell: ObjectId,
		energy: u32,
	},
	/// A player paid Power (one entry per symbol, the domain used).
	PaidPower {
		player: PlayerId,
		power: Vec<Domain>,
	},
	UnitKilled {
		unit: ObjectId,
		card: CardId,
	},
	/// A unit would have died; `source`'s replacement happened instead (rules: replacement.die).
	DeathReplaced {
		unit: ObjectId,
		source: ObjectId,
		card: CardId,
	},
	/// An effect healed a unit (its damage removed).
	Healed {
		unit: ObjectId,
	},
	/// A unit's next death this turn will be replaced (rules: replacement.die).
	Shielded {
		unit: ObjectId,
	},
	/// The destination of an ability's move was chosen (rule 355.4).
	DestinationChosen {
		source: ObjectId,
		unit: ObjectId,
		to: Location,
	},
	/// "Gain control of a spell" (rules: control.spell): `player` now controls `spell` on the
	/// chain.
	SpellTaken {
		spell: ObjectId,
		player: PlayerId,
	},
	/// The player who took a spell made new choices for it.
	Rechosen {
		spell: ObjectId,
		player: PlayerId,
		units: Vec<ObjectId>,
	},
	/// A spell was countered (rule 426): it left the chain for its owner's trash (or hand). With
	/// `ability`, an ability of `object` left the chain.
	Countered {
		object: ObjectId,
		card: CardId,
		#[serde(default, skip_serializing_if = "is_false")]
		ability: bool,
	},
	/// `player` (whose effect it was, for a move by an effect) moved units.
	Moved {
		player: PlayerId,
		units: Vec<ObjectId>,
		to: Location,
	},
	Recalled {
		unit: ObjectId,
	},
	/// A legend joined a Legend Zone (rules: effect.add-legend).
	LegendAdded {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
	},
	/// A legend added by an effect left its Legend Zone (rules: effect.add-legend).
	LegendLeft {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
	},
	/// A token was played (rules 179-187).
	TokenPlayed {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
		to: Location,
	},
	/// Energy and Power were added to a rune pool (rules 430).
	Added {
		player: PlayerId,
		energy: u32,
		power: Vec<crate::cards::Power>,
		/// What it may pay for ("Use only to play spells.").
		#[serde(default, skip_serializing_if = "Option::is_none")]
		only: Option<crate::cards::AddOnly>,
	},
	/// A card was discarded (it is a new object in the trash).
	Discarded {
		player: PlayerId,
		object: ObjectId,
		card: CardId,
	},
	/// A unit was returned to its owner's hand (it is a new object there).
	ReturnedToHand {
		unit: ObjectId,
		player: PlayerId,
	},
	/// A card was put in its owner's trash, banishment or Main Deck by an effect (rules:
	/// zone.put). `object` is the card where it was (public: the board, the chain or the
	/// trash), not the new object, which may be hidden in a deck.
	Put {
		object: ObjectId,
		card: CardId,
		player: PlayerId,
		to: crate::cards::PutTo,
	},
	/// A player put a card from their hand in their Main Deck (`to`: on top or at the bottom):
	/// the card stays hidden.
	PutFromHand {
		player: PlayerId,
		to: crate::cards::PutTo,
	},
	Contested {
		battlefield: u8,
		player: PlayerId,
	},
	ShowdownStarted {
		battlefield: u8,
		focus: PlayerId,
	},
	FocusPassed {
		player: PlayerId,
		to: PlayerId,
	},
	CombatStarted {
		battlefield: u8,
		attacker: PlayerId,
		defender: PlayerId,
	},
	DamageAssigned {
		by: PlayerId,
		unit: ObjectId,
		amount: u32,
	},
	ShowdownEnded {
		battlefield: u8,
	},
	ControlChanged {
		battlefield: u8,
		controller: Option<PlayerId>,
	},
	Conquered {
		battlefield: u8,
		player: PlayerId,
	},
	/// Final point rule: a Conquer at Victory Score - 1 without having scored every battlefield.
	FinalPointDenied {
		player: PlayerId,
	},
	/// "If a player would score 1 point from conquering or holding during their first or second
	/// turn, they draw 1 instead." (rules: scoring.early-draw).
	ScoreReplaced {
		player: PlayerId,
	},
	/// Tabletop mode: a player moved a card by hand. `object` is the new object id.
	ManualMove {
		by: PlayerId,
		object: ObjectId,
		from: Zone,
		to: Zone,
		card: Option<CardId>,
	},
	/// Tabletop mode: any other manual edit, described for the log.
	ManualEdit {
		by: PlayerId,
		description: String,
	},
	/// A card was revealed to every player.
	Revealed {
		by: PlayerId,
		object: ObjectId,
		card: CardId,
	},
}

fn one() -> u32 {
	1
}

fn is_one(value: &u32) -> bool {
	*value == 1
}

fn is_false(value: &bool) -> bool {
	!*value
}
