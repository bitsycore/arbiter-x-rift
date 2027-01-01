//! `TargetKind`, its parts and `TargetFilter`: what an instruction chooses.

use super::*;

/// What a target may be: which objects (`what`), whose (`whose`), where (`place`, written `at`)
/// and whether the source is left out (`other`, "another"). In a pack, a name for the common
/// ones (`enemy_unit_here`, see `TargetKind::NAMED`) or the parts:
/// `{ what: unit, whose: enemy, at: here }` (`whose: any`, `at: board`, `other: false` by
/// default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetKind {
	pub what: Chooses,
	/// Whose objects may be chosen, from the chooser's point of view.
	pub whose: Side,
	pub place: TargetPlace,
	/// "another": never the ability's own source.
	pub other: bool,
}

/// The written parts of a `TargetKind`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetParts {
	what: Chooses,
	#[serde(default = "any_side", skip_serializing_if = "is_any_side")]
	whose: Side,
	#[serde(default, rename = "at", skip_serializing_if = "is_board")]
	place: TargetPlace,
	#[serde(default, skip_serializing_if = "is_false")]
	other: bool,
}

pub(super) fn is_board(place: &TargetPlace) -> bool {
	*place == TargetPlace::Board
}

/// A target as written: a name or its parts.
#[derive(Deserialize)]
#[serde(untagged)]
enum TargetRepr {
	Name(String),
	Parts(TargetParts),
}

impl Serialize for TargetKind {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		match self.name() {
			Some(name) => serializer.serialize_str(name),
			None => TargetParts {
				what: self.what,
				whose: self.whose,
				place: self.place,
				other: self.other,
			}
			.serialize(serializer),
		}
	}
}

impl<'de> Deserialize<'de> for TargetKind {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		match TargetRepr::deserialize(deserializer)? {
			TargetRepr::Name(name) => TargetKind::named(&name).ok_or_else(|| {
				serde::de::Error::custom(format!(
					"unknown target `{name}` (a name or {{ what, whose, at }})"
				))
			}),
			TargetRepr::Parts(parts) => Ok(TargetKind {
				what: parts.what,
				whose: parts.whose,
				place: parts.place,
				other: parts.other,
			}),
		}
	}
}

/// What a target kind chooses (the kind itself, kept as a name for reading).
pub type Selector = TargetKind;

/// The kind of object a target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chooses {
	Unit,
	Gear,
	UnitOrGear,
	/// Gear that is Equipment.
	Equipment,
	Spell,
	/// A spell or an ability on the chain that chooses one of the chooser's units or gear.
	SpellOrAbilityOnFriendly,
	/// The ability's own source ("me"): never chosen.
	Source,
	/// The target of an earlier instruction of the same sequence ("it"): never chosen.
	Earlier,
	/// Any card ("discard a card").
	Card,
	/// The first target the sequence chose ("Choose an equipped friendly unit. It deals … Then
	/// detach an Equipment from it."): never chosen again.
	First,
	/// A rune on the board ("ready up to 2 runes"; rules: target.rune).
	Rune,
	/// "Units, gear, and/or runes": a unit, gear or rune on the board (rules: target.rune).
	Permanent,
	/// "Something": a unit, gear, rune or legend (rules: target.rune).
	Something,
	/// "A legend, unit, or gear", "something you control" for Empower (rules:
	/// target.legend-unit-gear): the board's units and gear, and the legends.
	LegendUnitOrGear,
}

/// Where a target is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetPlace {
	/// A base or a battlefield.
	#[default]
	Board,
	/// The chooser's own base.
	Base,
	/// A battlefield, not a base.
	Battlefield,
	/// The source's battlefield ("here").
	Here,
	/// "for each enemy unit there": the battlefield of the unit the effect chose ("it"; counts
	/// only).
	There,
	/// "in combat": attacking or defending (groups and auras).
	Combat,
	/// "at a battlefield I moved to or from": the source's battlefield, or the one it just left
	/// (`GameObject.left_from`; rules: target.moved).
	Moved,
	/// "at a different location": a base or a battlefield, not where the source is.
	Elsewhere,
	/// The chain (spells; rule 355.9.a.2).
	Chain,
	/// The chooser's own trash.
	Trash,
	/// The chooser's own hand ("discard a card as an additional cost").
	Hand,
	/// "Your Equipment everywhere have [Quick-Draw].": in any zone (auras only).
	Everywhere,
	/// The card the source's dig chose and left on top of the chooser's Main Deck ("each player
	/// plays those cards"; `DigTake::Keep`, rules: effect.dig-keep).
	Chosen,
}

