//! `CardDef`, its abilities and costs, and the `CardPool` of loaded cards.

use super::*;

/// Printed characteristics of a card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDef {
	pub id: CardId,
	pub name: String,
	pub card_type: CardType,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub domains: Vec<Domain>,
	#[serde(default, skip_serializing_if = "is_zero")]
	pub energy_cost: u32,
	/// Power cost: that many [C] symbols, each paid with Power of one of the card's domains
	/// (rules 131.3, 135.2.e.6.c).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub power_cost: u32,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub might: Option<u32>,
	#[serde(default, skip_serializing_if = "is_false")]
	pub champion: bool,
	#[serde(default, skip_serializing_if = "is_false")]
	pub signature: bool,
	#[serde(default, skip_serializing_if = "is_false")]
	pub unique: bool,
	/// Keywords, lower-case, with an optional value: `"tank"`, `"assault:2"`, `"reaction"`.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub keywords: Vec<String>,
	/// What a spell does on resolution (`games/riftbound/docs/CARD_FORMAT.md`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub effect: Option<Effect>,
	/// Triggered abilities ("When I attack, deal 1 to an enemy unit").
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub triggers: Vec<Trigger>,
	/// Activated abilities ("Exhaust, 1 energy: deal 1 to an enemy unit").
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub activated: Vec<Activated>,
	/// Printed rules text, shown to players only. Loaded at runtime from user-supplied card data
	/// (never compiled in); the engine never reads it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub text: Option<String>,
	/// Repeat (spells): optional additional costs, each paid on its own; each one paid runs the
	/// effect one more time, with its own mode and targets (rules: keyword.repeat). One cost
	/// for "[Repeat] {2}", several for "[Repeat] — {1} / [Rainbow] / {1}[Rainbow]".
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub repeat: Vec<Cost>,
	/// "[Repeat] — Discard 1": paying the (first) repeat is also this action, done as it is
	/// paid (rules: keyword.repeat, cost.action).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub repeat_action: Option<CostAction>,
	/// "You may pay [Calm] as an additional cost to play me": an optional additional cost in
	/// Energy and Power, chosen and paid as it is played (rules 355.1.a, 356.2.b).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub additional: Option<Cost>,
	/// "You may spend 3 XP as an additional cost to play me": the XP part of `additional`
	/// (rules: cost.xp).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub additional_xp: u32,
	/// "As an additional cost to play this, pay any amount of Power": the amount is chosen as
	/// it is played (`PlayStep::Amount`), paid with its cost and counted by `paid` (rules:
	/// cost.any-amount).
	#[serde(default, skip_serializing_if = "is_false")]
	pub any_power: bool,
	/// "If you've played a spell this turn, you may pay … as an additional cost": `additional`
	/// is offered only while this holds (rules: cost.additional-if).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub additional_if: Option<Condition>,
	/// "Friendly legends have "[Exhaust]: Give a unit +3 Might this turn."" (rules:
	/// ability.legend-gains): while this is on the board, its controller's legend has these.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub legend_abilities: Vec<Activated>,
	/// "[Show Off] a unit." (rules: keyword.show-off): as it is played, its controller may
	/// reveal such a card from their hand or pick another friendly one on the board.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub show_off: Option<ShowOff>,
	/// "As you play this, name a tag." (rules: play.name-tag): a play step names one of the tags
	/// on the loaded cards (rule 763); the permanent keeps it (`TargetFilter.named_tag`).
	#[serde(default, skip_serializing_if = "is_false")]
	pub name_tag: bool,
	/// "As you play me, choose Bird, Cat, Dog, or Poro. I gain that tag." (rules:
	/// play.gains-tag): the same play step, among these tags; the permanent has the one chosen.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub gains_tag: Vec<String>,
	/// "When you play me, name a spell." (rules: prohibition.named): the same play step names
	/// one of the spells of the loaded cards instead; the permanent keeps the name.
	#[serde(default, skip_serializing_if = "is_false")]
	pub name_spell: bool,
	/// Flow (spells): may be played from your trash for this cost instead, then banished
	/// (rules: keyword.flow).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub flow: Option<Cost>,
	/// "[Legion] You may play me from your trash for {3}[Fury].": a unit with `flow` may be
	/// played from the trash for it while this holds (rules: play.from-trash).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub flow_if: Option<Condition>,
	/// "If you've spent {4} or more to play a spell this turn, you may play me for [Mind]."
	/// (rules: cost.alternative): played from the hand for this cost instead, while
	/// `alternative_if` holds; the player is asked (`PlayStep::Alternative`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub alternative: Option<Cost>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub alternative_if: Option<Condition>,
	/// What this card gains while Empowered (rules: keyword.empowered).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub empowered: Option<Grant>,
	/// Equipment: what the unit it is attached to gains (Might bonus, effect text).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub equipment: Option<Grant>,
	/// Printed with two types, "Unit Gear": a unit that is also gear (rule 178: it has the
	/// properties of both; rules: card.unit-gear). It is played, moves and fights as a unit,
	/// and what reads gear sees it. It is not Equipment.
	#[serde(default, skip_serializing_if = "is_false")]
	pub also_gear: bool,
	/// A token's card (rule 185: not a card; generated from the effect that creates it).
	#[serde(default, skip_serializing_if = "is_false")]
	pub token: bool,
	/// Tags ("Mech", "Dragon", "Equipment"): other cards refer to them.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub tags: Vec<String>,
	/// Static abilities giving units Might, keywords or "enter ready".
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub auras: Vec<Aura>,
	/// Reductions of its own cost as it is played ("I cost {1} less for each card in your
	/// trash", "This costs {2} less if you control a Mech", "[Legion] — I cost {2} less").
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub discounts: Vec<Discount>,
	/// Changes to other costs while it is on the board ("Your spells cost {1} less",
	/// "Opponents' spells cost {1} more"), or to its own ("Ignore [Deflect] while paying this
	/// spell's cost."; rules: cost.change).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub cost_changes: Vec<CostChange>,
	/// "Can't" abilities while it is on the board, or its own as a spell ("This can't be
	/// countered."; rules: prohibition).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub prohibitions: Vec<Prohibition>,
	/// "If I would die, … instead" (rules: replacement.die).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub replacements: Vec<Replacement>,
	/// "As an additional cost to play this, kill a friendly unit." (rules: cost.action).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cost_action: Option<CostAction>,
	/// Triggers that work while the card is in its owner's trash ("When you play a card with
	/// Energy cost {7} or more, you may play me from your trash for [Order]."; rules:
	/// trigger.from-trash).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub trash_triggers: Vec<Trigger>,
	/// "If you would play a unit token to a location while I'm at a battlefield, you may play a
	/// 3 Might Mech unit token to that same location instead." (rules: token.instead).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub token_instead: Option<TokenSpec>,
	/// "As you play me, add the `unl-t01` battlefield token to the board if it's not there
	/// already. If you do, I enter there." (rules: play.adds-battlefield): that battlefield's card.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub adds_battlefield: Option<CardId>,
	/// A legend's "As an additional cost to play a spell, you may exhaust me and three
	/// friendly units to reduce the cost of that spell by {2}." (rules: cost.exhaust-units).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub spell_exhaust: Option<SpellExhaust>,
	/// Imported card whose printed text is only partly implemented (the rest does nothing).
	#[serde(default, skip_serializing_if = "is_false")]
	pub partial: bool,
}

