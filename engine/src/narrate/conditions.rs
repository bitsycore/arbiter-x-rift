//! Conditions, checks, triggers and counts in words.

use super::phrases::{
	Number, Voice, group_words, noun, or_list, passes_text, type_noun, with_article,
};
use super::*;

pub fn condition_text(condition: &Condition) -> String {
	condition_words(condition, Voice::default())
}

pub(super) fn condition_words(condition: &Condition, voice: Voice) -> String {
	match condition {
		Condition::Not { not } => match &**not {
			Condition::Not { not } => condition_words(not, voice),
			Condition::Is(check) => not_text(&check_text(check, voice)),
			not => format!("not ({})", condition_words(not, voice)),
		},
		// In a combat and not defending in it.
		Condition::All { all }
			if matches!(all.as_slice(), [
				Condition::Is(Check::InCombat { who: one }),
				Condition::Not { not },
			] if matches!(&**not, Condition::Is(Check::Defending { who }) if who == one)) =>
		{
			match &all[0] {
				Condition::Is(Check::InCombat { who: Subject::Me }) => "I'm attacking".into(),
				_ => "it's attacking".into(),
			}
		}
		Condition::All { all } => all
			.iter()
			.map(|part| condition_words(part, voice))
			.collect::<Vec<_>>()
			.join(" and "),
		Condition::Any { any } => any
			.iter()
			.map(|part| condition_words(part, voice))
			.collect::<Vec<_>>()
			.join(" or "),
		Condition::Is(check) => check_text(check, voice),
	}
}

/// The contrary of a check's words: "it's stunned" is "it's not stunned".
fn not_text(text: &str) -> String {
	const CONTRARIES: [(&str, &str); 21] = [
		("it's not ", "it's "),
		("I'm not ", "I'm "),
		("you are not ", "you are "),
		("it's ", "it's not "),
		("I'm ", "I'm not "),
		("it has been ", "it hasn't been "),
		("I've been ", "I haven't been "),
		("it has ", "it doesn't have "),
		("I have ", "I don't have "),
		("I've ", "I haven't "),
		("you've ", "you haven't "),
		("you have ", "you don't have "),
		("you control no ", "you control "),
		("you control ", "you don't control "),
		("you drew ", "you didn't draw "),
		("you paid ", "you didn't pay "),
		("you played ", "you didn't play "),
		("there's no ", "there's "),
		("there's ", "there isn't "),
		("there are no ", "there are "),
		("there are ", "there aren't "),
	];
	CONTRARIES
		.iter()
		.find_map(|(yes, no)| Some(format!("{no}{}", text.strip_prefix(yes)?)))
		.unwrap_or_else(|| format!("not ({text})"))
}

/// "you control 3 or more units", "there's a stunned enemy unit here", "you control no gear".
fn enough_text(count: &Count, min: Option<u32>, max: Option<u32>, voice: Voice) -> String {
	match (count, min, max) {
		(Count::ChoseEnemyUnits, Some(1), None) => {
			return "you've chosen an enemy unit this turn".into();
		}
		(Count::ChoseEnemies, Some(1), None) => {
			return "you've chosen an enemy unit or gear this turn".into();
		}
		_ => {}
	}
	let query = match count {
		Count::Objects(query) => Some(query.clone()),
		_ => None,
	};
	let on_board = query
		.as_ref()
		.is_some_and(|query| query.whose == Side::Friendly && query.place != TargetPlace::Trash);
	let mine = on_board || count_words(count, true, voice).contains(" you control");
	let words = |plural: bool| {
		let words = count_words(count, plural, voice);
		if on_board {
			words.replacen("friendly ", "", 1)
		} else if mine {
			words.replacen(" you control", "", 1)
		} else {
			words
		}
	};
	let start = |plural: bool| match (mine, plural) {
		(true, _) => "you control",
		(false, true) => "there are",
		(false, false) => "there's",
	};
	match (min, max) {
		(_, Some(0)) => format!("{} no {}", start(true), words(true)),
		(Some(1), None) if words(false).starts_with("other ") && mine => {
			format!(
				"you control another {}",
				words(false).replacen("other ", "", 1)
			)
		}
		(Some(1), None) => format!("{} {}", start(false), with_article(&words(false))),
		(Some(1), Some(1)) => format!("{} exactly one {}", start(false), words(false)),
		(Some(min), Some(max)) if min == max => {
			format!("{} exactly {min} {}", start(true), words(true))
		}
		(Some(min), Some(max)) => format!("{} {min} to {max} {}", start(true), words(true)),
		(Some(min), None) => format!("{} {min} or more {}", start(true), words(true)),
		(None, Some(max)) => format!("{} {max} or fewer {}", start(true), words(true)),
		(None, None) => format!("{} any number of {}", start(true), words(true)),
	}
}

