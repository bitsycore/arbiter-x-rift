//! Effects and auras in words.

use super::phrases::{
	ANY_NUMBER, Number, Voice, capital, card_words, group_words, keyword_mark, limits, noun,
	phrase, type_noun, with_article,
};
use super::*;
use crate::cards::{
	AddOnly, CostOf, DigRest, DigTake, Moment, PlayCost, ShownValue, TargetFilter, TokenSpec,
};

/// "deal 2 to a unit", "draw a card".
pub fn effect_text(effect: &Effect) -> String {
	effect_text_about(effect, &About::default())
}

/// What is known of an effect as its words are read: what "it" and "here" are, and what was
/// said before it.
#[derive(Debug, Clone, Default)]
pub struct About {
	/// The name of what "it" is.
	pub it: Option<String>,
	/// "It" is what the effect's first target already is.
	pub chosen: bool,
	/// The battlefield "here" is, for a source that is not there.
	pub here: Option<String>,
	/// The trash the source is in: "your trash".
	pub trash: Option<&'static str>,
	/// "It" is an Equipment, not what one is attached to.
	pub equipment: bool,
	/// The source is a gear: "this", never "me".
	pub thing: bool,
	/// A player was chosen already.
	pub player: bool,
	/// That player showed their hand already.
	pub shown: bool,
	/// How many cards are banished with the source now.
	pub banished: Option<usize>,
	/// They are units, every one.
	pub units: bool,
	/// The excess damage its controller assigned in the last combat.
	pub excess: Option<u32>,
	/// The names of the cards the effect holds by their id.
	pub names: Vec<(CardId, String)>,
	/// The instructions already said, on lines before this one.
	pub before: Vec<Effect>,
}

/// What "that much" is for damage read from a combat.
const EXCESS: &str = "the excess damage you assigned";

/// Stands for the battlefield of `About::here` while words are put together.
pub(super) const HERE: char = '\u{1}';

/// The words of an ability of a card of this type: a gear says "this" where a unit says "me"
/// (on an Equipment, "me" is the unit that wears it).
pub fn said_by(card_type: CardType, text: &str) -> String {
	if card_type != CardType::Gear {
		return text.to_string();
	}
	let words = text.split(' ').map(|word| {
		let bare = word.trim_end_matches([',', '.', ':', ';', '?']);
		match bare {
			"me" => format!("this{}", &word[bare.len()..]),
			"I'm" => "this is".to_string(),
			_ => word.to_string(),
		}
	});
	words.collect::<Vec<_>>().join(" ")
}

/// `effect_text`, with what is known of it: "ready Bram" for "ready it".
pub fn effect_text_about(effect: &Effect, about: &About) -> String {
	let mut words = Words {
		lead: effect.slots().first().map(|slot| slot.kind),
		trash: about.trash,
		player: about.player,
		shown: about.shown,
		equipment: about.equipment,
		banished: about.banished,
		names: about.names.clone(),
		..Words::default()
	};
	words.voice.place = about.here.is_some();
	for step in &about.before {
		words.effect(step);
	}
	if let Some(last) = about.before.last()
		&& !words.said.is_empty()
	{
		words.it = words.antecedent(last, effect);
	} else if about.it.is_some() {
		words.it = about.it.clone();
		words.known = true;
		if about.chosen {
			words.named = words.lead;
		}
	}
	let mut text = words.effect(effect);
	if about.units {
		text = text.replace("a card banished with", "a unit banished with");
	}
	if let Some(excess) = about.excess {
		text = text.replace(EXCESS, &format!("{EXCESS} ({excess})"));
	}
	let text = if about.thing {
		said_by(CardType::Gear, &text)
	} else {
		text
	};
	match &about.here {
		Some(here) => text.replace(HERE, here),
		None => text,
	}
}

/// What one of several effects does, chosen by a player who is not the one who does it:
/// "you draw 2 cards", with `controller` the one who does and `chooser` the one who chooses.
pub fn picked_text(effect: &Effect, about: &About, chooser: &str, controller: &str) -> String {
	let mut words = Words {
		it: about.it.clone(),
		known: about.it.is_some(),
		names: about.names.clone(),
		..Words::default()
	};
	if about.chosen {
		words.named = effect.slots().first().map(|slot| slot.kind);
	}
	words.picked(effect, chooser, controller)
}

/// What an instruction's targets are, while its words are written: the wrappers around it set
/// how many, their limits and where, and what was named before is "it" or "another".
#[derive(Clone, Default)]
struct Words {
	voice: Voice,
	/// The filter of the next target chosen ("a unit with 3 Might or less").
	filter: Option<TargetFilter>,
	/// Said after the next target chosen: "with less Might than it".
	extra: Option<String>,
	/// How many of the next target chosen, if not one.
	number: Option<Number>,
	/// The place said for the targets, in place of their own: " at the same location".
	at: Option<String>,
	/// Every target after the first is at its battlefield.
	together: bool,
	/// The group the instruction is applied to.
	group: Option<Query>,
	/// The targets named so far, chosen together.
	said: Vec<TargetKind>,
	/// An object the text named, or the one that set off the ability, is "it".
	known: bool,
	/// The target already named for this slot: "choose a unit: if it's stunned, kill it".
	named: Option<TargetKind>,
	/// "It" is several objects: "them".
	many: bool,
	/// The first target of the whole effect: named early when "the first one" comes before it.
	lead: Option<TargetKind>,
	/// Said last of the next target chosen, after its limits: " with total Might 5 or less".
	last: Option<String>,
	/// A move before this chose the battlefield.
	moved: bool,
	/// The name "it" has the next time it is said: "Bram", "the killed unit".
	it: Option<String>,
	/// The token played before: "Reflection".
	token: Option<String>,
	/// "It" is an Equipment: detached itself.
	equipment: bool,
	/// The cards revealed before, as they are counted: "with [Hidden]".
	revealed: Option<String>,
	/// The amount paid, once it is known.
	paid: Option<u32>,
	/// The next target is another than "it".
	another: bool,
	/// What `About` says.
	trash: Option<&'static str>,
	player: bool,
	shown: bool,
	banished: Option<usize>,
	names: Vec<(CardId, String)>,
}

/// The instruction "each player" and other wrappers hold, the last one done.
fn last_done(effect: &Effect) -> &Effect {
	match effect {
		Effect::Then { steps } => steps.last().map_or(effect, last_done),
		Effect::Where { effect, .. } | Effect::May { effect } | Effect::Pay { effect, .. } => {
			last_done(effect)
		}
		effect => effect,
	}
}

/// Whether an instruction does nothing: the "otherwise" of "you may pay".
pub(super) fn does_nothing(effect: &Effect) -> bool {
	matches!(effect, Effect::Draw { count: 0 })
		|| matches!(effect, Effect::Then { steps } if steps.is_empty())
}

/// Whether `text` is a whole sentence, not a verb and what it does: "a friendly gear becomes …".
pub(super) fn is_sentence(text: &str) -> bool {
	[
		"a ", "an ", "another ", "it ", "its ", "I ", "my ", "if ", "each ", "choose ", "they ",
		"the ", "you ",
	]
	.iter()
	.any(|start| text.starts_with(start))
}

/// Whether a condition speaks of "it".
fn speaks_of_it(condition: &Condition) -> bool {
	match condition {
		Condition::Not { not } => speaks_of_it(not),
		Condition::All { all: parts } | Condition::Any { any: parts } => {
			parts.iter().any(speaks_of_it)
		}
		Condition::Is(check) => check.subject() == Some(Subject::It),
	}
}

/// Whether two targets may be the same object, so that a later one is "another".
fn overlaps(one: TargetKind, other: TargetKind) -> bool {
	let zone = |kind: TargetKind| match kind.place {
		TargetPlace::Trash => 1,
		TargetPlace::Hand => 2,
		TargetPlace::Chain => 3,
		TargetPlace::Chosen => 4,
		_ => 0,
	};
	let parts = |what: Chooses| match what {
		Chooses::Unit => 1,
		Chooses::Gear | Chooses::Equipment => 2,
		Chooses::UnitOrGear | Chooses::LegendUnitOrGear => 3,
		Chooses::Rune => 4,
		Chooses::Permanent | Chooses::Something => 7,
		Chooses::Card => 15,
		Chooses::Spell => 8,
		_ => 0,
	};
	zone(one) == zone(other)
		&& parts(one.what) & parts(other.what) != 0
		&& (one.whose == other.whose || one.whose == Side::Any || other.whose == Side::Any)
}

/// "pay {1}[Fury]", "spend 3 XP", "exhaust me", joined.
fn price(energy: u32, power: &[Power], xp: u32, exhaust: bool) -> String {
	let mut cost = Vec::new();
	if xp > 0 {
		cost.push(format!("spend {xp} XP"));
	}
	if energy > 0 || !power.is_empty() || (xp == 0 && !exhaust) {
		cost.push(format!("pay {}", cost_marks(energy, power, &[])));
	}
	if exhaust {
		cost.push("exhaust me".to_string());
	}
	cost.join(" and ")
}

/// "pay {1} to draw a card", but "pay {1}: a friendly gear becomes …".
pub(super) fn paid_for(cost: &str, effect: &str) -> String {
	// "Spend 2 XP to choose a card from their hand".
	if let Some(chosen) = effect.strip_prefix("you choose ") {
		return format!("{cost} to choose {chosen}");
	}
	let sentence = is_sentence(effect);
	format!("{cost}{} {effect}", if sentence { ":" } else { " to" })
}

fn plural_s(count: u32) -> &'static str {
	if count == 1 { "" } else { "s" }
}

/// The verbs an instruction starts with that `done_by` can tell of another player.
const VERBS: [&str; 20] = [
	"add", "banish", "burn", "channel", "discard", "draw", "exhaust", "gain", "keep", "kill",
	"look", "move", "play", "put", "ready", "recycle", "return", "reveal", "score", "take",
];