/// An additional cost that is an instruction (rules: cost.action): "As an additional cost to
/// play this, kill a friendly unit.", "You may return a friendly gear to its owner's hand as
/// an additional cost to play me.": as the card is played, its controller chooses an object
/// for `action` (its target kind says which), done as the card is paid for. `optional`: "you
/// may" (then "if you paid the additional cost" and "If you do, I cost {2} less" read it).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CostAction {
	pub action: Effect,
	#[serde(default, skip_serializing_if = "is_false")]
	pub optional: bool,
	/// "you may kill any number of friendly units as an additional cost": one object after
	/// another until the player stops (rules: cost.any-number).
	#[serde(default, skip_serializing_if = "is_false")]
	pub any_number: bool,
}

/// What happens instead of a unit's death (rules: replacement.die): "If I would die, kill
/// `sfd-051-221` instead. Heal me, exhaust me, and recall me." (`attached`: the unit this
/// Equipment is attached to), "The next time a friendly unit would die, kill this instead."
/// (`who`: a unit seen from the source). `instead` runs at once, off the chain: "it" is the
/// unit that would have died, "me" the source. `filter` narrows `who` ("a buffed unit you
/// control"); an `instead` that is a `pay` ("you may pay [Rainbow] and exhaust me to …") applies
/// only while it can be paid, and is then paid and taken at once (rules: replacement.paid).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Replacement {
	#[serde(default, rename = "where", skip_serializing_if = "is_no_filter")]
	pub filter: TargetFilter,
	#[serde(default = "me_kind", skip_serializing_if = "is_me_kind")]
	pub who: TargetKind,
	#[serde(default, skip_serializing_if = "is_false")]
	pub attached: bool,
	pub instead: Effect,
	/// "Once each turn, if I would die, …": used at most once a turn (rules: replacement.die).
	#[serde(default, skip_serializing_if = "is_false")]
	pub once_per_turn: bool,
	/// "If another unit you control here would die, if it has less Might than me, …": only for
	/// a unit with less Might than the source (rules: replacement.weaker).
	#[serde(default, skip_serializing_if = "is_false")]
	pub weaker: bool,
	/// "… you may kill a friendly unit to …": another friendly unit dies as its cost (the one
	/// with the least Might); without one, the death is not replaced (rules: replacement.paid).
	#[serde(default, skip_serializing_if = "is_false")]
	pub kill_other: bool,
	/// "If a unit here would die …, its controller may pay …": the dying unit's controller
	/// decides and pays, not the source's (rules: replacement.optional).
	#[serde(default, skip_serializing_if = "is_false")]
	pub its_controller: bool,
}

