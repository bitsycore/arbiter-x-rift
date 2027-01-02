//! A card pool with a name index, and deck lists read against it.
//!
//! Card packs give one ([`crate::pack::CardPack::library`]); so does the text recognizer (the
//! `arbiter-x-kernel-rift-recognizer` tool, which is not part of the engine).

use std::collections::BTreeMap;
use std::sync::Arc;

use arbiter_x_kernel::CardId;

use crate::cards::CardPool;
use crate::setup::DeckList;

/// Cards with a name index for deck lists.
#[derive(Debug, Clone, Default)]
pub struct CardLibrary {
	pub pool: Arc<CardPool>,
	/// Normalized name → card id (one printing per name).
	pub by_name: BTreeMap<String, CardId>,
}

pub use arbiter_x_kernel::vocab::normalize_name;

impl CardLibrary {
	/// The card a line names: by its name, a legend's title alone, or its id, with or without
	/// the game's prefix, as a pack writes it or as it is printed (`ogn-003-298`, `OGN-003/298`).
	pub fn card(&self, line: &str) -> Option<&CardId> {
		let key = normalize_name(line);
		if let Some(id) = self.by_name.get(&key) {
			return Some(id);
		}
		// Legends are sometimes listed by their title only ("Tide Caller" for "Mira, Tide Caller").
		if let Some((_, title)) = key.split_once(", ")
			&& let Some(id) = self.by_name.get(title)
		{
			return Some(id);
		}
		let key = line.trim().to_lowercase().replace('/', "-");
		[CardId::new(format!("rb:{key}")), CardId::new(key)]
			.iter()
			.find_map(|id| self.pool.get(id))
			.map(|card| &card.id)
	}
}

