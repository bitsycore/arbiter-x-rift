//! The parameters of effects: amounts, places, costs of a play by effect, tokens, target slots.

use super::*;

/// One case of `Effect::RevealRune`: the effect for a rune of this domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RuneCase {
	pub domain: Domain,
	pub effect: Effect,
}

/// What a dig does with the card taken (`Effect::Dig`): put it into the hand ("draw it") or
/// play it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DigTake {
	#[default]
	Hand,
	/// "You may banish one, then play it." (errata; rules: effect.dig): the card is banished,
	/// then played from there.
	Play,
	/// "You may play it, ignoring its Energy cost." (rules: effect.dig-banish).
	PlayIgnoringEnergy,
	/// From a revealed hand: its owner recycles it.
	Recycle,
	/// From a revealed hand: its owner discards it.
	Discard,
	/// From a revealed hand: banished, and back in its owner's hand when they next hold ("When
	/// they hold, return it to their hand"; rules: effect.banish-until-hold).
	BanishUntilHold,
	/// "Banish the top card of your Main Deck. Until your next Ending Phase, you may play that
	/// card." (rules: play.permit): banished, and its player may play it (paying its costs)
	/// until their next Ending Phase begins.
	Permit,
	/// "Each player looks at the top 5 cards of their Main Deck, banishes one of them, then
	/// recycles the rest." (errata): the card is banished, marked as chosen by the source
	/// (`GameObject.chosen_by`) for a later instruction ("each player plays those cards",
	/// `TargetKind::CHOSEN_CARD`); it loses the mark if it moves (rules: effect.dig-keep).
	Keep,
	/// "You may banish a unit from among them … and play it, ignoring its cost." (rules:
	/// effect.dig): banished, then played for nothing.
	PlayFree,
	/// From a revealed hand: "They play that unit to that battlefield, ignoring any and all
	/// costs." (rules: effect.owner-plays): its owner plays it for nothing, at the battlefield
	/// the effect chose.
	OwnerPlays,
	/// "Put those you don't back in any order", the cards a Predict kept (rules:
	/// keyword.predict-order): the card chosen goes on top of the others still to place. Asked
	/// by the engine, never written on a card.
	Top,
}

impl DigTake {
	pub fn is_hand(&self) -> bool {
		*self == DigTake::Hand
	}
}

/// Where the cards a dig doesn't take go: the bottom of the Main Deck ("Recycle the rest") or
/// the trash ("Put the rest into your trash").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DigRest {
	#[default]
	Recycle,
	Trash,
	/// "Reveal the top card … If it's a spell, draw it.": the rest stay where they are.
	Top,
	/// "Banish the top card of your Main Deck. You may play it": the rest are banished
	/// (rules: effect.dig-banish).
	Banish,
	/// "Draw any you did not play this way.": the rest are drawn (rules: effect.dig).
	Hand,
}

impl DigRest {
	pub fn is_recycle(&self) -> bool {
		*self == DigRest::Recycle
	}
}

/// The cost of a card played by an effect (`Effect::Play`): its own, none ("ignoring its
/// cost"), or its Power only ("ignoring its Energy cost"). Written as one word: `pay`,
/// `ignore`, `ignore_energy`, or a Power symbol (`calm`, `any`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "PlayCostRepr", into = "PlayCostRepr")]
pub enum PlayCost {
	#[default]
	Pay,
	Ignore,
	IgnoreEnergy,
	/// "Play me from your trash for [Order]": this Power instead of its cost.
	Power(Power),
	/// "You may play this from your trash for {1}[Fury][Fury]. Banish this.": `energy` and
	/// `symbols` times `power` instead of its cost; a spell played so from the trash is
	/// banished as it resolves.
	For {
		energy: u32,
		power: Power,
		symbols: u32,
	},
}

/// How a `PlayCost` is written: a plain word, so it reads inside an internally tagged effect.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum PlayCostRepr {
	Rule(PlayCostRule),
	Power(Power),
	For {
		energy: u32,
		power: Power,
		symbols: u32,
	},
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PlayCostRule {
	Pay,
	Ignore,
	IgnoreEnergy,
}

impl From<PlayCostRepr> for PlayCost {
	fn from(repr: PlayCostRepr) -> Self {
		match repr {
			PlayCostRepr::Rule(PlayCostRule::Pay) => PlayCost::Pay,
			PlayCostRepr::Rule(PlayCostRule::Ignore) => PlayCost::Ignore,
			PlayCostRepr::Rule(PlayCostRule::IgnoreEnergy) => PlayCost::IgnoreEnergy,
			PlayCostRepr::Power(power) => PlayCost::Power(power),
			PlayCostRepr::For {
				energy,
				power,
				symbols,
			} => PlayCost::For {
				energy,
				power,
				symbols,
			},
		}
	}
}

