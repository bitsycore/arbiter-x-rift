//! What a target or a group is, in words, with its limits: "a friendly unit without
//! [Temporary]", "up to 2 other friendly units", "all enemy units there".

use super::*;
use crate::cards::{Keyword, TargetFilter};

/// How many, and so how the words start and whether they are plural.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Number {
	/// "a unit", "another unit".
	One,
	/// "up to 2 units", "any number of units".
	UpTo(u32),
	/// "2 units".
	Exactly(u32),
	/// "that many units".
	ThatMany,
	/// "all units".
	All,
	/// "unit", as after "for each".
	Bare,
	/// "units", as after "3 or more".
	Many,
}

impl Number {
	pub(super) fn is_plural(self) -> bool {
		!matches!(
			self,
			Number::One | Number::Bare | Number::UpTo(1) | Number::Exactly(1)
		)
	}
}

/// A count this high is "any number" on the card.
pub(super) const ANY_NUMBER: u32 = 6;

/// `text` with a capital first letter.
pub(super) fn capital(text: &str) -> String {
	let mut letters = text.chars();
	letters
		.next()
		.map(|first| first.to_uppercase().chain(letters).collect())
		.unwrap_or_default()
}

/// "a unit", "an enemy unit", "an [Empowered] unit".
pub(super) fn with_article(words: &str) -> String {
	let start = words.trim_start_matches('[').to_lowercase();
	let vowel = start.starts_with(['a', 'e', 'i', 'o', 'u']) && !start.starts_with("unit");
	format!("{} {words}", if vowel { "an" } else { "a" })
}

/// "Fury or Calm", "Bird, Cat or Dog".
pub(super) fn or_list(words: &[&str]) -> String {
	match words {
		[] => String::new(),
		[one] => (*one).to_string(),
		[before @ .., last] => format!("{} or {last}", before.join(", ")),
	}
}

/// A keyword as cards print it: `[Quick-Draw]`.
pub(super) fn keyword_mark(keyword: Keyword) -> String {
	match keyword.printed() {
		Some(name) => format!("[{name}]"),
		None => format!("[{}]", capital(keyword.name())),
	}
}

/// What kind of thing a target is: "unit", "units or gear".
pub(super) fn noun(what: Chooses, plural: bool) -> &'static str {
	match (what, plural) {
		(Chooses::Unit | Chooses::First, false) => "unit",
		(Chooses::Unit | Chooses::First, true) => "units",
		(Chooses::Gear, _) => "gear",
		(Chooses::UnitOrGear, false) => "unit or gear",
		(Chooses::UnitOrGear, true) => "units or gear",
		(Chooses::Rune, false) => "rune",
		(Chooses::Rune, true) => "runes",
		(Chooses::Permanent, false) => "unit, gear or rune",
		(Chooses::Permanent, true) => "units, gear or runes",
		(Chooses::Something, false) => "unit, gear, rune or legend",
		(Chooses::Something, true) => "units, gear, runes or legends",
		(Chooses::LegendUnitOrGear, false) => "legend, unit or gear",
		(Chooses::LegendUnitOrGear, true) => "legends, units or gear",
		(Chooses::Equipment, _) => "Equipment",
		(Chooses::Spell, false) => "spell",
		(Chooses::Spell, true) => "spells",
		(Chooses::SpellOrAbilityOnFriendly, _) => {
			"spell or ability that chooses a friendly unit or gear"
		}
		(Chooses::Card | Chooses::Source | Chooses::Earlier, false) => "card",
		(Chooses::Card | Chooses::Source | Chooses::Earlier, true) => "cards",
	}
}

pub(super) fn type_noun(card_type: CardType) -> String {
	format!("{card_type:?}").to_lowercase()
}

/// The states a filter asks for, said before whose it is: "exhausted", "attacking".
fn states(filter: &TargetFilter) -> Vec<&'static str> {
	let mut words = Vec::new();
	match filter.exhausted {
		Some(true) => words.push("exhausted"),
		Some(false) => words.push("ready"),
		None => {}
	}
	match filter.attached {
		Some(true) => words.push("attached"),
		Some(false) => words.push("detached"),
		None => {}
	}
	for (asked, word) in [
		(filter.stunned, "stunned"),
		(filter.attacking, "attacking"),
		(filter.damaged, "damaged"),
		(filter.buffed, "buffed"),
		(filter.equipped, "equipped"),
	] {
		if asked {
			words.push(word);
		}
	}
	words
}

