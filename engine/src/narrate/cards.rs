//! Costs, icons and a card's rules text.

use super::phrases::{Number, Voice, capital, phrase};
use super::*;

/// A cost: `3 energy`, `2 energy + 1 Fury/Calm power`, `1 energy + Mind power + any power`.
pub fn cost_text(energy: u32, power: &[Power], card_domains: &[Domain]) -> String {
	let mut parts = vec![format!("{energy} energy")];
	let own = power
		.iter()
		.filter(|symbol| **symbol == Power::Card)
		.count();
	if own > 0 {
		let domains = if card_domains.is_empty() {
			"any".to_string()
		} else {
			card_domains
				.iter()
				.map(|domain| format!("{domain:?}"))
				.collect::<Vec<_>>()
				.join("/")
		};
		parts.push(format!("{own} {domains} power"));
	}
	for symbol in power {
		match symbol {
			Power::Card => {}
			Power::Any => parts.push("any power".into()),
			Power::Domain(domain) => parts.push(format!("{domain:?} power")),
		}
	}
	parts.join(" + ")
}

/// A domain as a colored square: Fury 🟥, Calm 🟩, Mind 🟦, Body 🟧, Chaos 🟪, Order 🟨.
pub fn domain_icon(domain: Domain) -> &'static str {
	match domain {
		Domain::Fury => "🟥",
		Domain::Calm => "🟩",
		Domain::Mind => "🟦",
		Domain::Body => "🟧",
		Domain::Chaos => "🟪",
		Domain::Order => "🟨",
	}
}

/// A cost in icons: `2⚪ 1🟨` (energy, then Power by domain; 🌈 for Power of any domain).
pub fn cost_icons(energy: u32, power: &[Power], card_domains: &[Domain]) -> String {
	let mut counts: Vec<(String, u32)> = Vec::new();
	for symbol in power {
		let icon = match symbol {
			Power::Domain(domain) => domain_icon(*domain).to_string(),
			Power::Card if !card_domains.is_empty() => card_domains
				.iter()
				.map(|domain| domain_icon(*domain))
				.collect::<Vec<_>>()
				.join("/"),
			Power::Card | Power::Any => "🌈".to_string(),
		};
		match counts.iter_mut().find(|(seen, _)| *seen == icon) {
			Some((_, count)) => *count += 1,
			None => counts.push((icon, 1)),
		}
	}
	let mut parts = Vec::new();
	if energy > 0 || counts.is_empty() {
		parts.push(format!("{energy}⚪"));
	}
	parts.extend(
		counts
			.into_iter()
			.map(|(icon, count)| format!("{count}{icon}")),
	);
	parts.join(" ")
}

/// A cost as rules text writes it: `{2}[Fury]`, `[Fury]/[Calm]` for Power of a card of two
/// domains, `[Rainbow]` for Power of any domain.
pub fn cost_marks(energy: u32, power: &[Power], card_domains: &[Domain]) -> String {
	let mut text = String::new();
	if energy > 0 || power.is_empty() {
		text.push_str(&format!("{{{energy}}}"));
	}
	for symbol in power {
		match symbol {
			Power::Domain(domain) => text.push_str(&format!("[{domain:?}]")),
			Power::Card if !card_domains.is_empty() => text.push_str(
				&card_domains
					.iter()
					.map(|domain| format!("[{domain:?}]"))
					.collect::<Vec<_>>()
					.join("/"),
			),
			Power::Card | Power::Any => text.push_str("[Rainbow]"),
		}
	}
	text
}

/// What an ability's cost does to the cards chosen to pay it, in one word: "Kill".
pub fn cost_cards_verb(ability: &crate::cards::Activated) -> Option<&'static str> {
	if ability.discard > 0 {
		Some("Discard")
	} else if ability.kill_units > 0 {
		Some("Kill")
	} else if ability.exhaust_units > 0 {
		Some("Exhaust")
	} else if ability.recycle > 0 {
		Some(if ability.banish { "Banish" } else { "Recycle" })
	} else {
		None
	}
}

