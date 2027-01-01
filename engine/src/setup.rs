//! Game setup input and deck construction checks.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cards::{CardPool, CardType, Keyword};
use crate::state::Mode;
use arbiter_x_kernel::decks::{self, BanList};
use arbiter_x_kernel::vocab::normalize_name;
use arbiter_x_kernel::{CardId, PlayerId};

/// A player's registered deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckList {
	pub legend: CardId,
	/// The Chosen Champion (starts in the Champion Zone; counts toward the 40).
	pub champion: CardId,
	/// The rest of the Main Deck.
	pub main_deck: Vec<CardId>,
	pub rune_deck: Vec<CardId>,
	pub battlefields: Vec<CardId>,
	/// "Choose 3 different legends in addition to your starting legend." (rules:
	/// deck.extra-legends).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub extra_legends: Vec<CardId>,
	/// Cards kept beside the deck for a match of several games (rules: deck.sideboard): 10
	/// or fewer Main Deck cards, swapped one for one with the Main Deck between two games. A
	/// game does not use them.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub sideboard: Vec<CardId>,
}

impl DeckList {
	/// The most cards a Constructed sideboard holds (rules: deck.sideboard).
	pub const SIDEBOARD: usize = 10;

	/// The most cards a list may name. No rule says it: a list from a file or another player
	/// cannot fill the memory (a card may allow any number of its copies).
	pub const MOST: usize = 1000;

	/// The cards that may be the Chosen Champion between two games of a match (rules:
	/// deck.sideboard): the champion units of the Main Deck with the legend's champion tag,
	/// the chosen one first, one of each name.
	pub fn champions(&self, pool: &CardPool) -> Vec<CardId> {
		let Some(tag) = pool.get(&self.legend).map(champion_tag) else {
			return vec![self.champion.clone()];
		};
		let mut found: Vec<CardId> = Vec::new();
		for id in core::iter::once(&self.champion).chain(&self.main_deck) {
			let fits = pool.get(id).is_some_and(|card| {
				card.card_type == CardType::Unit
					&& card.champion
					&& !card.signature
					&& has_champion_tag(card, &tag)
			});
			if fits && !found.contains(id) {
				found.push(id.clone());
			}
		}
		found
	}

	/// Another card of the Main Deck becomes the Chosen Champion, and the one it replaces
	/// goes to the Main Deck. False if `card` is not in the Main Deck.
	pub fn choose_champion(&mut self, card: &CardId) -> bool {
		let Some(at) = self.main_deck.iter().position(|each| each == card) else {
			return false;
		};
		core::mem::swap(&mut self.main_deck[at], &mut self.champion);
		true
	}

	/// A copy of `out` leaves the Main Deck for the sideboard and a copy of `card` comes in.
	/// False if one of them is not there.
	pub fn swap_in(&mut self, out: &CardId, card: &CardId) -> bool {
		decks::swap(&mut self.main_deck, &mut self.sideboard, out, card)
	}

	/// The same cards as `other`, however they are split between the Chosen Champion, the
	/// Main Deck and the sideboard: `other` after sideboarding.
	pub fn same_cards(&self, other: &DeckList) -> bool {
		fn all(deck: &DeckList) -> impl Iterator<Item = &CardId> {
			core::iter::once(&deck.champion)
				.chain(&deck.main_deck)
				.chain(&deck.sideboard)
		}
		self.legend == other.legend
			&& self.extra_legends == other.extra_legends
			&& self.rune_deck == other.rune_deck
			&& self.battlefields == other.battlefields
			&& self.main_deck.len() == other.main_deck.len()
			&& decks::same_cards(all(self), all(other))
	}
}

