//! Keywords as the player sees them: the tag drawn in rules text (`[Action]`, `[Assault 2]`), the
//! name of an engine keyword key (`assault:2` -> "Assault 2") and a one-line explanation for the
//! card sheet's glossary. The explanations are short summaries of the rules (see
//! `games/riftbound/data/rules/index.yaml`), not the printed reminder text.

use arbiter_x_kernel_rift::CardDef;
use arbiter_x_kernel_rift::cards::{Act, Prohibition};
use arbiter_x_kernel_rift::view::CardView;

/// How a tag is colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
	/// When it can be played: Action, Reaction.
	Timing,
	/// Text that holds only in a state: Empowered, Mighty, Level N, Legion.
	Condition,
	/// A trigger label: Deathknell, Vision, Hunt.
	Trigger,
	/// What a card is or does (Tank, Assault 2, Stun, Add).
	Plain,
}

/// The kind of a tag, from its word ("Assault 2" counts as "Assault").
pub fn tag_kind(word: &str) -> TagKind {
	match base(word).to_ascii_lowercase().as_str() {
		"action" | "reaction" => TagKind::Timing,
		"empowered" | "buffed" | "mighty" | "level" | "legion" | "show off" => TagKind::Condition,
		"deathknell" | "vision" | "hunt" | "disarm" | "temporary" => TagKind::Trigger,
		_ => TagKind::Plain,
	}
}

/// The word without its number: "Assault 2" -> "Assault".
pub fn base(word: &str) -> &str {
	let trimmed = word.trim();
	match trimmed.rsplit_once(' ') {
		Some((name, number)) if number.chars().all(|c| c.is_ascii_digit()) => name,
		_ => trimmed,
	}
}

/// The shown name of an engine keyword key, or `None` for keys a player never reads
/// (`champion-tag:Mira`, trigger and condition rows of the card model).
pub fn display(key: &str) -> Option<String> {
	let (name, value) = match key.split_once(':') {
		Some((name, value)) => (name, Some(value.trim())),
		None => (key, None),
	};
	let shown = match name {
		"action" => "Action",
		"reaction" => "Reaction",
		"hidden" => "Hidden",
		"deflect" => "Deflect",
		"ganking" => "Ganking",
		"accelerate" => "Accelerate",
		"enters-ready" => "Enters ready",
		"enters-exhausted" => "Enters exhausted",
		"tank" => "Tank",
		"backline" => "Backline",
		"assault" => "Assault",
		"shield" => "Shield",
		"temporary" => "Temporary",
		"deploy" => "Deploy",
		"ambush" => "Ambush",
		"weaponmaster" => "Weaponmaster",
		"vision" => "Vision",
		"hunt" => "Hunt",
		"disarm" => "Disarm",
		"quick-draw" => "Quick-Draw",
		"unique" => "Unique",
		"untargetable" => "Untargetable",
		"uncounterable" => "Can't be countered",
		"repeat" => "Repeat",
		"flow" => "Flow",
		"legion" => "Legion",
		"deathknell" => "Deathknell",
		"no-combat-damage" => "Deals no combat damage",
		"play-to-open" => "Plays to an open battlefield",
		"play-to-occupied-enemy" => "Plays to an enemy battlefield",
		"play-to-enemies" => "Plays where enemies are",
		_ => return None,
	};
	Some(match value {
		Some(number) if number.chars().all(|c| c.is_ascii_digit()) && !number.is_empty() => {
			format!("{shown} {number}")
		}
		_ => shown.to_string(),
	})
}

/// The keyword name a "can't" shows as when it binds only its own object and always holds:
/// "I can't be chosen by enemy spells and abilities" (Untargetable), "This can't be countered.",
/// "I don't deal combat damage." The engine keeps them as prohibitions (rules: prohibition);
/// the others ("unless I'm in combat", "Units can't be played here") are read in the card's
/// text.
pub fn prohibition_name(prohibition: &Prohibition) -> Option<&'static str> {
	let plain = prohibition.whose.is_none()
		&& !prohibition.here
		&& !prohibition.weaker
		&& prohibition.before_turn == 0
		&& prohibition.condition.is_none();
	if plain {
		act_name(prohibition.cant)
	} else {
		None
	}
}

/// The keyword name of what an object can't do, for the acts that have one.
pub fn act_name(act: Act) -> Option<&'static str> {
	match act {
		Act::BeChosen => Some("Untargetable"),
		Act::BeCountered => Some("Can't be countered"),
		Act::DealCombatDamage => Some("Deals no combat damage"),
		_ => None,
	}
}