impl From<PlayCost> for PlayCostRepr {
	fn from(cost: PlayCost) -> Self {
		match cost {
			PlayCost::Pay => PlayCostRepr::Rule(PlayCostRule::Pay),
			PlayCost::Ignore => PlayCostRepr::Rule(PlayCostRule::Ignore),
			PlayCost::IgnoreEnergy => PlayCostRepr::Rule(PlayCostRule::IgnoreEnergy),
			PlayCost::Power(power) => PlayCostRepr::Power(power),
			PlayCost::For {
				energy,
				power,
				symbols,
			} => PlayCostRepr::For {
				energy,
				power,
				symbols,
			},
		}
	}
}

impl PlayCost {
	pub fn is_pay(&self) -> bool {
		*self == PlayCost::Pay
	}
}

/// "Exhaust me and three friendly units to reduce the cost of that spell by {2}" (a legend;
/// rules: cost.exhaust-units): `units` ready friendly units, `reduce` Energy less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpellExhaust {
	pub units: u32,
	pub reduce: u32,
}

/// What a card can show off (`CardDef::show_off`; rules: keyword.show-off): a card that is
/// `what` (any card if none) and passes `filter`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShowOff {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub what: Option<Chooses>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub filter: Option<TargetFilter>,
}

/// A number read from the card shown off (`Amount::Shown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShownValue {
	/// "that unit's Might".
	Might,
	/// "its Power cost".
	Power,
	/// "its Energy cost".
	Energy,
}

/// A number an effect uses: written (`3`), the Might of a unit as it resolves (`{ might_of:
/// me }`), or a count as it resolves (`gear`, `{ objects: … }`, see `Count`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Amount {
	Fixed(u32),
	/// "Deal 2 … 1 Bonus Damage for each card with this name in your trash": a number plus a
	/// count (`{ plus: 2, count: named_in_trash }`).
	Plus {
		plus: u32,
		count: Count,
	},
	/// "Deal 2 to it for each Equipment attached to me": one amount, so many times a count
	/// (`{ each: 2, count: my_equipment }`; rule 418.8: one instance of damage).
	Each {
		each: u32,
		count: Count,
	},
	MightOf {
		might_of: TargetKind,
	},
	/// "equal to its Power cost", "equal to that unit's Might": of the card shown off
	/// (`{ shown: power }`).
	Shown {
		shown: ShownValue,
	},
	Count(Count),
	/// "Discard 1. Deal its Energy cost as damage …": the printed Energy cost of the card the
	/// controller discarded last in this effect (`{ discarded: energy }`; rules: discard).
	Discarded {
		discarded: ShownValue,
	},
	/// "the Might of the unit you recycled": the unit the controller recycled last in this
	/// effect, as it last was on the board (`{ recycled: might }`; rules: effect.recycle).
	Recycled {
		recycled: ShownValue,
	},
	/// "equal to the damage marked on it": the damage on a unit as it resolves (`{ damage_on:
	/// it }`; rules: damage.marked).
	DamageOn {
		damage_on: TargetKind,
	},
	/// "equal to that card's Energy cost": the printed Energy cost of a card (`{ energy_cost:
	/// it }`, the card played).
	EnergyCost {
		energy_cost: TargetKind,
	},
	/// "equal to its [Shield]": the value of a keyword on a unit as it resolves, this turn's
	/// grants included (`{ keyword_of: first, keyword: shield }`; rules: keyword.value).
	KeywordOf {
		keyword_of: TargetKind,
		keyword: Keyword,
	},
}

impl Amount {
	/// The number, if it is written.
	pub fn fixed(&self) -> Option<u32> {
		match self {
			Amount::Fixed(amount) => Some(*amount),
			_ => None,
		}
	}
}

impl From<u32> for Amount {
	fn from(amount: u32) -> Self {
		Amount::Fixed(amount)
	}
}

/// One target an effect chooses as it is played: the first or the second (`Choice::Play`'s
/// `target` and `target2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetSlot {
	pub kind: TargetKind,
	pub filter: Option<TargetFilter>,
	/// "up to one", "you may": it may be left out.
	pub optional: bool,
	/// How the second target goes with the first.
	pub pairing: Pairing,
	/// A later one of an "up to N" group: left out, with the rest, once one before it is.
	pub group: bool,
	/// "[Level 6] — Stun an enemy unit.": chosen only with that much XP as it is played (0:
	/// always; rules: keyword.level).
	pub level: u32,
	/// The place a `move` brings the unit to ("here", "to base"): one that is not there yet
	/// (rule 355.4.a).
	pub arrives: Option<MoveTo>,
}