impl Replacement {
	/// A "you may …" replacement ("you may pay …", "you may kill a friendly unit to …"): its
	/// controller is asked (rules: replacement.optional).
	pub fn optional(&self) -> bool {
		self.kill_other || matches!(self.instead, Effect::Pay { .. })
	}
}

/// An activated ability of a permanent: pay the cost, the ability goes on the chain
/// (rules: ability.activated). Like a Normal card it is used in your Main Phase in an Open state,
/// unless it has `action` or `reaction` speed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Activated {
	/// Energy to pay.
	#[serde(default)]
	pub energy: u32,
	/// Power to pay, one entry per symbol.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub power: Vec<Power>,
	/// The source must be ready and becomes exhausted.
	#[serde(default)]
	pub exhaust: bool,
	/// "Kill this" is part of the cost.
	#[serde(default, skip_serializing_if = "is_false")]
	pub kill_self: bool,
	/// "Banish this" is part of the cost, "(Use only if unattached.)": offered only while the
	/// source is attached to nothing (rules: cost.banish-self).
	#[serde(default, skip_serializing_if = "is_false")]
	pub banish_self: bool,
	/// "Spend 3 XP" is part of the cost (rules: xp).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub xp: u32,
	/// "Spend my buff:" is part of the cost: the source must be buffed and loses its buff
	/// (rules: buff.spend).
	#[serde(default, skip_serializing_if = "is_false")]
	pub spend_buff: bool,
	/// Usable once each turn ("Choose one you've not chosen this turn —": one ability per mode;
	/// rules: ability.activated).
	#[serde(default, skip_serializing_if = "is_false")]
	pub once_per_turn: bool,
	/// "Recycle 1 from your trash:" is part of the cost: this many cards of the controller's
	/// trash, chosen as it is activated, go to the bottom of their Main Deck (rules: cost.recycle).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub recycle: u32,
	/// "Recycle a unit from your trash": the cards recycled must be of this kind.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub recycle_what: Option<Chooses>,
	/// "Banish a unit or gear from your trash": the `recycle` cards are banished instead
	/// (rules: cost.banish).
	#[serde(default, skip_serializing_if = "is_false")]
	pub banish: bool,
	/// "This ability's Energy cost is reduced by the Might of the unit you choose": by its
	/// first target's Might.
	#[serde(default, skip_serializing_if = "is_false")]
	pub reduce_by_might: bool,
	/// "This ability costs {1} less for each friendly unit with [Temporary]": its Energy cost is
	/// reduced by this count (rules: cost.discount).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub reduce_per: Option<Count>,
	/// "[Empower] — Discard 1", "Discard a spell": this many cards of the controller's hand,
	/// chosen as it is activated, are discarded as it is paid (rules: cost.action).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub discard: u32,
	/// "Discard a spell": the cards discarded must be of this kind.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub discard_what: Option<Chooses>,
	/// "Exhaust a friendly unit:" is part of the cost: this many ready friendly units, chosen as
	/// it is activated, are exhausted as it is paid (rules: cost.exhaust-unit).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub exhaust_units: u32,
	/// "Exhaust a friendly [Mighty] unit": the units exhausted to pay must pass this filter.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub exhaust_what: Option<TargetFilter>,
	/// "[Empower] — Kill a friendly unit": this many other friendly units on the board, chosen
	/// as it is activated, are killed as it is paid (rules: cost.action).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub kill_units: u32,
	/// "Kill a friendly gear": the `kill_units` objects are other friendly gear instead.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub kill_what: Option<Chooses>,
	/// "Each player may use this ability once on their turn (even if they don't control this
	/// battlefield)": offered to every player, once each turn (rules: ability.any-player).
	#[serde(default, skip_serializing_if = "is_false")]
	pub any_player: bool,
	/// "Disempower me" is part of the cost: the source must be Empowered and stops being so
	/// (rules: keyword.empower).
	#[serde(default, skip_serializing_if = "is_false")]
	pub disempower: bool,
	pub effect: Effect,
	#[serde(default, skip_serializing_if = "is_false")]
	pub action: bool,
	#[serde(default, skip_serializing_if = "is_false")]
	pub reaction: bool,
	/// "Use this ability only while I'm at a battlefield": offered only while it holds, for
	/// its source (rules: ability.activated).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub condition: Option<Condition>,
}

