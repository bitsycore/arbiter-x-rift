//! What the engine offers a card pack: the names of its keywords, effects and triggers
//! (`Blocks`), and the check that a pack asks for nothing else.

use super::*;

/// Keywords the engine implements (lower case, as in `CardDef::keywords`, before any `:value`).
pub const KEYWORDS: [&str; Keyword::ALL.len()] = {
	let mut names = [""; Keyword::ALL.len()];
	let mut index = 0;
	while index < names.len() {
		names[index] = Keyword::ALL[index].name();
		index += 1;
	}
	names
};

/// The effects and their block names: one line per `Effect` variant gives [`effect_name`]
/// (which fails to compile until a new variant has its line) and [`EFFECT_NAMES`].
macro_rules! effect_names {
	($($variant:ident => $name:literal,)*) => {
		/// The block name of an effect (its `do:` value in card files).
		pub fn effect_name(effect: &Effect) -> &'static str {
			match effect {
				$(Effect::$variant { .. } => $name,)*
			}
		}

		/// Every effect block this engine implements.
		pub const EFFECT_NAMES: &[&str] = &[$($name,)*];
	};
}

effect_names! {
	Deal => "deal",
	Draw => "draw",
	Stun => "stun",
	Might => "might",
	DoubleMight => "double_might",
	KillSelf => "kill_self",
	BanishSelf => "banish_self",
	GainXp => "gain_xp",
	Predict => "predict",
	Choose => "choose",
	Score => "score",
	ExtraTurn => "extra_turn",
	WinGame => "win_game",
	UnitsEnterReady => "units_enter_ready",
	FreeHides => "free_hides",
	ReturnChampion => "return_champion",
	ConquerEffects => "conquer_effects",
	CantPlay => "cant_play",
	Burn => "burn",
	Kill => "kill",
	Disempower => "disempower",
	BaseMight => "base_might",
	Prevent => "prevent",
	Heal => "heal",
	TakeControl => "take_control",
	ReturnControl => "return_control",
	Exhaust => "exhaust",
	InsteadOfDying => "instead_of_dying",
	Ready => "ready",
	UnitGear => "unit_gear",
	Empower => "empower",
	Equip => "equip",
	Weaponmaster => "weaponmaster",
	Put => "put",
	Play => "play",
	Dig => "dig",
	RevealHand => "reveal_hand",
	LookFacedown => "look_facedown",
	ReadyRunes => "ready_runes",
	ReadyLegend => "ready_legend",
	ExhaustLegend => "exhaust_legend",
	RevealUntil => "reveal_until",
	Spare => "spare",
	TheRest => "the_rest",
	ChooseLegend => "choose_legend",
	AddLegend => "add_legend",
	Picks => "picks",
	PayAny => "pay_any",
	Guess => "guess",
	RevealTop => "reveal_top",
	RevealContest => "reveal_contest",
	RevealRune => "reveal_rune",
	MightBy => "might_by",
	Replay => "replay",
	PickUp => "pick_up",
	RemoveBuff => "remove_buff",
	ReplaceBattlefield => "replace_battlefield",
	Borrow => "borrow",
	BecomeCopy => "become_copy",
	AtEndOfTurn => "at_end_of_turn",
	DoThis => "do_this",
	BanishWithMe => "banish_with_me",
	Later => "later",
	PlayAnywhere => "play_anywhere",
	PreventSpellDamage => "prevent_spell_damage",
	RecycleRunes => "recycle_runes",
	DoubleDamage => "double_damage",
	NextCostsLess => "next_costs_less",
	IfKillsIt => "if_kills_it",
	Split => "split",
	Each => "each",
	Then => "then",
	Token => "token",
	Add => "add",
	Discard => "discard",
	GiveBuff => "give_buff",
	Channel => "channel",
	GiveKeywords => "give_keywords",
	DoubleKeyword => "double_keyword",
	Where => "where",
	May => "may",
	IfYouDo => "if_you_do",
	Pay => "pay",
	SpendBuff => "spend_buff",
	DiscardCard => "discard_card",
	BuffsGiveMore => "buffs_give_more",
	ThisCombat => "this_combat",
	SameBattlefield => "same_battlefield",
	MightFrom => "might_from",
	Detach => "detach",
	Times => "times",
	UpTo => "up_to",
	Counter => "counter",
	TakeSpell => "take_spell",
	KillWeaker => "kill_weaker",
	MightTo => "might_to",
	PayOr => "pay_or",
	Move => "move",
	SwapPlaces => "swap_places",
	ItsController => "its_controller",
	Combatants => "combatants",
	AtBattlefield => "at_battlefield",
	ChosenPlayer => "chosen_player",
	EachPlayer => "each_player",
	ChooseOnResolve => "choose_on_resolve",
	If => "if",
	Trade => "trade",
	Attach => "attach",
	SwapMight => "swap_might",
}