fn check_text(check: &Check, voice: Voice) -> String {
	// "I", "I'm", "I have", "I've", "I was".
	let who = |who: &Subject| match who {
		Subject::Me => ["I", "I'm", "I have", "I've", "I was"],
		Subject::It => ["it", "it's", "it has", "it has", "it was"],
	};
	let is = |subject: &Subject, what: &str| format!("{} {what}", who(subject)[1]);
	match check {
		Check::PlayedFromHand => "you played this from your hand".into(),
		Check::PaidAdditional => "you paid the additional cost".into(),
		Check::ShowedOff => "you showed off".into(),
		Check::Alone { who } => is(who, "alone"),
		Check::Mighty { who } => is(who, "[Mighty]"),
		Check::Might {
			who: subject,
			bounds,
		} => {
			let has = who(subject)[2];
			match (bounds.min, bounds.max) {
				(_, Some(max)) => format!("{has} {max} Might or less"),
				(Some(min), None) => format!("{has} {min} Might or more"),
				(None, None) => format!("{has} any Might"),
			}
		}
		Check::Empowered { who } => is(who, "[Empowered]"),
		Check::Count { count, bounds } => enough_text(count, bounds.min, bounds.max, voice),
		Check::Tag { tag } => format!("you control {}", with_article(tag)),
		Check::OtherMight { min } => format!("your other units have {min} or more total Might"),
		Check::Facedown => "you control a facedown card".into(),
		Check::InCombat { who } => is(who, "in combat"),
		Check::Defending { who } => is(who, "defending"),
		Check::Discarded => "you've discarded a card this turn".into(),
		Check::FewerRunes => "you control fewer runes than an opponent".into(),
		Check::DiscardedType { card_type } => {
			format!("the card discarded is a {}", type_noun(*card_type))
		}
		Check::Buffed { who } => is(who, "buffed"),
		Check::AtBattlefield { who, controlled } => is(
			who,
			if *controlled {
				"at a battlefield you control"
			} else {
				"at a battlefield"
			},
		),
		Check::OneOnOne { who } => is(who, "one on one"),
		Check::Kind { who, what } => is(who, &with_article(noun(*what, false))),
		Check::Passes {
			who: subject,
			filter,
		} => passes_text(who(subject)[0], filter),
		Check::Stunned { who } => is(who, "stunned"),
		Check::Enemy { who } => is(who, "an enemy's"),
		Check::Damaged { who: subject } => {
			format!("{} been dealt damage this turn", who(subject)[3])
		}
		Check::Conquered { who: subject } => format!("{} conquered this turn", who(subject)[3]),
		Check::Moves {
			who: subject,
			times,
			at_least,
		} => match (times, at_least) {
			(1, true) => format!("{} moved this turn", who(subject)[3]),
			(1, false) => format!("{} moved once this turn", who(subject)[3]),
			(times, at_least) => format!(
				"{} moved {times} times{} this turn",
				who(subject)[3],
				if *at_least { " or more" } else { "" }
			),
		},
		Check::Paired { who } => is(
			who,
			"at a battlefield with exactly one other unit you control",
		),
		Check::PairedBattlefield => "you control a battlefield with exactly two units there".into(),
		Check::PlayedFromFacedown => "it was played from face down".into(),
		Check::Dug { tags } if tags.is_empty() => "you drew it this way".into(),
		Check::Dug { tags } => {
			let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
			format!("you revealed {}", with_article(&or_list(&tags)))
		}
		Check::TopOfDeck { what } => format!(
			"the top card of your Main Deck is {}",
			with_article(noun(*what, false))
		),
		Check::StunnedEnemyHere => "there's a stunned enemy unit here".into(),
		Check::OpponentControlsBattlefield => "an opponent controls a battlefield".into(),
		Check::OpponentNearVictory { within } => {
			format!("an opponent is within {within} points of winning")
		}
		Check::NotNearVictory { within } => {
			format!("you are not within {within} points of winning")
		}
		Check::NoOtherUnits => "you control no other units".into(),
		Check::NotYourTurn => "it's not your turn".into(),
		Check::Spent { min } => format!("you've spent {{{min}}} or more"),
		Check::ControlsThisBattlefield => "you control this battlefield".into(),
		Check::PlayedToBattlefield => {
			"you've played a unit or gear to a battlefield this turn".into()
		}
		Check::DiedThisTurn {
			beginning: true, ..
		} => "a friendly unit died during your Beginning Phase this turn".into(),
		Check::DiedThisTurn {
			friendly,
			enemy,
			gear,
			..
		} => format!(
			"a{} unit{} died this turn",
			match (friendly, enemy) {
				(true, false) => " friendly",
				(false, true) => "n enemy",
				_ => "",
			},
			if *gear { " or gear" } else { "" }
		),
		Check::AnotherTag { tag } => format!("you control another {tag}"),
		Check::ReadyEnemyHere => "there's a ready enemy unit here".into(),
		Check::EnemyAloneHere => "an enemy unit is alone here".into(),
		Check::FacedownHere => "you control a facedown card here".into(),
		Check::ShowdownHere => "a showdown is going on here".into(),
		Check::EnemyAloneThere { who: subject } => {
			format!("an enemy unit is alone where {}", who(subject)[4])
		}
		Check::LeftMyPlace { who: subject } => format!("{} left my location", who(subject)[0]),
		Check::LeftBattlefield { who: subject } => {
			format!("{} left a battlefield", who(subject)[0])
		}
		Check::Mightiest { who: subject } => {
			format!("{} more Might than each other unit", who(subject)[2])
		}
		Check::Legion => "you've played another card this turn".into(),
		Check::AttachedThisTurn => "this was attached this turn".into(),
		Check::FirstTurn => "it's your first turn".into(),
		Check::BeginningPhase => "it's your Beginning Phase".into(),
		Check::PlayedThisTurn {
			what,
			non_token,
			opponent,
			min,
		} => {
			let token = if *non_token { "non-token " } else { "" };
			let what = |plural: bool| format!("{token}{}", noun(*what, plural));
			let played = match min {
				0 | 1 => with_article(&what(false)),
				2 => format!("another {}", what(false)),
				min => format!("{min} or more {}", what(true)),
			};
			format!(
				"{} played {played} this turn",
				if *opponent {
					"an opponent has"
				} else {
					"you've"
				}
			)
		}
		Check::Level { xp } => format!("you have {xp} or more XP"),
	}
}