impl Activated {
	/// An ability with no cost and no speed tag (fill in the rest).
	pub fn new(effect: Effect) -> Self {
		Activated {
			energy: 0,
			power: Vec::new(),
			exhaust: false,
			kill_self: false,
			banish_self: false,
			xp: 0,
			spend_buff: false,
			once_per_turn: false,
			recycle: 0,
			recycle_what: None,
			banish: false,
			reduce_by_might: false,
			reduce_per: None,
			discard: 0,
			discard_what: None,
			exhaust_units: 0,
			kill_units: 0,
			kill_what: None,
			any_player: false,
			exhaust_what: None,
			disempower: false,
			effect,
			action: false,
			reaction: false,
			condition: None,
		}
	}

	pub fn speed(&self) -> Speed {
		if self.reaction {
			Speed::Reaction
		} else if self.action {
			Speed::Action
		} else {
			Speed::Normal
		}
	}
}

/// What added Energy or Power may pay for (rules: add.spells-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddOnly {
	/// "Use only to play spells."
	Spells,
	/// "Use only to play gear or use gear abilities." (Power)
	Gear,
	/// "Spend this Energy only during showdowns." (rules: add.showdown-only)
	Showdowns,
	/// "Spend this Power only to play units or gear." (rules: add.units-or-gear)
	UnitsOrGear,
	/// "Spend this Energy only to play units or activated abilities of units." (rules:
	/// add.units-only)
	Units,
}

/// Timing permission granted by keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Speed {
	/// Neutral Open state on your own turn only.
	Normal,
	/// Also during showdowns (Open), on any turn.
	Action,
	/// Also in Closed states, on any turn.
	Reaction,
}

/// The most a keyword's value adds up to: "double its [Assault]" again and again would pass any
/// number.
const KEYWORD_MAX: u32 = 999;

impl CardDef {
	/// True if the card has this keyword (any value).
	pub fn has_keyword(&self, keyword: Keyword) -> bool {
		let name = keyword.name().as_bytes();
		// The name alone, or the name and a value (`assault:2`).
		self.keywords.iter().any(|written| {
			let written = written.as_bytes();
			written.starts_with(name) && matches!(written.get(name.len()), None | Some(b':'))
		})
	}

	/// Summed value of a valued keyword (`assault:2` → 2, bare `assault` → 1), 0 if absent.
	pub fn keyword_value(&self, keyword: Keyword) -> u32 {
		let name = keyword.name();
		self.keywords
			.iter()
			.filter_map(|keyword| match keyword.split_once(':') {
				Some((key, value)) if key == name => value.parse().ok(),
				None if keyword == name => Some(1),
				_ => None,
			})
			.fold(0, |sum: u32, value: u32| sum.saturating_add(value))
			.min(KEYWORD_MAX)
	}

	/// The triggers its keywords add when `on` happens to it (`Keyword::TRIGGERS`, in that
	/// order): each effect and whether it is optional.
	pub fn keyword_triggers(&self, on: On) -> Vec<(Effect, bool)> {
		let mut triggers = Vec::new();
		for trigger in &Keyword::TRIGGERS {
			let value = self.keyword_value(trigger.keyword);
			if value == 0
				|| !trigger.on.contains(&on)
				|| !(trigger.types.is_empty() || trigger.types.contains(&self.card_type))
			{
				continue;
			}
			let times = if trigger.each { value } else { 1 };
			for _ in 0..times {
				triggers.push(((trigger.effect)(value), trigger.optional));
			}
		}
		triggers
	}

	/// Cost changes it has, may gain (while Empowered, through its auras or as Equipment) or
	/// gives with an effect (rules: cost.change).
	pub fn changes_costs(&self) -> bool {
		!self.cost_changes.is_empty()
			|| self.granted_cost_changes()
			|| self.empowered.as_ref().is_some_and(|grant| !grant.cost_changes.is_empty())
			|| self.effects().into_iter().any(|effect| {
				matches!(effect, Effect::GiveKeywords { cost_changes, .. } if !cost_changes.is_empty())
			})
	}