/// The names of the prohibitions in `list` that show as keywords ([`prohibition_name`]).
pub fn prohibition_names(list: &[Prohibition]) -> impl Iterator<Item = String> + '_ {
	list.iter().filter_map(prohibition_name).map(str::to_string)
}

/// What a card on the board was given this turn, as keys or names: its keywords, then the
/// "can't"s an effect gave it that read as keywords ("It can't be chosen by enemy spells and
/// abilities this turn": Untargetable).
pub fn given_this_turn(view: &CardView) -> Vec<String> {
	let mut given = view.turn_keywords.clone();
	for name in view
		.turn_prohibitions
		.iter()
		.filter_map(|act| act_name(*act))
	{
		if !given.iter().any(|known| known == name) {
			given.push(name.to_string());
		}
	}
	given
}

/// What a keyword means, in one or two sentences.
pub fn explain(word: &str) -> Option<&'static str> {
	Some(match base(word).to_ascii_lowercase().as_str() {
		"action" => "Can be played on your turn, or in a showdown when you have Focus.",
		"reaction" => {
			"Can be played any time you could act, even before spells and abilities resolve: on \
			 the opponent's turn or in a showdown."
		}
		"hidden" => {
			"On your turn, pay one Power of any domain to hide it facedown at a battlefield you \
			 control. From your next turn, play it there at Reaction speed, ignoring its cost."
		}
		"deflect" => {
			"An opponent's spell or ability that chooses this costs that much more Power, each \
			 time it chooses it."
		}
		"equip" => {
			"Pay the Equip cost to attach this gear to a unit you control. The unit gets what the \
			 gear gives."
		}
		"empower" => "Pay the cost to Empower this card (only if it is not Empowered yet).",
		"empowered" => "The text after it works only while this card is Empowered.",
		"ganking" => "This unit may move from one battlefield straight to another.",
		"add" => "Put Energy or Power in your pool to spend right away. It needs no chain.",
		"accelerate" => {
			"As you play this unit, you may pay 1 Energy and one Power of its domain more so it \
			 enters ready."
		}
		"enters ready" => "Enters the board ready instead of exhausted.",
		"enters exhausted" => "Enters the board exhausted.",
		"tank" => "Takes combat damage before the other units on its side.",
		"backline" => "Takes combat damage after the other units on its side.",
		"assault" => "Has that much more Might while attacking.",
		"shield" => "Has that much more Might while defending.",
		"temporary" => "Killed at the start of its controller's Beginning Phase.",
		"deploy" => {
			"This gear is played only to a battlefield. It is killed when an opponent holds that \
			 battlefield."
		}
		"repeat" => {
			"As you play this spell, you may pay the Repeat cost too: its effect then happens \
			 again, with its own choices."
		}
		"level" => "The text after it works only while you have that much XP or more.",
		"stun" => {
			"A stunned unit adds no Might to combat damage. Stun ends at the end of the turn."
		}
		"flow" => {
			"This spell may be played from your trash for its Flow cost; it is then banished."
		}
		"ambush" => {
			"Can be played to a battlefield where you have units, at Reaction speed when played \
			 there."
		}
		"buff" => {
			"A buff is a +1 Might counter. A unit holds one at most; it goes when the unit leaves \
			 the board."
		}
		"weaponmaster" => {
			"When you play this unit, you may attach an Equipment you control to it, paying its \
			 Equip cost less one Power."
		}
		"mighty" => "A unit with 5 Might or more is Mighty.",
		"vision" => "When this is played, look at the top card of your deck; you may recycle it.",
		"legion" => "The text after it works only if you played another card this turn.",
		"burn" => "Put that many cards from the top of your deck into your trash.",
		"predict" => {
			"Look at the top card (or that many cards) of your deck; recycle any of them, one at \
			 a time."
		}
		"hunt" => "When this conquers or holds, you gain that much XP (1 without a number).",
		"show off" => {
			"As you play this, you may show a card of that kind from your hand or the board. \
			 \"If you showed off\" then holds."
		}
		"quick-draw" => {
			"This gear has Reaction, and when you play it, it attaches to a unit you control."
		}
		"disarm" => "When this attacks, an enemy unit here gets that much less Might this turn.",
		"deathknell" => "The text after it happens when this dies.",
		"unique" => "A deck may hold only one card of this name.",
		"untargetable" => "Enemy spells and abilities can't choose this.",
		"can't be countered" => "Nothing can counter this.",
		"deals no combat damage" => "Adds no Might to combat damage.",
		"plays to an open battlefield" => {
			"May be played to a battlefield no one controls and no unit is at."
		}
		"plays to an enemy battlefield" => {
			"May be played to a battlefield an opponent controls, with their units there."
		}
		"plays where enemies are" => {
			"May be played to a battlefield with enemy units, even where you have none."
		}
		_ => return None,
	})
}