/// How a second target goes with the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pairing {
	/// A different object ("a friendly unit and an enemy unit").
	Distinct,
	/// A different unit at the first one's battlefield ("two units at the same battlefield").
	SameBattlefield,
	/// A different unit at the first one's location, a base too ("up to three units at the same
	/// location").
	SameLocation,
	/// Any, the first one included ("Do this 2 times: Deal 3 to a unit").
	MaySame,
	/// A different unit at another location than the first one ("another unit you control at a
	/// different location").
	OtherLocation,
	/// A different one with the first one's controller ("a unit and an Equipment with the same
	/// controller"; rules: attachment.attach-or-detach).
	SameController,
	/// A spell or ability on the chain that chooses the first target and no other unit of its
	/// controller's ("Counter an enemy spell or ability that chooses it and no other friendly
	/// unit"; rules: counter.chooses-only).
	ChoosesFirst,
	/// A different unit at a location none of the earlier ones is at ("up to one enemy unit at
	/// each location"; rules: target.each-location).
	EachLocation,
	/// A different unit with less Might than the first one ("an enemy unit with less Might than
	/// it"; rules: target.less-might).
	LessMight,
	/// A different unit at the first one's battlefield, the Might of all the chosen ones at
	/// most this ("any number of units at a battlefield with total Might 4 or less"; rules:
	/// target.total-might). The first one is held to it too.
	TotalMight(u32),
}

pub(super) fn one_amount() -> Amount {
	Amount::Fixed(1)
}

pub(super) fn is_one_amount(amount: &Amount) -> bool {
	*amount == Amount::Fixed(1)
}

/// The zone `put` sends a card to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutTo {
	/// Its owner's hand.
	Hand,
	/// Its controller's base (recall).
	Base,
	/// Its owner's trash.
	Trash,
	/// Its owner's banishment.
	Banishment,
	/// Its owner's banishment, marked as banished by the source, which may play it later ("When
	/// you play this, banish a unit here. When you hold here, kill this to play the banished
	/// card": `chosen_card`; rules: effect.banish-kept).
	BanishmentKept,
	/// The top of its owner's Main Deck.
	DeckTop,
	/// The bottom of its owner's Main Deck (recycle).
	DeckBottom,
	/// "Its owner places it on the top or bottom of their Main Deck.": on top, then its owner
	/// recycles it or keeps it there (`Decision::Predict`; rules: zone.put-top-or-bottom).
	DeckTopOrBottom,
	/// "to your Champion Zone" (rules: effect.return-champion).
	ChampionZone,
}

/// Where a `move` sends its unit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveTo {
	/// Chosen as the spell is played: any location other than the unit's own (rule 355.4.a).
	#[default]
	Chosen,
	/// "to its base".
	Base,
	/// "to here", "to this battlefield": the source's battlefield.
	Here,
	/// "When you stun an enemy unit at a battlefield, you may move me to that battlefield": the
	/// battlefield of the object the trigger is about ("it").
	There,
	/// "Move that unit to that battlefield" after "Choose a battlefield you control": chosen,
	/// among the battlefields its controller controls.
	YourBattlefield,
	/// "Move an enemy unit to a battlefield where you have units": chosen, among those.
	WithYourUnits,
	/// "Move it to an open battlefield": chosen among the battlefields no player controls and
	/// no unit is at.
	Open,
	/// "Move a friendly gear with [Deploy] to a battlefield": chosen, not a base.
	Battlefield,
	/// "I may be moved with it": the location of the object the trigger is about, a base too
	/// (rules: move.with-it).
	WithIt,
	/// "Move a different unit you control to the location of the unit you exhausted to pay for
	/// this ability": where that unit is as it resolves (rules: cost.exhaust-unit).
	Paid,
	/// "Move a friendly unit to or from your base": chosen; a unit at its base goes to a
	/// battlefield, a unit at a battlefield goes to its base.
	ToOrFromBase,
	/// "Move a friendly unit to an occupied enemy battlefield": chosen, among the battlefields
	/// an opponent controls (rules: battlefield.enemy).
	Enemy,
	/// "Move an enemy unit to a location where there's a unit with the same controller":
	/// chosen, among the locations where its controller has another unit.
	WithAllies,
	/// "to that enemy unit's battlefield": where the first target chosen is (rules:
	/// move.first-target).
	First,
	/// "to an occupied enemy battlefield if my Might is greater than the total Might of enemy
	/// units there" (rules: move.outmatched).
	Outmatched,
}