	/// Prohibitions it has, may gain (while Empowered, through its auras or as Equipment) or
	/// gives with an effect (rules: prohibition).
	pub fn prohibits(&self) -> bool {
		let granted = |grant: &Grant| !grant.prohibitions.is_empty();
		!self.prohibitions.is_empty()
			|| self.auras.iter().any(|aura| granted(&aura.grant))
			|| self.equipment.as_ref().is_some_and(granted)
			|| self.empowered.as_ref().is_some_and(granted)
			|| self.effects().into_iter().any(|effect| {
				matches!(effect, Effect::GiveKeywords { prohibitions, .. } if !prohibitions.is_empty())
			})
	}

	/// Cost changes it grants to other objects: through its auras or as Equipment.
	pub fn granted_cost_changes(&self) -> bool {
		self.auras
			.iter()
			.any(|aura| !aura.grant.cost_changes.is_empty())
			|| self
				.equipment
				.as_ref()
				.is_some_and(|grant| !grant.cost_changes.is_empty())
	}

	/// The acts (their bits) its auras or Equipment forbid to others (rules: prohibition).
	pub fn granted_prohibitions(&self) -> u32 {
		let others = |list: &[Prohibition]| {
			list.iter()
				.filter(|prohibition| prohibition.whose.is_some())
				.fold(0, |bits, prohibition| bits | prohibition.cant.bit())
		};
		self.auras
			.iter()
			.map(|aura| others(&aura.grant.prohibitions))
			.chain(
				self.equipment
					.iter()
					.map(|grant| others(&grant.prohibitions)),
			)
			.fold(0, |bits, more| bits | more)
	}

	/// Every effect on the card: spell effect, triggers, activated abilities, grants.
	pub fn effects(&self) -> Vec<&Effect> {
		let grants = [&self.empowered, &self.equipment];
		self.effect
			.iter()
			.chain(self.triggers.iter().map(|trigger| &trigger.effect))
			.chain(self.trash_triggers.iter().map(|trigger| &trigger.effect))
			.chain(self.activated.iter().map(|ability| &ability.effect))
			.chain(
				grants
					.into_iter()
					.flatten()
					.flat_map(|grant| grant.triggers.iter().map(|trigger| &trigger.effect)),
			)
			.flat_map(Effect::parts)
			.collect()
	}

	/// The token cards its abilities create.
	pub fn tokens(&self) -> Vec<CardDef> {
		self.effects()
			.into_iter()
			.filter_map(|effect| match effect {
				Effect::Token { token, .. } => Some(token.card()),
				_ => None,
			})
			.chain(self.token_instead.as_ref().map(TokenSpec::card))
			.collect()
	}

	/// Whether it is of this type: its own, and gear for a unit printed as gear too.
	pub fn is(&self, kind: CardType) -> bool {
		self.card_type == kind || (kind == CardType::Gear && self.also_gear)
	}

	/// Gear: printed as one, or a unit printed as gear too (rules: card.unit-gear).
	pub fn is_gear(&self) -> bool {
		self.card_type == CardType::Gear || self.also_gear
	}

	/// Equipment: gear with an Equip ability or an `equipment` grant (rules: attachment).
	pub fn is_equipment(&self) -> bool {
		self.card_type == CardType::Gear
			&& (self.equipment.is_some()
				|| self
					.activated
					.iter()
					.any(|ability| matches!(ability.effect, Effect::Equip { .. })))
	}

	/// Timing permission from Action / Reaction.
	pub fn speed(&self) -> Speed {
		// rules: keyword.quick-draw. "This has [Reaction]."
		if self.has_keyword(Keyword::Reaction) || self.has_keyword(Keyword::QuickDraw) {
			Speed::Reaction
		} else if self.has_keyword(Keyword::Action) {
			Speed::Action
		} else {
			Speed::Normal
		}
	}

	/// Convenience constructor for tests and synthetic cards.
	pub fn simple(id: &str, name: &str, card_type: CardType, domains: &[Domain]) -> Self {
		CardDef {
			id: CardId::new(id),
			name: name.to_string(),
			card_type,
			also_gear: false,
			domains: domains.to_vec(),
			energy_cost: 0,
			power_cost: 0,
			might: None,
			champion: false,
			signature: false,
			unique: false,
			keywords: Vec::new(),
			effect: None,
			triggers: Vec::new(),
			activated: Vec::new(),
			text: None,
			repeat: Vec::new(),
			repeat_action: None,
			additional: None,
			additional_xp: 0,
			any_power: false,
			additional_if: None,
			legend_abilities: Vec::new(),
			show_off: None,
			name_tag: false,
			gains_tag: Vec::new(),
			name_spell: false,
			flow: None,
			flow_if: None,
			alternative: None,
			alternative_if: None,
			empowered: None,
			equipment: None,
			token: false,
			tags: Vec::new(),
			auras: Vec::new(),
			discounts: Vec::new(),
			cost_changes: Vec::new(),
			prohibitions: Vec::new(),
			replacements: Vec::new(),
			cost_action: None,
			trash_triggers: Vec::new(),
			token_instead: None,
			adds_battlefield: None,
			spell_exhaust: None,
			partial: false,
		}
	}

