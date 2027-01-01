//! Discounts, prohibitions and cost changes.

use super::*;

/// A reduction of a card's own cost as it is played (rules: cost.discount): `energy` and
/// `power` less, times `per` if it counts something, only while `condition` holds (Legion and
/// Level are checks: `{ is: legion }`, `{ is: level, xp: 6 }`). `instead` replaces the
/// reduction before it when it applies ("[Level 6] I cost {4} less instead."); `minimum`
/// keeps the Energy cost at least that ("to a minimum of {1}").
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Discount {
	#[serde(default, skip_serializing_if = "is_zero")]
	pub energy: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub power: Vec<Power>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub per: Option<Count>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub condition: Option<Condition>,
	#[serde(default, skip_serializing_if = "is_false")]
	pub instead: bool,
	#[serde(default, skip_serializing_if = "is_zero")]
	pub minimum: u32,
}

impl Discount {
	/// "{2} less", always.
	pub fn new(energy: u32) -> Self {
		Discount {
			energy,
			power: Vec::new(),
			per: None,
			condition: None,
			instead: false,
			minimum: 0,
		}
	}
}

/// What a `Prohibition` forbids (rules: prohibition).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
	/// Be chosen by enemy spells and abilities.
	BeChosen,
	/// Be countered (a spell, or the spells and abilities of `whose`).
	BeCountered,
	/// Be dealt damage.
	BeDealtDamage,
	/// Deal combat damage.
	DealCombatDamage,
	/// Move at all (a Standard Move or by an effect).
	Move,
	/// Take a Standard Move from a battlefield to base.
	MoveToBase,
	/// Units be played (at the source's battlefield, with `here`).
	PlayUnits,
	/// Score by conquering or holding.
	Score,
	/// Hidden cards be revealed (played from face down).
	RevealHidden,
	/// [Temporary] effects trigger.
	TriggerTemporary,
	/// Spells with the name the source named be played ("opponents can't play spells with that
	/// name"; rules: prohibition.named).
	PlayNamed,
	/// Be played ("I can't be played on your first, second, or third turns": `before_turn`;
	/// rules: prohibition.be-played).
	BePlayed,
	/// Channel more than 1 rune in the Channel Phase (rules: prohibition.channel).
	ChannelMore,
	/// Units ready during the Awaken Phase (rules: prohibition.awaken).
	ReadyInAwaken,
	/// "I can't be readied." (rules: prohibition.ready): by anything, the Awaken Phase too.
	BeReadied,
	/// "Spells and abilities can't ready enemy units and gear." (rules: prohibition.ready).
	BeReadiedByEffect,
	/// "Opponents can only play units to their base." (rules:
	/// prohibition.play-to-battlefield).
	PlayToBattlefield,
	/// "I can't be moved by enemy spells and abilities." (rules: prohibition.moved-by-enemy).
	BeMovedByEnemy,
}

/// A static "can't" while its source is on the board (rules: prohibition): "I can't be chosen
/// by enemy spells and abilities unless I'm in combat", "This can't be countered.", "Units
/// can't be played here.", "Enemy units here with less Might than me don't deal combat
/// damage.", "Players can't score here until their third turn." A card's own
/// (`CardDef::prohibitions`) or granted (`Grant::prohibitions`: while Empowered, by an aura or
/// an Equipment, or given by an effect, "It can't be chosen by enemy spells and abilities this
/// turn"). With no `whose` it binds its source ("I can't …"); with one, the objects, plays or
/// players of that side, seen from the source's controller (a battlefield's: the player who
/// controls it).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prohibition {
	pub cant: Act,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub whose: Option<Side>,
	/// Only at the source's battlefield ("here").
	#[serde(default, skip_serializing_if = "is_false")]
	pub here: bool,
	/// Only units with less Might than the source ("with less Might than me").
	#[serde(default, skip_serializing_if = "is_false")]
	pub weaker: bool,
	/// Only before the player's turn of this number ("until their third turn": 3).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub before_turn: u32,
	/// Only while this holds for the source ("unless I'm in combat": `{ not: { is: in_combat,
	/// who: me } }`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub condition: Option<Condition>,
}

impl Act {
	/// Its bit in a set of acts.
	pub const fn bit(self) -> u32 {
		1 << self as u32
	}
}

impl Prohibition {
	/// "I can't …": the source itself, always.
	pub fn me(cant: Act) -> Self {
		Prohibition {
			cant,
			whose: None,
			here: false,
			weaker: false,
			before_turn: 0,
			condition: None,
		}
	}

	/// What `whose` do (or what is done to theirs) at the source's battlefield.
	pub fn here(cant: Act, whose: Side) -> Self {
		Prohibition {
			whose: Some(whose),
			here: true,
			..Prohibition::me(cant)
		}
	}