/// The part of an ability's cost that takes chosen cards: "Kill a friendly unit", "Discard a
/// spell", "Recycle 3 from your trash".
pub fn cost_cards_text(ability: &crate::cards::Activated) -> Option<String> {
	let verb = cost_cards_verb(ability)?;
	let kind = |what: Option<Chooses>| match what {
		Some(Chooses::Unit) => "unit",
		Some(Chooses::Gear) => "gear",
		Some(Chooses::UnitOrGear) => "unit or gear",
		Some(Chooses::Spell) => "spell",
		_ => "card",
	};
	// "Discard 1", "Discard a spell", "Discard 2 (spell)".
	let cards = |count: u32, what: Option<Chooses>| match (count, what) {
		(count, None) => count.to_string(),
		(1, Some(_)) => format!("a {}", kind(what)),
		(count, Some(_)) => format!("{count} ({})", kind(what)),
	};
	let friendly = |count: u32, what: &str| match count {
		1 => format!("a friendly {what}"),
		count => format!("{count} friendly {what}"),
	};
	Some(if ability.discard > 0 {
		format!("{verb} {}", cards(ability.discard, ability.discard_what))
	} else if ability.kill_units > 0 {
		let what = kind(ability.kill_what.or(Some(Chooses::Unit)));
		format!("{verb} {}", friendly(ability.kill_units, what))
	} else if ability.exhaust_units > 0 {
		let number = match ability.exhaust_units {
			1 => Number::One,
			count => Number::Exactly(count),
		};
		let what = phrase(
			TargetKind::FRIENDLY_UNIT,
			&[],
			&ability.exhaust_what.unwrap_or_default(),
			number,
			Voice::default(),
			None,
		);
		format!("{verb} {what}")
	} else {
		format!(
			"{verb} {} from your trash",
			cards(ability.recycle, ability.recycle_what)
		)
	})
}

/// An activated ability as a line of rules text, its whole cost first: `{1}, Exhaust: Ready a
/// gear`, `Kill this, Exhaust: Add 1 Power of any domain`.
pub fn ability_text(ability: &crate::cards::Activated, card_domains: &[Domain]) -> String {
	let mut cost = Vec::new();
	if ability.energy > 0 || !ability.power.is_empty() {
		cost.push(cost_marks(ability.energy, &ability.power, card_domains));
	}
	if ability.xp > 0 {
		cost.push(format!("Spend {} XP", ability.xp));
	}
	if ability.spend_buff {
		cost.push("Spend my buff".into());
	}
	if ability.disempower {
		cost.push("Disempower me".into());
	}
	cost.extend(cost_cards_text(ability));
	if ability.kill_self {
		cost.push("Kill this".into());
	}
	if ability.banish_self {
		cost.push("Banish this".into());
	}
	// Last: the word is an icon only before the colon.
	if ability.exhaust {
		cost.push("Exhaust".into());
	}
	let effect = capital(&effect_text(&ability.effect));
	if cost.is_empty() {
		effect
	} else {
		format!("{}: {effect}", cost.join(", "))
	}
}

/// When an ability may be used, after what it does: " (only once each turn)", " (only if I'm at a
/// battlefield)". `condition`: say that too.
pub(crate) fn use_limits(ability: &crate::cards::Activated, condition: bool) -> String {
	let condition = ability
		.condition
		.as_ref()
		.filter(|_| condition)
		.map(|condition| format!("if {}", condition_text(condition)));
	let once = ability.once_per_turn.then(|| "once each turn".to_string());
	let limits: Vec<String> = condition.into_iter().chain(once).collect();
	if limits.is_empty() {
		String::new()
	} else {
		format!(" (only {})", limits.join(" and "))
	}
}

/// A card split for a table: type, cost in icons, Might, then the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardColumns {
	pub kind: String,
	pub cost: Option<String>,
	pub might: Option<u32>,
	pub rules: String,
}

/// `Spell │ 2⚪ 1🟨 │ Action · kill a unit …` columns of a card.
pub fn card_columns(card: &CardDef) -> CardColumns {
	CardColumns {
		kind: format!("{:?}", card.card_type),
		cost: has_cost(card)
			.then(|| cost_icons(card.energy_cost, &card.power_symbols(), &card.domains)),
		might: card.might,
		rules: rules_parts(card, cost_icons).join(" · "),
	}
}

pub(super) fn has_cost(card: &CardDef) -> bool {
	matches!(
		card.card_type,
		CardType::Unit | CardType::Gear | CardType::Spell
	)
}

/// One-line rules summary of a card: `Unit · 3 energy · Might 3 · Tank`.
pub fn card_text(card: &CardDef) -> String {
	let mut parts = vec![format!("{:?}", card.card_type)];
	if has_cost(card) {
		parts.push(cost_text(
			card.energy_cost,
			&card.power_symbols(),
			&card.domains,
		));
	}
	if let Some(might) = card.might {
		parts.push(format!("Might {might}"));
	}
	parts.extend(rules_parts(card, cost_text));
	parts.join(" · ")
}