/// What a filter asks a card to be, said just before the noun: "[Mighty]", "Champion", "Chaos".
fn traits(filter: &TargetFilter) -> Vec<String> {
	let mut words = Vec::new();
	if filter.min_might == Some(5) {
		words.push("[Mighty]".into());
	}
	if filter.empowered {
		words.push("[Empowered]".into());
	}
	if filter.non_token {
		words.push("non-token".into());
	}
	if let Some(not) = filter.not_type {
		words.push(format!("non-{}", type_noun(not)));
	}
	if let Some(not) = filter.not_tag {
		words.push(format!("non-{}", not.as_str()));
	}
	if let Some(domain) = filter.domain {
		words.push(format!("{domain:?}"));
	}
	if filter.champion {
		words.push("Champion".into());
	}
	words
}

/// The limits a filter sets, each as "with …", "without …", "that …", said last.
pub(super) fn limits(filter: &TargetFilter) -> Vec<String> {
	let mut words = Vec::new();
	if let Some(keyword) = filter.keyword {
		words.push(format!("with {}", keyword_mark(keyword)));
	}
	if let Some(keyword) = filter.lacks {
		words.push(format!("without {}", keyword_mark(keyword)));
	}
	if filter.named_tag {
		words.push("with the named tag".into());
	}
	if let Some(least) = filter.min_might.filter(|least| *least != 5) {
		words.push(format!("with {least} Might or more"));
	}
	if let Some(most) = filter.max_might {
		words.push(format!("with {most} Might or less"));
	}
	if filter.less_might_than_me {
		words.push("with less Might than me".into());
	}
	let rainbows = |count: u32| "[Rainbow]".repeat(count as usize);
	match (filter.max_energy, filter.max_power) {
		(Some(energy), Some(power)) => words.push(format!(
			"that costs no more than {{{energy}}} and no more than {}",
			rainbows(power)
		)),
		(Some(energy), None) => words.push(format!("that costs no more than {{{energy}}}")),
		(None, Some(power)) => words.push(format!(
			"with Power cost {} or less",
			if power == 0 {
				"0".into()
			} else {
				rainbows(power)
			}
		)),
		(None, None) => {}
	}
	if let Some(least) = filter.min_energy {
		words.push(format!("that costs {{{least}}} or more"));
	}
	if let Some(least) = filter.min_power {
		words.push(format!("with Power cost {} or more", rainbows(least)));
	}
	if filter.max_energy_my_might {
		words.push("with Energy cost no more than my Might".into());
	}
	if filter.below_points {
		words.push("with Energy cost less than your points".into());
	}
	if filter.within_cost {
		words.push("that costs no more Energy and no more Power than the killed unit".into());
	}
	if filter.moved {
		words.push("that moved this turn".into());
	}
	if filter.in_showdown {
		words.push("in a showdown".into());
	}
	if filter.in_combat {
		words.push("in combat".into());
	}
	if let Some(domain) = filter.threatened_by {
		words.push(format!(
			"fighting an enemy {domain:?} unit or chosen by an enemy {domain:?} spell"
		));
	}
	if let Some(least) = filter.min_units_there {
		words.push(format!("where there are {least} or more units"));
	}
	if filter.or_paid {
		words.push("(any, if you paid the additional cost)".into());
	}
	words
}

/// What "it" must be to pass a filter: "it's an exhausted Mech", "it has 3 Might or less".
pub(super) fn passes_text(i: &str, filter: &TargetFilter) -> String {
	let (is, has) = if i == "I" {
		("I'm", "I have")
	} else {
		("it's", "it has")
	};
	let mut said = Vec::new();
	let mut words: Vec<String> = states(filter).into_iter().map(String::from).collect();
	words.extend(traits(filter));
	if let Some(tag) = filter.tag {
		words.push(tag.as_str().to_string());
		said.push(format!("{is} {}", with_article(&words.join(" "))));
	} else if filter.pet {
		said.push(format!("{is} a {}", or_list(&Count::PET_TAGS)));
	} else if filter.token {
		words.push("token".into());
		said.push(format!("{is} {}", with_article(&words.join(" "))));
	} else if !words.is_empty() {
		said.push(format!("{is} {}", words.join(" and ")));
	}
	for limit in limits(filter) {
		said.push(if let Some(what) = limit.strip_prefix("with ") {
			format!("{has} {what}")
		} else if let Some(what) = limit.strip_prefix("that ") {
			format!("{i} {what}")
		} else {
			format!("{is} {limit}")
		});
	}
	if said.is_empty() {
		format!("{is} on the board")
	} else {
		said.join(" and ")
	}
}

