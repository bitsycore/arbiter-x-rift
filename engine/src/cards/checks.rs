//! `Check` and `Condition`: what a card asks of the game.

use super::*;

/// Who a condition looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
	/// The source ("I", "me").
	Me,
	/// The target chosen by an earlier instruction ("it").
	It,
}

/// One check of a condition ("If …", rule 135.2.b.5; a trigger's, rule 383.2.a.1), written
/// `{ is: … }`. Checks are joined by `not`, `all` and `any` into a `Condition`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Check {
	/// "If you played this from your hand".
	PlayedFromHand,
	/// "If you paid the additional cost", "If you do" after an optional additional cost.
	PaidAdditional,
	/// "If you showed off" (rules: keyword.show-off).
	ShowedOff,
	/// "If I died alone", "if it is the only unit you control there": no other unit of its
	/// controller at its location.
	Alone { who: Subject },
	/// "If I was [Mighty]": 5 Might or more (rules 706-711).
	Mighty { who: Subject },
	/// "If it has 3 Might or less": its Might within bounds (rules: condition.might).
	Might {
		who: Subject,
		#[serde(flatten)]
		bounds: Bounds,
	},
	/// "If I'm [Empowered]".
	Empowered { who: Subject },
	/// "if you control 3 or more gear", "if you control 4 or fewer runes", "If there is exactly
	/// one other unit you control here": a count within bounds (both bounds for "exactly").
	Count {
		count: Count,
		#[serde(flatten)]
		bounds: Bounds,
	},
	/// "if you control a Poro": a unit or gear with this tag.
	Tag { tag: String },
	/// "if your other units have total Might 5 or more".
	OtherMight { min: u32 },
	/// "if you control a facedown card at a battlefield".
	Facedown,
	/// "if you played this from face down", "if I was played from face down" (rules:
	/// keyword.hidden).
	PlayedFromFacedown,
	/// "While I'm attacking or defending": in combat (rule 740.2.c).
	InCombat { who: Subject },
	/// "While a friendly unit defends": it is a defender in the current combat.
	Defending { who: Subject },
	/// "If you've discarded a card this turn" (rules: condition.discarded).
	Discarded,
	/// "If you control fewer runes than an opponent" (rules: condition.fewer-runes).
	FewerRunes,
	/// "Then, do the following based on the discarded card's type: • Spell — …": the card its
	/// controller discarded last has this type (rules: condition.discarded).
	DiscardedType { card_type: CardType },
	/// "Use only if you've played an Equipment this turn": its controller played a card of this
	/// kind this turn (rules: condition.played-this-turn).
	PlayedThisTurn {
		what: Chooses,
		/// "a non-token unit": tokens played do not count.
		#[serde(default, skip_serializing_if = "is_false")]
		non_token: bool,
		/// "if an opponent has played …": any opponent, not the controller.
		#[serde(default, skip_serializing_if = "is_false")]
		opponent: bool,
		/// "another spell": at least this many (0: one).
		#[serde(default, skip_serializing_if = "is_zero")]
		min: u32,
	},
	/// "While I'm buffed": it has a buff (rules: buff).
	Buffed { who: Subject },
	/// "While I'm at a battlefield"; `controlled`: "a battlefield you control" (rules:
	/// condition.your-battlefield).
	AtBattlefield {
		who: Subject,
		#[serde(default, skip_serializing_if = "is_false")]
		controlled: bool,
	},
	/// "When I attack or defend one on one": in combat, the only unit of its side, against
	/// exactly one unit (rules: combat.one-on-one).
	OneOnOne { who: Subject },
	/// "If it's an Equipment": of a kind (`what`: unit, gear, equipment, spell).
	Kind { who: Subject, what: Chooses },
	/// "If it's already stunned" (rules: stun).
	Stunned { who: Subject },
	/// "if I haven't been dealt damage this turn" (negated): it was dealt damage this turn, even
	/// if that damage was removed since (rules: damage.this-turn).
	Damaged { who: Subject },
	/// "The third time I move in a turn": it moved exactly `times` times this turn, checked as
	/// its move triggers (rules: trigger.nth-move).
	/// `at_least`: that many times or more ("If I have moved twice this turn").
	Moves {
		who: Subject,
		times: u8,
		#[serde(default, skip_serializing_if = "is_false")]
		at_least: bool,
	},
	/// "if I didn't conquer this turn" (negated): it was at a battlefield its controller
	/// conquered this turn (rules: conquer.this-turn).
	Conquered { who: Subject },
	/// "While I'm at a battlefield with exactly one other unit you control" (rules: pair): it
	/// and one other unit of its controller there.
	Paired { who: Subject },
	/// "If you control a battlefield with exactly two units there" (rules: pair).
	PairedBattlefield,
	/// "Then if you revealed a Bird, Cat, Dog, or Poro": the card the last dig drew has one of
	/// these printed tags (any card if none; rules: condition.dug).
	Dug {
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		tags: Vec<String>,
	},
	/// "If it's a unit" of the top card of the Main Deck, before it is revealed (rules:
	/// effect.dig).
	TopOfDeck { what: Chooses },
	/// "While there's a stunned enemy unit here": at the source's battlefield.
	StunnedEnemyHere,
	/// "If an opponent controls a battlefield".
	OpponentControlsBattlefield,
	/// "If an opponent's score is within 3 points of the Victory Score".
	OpponentNearVictory { within: u32 },
	/// "If your score is not within 3 points of the Victory Score".
	NotNearVictory { within: u32 },
	/// "If you control no other units".
	NoOtherUnits,
	/// "If it's not your turn".
	NotYourTurn,
	/// "When you play a spell, if you spent {4} or more": the Energy spent to play the card it
	/// saw (or the source) is at least `min` (rules: count.spent).
	Spent { min: u32 },
	/// "While you control this battlefield, when you play a spell": the source is a battlefield
	/// its trigger's controller controls (rules: trigger.player-plays).
	ControlsThisBattlefield,
	/// "If you've played a unit or gear to a battlefield this turn" (rules:
	/// condition.played-to-battlefield).
	PlayedToBattlefield,
	/// "If a unit died this turn", "if a friendly unit or gear died this turn", "If an enemy
	/// unit has died this turn": deaths this turn, by whose units (and gear) they were.
	DiedThisTurn {
		#[serde(default, skip_serializing_if = "is_false")]
		friendly: bool,
		#[serde(default, skip_serializing_if = "is_false")]
		enemy: bool,
		#[serde(default, skip_serializing_if = "is_false")]
		gear: bool,
		/// "during your Beginning Phase this turn": one of yours, in that phase of your turn.
		#[serde(default, skip_serializing_if = "is_false")]
		beginning: bool,
	},
	/// "If you control another Mech": another unit or gear with that printed tag.
	AnotherTag { tag: String },
	/// "If there is a ready enemy unit here".
	ReadyEnemyHere,
	/// "If an enemy unit is alone here": exactly one enemy unit at the source's battlefield.
	EnemyAloneHere,
	/// "If you control a facedown card here".
	FacedownHere,
	/// "[Legion]": its controller has played another card this turn (rules: keyword.legion).
	Legion,
	/// "[Level N]": its controller has N XP or more (rules: keyword.level).
	Level { xp: u32 },
	/// "If this was attached to me this turn" (an Equipment's own aura; rules: attachment).
	AttachedThisTurn,
	/// "each player's first Beginning Phase": the controller's first turn (rules:
	/// trigger.each-turn).
	FirstTurn,
	/// "If it's your Beginning Phase" (rules: condition.beginning-phase).
	BeginningPhase,
	/// "When you play me or another Dragon", "the first time you play a non-token gear": the
	/// object passes a filter (rules: condition.passes).
	Passes { who: Subject, filter: TargetFilter },
	/// "If it was an enemy unit": its (last) controller is not this effect's controller (rules:
	/// condition.enemy).
	Enemy { who: Subject },
	/// "During showdowns here": a showdown is going on at the source's battlefield (rules:
	/// condition.showdown-here).
	ShowdownHere,
	/// "When I move from a battlefield": the place it left last was a battlefield (rules:
	/// condition.left-battlefield).
	LeftBattlefield { who: Subject },
	/// "When a friendly unit moves from my location": the place `who` left last is where the
	/// source is (rules: condition.left-my-place).
	LeftMyPlace { who: Subject },
	/// "Then, if there's an enemy unit alone at that battlefield": exactly one unit of an
	/// opponent's at the battlefield `who` left last (rules: condition.enemy-alone-there).
	EnemyAloneThere { who: Subject },
	/// "a unit with Might greater than each other unit on the board" (rules:
	/// condition.mightiest).
	Mightiest { who: Subject },
}

