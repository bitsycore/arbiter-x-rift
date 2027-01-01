//! `Keyword`: the named abilities and the flags the rules read.

use super::*;

/// A keyword the engine implements. Cards list them as strings in this form, lower-case
/// with an optional value (`tank`, `assault:2`, `champion-tag:Mira`); this enum is the one
/// list of names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Keyword {
	/// Gear: Reaction speed; attached to a unit you control as it is played.
	QuickDraw,
	/// Attach an Equipment you control as I am played, for [A] less.
	Weaponmaster,
	/// Valued: when I attack, an enemy unit here gets that much less Might this turn.
	Disarm,
	/// May be hidden facedown at a battlefield, then played there for free.
	Hidden,
	/// Optional {1}[C] to enter ready.
	Accelerate,
	/// Valued: choosing it costs that much more Power.
	Deflect,
	/// Spells: an optional cost to run the effect again (`CardDef::repeat`).
	Repeat,
	/// Spells: may be played from the trash (`CardDef::flow`).
	Flow,
	/// Takes combat damage first.
	Tank,
	/// Takes combat damage last.
	Backline,
	/// Valued: more Might while attacking.
	Assault,
	/// Valued: more Might while defending.
	Shield,
	/// May move from battlefield to battlefield.
	Ganking,
	/// Killed at the start of its controller's Beginning Phase.
	Temporary,
	/// May be played to a battlefield where you have units, at Reaction speed.
	Ambush,
	/// Valued: its controller gains that much XP when it conquers or holds.
	Hunt,
	/// Predict as it is played.
	Vision,
	/// Spells and abilities: Action speed.
	Action,
	/// Spells and abilities: Reaction speed.
	Reaction,
	/// One copy per deck.
	Unique,
	/// Only if you played another card this turn.
	Legion,
	/// Triggers as it dies.
	Deathknell,
	/// Legends: the champion tag it shares with its champion (`champion-tag:Mira`).
	ChampionTag,
	/// Enters ready ("Your tokens enter ready").
	EntersReady,
	/// Gear played to a battlefield, killed when an opponent holds there.
	Deploy,
	/// Enters exhausted.
	EntersExhausted,
	/// "I have all [Exhaust] abilities of all friendly legends, units, and gear." (rules:
	/// ability.borrowed): the unit can use those abilities as its own.
	BorrowExhaust,
	/// "I can be played to a battlefield where there are enemy units (even if you don't have
	/// units there)." (rules: keyword.ambush).
	PlayToEnemies,
	/// "You may play me to an open battlefield." (one no player controls and no unit is at;
	/// rules: keyword.play-to-open).
	PlayToOpen,
	/// "You may play me to an occupied enemy battlefield." (one an opponent controls, with units
	/// there; rules: keyword.play-to-open).
	PlayToOccupiedEnemy,
	/// "I can be [Empowered] up to three times." (rules: keyword.empower-thrice).
	EmpowerThrice,
	/// "Any amount of your damage is enough to kill enemy units." (rules: damage.any-kills).
	AnyDamageKills,
	/// "Your [Deathknell] effects trigger an additional time." (rules: keyword.deathknell-twice).
	DeathknellTwice,
	/// "Friendly [Deathknell] effects here trigger an additional time." (rules:
	/// trigger.again-here): of the cards at its location.
	DeathknellAgainHere,
	/// "Your conquer effects for conquering here trigger an additional time." (rules:
	/// trigger.again-here).
	ConquerAgainHere,
	/// "Your hold effects for holding here trigger an additional time." (rules:
	/// trigger.again-here).
	HoldAgainHere,
	/// "You ignore [Tank] while assigning combat damage here." (rules: combat.ignore-tank).
	IgnoreTankHere,
	/// "Each Equipment attached to me gives double its base Might bonus." (rules:
	/// equipment.double).
	DoubleEquipment,
	/// "While your score is within 3 points of the Victory Score, your Gold [Add] an additional
	/// {1}." (rules: keyword.gold-adds-more): on a legend.
	GoldAddsMore,
	/// "If a combat where you are the attacker ends in a tie, recall ALL units instead." (rules:
	/// combat.tie-recalls-all).
	TieRecallsAll,
	/// "Prevent all damage that enemy spells and abilities would deal to me." (rules:
	/// damage.ward-effects).
	WardEnemyEffects,
	/// The object of its cost action is chosen before where it goes and what it chooses ("You
	/// may play me to its battlefield", "no more Energy … than the killed unit"; rules:
	/// cost.action).
	CostFirst,
	/// "You may play me to its battlefield (even if you don't have other units there)": the
	/// battlefield of the unit its cost action kills (rules: play.to-cost-place).
	PlayToCostPlace,
	/// "I can have any number of buffs." (rules: buff.many).
	ManyBuffs,
	/// "Once each turn, if you would play a token unit while I'm at a battlefield, you may play
	/// that token and an additional copy of it instead." (rules: token.double).
	DoubleTokens,
	/// "You may pay {1} to hide a card with [Hidden] instead of [Rainbow]." (a legend; rules:
	/// keyword.hidden.for-energy).
	HideForEnergy,
	/// "When you look at cards from the top of your deck (and don't draw them) and see me, you
	/// may play me for [Rainbow]." (rules: trigger.seen).
	SeenPlays,
	/// "If a spell or ability that chooses me would stun me, give me -Might, or return me to
	/// hand, give me +3 Might instead." (rules: replacement.chosen-to-might).
	Unshaken,
	/// "If you would reveal cards from a deck, look at the top card first. You may recycle it.
	/// Then reveal those cards." (rules: replacement.peek-before-reveal).
	PeekBeforeReveal,
	/// "Skip your Draw Phase." (rules: turn.skip-draw).
	SkipDraw,
	/// "You may play cards from your trash." (rules: play.from-trash-any).
	PlayFromTrash,
	/// "If a card would go to your trash from anywhere other than your Main Deck, banish it
	/// instead." (rules: replacement.trash-to-banish).
	TrashToBanish,
	/// "As this is attached to a unit, copy that unit's text to this Equipment's effect text for
	/// as long as this is attached to it." (rules: equipment.copies-text).
	CopiesText,
	/// "If this is in your deck, choose 3 different legends in addition to your starting
	/// legend." (rules: deck.extra-legends).
	ExtraLegends,
	/// "Your deck can have any number of cards named `ven-097-166`." (rules: deck.any-number).
	AnyNumber,
	/// "Friendly units may be played to open battlefields." (rules: keyword.play-to-open): while
	/// it is on the board, its controller's units have "You may play me to an open battlefield".
	UnitsPlayToOpen,
	/// "I can be played to an occupied battlefield if an enemy unit is alone there." (rules:
	/// play.to-lone-enemy).
	PlayToLoneEnemy,
	/// "Friendly units can be played to an occupied battlefield if an enemy unit is alone
	/// there." (rules: play.to-lone-enemy): its controller's units, while it is on the board.
	UnitsPlayToLoneEnemy,
	/// "Play me only to a battlefield you conquered this turn." (rules: play.only-conquered).
	OnlyToConquered,
	/// "As I'm revealed from your deck, [Add] {2}." (value: the Energy; rules:
	/// add.revealed): its owner adds it at once when a spell or ability reveals it from the
	/// Main Deck.
	RevealAdds,
	/// "If a player would score 1 point from conquering or holding during their first or
	/// second turn, they draw 1 instead." (rules: scoring.early-draw).
	EarlyScoreDraws,
	/// "If you would channel runes, channel that many runes plus 1 exhausted rune instead."
	/// (rules: channel.extra).
	ChannelExtra,
	/// Battlefields: "Spells and abilities affecting units here each deal 1 Bonus Damage."
	/// (rules: damage.bonus).
	BonusDamageHere,
	/// "Your spells and abilities deal 1 Bonus Damage." (rules: damage.bonus).
	BonusDamage,
	/// "Abilities of friendly gear deal 1 Bonus Damage." (rules: damage.bonus): a Bomb's death
	/// trigger counts, its source being that gear.
	GearBonusDamage,
	/// "Your Equipment each give [Assault]." (legends): each Equipment of its controller's
	/// attached to a unit gives it [Assault] (rules: keyword.equip).
	EquipmentGiveAssault,
	/// "I have [Assault] equal to my [Shield]" (`rad-147-167`, given this turn):
	/// while attacking, it adds its Shield to its Might as Assault too (rules: keyword.assault).
	AssaultFromShield,
	/// "If a spell or ability you control would give -Might to a unit it chooses, it gives an
	/// additional -1 Might." (rules: effect.might-more): once per such unit.
	ChosenMinusMightMore,
	/// "You may hide an additional card here." (battlefields), "While you or an ally control
	/// this battlefield, that player may hide an additional card here." (gear at a battlefield;
	/// rules: keyword.hidden).
	ExtraHide,
	/// Battlefields: one more point needed to win.
	RaiseVictoryScore,
	/// Battlefields: "Units can move here from anywhere." (rules: move.from-anywhere).
	MoveHereFromAnywhere,
	/// "Units you play to battlefields you control enter ready." (rules: play.ready-at-held).
	ReadyAtHeldBattlefields,
	/// Battlefields: "While you control this battlefield, friendly legends have "[Exhaust]: Attach
	/// an Equipment you control to a unit you control."" (rules: ability.granted-attach).
	LegendsAttach,
	/// "Friendly units played from anywhere other than a player's hand have [Accelerate]."
	/// (rules: keyword.accelerate).
	AccelerateNotFromHand,
	/// "I can be played to a battlefield you're attacking." (rules: play.to-attacked).
	PlayToAttacked,
	/// "My hold effects are also conquer effects, and vice versa." (an Equipment's attached
	/// text; rules: trigger.hold-conquer): its hold triggers fire as it conquers too, and its
	/// conquer triggers as it holds.
	HoldConquer,
}

