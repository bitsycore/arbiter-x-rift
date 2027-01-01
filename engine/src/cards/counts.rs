//! `Count`: what an amount or a check counts.

use super::*;

/// What a "for each …" counts, for the player playing the card. Object counts are shorthands
/// for a query (`Count::query`); `{ objects: … }` counts any query.
///
/// In card files a name (`gear`, `mighty_units`) or `{ objects: … }`. Written by hand (not
/// derived): a derived newtype variant becomes a YAML tag (`!objects`), which a count inside a
/// condition or an amount (internally tagged enums) cannot read back.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Count {
	/// The objects matching a query ("each other friendly gear here"), for the source.
	Objects(Query),
	/// "each card in your trash".
	CardsInTrash,
	/// "each exhausted unit you control".
	ExhaustedUnits,
	/// "each gear you control".
	Gear,
	/// "each of your [Mighty] units" (5 Might or more).
	MightyUnits,
	/// "each card you've played this turn".
	CardsPlayed,
	/// "each rune you control".
	Runes,
	/// "each friendly unit".
	Units,
	/// "each battlefield you or allies control".
	Battlefields,
	/// "each other battlefield you or allies control" (not the source).
	OtherBattlefields,
	/// "your points".
	Points,
	/// "each other exhausted unit you control" (not the source).
	OtherExhaustedUnits,
	/// "each token unit you control".
	TokenUnits,
	/// "each other gear you control" (not the source).
	OtherGear,
	/// "each card in your hand".
	CardsInHand,
	/// "each other unit in your base" (not the source).
	OtherUnitsInBase,
	/// "each other unit you control here": at the source's battlefield (none elsewhere).
	OtherUnitsHere,
	/// "[Mighty] units you control here" (5 Might or more, at the source's battlefield).
	MightyUnitsHere,
	/// The cards left in your Rune Deck ("Channel 1 rune exhausted. If you can't, …": none left).
	RunesInDeck,
	/// "if you assigned 3 or more excess damage": the combat damage you assigned beyond lethal
	/// in the combat that just ended (none outside a combat's conquest; rules: combat.excess).
	ExcessDamage,
	/// "if there are no open battlefields": battlefields with no controller and no unit.
	OpenBattlefields,
	/// "for each time I'm [Empowered]": the source's (rules: keyword.empower-thrice).
	TimesEmpowered,
	/// "each card with my name in your trash": cards of the controller's trash named as the
	/// source.
	NamedInTrash,
	/// "the highest Might among units you control" (0 with none).
	HighestMight,
	/// "you've chosen enemy units and/or gear twice this turn with spells or unit abilities":
	/// the spells and unit abilities of the player's that chose one or more enemy units or gear
	/// this turn (rules: count.chose-enemies).
	ChoseEnemies,
	/// "you've chosen an enemy unit this turn": the spells and abilities of the player's, a
	/// unit's or not, that chose one or more enemy units this turn (rules:
	/// count.chose-enemy-units).
	ChoseEnemyUnits,
	/// "If you've spent {4} or more to play a spell this turn": the most Energy the player
	/// spent to play one spell this turn (rules: count.spent).
	SpellSpent,
	/// "for each of the following tags among your units — Bird, Cat, Dog, and Poro": how many of
	/// `Count::PET_TAGS` the player's units on the board carry between them (rules:
	/// count.pet-tags).
	PetTags,
	/// "for each battlefield you've conquered this turn" (rules: count.conquered).
	Conquered,
	/// "for each point you scored from holding this turn" (rules: count.hold-points).
	HoldPoints,
	/// "If you've spent at least [A][A] this turn": the Power its controller paid this turn
	/// (rules: count.power-spent).
	PowerSpent,
	/// "If you've gained XP this turn": the XP its controller gained this turn (rules:
	/// count.xp-gained).
	XpGained,
	/// "for each Equipment attached to me" (rules: count.my-equipment).
	MyEquipment,
	/// "for each other unit you control here with my name" (rules: count.same-name).
	SameNameHere,
	/// "Pay any amount of [Rainbow] to deal that much damage": what its controller paid last for
	/// a `pay_any` this turn (rules: cost.any-amount).
	Paid,
	/// "for each card with [Hidden]": the cards the last `reveal_top` of its controller counted
	/// (rules: effect.reveal-top).
	Revealed,
	/// "equal to the burned card's Might": the printed Might of the unit its controller burned
	/// last with a `burn` that reads it (rules: burn.unit).
	BurnedMight,
	/// "{1} less for each Energy it costs": the printed Energy cost of the object the cost
	/// action of the card acted on, or of the last one this turn (rules: cost.action).
	CostEnergy,
	/// "[Order] less for each Power it costs": its printed Power cost.
	CostPower,
	/// "Reduce my cost by [Order] for each killed this way": the objects the cost action of the
	/// card acts on (rules: cost.any-number).
	CostCount,
	/// "less Might than that unit had": the Might of the unit its controller put from the board
	/// into a hand last this turn, as it left (rules: effect.returned-might).
	ReturnedMight,
	/// "Play that many Bomb tokens": the objects the effect resolving killed with `kill`
	/// (rules: effect.killed-count).
	Killed,
	/// "For each time this spell has dealt damage this turn": the times a spell with the
	/// source's card dealt damage this turn (rules: effect.spell-hits).
	SpellHits,
}

