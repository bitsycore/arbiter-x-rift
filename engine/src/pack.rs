//! Card packs: the cards and deck lists as data, separate from the rules.
//!
//! The rules crate knows the mechanics (building blocks: effects, triggers, keywords) but no
//! specific card. A pack is a folder with a manifest, its cards in one file per set, or its
//! deck lists in one file per deck and a folder per legend:
//!
//! ```text
//! riftbound.cards/            manifest.yaml (kind: cards)
//!     cards/ogn.yaml          the set's cards: characteristics, printed text, behavior, status
//! riftbound-meta.decks/       manifest.yaml (kind: decks, uses: [riftbound])
//!     decks/mira-tide-caller/champion.txt    one list; the level from `# level:` or the name
//! riftbound.arts/             manifest.yaml (kind: arts, uses: [riftbound])
//!     index.yaml              card id -> image file and artist (read by the graphical client)
//!     art/ogn-001-298.jpg     the images
//! ```
//!
//! A `*.axpak` file is the same zipped: one pack at its root, or several in a folder each (the
//! distribution ships one `riftbound.axpak` with every pack; the card art (never committed) comes as
//! `riftbound-arts.axpak`). Packs add up, like folders filling one resource folder: loading a
//! folder loads every pack in it (pack folders and zips). Card packs add cards (an id appears
//! once), deck packs add lists and name the card packs they use, art packs add images (the
//! engine reads only their manifest; the graphical client reads the rest). Loading checks that the engine has every
//! block a card pack asks for, and that every card only uses blocks its manifest declares, so a
//! pack built for a newer engine fails with a clear error instead of playing a card wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::Hasher;
use std::path::{Path, PathBuf};

use arbiter_x_kernel::CardId;
use arbiter_x_kernel::StableHasher;
#[cfg(feature = "yaml")]
pub use arbiter_x_pack::zip_packs;
#[cfg(feature = "yaml")]
use arbiter_x_pack::{Files, manifest_text, write_folder};
pub use arbiter_x_pack::{MANIFEST_FILE, PACK_EXTENSION, PACK_FORMAT, PackKind, pack_name};
use arbiter_x_pack::{Origin, PackSource, read_packs, read_zip_from, split_packs};
use serde::{Deserialize, Serialize};

use crate::cards::{CardDef, CardPool, Effect, Keyword, On, When};
use crate::setup::DeckList;

mod blocks;
mod cards;
mod decks;
mod knowledge;
mod limits;
mod shelf;

pub use blocks::*;
pub use cards::*;
pub use decks::*;
pub use knowledge::*;
pub use limits::{NUMBER_MAX, PARTS_MAX, REPEATS_MAX};
pub use shelf::*;

/// The head of a Riftbound pack: the shared head (`arbiter_x_pack::Manifest`) with the blocks
/// a card pack's cards use; the engine must offer all of them.
pub type Manifest = arbiter_x_pack::Manifest<Blocks>;

#[cfg(all(test, feature = "test-cards"))]
mod tests {
	use super::*;

	/// The test cards, `change` made to one of them, as a pack.
	fn changed(change: impl Fn(&mut CardDef)) -> Result<CardPack, String> {
		let mut cards = pack_from_pool(&CardPool::test_pool(), "test", "Test", "1", None)?.cards;
		change(&mut cards[0].card);
		let mut pool = CardPool::new();
		for card in cards {
			pool.insert(card.card);
		}
		pack_from_pool(&pool, "test", "Test", "1", None)
	}