/// Every keyword a card shows, once each, in order: the tags of its text, then its engine
/// keywords and the "can't"s that read as keywords ([`prohibition_name`]), what its Equipment
/// gives, then `extra` (what was given this turn, [`given_this_turn`]).
pub fn on_card(card: &CardDef, extra: &[String]) -> Vec<String> {
	let mut words: Vec<String> = Vec::new();
	let mut add = |word: String| {
		if !words
			.iter()
			.any(|known| base(known).eq_ignore_ascii_case(base(&word)))
		{
			words.push(word);
		}
	};
	if let Some(text) = &card.text {
		let mut rest = text.as_str();
		while let Some(open) = rest.find('[') {
			let after = &rest[open + 1..];
			let Some(close) = after.find(']') else {
				break;
			};
			let inner = &after[..close];
			if explain(inner).is_some() {
				add(inner.to_string());
			}
			rest = &after[close + 1..];
		}
	}
	let mut keys: Vec<String> = card.keywords.clone();
	keys.extend(prohibition_names(&card.prohibitions));
	if let Some(grant) = &card.equipment {
		keys.extend(grant.keywords.iter().cloned());
		keys.extend(prohibition_names(&grant.prohibitions));
	}
	keys.extend(extra.iter().cloned());
	for key in &keys {
		let shown = display(key).unwrap_or_else(|| key.clone());
		if explain(&shown).is_some() {
			add(shown);
		}
	}
	words
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keys_read_as_names() {
		assert_eq!(display("assault:2").as_deref(), Some("Assault 2"));
		assert_eq!(display("enters-ready").as_deref(), Some("Enters ready"));
		assert_eq!(display("champion-tag:Mira"), None);
		assert_eq!(base("Shield 3"), "Shield");
	}

	/// Every tag written in a card's text and every engine key with a name has an explanation.
	/// Tags are colored by kind: timing, conditions and trigger labels, the rest plain.
	#[test]
	fn tags_have_kinds() {
		assert_eq!(tag_kind("Reaction"), TagKind::Timing);
		assert_eq!(tag_kind("Level 6"), TagKind::Condition);
		assert_eq!(tag_kind("Deathknell"), TagKind::Trigger);
		assert_eq!(tag_kind("Assault 2"), TagKind::Plain);
	}

	/// The "can't"s that were keywords show again as badges: only those that bind their own
	/// object and always hold.
	#[test]
	fn prohibitions_read_as_keywords() {
		let card: CardDef = serde_norway::from_str(
			"id: test:p\nname: P\ncard_type: unit\nprohibitions:\n- cant: be_chosen\n- cant: \
			 move\n- cant: play_units\n  whose: any\n  here: true\n- cant: deal_combat_damage\n  \
			 condition: { is: in_combat, who: me }\n",
		)
		.unwrap();
		let words = on_card(&card, &["no-such-key".to_string()]);
		assert_eq!(words, vec!["Untargetable".to_string()]);
		let words = on_card(&card, &["Can't be countered".to_string()]);
		assert!(words.contains(&"Can't be countered".to_string()));
		assert!(words.iter().all(|word| explain(word).is_some()));
	}

	#[test]
	fn every_keyword_is_explained() {
		let packs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/packs");
		let Ok(pack) = arbiter_x_kernel_rift::pack::CardPack::load(&packs) else {
			return;
		};
		assert!(
			pack.pool.iter().count() > 1000,
			"the card pack was not read"
		);
		let mut missing = std::collections::BTreeSet::new();
		for card in pack.pool.iter() {
			if let Some(text) = &card.text {
				let mut rest = text.as_str();
				while let Some(open) = rest.find('[') {
					let after = &rest[open + 1..];
					let Some(close) = after.find(']') else {
						break;
					};
					let inner = &after[..close];
					let icon = arbiter_x_kernel_rift::cards::Domain::named(inner).is_some()
						|| matches!(inner, "Rainbow" | ">" | ">>");
					if !icon && explain(inner).is_none() {
						missing.insert(inner.to_string());
					}
					rest = &after[close + 1..];
				}
			}
			for key in &card.keywords {
				if let Some(shown) = display(key)
					&& explain(&shown).is_none()
				{
					missing.insert(shown);
				}
			}
			for name in prohibition_names(&card.prohibitions) {
				if explain(&name).is_none() {
					missing.insert(name);
				}
			}
		}
		assert!(
			missing.is_empty(),
			"keywords without an explanation: {missing:?}"
		);
	}
}