/// Speed, keywords, abilities and effects of a card, as short phrases.
pub(super) fn rules_parts(
	card: &CardDef,
	price: fn(u32, &[Power], &[Domain]) -> String,
) -> Vec<String> {
	let mut parts = Vec::new();
	match card.speed() {
		Speed::Action => parts.push("Action".into()),
		Speed::Reaction => parts.push("Reaction".into()),
		Speed::Normal => {}
	}
	for keyword in &card.keywords {
		let (name, value) = keyword.split_once(':').unwrap_or((keyword, ""));
		if matches!(name, "action" | "reaction" | "champion-tag") {
			continue;
		}
		let mut label = name[..1].to_uppercase() + &name[1..];
		if !value.is_empty() {
			label = format!("{label} {value}");
		}
		parts.push(label);
	}
	let place = matches!(card.card_type, CardType::Battlefield | CardType::Gear);
	parts.extend(
		card.triggers
			.iter()
			.map(|trigger| trigger_text(trigger, place)),
	);
	for ability in &card.activated {
		let mut cost = Vec::new();
		if ability.xp > 0 {
			cost.push(format!("Spend {} XP", ability.xp));
		}
		if ability.exhaust {
			cost.push("Exhaust".to_string());
		}
		if ability.energy > 0 || !ability.power.is_empty() || cost.is_empty() {
			cost.push(price(ability.energy, &ability.power, &card.domains));
		}
		let speed = match ability.speed() {
			Speed::Reaction => " (Reaction)",
			Speed::Action => " (Action)",
			Speed::Normal => "",
		};
		parts.push(format!(
			"{}: {}{speed}",
			cost.join(", "),
			effect_text(&ability.effect)
		));
	}
	for (label, grant) in [
		("Empowered", &card.empowered),
		("Attached unit gets", &card.equipment),
	] {
		if let Some(grant) = grant {
			let mut gains = Vec::new();
			if grant.might > 0 {
				gains.push(format!("+{} Might", grant.might));
			}
			for keyword in &grant.keywords {
				let (name, value) = keyword.split_once(':').unwrap_or((keyword, ""));
				let mut text = name[..1].to_uppercase() + &name[1..];
				if !value.is_empty() {
					text = format!("{text} {value}");
				}
				gains.push(text);
			}
			for trigger in &grant.triggers {
				gains.push(format!(
					"{:?}: {}",
					trigger.when,
					effect_text(&trigger.effect)
				));
			}
			parts.push(format!("{label}: {}", gains.join(", ")));
		}
	}
	for aura in &card.auras {
		parts.push(aura_text(aura));
	}
	for repeat in &card.repeat {
		parts.push(format!(
			"Repeat {}",
			price(repeat.energy, &repeat.power, &card.domains)
		));
	}
	if let Some(additional) = &card.additional {
		parts.push(format!(
			"You may pay {} as an additional cost",
			price(additional.energy, &additional.power, &card.domains)
		));
	}
	if let Some(flow) = &card.flow {
		let price = price(flow.energy, &flow.power, &card.domains);
		// Played from the trash by another keyword, it is not banished afterward.
		parts.push(match card.flow_if {
			None => format!("Flow {price} (from your trash, then banished)"),
			Some(_) => format!("You may play me from your trash for {price}"),
		});
	}
	if let Some(effect) = &card.effect {
		parts.push(effect_text(effect));
	}
	if card.champion {
		parts.push("Champion".into());
	}
	if card.partial {
		// Some printed text is not in play yet.
		parts.push("(⚠)".into());
	}
	parts
}