	/// This card with a grant applied (more Might, keywords and triggers).
	pub fn apply(&mut self, grant: &Grant) {
		if let Some(might) = &mut self.might {
			*might += grant.might;
		}
		self.keywords.extend(grant.keywords.iter().cloned());
		self.tags.extend(grant.tags.iter().cloned());
		self.triggers.extend(grant.triggers.iter().cloned());
		self.activated.extend(grant.activated.iter().cloned());
		self.cost_changes.extend(grant.cost_changes.iter().cloned());
		self.prohibitions.extend(grant.prohibitions.iter().cloned());
	}

	/// The Power symbols of this card's play cost.
	pub fn power_symbols(&self) -> Vec<Power> {
		vec![Power::Card; self.power_cost as usize]
	}

	/// Triggered abilities of this card that fire on `when`.
	pub fn triggers_on(&self, when: When) -> impl Iterator<Item = &Trigger> {
		self.triggers
			.iter()
			.filter(move |trigger| trigger.when == when)
	}
}

/// A deck players are known to bring with a legend (a list of a deck pack): what a player may
/// guess another player's hidden cards from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownList {
	/// The Main Deck, the Chosen Champion included.
	pub main: Vec<CardId>,
	pub runes: Vec<CardId>,
}

/// How often the decks of a legend play a card (a knowledge pack's usage table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedCard {
	pub card: CardId,
	/// Out of 100 decks, how many play it.
	pub share: u32,
	/// Its average copies in those decks, in tenths (27: 2.7 copies).
	pub copies: u32,
}

/// What the decks of a legend are made of, card by card: a better guess than one list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownUsage {
	/// The Main Deck, the Chosen Champion included.
	pub main: Vec<UsedCard>,
	pub runes: Vec<UsedCard>,
}

/// A short hash for card ids (FNV-1a): a card is looked up many times a decision.
#[derive(Clone, Copy)]
pub struct IdHasher(u64);

impl Default for IdHasher {
	fn default() -> Self {
		IdHasher(0xcbf2_9ce4_8422_2325)
	}
}

impl std::hash::Hasher for IdHasher {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		for byte in bytes {
			self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
		}
	}
}

/// By id, where the card is in the pool's list.
type ById = std::collections::HashMap<CardId, u32, std::hash::BuildHasherDefault<IdHasher>>;

/// By the address of a pool's own id text, where the card is: an id shared with the pool
/// (`intern`) is found without reading its text. The pool keeps every such text alive, so an
/// address names one id.
type ByAddress = std::collections::HashMap<
	usize,
	u32,
	std::hash::BuildHasherDefault<arbiter_x_kernel::QuickHasher>,
>;

fn address(id: &CardId) -> usize {
	std::sync::Arc::as_ptr(&id.0).cast::<u8>() as usize
}

/// An immutable set of card definitions, shared by all games that use it.
#[derive(Debug, Clone, Default)]
pub struct CardPool {
	/// In the order of their ids (what is listed).
	cards: BTreeMap<CardId, CardDef>,
	/// The same cards, to find one fast (`get`).
	found: ById,
	/// The same, by the address of the id's text.
	shared: ByAddress,
	/// The cards `found` and `shared` point into.
	listed: Vec<CardDef>,
	/// By legend, the known lists (`known_lists`).
	lists: BTreeMap<CardId, Vec<KnownList>>,
	/// By legend, how often its decks play each card (`known_usage`).
	usage: BTreeMap<CardId, KnownUsage>,
	/// Some card has an aura (otherwise `effective_card` skips looking for them).
	auras: bool,
	/// Some card has an aura that reaches gear on the board ("Your gear have [Deflect]").
	gear_auras: bool,
	/// Some Equipment gives a tag ("I am a Mech.").
	tag_grants: bool,
	/// Some card gives its controller's legend abilities (rules: ability.legend-gains).
	legend_abilities: bool,
	/// Some card lets its controller's units be played to more places ("Friendly units may be
	/// played to open battlefields.").
	play_places: bool,
	/// Some card changes what its controller's trash and Draw Phase do (rules:
	/// replacement.trash-to-banish, play.from-trash-any, turn.skip-draw).
	trash_rules: bool,
	/// Some Equipment copies the text of the unit it is attached to (rules:
	/// equipment.copies-text).
	text_copies: bool,
	/// Some card watches units becoming [Mighty] (otherwise `check_mighty` does nothing).
	mighty: bool,
	/// Some card watches its controller draw ("When you draw 1 or more cards").
	draws: bool,
	/// Some card changes costs (otherwise no cost looks for changes; rules: cost.change).
	cost_changes: bool,
	/// Some card grants cost changes to other objects (an aura, an Equipment).
	granted_cost_changes: bool,
	/// Some card has, gains or gives a prohibition (rules: prohibition).
	prohibitions: bool,
	/// The acts (`Act::bit`) some prohibition forbids to others than its source.
	others: u32,
	/// The same, of prohibitions granted by an aura or an Equipment.
	granted_others: u32,
	/// Some card, or a token one makes, adds Energy or Power (otherwise no payment looks for
	/// resource abilities; rules: cost.pay-with-abilities).
	adds: bool,
}