/// A keyword that is a triggered ability of its own card: the events it fires on, the card types
/// it applies to (empty: any) and what it does with the keyword's value (instances add up).
pub struct KeywordTrigger {
	pub keyword: Keyword,
	pub on: &'static [On],
	pub types: &'static [CardType],
	pub effect: fn(u32) -> Effect,
	pub optional: bool,
	/// One trigger per instance ("[Weaponmaster]" twice), not one with the summed value.
	pub each: bool,
}

impl Keyword {
	/// The keywords that are triggered abilities, in the order they go on the chain after the
	/// card's own triggers.
	pub const TRIGGERS: [KeywordTrigger; 6] = [
		// rules: keyword.disarm. "When I attack, give an enemy unit here -X Might this turn".
		KeywordTrigger {
			keyword: Keyword::Disarm,
			on: &[On::Attack],
			types: &[],
			effect: |amount| Effect::Might {
				amount: -(amount as i32),
				target: TargetKind::ENEMY_UNIT_HERE,
				minimum: 0,
			},
			optional: false,
			each: false,
		},
		// rules: keyword.quick-draw. "When you play this, attach it to a unit you control."
		KeywordTrigger {
			keyword: Keyword::QuickDraw,
			on: &[On::Played],
			types: &[CardType::Gear],
			effect: |_| Effect::Equip {
				target: TargetKind::FRIENDLY_UNIT,
			},
			optional: false,
			each: false,
		},
		// rules: keyword.weaponmaster. "When you play me, you may equip one of your Equipment to
		// me for [A] less."
		KeywordTrigger {
			keyword: Keyword::Weaponmaster,
			on: &[On::Played],
			types: &[CardType::Unit],
			effect: |_| Effect::Weaponmaster {
				target: TargetKind::FRIENDLY_EQUIPMENT,
			},
			optional: true,
			each: true,
		},
		// rules: keyword.vision. "When this is played, Predict."
		KeywordTrigger {
			keyword: Keyword::Vision,
			on: &[On::Played],
			types: &[],
			effect: |_| Effect::Predict {
				count: Amount::Fixed(1),
			},
			optional: false,
			// Once for each [Vision] it has (rule 817.2).
			each: true,
		},
		// rules: keyword.hunt. "When I conquer or hold, my controller gains X XP."
		KeywordTrigger {
			keyword: Keyword::Hunt,
			on: &[On::Conquer, On::Hold],
			types: &[CardType::Unit],
			effect: |amount| Effect::GainXp { amount },
			optional: false,
			each: false,
		},
		// rules: keyword.temporary. "At the start of your Beginning Phase, kill this."
		KeywordTrigger {
			keyword: Keyword::Temporary,
			on: &[On::StartOfTurn],
			types: &[],
			effect: |_| Effect::KillSelf,
			optional: false,
			each: false,
		},
	];