impl TargetKind {
	pub const fn new(what: Chooses, whose: Side, place: TargetPlace, other: bool) -> Self {
		TargetKind {
			what,
			whose,
			place,
			other,
		}
	}

	/// "a card" in the chooser's hand ("discard a card as an additional cost").
	pub const CARD_IN_HAND: TargetKind =
		TargetKind::new(Chooses::Card, Side::Friendly, TargetPlace::Hand, false);
	/// "those cards": the card the source's dig chose for the chooser (`DigTake::Keep`).
	pub const CHOSEN_CARD: TargetKind =
		TargetKind::new(Chooses::Card, Side::Friendly, TargetPlace::Chosen, false);
	pub const ANY_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Board, false);
	pub const ENEMY_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Enemy, TargetPlace::Board, false);
	pub const FRIENDLY_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Friendly, TargetPlace::Board, false);
	pub const ANY_UNIT_AT_BATTLEFIELD: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Battlefield, false);
	pub const ENEMY_UNIT_AT_BATTLEFIELD: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Enemy, TargetPlace::Battlefield, false);
	pub const FRIENDLY_UNIT_AT_BATTLEFIELD: TargetKind = TargetKind::new(
		Chooses::Unit,
		Side::Friendly,
		TargetPlace::Battlefield,
		false,
	);
	pub const ME: TargetKind =
		TargetKind::new(Chooses::Source, Side::Any, TargetPlace::Board, false);
	pub const ANY_UNIT_HERE: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Here, false);
	pub const ENEMY_UNIT_HERE: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Enemy, TargetPlace::Here, false);
	pub const FRIENDLY_UNIT_HERE: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Friendly, TargetPlace::Here, false);
	pub const FRIENDLY_EQUIPMENT: TargetKind =
		TargetKind::new(Chooses::Equipment, Side::Friendly, TargetPlace::Base, false);
	pub const OTHER_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Board, true);
	pub const OTHER_FRIENDLY_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Friendly, TargetPlace::Board, true);
	pub const ANY_GEAR: TargetKind =
		TargetKind::new(Chooses::Gear, Side::Any, TargetPlace::Board, false);
	pub const ENEMY_GEAR: TargetKind =
		TargetKind::new(Chooses::Gear, Side::Enemy, TargetPlace::Board, false);
	pub const FRIENDLY_GEAR: TargetKind =
		TargetKind::new(Chooses::Gear, Side::Friendly, TargetPlace::Board, false);
	pub const ANY_UNIT_OR_GEAR: TargetKind =
		TargetKind::new(Chooses::UnitOrGear, Side::Any, TargetPlace::Board, false);
	pub const ENEMY_UNIT_OR_GEAR: TargetKind =
		TargetKind::new(Chooses::UnitOrGear, Side::Enemy, TargetPlace::Board, false);
	pub const IT: TargetKind =
		TargetKind::new(Chooses::Earlier, Side::Any, TargetPlace::Board, false);
	/// The first target chosen by the sequence.
	pub const FIRST: TargetKind =
		TargetKind::new(Chooses::First, Side::Any, TargetPlace::Board, false);
	pub const ANY_SPELL: TargetKind =
		TargetKind::new(Chooses::Spell, Side::Any, TargetPlace::Chain, false);
	pub const ENEMY_SPELL: TargetKind =
		TargetKind::new(Chooses::Spell, Side::Enemy, TargetPlace::Chain, false);
	pub const ENEMY_SPELL_OR_ABILITY_ON_FRIENDLY: TargetKind = TargetKind::new(
		Chooses::SpellOrAbilityOnFriendly,
		Side::Enemy,
		TargetPlace::Chain,
		false,
	);
	pub const TRASH_UNIT: TargetKind =
		TargetKind::new(Chooses::Unit, Side::Friendly, TargetPlace::Trash, false);
	pub const TRASH_GEAR: TargetKind =
		TargetKind::new(Chooses::Gear, Side::Friendly, TargetPlace::Trash, false);
	pub const TRASH_SPELL: TargetKind =
		TargetKind::new(Chooses::Spell, Side::Friendly, TargetPlace::Trash, false);
	pub const TRASH_UNIT_OR_GEAR: TargetKind = TargetKind::new(
		Chooses::UnitOrGear,
		Side::Friendly,
		TargetPlace::Trash,
		false,
	);

	/// The kinds with a name, in the order packs have used them.
	pub const NAMED: [(&'static str, TargetKind); 28] = [
		("any_unit", TargetKind::ANY_UNIT),
		("enemy_unit", TargetKind::ENEMY_UNIT),
		("friendly_unit", TargetKind::FRIENDLY_UNIT),
		(
			"any_unit_at_battlefield",
			TargetKind::ANY_UNIT_AT_BATTLEFIELD,
		),
		(
			"enemy_unit_at_battlefield",
			TargetKind::ENEMY_UNIT_AT_BATTLEFIELD,
		),
		(
			"friendly_unit_at_battlefield",
			TargetKind::FRIENDLY_UNIT_AT_BATTLEFIELD,
		),
		("me", TargetKind::ME),
		("any_unit_here", TargetKind::ANY_UNIT_HERE),
		("enemy_unit_here", TargetKind::ENEMY_UNIT_HERE),
		("friendly_unit_here", TargetKind::FRIENDLY_UNIT_HERE),
		("friendly_equipment", TargetKind::FRIENDLY_EQUIPMENT),
		("other_unit", TargetKind::OTHER_UNIT),
		("other_friendly_unit", TargetKind::OTHER_FRIENDLY_UNIT),
		("any_gear", TargetKind::ANY_GEAR),
		("enemy_gear", TargetKind::ENEMY_GEAR),
		("friendly_gear", TargetKind::FRIENDLY_GEAR),
		("any_unit_or_gear", TargetKind::ANY_UNIT_OR_GEAR),
		("enemy_unit_or_gear", TargetKind::ENEMY_UNIT_OR_GEAR),
		("it", TargetKind::IT),
		("first", TargetKind::FIRST),
		("any_spell", TargetKind::ANY_SPELL),
		("enemy_spell", TargetKind::ENEMY_SPELL),
		(
			"enemy_spell_or_ability_on_friendly",
			TargetKind::ENEMY_SPELL_OR_ABILITY_ON_FRIENDLY,
		),
		("trash_unit", TargetKind::TRASH_UNIT),
		("trash_gear", TargetKind::TRASH_GEAR),
		("trash_spell", TargetKind::TRASH_SPELL),
		("trash_unit_or_gear", TargetKind::TRASH_UNIT_OR_GEAR),
		("chosen_card", TargetKind::CHOSEN_CARD),
	];

	/// Every named kind.
	pub const ALL: [TargetKind; 26] = {
		let mut all = [TargetKind::ANY_UNIT; 26];
		let mut index = 0;
		while index < 26 {
			all[index] = TargetKind::NAMED[index].1;
			index += 1;
		}
		all
	};

	/// The kind with this name (`enemy_unit_here`).
	pub fn named(name: &str) -> Option<TargetKind> {
		TargetKind::NAMED
			.iter()
			.find(|(known, _)| *known == name)
			.map(|(_, kind)| *kind)
	}

	/// Its name, if it has one.
	pub fn name(self) -> Option<&'static str> {
		TargetKind::NAMED
			.iter()
			.find(|(_, kind)| *kind == self)
			.map(|(name, _)| *name)
	}

	/// What this kind chooses (the kind itself).
	pub const fn selector(self) -> Selector {
		self
	}

	/// Chooses a card in the player's own trash.
	pub fn trash(self) -> bool {
		self.selector().place == TargetPlace::Trash
	}

	/// Never the ability's own source ("another unit").
	pub fn other(self) -> bool {
		self.selector().other
	}

	/// Chooses among gear on the board ("a gear", "a unit or gear"; not "an Equipment you
	/// control").
	pub fn gear(self) -> bool {
		let selector = self.selector();
		selector.place == TargetPlace::Board
			&& matches!(selector.what, Chooses::Gear | Chooses::UnitOrGear)
	}

	/// Chooses a spell on the chain.
	pub fn spell(self) -> bool {
		self.selector().place == TargetPlace::Chain
	}

	/// Limited to the source's battlefield ("here").
	pub fn here(self) -> bool {
		self.selector().place == TargetPlace::Here
	}
}