/// The block name of a trigger condition (its `when:` value in card files).
pub fn when_name(when: When) -> String {
	if let Some(name) = when.name() {
		return name.into();
	}
	match when.on {
		On::YouPlay(_) if when.is_mine() => "you_play".into(),
		On::OpponentPlays(_) if when.is_mine() => "opponent_plays".into(),
		On::PlayerPlays(_) if when.is_mine() => "player_plays".into(),
		On::MightReached(_) => "might_reached".into(),
		on => {
			// The variant's name as card files write it: all of `"name"`, or the key of
			// `{"name": …}`.
			let on = serde_json::to_string(&on).unwrap_or_default();
			let on = on
				.trim_start_matches('{')
				.trim_start_matches('"')
				.split('"')
				.next()
				.unwrap_or_default()
				.to_string();
			let kind = if when.together > 0 {
				"together"
			} else {
				"watch"
			};
			format!("{kind}_{on}")
		}
	}
}

/// Building blocks, by kind. Used both for what the engine offers and what a pack needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blocks {
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	pub effects: BTreeSet<String>,
	/// Trigger conditions, plus `activated` for activated abilities.
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	pub abilities: BTreeSet<String>,
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	pub keywords: BTreeSet<String>,
	/// Named Rust handlers for one-off cards (none yet).
	#[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
	pub native: BTreeSet<String>,
}

impl Blocks {
	pub fn is_empty(&self) -> bool {
		self.effects.is_empty()
			&& self.abilities.is_empty()
			&& self.keywords.is_empty()
			&& self.native.is_empty()
	}

	/// What `self` needs that `offered` lacks, as `kind:name` strings.
	pub fn missing_from(&self, offered: &Blocks) -> Vec<String> {
		let mut missing = Vec::new();
		for (kind, needed, have) in [
			("effect", &self.effects, &offered.effects),
			("ability", &self.abilities, &offered.abilities),
			("keyword", &self.keywords, &offered.keywords),
			("native", &self.native, &offered.native),
		] {
			missing.extend(needed.difference(have).map(|name| format!("{kind}:{name}")));
		}
		missing
	}