/// A condition: checks joined by `not`, `all` and `any` (the shared `Logic` of the kernel).
pub type Condition = Logic<Check>;

/// The opposite ("If I didn't die alone"): `!Check::Alone { .. }`.
impl std::ops::Not for Check {
	type Output = Condition;

	fn not(self) -> Condition {
		!Condition::from(self)
	}
}

impl Check {
	/// The count a board check stands for: the objects of a query, within bounds (`None`: a
	/// check of its own).
	pub fn as_count(&self) -> Option<(Query, Bounds)> {
		let enemy_here = Query::units(Side::Enemy, TargetPlace::Here, false);
		Some(match self {
			Check::StunnedEnemyHere => (
				enemy_here.filtered(TargetFilter {
					stunned: true,
					..TargetFilter::default()
				}),
				Bounds::at_least(1),
			),
			Check::ReadyEnemyHere => (
				enemy_here.filtered(TargetFilter {
					exhausted: Some(false),
					..TargetFilter::default()
				}),
				Bounds::at_least(1),
			),
			Check::EnemyAloneHere => (enemy_here, Bounds::exactly(1)),
			Check::NoOtherUnits => (
				Query::units(Side::Friendly, TargetPlace::Board, true),
				Bounds::at_most(0),
			),
			Check::Count { count, bounds } => (count.query()?, *bounds),
			_ => return None,
		})
	}