/// "each player kills one of their units", "its controller can't play spells", "they reveal
/// their hand": an instruction told of the one who does it. What does not start with a verb it
/// knows, or is several sentences for one player, stays apart: "each player: look at …".
fn done_by(who: &str, text: &str) -> String {
	if let Some(rest) = text.strip_prefix("they ") {
		return format!("{who} {rest}");
	}
	if text.starts_with("you ") {
		return text.to_string();
	}
	let is_verb = |step: &str| VERBS.contains(&step.split(' ').next().unwrap_or_default());
	if (who == "they" || who.ends_with(" each")) && is_verb(text) {
		return format!("{who} {text}");
	}
	let steps: Vec<&str> = text.split(", then ").collect();
	if text.contains(';') || !steps.iter().all(|step| is_verb(step)) {
		return format!("{who}: {text}");
	}
	let steps: Vec<String> = steps
		.into_iter()
		.map(|step| {
			let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
			let ending = match verb {
				"ready" => return format!("readies {rest}"),
				"banish" => "es",
				_ => "s",
			};
			format!("{verb}{ending} {rest}")
		})
		.collect();
	format!("{who} {}", steps.join(", then "))
}

/// "two", up to four; then the figure: "two 1 Might Recruit unit tokens".
fn number_word(count: u32) -> String {
	match count {
		2 => "two".into(),
		3 => "three".into(),
		4 => "four".into(),
		count => count.to_string(),
	}
}

/// What a card taken from a deck or a hand is for, around its name: ("play", ", ignoring its
/// cost").
fn take_words(take: DigTake) -> (&'static str, &'static str) {
	match take {
		DigTake::Hand => ("draw", ""),
		DigTake::Play => ("play", ""),
		DigTake::PlayIgnoringEnergy => (
			"play",
			", ignoring its Energy cost (you must still pay its Power cost)",
		),
		DigTake::Recycle => ("recycle", ""),
		DigTake::Discard => ("discard", ""),
		DigTake::BanishUntilHold => ("banish", " until they hold"),
		DigTake::Permit => ("banish", " (you may play it until your next Ending Phase)"),
		DigTake::PlayFree => ("play", ", ignoring its cost"),
		DigTake::Keep => ("banish", ""),
		DigTake::OwnerPlays => ("play", ", ignoring its costs"),
		DigTake::Top => ("put", " on top"),
	}
}

impl Words {
	/// What an instruction on a line of its own calls the target `last` had: "the killed unit",
	/// "the friendly unit", "the first unit" when both have the same side.
	fn antecedent(&self, last: &Effect, next: &Effect) -> Option<String> {
		if let Some(token) = &self.token {
			return Some(format!("the {token}"));
		}
		let said = self.said.last()?;
		let what = noun(said.what, false);
		if matches!(last_done(last), Effect::Kill { .. }) {
			return Some(format!("the killed {what}"));
		}
		let alike = next.slots().iter().any(|slot| {
			noun(slot.kind.what, false) == what
				&& (slot.kind.whose == said.whose
					|| Side::Any == slot.kind.whose
					|| Side::Any == said.whose)
		});
		Some(match said.whose {
			_ if alike => format!("the first {what}"),
			Side::Friendly => format!("the friendly {what}"),
			Side::Enemy => format!("the enemy {what}"),
			Side::Any => format!("the {what}"),
		})
	}

	/// What `effect` does when `chooser` chose it and `controller` does it ("you", "they").
	fn picked(&mut self, effect: &Effect, chooser: &str, controller: &str) -> String {
		let steps = match effect {
			Effect::Then { steps } if !steps.is_empty() => steps.as_slice(),
			effect => std::slice::from_ref(effect),
		};
		let mut said = Vec::new();
		for step in steps {
			let (who, step) = match step {
				// The one opponent there is chose it.
				Effect::EachPlayer {
					effect,
					opponents: true,
					..
				} => (chooser, &**effect),
				step => (controller, step),
			};
			self.voice.theirs = who != "you";
			let text = self.effect(step);
			let verb = text.split(' ').next().unwrap_or_default();
			said.push(if VERBS.contains(&verb) {
				format!("{who} {text}")
			} else {
				text
			});
		}
		said.join(", then ")
	}

	/// What a count counts, one of them: "card with [Hidden] revealed".
	fn counted(&self, count: &Count) -> String {
		match (count, &self.revealed) {
			(Count::Revealed, Some(limits)) => format!("card {limits} revealed"),
			_ => count_words(count, false, self.voice),
		}
	}

	/// A target as the instruction names it, and what it is from now on.
	fn target(&mut self, kind: TargetKind) -> String {
		// What "it" is has a name, said once.
		if self.group.is_none()
			&& (kind.what == Chooses::Earlier
				|| kind.what == Chooses::First && self.said.len() < 2
				|| self.named == Some(kind))
			&& let Some(it) = self.it.take()
		{
			self.known = true;
			self.many = false;
			if self.named == Some(kind) {
				self.named = None;
				self.filter = None;
			}
			return it;
		}
		match kind.what {
			Chooses::Source => return "me".into(),
			// "Give it …", for each of a group: the group itself.
			Chooses::Earlier if self.group.is_some() => return self.grouped(),
			Chooses::Earlier => return if self.many { "them" } else { "it" }.into(),
			Chooses::First if self.said.len() > 1 => {
				let first = self.said[0];
				let what = noun(first.what, false);
				let alone = self.said[1..]
					.iter()
					.all(|said| noun(said.what, false) != what);
				return match first.whose {
					_ if !alone => "the first unit".into(),
					Side::Friendly => format!("the friendly {what}"),
					Side::Enemy => format!("the enemy {what}"),
					Side::Any => format!("the {what}"),
				};
			}
			Chooses::First if self.known || !self.said.is_empty() => return "it".into(),
			// Read before its own turn to be chosen: named here, "it" after.
			Chooses::First => {
				return match self.lead {
					Some(lead) => {
						let group = self.group.take();
						let many = self.many;
						let text = self.target(lead);
						self.group = group;
						self.many = many;
						self.named = Some(lead);
						text
					}
					None => "it".into(),
				};
			}
			_ => {}
		}
		// "Banish that many units you control, then …": each of them is "it".
		if kind.place == TargetPlace::Chosen && self.group.is_none() && self.known && self.many {
			self.many = false;
			return "it".into();
		}
		if self.group.is_some() {
			return self.grouped();
		}
		if self.named == Some(kind) {
			self.named = None;
			self.filter = None;
			self.known = true;
			return if self.many { "them" } else { "it" }.into();
		}
		let number = self.number.take().unwrap_or(Number::One);
		let later = !self.said.is_empty();
		let mut shown = kind;
		shown.other |= self.said.iter().any(|said| overlaps(*said, kind)) || self.another;
		self.another = false;
		let at = match &self.at {
			Some(at) => Some(at.clone()),
			None if self.together && later => Some(" at the same battlefield".to_string()),
			None => None,
		};
		let mut text = phrase(
			shown,
			&[],
			&self.filter.take().unwrap_or_default(),
			number,
			self.voice,
			at.as_deref(),
		);
		if let Some(extra) = self.extra.take() {
			text.push_str(&extra);
		}
		if let Some(last) = self.last.take() {
			text.push_str(&last);
		}
		// What follows on "here", for a spell, is at the battlefield of what it chose.
		self.voice.there |= kind.place == TargetPlace::Battlefield && number == Number::One;
		self.said.push(kind);
		self.known = true;
		self.it = None;
		self.token = None;
		self.many = number.is_plural();
		text
	}

	/// The group an `each` names: once, then "them".
	fn grouped(&mut self) -> String {
		if self.many {
			return "them".into();
		}
		self.many = true;
		self.known = true;
		let extra = self.extra.take().unwrap_or_default();
		if let (Some(group), Some(filter)) = (&mut self.group, self.filter.take()) {
			group.filter = filter;
		}
		match &self.group {
			Some(group) => group_words(group, Number::All, self.voice) + &extra,
			None => "them".into(),
		}
	}

	/// What a target has: "my Might", "a unit's Might", "the Might of a unit here".
	fn of(&mut self, kind: TargetKind, what: &str) -> String {
		match self.target(kind).as_str() {
			"me" => format!("my {what}"),
			"it" => format!("its {what}"),
			"them" => format!("their {what}"),
			text if [" here", " there", " at ", " in ", " from ", " with"]
				.iter()
				.any(|place| text.contains(place)) =>
			{
				format!("the {what} of {text}")
			}
			text => format!("{text}'s {what}"),
		}
	}

	/// The target as the one who does it: "I", "it", "a friendly unit", and its verb.
	fn doer(&mut self, kind: TargetKind, verb: &str) -> String {
		match self.target(kind).as_str() {
			"me" => format!("I {verb}"),
			"them" => format!("they {verb}"),
			text => format!("{text} {verb}s"),
		}
	}