/// Hooks to start a game from a specific situation (scenarios, puzzles, tests).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestOverrides {
	/// Force the first player instead of choosing randomly.
	pub first_player: Option<PlayerId>,
	/// The battlefield a player brings, one of their deck's three, instead of one at random:
	/// a match where each player chooses theirs before a game (a best of three).
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub battlefields: BTreeMap<PlayerId, CardId>,
	/// Skip the mulligan decisions (everyone keeps).
	pub skip_mulligan: bool,
	/// Starting points per player.
	pub points: BTreeMap<PlayerId, u32>,
	/// Starting XP per player.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub xp: BTreeMap<PlayerId, u32>,
	/// Battlefield controllers at game start, by battlefield index.
	pub battlefield_controllers: BTreeMap<u8, PlayerId>,
	/// Skip deck construction validation (synthetic decks).
	pub skip_deck_validation: bool,
	/// Replace the opening hand with these cards (the drawn cards go back to the Main Deck).
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub hand: BTreeMap<PlayerId, Vec<CardId>>,
	/// Extra permanents (units ready) in each base at game start.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub base: BTreeMap<PlayerId, Vec<CardId>>,
	/// Runes channeled from the Rune Deck to the base before the first turn.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub runes: BTreeMap<PlayerId, u32>,
	/// Units (ready) at battlefields at game start: battlefield index → controller → cards.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub battlefield_units: BTreeMap<u8, BTreeMap<PlayerId, Vec<CardId>>>,
	/// Cards put on top of the Main Deck (first = top) after the opening hand.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub deck_top: BTreeMap<PlayerId, Vec<CardId>>,
	/// Cards in each trash at game start (first = bottom).
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub trash: BTreeMap<PlayerId, Vec<CardId>>,
}

/// Everything needed to create a game (besides the card pool and seed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSetup {
	pub mode: Mode,
	/// One deck per seat, seat 0 = `P1`.
	pub decks: Vec<DeckList>,
	#[serde(default)]
	pub overrides: TestOverrides,
	/// Players asked even a question with one answer (`PlayerState.ask_single`): the people
	/// at a screen, not bots.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub ask_single: Vec<PlayerId>,
}

/// A legend's champion tag (rules: deck.champion-tag): its `champion-tag:X` keyword, else
/// the part of its name before the comma ("Mira, Tide Caller" -> "Mira"), which every
/// printed legend carries as a tag.
pub fn champion_tag(legend: &crate::cards::CardDef) -> String {
	legend
		.keywords
		.iter()
		.find_map(|keyword| {
			keyword
				.split_once(':')
				.filter(|(key, _)| *key == Keyword::ChampionTag.name())
				.map(|(_, value)| value.to_string())
		})
		.unwrap_or_else(|| {
			legend
				.name
				.split(',')
				.next()
				.unwrap_or_default()
				.trim()
				.to_string()
		})
}

/// True if the card carries the champion tag (compared without case).
fn has_champion_tag(card: &crate::cards::CardDef, tag: &str) -> bool {
	let tag = normalize_name(tag);
	card.tags
		.iter()
		.any(|written| normalize_name(written) == tag)
}

/// Constructed deck rules under the Core Rules alone, no ban list: see [`validate_deck_with`].
pub fn validate_deck(pool: &CardPool, player: PlayerId, deck: &DeckList) -> Result<(), SetupError> {
	validate_deck_with(pool, player, deck, &BanList::default())
}