	/// The blocks one card uses.
	pub fn of_card(card: &CardDef) -> Blocks {
		let mut blocks = Blocks::default();
		for keyword in &card.keywords {
			let name = keyword.split(':').next().unwrap_or(keyword);
			blocks.keywords.insert(name.to_string());
		}
		if let Some(effect) = &card.effect {
			blocks.add_effect(effect);
		}
		for trigger in &card.triggers {
			blocks.abilities.insert(when_name(trigger.when));
			blocks.add_effect(&trigger.effect);
			if trigger.condition.is_some() {
				blocks.abilities.insert("trigger-condition".into());
			}
			blocks.add_condition(trigger.condition.as_ref());
		}
		for ability in &card.activated {
			blocks.abilities.insert("activated".into());
			blocks.add_effect(&ability.effect);
			if !ability.power.is_empty() {
				blocks.abilities.insert("power-cost".into());
			}
		}
		if card.power_cost > 0 {
			blocks.abilities.insert("power-cost".into());
		}
		if !card.repeat.is_empty() {
			blocks.keywords.insert(Keyword::Repeat.name().into());
		}
		if card.additional.is_some() {
			blocks.abilities.insert("additional-cost".into());
		}
		if !card.discounts.is_empty() {
			blocks.abilities.insert("discount".into());
		}
		for discount in &card.discounts {
			blocks.add_condition(discount.condition.as_ref());
		}
		// rules: cost.change. Its own, granted or given by an effect.
		if card.changes_costs() {
			blocks.abilities.insert("cost-change".into());
		}
		// rules: prohibition.
		if card.prohibits() {
			blocks.abilities.insert("prohibition".into());
		}
		for (name, grant) in [
			("empowered", &card.empowered),
			("equipment", &card.equipment),
		] {
			if let Some(grant) = grant {
				blocks.abilities.insert(name.into());
				for keyword in &grant.keywords {
					let keyword = keyword.split(':').next().unwrap_or(keyword);
					blocks.keywords.insert(keyword.to_string());
				}
				for trigger in &grant.triggers {
					blocks.abilities.insert(when_name(trigger.when));
					blocks.add_effect(&trigger.effect);
				}
			}
		}
		for aura in &card.auras {
			blocks.abilities.insert("aura".into());
			if !aura.conditions.is_empty() {
				blocks.abilities.insert("aura-condition".into());
			}
			for keyword in &aura.grant.keywords {
				let keyword = keyword.split(':').next().unwrap_or(keyword);
				blocks.keywords.insert(keyword.to_string());
			}
			for condition in &aura.conditions {
				blocks.add_condition(Some(condition));
			}
		}
		if card.flow.is_some() {
			blocks.keywords.insert(Keyword::Flow.name().into());
		}
		blocks
	}

	/// The keywords a condition stands for ("[Legion]", "[Level N]").
	fn add_condition(&mut self, condition: Option<&crate::cards::Condition>) {
		use crate::cards::{Check, mentions};
		if mentions(condition, &Check::Legion) {
			self.keywords.insert(Keyword::Legion.name().into());
		}
		if condition.is_some_and(|condition| {
			condition
				.atoms()
				.iter()
				.any(|check| matches!(check, Check::Level { .. }))
		}) {
			self.keywords.insert("level".into());
		}
	}

	/// An effect and the effects it contains.
	fn add_effect(&mut self, effect: &Effect) {
		for part in effect.parts() {
			self.effects.insert(effect_name(part).into());
		}
	}

	pub(super) fn extend(&mut self, other: Blocks) {
		self.effects.extend(other.effects);
		self.abilities.extend(other.abilities);
		self.keywords.extend(other.keywords);
		self.native.extend(other.native);
	}
}