/// "When a friendly unit attacks", "When one or more enemy units here die".
pub(super) fn watch_text(when: When) -> String {
	let verb = match when.on {
		On::Played => "is played",
		On::PlayedFromFacedown => "is played from face down",
		On::Attack => "attacks",
		On::Defend => "defends",
		On::Conquer => "conquers",
		On::Dies => "dies",
		On::Hold => "holds",
		On::StartOfMain => "starts its Main Phase",
		On::Move => "moves",
		On::MoveToBattlefield => "moves to a battlefield",
		On::WinCombat => "wins a combat",
		On::CombatEnd => "ends a combat it was in",
		On::Exhausted => "becomes exhausted",
		On::Chosen => "is chosen by its controller",
		On::Readied => "is readied by its controller",
		On::Buffed => "is buffed by its controller",
		On::Discarded => "is discarded",
		On::BecameMighty => "becomes Mighty",
		On::MightReached(_) => "reaches that much Might",
		On::Scored => "scores a point",
		On::YouDraw => "sees its controller draw",
		On::YouDefend => "sees its controller defend",
		On::ConquerOpen => "conquers a battlefield that was uncontrolled",
		On::PlayedHere => "is played here",
		On::ReturnedHere => "is returned to hand from here",
		On::DiesHere => "dies here",
		On::BecameReady => "becomes ready",
		On::MoveFromHere => "moves from here",
		On::YouStun => "is stunned by its watcher's controller",
		On::YouKill => "is killed by its watcher's controller",
		On::YouKillWithSpell => "is killed by a spell of its watcher's controller",
		On::YouMove => "is moved by its watcher's controller",
		On::YouWeaken => "loses Might to its watcher's controller",
		On::BecameEmpowered => "becomes Empowered",
		On::YouBanish => "is a card its controller banished",
		On::YouEmpowerOther => "is something else its controller empowered",
		On::YouHide => "is a card its controller hid",
		On::StartOfTurn
		| On::SecondDraw
		| On::YouSpendBuff
		| On::YouDiscard
		| On::YouRecycle
		| On::OpponentScores
		| On::YouPlayToken
		| On::YouRecycleRune
		| On::Equipped
		| On::Attached
		| On::ChosenBySpell
		| On::YouUseGear
		| On::MoveTogether
		| On::LeftBoard
		| On::EachStartOfTurn
		| On::EndOfTurn
		| On::ShowdownStart
		| On::YouPlay(_)
		| On::OpponentPlays(_)
		| On::PlayerPlays(_)
		| On::HideHere
		| On::CombatStart => "triggers",
	};
	let who = target_text(when.who);
	if when.together > 0 {
		let who = who
			.trim_start_matches("a ")
			.trim_start_matches("an ")
			.replacen("unit", "units", 1);
		let verb = verb.replacen("dies", "die", 1).replacen("s ", " ", 1);
		format!("When one or more {who} {verb}")
	} else {
		format!("When {who} {verb}")
	}
}