/// Parses a deck list:
///
/// ```text
/// Legend
/// 1 Mira, Tide Caller
/// Champion
/// 1 Mira, Demolitionist
/// Main Deck
/// 3 ogn-003-298
/// Battlefields
/// 1 Drowned Shrine
/// Rune Pool
/// 6 Fury Rune
/// ```
///
/// A card is named, or given by its id ([`CardLibrary::card`]).
/// Section names are case-insensitive (`Runes` = `Rune Pool`); `Extra Legends` lists the legends
/// chosen besides the starting one (rules: deck.extra-legends); `Sideboard` lists the cards
/// kept beside the deck (rules: deck.sideboard); `Tokens` and `#` comments are ignored; a
/// printing suffix like `(OGN-123/298)` is allowed after the name.
pub fn parse_deck(text: &str, library: &CardLibrary) -> Result<DeckList, String> {
	#[derive(Clone, Copy)]
	enum Section {
		Legend,
		Champion,
		Main,
		Battlefields,
		Runes,
		Ignored,
		ExtraLegends,
		Sideboard,
	}
	let section = |header: &str| match header {
		"legend" => Some(Section::Legend),
		// rules: deck.extra-legends.
		"extra legends" | "legends" => Some(Section::ExtraLegends),
		"champion" | "chosen champion" => Some(Section::Champion),
		"main deck" | "maindeck" | "main" | "deck" => Some(Section::Main),
		"battlefields" | "battlefield" => Some(Section::Battlefields),
		"rune pool" | "runes" | "rune deck" => Some(Section::Runes),
		// rules: deck.sideboard.
		"sideboard" | "side" | "side deck" => Some(Section::Sideboard),
		"tokens" => Some(Section::Ignored),
		_ => None,
	};
	let mut legend = None;
	let mut champion = None;
	let mut main_deck = Vec::new();
	let mut rune_deck = Vec::new();
	let mut battlefields = Vec::new();
	let mut extra_legends = Vec::new();
	let mut sideboard = Vec::new();
	let mut unknown = Vec::new();
	let mut named = 0;
	for line in arbiter_x_kernel::decks::lines(text, section) {
		if matches!(line.section, Some(Section::Ignored)) {
			continue;
		}
		let Some(id) = library.card(line.name) else {
			unknown.push(line.name.to_string());
			continue;
		};
		// Before the copies are made: every line may ask for many, and a line of none is one.
		named += line.count.max(1) as usize;
		if named > DeckList::MOST {
			return Err(format!("more than {} cards", DeckList::MOST));
		}
		let ids = std::iter::repeat_n(id.clone(), line.count as usize);
		match line.section {
			Some(Section::Legend) => legend = Some(id.clone()),
			Some(Section::ExtraLegends) => extra_legends.push(id.clone()),
			Some(Section::Champion) => champion = Some(id.clone()),
			Some(Section::Main) => main_deck.extend(ids),
			Some(Section::Battlefields) => battlefields.extend(ids),
			Some(Section::Runes) => rune_deck.extend(ids),
			Some(Section::Sideboard) => sideboard.extend(ids),
			None => return Err(format!("`{}` is outside any section", line.name)),
			Some(Section::Ignored) => {}
		}
	}
	if !unknown.is_empty() {
		return Err(format!("unknown cards: {}", unknown.join(", ")));
	}
	Ok(DeckList {
		extra_legends,
		sideboard,
		legend: legend.ok_or("no Legend section")?,
		champion: champion.ok_or("no Champion section")?,
		main_deck,
		rune_deck,
		battlefields,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_agree_across_sources() {
		assert_eq!(normalize_name("Mira - Tide Caller"), "mira, tide caller");
		assert_eq!(normalize_name(" Ka’Ra (OGN-123/298) "), "ka'ra");
	}

	#[test]
	fn a_deck_needs_its_sections_and_known_cards() {
		let mut library = CardLibrary::default();
		for name in ["Legend", "Champion", "Zap"] {
			library
				.by_name
				.insert(normalize_name(name), CardId::new(name));
		}
		let deck = parse_deck(
			"Legend\n1 Legend\nChampion\n1 Champion\nMain Deck\n3x Zap",
			&library,
		)
		.unwrap();
		assert_eq!(deck.main_deck.len(), 3);
		assert!(deck.sideboard.is_empty());
		let deck = parse_deck(
			"Legend:\n1 Legend\nChampion:\n1 Champion\nMainDeck:\n3 Zap\nSideboard:\n2 Zap\nTokens:\n1 Nobody",
			&library,
		)
		.unwrap();
		assert_eq!(deck.sideboard.len(), 2);
		assert!(parse_deck("Legend\n1 Nobody", &library).is_err());
		// By id, as a pack writes it or as it is printed.
		for id in ["rb:abc-001-298", "abc-t01"] {
			let card =
				crate::cards::CardDef::simple(id, "Bolt", crate::cards::CardType::Spell, &[]);
			Arc::make_mut(&mut library.pool).insert(card);
		}
		let deck = parse_deck(
			"Legend\n1 Legend\nChampion\n1 Champion\nMain Deck\n1 Zap\n2 abc-001-298\n1 ABC-001/298\n1 rb:abc-001-298\n1 abc-t01",
			&library,
		)
		.unwrap();
		let ids: Vec<&str> = deck.main_deck.iter().map(|id| &*id.0).collect();
		let bolt = "rb:abc-001-298";
		assert_eq!(ids, ["Zap", bolt, bolt, bolt, bolt, "abc-t01"]);
		let error = parse_deck("Legend\n1 Legend\nMain Deck\n1 abc-002-298", &library);
		assert!(error.unwrap_err().contains("abc-002-298"));
		assert!(parse_deck("Main Deck\n1 Zap", &library).is_err());
	}

	#[test]
	fn a_list_cannot_fill_the_memory() {
		let mut library = CardLibrary::default();
		library
			.by_name
			.insert(normalize_name("Zap"), CardId::new("Zap"));
		let head = "Legend\n1 Zap\nChampion\n1 Zap\nMain Deck\n";
		let most = parse_deck(&format!("{head}{} Zap", DeckList::MOST - 2), &library);
		assert_eq!(most.unwrap().main_deck.len(), DeckList::MOST - 2);
		// Each line is under the limit of a line: together they would be 100 million cards.
		let none = format!("{head}{}", "0 Zap\n".repeat(DeckList::MOST));
		assert!(
			parse_deck(&none, &library).is_err(),
			"nor are lines of none"
		);
		let text = format!("{head}{}", "999 Zap\n".repeat(100_000));
		assert!(
			parse_deck(&text, &library)
				.unwrap_err()
				.contains("more than")
		);
	}
}