	fn owner(&self) -> &'static str {
		if self.many {
			"their owners'"
		} else {
			"its owner's"
		}
	}

	fn your(&self) -> &'static str {
		if self.voice.theirs { "their" } else { "your" }
	}

	fn you(&self) -> &'static str {
		if self.voice.theirs { "they" } else { "you" }
	}

	/// What was named stays "it", but the targets are chosen at another time.
	fn later(&self) -> Words {
		Words {
			voice: self.voice,
			known: self.known || !self.said.is_empty(),
			many: self.many,
			it: self.it.clone(),
			token: self.token.clone(),
			paid: self.paid,
			trash: self.trash,
			player: self.player,
			shown: self.shown,
			banished: self.banished,
			names: self.names.clone(),
			..Words::default()
		}
	}

	/// The name "it" has, said once, else "it".
	fn named_it(&mut self) -> String {
		self.it.take().unwrap_or_else(|| "it".into())
	}

	/// Another player does it: "their", "one of their units".
	fn they(&self) -> Words {
		let mut words = self.later();
		words.voice.theirs = true;
		words
	}

	fn one_of(&self, effects: &[Effect]) -> String {
		effects
			.iter()
			.map(|effect| self.clone().effect(effect))
			.collect::<Vec<_>>()
			.join("; or ")
	}

	/// What an amount equals: "my Might", "the number of units you control".
	fn equal(&mut self, amount: &Amount) -> String {
		let value = |value: &ShownValue| match value {
			ShownValue::Might => "Might",
			ShownValue::Power => "Power cost",
			ShownValue::Energy => "Energy cost",
		};
		match amount {
			Amount::Fixed(amount) => amount.to_string(),
			Amount::Plus { plus, count } => {
				format!("{plus} plus {}", self.equal(&Amount::Count(count.clone())))
			}
			Amount::Each { each, count } => {
				format!("{each} for each {}", count_words(count, false, self.voice))
			}
			Amount::MightOf { might_of } => self.of(*might_of, "Might"),
			Amount::Shown { shown } => format!("the {} of the card shown off", value(shown)),
			Amount::Count(Count::CostEnergy) => "the Energy cost of the card its cost took".into(),
			Amount::Count(Count::CostPower) => "the Power cost of the card its cost took".into(),
			Amount::Count(Count::BurnedMight) => "the burned card's Might".into(),
			Amount::Count(Count::ReturnedMight) => "the Might that unit had".into(),
			Amount::Count(Count::HighestMight) => "the highest Might among your units".into(),
			Amount::Count(Count::Paid) => "the amount paid".into(),
			Amount::Count(count) => {
				format!("the number of {}", count_words(count, true, self.voice))
			}
			Amount::Discarded { discarded } => {
				format!("the {} of the card discarded", value(discarded))
			}
			Amount::Recycled { recycled } => {
				format!("the {} of the unit recycled", value(recycled))
			}
			Amount::DamageOn { damage_on } => match self.target(*damage_on).as_str() {
				"me" => "the damage on me".into(),
				text => format!("the damage on {text}"),
			},
			Amount::EnergyCost { energy_cost } => self.of(*energy_cost, "Energy cost"),
			Amount::KeywordOf {
				keyword_of,
				keyword,
			} => self.of(*keyword_of, &keyword_mark(*keyword)),
		}
	}

	/// A step after another: "choose a unit: if it's stunned, kill it; otherwise stun it".
	fn branches(
		&mut self,
		effect: &Effect,
		condition: &Condition,
		otherwise: Option<&Effect>,
	) -> String {
		// The target is named first when the condition, or both branches, speak of it.
		let slot = effect
			.slots()
			.first()
			.copied()
			.or_else(|| otherwise.and_then(|otherwise| otherwise.slots().first().copied()));
		let mut lead = String::new();
		if let Some(slot) = slot
			&& self.said.is_empty()
			&& self.named.is_none()
			&& self.group.is_none()
			&& (speaks_of_it(condition) && !self.known || otherwise.is_some())
		{
			if slot.filter.is_some() {
				self.filter = slot.filter;
			}
			lead = format!("choose {}: ", self.target(slot.kind));
			self.named = Some(slot.kind);
		}
		// "[Level 6] — Stun an enemy unit.": an instruction of its own, on any of them.
		if matches!(condition, Condition::Is(Check::Level { .. })) && otherwise.is_none() {
			self.said.clear();
		}
		// "If it's an Equipment, …": what has a name has it in the condition too.
		let mut condition_said = condition_words(condition, self.voice);
		if speaks_of_it(condition)
			&& let Some(it) = &self.it
		{
			for (short, verb) in [("it's ", "is"), ("it has ", "has")] {
				if let Some(rest) = condition_said.strip_prefix(short) {
					condition_said = format!("{it} {verb} {rest}");
					self.it = None;
					break;
				}
			}
		}
		self.equipment |= matches!(
			condition,
			Condition::Is(Check::Kind {
				who: Subject::It,
				what: Chooses::Equipment
			})
		);
		let mut other = self.clone();
		let mut text = format!("{lead}if {condition_said}, {}", self.effect(effect));
		if let Some(otherwise) = otherwise {
			// Both branches act on the same target.
			if other.named.is_none()
				&& let Some(slot) = effect.slots().first()
			{
				other.named = Some(slot.kind);
			}
			text.push_str(&format!("; otherwise {}", other.effect(otherwise)));
		}
		text
	}

	fn deal(&mut self, amount: &Amount, target: TargetKind) -> String {
		match amount {
			Amount::Fixed(amount) => format!("deal {amount} to {}", self.target(target)),
			Amount::Count(Count::Paid) => match self.paid {
				Some(paid) => format!("deal {paid} to {}", self.target(target)),
				None => format!("deal that much damage to {}", self.target(target)),
			},
			Amount::Count(Count::ExcessDamage) => {
				format!("deal {} damage equal to {EXCESS}", self.target(target))
			}
			Amount::Count(count) => {
				let to = self.target(target);
				format!("deal 1 to {to} for each {}", self.counted(count))
			}
			// The unit it is dealt to, named first: "to a unit equal to the damage on it".
			Amount::DamageOn { damage_on }
				if !self.known && matches!(damage_on.what, Chooses::Earlier | Chooses::First) =>
			{
				let to = self.target(target);
				format!("deal damage to {to} equal to {}", self.equal(amount))
			}
			Amount::Plus { plus, count } => format!(
				"deal {plus} to {}, 1 more for each {}",
				self.target(target),
				count_words(count, false, self.voice)
			),
			Amount::Each { each, count } => format!(
				"deal {each} to {} for each {}",
				self.target(target),
				count_words(count, false, self.voice)
			),
			// "It deals damage equal to its Might to …": the unit that deals it is named.
			Amount::MightOf { might_of } if *might_of != TargetKind::ME => format!(
				"{} damage equal to its Might to {}",
				self.doer(*might_of, "deal"),
				self.target(target)
			),
			_ => format!(
				"deal damage equal to {} to {}",
				self.equal(amount),
				self.target(target)
			),
		}
	}

	fn up_to(&mut self, effect: &Effect, number: Number) -> String {
		// "for each of up to 4 units: spend its buff, then channel 1": one after the other.
		let (filter, inner) = match effect {
			Effect::Where { filter, effect } => (Some(*filter), effect.as_ref()),
			_ => (None, effect),
		};
		if filter.is_some() {
			self.filter = filter;
		}
		if let Effect::Then { steps } = inner
			&& steps.len() > 1
			&& number != Number::UpTo(1)
			&& let Some(slot) = inner.slots().first()
		{
			self.number = Some(number);
			let lead = self.target(slot.kind);
			self.many = false;
			self.named = Some(slot.kind);
			return format!("for each of {lead}: {}", self.effect(inner));
		}
		self.number = Some(number);
		let text = self.effect(inner);
		self.at = None;
		text
	}

	fn give(&mut self, effect: &Effect) -> String {
		let Effect::GiveKeywords {
			keywords,
			target,
			lasting,
			cost_changes,
			prohibitions,
			triggers,
			activated,
			amount,
			mine,
		} = effect
		else {
			return String::new();
		};
		let when = if *lasting { "" } else { " this turn" };
		// "Your non-token units cost {1} more to play this turn": the source only carries it.
		if keywords.is_empty() && triggers.is_empty() && !cost_changes.is_empty() {
			let costs: Vec<String> = cost_changes.iter().map(cost_change_text).collect();
			return format!("{}{when}", costs.join(" and "));
		}
		let mut given = Vec::new();
		if *mine {
			given.push("my keywords".to_string());
		}
		if !keywords.is_empty() {
			given.push(keyword_list(keywords));
		}
		// "[Flow] equal to its cost".
		if keywords.iter().any(|keyword| keyword == "flow") {
			given.push("equal to its cost".to_string());
		}
		for trigger in triggers {
			given.push(format!("\"{}\"", capital(&trigger_text(trigger, false))));
		}
		for ability in activated {
			given.push(format!("\"{}\"", ability_text(ability, &[])));
		}
		let cant = prohibitions
			.iter()
			.map(|prohibition| act_text(prohibition.cant))
			.collect::<Vec<_>>()
			.join(" or ");
		if given.is_empty() {
			return match self.target(*target).as_str() {
				"me" => format!("I can't {cant}{when}"),
				"them" => format!("they can't {cant}{when}"),
				text => format!("{text} can't {cant}{when}"),
			};
		}
		let who = self.target(*target);
		// "a unit without [Temporary]" next to the keyword given would read as one list.
		let mut text = if who.ends_with(']') {
			format!("choose {who}: give it {}", given.join(" and "))
		} else {
			format!("give {who} {}", given.join(" and "))
		}
		.replace(" and equal to its cost", " equal to its cost");
		if let Some(amount) = amount {
			text.push_str(&format!(" equal to {}", self.equal(amount)));
		}
		text.push_str(when);
		if !cant.is_empty() {
			text.push_str(&format!(" and it can't {cant}{when}"));
		}
		text
	}

	fn token(&self, effect: &Effect) -> String {
		let Effect::Token {
			token,
			count,
			here,
			there,
			choose,
			ready,
			per,
			ready_first,
		} = effect
		else {
			return String::new();
		};
		let state = match ready {
			Some(true) => "ready ",
			Some(false) => "exhausted ",
			None => "",
		};
		let what = format!("{state}{}", token_words(token));
		let mut text = match count {
			1 => format!("play {}", with_article(&what)),
			count => format!("play {} {what}s", number_word(*count)),
		};
		if !token.keywords.is_empty() {
			text.push_str(&format!(" with {}", keyword_list(&token.keywords)));
		}
		if *here {
			text.push_str(&self.to_here());
		} else if *there {
			text.push_str(" there");
		} else if *choose {
			text.push_str(&format!(
				" to {} base or a battlefield {} control",
				self.your(),
				self.you()
			));
		} else if token.card_type == CardType::Unit {
			text.push_str(&format!(" to {} base", self.your()));
		}
		if let Some(per) = per {
			text.push_str(&format!(
				" for each {}",
				count_words(per, false, self.voice)
			));
		}
		if *ready_first > 0 {
			text.push_str(&format!(", then ready {ready_first} of them"));
		}
		text
	}

	fn dig(&mut self, effect: &Effect) -> String {
		let Effect::Dig {
			count,
			what,
			filter,
			may,
			take,
			rest,
			reveal,
			reduce,
			here,
			opponent,
			might_over_it,
			they_reveal: _,
		} = effect
		else {
			return String::new();
		};
		let deck = if *opponent {
			"each opponent's Main Deck".to_string()
		} else {
			format!("{} Main Deck", self.your())
		};
		let (verb, tail) = take_words(*take);
		let mut tail = tail.to_string();
		if *reduce > 0 {
			tail.push_str(&format!(", reducing its cost by {{{reduce}}}"));
		}
		if *here {
			tail.push_str(" (a unit may be played here)");
		}
		// "Banish the top card of your Main Deck.": nothing to look for.
		if *count == 1 && !may && !opponent && what.is_none() && filter.is_none() {
			return format!("{verb} the top card of {deck}{tail}");
		}
		let rest = match rest {
			DigRest::Recycle => "recycle",
			DigRest::Trash => "trash",
			DigRest::Top => "leave",
			DigRest::Banish => "banish",
			DigRest::Hand => "draw",
		};
		let back = if rest == "leave" { " on top" } else { "" };
		// "Reveal the top card of your Main Deck. If it's a gear, draw it. Otherwise, recycle it."
		if *count == 1 && !opponent {
			let look = if *reveal { "reveal" } else { "look at" };
			let you = if *may {
				format!("{} may ", self.you())
			} else {
				String::new()
			};
			let asked = if what.is_none() && filter.is_none() {
				String::new()
			} else {
				format!("if it's {}, ", card_words(*what, filter.as_ref()))
			};
			return format!(
				"{look} the top card of {deck}; {asked}{you}{verb} it{tail}; otherwise {rest} it{back}"
			);
		}
		let top = if *count == 1 {
			"card".to_string()
		} else {
			format!("{count} cards")
		};
		let mut which = if what.is_none() && filter.is_none() {
			"one of them".to_string()
		} else {
			card_words(*what, filter.as_ref())
		};
		if let Some(over) = might_over_it {
			which.push_str(&format!(" with Might up to {over} more than it had"));
		}
		if !(what.is_none() && filter.is_none()) {
			which.push_str(" from among them");
		}
		format!(
			"{} the top {top} of {deck}; {}{verb} {which}{tail}; {rest} the rest{back}",
			if *reveal || *opponent {
				"reveal"
			} else {
				"look at"
			},
			if *may {
				format!("{} may ", self.you())
			} else {
				String::new()
			},
		)
	}

	fn play(&mut self, effect: &Effect) -> String {
		let Effect::Play {
			target,
			cost,
			to_base,
			anywhere,
			reduce,
			recycle,
			same_place,
			or_base,
			to_yours,
			here,
			under,
		} = effect
		else {
			return String::new();
		};
		if let Some(under) = under {
			let less = self.equal(under);
			self.extra = Some(format!(
				" with less Might than {}",
				less.trim_start_matches("the Might ")
			));
		}
		let mut text = format!("play {}", self.target(*target));
		if *target == TargetKind::ME
			&& let Some(trash) = self.trash
		{
			text.push_str(&format!(" from {trash}"));
		}
		if *same_place {
			text.push_str(" to the same location");
			if *or_base {
				text.push_str(&format!(" or to {} base", self.your()));
			}
		} else if *to_base {
			text.push_str(" to base");
		} else if *anywhere {
			text.push_str(" to any battlefield");
		} else if *to_yours {
			text.push_str(&format!(" to a battlefield {} control", self.you()));
		} else if *here {
			text.push_str(&self.to_here());
		}
		text.push_str(&match cost {
			PlayCost::Pay
				if reduce.is_none()
					&& matches!(target.place, TargetPlace::Chosen | TargetPlace::Trash) =>
			{
				if self.many {
					", paying their costs".into()
				} else {
					", paying its cost".into()
				}
			}
			PlayCost::Pay => String::new(),
			PlayCost::Ignore if self.many => ", ignoring their costs".into(),
			PlayCost::Ignore => ", ignoring its cost".into(),
			PlayCost::IgnoreEnergy if self.many => ", ignoring their Energy costs".into(),
			PlayCost::IgnoreEnergy => format!(
				", ignoring its Energy cost ({} must still pay its Power cost)",
				self.you()
			),
			PlayCost::Power(_) | PlayCost::For { .. } => format!(" for {}", play_price(*cost)),
		});
		if let Some(reduce) = reduce {
			text.push_str(&format!(
				", reducing its Energy cost by {}",
				self.equal(reduce)
			));
		}
		if *recycle {
			text.push_str(", then recycle it");
		}
		text
	}

	/// " here", " there", or the battlefield it is when the source is not there.
	fn to_here(&self) -> String {
		match (self.voice.there, self.voice.place) {
			(true, _) => " there".into(),
			(_, true) => format!(" to {HERE}"),
			_ => " here".into(),
		}
	}

	fn put(&mut self, target: TargetKind, to: PutTo) -> String {
		if target == TargetKind::ME
			&& to == PutTo::Hand
			&& let Some(trash) = self.trash
		{
			return format!("return me from {trash} to {} hand", self.your());
		}
		// "Your hand" for a card of yours, not "its owner's".
		let from_hand = target.whose == Side::Friendly
			&& matches!(target.place, TargetPlace::Hand | TargetPlace::Trash);
		let what = self.target(target);
		let mine = target == TargetKind::ME;
		let owner = if mine {
			"my owner's"
		} else if from_hand {
			self.your()
		} else {
			self.owner()
		};
		match to {
			PutTo::Hand => {
				let hands = if self.many && !from_hand {
					"hands"
				} else {
					"hand"
				};
				format!("return {what} to {owner} {hands}")
			}
			PutTo::Base => format!("recall {what}"),
			PutTo::Trash => format!("put {what} into {owner} trash"),
			PutTo::Banishment | PutTo::BanishmentKept => format!("banish {what}"),
			PutTo::DeckTop => format!("put {what} on top of {owner} Main Deck"),
			PutTo::DeckTopOrBottom if from_hand => {
				format!("put {what} on the top or bottom of {owner} Main Deck")
			}
			PutTo::DeckTopOrBottom if !matches!(what.as_str(), "it" | "them") => {
				format!(
					"choose {what}: its owner places it on the top or bottom of their Main Deck"
				)
			}
			PutTo::DeckTopOrBottom => {
				format!("its owner places {what} on the top or bottom of their Main Deck")
			}
			PutTo::DeckBottom => format!("recycle {what}"),
			PutTo::ChampionZone => format!("put {what} in {owner} Champion Zone"),
		}
	}

	fn destination(&mut self, target: TargetKind, to: MoveTo) -> String {
		match to {
			MoveTo::Chosen if self.many => " to a single location".into(),
			MoveTo::Chosen => String::new(),
			MoveTo::Base if target == TargetKind::ME => " to my base".into(),
			MoveTo::Base => " to base".into(),
			MoveTo::Here => self.to_here(),
			MoveTo::There => " to that battlefield".into(),
			MoveTo::YourBattlefield => " to a battlefield you control".into(),
			MoveTo::WithYourUnits => " to a battlefield where you have units".into(),
			MoveTo::Open => " to an open battlefield".into(),
			MoveTo::Enemy => " to an occupied enemy battlefield".into(),
			MoveTo::WithAllies => " to a location where its controller has a unit".into(),
			MoveTo::First => " to the first unit's battlefield".into(),
			MoveTo::Outmatched => {
				" to an occupied enemy battlefield if my Might is greater than the total Might of enemy units there".into()
			}
			MoveTo::Battlefield if target.place == TargetPlace::Here => {
				" to a different battlefield".into()
			}
			MoveTo::Battlefield => " to a battlefield".into(),
			MoveTo::ToOrFromBase => " to or from base".into(),
			MoveTo::Paid => " to the location of the unit exhausted to pay".into(),
			MoveTo::WithIt => format!(" to where {} is", self.target(TargetKind::IT)),
		}
	}

	fn effect(&mut self, effect: &Effect) -> String {
		match effect {
			Effect::Deal { amount, target } => self.deal(amount, *target),
			Effect::Draw { count: 1 } => "draw a card".into(),
			Effect::Draw { count } => format!("draw {count} cards"),
			Effect::Stun { target } => format!("stun {}", self.target(*target)),
			Effect::KillSelf => "kill this".into(),
			Effect::BanishSelf => "banish this".into(),
			Effect::GainXp { amount } => format!("gain {amount} XP"),
			Effect::Predict {
				count: Amount::Fixed(1),
			} => format!(
				"predict (look at {your} top card, {you} may recycle it)",
				your = self.your(),
				you = self.you()
			),
			Effect::Predict {
				count: Amount::Fixed(count),
			} => format!(
				"predict {count} (look at {} top {count} cards, recycle any of them)",
				self.your()
			),
			Effect::Predict { count } => {
				let amount = self.equal(count);
				format!("predict as many cards as {amount}")
			}
			Effect::Choose { one, count, fresh } => {
				let how = match count {
					1 if *fresh => "choose one you haven't already chosen".to_string(),
					1 => "choose one".to_string(),
					2 => "choose two".to_string(),
					count => format!("choose {count}"),
				};
				format!("{how}: {}", self.one_of(one))
			}
			Effect::UnitsEnterReady => "your units enter ready this turn".into(),
			Effect::FreeHides => "you can hide ignoring costs this turn".into(),
			Effect::ReturnChampion => {
				"return your Chosen Champion from your trash to your Champion Zone, if it is empty"
					.into()
			}
			Effect::ConquerEffects => "activate the conquer effects of your units here".into(),
			Effect::CantPlay { spells, who } => format!(
				"{} can't play {} this turn",
				if *who == Side::Enemy {
					"opponents"
				} else {
					self.you()
				},
				if *spells { "spells" } else { "cards" }
			),
			Effect::Score { points } => format!("score {points} point{}", plural_s(*points)),
			Effect::Burn { count, unit } => {
				let mut text = format!(
					"burn {count} (top of {your} Main Deck to {your} trash)",
					your = self.your()
				);
				if let Some(unit) = unit {
					text.push_str(&format!(
						"; for each unit burned, {}",
						self.later().effect(unit)
					));
				}
				text
			}
			Effect::Might {
				amount,
				target,
				minimum,
			} => {
				let each = match self.number {
					Some(Number::Exactly(count) | Number::UpTo(count)) if count > 1 => "each ",
					_ => "",
				};
				format!(
					"give {} {each}{amount:+} Might this turn{}",
					self.target(*target),
					if *minimum > 0 {
						format!(", to a minimum of {minimum} Might")
					} else {
						String::new()
					}
				)
			}
			Effect::DoubleMight { target, of: None } => {
				format!("double {} this turn", self.of(*target, "Might"))
			}
			Effect::DoubleMight {
				target,
				of: Some(of),
			} => {
				// Chosen first, so named first.
				if !matches!(of.what, Chooses::Source | Chooses::Earlier | Chooses::First) {
					let named = self.target(*of);
					return format!(
						"choose {named}: give {} +Might equal to its Might this turn",
						self.target(*target)
					);
				}
				let of = self.of(*of, "Might");
				format!(
					"give {} +Might equal to {of} this turn",
					self.target(*target)
				)
			}
			Effect::Kill { target } => format!("kill {}", self.target(*target)),
			Effect::Disempower { target } => format!("disempower {}", self.target(*target)),
			Effect::BaseMight { amount, target } => {
				let base = self.of(*target, "base Might");
				let amount = self.equal(amount);
				format!("{base} becomes {amount} this turn")
			}
			Effect::Prevent { amount: 0, target } => format!(
				"prevent the next damage {} would be dealt this turn",
				match self.target(*target).as_str() {
					"me" => "I",
					text => text,
				}
			),
			Effect::Prevent { amount, target } => format!(
				"prevent the next {amount} damage to {} this turn",
				self.target(*target)
			),
			Effect::Heal { target } => format!("heal {}", self.target(*target)),
			Effect::TakeControl {
				target,
				stay: false,
			} => format!("take control of {} and recall it", self.target(*target)),
			Effect::TakeControl { target, stay: true } => {
				format!("take control of {}", self.target(*target))
			}
			Effect::ReturnControl { target } => {
				format!("lose control of {} and recall it", self.target(*target))
			}
			Effect::Exhaust { target } => format!("exhaust {}", self.target(*target)),
			Effect::InsteadOfDying { target, effect } => {
				let named = self.target(*target);
				let (lead, who) = match named.as_str() {
					"me" => (String::new(), "I"),
					"it" => (String::new(), "it"),
					"them" => (String::new(), "one of them"),
					_ => (format!("choose {named}: "), "it"),
				};
				self.many = false;
				format!(
					"{lead}the next time {who} would die this turn, {}{} instead",
					if matches!(**effect, Effect::Pay { .. }) {
						"you may "
					} else {
						""
					},
					self.effect(effect)
				)
			}
			Effect::Ready { target } => format!("ready {}", self.target(*target)),
			Effect::UnitGear { target } => format!(
				"{} becomes a unit gear with Might equal to its Energy cost until you choose another gear with me",
				self.target(*target)
			),
			Effect::Empower { target } => format!("empower {}", self.target(*target)),
			Effect::PlayAnywhere => {
				"the next unit you play this turn can be played to any battlefield".into()
			}
			Effect::PreventSpellDamage => "prevent all spell and ability damage this turn".into(),
			Effect::RecycleRunes { one: true } => format!("recycle one of {} runes", self.your()),
			Effect::RecycleRunes { one: false } => format!("recycle all {} runes", self.your()),
			Effect::DoubleDamage { target } => format!(
				"double all damage dealt to {} this turn",
				self.target(*target)
			),
			Effect::NextCostsLess {
				energy,
				power,
				play,
				this_turn,
				keywords,
			} => {
				let mut gains = Vec::new();
				if *energy > 0 || !power.is_empty() {
					gains.push(format!("costs {} less", cost_marks(*energy, power, &[])));
				}
				if !keywords.is_empty() {
					gains.push(format!("has {}", keyword_list(keywords)));
				}
				format!(
					"your next {}{} {}",
					play.map_or_else(|| "card".to_string(), |play| played_words(&play)),
					if *this_turn { " this turn" } else { "" },
					gains.join(" and ")
				)
			}
			Effect::Equip { target } => {
				self.said.push(*target);
				format!(
					"attach me to a unit you control{}",
					if target.place == TargetPlace::Here {
						" here"
					} else {
						""
					}
				)
			}
			Effect::DoubleKeyword { keyword, target } => format!(
				"double {} this turn",
				self.of(*target, &keyword_mark(*keyword))
			),
			Effect::GiveKeywords { .. } => self.give(effect),
			Effect::Where { filter, effect } => {
				self.filter = Some(*filter);
				let text = self.effect(effect);
				self.filter = None;
				text
			}
			Effect::May { effect } => {
				let text = self.effect(effect);
				if text.starts_with("if ") || text.starts_with("the ") {
					format!("{} may do this: {text}", self.you())
				} else {
					format!("{} may {text}", self.you())
				}
			}
			Effect::IfYouDo { action, effect, .. } => {
				let action = self.effect(action);
				format!("{action}; if {} do, {}", self.you(), self.effect(effect))
			}
			Effect::UpTo {
				count,
				same_location,
				total_might,
				each_location,
				effect,
			} => {
				let at_battlefield = effect
					.slots()
					.first()
					.is_some_and(|slot| slot.kind.place == TargetPlace::Battlefield);
				self.last = total_might.map(|most| format!(" with total Might {most} or less"));
				self.at = if *each_location {
					Some(" at each location".into())
				} else if total_might.is_some() && at_battlefield {
					Some(" at one battlefield".into())
				} else if *same_location && *count > 1 {
					Some(if at_battlefield {
						" at the same battlefield".into()
					} else {
						" at the same location".into()
					})
				} else {
					None
				};
				let number = if *each_location { 1 } else { *count };
				self.up_to(effect, Number::UpTo(number))
			}
			Effect::Times { count, effect } => self.times(count, effect),
			Effect::Pay {
				energy,
				power,
				exhaust,
				xp,
				effect,
			} => {
				// "Pay any amount": the amount this one pays.
				let paid = self.paid.replace(energy + power.len() as u32);
				let effect = self.effect(effect);
				self.paid = paid;
				paid_for(&price(*energy, power, *xp, *exhaust), &effect)
			}
			Effect::MightTo { target, from } => {
				let might = self.of(*target, "Might");
				format!("increase {might} to {} this turn", self.of(*from, "Might"))
			}
			Effect::KillWeaker { than, target } => {
				let than = self.target(*than);
				self.extra = Some(" with less Might than it".into());
				format!("choose {than}: kill {}", self.target(*target))
			}
			Effect::TakeSpell { target } => format!(
				"gain control of {} (you may make new choices for it)",
				self.target(*target)
			),
			Effect::PayOr {
				energy,
				power,
				xp,
				effect,
				otherwise,
			} => {
				let cost = price(*energy, power, *xp, false);
				let mut other = self.clone();
				let first = self.effect(effect);
				// "You may pay [Order] to ready it.": nothing otherwise.
				if does_nothing(otherwise) {
					return format!("{} may {}", self.you(), paid_for(&cost, &first));
				}
				if let Some(slot) = effect.slots().first() {
					other.named = Some(slot.kind);
				}
				format!(
					"{you} may {cost}; if {you} do, {first}; otherwise {}",
					other.effect(otherwise),
					you = self.you()
				)
			}
			Effect::Counter {
				target,
				to_hand,
				unless_pays,
				chooses,
			} => {
				let lead = match chooses {
					Some(first) => {
						let first = self.target(*first);
						self.extra = Some(" that chooses it and no other friendly unit".into());
						format!("choose {first}: ")
					}
					None => String::new(),
				};
				// "A spell or ability that chooses it": the chosen unit says it already.
				let target = match (chooses, target.what) {
					(Some(_), Chooses::SpellOrAbilityOnFriendly) => format!(
						"an enemy spell or ability{}",
						self.extra.take().unwrap_or_default()
					),
					_ => self.target(*target),
				};
				format!(
					"{lead}counter {target}{}{}",
					if *unless_pays > 0 {
						format!(" unless its controller pays {{{unless_pays}}}")
					} else {
						String::new()
					},
					if *to_hand {
						" and return it to its owner's hand"
					} else {
						""
					}
				)
			}
			Effect::SwapMight { target } => format!(
				"swap the Mights of {} this turn",
				phrase(
					*target,
					&[],
					&self.filter.take().unwrap_or_default(),
					Number::Exactly(2),
					self.voice,
					Some(" at the same battlefield")
				)
			),
			Effect::Attach {
				target,
				to,
				or_detach,
			} => {
				let what = self.target(*target);
				let to = self.target(*to);
				format!(
					"attach {what} to {to}{}",
					if *or_detach {
						", or detach it if it's attached there"
					} else {
						""
					}
				)
			}
			Effect::Trade { target, other } => {
				// Both named before: "they".
				if target.what == Chooses::First && other.what == Chooses::Earlier {
					return "they deal damage equal to their Mights to each other".into();
				}
				// "Choose two units. They deal damage …": one is not told from the other.
				if target == other && target.whose == Side::Any && self.said.is_empty() {
					self.said.extend([*target, *other]);
					return format!(
						"two {} deal damage equal to their Mights to each other",
						phrase(
							*target,
							&[],
							&self.filter.take().unwrap_or_default(),
							Number::Many,
							self.voice,
							None
						)
					);
				}
				// The unit just moved, and "another enemy unit at its destination".
				let joined = other.what == Chooses::Earlier;
				let (target, other) = if other.what == Chooses::Earlier {
					(other, target)
				} else {
					(target, other)
				};
				let one = match self.target(*target).as_str() {
					"me" => "I".to_string(),
					text => text.to_string(),
				};
				if joined {
					self.another = true;
					self.at = Some(" at its destination".into());
				}
				let two = self.target(*other);
				if joined {
					self.at = None;
				}
				format!("{one} and {two} deal damage equal to their Mights to each other")
			}
			Effect::SwapPlaces {
				target,
				other: Some(other),
				either,
			} => {
				let one = self.target(*target);
				self.at = Some(" at a different location".into());
				let two = self.target(*other);
				self.at = None;
				format!(
					"choose {one} and {two}; {}move each to the other's location",
					either
						.map(|keyword| format!("if one of them has {}, ", keyword_mark(keyword)))
						.unwrap_or_default()
				)
			}
			Effect::SwapPlaces { target, .. } => {
				// "A Shadow Clone you control": I am not one.
				let mut target = *target;
				target.other &= self.filter.is_none_or(|filter| filter.tag.is_none());
				format!("swap places with {}", self.target(target))
			}
			Effect::Move { target, to } => {
				let mut what = self.target(*target);
				// The unit exhausted to pay stays where it is.
				if *to == MoveTo::Paid {
					what = what.replacen("a friendly ", "a different friendly ", 1);
				}
				// The only one named before is "it".
				let place = if *to == MoveTo::First && self.said.len() <= 2 {
					" to its battlefield".to_string()
				} else {
					self.destination(*target, *to)
				};
				self.moved |= matches!(
					to,
					MoveTo::Chosen
						| MoveTo::Battlefield
						| MoveTo::Open
						| MoveTo::Enemy
						| MoveTo::YourBattlefield
						| MoveTo::WithYourUnits
				);
				self.voice.there |= self.moved;
				format!("move {what}{place}")
			}
			Effect::ItsController { effect, owner } => {
				let who = if *owner { "owner" } else { "controller" };
				// "For each, its owner plays that unit back".
				let whose = match self.it.take() {
					_ if self.group.is_some() => "each one's".to_string(),
					Some(it) => format!("{it}'s"),
					None => "its".to_string(),
				};
				let mut words = self.they();
				if self.group.is_some() {
					words.known = true;
					words.many = true;
				}
				done_by(&format!("{whose} {who}"), &words.effect(effect))
			}
			Effect::Combatants { effect } => done_by(
				"the attacker and defender each",
				&self.they().effect(effect),
			),
			Effect::AtBattlefield {
				with_your_units,
				apart,
				enemy,
				effect,
			} => {
				let there = std::mem::replace(&mut self.voice.there, true);
				let lead = if self.moved && !apart {
					String::new()
				} else {
					format!(
						"choose {}{}: ",
						if *enemy {
							"an occupied enemy battlefield"
						} else {
							"a battlefield"
						},
						if *with_your_units {
							" where you have units"
						} else {
							""
						}
					)
				};
				let text = self.effect(effect);
				self.voice.there = there;
				// "Choose a friendly unit and a battlefield".
				if !lead.is_empty()
					&& let Some((first, rest)) = text.split_once(": ")
					&& let Some(first) = first.strip_prefix("choose ")
					&& !first.contains([';', ','])
				{
					let place = lead.trim_start_matches("choose ");
					return format!("choose {first} and {place}{rest}");
				}
				format!("{lead}{text}")
			}
			Effect::EachPlayer {
				effect,
				from_next,
				opponents,
			} => {
				let mut words = self.they();
				words.number = self.number.take();
				let who = match (from_next, opponents) {
					(_, true) => "each opponent",
					(true, _) => "starting with the next player, each player",
					_ => "each player",
				};
				done_by(who, &words.effect(effect))
			}
			Effect::ChooseOnResolve { effect } => {
				let mut words = self.later();
				words.voice = self.voice;
				words.extra = self.extra.take();
				words.number = self.number.take();
				words.said.clone_from(&self.said);
				words.moved = self.moved;
				let text = words.effect(effect);
				self.known = words.known;
				self.many = words.many;
				text
			}
			Effect::SpendBuff => "spend a buff".into(),
			Effect::DiscardCard { target } => format!("discard {}", self.target(*target)),
			Effect::SameBattlefield { effect } => {
				self.together = true;
				let text = self.effect(effect);
				self.together = false;
				text
			}
			// "This combat" in place of the instruction's own "this turn".
			Effect::ThisCombat { effect } => {
				let text = self.effect(effect);
				format!(
					"{} this combat",
					text.strip_suffix(" this turn").unwrap_or(&text)
				)
			}
			Effect::MightFrom {
				target,
				from,
				value,
			} => {
				let of = match self.target(*from).as_str() {
					"it" => "that card's".to_string(),
					text => format!("{text}'s"),
				};
				format!(
					"give {} +Might equal to {of} {} this turn",
					self.target(*target),
					match value {
						ShownValue::Might => "Might",
						ShownValue::Power => "Power cost",
						ShownValue::Energy => "Energy cost",
					}
				)
			}
			Effect::Detach {
				target,
				may,
				to_me: true,
			} => format!(
				"{}attach one of {} to me",
				if *may { "you may " } else { "" },
				self.of(*target, "Equipment")
			),
			// "If it's an Equipment, you may detach it."
			Effect::Detach { target, may, .. } if self.equipment => format!(
				"{}detach {}",
				if *may { "you may " } else { "" },
				self.target(*target)
			),
			Effect::Detach { target, may, .. } => format!(
				"{}detach an Equipment from {}",
				if *may { "you may " } else { "" },
				self.target(*target)
			),
			Effect::BuffsGiveMore { amount } => {
				format!("buffs give an additional +{amount} Might to friendly units this turn")
			}
			Effect::ChosenPlayer { side, effect } => {
				let mut words = self.clone();
				words.voice.theirs = true;
				let text = done_by("they", &words.effect(effect));
				self.shown = words.shown;
				// The one chosen before.
				if std::mem::replace(&mut self.player, true) {
					return text;
				}
				let who = match side {
					Side::Enemy => "an opponent",
					Side::Friendly => "yourself",
					Side::Any => "a player",
				};
				format!("choose {who}; {text}")
			}
			Effect::If {
				condition,
				effect,
				otherwise,
			} => self.branches(effect, condition, otherwise.as_deref()),
			Effect::Weaponmaster { .. } => {
				"you may equip one of your Equipment to me for [Rainbow] less".into()
			}
			Effect::RevealHand {
				again,
				what,
				may,
				take,
				filter,
			} => {
				// Revealed by an instruction before: the choice alone.
				let again = *again || self.shown && take.is_some();
				self.shown = true;
				let mut text = String::from(if again { "" } else { "reveal their hand" });
				if let Some(take) = take {
					let (verb, tail) = match take {
						DigTake::Hand => ("keep", ""),
						// "They play that unit to that battlefield".
						DigTake::OwnerPlays if self.voice.there => {
							("play", " there, ignoring its costs")
						}
						take => take_words(*take),
					};
					text += &format!(
						"{}you {}choose {} from {}; {} {verb} it{tail}",
						if again { "" } else { "; " },
						if *may { "may " } else { "" },
						card_words(*what, filter.as_ref()),
						if again { "their hand" } else { "it" },
						match take {
							DigTake::Recycle
							| DigTake::Discard
							| DigTake::OwnerPlays
							| DigTake::Hand
							| DigTake::Top => "they",
							_ => "you",
						}
					);
				}
				text
			}
			Effect::LookFacedown => "you can look at their facedown cards".into(),
			Effect::ExtraTurn => "take a turn after this one".into(),
			Effect::WinGame => "win the game".into(),
			Effect::ReadyRunes { count: None, .. } => format!("ready {} runes", self.your()),
			Effect::ReadyLegend => format!("ready {} legend", self.your()),
			Effect::ExhaustLegend => format!("exhaust {} legend", self.your()),
			Effect::RevealUntil { what } => format!(
				"reveal cards from the top of {} Main Deck until {} reveal {}; play it, ignoring \
				 its cost, and recycle the rest",
				self.your(),
				self.you(),
				with_article(noun(*what, false))
			),
			Effect::Spare { target } => format!("keep {}", self.target(*target)),
			Effect::TheRest { recycle: false } => "kill the rest".into(),
			Effect::TheRest { recycle: true } => "recycle the rest".into(),
			Effect::ChooseLegend => "add one of your other legends to your Legend Zone while this \
				is on the board"
				.into(),
			Effect::AddLegend { card } => format!(
				"add the legend {} to your Legend Zone while this is on the board",
				self.name_of(card)
					.unwrap_or_else(|| card.0.rsplit(':').next().unwrap_or(&card.0))
			),
			// "Deal 6 to it unless its controller has you draw 2."
			Effect::Picks {
				by: Side::Enemy,
				one,
			} if one.len() == 2 && !one[0].slots().is_empty() && one[1].slots().is_empty() => {
				let first = self.effect(&one[0]);
				format!(
					"{first} unless its controller has you {}",
					self.effect(&one[1])
				)
			}
			Effect::Picks {
				by: Side::Enemy,
				one,
			} => format!(
				"an opponent chooses one: {}",
				one.iter()
					.map(|effect| self.clone().picked(effect, "they", "you"))
					.collect::<Vec<_>>()
					.join("; or ")
			),
			Effect::Picks { one, .. } => format!("choose one: {}", self.one_of(one)),
			Effect::PayAny { power, effect } => {
				let text = self.effect(effect);
				paid_for(
					&format!(
						"pay any amount of {}",
						if *power { "[Rainbow]" } else { "Energy" }
					),
					&text,
				)
			}
			Effect::Guess { what } => format!(
				"reveal the top card of your Main Deck; if it's a {}, recycle it; otherwise draw it",
				noun(*what, false)
			),
			Effect::RevealTop { count, filter } => {
				self.revealed = filter.map(|filter| limits(&filter).join(" and "));
				format!(
					"reveal the top {count} cards of {} Main Deck, then recycle them",
					self.your()
				)
			}
			Effect::RevealContest => "each player reveals the top card of their Main Deck; if \
				yours has the lowest Energy cost, draw it; recycle the rest"
				.into(),
			Effect::RevealRune { cases } => format!(
				"reveal the top rune of your Rune Deck and recycle it; by its domain: {}",
				cases
					.iter()
					.map(|case| format!("{:?}: {}", case.domain, self.clone().effect(&case.effect)))
					.collect::<Vec<_>>()
					.join("; ")
			),
			Effect::MightBy { target, amount } => {
				// What "its" is has a name: before the target, which would be "it" after.
				let known = self.it.is_some().then(|| self.equal(amount));
				let who = self.target(*target);
				let equal = known.unwrap_or_else(|| self.equal(amount));
				format!("give {who} +Might equal to {equal} this turn")
			}
			Effect::Replay { cost, by_target } => format!(
				"{} may play this again{}",
				if *by_target {
					"its controller"
				} else {
					self.you()
				},
				match cost {
					PlayCost::Pay => " from the trash".to_string(),
					PlayCost::Ignore => " from the trash, ignoring its cost".to_string(),
					PlayCost::IgnoreEnergy => {
						" from the trash, ignoring its Energy cost".to_string()
					}
					cost => format!(" from the trash for {}", play_price(*cost)),
				}
			),
			Effect::PickUp { tags } => format!(
				"put a {} unit you own into your hand from your Champion Zone or the board",
				tags.join(" or ")
			),
			Effect::RemoveBuff { target } => {
				if let Some(filter) = &mut self.filter {
					filter.buffed = false;
				}
				format!("spend {}", self.of(*target, "buff"))
			}
			Effect::ReplaceBattlefield { target, with } => {
				let what = match self.target(*target).as_str() {
					"me" => "this battlefield".to_string(),
					text => text.to_string(),
				};
				match with {
					Some(with) => match self.name_of(with) {
						Some(name) => format!("replace {what} with a {name} battlefield token"),
						None => format!("replace {what} with a battlefield token"),
					},
					None => format!("replace {what} with the battlefield it replaced"),
				}
			}
			Effect::Borrow { target } => format!(
				"move {} to your base; you control it until I leave the board; if it's an Equipment, attach \
				 it to me",
				self.target(*target)
			),
			Effect::BecomeCopy { of, attached } => {
				// "Choose another friendly unit": not the equipped one.
				if *attached && self.said.is_empty() {
					self.said.push(TargetKind::FRIENDLY_UNIT);
				}
				let it = match (&self.token, self.it.take()) {
					_ if *attached => "the equipped unit".to_string(),
					(Some(token), _) => format!("the {token}"),
					(None, Some(it)) => it,
					(None, None) => "it".to_string(),
				};
				let text = format!("{it} becomes a copy of {}", self.target(*of));
				// What follows is about the copy, not about the unit copied.
				if it != "it" && !*attached {
					self.it = Some(it);
				}
				text
			}
			Effect::ReadyRunes {
				count: Some(count),
				up_to: true,
				..
			} => format!("ready up to {count} rune{}", plural_s(*count)),
			Effect::ReadyRunes { domains, .. } if !domains.is_empty() => {
				let mut kinds: Vec<(Domain, u32)> = Vec::new();
				for domain in domains {
					match kinds.iter_mut().find(|(kind, _)| kind == domain) {
						Some((_, count)) => *count += 1,
						None => kinds.push((*domain, 1)),
					}
				}
				let runes: Vec<String> = kinds
					.iter()
					.map(|(kind, count)| format!("{count} {kind:?} rune{}", plural_s(*count)))
					.collect();
				format!("ready {}", runes.join(" and "))
			}
			Effect::ReadyRunes { count: Some(1), .. } => "ready a rune".into(),
			Effect::ReadyRunes {
				count: Some(count), ..
			} => format!("ready {count} runes"),
			Effect::DoThis { effect, optional } => {
				let text = self.later().effect(effect);
				if *optional {
					format!("{} may do this: {text}", self.you())
				} else {
					format!("do this: {text}")
				}
			}
			Effect::AtEndOfTurn { effect } => {
				format!("at the end of this turn, {}", self.later().effect(effect))
			}
			Effect::BanishWithMe { at, effect } => {
				let it = self.target(TargetKind::IT);
				let now = self
					.banished
					.map_or_else(String::new, |now| format!(" ({now} now)"));
				format!(
					"banish {it} with me; when {at} are banished with me{now}, put each in its \
					 trash, then {}",
					self.later().effect(effect)
				)
			}
			Effect::Later {
				at,
				play,
				times,
				effect,
			} => {
				let mut words = self.later();
				words.known = true;
				let when = match at {
					Moment::MainPhase => "at the start of your next Main Phase".to_string(),
					Moment::YouPlay => format!(
						"{}time{} you play {} this turn",
						match times {
							1 => "the next ".to_string(),
							// "When a friendly unit is played this turn": every time.
							times if *times >= ANY_NUMBER => "each ".to_string(),
							times => format!("the next {} ", number_word(*times)),
						},
						if *times >= ANY_NUMBER {
							""
						} else {
							plural_s(*times)
						},
						play.map_or_else(
							|| "a card".to_string(),
							|play| with_article(&played_words(&play))
						)
					),
					Moment::UnitDamaged => "each time a unit takes damage this turn".into(),
					Moment::ItDies => format!("when {} dies this turn", words.named_it()),
					Moment::ItWinsCombat => {
						format!("when {} wins a combat this turn", words.named_it())
					}
					Moment::ItDamaged => {
						format!("the next time {} takes damage this turn", words.named_it())
					}
				};
				words.many = false;
				format!("{when}, {}", words.effect(effect))
			}
			Effect::IfKillsIt { effect } => {
				format!("if this kills it, {}", self.later().effect(effect))
			}
			Effect::Split {
				from,
				target,
				per_kill,
				amount,
				or_none,
			} => {
				let mine = *from == TargetKind::ME;
				let dealer = if mine {
					String::new()
				} else {
					self.target(*from)
				};
				let among = phrase(
					*target,
					&[],
					&self.filter.take().unwrap_or_default(),
					Number::Many,
					self.voice,
					None,
				);
				let among = match or_none {
					true => format!("any number of {among}"),
					false => among,
				};
				let mut text = match (amount, mine) {
					(Some(amount), true) => format!("deal {amount} damage split among {among}"),
					(None, true) => {
						format!("deal damage equal to my Might split among {among}")
					}
					(Some(amount), false) => {
						format!("{dealer} deals {amount} damage split among {among}")
					}
					(None, false) => {
						format!("{dealer} deals damage equal to its Might split among {among}")
					}
				};
				if let Some(effect) = per_kill {
					text.push_str(&format!(
						"; for each unit this kills, {}",
						self.later().effect(effect)
					));
				}
				text
			}
			Effect::Dig { .. } => self.dig(effect),
			Effect::Play { .. } => self.play(effect),
			Effect::Put { target, to } => self.put(*target, *to),
			Effect::Each {
				group,
				effect,
				weaker_than,
			} => {
				let lead = match weaker_than {
					Some(than) => {
						let chosen = self.named == Some(*than);
						let than = self.target(*than);
						if chosen {
							self.extra = Some(format!(" with less Might than {than}"));
							String::new()
						} else {
							self.extra = Some(" with less Might than it".into());
							format!("choose {than}: ")
						}
					}
					None => String::new(),
				};
				let mut words = self.clone();
				words.group = Some(group.clone());
				words.many = false;
				let text = words.effect(effect);
				self.extra = None;
				self.said = words.said;
				self.named = words.named;
				format!("{lead}{text}")
			}
			Effect::Token { .. } => {
				let text = self.token(effect);
				self.known = true;
				if let Effect::Token { token, count, .. } = effect {
					self.many = *count > 1;
					self.token = (*count == 1).then(|| token.name.clone());
				}
				text
			}
			Effect::Add {
				energy,
				power,
				only,
			} => format!(
				"add {}{}",
				cost_marks(*energy, power, &[]),
				match only {
					Some(AddOnly::Spells) => " (only to play spells)",
					Some(AddOnly::Gear) => " (only to play gear or use gear abilities)",
					Some(AddOnly::Showdowns) => " (only during showdowns)",
					Some(AddOnly::UnitsOrGear) => " (only to play units or gear)",
					Some(AddOnly::Units) => " (only to play units or use units' abilities)",
					None => "",
				}
			),
			Effect::GiveBuff { target } => format!("buff {} (+1 Might)", self.target(*target)),
			Effect::Channel { count, exhausted } => format!(
				"channel {count} rune{}{}",
				plural_s(*count),
				if *exhausted { " exhausted" } else { "" }
			),
			Effect::Discard { count: 1 } => "discard a card".into(),
			// "Discard your hand": more than a hand holds.
			Effect::Discard { count } if *count >= 20 => format!("discard {} hand", self.your()),
			Effect::Discard { count } => format!("discard {count} cards"),
			Effect::Then { steps } if steps.is_empty() => "nothing".into(),
			Effect::Then { steps } => self.sequence(steps),
		}
	}

	fn name_of(&self, card: &CardId) -> Option<&str> {
		self.names
			.iter()
			.find(|(id, _)| id == card)
			.map(|(_, name)| name.as_str())
	}

	/// Instructions one after the other.
	fn sequence(&mut self, steps: &[Effect]) -> String {
		// "If you paid the additional cost, give the friendly unit +2 Might": the target comes
		// after it, and is named here.
		if let Some(Effect::If {
			condition: Condition::Is(Check::PaidAdditional),
			effect,
			..
		}) = steps.first()
			&& effect.target_kind() == Some(TargetKind::IT)
			&& self.said.is_empty()
			&& !self.known
			&& let Some(lead) = steps[1..].iter().flat_map(Effect::slots).next()
		{
			self.it = Some(self.clone().target(lead.kind));
			self.named = Some(lead.kind);
		}
		let mut text = String::new();
		let mut at = 0;
		while let Some(step) = steps.get(at) {
			let (said, taken) = match (step, steps.get(at + 1)) {
				// "Take control of it, exhaust it, and recall it."
				(
					Effect::TakeControl {
						target,
						stay: false,
					},
					Some(Effect::Exhaust {
						target: TargetKind::IT,
					}),
				) => (
					format!(
						"take control of {}, exhaust it, and recall it",
						self.target(*target)
					),
					2,
				),
				// "If it's a unit, draw it. Otherwise, put it in your trash and give me +2 Might."
				(
					Effect::Dig { count: 1, .. },
					Some(Effect::If {
						condition: Condition::Not { not },
						effect,
						otherwise: None,
					}),
				) if matches!(&**not, Condition::Is(Check::Dug { tags }) if tags.is_empty()) => {
					let seen = self.effect(step);
					(format!("{seen} and {}", self.effect(effect)), 2)
				}
				// "Give a unit +2 Might this turn. If this is [Empowered], +4 instead."
				(
					Effect::Might {
						amount, minimum: 0, ..
					},
					Some(Effect::If {
						condition: condition @ Condition::Is(Check::Empowered { who: Subject::Me }),
						effect,
						otherwise: None,
					}),
				) if matches!(
					&**effect,
					Effect::Might {
						target: TargetKind::IT,
						minimum: 0,
						..
					}
				) =>
				{
					let Effect::Might { amount: more, .. } = &**effect else {
						unreachable!("matched above")
					};
					(
						format!(
							"{} ({:+} instead if {})",
							self.effect(step),
							amount + more,
							condition_words(condition, self.voice)
						),
						2,
					)
				}
				_ => match repeated(&steps[at..]) {
					Some((once, number)) => {
						self.number = Some(number);
						let count = match number {
							Number::Exactly(count) | Number::UpTo(count) => count as usize,
							_ => 1,
						};
						(self.effect(once), count)
					}
					None => (self.effect(step), 1),
				},
			};
			let every_time = at > 0
				&& matches!(&steps[at - 1], Effect::Later { times, .. } if *times >= ANY_NUMBER);
			if every_time {
				// Done once, now: not part of what happens each time.
				text.push_str(". ");
				text.push_str(&capital(&said));
			} else {
				if at > 0 {
					text.push_str(", then ");
				}
				text.push_str(&said);
			}
			at += taken;
		}
		text
	}

	fn times(&mut self, count: &Amount, effect: &Effect) -> String {
		match count {
			// "Recycle 3 cards from your trash", "each player keeps 2 of their units".
			Amount::Fixed(count)
				if matches!(effect, Effect::Put { .. })
					|| matches!(effect, Effect::EachPlayer { effect, .. }
						if matches!(&**effect, Effect::Spare { .. })) =>
			{
				self.number = Some(Number::Exactly(*count));
				self.effect(effect)
			}
			Amount::Fixed(1) => self.effect(effect),
			// "Play 2 Bomb tokens".
			Amount::Fixed(count) if matches!(effect, Effect::Token { count: 1, .. }) => {
				let mut all = effect.clone();
				if let Effect::Token { count: each, .. } = &mut all {
					*each = *count;
				}
				self.effect(&all)
			}
			Amount::Fixed(count) => {
				let text = self.effect(effect);
				// The card's own reminder: each time may choose the same one or not.
				let several = if self.said.is_empty() {
					""
				} else {
					" (you can choose different units)"
				};
				format!("do this {count} times: {text}{several}")
			}
			Amount::Count(Count::CardsInHand) if matches!(effect, Effect::Discard { count: 1 }) => {
				format!("discard {} hand", self.your())
			}
			// "[Add] that much [Rainbow]."
			Amount::Count(Count::Paid) => {
				if let Effect::Add {
					energy,
					power,
					only,
				} = effect
				{
					let Some(paid) = self.paid else {
						let what = if *energy > 0 {
							"Energy".to_string()
						} else {
							cost_marks(0, power, &[])
						};
						return format!("add that much {what}");
					};
					return self.effect(&Effect::Add {
						energy: energy * paid,
						power: power.repeat(paid as usize),
						only: *only,
					});
				}
				self.number = Some(Number::ThatMany);
				let text = self.effect(effect);
				if self.number.take().is_some() {
					return format!("{text}, once for each paid");
				}
				text
			}
			Amount::Count(count) => {
				let text = self.effect(effect);
				format!("{text} for each {}", self.counted(count))
			}
			Amount::Plus { plus, count } => {
				let text = self.effect(effect);
				format!(
					"{text}, {plus} times and once more for each {}",
					count_words(count, false, self.voice)
				)
			}
			amount => {
				let text = self.effect(effect);
				format!("{text}, as many times as {}", self.equal(amount))
			}
		}
	}
}