/// Every block this engine implements.
pub fn capabilities() -> Blocks {
	const ANY_UNIT: crate::cards::TargetKind = crate::cards::TargetKind::ANY_UNIT;
	let whens = [
		When::PLAYED,
		When::ATTACK,
		When::DEFEND,
		When::CONQUER,
		When::DIES,
		When::START_OF_TURN,
		When::EACH_START_OF_TURN,
		When::SECOND_DRAW,
		When::HOLD,
		When::END_OF_TURN,
		When::SHOWDOWN_START,
		When::MOVE,
		When::MOVE_TO_BATTLEFIELD,
		When::WIN_COMBAT,
		When::COMBAT_END,
		When::you_play(crate::cards::PlayFilter::default()),
		When::PLAYED_FROM_FACEDOWN,
		When::opponent_plays(crate::cards::PlayFilter::default()),
		When::me(On::PlayerPlays(crate::cards::PlayFilter::default())),
		When::FRIENDLY_UNIT_DIES,
		When::OTHER_FRIENDLY_UNIT_DIES,
		When::ENEMY_UNIT_DIES_HERE,
		When::FRIENDLY_UNITS_DIE,
		When::ENEMY_UNITS_DIE,
		When::EXHAUSTED,
		When::CHOSEN,
		When::READIED,
		When::BUFFED,
		When::FRIENDLY_UNIT_BUFFED,
		When::DISCARDED,
		When::BECOMES_MIGHTY,
		When::FRIENDLY_UNIT_BECOMES_MIGHTY,
		When::watch(On::BecameMighty, ANY_UNIT),
		When::CONQUER_OPEN,
		When::PLAYED_HERE,
		When::watch(On::PlayedHere, ANY_UNIT),
		When::RETURNED_HERE,
		When::watch(On::ReturnedHere, ANY_UNIT),
		When::watch(On::DiesHere, ANY_UNIT),
		When::at_once(On::Exhausted, ANY_UNIT, 3),
		When::watch(On::YouStun, ANY_UNIT),
		When::watch(On::YouKill, ANY_UNIT),
		When::watch(On::YouKillWithSpell, ANY_UNIT),
		When::watch(On::YouMove, ANY_UNIT),
		When::watch(On::YouWeaken, ANY_UNIT),
		When::BECOMES_EMPOWERED,
		When::LEAVES_BOARD,
		When::YOU_BANISH,
		When::YOU_EMPOWER_OTHER,
		When::YOU_HIDE,
		When::YOU_SPEND_BUFF,
		When::YOU_DISCARD,
		When::YOU_RECYCLE,
		When::OPPONENT_SCORES,
		When::YOU_PLAY_TOKEN,
		When::YOU_RECYCLE_RUNE,
		When::EQUIPPED,
		When::ATTACHED,
		When::CHOSEN_BY_SPELL,
		When::SCORED,
		When::YOU_DRAW,
		When::YOU_DEFEND,
		When::me(On::MightReached(10)),
		When::YOU_USE_GEAR,
		When::BECOMES_READY,
		When::START_OF_MAIN,
		When::MOVES_FROM_HERE,
		When::HIDE_HERE,
		When::COMBAT_START,
		// rules: trigger.watch. The events other objects can watch ("When a friendly unit
		// attacks", "When one or more enemy units die").
		When::watch(On::Attack, ANY_UNIT),
		When::watch(On::Defend, ANY_UNIT),
		When::watch(On::Dies, ANY_UNIT),
		When::watch(On::Move, ANY_UNIT),
		When::watch(On::MoveToBattlefield, ANY_UNIT),
		When::watch(On::Exhausted, ANY_UNIT),
		When::watch(On::Buffed, ANY_UNIT),
		When::watch(On::Chosen, ANY_UNIT),
		When::watch(On::Readied, ANY_UNIT),
		When::together(On::Dies, ANY_UNIT),
		// "When one or more friendly units attack here": every attacker is reported at once.
		When::together(On::Attack, ANY_UNIT),
		When::together(On::Defend, ANY_UNIT),
		// rules: trigger.move-together.
		When::together(On::MoveTogether, ANY_UNIT),
	];
	Blocks {
		effects: EFFECT_NAMES
			.iter()
			.map(std::string::ToString::to_string)
			.collect(),
		abilities: whens
			.iter()
			.map(|when| when_name(*when))
			.chain(
				[
					"activated",
					"power-cost",
					"empowered",
					"equipment",
					"aura",
					"trigger-condition",
					"additional-cost",
					"aura-condition",
					"discount",
					"cost-change",
					"prohibition",
				]
				.iter()
				.map(std::string::ToString::to_string),
			)
			.collect(),
		keywords: KEYWORDS
			.iter()
			.map(std::string::ToString::to_string)
			.chain(["level".to_string()])
			.collect(),
		native: BTreeSet::new(),
	}
}