	/// The same prohibition, only while `condition` holds for its source.
	pub fn when(mut self, condition: Condition) -> Self {
		self.condition = Some(condition);
		self
	}

	/// "unless I'm in combat".
	pub fn unless_in_combat(self) -> Self {
		self.when(!Check::InCombat { who: Subject::Me })
	}
}

/// Which cost a `CostChange` changes (rules: cost.change).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostOf {
	/// Playing a card (`what`, `where`, `here`, `first`… say which).
	#[default]
	Play,
	/// Each optional cost paid as a card is played: Accelerate, Repeat, an additional cost.
	Optional,
	/// [Empower] abilities.
	Empower,
	/// A Standard Move.
	Move,
	/// The [Deflect] a spell or ability pays for what it chooses (only ignored: no amount).
	Deflect,
	/// Using an activated ability (`what`: of which kind of card; `first`: the first such
	/// ability its player uses this turn).
	Activate,
}

/// A static change to costs while its source is on the board (rules: cost.change): "Your
/// spells cost {1}[Rainbow] less, to a minimum of {1}", "Opponents' spells cost {1} more",
/// "Opponents must pay [Rainbow] for each unit beyond the first to move multiple units to my
/// battlefield", "Players ignore [Deflect] while paying for spells and abilities choosing
/// something here". A card's own (`CardDef::cost_changes`) or granted (`Grant::cost_changes`:
/// while Empowered, by an aura or an Equipment, or given by an effect). Increases are added
/// first, then reductions, in board order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostChange {
	#[serde(default, skip_serializing_if = "is_play")]
	pub of: CostOf,
	/// Whose costs, seen from the source's controller (a battlefield's: the player who controls
	/// it; nobody's while no one does): `friendly` ("your"), `enemy` ("opponents'"), `any`
	/// ("players", "each player").
	#[serde(default = "friendly_side", skip_serializing_if = "is_friendly_side")]
	pub whose: Side,
	/// `play`: the kind of card (`spell`, `unit`, `gear`, `unit_or_gear`); none: any card.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub what: Option<Chooses>,
	/// `play`: what the card must pass ("your Dragons": `{ tag: Dragon }`, "non-token").
	#[serde(default, rename = "where", skip_serializing_if = "is_no_filter")]
	pub filter: TargetFilter,
	/// "here", the source's battlefield: `play`, played there; `move`, moving there; `empower`,
	/// the abilities of units there; `deflect`, what is chosen there.
	#[serde(default, skip_serializing_if = "is_false")]
	pub here: bool,
	/// Only the source's own cost ("Ignore [Deflect] while paying this spell's cost.").
	#[serde(default, skip_serializing_if = "is_false")]
	pub me: bool,
	/// `play`: only the first such card its player plays this turn (with `here`: the first unit
	/// or gear played there).
	#[serde(default, skip_serializing_if = "is_false")]
	pub first: bool,
	/// `play`: only on the paying player's own turn ("on their turn").
	#[serde(default, skip_serializing_if = "is_false")]
	pub your_turn: bool,
	/// `play`: cards with [Reaction] ("Hidden cards have [Reaction].": a facedown card too).
	#[serde(default, skip_serializing_if = "is_false")]
	pub reaction: bool,
	/// `play`: a spell that chooses one or more units at the source's battlefield that are
	/// friendly to it.
	#[serde(default, skip_serializing_if = "is_false")]
	pub chooses_friendly_here: bool,
	/// `move`: once per unit beyond the first moved together ("for each unit beyond the first").
	#[serde(default, skip_serializing_if = "is_false")]
	pub beyond_first: bool,
	/// Only while this holds for the source ("While I'm in combat", "While I'm at a
	/// battlefield", "During showdowns here").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub condition: Option<Condition>,
	/// Energy more (positive) or less (negative).
	#[serde(default, skip_serializing_if = "is_zero_i32")]
	pub energy: i32,
	/// [Rainbow] more (positive) or less (negative).
	#[serde(default, skip_serializing_if = "is_zero_i32")]
	pub power: i32,
	/// "{1} or [Rainbow] less": the Energy part while there is Energy to take off, else the
	/// Power part.
	#[serde(default, skip_serializing_if = "is_false")]
	pub either: bool,
	/// `play` with `here`: the cards it applies to may also be played to the source's
	/// battlefield, paying it ("Any player may pay [Rainbow][Rainbow] as an additional cost to
	/// play a Dragon. If they do, they play it to this battlefield."; rules: play.opened-here).
	#[serde(default, skip_serializing_if = "is_false")]
	pub opens: bool,
	/// "to a minimum of {1}": a reduction never takes the Energy below this.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub minimum: u32,
	/// `optional`: only [Repeat] costs ("friendly [Repeat] costs cost {1} less").
	#[serde(default, skip_serializing_if = "is_false")]
	pub repeat: bool,
	/// `play`: only cards with [Flow] played from a trash ("Spells with [Flow] you play from
	/// your trash").
	#[serde(default, skip_serializing_if = "is_false")]
	pub from_trash: bool,
	/// `play`: the card has this [Repeat] cost too ("your spells have [Repeat] {2}[Chaos]";
	/// rules: keyword.repeat.given).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub gives_repeat: Option<Cost>,
	/// `play`: only cards that choose the source ("Your spells that choose me cost {1} or
	/// [Rainbow] less"; rules: cost.change.chooses-me).
	#[serde(default, skip_serializing_if = "is_false")]
	pub chooses_me: bool,
	/// `play`: only cards that choose a card with one of these tags ("This costs {2} less if you
	/// choose a Bird, Cat, Dog, or Poro."; rules: cost.change.chooses-tag).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub chooses_tags: Vec<String>,
}