impl Chooses {
	/// A card of this type fits.
	pub fn fits(self, card: &CardDef) -> bool {
		match self {
			Chooses::Unit => card.card_type == CardType::Unit,
			Chooses::Gear => card.is_gear(),
			Chooses::UnitOrGear => matches!(card.card_type, CardType::Unit | CardType::Gear),
			Chooses::Equipment => card.is_equipment(),
			Chooses::Spell => card.card_type == CardType::Spell,
			Chooses::Card => true,
			Chooses::Rune => card.card_type == CardType::Rune,
			Chooses::Permanent => matches!(
				card.card_type,
				CardType::Unit | CardType::Gear | CardType::Rune
			),
			Chooses::Something => matches!(
				card.card_type,
				CardType::Unit | CardType::Gear | CardType::Rune | CardType::Legend
			),
			Chooses::LegendUnitOrGear => matches!(
				card.card_type,
				CardType::Unit | CardType::Gear | CardType::Legend
			),
			Chooses::SpellOrAbilityOnFriendly
			| Chooses::Source
			| Chooses::Earlier
			| Chooses::First => false,
		}
	}
}

/// More conditions on a chosen unit ("with 3 Might or less", "an enemy Chaos unit"). They hold
/// when the unit is chosen and again on resolution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TargetFilter {
	/// "with N Might or less".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_might: Option<u32>,
	/// "a Chaos unit": the unit has this domain.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub domain: Option<Domain>,
	/// "a spell that costs no more than {4}": its printed Energy cost.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_energy: Option<u32>,
	/// "a spell with Energy cost {4} or more": its printed Energy cost.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_energy: Option<u32>,
	/// "… and no more than [A]": its printed Power cost.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_power: Option<u32>,
	/// "a spell with Power cost [A][A] or more".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_power: Option<u32>,
	/// "damaged": the unit has damage marked.
	#[serde(default, skip_serializing_if = "is_false")]
	pub damaged: bool,
	/// "that's in combat with an enemy Fury unit or that's being chosen by an enemy Fury spell".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub threatened_by: Option<Domain>,
	/// "If there are 4 or more units there": at least this many units share its location.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_units_there: Option<u32>,
	/// "token units": only tokens.
	#[serde(default, skip_serializing_if = "is_false")]
	pub token: bool,
	/// "Champion units": only champions.
	#[serde(default, skip_serializing_if = "is_false")]
	pub champion: bool,
	/// "Units here with [Tank]": this printed keyword.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub keyword: Option<Keyword>,
	/// "[Mighty] units": at least this much Might (never in an aura: it would read itself).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_might: Option<u32>,
	/// "exhausted" (`true`) or "ready" (`false`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub exhausted: Option<bool>,
	/// "stunned".
	#[serde(default, skip_serializing_if = "is_false")]
	pub stunned: bool,
	/// "buffed": the unit has a buff (rules: buff).
	#[serde(default, skip_serializing_if = "is_false")]
	pub buffed: bool,
	/// "an equipped unit": an Equipment is attached to it (rules: attachment).
	#[serde(default, skip_serializing_if = "is_false")]
	pub equipped: bool,
	/// "a unit at a battlefield or a gear": a unit must be at a battlefield (a gear anywhere).
	#[serde(default, skip_serializing_if = "is_false")]
	pub units_at_battlefield: bool,
	/// "a non-unit card": not of this type.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub not_type: Option<CardType>,
	/// "another friendly Mech": this printed tag (rules: tag).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tag: Option<Tag>,
	/// "a non-token unit": not a token.
	#[serde(default, skip_serializing_if = "is_false")]
	pub non_token: bool,
	/// "an attacking enemy unit", "an enemy unit attacking here": an attacker in the combat.
	#[serde(default, skip_serializing_if = "is_false")]
	pub attacking: bool,
	/// "an enemy unit that moved this turn".
	#[serde(default, skip_serializing_if = "is_false")]
	pub moved: bool,
	/// "a friendly unit in a showdown": at the battlefield of the showdown.
	#[serde(default, skip_serializing_if = "is_false")]
	pub in_showdown: bool,
	/// "a unit here would die during combat": at the battlefield of a combat.
	#[serde(default, skip_serializing_if = "is_false")]
	pub in_combat: bool,
	/// "a gear with Energy cost no more than my Might": its printed Energy cost is at most the
	/// source's Might (triggers and abilities, which have a source).
	#[serde(default, skip_serializing_if = "is_false")]
	pub max_energy_my_might: bool,
	/// "a spell from your trash with Energy cost less than your points": its printed Energy
	/// cost is below the score of the source's controller (rules: filter.below-points).
	#[serde(default, skip_serializing_if = "is_false")]
	pub below_points: bool,
	/// "a unit with the named tag": it has the tag its source named as it was played
	/// (`CardDef.name_tag`; abilities, which have a source).
	#[serde(default, skip_serializing_if = "is_false")]
	pub named_tag: bool,
	/// "something that's [Empowered]".
	#[serde(default, skip_serializing_if = "is_false")]
	pub empowered: bool,
	/// "a friendly unit without [Temporary]": not this keyword.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub lacks: Option<Keyword>,
	/// "another non-Recruit unit": not this printed tag (rules: tag).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub not_tag: Option<Tag>,
	/// "an enemy unit here with less Might than me": less Might than the source (triggers and
	/// abilities, which have a source; rules: filter.less-might).
	#[serde(default, skip_serializing_if = "is_false")]
	pub less_might_than_me: bool,
	/// "a Bird, Cat, Dog, or Poro": one of `Count::PET_TAGS` (rules: tag).
	#[serde(default, skip_serializing_if = "is_false")]
	pub pet: bool,
	/// "an attached Equipment" (true), "a detached Equipment" (false).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub attached: Option<bool>,
	/// "that costs no more Energy and no more Power than the killed unit": than the object the
	/// play's cost action acts on (as the target is chosen; rules: filter.within-cost).
	#[serde(default, skip_serializing_if = "is_false")]
	pub within_cost: bool,
	/// "If you paid the additional cost, choose any … instead": the rest of the filter does not
	/// apply to a play whose additional cost was paid (rules: filter.or-paid).
	#[serde(default, skip_serializing_if = "is_false")]
	pub or_paid: bool,
}