	/// Who it looks at, if it looks at one unit.
	pub fn subject(&self) -> Option<Subject> {
		match self {
			Check::Alone { who }
			| Check::Mighty { who }
			| Check::Might { who, .. }
			| Check::Empowered { who }
			| Check::InCombat { who }
			| Check::Defending { who }
			| Check::Buffed { who }
			| Check::OneOnOne { who }
			| Check::Kind { who, .. }
			| Check::Stunned { who }
			| Check::Damaged { who }
			| Check::Conquered { who }
			| Check::Moves { who, .. }
			| Check::Paired { who }
			| Check::Passes { who, .. }
			| Check::Enemy { who }
			| Check::LeftBattlefield { who }
			| Check::LeftMyPlace { who }
			| Check::EnemyAloneThere { who }
			| Check::Mightiest { who }
			| Check::AtBattlefield { who, .. } => Some(*who),
			_ => None,
		}
	}
}

/// `condition`, with `check` added (all must hold).
pub fn gated(condition: Option<Condition>, check: Check) -> Option<Condition> {
	Some(match condition {
		Some(condition) => condition.and(check.into()),
		None => check.into(),
	})
}

/// Whether a condition contains this check (anywhere inside it).
pub fn mentions(condition: Option<&Condition>, check: &Check) -> bool {
	condition.is_some_and(|condition| condition.atoms().contains(&check))
}

/// Builders and questions for conditions ("N or more …", who a condition looks at).
pub trait ConditionExt {
	/// "N or more …".
	fn at_least(count: Count, min: u32) -> Condition;
	/// "N or fewer …".
	fn at_most(count: Count, max: u32) -> Condition;
	/// "exactly N …".
	fn exactly(count: Count, amount: u32) -> Condition;
	/// Who it looks at, if it is about one unit (through `not`, not through `all` / `any`).
	fn subject(&self) -> Option<Subject>;
}

impl ConditionExt for Condition {
	fn at_least(count: Count, min: u32) -> Condition {
		Check::Count {
			count,
			bounds: Bounds::at_least(min),
		}
		.into()
	}

	fn at_most(count: Count, max: u32) -> Condition {
		Check::Count {
			count,
			bounds: Bounds::at_most(max),
		}
		.into()
	}

	fn exactly(count: Count, amount: u32) -> Condition {
		Check::Count {
			count,
			bounds: Bounds::exactly(amount),
		}
		.into()
	}

	fn subject(&self) -> Option<Subject> {
		match self {
			Condition::Not { not } => not.subject(),
			Condition::Is(check) => check.subject(),
			_ => None,
		}
	}
}