impl CardPool {
	pub fn new() -> Self {
		CardPool::default()
	}

	/// Keeps `card` under its id, in place of a card of the same id.
	fn put(&mut self, card: CardDef) {
		match self.found.get_key_value(&card.id) {
			// The id keeps the text it had: its address is known.
			Some((kept, &at)) => {
				let card = CardDef {
					id: kept.clone(),
					..card
				};
				self.listed[at as usize] = card.clone();
				self.cards.insert(card.id.clone(), card);
			}
			None => {
				let at = self.listed.len() as u32;
				self.shared.insert(address(&card.id), at);
				self.found.insert(card.id.clone(), at);
				self.listed.push(card.clone());
				self.cards.insert(card.id.clone(), card);
			}
		}
	}

	/// The pool's own copy of `id` (the same text, shared): a state made of those finds its
	/// cards by address (`get`). `id` itself when the pool has no such card.
	pub fn intern(&self, id: &CardId) -> CardId {
		self.get(id)
			.map_or_else(|| id.clone(), |card| card.id.clone())
	}

	/// Adds a card, and the tokens its abilities create.
	pub fn insert(&mut self, card: CardDef) {
		for token in card.tokens() {
			if !self.cards.contains_key(&token.id) {
				self.put(token);
			}
		}
		self.auras |= !card.auras.is_empty();
		self.legend_abilities |= !card.legend_abilities.is_empty();
		self.play_places |= card.has_keyword(Keyword::UnitsPlayToOpen)
			|| card.has_keyword(Keyword::UnitsPlayToLoneEnemy);
		self.text_copies |= card.has_keyword(Keyword::CopiesText);
		let adds = |card: &CardDef| {
			card.effects().into_iter().any(|effect| {
				effect
					.parts()
					.iter()
					.any(|part| matches!(part, Effect::Add { .. }))
			})
		};
		self.adds |= adds(&card) || card.tokens().iter().any(adds);
		self.trash_rules |= card.has_keyword(Keyword::SkipDraw)
			|| card.has_keyword(Keyword::PlayFromTrash)
			|| card.has_keyword(Keyword::TrashToBanish);
		self.tag_grants |= card
			.equipment
			.as_ref()
			.is_some_and(|grant| !grant.tags.is_empty());
		self.gear_auras |= card.auras.iter().any(|aura| {
			matches!(
				aura.to.what,
				Chooses::Gear | Chooses::UnitOrGear | Chooses::Equipment
			) && aura.to.place != TargetPlace::Hand
		});
		self.cost_changes |= card.changes_costs();
		self.granted_cost_changes |= card.granted_cost_changes();
		self.prohibitions |= card.prohibits();
		let others = |list: &[Prohibition]| {
			list.iter()
				.filter(|prohibition| prohibition.whose.is_some())
				.fold(0, |bits, prohibition| bits | prohibition.cant.bit())
		};
		let granted = card.granted_prohibitions();
		self.granted_others |= granted;
		self.others |= granted
			| others(&card.prohibitions)
			| card
				.empowered
				.as_ref()
				.map_or(0, |grant| others(&grant.prohibitions))
			| card
				.effects()
				.into_iter()
				.map(|effect| match effect {
					Effect::GiveKeywords { prohibitions, .. } => others(prohibitions),
					_ => 0,
				})
				.fold(0, |bits, more| bits | more);
		self.mighty |= card
			.triggers
			.iter()
			.any(|trigger| matches!(trigger.when.on, On::BecameMighty | On::MightReached(_)));
		self.draws |= card
			.triggers
			.iter()
			.any(|trigger| trigger.when.on == On::YouDraw);
		self.put(card);
	}

	pub fn get(&self, id: &CardId) -> Option<&CardDef> {
		let at = match self.shared.get(&address(id)) {
			Some(at) => at,
			None => self.found.get(id)?,
		};
		self.listed.get(*at as usize)
	}