	/// Every keyword, in declaration order.
	pub const ALL: [Keyword; 76] = [
		Keyword::QuickDraw,
		Keyword::Weaponmaster,
		Keyword::Disarm,
		Keyword::Hidden,
		Keyword::Accelerate,
		Keyword::Deflect,
		Keyword::Repeat,
		Keyword::Flow,
		Keyword::Tank,
		Keyword::Backline,
		Keyword::Assault,
		Keyword::Shield,
		Keyword::Ganking,
		Keyword::Temporary,
		Keyword::Ambush,
		Keyword::Hunt,
		Keyword::Vision,
		Keyword::Action,
		Keyword::Reaction,
		Keyword::Unique,
		Keyword::Legion,
		Keyword::Deathknell,
		Keyword::ChampionTag,
		Keyword::EntersReady,
		Keyword::Deploy,
		Keyword::EntersExhausted,
		Keyword::BorrowExhaust,
		Keyword::PlayToEnemies,
		Keyword::PlayToOpen,
		Keyword::PlayToOccupiedEnemy,
		Keyword::EmpowerThrice,
		Keyword::AnyDamageKills,
		Keyword::DeathknellTwice,
		Keyword::DeathknellAgainHere,
		Keyword::ConquerAgainHere,
		Keyword::HoldAgainHere,
		Keyword::IgnoreTankHere,
		Keyword::DoubleEquipment,
		Keyword::AnyNumber,
		Keyword::UnitsPlayToOpen,
		Keyword::GoldAddsMore,
		Keyword::TieRecallsAll,
		Keyword::WardEnemyEffects,
		Keyword::CostFirst,
		Keyword::PlayToCostPlace,
		Keyword::ManyBuffs,
		Keyword::DoubleTokens,
		Keyword::HideForEnergy,
		Keyword::SeenPlays,
		Keyword::Unshaken,
		Keyword::PeekBeforeReveal,
		Keyword::SkipDraw,
		Keyword::PlayFromTrash,
		Keyword::TrashToBanish,
		Keyword::CopiesText,
		Keyword::ExtraLegends,
		Keyword::PlayToLoneEnemy,
		Keyword::UnitsPlayToLoneEnemy,
		Keyword::OnlyToConquered,
		Keyword::RevealAdds,
		Keyword::EarlyScoreDraws,
		Keyword::ChannelExtra,
		Keyword::BonusDamageHere,
		Keyword::BonusDamage,
		Keyword::GearBonusDamage,
		Keyword::EquipmentGiveAssault,
		Keyword::AssaultFromShield,
		Keyword::ChosenMinusMightMore,
		Keyword::ExtraHide,
		Keyword::RaiseVictoryScore,
		Keyword::MoveHereFromAnywhere,
		Keyword::ReadyAtHeldBattlefields,
		Keyword::LegendsAttach,
		Keyword::AccelerateNotFromHand,
		Keyword::PlayToAttacked,
		Keyword::HoldConquer,
	];