pub(super) fn is_play(of: &CostOf) -> bool {
	*of == CostOf::Play
}

impl Default for CostChange {
	/// A change of the cost to play its controller's cards, of nothing yet.
	fn default() -> Self {
		CostChange {
			chooses_tags: Vec::new(),
			chooses_me: false,
			gives_repeat: None,
			from_trash: false,
			repeat: false,
			of: CostOf::Play,
			whose: Side::Friendly,
			what: None,
			filter: TargetFilter::default(),
			here: false,
			me: false,
			first: false,
			your_turn: false,
			reaction: false,
			chooses_friendly_here: false,
			beyond_first: false,
			condition: None,
			energy: 0,
			power: 0,
			either: false,
			opens: false,
			minimum: 0,
		}
	}
}

impl CostChange {
	/// A change of what `whose` pay to play cards of kind `what`.
	pub fn play(whose: Side, what: Option<Chooses>, energy: i32, power: i32) -> Self {
		CostChange {
			whose,
			what,
			energy,
			power,
			..CostChange::default()
		}
	}

	/// The same change, only while `condition` holds for its source.
	pub fn when(mut self, condition: Condition) -> Self {
		self.condition = Some(condition);
		self
	}

	/// The same change, never below `minimum` Energy.
	pub fn at_least(mut self, minimum: u32) -> Self {
		self.minimum = minimum;
		self
	}

	/// An increase (applied before every reduction).
	pub fn raises(&self) -> bool {
		self.energy > 0 || self.power > 0
	}

	/// "Ignore [Deflect] while paying …": `me` for the source's own cost, else for what is
	/// chosen at the source's battlefield, by `whose`.
	pub fn ignore_deflect(whose: Side, me: bool) -> Self {
		CostChange {
			of: CostOf::Deflect,
			whose,
			me,
			here: !me,
			..CostChange::default()
		}
	}

	/// "While I'm in combat, friendly spells cost {1}[Rainbow] less to a minimum of {1}, and
	/// enemy spells cost {1}[Rainbow] more."
	pub fn combat_spells() -> Vec<Self> {
		let in_combat = || Condition::from(Check::InCombat { who: Subject::Me });
		vec![
			CostChange::play(Side::Friendly, Some(Chooses::Spell), -1, -1)
				.at_least(1)
				.when(in_combat()),
			CostChange::play(Side::Enemy, Some(Chooses::Spell), 1, 1).when(in_combat()),
		]
	}

	/// "Opponents must pay [Rainbow] for each unit beyond the first to move multiple units to my
	/// battlefield at the same time."
	pub fn move_tax() -> Self {
		CostChange {
			of: CostOf::Move,
			whose: Side::Enemy,
			here: true,
			beyond_first: true,
			power: 1,
			..CostChange::default()
		}
	}

	/// "the first friendly non-token gear played each turn costs {1} less", "For each player,
	/// the first unit or gear they play here on their turn costs {1} less.": the first card of
	/// kind `what` (`here`: played there, on its player's turn).
	pub fn first_played(whose: Side, what: Chooses, here: bool) -> Self {
		CostChange {
			whose,
			what: Some(what),
			filter: TargetFilter {
				non_token: !here,
				..TargetFilter::default()
			},
			here,
			first: true,
			your_turn: here,
			energy: -1,
			..CostChange::default()
		}
	}

	/// "Your Dragons' Energy costs are reduced by {2}, to a minimum of {1}.": cards with `tag`.
	pub fn tagged(tag: &str, energy: i32, minimum: u32) -> Self {
		CostChange {
			filter: TargetFilter {
				tag: Tag::new(tag),
				..TargetFilter::default()
			},
			..CostChange::play(Side::Friendly, None, energy, 0).at_least(minimum)
		}
	}
}