	/// The names of the spells of the loaded cards, sorted ("name a spell").
	pub fn spell_names(&self) -> Vec<String> {
		let names: std::collections::BTreeSet<&String> = self
			.cards
			.values()
			.filter(|card| card.card_type == CardType::Spell)
			.map(|card| &card.name)
			.collect();
		names.into_iter().cloned().collect()
	}

	/// Every tag on the cards and tokens, sorted (what "name a tag" may name; rule 763).
	pub fn tags(&self) -> Vec<String> {
		let tags: std::collections::BTreeSet<&String> =
			self.cards.values().flat_map(|card| &card.tags).collect();
		tags.into_iter().cloned().collect()
	}

	/// True if some card has an aura.
	pub fn has_auras(&self) -> bool {
		self.auras
	}

	/// True if some card has an aura that reaches gear on the board.
	pub fn grants_tags(&self) -> bool {
		self.tag_grants
	}

	pub fn has_gear_auras(&self) -> bool {
		self.gear_auras
	}

	/// True if some card gives its controller's legend abilities.
	pub fn gives_legend_abilities(&self) -> bool {
		self.legend_abilities
	}

	/// True if some card lets its controller's units be played to more places.
	pub fn gives_play_places(&self) -> bool {
		self.play_places
	}

	/// True if some Equipment copies the text of its unit (rules: equipment.copies-text).
	pub fn copies_text(&self) -> bool {
		self.text_copies
	}

	/// True if some card changes what its controller's trash or Draw Phase do.
	pub fn changes_trash(&self) -> bool {
		self.trash_rules
	}

	/// True if some card or token adds Energy or Power (rules: cost.pay-with-abilities).
	pub fn adds_by_ability(&self) -> bool {
		self.adds
	}

	/// True if some card changes costs (rules: cost.change).
	pub fn changes_costs(&self) -> bool {
		self.cost_changes
	}

	/// True if some card has, gains or gives a prohibition (rules: prohibition).
	pub fn prohibits(&self) -> bool {
		self.prohibitions
	}

	/// True if some prohibition forbids `act` to others than its source.
	pub fn prohibits_others(&self, act: Act) -> bool {
		self.others & act.bit() != 0
	}

	/// True if some aura or Equipment grants a prohibition that forbids `act` to others.
	pub fn grants_others(&self, act: Act) -> bool {
		self.granted_others & act.bit() != 0
	}

	/// True if some card grants cost changes to other objects (an aura, an Equipment).
	pub fn grants_cost_changes(&self) -> bool {
		self.granted_cost_changes
	}

	/// True if some card watches units becoming [Mighty].
	pub fn watches_draws(&self) -> bool {
		self.draws
	}

	pub fn watches_mighty(&self) -> bool {
		self.mighty
	}

	/// Notes a deck as known for its legend (once).
	pub fn add_list(&mut self, deck: &crate::setup::DeckList) {
		let mut main = deck.main_deck.clone();
		main.push(deck.champion.clone());
		main.sort();
		let mut runes = deck.rune_deck.clone();
		runes.sort();
		let list = KnownList { main, runes };
		let lists = self.lists.entry(deck.legend.clone()).or_default();
		if !lists.contains(&list) {
			lists.push(list);
		}
	}

	/// Notes how often the decks of `legend` play each card (the last table given stays).
	pub fn add_usage(&mut self, legend: CardId, usage: KnownUsage) {
		self.usage.insert(legend, usage);
	}

	/// How often the decks of `legend` play each card, when a knowledge pack says.
	pub fn known_usage(&self, legend: &CardId) -> Option<&KnownUsage> {
		self.usage.get(legend)
	}

	/// The decks known for `legend`, in the order they were added.
	pub fn known_lists(&self, legend: &CardId) -> &[KnownList] {
		self.lists.get(legend).map_or(&[], Vec::as_slice)
	}

	/// Every card, by id (tokens are not cards, rule 185).
	pub fn iter(&self) -> impl Iterator<Item = &CardDef> {
		self.cards.values().filter(|card| !card.token)
	}

	/// What a pack holds: every card and the battlefield tokens (a unit or gear token is made
	/// again from the card that creates it; a battlefield token is a card of the catalogue that
	/// another card names, rules: play.adds-battlefield).
	pub fn packed(&self) -> impl Iterator<Item = &CardDef> {
		self.cards
			.values()
			.filter(|card| !card.token || card.card_type == CardType::Battlefield)
	}

	pub fn len(&self) -> usize {
		self.cards.len()
	}

	pub fn is_empty(&self) -> bool {
		self.cards.is_empty()
	}
}
