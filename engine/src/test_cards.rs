//! The synthetic test cards (feature `test-cards`): a small pool used by tests, scenarios and
//! bots, with no Riot content. The cards are the test pack's files
//! (`games/riftbound/tests/packs/arbiter-x-test.cards/cards/`), one per batch of features,
//! written as any pack is and built into the program. A new test card goes in the file of its
//! feature, or in a new file named in `BATCHES`; the comment above a card is its text. After a
//! change, write the pack's manifest again (`arbiter-x-kernel-rift-cli pack test-manifest`).

use std::sync::OnceLock;

use crate::cards::CardPool;
use crate::pack::PackCard;

macro_rules! batches {
	($($name:literal,)*) => {
		&[$((
			$name,
			include_str!(concat!(
				"../../tests/packs/arbiter-x-test.cards/cards/",
				$name,
				".yaml"
			)),
		),)*]
	};
}

/// Every file of the test pack, by name, in the order the batches were added.
const BATCHES: &[(&str, &str)] = batches![
	"basics",
	"plays_and_auras",
	"paid_triggers_and_legends",
	"buffs_and_equipment",
	"shadow_clones_and_hidden",
	"trash_plays_and_empower",
	"tokens_and_xp",
	"meta_blockers",
	"moves_and_digs",
	"pets_and_brush",
	"storms_and_dragons",
	"deeds_and_counts",
	"gear_empower_and_filters",
	"turn_rules_and_deeds",
	"again_here_and_wards",
	"seen_on_the_table",
	"play_places_and_gains",
	"next_plays_and_spares",
	"repeats_and_control",
	"picks_and_reveals",
	"expiry_and_places",
	"last_cards",
	"control_and_shields",
	"kills_and_costs",
];

impl CardPool {
	/// A small synthetic pool used by tests, scenarios and bots. No Riot content. Read once,
	/// then copied.
	pub fn test_pool() -> Self {
		static POOL: OnceLock<CardPool> = OnceLock::new();
		POOL.get_or_init(read_batches).clone()
	}
}

/// Every test card id is used once: a second card with the same id would silently replace the
/// first.
fn read_batches() -> CardPool {
	let mut pool = CardPool::default();
	for (name, yaml) in BATCHES {
		let cards: Vec<PackCard> = serde_norway::from_str(yaml)
			.unwrap_or_else(|error| panic!("test cards `{name}`: {error}"));
		for entry in cards {
			assert!(
				pool.get(&entry.card.id).is_none(),
				"test card id used twice: {} (in `{name}`)",
				entry.card.id.0
			);
			pool.insert(entry.card);
		}
	}
	pool
}