/// The same instruction several times, each on another target: it and how many targets.
fn repeated(steps: &[Effect]) -> Option<(&Effect, Number)> {
	let first = steps.first()?;
	let count = steps.iter().take_while(|step| *step == first).count();
	let (once, number) = match first {
		Effect::May { effect } => (&**effect, Number::UpTo(count as u32)),
		step => (step, Number::Exactly(count as u32)),
	};
	let alike = matches!(
		once,
		Effect::Kill { .. }
			| Effect::Ready { .. }
			| Effect::Deal {
				amount: Amount::Fixed(_),
				..
			}
			| Effect::Might { .. }
			| Effect::Stun { .. }
	);
	(count > 1 && alike && once.slots().len() == 1).then_some((once, number))
}

/// "1 Might Recruit unit token", "Gold gear token".
fn token_words(token: &TokenSpec) -> String {
	match token.card_type {
		CardType::Unit => format!("{} Might {} unit token", token.might, token.name),
		_ => format!("{} gear token", token.name),
	}
}

/// "[Order]", "{1}[Fury][Fury]": what a card is played for instead of its cost.
fn play_price(cost: PlayCost) -> String {
	match cost {
		PlayCost::Power(power) => cost_marks(0, &[power], &[]),
		PlayCost::For {
			energy,
			power,
			symbols,
		} => cost_marks(energy, &vec![power; symbols as usize], &[]),
		_ => String::new(),
	}
}