/// Constructed deck rules (rules: deck.construction, 103): a Champion Legend; a Chosen
/// Champion that is a champion unit (not a Signature card) with the legend's champion tag
/// (rules: deck.champion-tag); 40 or more Main Deck cards counting the champion; at most 3
/// copies of a name (the champion counted), one of a Unique card (rules: keyword.unique); at
/// most 3 Signature cards in all, each with the legend's champion tag (rules:
/// deck.signature); every card in the legend's domain identity; 12 runes of the identity; 3
/// battlefields with different names; a sideboard of 10 or fewer Main Deck cards, their
/// copies counted with the Main Deck's (rules: deck.sideboard); and no card the format's ban
/// list names (`rules`, rules: deck.ban-list).
pub fn validate_deck_with(
	pool: &CardPool,
	player: PlayerId,
	deck: &DeckList,
	rules: &BanList,
) -> Result<(), SetupError> {
	let invalid = |reason: String| SetupError::InvalidDeck { player, reason };
	// rules 185-186: a token is not a card, and exists only on the board or the chain.
	let lookup = |id: &CardId| match pool.get(id) {
		None => Err(SetupError::UnknownCard(id.0.to_string())),
		Some(card) if card.token => Err(invalid(format!(
			"`{}` is a token, not a card of a deck",
			card.name
		))),
		Some(card) => Ok(card),
	};

	let legend = lookup(&deck.legend)?;
	if legend.card_type != CardType::Legend {
		return Err(invalid(format!("`{}` is not a legend", legend.name)));
	}
	let identity = &legend.domains;
	let champion = lookup(&deck.champion)?;
	if champion.card_type != CardType::Unit || !champion.champion || champion.signature {
		return Err(invalid(format!(
			"`{}` is not a champion unit",
			champion.name
		)));
	}
	// rules: deck.extra-legends. Up to 3 more legends, all of different names, and only with a
	// card that asks for them.
	if !deck.extra_legends.is_empty() {
		let asked = std::iter::once(&deck.champion)
			.chain(&deck.main_deck)
			.filter_map(|id| pool.get(id))
			.any(|card| card.has_keyword(Keyword::ExtraLegends));
		if !asked {
			return Err(invalid(
				"extra legends without a card that uses them".into(),
			));
		}
		if deck.extra_legends.len() > 3 {
			return Err(invalid("more than 3 extra legends".into()));
		}
		let mut names = vec![normalize_name(&legend.name)];
		for id in &deck.extra_legends {
			let extra = lookup(id)?;
			if extra.card_type != CardType::Legend {
				return Err(invalid(format!("`{}` is not a legend", extra.name)));
			}
			let name = normalize_name(&extra.name);
			if names.contains(&name) {
				return Err(invalid(format!(
					"the legend `{}` is chosen twice",
					extra.name
				)));
			}
			names.push(name);
		}
	}
	// rules: deck.champion-tag. The Chosen Champion shares the legend's champion tag (103.3.a).
	let tag = champion_tag(legend);
	if !has_champion_tag(champion, &tag) {
		return Err(invalid(format!(
			"`{}` is not a {tag} champion (the legend's champion tag)",
			champion.name
		)));
	}
	if deck.main_deck.len() + 1 < 40 {
		return Err(invalid(format!(
			"main deck has {} cards, at least 40 required",
			deck.main_deck.len() + 1
		)));
	}
	if deck.main_deck.len() > DeckList::MOST {
		return Err(invalid(format!(
			"main deck has {} cards, at most {}",
			deck.main_deck.len() + 1,
			DeckList::MOST + 1
		)));
	}
	// rules: deck.sideboard. 10 or fewer cards the Main Deck could hold; the copies of a name
	// are counted over both (601.1.c).
	if deck.sideboard.len() > DeckList::SIDEBOARD {
		return Err(invalid(format!(
			"sideboard has {} cards, at most {}",
			deck.sideboard.len(),
			DeckList::SIDEBOARD
		)));
	}
	let mut copies = Vec::new();
	let mut signatures = 0;
	let main = deck.main_deck.len() + 1;
	for (at, id) in deck
		.main_deck
		.iter()
		.chain(core::iter::once(&deck.champion))
		.chain(&deck.sideboard)
		.enumerate()
	{
		let card = lookup(id)?;
		if matches!(
			card.card_type,
			CardType::Rune | CardType::Battlefield | CardType::Legend
		) {
			return Err(invalid(format!(
				"`{}` cannot be in the {}",
				card.name,
				if at < main { "main deck" } else { "sideboard" }
			)));
		}
		if !card.domains.iter().all(|domain| identity.contains(domain)) {
			return Err(invalid(format!(
				"`{}` is outside the domain identity",
				card.name
			)));
		}
		// rules: deck.signature. At most 3 Signature cards, all of the legend's champion
		// (103.3.d); a Unique one still counts (825.3).
		if card.signature {
			if !has_champion_tag(card, &tag) {
				return Err(invalid(format!(
					"`{}` is a Signature card of another champion (not {tag})",
					card.name
				)));
			}
			signatures += 1;
			if signatures > 3 {
				return Err(invalid("more than 3 Signature cards".into()));
			}
		}
		// rules: keyword.unique. One copy of a Unique card per deck (825.3.a).
		// rules: deck.any-number. "Your deck can have any number of cards named …".
		let most = if card.has_keyword(Keyword::Unique) {
			Some(1)
		} else if card.has_keyword(Keyword::AnyNumber) {
			None
		} else {
			Some(3)
		};
		copies.push(((card.name.as_str(), most == Some(1)), most));
	}
	if let Some(((name, unique), _)) = decks::over_limit(copies).into_iter().next() {
		return Err(invalid(if unique {
			format!("`{name}` is Unique: only one copy allowed")
		} else {
			format!("more than 3 copies of `{name}`")
		}));
	}
	if deck.rune_deck.len() != 12 {
		return Err(invalid(format!(
			"rune deck has {} cards, exactly 12 required",
			deck.rune_deck.len()
		)));
	}
	for id in &deck.rune_deck {
		let card = lookup(id)?;
		if card.card_type != CardType::Rune
			|| !card.domains.iter().all(|domain| identity.contains(domain))
		{
			return Err(invalid(format!(
				"`{}` is not a rune of the domain identity",
				card.name
			)));
		}
	}
	if deck.battlefields.len() != 3 {
		return Err(invalid(format!(
			"{} battlefields, exactly 3 required",
			deck.battlefields.len()
		)));
	}
	let mut names = Vec::new();
	for id in &deck.battlefields {
		let card = lookup(id)?;
		if card.card_type != CardType::Battlefield {
			return Err(invalid(format!("`{}` is not a battlefield", card.name)));
		}
		if names.contains(&card.name.as_str()) {
			return Err(invalid(format!("duplicate battlefield `{}`", card.name)));
		}
		names.push(card.name.as_str());
	}
	// rules: deck.ban-list. Format legality (103.3.e): no card of a banned name anywhere.
	for id in core::iter::once(&deck.legend)
		.chain(core::iter::once(&deck.champion))
		.chain(&deck.main_deck)
		.chain(&deck.rune_deck)
		.chain(&deck.battlefields)
		.chain(&deck.sideboard)
	{
		let card = lookup(id)?;
		if rules.holds(&card.name) {
			return Err(invalid(format!("`{}` is banned", card.name)));
		}
	}
	Ok(())
}