/// Where a target is, said after it: "their trash" for another player's voice.
fn place_words(kind: TargetKind, number: Number, voice: Voice) -> String {
	let your = if voice.theirs { "their" } else { "your" };
	let zone = |name: &str| {
		format!(
			" {} {} {name}",
			if number == Number::Bare { "in" } else { "from" },
			match kind.whose {
				Side::Friendly => your,
				Side::Enemy => "an opponent's",
				Side::Any => "any",
			}
		)
	};
	match kind.place {
		TargetPlace::Board | TargetPlace::Chain => String::new(),
		// "An Equipment you control", attached or not.
		TargetPlace::Base if kind.what == Chooses::Equipment => String::new(),
		TargetPlace::Base => match kind.whose {
			Side::Friendly => format!(" in {your} base"),
			_ if matches!(number, Number::All | Number::Many) => " in bases".into(),
			_ => " in a base".into(),
		},
		TargetPlace::Battlefield if matches!(number, Number::All | Number::Many) => {
			" at battlefields".into()
		}
		TargetPlace::Battlefield => " at a battlefield".into(),
		TargetPlace::Here if voice.there => " there".into(),
		TargetPlace::Here if voice.place => format!(" at {HERE}"),
		TargetPlace::Here => " here".into(),
		TargetPlace::There => " there".into(),
		TargetPlace::Moved => " at a battlefield I moved to or from".into(),
		TargetPlace::Elsewhere => " at a different location".into(),
		TargetPlace::Combat => " in combat".into(),
		TargetPlace::Trash => zone("trash"),
		TargetPlace::Hand => zone("hand"),
		TargetPlace::Everywhere => " everywhere".into(),
		TargetPlace::Chosen => " banished with this".into(),
	}
}

/// Who says it and where: how a phrase names sides and places.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Voice {
	/// "Here" is a battlefield chosen just before: "there".
	pub there: bool,
	/// Another player does it: "one of their units", "their trash".
	pub theirs: bool,
	/// The source is not "here": the battlefield is named (`About::here`).
	pub place: bool,
}