/// A printed tag in a filter ("Mech", "Sand Soldier"), kept inline so a filter stays `Copy`; in
/// a pack, its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag {
	len: u8,
	bytes: [u8; Tag::MAX],
}

impl Tag {
	/// The longest tag name kept.
	pub const MAX: usize = 23;

	/// `None` if the name is empty or longer than `Tag::MAX` bytes.
	pub fn new(name: &str) -> Option<Tag> {
		if name.is_empty() || name.len() > Tag::MAX {
			return None;
		}
		let mut bytes = [0; Tag::MAX];
		bytes[..name.len()].copy_from_slice(name.as_bytes());
		Some(Tag {
			len: name.len() as u8,
			bytes,
		})
	}

	pub fn as_str(&self) -> &str {
		std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
	}
}

impl std::fmt::Debug for Tag {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{:?}", self.as_str())
	}
}

impl Serialize for Tag {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.serialize_str(self.as_str())
	}
}

impl<'de> Deserialize<'de> for Tag {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let name = String::deserialize(deserializer)?;
		Tag::new(&name).ok_or_else(|| {
			serde::de::Error::custom(format!("tag `{name}`: 1 to {} bytes", Tag::MAX))
		})
	}
}

impl TargetFilter {
	/// No condition at all (the default, usable in constants).
	pub const NONE: TargetFilter = TargetFilter {
		within_cost: false,
		or_paid: false,
		attached: None,
		max_might: None,
		domain: None,
		max_energy: None,
		min_energy: None,
		max_power: None,
		min_power: None,
		damaged: false,
		threatened_by: None,
		min_units_there: None,
		token: false,
		champion: false,
		keyword: None,
		min_might: None,
		exhausted: None,
		stunned: false,
		buffed: false,
		equipped: false,
		units_at_battlefield: false,
		not_type: None,
		tag: None,
		non_token: false,
		attacking: false,
		moved: false,
		in_showdown: false,
		in_combat: false,
		max_energy_my_might: false,
		below_points: false,
		named_tag: false,
		empowered: false,
		lacks: None,
		not_tag: None,
		less_might_than_me: false,
		pet: false,
	};
}