/// What a count counts: "friendly unit" as after "for each", or "friendly units".
pub(super) fn count_words(count: &Count, plural: bool, voice: Voice) -> String {
	let (one, many) = match count {
		Count::Objects(query) => {
			let number = if plural { Number::Many } else { Number::Bare };
			return group_words(query, number, voice);
		}
		Count::CardsInTrash => ("card in your trash", "cards in your trash"),
		Count::ExhaustedUnits => ("exhausted unit you control", "exhausted units you control"),
		Count::Gear => ("gear you control", "gear you control"),
		Count::MightyUnits => ("[Mighty] unit you control", "[Mighty] units you control"),
		Count::CardsPlayed => (
			"card you've played this turn",
			"cards you've played this turn",
		),
		Count::SpellSpent => (
			"Energy you spent on one spell this turn",
			"Energy you spent on one spell this turn",
		),
		Count::PetTags => (
			"tag among Bird, Cat, Dog and Poro your units have",
			"tags among Bird, Cat, Dog and Poro your units have",
		),
		Count::Conquered => (
			"battlefield you conquered this turn",
			"battlefields you conquered this turn",
		),
		Count::HoldPoints => (
			"point you scored from holding this turn",
			"points you scored from holding this turn",
		),
		Count::PowerSpent => ("Power you spent this turn", "Power you spent this turn"),
		Count::XpGained => ("XP you gained this turn", "XP you gained this turn"),
		Count::MyEquipment => ("Equipment attached to me", "Equipment attached to me"),
		Count::SameNameHere => (
			"other unit you control here with my name",
			"other units you control here with my name",
		),
		Count::Paid => ("one paid", "ones paid"),
		Count::Revealed => ("card counted", "cards counted"),
		Count::BurnedMight => ("Might of the burned card", "Might of the burned card"),
		Count::CostEnergy => ("Energy that card costs", "Energy that card costs"),
		Count::CostPower => ("Power that card costs", "Power that card costs"),
		Count::CostCount => ("one its cost took", "ones its cost took"),
		Count::ReturnedMight => ("Might that unit had", "Might that unit had"),
		Count::Killed => ("one killed this way", "ones killed this way"),
		Count::SpellHits => (
			"time this spell has dealt damage this turn",
			"times this spell has dealt damage this turn",
		),
		Count::ChoseEnemies => (
			"spell or unit ability of yours that chose enemy units or gear this turn",
			"spells or unit abilities of yours that chose enemy units or gear this turn",
		),
		Count::ChoseEnemyUnits => (
			"spell or ability of yours that chose an enemy unit this turn",
			"spells or abilities of yours that chose an enemy unit this turn",
		),
		Count::Runes => ("rune you control", "runes you control"),
		Count::Units => ("friendly unit", "friendly units"),
		Count::Battlefields => ("battlefield you control", "battlefields you control"),
		Count::OtherBattlefields => (
			"other battlefield you control",
			"other battlefields you control",
		),
		Count::Points => ("point you have", "points you have"),
		Count::OtherExhaustedUnits => (
			"other exhausted unit you control",
			"other exhausted units you control",
		),
		Count::TokenUnits => ("token unit you control", "token units you control"),
		Count::OtherGear => ("other gear you control", "other gear you control"),
		Count::CardsInHand => ("card in your hand", "cards in your hand"),
		Count::RunesInDeck => ("card in your Rune Deck", "cards in your Rune Deck"),
		Count::ExcessDamage => (
			"point of excess damage you assigned",
			"points of excess damage you assigned",
		),
		Count::NamedInTrash => (
			"card with my name in your trash",
			"cards with my name in your trash",
		),
		Count::HighestMight => (
			"Might of your mightiest unit",
			"Might of your mightiest units",
		),
		Count::OpenBattlefields => ("open battlefield", "open battlefields"),
		Count::TimesEmpowered => ("time I'm [Empowered]", "times I'm [Empowered]"),
		Count::OtherUnitsInBase => ("other unit in your base", "other units in your base"),
		Count::OtherUnitsHere => (
			"other unit you control here",
			"other units you control here",
		),
		Count::MightyUnitsHere => (
			"[Mighty] unit you control here",
			"[Mighty] units you control here",
		),
	};
	if plural { many } else { one }.to_string()
}