/// A target or a group with its limits: "another friendly unit without [Temporary]", "up to 2
/// enemy units at the same location" (`at`: a place that replaces the written one).
pub(super) fn phrase(
	kind: TargetKind,
	tags: &[String],
	filter: &TargetFilter,
	number: Number,
	voice: Voice,
	at: Option<&str>,
) -> String {
	let plural = number.is_plural();
	// A card in a trash or a hand is named by the zone, which says whose it is.
	let in_zone = matches!(
		kind.place,
		TargetPlace::Trash | TargetPlace::Hand | TargetPlace::Chosen
	);
	let one_of_theirs = voice.theirs && !in_zone && kind.whose == Side::Friendly;
	let mut words: Vec<String> = states(filter).into_iter().map(String::from).collect();
	if !in_zone && !one_of_theirs {
		match kind.whose {
			Side::Any => {}
			Side::Friendly => words.push("friendly".into()),
			Side::Enemy => words.push("enemy".into()),
		}
	}
	words.extend(traits(filter));
	// "one of their units".
	let plural_noun = plural || (one_of_theirs && number != Number::Bare);
	let mut tags: Vec<&str> = tags.iter().map(String::as_str).collect();
	if let Some(tag) = &filter.tag {
		tags.push(tag.as_str());
	}
	if filter.pet {
		tags.extend(Count::PET_TAGS);
	}
	let mut name = if tags.is_empty() {
		// A card of the board: a card face down is one too.
		let on_board = kind.what == Chooses::Card
			&& kind.place == TargetPlace::Board
			&& kind.whose != Side::Any;
		if on_board {
			"gear, unit or [Hidden] card".to_string()
		} else {
			noun(kind.what, plural_noun && !filter.token).to_string()
		}
	} else {
		or_list(&tags)
	};
	if filter.token {
		name.push_str(if plural_noun { " tokens" } else { " token" });
	} else if !tags.is_empty() {
		// "a Mech", but "a Mech gear".
		if kind.what == Chooses::Unit {
			name.push_str(if plural_noun { "s" } else { "" });
		} else {
			name = format!("{name} {}", noun(kind.what, plural_noun));
		}
	}
	words.push(name);
	let words = words.join(" ");
	let other = if kind.other { "other " } else { "" };
	let mut text = if one_of_theirs {
		match number {
			Number::One if kind.other => format!("another of their {words}"),
			Number::One => format!("one of their {words}"),
			Number::UpTo(count) if count >= ANY_NUMBER => {
				format!("any number of their {other}{words}")
			}
			Number::UpTo(count) => format!("up to {count} of their {other}{words}"),
			Number::Exactly(count) => format!("{count} of their {other}{words}"),
			Number::ThatMany => format!("that many of their {other}{words}"),
			Number::All => format!("their {other}{words}"),
			Number::Bare | Number::Many => format!("{other}{words}"),
		}
	} else {
		match number {
			Number::One if kind.other => format!("another {words}"),
			Number::One => with_article(&words),
			Number::UpTo(count) if count >= ANY_NUMBER => format!("any number of {other}{words}"),
			Number::UpTo(1) => format!("up to one {other}{words}"),
			Number::UpTo(count) => format!("up to {count} {other}{words}"),
			Number::Exactly(count) => format!("{count} {other}{words}"),
			Number::ThatMany => format!("that many {other}{words}"),
			Number::All if kind.whose == Side::Friendly && !in_zone => format!("{other}{words}"),
			Number::All => format!("all {other}{words}"),
			Number::Bare | Number::Many => format!("{other}{words}"),
		}
	};
	// "a unit with 3 Might or less or a gear": the limit is the unit's alone.
	let gear = if number == Number::One && !one_of_theirs {
		"a gear"
	} else {
		"gear"
	};
	if filter.units_at_battlefield {
		// "a unit at a battlefield or a gear": only a unit is asked to be at one.
		text = text.replacen(
			"unit or gear",
			&format!("unit at a battlefield or {gear}"),
			1,
		);
	}
	let mut limits = limits(filter);
	// "a unit with 3 Might or less or a gear": only a unit has Might.
	if kind.what == Chooses::UnitOrGear
		&& let Some(at) = limits
			.iter()
			.position(|limit| limit.ends_with("Might or less"))
	{
		let limit = limits.remove(at);
		let (from, to) = if plural_noun {
			("units or gear", format!("units {limit} or gear"))
		} else {
			("unit or gear", format!("unit {limit} or {gear}"))
		};
		text = text.replacen(from, &to, 1);
	}
	// "a card with [Hidden] from your hand".
	if in_zone
		&& limits
			.first()
			.is_some_and(|limit| limit.starts_with("with ["))
	{
		text.push_str(&format!(" {}", limits.remove(0)));
	}
	match at {
		Some(at) => text.push_str(at),
		None => text.push_str(&place_words(kind, number, voice)),
	}
	if number == Number::All {
		text = text.replacen("units or gear", "units and gear", 1);
	}
	for (index, limit) in limits.iter().enumerate() {
		text.push_str(if index == 0 || limit.starts_with('(') {
			" "
		} else {
			" and "
		});
		if plural && let Some(cost) = limit.strip_prefix("that costs ") {
			text.push_str(&format!("that cost {cost}"));
		} else {
			text.push_str(limit);
		}
	}
	text
}

/// What a target is, in words: "an enemy unit", "another friendly gear here".
pub fn target_text(kind: TargetKind) -> String {
	target_words(kind, &TargetFilter::default())
}

/// What one target an effect chooses is, with its limits: "an enemy unit with 3 Might or less".
pub fn slot_text(slot: &crate::cards::TargetSlot) -> String {
	// The target before it is "it".
	if slot.pairing == crate::cards::Pairing::ChoosesFirst {
		return "an enemy spell or ability that chooses it and no other friendly unit".into();
	}
	target_words(slot.kind, &slot.filter.unwrap_or_default())
}

fn target_words(kind: TargetKind, filter: &TargetFilter) -> String {
	match kind.what {
		Chooses::Source => "me".into(),
		Chooses::Earlier => "it".into(),
		Chooses::First => "the first unit".into(),
		_ => phrase(kind, &[], filter, Number::One, Voice::default(), None),
	}
}

/// "all enemy units here", "other friendly units", "all units at battlefields".
pub fn group_text(group: &Query) -> String {
	group_words(group, Number::All, Voice::default())
}

pub(super) fn group_words(group: &Query, number: Number, voice: Voice) -> String {
	phrase(
		group.kind(),
		&group.tags,
		&group.filter,
		number,
		voice,
		None,
	)
}

/// A card of a hand or a deck, by its kind and its limits: "a unit", "a non-unit card", "a gear
/// that costs no more than {3}".
pub(super) fn card_words(what: Option<Chooses>, filter: Option<&TargetFilter>) -> String {
	let kind = TargetKind::new(
		what.unwrap_or(Chooses::Card),
		Side::Any,
		TargetPlace::Board,
		false,
	);
	let filter = filter.copied().unwrap_or_default();
	phrase(kind, &[], &filter, Number::One, Voice::default(), None)
}