impl Count {
	/// The named counts, as card files write them.
	pub const NAMED: [(&'static str, Count); 42] = [
		("cards_in_trash", Count::CardsInTrash),
		("exhausted_units", Count::ExhaustedUnits),
		("gear", Count::Gear),
		("mighty_units", Count::MightyUnits),
		("cards_played", Count::CardsPlayed),
		("runes", Count::Runes),
		("units", Count::Units),
		("battlefields", Count::Battlefields),
		("other_battlefields", Count::OtherBattlefields),
		("points", Count::Points),
		("other_exhausted_units", Count::OtherExhaustedUnits),
		("token_units", Count::TokenUnits),
		("other_gear", Count::OtherGear),
		("cards_in_hand", Count::CardsInHand),
		("other_units_in_base", Count::OtherUnitsInBase),
		("other_units_here", Count::OtherUnitsHere),
		("mighty_units_here", Count::MightyUnitsHere),
		("runes_in_deck", Count::RunesInDeck),
		("excess_damage", Count::ExcessDamage),
		("named_in_trash", Count::NamedInTrash),
		("open_battlefields", Count::OpenBattlefields),
		("times_empowered", Count::TimesEmpowered),
		("highest_might", Count::HighestMight),
		("chose_enemies", Count::ChoseEnemies),
		("chose_enemy_units", Count::ChoseEnemyUnits),
		("spell_spent", Count::SpellSpent),
		("pet_tags", Count::PetTags),
		("conquered", Count::Conquered),
		("hold_points", Count::HoldPoints),
		("power_spent", Count::PowerSpent),
		("xp_gained", Count::XpGained),
		("my_equipment", Count::MyEquipment),
		("same_name_here", Count::SameNameHere),
		("paid", Count::Paid),
		("revealed", Count::Revealed),
		("burned_might", Count::BurnedMight),
		("cost_energy", Count::CostEnergy),
		("cost_power", Count::CostPower),
		("cost_count", Count::CostCount),
		("returned_might", Count::ReturnedMight),
		("killed", Count::Killed),
		("spell_hits", Count::SpellHits),
	];

	/// The tags `PetTags` looks for ("Bird, Cat, Dog, and Poro").
	pub const PET_TAGS: [&'static str; 4] = ["Bird", "Cat", "Dog", "Poro"];

	/// The query an object count stands for (`None`: not a count of objects on the board).
	pub fn query(&self) -> Option<Query> {
		let friendly = |what: Chooses, place: TargetPlace, other: bool| {
			Query::from(TargetKind::new(what, Side::Friendly, place, other))
		};
		let exhausted = TargetFilter {
			exhausted: Some(true),
			..TargetFilter::default()
		};
		Some(match self {
			Count::Objects(query) => query.clone(),
			Count::Units => friendly(Chooses::Unit, TargetPlace::Board, false),
			Count::ExhaustedUnits => {
				friendly(Chooses::Unit, TargetPlace::Board, false).filtered(exhausted)
			}
			Count::OtherExhaustedUnits => {
				friendly(Chooses::Unit, TargetPlace::Board, true).filtered(exhausted)
			}
			Count::MightyUnits => {
				friendly(Chooses::Unit, TargetPlace::Board, false).filtered(TargetFilter {
					min_might: Some(5),
					..TargetFilter::default()
				})
			}
			Count::TokenUnits => {
				friendly(Chooses::Unit, TargetPlace::Board, false).filtered(TargetFilter {
					token: true,
					..TargetFilter::default()
				})
			}
			Count::Gear => friendly(Chooses::Gear, TargetPlace::Board, false),
			Count::OtherGear => friendly(Chooses::Gear, TargetPlace::Board, true),
			Count::OtherUnitsInBase => friendly(Chooses::Unit, TargetPlace::Base, true),
			Count::OtherUnitsHere => friendly(Chooses::Unit, TargetPlace::Here, true),
			Count::MightyUnitsHere => {
				friendly(Chooses::Unit, TargetPlace::Here, false).filtered(TargetFilter {
					min_might: Some(5),
					..TargetFilter::default()
				})
			}
			Count::CardsInTrash
			| Count::CardsPlayed
			| Count::ChoseEnemies
			| Count::ChoseEnemyUnits
			| Count::SpellSpent
			| Count::PetTags
			| Count::Conquered
			| Count::HoldPoints
			| Count::PowerSpent
			| Count::XpGained
			| Count::MyEquipment
			| Count::SameNameHere
			| Count::Paid
			| Count::Revealed
			| Count::BurnedMight
			| Count::CostEnergy
			| Count::CostPower
			| Count::CostCount
			| Count::ReturnedMight
			| Count::Killed
			| Count::SpellHits
			| Count::Runes
			| Count::Battlefields
			| Count::OtherBattlefields
			| Count::Points
			| Count::RunesInDeck
			| Count::ExcessDamage
			| Count::OpenBattlefields
			| Count::TimesEmpowered
			| Count::NamedInTrash
			| Count::HighestMight
			| Count::CardsInHand => return None,
		})
	}

	/// It reads Might (an aura must not count it).
	pub fn reads_might(&self) -> bool {
		self.query().is_some_and(|query| {
			query.filter.min_might.is_some() || query.filter.max_might.is_some()
		})
	}
}

impl Serialize for Count {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		use serde::ser::SerializeMap;
		if let Count::Objects(query) = self {
			let mut map = serializer.serialize_map(Some(1))?;
			map.serialize_entry("objects", query)?;
			return map.end();
		}
		let name = Count::NAMED
			.iter()
			.find(|(_, count)| count == self)
			.map(|(name, _)| *name)
			.ok_or_else(|| serde::ser::Error::custom("a count without a name"))?;
		serializer.serialize_str(name)
	}
}

impl<'de> Deserialize<'de> for Count {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		#[derive(Deserialize)]
		#[serde(untagged)]
		enum Written {
			Name(String),
			Objects { objects: Query },
		}
		match Written::deserialize(deserializer)? {
			Written::Objects { objects } => Ok(Count::Objects(objects)),
			Written::Name(name) => Count::NAMED
				.iter()
				.find(|(known, _)| *known == name)
				.map(|(_, count)| count.clone())
				.ok_or_else(|| serde::de::Error::custom(format!("unknown count `{name}`"))),
		}
	}
}
