//! The packs the commands play with, and the deck lists in them.

use std::path::Path;

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel_rift::library::parse_deck;
use arbiter_x_kernel_rift::pack::{CardPack, PackDeck};
use arbiter_x_kernel_rift::setup::validate_deck;
use arbiter_x_kernel_rift::{DeckList, GameSetup, Mode};

/// Where the packs are, unless `--pack` says otherwise.
pub(crate) const PACKS: &str = "games/riftbound/data/packs";

pub(crate) fn load(path: &Path) -> Result<CardPack, String> {
	CardPack::load(path).map_err(|error| format!("card pack: {error}"))
}

/// Every deck list of `pack` whose cards it has, in order.
pub(crate) fn lists(pack: &CardPack) -> Vec<(&PackDeck, DeckList)> {
	let library = pack.library();
	pack.decks
		.iter()
		.filter_map(|entry| Some((entry, parse_deck(&entry.text, &library).ok()?)))
		.collect()
}

/// Those of one level.
pub(crate) fn of_level(pack: &CardPack, level: u8) -> Vec<(&PackDeck, DeckList)> {
	let mut lists = lists(pack);
	lists.retain(|(entry, _)| entry.level == level);
	lists
}

/// Those a game may be played with.
pub(crate) fn valid(pack: &CardPack) -> Vec<(&PackDeck, DeckList)> {
	let mut lists = lists(pack);
	lists.retain(|(_, deck)| validate_deck(&pack.pool, PlayerId(0), deck).is_ok());
	lists
}

/// A game between two decks.
pub(crate) fn duel(first: DeckList, second: DeckList) -> GameSetup {
	GameSetup {
		ask_single: Vec::new(),
		mode: Mode::Duel,
		decks: vec![first, second],
		overrides: Default::default(),
	}
}