	/// A number that would make a game loop for hours is refused where the pack is read, by the
	/// card that has it, in every kind of block.
	#[test]
	fn a_pack_with_numbers_out_of_bounds_is_refused() {
		use crate::cards::Amount;

		let times = |count, effect| Effect::Times {
			count: Amount::Fixed(count),
			effect: Box::new(effect),
		};
		assert!(changed(|card| card.effect = Some(Effect::Draw { count: 99 })).is_ok());
		let over = |change: &dyn Fn(&mut CardDef), field: &str| {
			let error = changed(change).expect_err(field);
			assert!(error.contains(field), "{error}");
			assert!(error.contains("over the limit of 99"), "{error}");
		};
		over(
			&|card| card.effect = Some(Effect::Draw { count: 100 }),
			"count: 100",
		);
		over(
			&|card| card.effect = Some(times(u32::MAX, Effect::Draw { count: 1 })),
			"count: 4294967295",
		);
		over(
			&|card| card.effect = Some(times(1, Effect::Draw { count: 5000 })),
			"count: 5000",
		);
		over(&|card| card.energy_cost = 100, "energy_cost: 100");
		over(&|card| card.might = Some(u32::MAX), "might: 4294967295");
		over(
			&|card| card.keywords = vec!["assault:100".into()],
			"assault:100",
		);
		over(
			&|card| card.keywords = vec!["assault:99999999999999999999999".into()],
			"assault:99999999999999999999999",
		);
		assert!(changed(|card| card.keywords = vec!["assault:99".into()]).is_ok());
	}

	/// What is read at every start has an end.
	#[test]
	fn a_pack_with_too_many_cards_or_decks_is_refused() {
		let card = CardPool::test_pool().iter().next().unwrap().clone();
		let mut pool = CardPool::new();
		for at in 0..=10_000 {
			pool.insert(CardDef {
				id: arbiter_x_kernel::CardId::new(format!("x:{at}")),
				..card.clone()
			});
		}
		let error = pack_from_pool(&pool, "many", "Many", "1", None).unwrap_err();
		assert!(error.contains("10000 cards"), "{error}");
		let manifest =
			"format: 3\nkind: decks\nid: many\nname: Many\nversion: 1\nruleset: riftbound\n";
		let mut files: arbiter_x_pack::Files = [("manifest.yaml".into(), manifest.into())].into();
		for at in 0..=2_000 {
			files.insert(format!("decks/legend/{at}.txt"), "# level: 2\n".into());
		}
		let error = PackShelf::from_sources("many", split_packs("many", files, |_| Origin::Memory));
		assert!(error.err().unwrap().contains("2000 decks"));
	}

	/// Each repeating effect inside another multiplies what one card does.
	#[test]
	fn a_pack_with_repeats_inside_repeats_is_refused() {
		use crate::cards::Amount;

		let nested = |depth: usize| {
			(0..depth).fold(Effect::Draw { count: 1 }, |effect, _| Effect::Times {
				count: Amount::Fixed(2),
				effect: Box::new(effect),
			})
		};
		assert!(changed(|card| card.effect = Some(nested(REPEATS_MAX))).is_ok());
		let error = changed(|card| card.effect = Some(nested(REPEATS_MAX + 1))).unwrap_err();
		assert!(error.contains("inside one another"), "{error}");
	}