	/// The name cards use.
	pub const fn name(self) -> &'static str {
		match self {
			Keyword::QuickDraw => "quick-draw",
			Keyword::Weaponmaster => "weaponmaster",
			Keyword::Disarm => "disarm",
			Keyword::Hidden => "hidden",
			Keyword::Accelerate => "accelerate",
			Keyword::Deflect => "deflect",
			Keyword::Repeat => "repeat",
			Keyword::Flow => "flow",
			Keyword::Tank => "tank",
			Keyword::Backline => "backline",
			Keyword::Assault => "assault",
			Keyword::Shield => "shield",
			Keyword::Ganking => "ganking",
			Keyword::Temporary => "temporary",
			Keyword::Ambush => "ambush",
			Keyword::Hunt => "hunt",
			Keyword::Vision => "vision",
			Keyword::Action => "action",
			Keyword::Reaction => "reaction",
			Keyword::Unique => "unique",
			Keyword::Legion => "legion",
			Keyword::Deathknell => "deathknell",
			Keyword::ChampionTag => "champion-tag",
			Keyword::EntersReady => "enters-ready",
			Keyword::Deploy => "deploy",
			Keyword::EntersExhausted => "enters-exhausted",
			Keyword::BorrowExhaust => "borrow-exhaust",
			Keyword::PlayToEnemies => "play-to-enemies",
			Keyword::BonusDamageHere => "bonus-damage-here",
			Keyword::PlayToOpen => "play-to-open",
			Keyword::PlayToOccupiedEnemy => "play-to-occupied-enemy",
			Keyword::EmpowerThrice => "empower-thrice",
			Keyword::AnyDamageKills => "any-damage-kills",
			Keyword::DeathknellTwice => "deathknell-twice",
			Keyword::DeathknellAgainHere => "deathknell-again-here",
			Keyword::ConquerAgainHere => "conquer-again-here",
			Keyword::HoldAgainHere => "hold-again-here",
			Keyword::IgnoreTankHere => "ignore-tank-here",
			Keyword::DoubleEquipment => "double-equipment",
			Keyword::AnyNumber => "any-number",
			Keyword::UnitsPlayToOpen => "units-play-to-open",
			Keyword::GoldAddsMore => "gold-adds-more",
			Keyword::TieRecallsAll => "tie-recalls-all",
			Keyword::WardEnemyEffects => "ward-enemy-effects",
			Keyword::CostFirst => "cost-first",
			Keyword::PlayToCostPlace => "play-to-cost-place",
			Keyword::ManyBuffs => "many-buffs",
			Keyword::DoubleTokens => "double-tokens",
			Keyword::HideForEnergy => "hide-for-energy",
			Keyword::SeenPlays => "seen-plays",
			Keyword::Unshaken => "unshaken",
			Keyword::PeekBeforeReveal => "peek-before-reveal",
			Keyword::SkipDraw => "skip-draw",
			Keyword::PlayFromTrash => "play-from-trash",
			Keyword::TrashToBanish => "trash-to-banish",
			Keyword::CopiesText => "copies-text",
			Keyword::ExtraLegends => "extra-legends",
			Keyword::PlayToLoneEnemy => "play-to-lone-enemy",
			Keyword::UnitsPlayToLoneEnemy => "units-play-to-lone-enemy",
			Keyword::OnlyToConquered => "only-to-conquered",
			Keyword::RevealAdds => "reveal-adds",
			Keyword::EarlyScoreDraws => "early-score-draws",
			Keyword::ChannelExtra => "channel-extra",
			Keyword::BonusDamage => "bonus-damage",
			Keyword::GearBonusDamage => "gear-bonus-damage",
			Keyword::EquipmentGiveAssault => "equipment-give-assault",
			Keyword::AssaultFromShield => "assault-from-shield",
			Keyword::ChosenMinusMightMore => "chosen-minus-might-more",
			Keyword::ExtraHide => "extra-hide",
			Keyword::RaiseVictoryScore => "raise-victory-score",
			Keyword::MoveHereFromAnywhere => "move-here-from-anywhere",
			Keyword::ReadyAtHeldBattlefields => "ready-at-held-battlefields",
			Keyword::LegendsAttach => "legends-attach",
			Keyword::AccelerateNotFromHand => "accelerate-not-from-hand",
			Keyword::PlayToAttacked => "play-to-attacked",
			Keyword::HoldConquer => "hold-conquer",
		}
	}

	/// The name printed on cards (`[Quick-Draw]`), for the keywords the recognizer reads.
	pub const fn printed(self) -> Option<&'static str> {
		match self {
			Keyword::QuickDraw => Some("Quick-Draw"),
			Keyword::Weaponmaster => Some("Weaponmaster"),
			Keyword::Disarm => Some("Disarm"),
			Keyword::Hidden => Some("Hidden"),
			Keyword::Accelerate => Some("Accelerate"),
			Keyword::Deflect => Some("Deflect"),
			Keyword::Tank => Some("Tank"),
			Keyword::Backline => Some("Backline"),
			Keyword::Assault => Some("Assault"),
			Keyword::Shield => Some("Shield"),
			Keyword::Ganking => Some("Ganking"),
			Keyword::Temporary => Some("Temporary"),
			Keyword::Ambush => Some("Ambush"),
			Keyword::Hunt => Some("Hunt"),
			Keyword::Vision => Some("Vision"),
			Keyword::Action => Some("Action"),
			Keyword::Reaction => Some("Reaction"),
			Keyword::Unique => Some("Unique"),
			Keyword::Legion => Some("Legion"),
			Keyword::Deathknell => Some("Deathknell"),
			Keyword::Deploy => Some("Deploy"),
			Keyword::Repeat
			| Keyword::Flow
			| Keyword::ChampionTag
			| Keyword::EntersReady
			| Keyword::EntersExhausted
			| Keyword::BorrowExhaust
			| Keyword::PlayToEnemies
			| Keyword::PlayToOpen
			| Keyword::PlayToOccupiedEnemy
			| Keyword::EmpowerThrice
			| Keyword::AnyDamageKills
			| Keyword::DeathknellTwice
			| Keyword::DeathknellAgainHere
			| Keyword::ConquerAgainHere
			| Keyword::HoldAgainHere
			| Keyword::IgnoreTankHere
			| Keyword::DoubleEquipment
			| Keyword::GoldAddsMore
			| Keyword::TieRecallsAll
			| Keyword::WardEnemyEffects
			| Keyword::CostFirst
			| Keyword::PlayToCostPlace
			| Keyword::ManyBuffs
			| Keyword::DoubleTokens
			| Keyword::HideForEnergy
			| Keyword::SeenPlays
			| Keyword::Unshaken
			| Keyword::PeekBeforeReveal
			| Keyword::SkipDraw
			| Keyword::PlayFromTrash
			| Keyword::TrashToBanish
			| Keyword::CopiesText
			| Keyword::ExtraLegends
			| Keyword::AnyNumber
			| Keyword::UnitsPlayToOpen
			| Keyword::PlayToLoneEnemy
			| Keyword::UnitsPlayToLoneEnemy
			| Keyword::OnlyToConquered
			| Keyword::RevealAdds
			| Keyword::EarlyScoreDraws
			| Keyword::ChannelExtra
			| Keyword::BonusDamageHere
			| Keyword::BonusDamage
			| Keyword::GearBonusDamage
			| Keyword::EquipmentGiveAssault
			| Keyword::AssaultFromShield
			| Keyword::ChosenMinusMightMore
			| Keyword::ExtraHide
			| Keyword::RaiseVictoryScore
			| Keyword::MoveHereFromAnywhere
			| Keyword::ReadyAtHeldBattlefields
			| Keyword::LegendsAttach
			| Keyword::AccelerateNotFromHand
			| Keyword::PlayToAttacked
			| Keyword::HoldConquer => None,
		}
	}

	/// The keyword of a card's keyword string (`assault:2` -> Assault).
	pub fn parse(keyword: &str) -> Option<Keyword> {
		let name = keyword.split(':').next().unwrap_or(keyword);
		Keyword::ALL.into_iter().find(|known| known.name() == name)
	}
}