/// A triggered ability as a line: "When I conquer: draw a card". `here`: of a battlefield or a
/// gear, whose "hold" and "conquer" are its place's.
pub(super) fn trigger_text(trigger: &crate::cards::Trigger, here: bool) -> String {
	let when: String = match trigger.when {
		When::HOLD if here => "When you hold here".into(),
		When::CONQUER if here => "When you conquer here".into(),
		When::PLAYED => "When played".into(),
		When::PLAYED_FROM_FACEDOWN => "When you play me from face down".into(),
		When::ATTACK => "When I attack".into(),
		When::DEFEND => "When I defend".into(),
		When::CONQUER => "When I conquer".into(),
		When::DIES => "When I die".into(),
		When::START_OF_TURN => "At the start of your turn".into(),
		When::EACH_START_OF_TURN => "At the start of each player's turn".into(),
		When::HOLD => "When I hold".into(),
		When::END_OF_TURN => "At the end of your turn".into(),
		When::SHOWDOWN_START => "When a showdown starts here".into(),
		When::MOVE => "When I move".into(),
		When::MOVE_TO_BATTLEFIELD => "When I move to a battlefield".into(),
		When::WIN_COMBAT => "When I (or you) win a combat".into(),
		When::COMBAT_END => "When a combat that I was in ends".into(),
		When {
			on: On::YouPlay(filter),
			..
		} => play_text(&filter),
		When {
			on: On::OpponentPlays(filter),
			..
		} => play_text(&filter).replacen("When you play", "When an opponent plays", 1),
		When {
			on: On::PlayerPlays(filter),
			..
		} => play_text(&filter).replacen("When you play", "When a player plays", 1),
		When::FRIENDLY_UNIT_DIES => "When a friendly unit dies".into(),
		When::OTHER_FRIENDLY_UNIT_DIES => "When another friendly unit dies".into(),
		When::ENEMY_UNIT_DIES_HERE => "When an enemy unit here dies".into(),
		When::FRIENDLY_UNITS_DIE => "When one or more friendly units die".into(),
		When::ENEMY_UNITS_DIE => "When one or more enemy units die".into(),
		When::EXHAUSTED => "When I become exhausted".into(),
		When::CHOSEN => "When you choose me".into(),
		When::READIED => "When you ready me".into(),
		When::HIDE_HERE => "When you hide a card here".into(),
		When::YOU_HIDE => "When you hide a card".into(),
		When::YOU_SPEND_BUFF => "When you spend a buff".into(),
		When::YOU_DISCARD => "When you discard one or more cards".into(),
		When::YOU_RECYCLE => "When you recycle one or more cards".into(),
		When::OPPONENT_SCORES => "When an opponent scores".into(),
		When::YOU_PLAY_TOKEN => "When you play a token unit".into(),
		When::YOU_RECYCLE_RUNE => "When you recycle a rune".into(),
		When::EQUIPPED => "When you attach an Equipment to me".into(),
		When::ATTACHED => "As this is attached to a unit".into(),
		When::COMBAT_START => "When combat starts here".into(),
		other => watch_text(other),
	};
	let may = if trigger.optional { "you may " } else { "" };
	let condition = trigger
		.condition
		.as_ref()
		.map(|condition| format!(", if {}", condition_text(condition)))
		.unwrap_or_default();
	let once = if trigger.once_per_turn {
		" (the first time each turn)"
	} else {
		""
	};
	let effect = effect_text(&trigger.effect)
		// A repeat of a spell has the same words: its modes are those of this play.
		.replacen(
			"you haven't already chosen",
			"that hasn't been chosen this turn",
			1,
		);
	format!("{when}{once}{condition}: {may}{effect}")
}

/// Keywords as printed: `assault:3` → `[Assault 3]`; the ones no card prints, in words.
pub(super) fn keyword_list(keywords: &[String]) -> String {
	keywords
		.iter()
		.map(|keyword| {
			let (name, value) = keyword.split_once(':').unwrap_or((keyword, ""));
			match name {
				"assault-from-shield" => return "[Assault] equal to its [Shield]".to_string(),
				"bonus-damage" => return format!("{value} Bonus Damage"),
				"repeat-own-cost" => return "[Repeat] for its own cost".to_string(),
				"enters-ready" => return "\"I enter ready\"".to_string(),
				_ => {}
			}
			let name = crate::cards::Keyword::parse(name)
				.and_then(crate::cards::Keyword::printed)
				.map_or_else(|| capital(&name.replace('-', " ")), str::to_string);
			if value.is_empty() {
				format!("[{name}]")
			} else {
				format!("[{name} {value}]")
			}
		})
		.collect::<Vec<_>>()
		.join(" and ")
}

/// "When you play a spell that costs 5+ on an opponent's turn".
pub(super) fn play_text(filter: &PlayFilter) -> String {
	let mut text = format!(
		"When you play a {}",
		match filter.card_type {
			Some(CardType::Spell) => "spell",
			Some(CardType::Unit) => "unit",
			Some(CardType::Gear) => "gear",
			_ => "card",
		}
	);
	if let Some(energy) = filter.min_energy {
		text.push_str(&format!(" costing {energy}+ energy"));
	}
	if let Some(power) = filter.min_power {
		text.push_str(&format!(" with {power}+ power"));
	}
	if filter.facedown {
		text.push_str(" from face down");
	}
	if filter.opponent_turn {
		text.push_str(" on an opponent's turn");
	}
	text
}
