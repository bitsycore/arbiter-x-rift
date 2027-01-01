//! Domains, Power, costs, card types, and what a card is granted (`Grant`, `Aura`).

use super::*;

/// The six Riftbound domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
	Fury,
	Calm,
	Mind,
	Body,
	Chaos,
	Order,
}

impl Domain {
	/// The domain of that name, as rules text writes it.
	pub fn named(name: &str) -> Option<Domain> {
		Some(match name {
			"Fury" => Domain::Fury,
			"Calm" => Domain::Calm,
			"Mind" => Domain::Mind,
			"Body" => Domain::Body,
			"Chaos" => Domain::Chaos,
			"Order" => Domain::Order,
			_ => return None,
		})
	}
}

/// One Power symbol in a cost (rules 135.2.e.4-6, 163).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
	/// [A]: Power of any domain.
	Any,
	/// [C]: Power of one of the card's own domains (any domain if it has none).
	Card,
	/// Power of one specific domain.
	#[serde(untagged)]
	Domain(Domain),
}

impl Power {
	/// Can Power of `domain` pay this symbol on a card of `card_domains`?
	pub fn accepts(self, domain: Domain, card_domains: &[Domain]) -> bool {
		match self {
			Power::Any => true,
			Power::Card => card_domains.is_empty() || card_domains.contains(&domain),
			Power::Domain(wanted) => wanted == domain,
		}
	}
}

/// Characteristics a card gains while a condition holds: while Empowered
/// ("[Empowered] > I have +2 Might and Ganking"), or for the unit an Equipment is attached to
/// (its Might bonus and effect text).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Grant {
	#[serde(default, skip_serializing_if = "is_zero")]
	pub might: u32,
	/// "it has -2 Might" (rules: aura.less-might): taken off once every grant is added, never
	/// below 0.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub less: u32,
	/// "to a minimum of 1 Might": `less` never takes it below this.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub minimum: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub keywords: Vec<String>,
	/// An Equipment's "I am a Mech.": tags the unit gains (rules: tag).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub tags: Vec<String>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub triggers: Vec<Trigger>,
	/// "Units here have "Exhaust: Gain 1 XP."": activated abilities it gains (rules:
	/// ability.granted).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub activated: Vec<Activated>,
	/// "[Empowered][>] Your spells cost {1}[Rainbow] less": cost changes it gains (rules:
	/// cost.change).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub cost_changes: Vec<CostChange>,
	/// "[Empowered][>] Your spells and abilities can't be countered.": prohibitions it gains
	/// (rules: prohibition).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub prohibitions: Vec<Prohibition>,
}

impl Grant {
	/// Nothing granted.
	pub fn is_empty(&self) -> bool {
		*self == Grant::default()
	}
}

/// A static ability that gives units a `Grant` while its source is on the board ("Your Mechs
/// have [Shield]", "Other friendly units here have +1 Might", "[Level 6] I have +2 Might").
/// `enters_ready`: those units enter ready ("Your units enter ready").
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Aura {
	pub to: Query,
	#[serde(default)]
	pub grant: Grant,
	/// Only while all of these hold, for its source ("While I'm attacking or defending alone",
	/// "[Level 6]": `{ is: level, xp: 6 }`).
	/// Never one that reads Might or granted tags (an aura changes them).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub conditions: Vec<Condition>,
	/// "I have +1 Might for each friendly gear": the grant counts once per counted thing (for
	/// the source's controller). Never a count that reads Might.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub per: Option<Count>,
}

/// A resource cost: Energy and Power symbols (Repeat and Flow costs).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cost {
	#[serde(default, skip_serializing_if = "is_zero")]
	pub energy: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub power: Vec<Power>,
}

/// Card types relevant to deck construction and zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
	Unit,
	Gear,
	Spell,
	Rune,
	Battlefield,
	Legend,
}