/// What a play filter lets pass, as a noun: "spell", "unit from face down".
pub(super) fn played_words(filter: &PlayFilter) -> String {
	let mut text = match filter.card_type {
		Some(card_type) => type_noun(card_type),
		None if filter.permanent => "unit or gear".into(),
		None => "card".into(),
	};
	if let Some(keyword) = filter.keyword {
		text.push_str(&format!(" with {}", keyword_mark(keyword)));
	}
	if let Some(energy) = filter.min_energy {
		text.push_str(&format!(" that costs {{{energy}}} or more"));
	}
	if let Some(energy) = filter.max_energy {
		text.push_str(&format!(" that costs {{{energy}}} or less"));
	}
	if let Some(power) = filter.min_power {
		text.push_str(&format!(
			" with Power cost {} or more",
			"[Rainbow]".repeat(power as usize)
		));
	}
	text
}

/// "Your non-token units cost {1} more to play".
fn cost_change_text(change: &crate::cards::CostChange) -> String {
	let group = TargetKind::new(
		change.what.unwrap_or(Chooses::Card),
		Side::Any,
		TargetPlace::Board,
		false,
	);
	let what = phrase(
		group,
		&[],
		&change.filter,
		Number::Many,
		Voice::default(),
		None,
	);
	let whose = match change.whose {
		Side::Friendly => "your ",
		Side::Enemy => "opponents' ",
		Side::Any => "",
	};
	let amount = cost_marks(
		change.energy.unsigned_abs(),
		&vec![Power::Any; change.power.unsigned_abs() as usize],
		&[],
	);
	let more = if change.energy + change.power < 0 {
		"less"
	} else {
		"more"
	};
	match change.of {
		CostOf::Play => format!("{whose}{what} cost {amount} {more} to play"),
		_ => format!("costs are {amount} {more}"),
	}
}

/// "Other friendly units here have +1 Might, [Assault]", "I have +2 Might".
pub fn aura_text(aura: &crate::cards::Aura) -> String {
	let who = if aura.to.is_me() {
		"I".to_string()
	} else {
		capital(group_text(&aura.to).trim_start_matches("all "))
	};
	let mut gains = Vec::new();
	if aura.grant.might > 0 {
		gains.push(format!("+{} Might", aura.grant.might));
	}
	if !aura.grant.keywords.is_empty() {
		gains.push(keyword_list(&aura.grant.keywords));
	}
	format!("{who} have {}", gains.join(", "))
}