	/// An art pack beside a card pack: listed, its images skipped by the reader (they are not
	/// text), copied byte for byte by `zip_packs`, and the zip loads the same. The zip is
	/// built: none of its files is YAML.
	#[test]
	fn art_packs_add_up_with_the_others() {
		let pool = CardPool::test_pool();
		let pack = pack_from_pool(&pool, "test", "Test", "1", None).unwrap();
		let dir = std::env::temp_dir().join(format!("arbiter-x-arts-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		pack.write(&dir.join("test.cards")).unwrap();
		let arts = dir.join("test.arts");
		std::fs::create_dir_all(arts.join("art")).unwrap();
		std::fs::write(
			arts.join(MANIFEST_FILE),
			"format: 3\nkind: arts\nid: test-art\nname: Test art\nversion: 1.0.0\nruleset: riftbound\nuses: [test]\n",
		)
		.unwrap();
		std::fs::write(
			arts.join("index.yaml"),
			"cards:\n  one: { file: art/one.jpg }\n",
		)
		.unwrap();
		let image = vec![0xFF, 0xD8, 0xFF, 0x00, 0x9F, 0x92, 0x96];
		std::fs::write(arts.join("art/one.jpg"), &image).unwrap();
		let loaded = CardPack::load(&dir).unwrap();
		assert!(
			loaded
				.parts
				.iter()
				.any(|part| part.kind == PackKind::Arts && part.id == "test-art")
		);
		let zipped = dir.join("all.axpak");
		assert_eq!(zip_packs(&[&dir], &zipped).unwrap(), 2);
		let mut archive = zip::ZipArchive::new(std::fs::File::open(&zipped).unwrap()).unwrap();
		let mut copied = Vec::new();
		std::io::Read::read_to_end(
			&mut archive.by_name("test-art.arts/art/one.jpg").unwrap(),
			&mut copied,
		)
		.unwrap();
		assert_eq!(copied, image);
		let names: Vec<String> = archive
			.file_names()
			.filter_map(Result::ok)
			.map(std::borrow::Cow::into_owned)
			.collect();
		let has = |name: &str| names.iter().any(|held| held == name);
		assert!(has("test.cards/manifest.json"), "{names:?}");
		assert!(has("test-art.arts/index.json"), "{names:?}");
		assert!(
			!names.iter().any(|name| name.ends_with(".yaml")),
			"{names:?}"
		);
		let again = CardPack::load(&zipped).unwrap();
		assert_eq!(again.hash, loaded.hash);
		assert_eq!(again.parts.len(), loaded.parts.len());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn a_knowledge_pack_tells_how_a_legend_is_played() {
		let pool = CardPool::test_pool();
		let pack = pack_from_pool(&pool, "test", "Test", "1", None).unwrap();
		let dir = std::env::temp_dir().join(format!("arbiter-x-knowledge-{}", std::process::id()));
		pack.write(&dir.join("test.cards")).unwrap();
		let deck = crate::setup::mixed_test_deck();
		let tables = usage_of(std::slice::from_ref(&deck), |card| {
			pool.get(card).unwrap().name.clone()
		});
		assert_eq!(tables.len(), 1);
		assert_eq!(tables[0].decks, 1);
		let manifest = Manifest {
			format: PACK_FORMAT,
			kind: PackKind::Knowledges,
			id: "test-bot".into(),
			name: "Test bot knowledge".into(),
			version: "1".into(),
			ruleset: "riftbound".into(),
			requires: Blocks::default(),
			uses: vec!["test".into()],
			notes: None,
		};
		write_knowledge(&dir.join("test-bot.knowledges"), manifest, &tables).unwrap();
		let loaded = CardPack::load(&dir).unwrap();
		let usage = loaded.pool.known_usage(&deck.legend).unwrap();
		// Every card of the one list, in every deck, with its copies.
		assert!(usage.main.iter().all(|used| used.share == 100));
		let copies: u32 = usage.main.iter().map(|used| used.copies / 10).sum();
		assert_eq!(copies as usize, deck.main_deck.len() + 1);
		let runes: u32 = usage.runes.iter().map(|used| used.copies / 10).sum();
		assert_eq!(runes as usize, deck.rune_deck.len());
		// Numbers that would fill the memory are cut.
		let mut many = tables.clone();
		many[0].cards[0].copies = 4e8;
		let manifest = Manifest {
			kind: PackKind::Knowledges,
			id: "test-bot".into(),
			uses: vec!["test".into()],
			..loaded.manifest.clone()
		};
		write_knowledge(&dir.join("test-bot.knowledges"), manifest, &many).unwrap();
		let cut = CardPack::load(&dir).unwrap();
		let usage = cut.pool.known_usage(&deck.legend).unwrap();
		assert!(usage.main.iter().all(|used| used.copies <= 990));
		// A card the packs do not have is an error, not a silent gap.
		let mut wrong = tables.clone();
		wrong[0].cards[0].card = "No Such Card".into();
		let manifest = Manifest {
			kind: PackKind::Knowledges,
			id: "test-bot".into(),
			uses: vec!["test".into()],
			..loaded.manifest.clone()
		};
		write_knowledge(&dir.join("test-bot.knowledges"), manifest, &wrong).unwrap();
		assert!(CardPack::load(&dir).unwrap_err().contains("No Such Card"));
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn the_test_cards_round_trip_through_a_pack() {
		let pool = CardPool::test_pool();
		let pack = pack_from_pool(&pool, "test", "Test", "1", None).unwrap();
		let dir = std::env::temp_dir().join(format!("arbiter-x-pack-{}", std::process::id()));
		let file = dir.join("test.cards");
		pack.write(&file).unwrap();
		let loaded = CardPack::load(&file).unwrap();
		assert_eq!(loaded.hash, pack.hash);
		for card in pool.iter() {
			assert_eq!(loaded.pool.get(&card.id), Some(card));
		}

		// A deck pack in the same folder adds its lists; one that uses a missing pack fails.
		let deck = |uses: &str| Manifest {
			format: PACK_FORMAT,
			kind: PackKind::Decks,
			id: "test-decks".into(),
			name: "Test decks".into(),
			version: "1".into(),
			ruleset: "riftbound".into(),
			requires: Blocks::default(),
			uses: vec![uses.into()],
			notes: None,
		};
		let list = PackDeck {
			name: "someone--champion".into(),
			level: 2,
			text: "Legend\n1 Someone\n".into(),
			pack: String::new(),
		};
		write_decks(&dir.join("test.decks"), deck("test"), vec![list.clone()]).unwrap();
		let both = CardPack::load(&dir).unwrap();
		assert_eq!(both.hash, pack.hash);
		assert_eq!(
			both.decks,
			vec![PackDeck {
				level: 4,
				pack: "test-decks".into(),
				..list
			}]
		);
		assert_eq!(both.parts.len(), 2);

		// The same lists in the card pack's own folder: read as those of a deck pack.
		let whole = dir.join("whole").join("test.cards");
		write_folder(&whole, &arbiter_x_pack::read_folder(&file).unwrap()).unwrap();
		let lists = whole.join("decks");
		std::fs::create_dir_all(lists.join("mira")).unwrap();
		std::fs::write(
			lists.join("mira/first-4.txt"),
			"# level: 4\nLegend\n1 Someone\n",
		)
		.unwrap();
		std::fs::create_dir_all(whole.join("bans")).unwrap();
		std::fs::write(whole.join(BAN_LIST), "- Someone\n").unwrap();
		let alone = CardPack::load(&whole).unwrap();
		assert_eq!(alone.hash, pack.hash);
		assert_eq!((alone.decks.len(), alone.banned.len()), (1, 1));
		assert_eq!(
			(alone.decks[0].level, alone.decks[0].pack.as_str()),
			(4, "test")
		);
		// Its ban list stays when its cards are written again, and with no deck pack on.
		alone.write(&whole).unwrap();
		let kept = PackShelf::read(&whole).unwrap();
		let no_decks = kept.assemble(|manifest| manifest.kind == PackKind::Cards);
		assert!(no_decks.unwrap().banned.holds("Someone"));
		std::fs::remove_dir_all(dir.join("whole")).unwrap();

		// A shelf reads them once; a deck pack turned off leaves its lists out, a card pack
		// turned off takes the deck packs that use it along, and no card pack at all fails.
		let shelf = PackShelf::read(&dir).unwrap();
		let names: Vec<String> = shelf.packs.iter().map(ShelfPack::name).collect();
		assert_eq!(names, ["test.cards", "test-decks.decks"]);
		let no_decks = shelf
			.assemble(|manifest| manifest.kind != PackKind::Decks)
			.unwrap();
		assert!(no_decks.decks.is_empty());
		assert_eq!(no_decks.hash, pack.hash);
		let some = |other: &str| {
			let other = other.to_string();
			move |manifest: &Manifest| pack_name(manifest) != other
		};
		assert!(
			shelf
				.assemble(some("test.cards"))
				.unwrap_err()
				.contains("no card pack")
		);
		assert_eq!(shelf.assemble(some("nothing")).unwrap().decks, both.decks);

		// Another place's packs come after; one of the same name takes the first one's place.
		let mut extended = PackShelf::read(&file).unwrap();
		assert_eq!(extended.packs.len(), 1);
		let replaced = extended.extend(PackShelf::read(&dir).unwrap());
		let names: Vec<String> = extended.packs.iter().map(ShelfPack::name).collect();
		assert_eq!(names, ["test.cards", "test-decks.decks"]);
		assert_eq!(replaced.len(), 1);
		assert_eq!(replaced[0].name(), "test.cards");
		assert_eq!(extended.assemble(|_| true).unwrap().decks, both.decks);

		// Both zipped into one file load the same; so does a single zipped pack.
		let zipped = dir.join("zipped").join("all.axpak");
		assert_eq!(zip_packs(&[&dir], &zipped).unwrap(), 2);
		let unzipped = CardPack::load(&zipped).unwrap();
		assert_eq!(unzipped.hash, pack.hash);
		assert_eq!(unzipped.decks, both.decks);
		let single = dir.join("zipped").join("cards.axpak");
		assert_eq!(zip_packs(&[&file], &single).unwrap(), 1);
		assert_eq!(CardPack::load(&single).unwrap().hash, pack.hash);

		write_decks(&dir.join("test.decks"), deck("other"), Vec::new()).unwrap();
		assert!(
			CardPack::load(&dir)
				.unwrap_err()
				.contains("uses the card pack `other`")
		);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn refuses_blocks_the_engine_or_the_manifest_lacks() {
		let pool = CardPool::test_pool();
		let mut pack = pack_from_pool(&pool, "test", "Test", "1", None).unwrap();
		let mut manifest = pack.manifest.clone();
		manifest.requires.effects.insert("teleport".into());
		let error = CardPack::new(manifest, pack.cards.clone()).unwrap_err();
		assert!(error.contains("effect:teleport"), "{error}");

		pack.manifest.requires.effects.remove("deal");
		let error = CardPack::new(pack.manifest.clone(), pack.cards.clone()).unwrap_err();
		assert!(error.contains("does not declare: effect:deal"), "{error}");

		let mut manifest = pack.manifest.clone();
		manifest.format = 1;
		assert!(
			CardPack::new(manifest, Vec::new())
				.unwrap_err()
				.contains("format 1")
		);
	}

	/// The test pack's folder and the test cards built into the program are the same cards
	/// (a file of the folder missing from `test_cards.rs` would fail here), and its manifest
	/// asks for the blocks they use (write it again with `arbiter-x-kernel-rift-cli pack test-manifest
	/// --out games/riftbound/tests/packs/arbiter-x-test.cards`).
	#[test]
	fn the_shipped_test_pack_matches_the_test_cards() {
		let file =
			Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/packs/arbiter-x-test.cards");
		let pack = CardPack::load(&file).unwrap();
		let pool = CardPool::test_pool();
		assert_eq!(pack.pool.len(), pool.len());
		for card in pool.packed() {
			assert_eq!(pack.pool.get(&card.id), Some(card), "{}", card.id);
		}
		let built = test_pack().unwrap();
		assert_eq!(pack.manifest, built.manifest);
	}

	/// The hand-written block names match the `do:` tag serde writes, for every effect the test
	/// cards use (instructions inside wrappers included).
	#[test]
	fn effect_names_match_the_card_format() {
		let pool = CardPool::test_pool();
		let mut seen = std::collections::BTreeSet::new();
		for card in pool.iter() {
			for effect in card.effects() {
				for part in effect.parts() {
					let value = serde_json::to_value(part).expect("serialize");
					assert_eq!(
						value.get("do").and_then(|name| name.as_str()),
						Some(effect_name(part)),
						"{}",
						card.id
					);
					seen.insert(effect_name(part));
				}
			}
		}
		// All but the keyword-made blocks (kill_self, gain_xp, predict, weaponmaster); a new block
		// should get a test card.
		assert!(
			seen.len() >= 36,
			"only {} effect blocks used: {seen:?}",
			seen.len()
		);
	}

	#[test]
	fn a_level_comes_from_the_header_or_the_name() {
		assert_eq!(deck_level("champion", "# level: 2\nLegend\n"), Some(2));
		assert_eq!(deck_level("champion", "Legend\n"), Some(4));
		assert_eq!(deck_level("a--beginner", ""), Some(1));
		assert_eq!(deck_level("a", ""), None);
	}

	#[test]
	fn cards_are_filed_by_set() {
		assert_eq!(card_set("rb:ogn-001-298"), "ogn");
		assert_eq!(card_set("rb:unl-t01"), "unl");
		assert_eq!(card_set("test:unit-5"), "test");
		assert_eq!(card_set("test:legend-butcher"), "test");
	}

	#[test]
	fn every_engine_block_has_a_name() {
		let blocks = capabilities();
		assert_eq!(blocks.effects.len(), 109);
		assert!(blocks.abilities.contains("activated"));
		assert!(blocks.keywords.contains("level"));
	}
}