/// When an instruction that waits triggers (rules: effect.later).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Moment {
	/// "at the start of your next Main Phase".
	MainPhase,
	/// "the next time you play a unit this turn": "it" is the card played.
	YouPlay,
	/// "When any unit takes damage this turn": every time, whoever's unit and whoever deals it,
	/// until the turn ends; "it" is the unit (rules: effect.later).
	UnitDamaged,
	/// "When it dies this turn": once, if the unit the instruction chose dies before the turn
	/// ends (rules: effect.later).
	ItDies,
	/// "When it wins a combat this turn": once, if the unit the instruction chose wins a combat
	/// before the turn ends (rules: effect.later, trigger.win-combat).
	ItWinsCombat,
	/// "the next time it takes damage this turn" (rules: effect.later).
	ItDamaged,
}

impl MoveTo {
	pub(super) fn is_chosen(&self) -> bool {
		*self == MoveTo::Chosen
	}
}

/// A token's printed characteristics (rule 187): "a 1 Might Recruit unit token", "a Gold gear
/// token". Tokens have no cost and no domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TokenSpec {
	pub name: String,
	pub card_type: CardType,
	#[serde(default, skip_serializing_if = "is_zero")]
	pub might: u32,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub keywords: Vec<String>,
	/// Its triggered abilities (Shadow Clone: "When I attack, you may banish a unit from your
	/// trash. If you do, give me [Assault 4] this turn."; rule 187).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub triggers: Vec<Trigger>,
}

impl TokenSpec {
	/// "a Bomb gear token" (It has [Deploy]. When it dies, deal 2 to an enemy there and kill
	/// your other Bombs there.)
	pub fn bomb() -> TokenSpec {
		TokenSpec {
			name: "Bomb".into(),
			card_type: CardType::Gear,
			might: 0,
			keywords: vec![Keyword::Deploy.name().into()],
			triggers: vec![Trigger {
				when: When::DIES,
				effect: Effect::Then {
					steps: vec![
						Effect::Deal {
							amount: Amount::Fixed(2),
							target: TargetKind::ENEMY_UNIT_HERE,
						},
						Effect::Each {
							group: Query::from(TargetKind::new(
								Chooses::Gear,
								Side::Friendly,
								TargetPlace::Here,
								true,
							))
							.filtered(TargetFilter {
								tag: Tag::new("Bomb"),
								..TargetFilter::NONE
							}),
							effect: Box::new(Effect::Kill {
								target: TargetKind::ANY_UNIT_OR_GEAR,
							}),
							weaker_than: None,
						},
					],
				},
				optional: false,
				condition: None,
				once_per_turn: false,
			}],
		}
	}

	/// The id of its generated card: `token:recruit:1`, `token:bird:1:deflect`.
	pub fn card_id(&self) -> CardId {
		let mut id = format!(
			"token:{}:{}",
			self.name.to_lowercase().replace(' ', "-"),
			self.might
		);
		for keyword in &self.keywords {
			id.push(':');
			id.push_str(keyword);
		}
		CardId::new(id)
	}

	/// The card a token of this kind is (rule 187; Gold: "[Reaction] Kill this, Exhaust: Add
	/// [A]").
	pub fn card(&self) -> CardDef {
		let mut card = CardDef::simple(&self.card_id().0, &self.name, self.card_type, &[]);
		card.token = true;
		card.keywords = self.keywords.clone();
		card.triggers = self.triggers.clone();
		// rule 187: the tags of the usual tokens.
		let tag = match self.name.as_str() {
			"Recruit" => Some("Recruit"),
			"Sprite" => Some("Fae"),
			"Sand Soldier" => Some("Shurima"),
			"Mech" => Some("Mech"),
			"Bird" => Some("Bird"),
			"Tentacle" => Some("Bilgewater"),
			_ => None,
		};
		card.tags.extend(tag.map(String::from));
		if !card.tags.contains(&self.name) {
			card.tags.push(self.name.clone());
		}
		if self.card_type == CardType::Unit {
			card.might = Some(self.might);
		}
		if self.card_type == CardType::Gear && self.name == "Gold" {
			card.activated = vec![Activated {
				exhaust: true,
				kill_self: true,
				reaction: true,
				..Activated::new(Effect::Add {
					energy: 0,
					power: vec![Power::Any],
					only: None,
				})
			}];
		}
		card.text = Some(match card.activated.is_empty() {
			true => format!("{} token", self.name),
			false => format!(
				"{} token. Reaction: kill this, exhaust: add any power.",
				self.name
			),
		});
		card
	}
}