/// A game that cannot be created.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetupError {
	#[error("expected {expected} decks for this mode, got {actual}")]
	WrongPlayerCount { expected: usize, actual: usize },
	#[error("unknown card `{0}`")]
	UnknownCard(String),
	#[error("invalid deck for {player}: {reason}")]
	InvalidDeck { player: PlayerId, reason: String },
	#[error("invalid setup: {0}")]
	Invalid(String),
}

/// A synthetic deck over `CardPool::test_pool()` that uses the basic mechanics (units with
/// keywords, Action/Reaction spells, card draw). Skip deck validation when using it.
#[cfg(feature = "test-cards")]
pub fn mixed_test_deck() -> DeckList {
	/// The Main Deck, a data file beside the test pack: COPIES CARD a line.
	const MAIN: &str = include_str!("../../tests/packs/fuzz-main-deck.txt");
	let main_deck = MAIN
		.lines()
		.map(str::trim)
		.filter(|line| !line.is_empty() && !line.starts_with('#'))
		.flat_map(|line| {
			let (count, card) = line.split_once(' ').expect("COPIES CARD");
			let count: usize = count.parse().expect("a number of copies");
			std::iter::repeat_n(CardId::new(card), count)
		})
		.collect();
	DeckList {
		sideboard: Vec::new(),
		extra_legends: vec![
			CardId::new("test:legend-sands"),
			CardId::new("test:legend-iron"),
		],
		legend: CardId::new("test:legend-scholar"),
		champion: CardId::new("test:champion"),
		main_deck,
		rune_deck: (0..12)
			.map(|index| {
				CardId::new(if index % 2 == 0 {
					"test:rune-fury"
				} else {
					"test:rune-calm"
				})
			})
			.collect(),
		battlefields: [9, 7, 8]
			.iter()
			.map(|index| CardId::new(format!("test:battlefield-{index}")))
			.collect(),
	}
}

#[cfg(all(test, feature = "test-cards"))]
mod tests {
	use super::*;

	/// The mixed test deck cut to legal copy counts, as a starting point.
	fn legal_deck() -> DeckList {
		let mut deck = mixed_test_deck();
		let mut seen: BTreeMap<CardId, u32> = BTreeMap::new();
		deck.main_deck.retain(|id| {
			let count = seen.entry(id.clone()).or_insert(0);
			*count += 1;
			*count <= 3
		});
		deck
	}

	#[test]
	fn a_sideboard_is_small_and_counts_copies() {
		// rules: deck.sideboard.
		let pool = CardPool::test_pool();
		let mut deck = legal_deck();
		let card = deck.main_deck[0].clone();
		let copies = deck.main_deck.iter().filter(|id| **id == card).count();
		deck.sideboard = vec![card.clone(); 3 - copies.min(3)];
		assert!(validate_deck(&pool, PlayerId(0), &deck).is_ok());
		deck.sideboard.push(card.clone());
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("more than 3 copies"), "{error}");
		deck.sideboard = vec![CardId::new("test:filler-unit"); 11];
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("sideboard has 11"), "{error}");
		deck.sideboard = vec![CardId::new("test:rune-fury")];
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("sideboard"), "{error}");
	}

	#[test]
	fn sideboarding_swaps_one_for_one() {
		// rules: deck.sideboard.
		let pool = CardPool::test_pool();
		let registered = {
			let mut deck = legal_deck();
			deck.sideboard = vec![CardId::new("test:side-a"), CardId::new("test:side-b")];
			deck
		};
		let mut deck = registered.clone();
		let out = deck.main_deck[0].clone();
		assert!(deck.swap_in(&out, &CardId::new("test:side-a")));
		assert!(!deck.swap_in(&out, &CardId::new("test:nobody")));
		assert_eq!(deck.main_deck.len(), registered.main_deck.len());
		assert!(deck.sideboard.contains(&out));
		assert!(deck.same_cards(&registered));
		let mut other = deck.clone();
		other.sideboard.pop();
		assert!(!other.same_cards(&registered));
		// The Chosen Champion changes place with a champion of the Main Deck.
		let champions = deck.champions(&pool);
		assert_eq!(champions.first(), Some(&deck.champion));
		let before = deck.champion.clone();
		assert!(!deck.choose_champion(&CardId::new("test:nobody")));
		let first = deck.main_deck[1].clone();
		assert!(deck.choose_champion(&first));
		assert_eq!(deck.champion, first);
		assert!(deck.main_deck.contains(&before));
		assert!(deck.same_cards(&registered));
	}

	#[test]
	fn unique_allows_one_copy() {
		let pool = CardPool::test_pool();
		let mut deck = legal_deck();
		let base = validate_deck(&pool, PlayerId(0), &deck);
		assert!(base.is_ok(), "{base:?}");
		deck.main_deck.push(CardId::new("test:hero"));
		assert!(validate_deck(&pool, PlayerId(0), &deck).is_ok());
		deck.main_deck.push(CardId::new("test:hero"));
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("Unique"), "{error}");
	}

	/// The test pool plus a card built by `make` from a plain Fury spell.
	fn pool_with(id: &str, make: impl FnOnce(&mut crate::cards::CardDef)) -> CardPool {
		let mut pool = CardPool::test_pool();
		let mut card =
			crate::cards::CardDef::simple(id, id, CardType::Spell, &[crate::cards::Domain::Fury]);
		make(&mut card);
		pool.insert(card);
		pool
	}

	#[test]
	fn a_deck_of_any_number_has_a_size_limit() {
		let pool = pool_with("test:swarm", |card| {
			card.keywords.push("any-number".into());
		});
		let mut deck = legal_deck();
		let more = DeckList::MOST - deck.main_deck.len();
		deck.main_deck
			.extend(std::iter::repeat_n(CardId::new("test:swarm"), more));
		assert!(validate_deck(&pool, PlayerId(0), &deck).is_ok());
		deck.main_deck.push(CardId::new("test:swarm"));
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("at most"), "{error}");
	}

	#[test]
	fn champion_needs_the_legend_tag() {
		// rules: deck.champion-tag (103.3.a).
		let pool = pool_with("test:rival-champion", |card| {
			card.card_type = CardType::Unit;
			card.champion = true;
			card.might = Some(3);
			card.tags = vec!["Rival".into()];
		});
		let mut deck = legal_deck();
		assert!(validate_deck(&pool, PlayerId(0), &deck).is_ok());
		deck.champion = CardId::new("test:rival-champion");
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("not a test champion"), "{error}");
		// A signature unit with the right tag can't be the Chosen Champion either.
		let pool = pool_with("test:signature-champion", |card| {
			card.card_type = CardType::Unit;
			card.champion = true;
			card.signature = true;
			card.might = Some(3);
			card.tags = vec!["test".into()];
		});
		deck.champion = CardId::new("test:signature-champion");
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("not a champion unit"), "{error}");
	}

	#[test]
	fn champion_tag_comes_from_the_legend_name() {
		let mut legend =
			crate::cards::CardDef::simple("x", "Mira, Tide Caller", CardType::Legend, &[]);
		assert_eq!(champion_tag(&legend), "Mira");
		legend.keywords.push("champion-tag:Powder".into());
		assert_eq!(champion_tag(&legend), "Powder");
	}

	#[test]
	fn at_most_three_signature_cards() {
		// rules: deck.signature (103.3.d, 825.3).
		let mut pool = pool_with("test:signature-a", |card| {
			card.signature = true;
			card.tags = vec!["test".into()];
		});
		for id in ["test:signature-b", "test:signature-other"] {
			let mut card = pool.get(&CardId::new("test:signature-a")).unwrap().clone();
			card.id = CardId::new(id);
			card.name = id.into();
			if id.ends_with("other") {
				card.tags = vec!["Other".into()];
			}
			pool.insert(card);
		}
		let mut deck = legal_deck();
		deck.main_deck
			.extend(std::iter::repeat_n(CardId::new("test:signature-a"), 2));
		deck.main_deck.push(CardId::new("test:signature-b"));
		let ok = validate_deck(&pool, PlayerId(0), &deck);
		assert!(ok.is_ok(), "three signature cards of two names: {ok:?}");
		deck.main_deck.push(CardId::new("test:signature-b"));
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(
			error.to_string().contains("more than 3 Signature"),
			"{error}"
		);
		deck.main_deck.truncate(deck.main_deck.len() - 2);
		deck.main_deck.push(CardId::new("test:signature-other"));
		let error = validate_deck(&pool, PlayerId(0), &deck).unwrap_err();
		assert!(error.to_string().contains("another champion"), "{error}");
	}

	#[test]
	fn ban_list_names_cards() {
		// rules: deck.ban-list (103.3.e).
		let pool = CardPool::test_pool();
		let deck = legal_deck();
		let banned = pool
			.get(&deck.main_deck[0])
			.expect("a test card")
			.name
			.clone();
		let rules = BanList::read(&format!(
			"# Ban list\n\nSome text.\n\n- Nobody\n- {}\n",
			banned.to_uppercase()
		));
		assert_eq!(rules.len(), 2);
		assert!(validate_deck(&pool, PlayerId(0), &deck).is_ok());
		let error = validate_deck_with(&pool, PlayerId(0), &deck, &rules).unwrap_err();
		assert!(error.to_string().contains("is banned"), "{error}");
		assert!(BanList::read("- Ka\u{2019}Ra,  Survivor").holds("ka'ra, survivor"));
	}
}
