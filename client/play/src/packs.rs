//! Riftbound's packs, those that come with the program and the player's own (where they are kept
//! and how one is installed: `arbiter_x_pack::installed`), on one shelf.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use arbiter_x_kernel_rift::pack::{CardPack, PackKind, PackShelf, ShelfPack};
use arbiter_x_pack::PackSource;
use arbiter_x_pack::installed::Shelf;

use crate::deckbuild::RULESET;

/// The packs read (`read_shelf`).
pub struct Read {
	pub shelf: PackShelf,
	/// The names (`id.kind`) of the packs that came with the program and an installed one of
	/// the same name replaces.
	pub replaced: Vec<String>,
	/// Why some installed packs are not on the shelf: the game starts without them.
	pub trouble: Option<String>,
}

/// The packs that come with the program (`places`, those that are there), then the installed
/// ones, which replace those of the same name. Another game's are never read.
pub fn read_shelf(places: &[PathBuf], user_dir: &Path) -> Result<Read, String> {
	read_fitting(places, user_dir, |_| Ok(()))
}

/// [`read_shelf`], an installed pack being left out when the shelf with it does not fit (`fits`: why
/// not).
pub fn read_fitting(
	places: &[PathBuf],
	user_dir: &Path,
	fits: impl Fn(&PackShelf) -> Result<(), String>,
) -> Result<Read, String> {
	let read = Shelf::read(places, Some(user_dir), RULESET)?;
	let first = places.first().ok_or("no packs")?;
	let mut shelf = PackShelf::from_sources(&first.display().to_string(), read.shipped)?;
	shelf.path = Some(first.clone());
	let (mut replaced, mut troubles) = (Vec::new(), read.troubles);
	let mut mine = Vec::new();
	let mut installed = Vec::new();
	for source in read.installed {
		let label = source.label.clone();
		// A broken installed pack must not stop the game from starting.
		match PackShelf::from_sources(&label, vec![source]) {
			Ok(one) => installed.push((label, one)),
			Err(error) => troubles.push(error),
		}
	}
	// The cards first: the others are about them.
	let about = |one: &PackShelf| {
		one.packs
			.iter()
			.all(|pack| pack.manifest.kind != PackKind::Cards)
	};
	installed.sort_by_key(|(_, one)| about(one));
	for (label, one) in installed {
		if let Some(card) = twice(&shelf, &one) {
			troubles.push(format!("{label}: {card} is already in another pack"));
			continue;
		}
		let names: Vec<String> = one.packs.iter().map(ShelfPack::name).collect();
		let mut with = shelf.clone();
		let out = with.extend(one);
		if let Err(error) = fits(&with) {
			troubles.push(error);
			continue;
		}
		shelf = with;
		mine.extend(names);
		replaced.extend(out.iter().map(ShelfPack::name));
	}
	// An installed extra waits for the cards it is about.
	let cards: Vec<String> = (shelf.packs.iter())
		.filter(|pack| pack.manifest.kind == PackKind::Cards)
		.map(|pack| pack.manifest.id.clone())
		.collect();
	shelf.packs.retain(|pack| {
		let extra = matches!(pack.manifest.kind, PackKind::Decks | PackKind::Knowledges);
		let missing = pack.manifest.uses.iter().find(|id| !cards.contains(id));
		match missing {
			Some(missing) if extra && mine.contains(&pack.name()) => {
				troubles.push(format!("{} needs the card pack `{missing}`", pack.label));
				false
			}
			_ => true,
		}
	});
	Ok(Read {
		shelf,
		replaced,
		trouble: (!troubles.is_empty())
			.then(|| format!("installed packs not read: {}", troubles.join("; "))),
	})
}

/// The packs of a zip given as bytes (a browser has no files), another game's left out.
pub fn read_bytes(label: &str, bytes: Vec<u8>) -> Result<PackShelf, String> {
	PackShelf::from_sources(label, arbiter_x_pack::read_bytes(label, bytes, RULESET)?)
}

/// Whether these packs of the game read, before they are installed, and their cards are ones it
/// plays. The pictures are read by the client, one at a time.
pub fn check(packs: &[PackSource]) -> Result<(), String> {
	let shelf = PackShelf::from_sources("the pack", packs.to_vec())?;
	for pack in shelf.packs {
		if pack.manifest.kind == PackKind::Cards {
			CardPack::new(pack.manifest, pack.cards)?;
		}
	}
	Ok(())
}

/// A card of the packs `added` that another pack of `shelf` has, one they do not replace.
fn twice(shelf: &PackShelf, added: &PackShelf) -> Option<String> {
	let replaced: Vec<String> = added.packs.iter().map(ShelfPack::name).collect();
	let kept = shelf
		.packs
		.iter()
		.filter(|pack| !replaced.contains(&pack.name()));
	let known: BTreeSet<_> = (kept.flat_map(|pack| &pack.cards))
		.map(|card| &card.card.id)
		.collect();
	(added.packs.iter().flat_map(|pack| &pack.cards))
		.map(|card| &card.card.id)
		.find(|id| known.contains(id))
		.map(ToString::to_string)
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_pack::installed::{game_packs, install, remove, user_packs};

	fn folder(name: &str) -> PathBuf {
		let name = format!("axtable-packs-{name}-{}", std::process::id());
		let dir = std::env::temp_dir().join(name);
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	fn shipped() -> PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/packs/arbiter-x-test.cards")
	}

	fn takes(_: &str, packs: &[PackSource]) -> Result<(), String> {
		check(packs)
	}

	/// A pack's folder: its manifest and its files.
	fn pack(dir: &Path, (id, kind, game): (&str, &str, &str), files: &[(&str, &str)]) -> PathBuf {
		let pack = dir.join(format!("{id}.{kind}"));
		let head = format!(
			"format: 3\nkind: {kind}\nid: {id}\nname: {id}\nversion: 1\nruleset: {game}\nuses: [base]\n"
		);
		for (name, text) in files.iter().chain(&[("manifest.yaml", head.as_str())]) {
			let file = pack.join(name);
			std::fs::create_dir_all(file.parent().unwrap()).unwrap();
			std::fs::write(file, text).unwrap();
		}
		pack
	}

	#[test]
	fn an_installed_pack_replaces_the_one_of_its_name_until_it_is_removed() {
		let dir = folder("replace");
		let user = dir.join("user");
		let shipped = shipped();
		install(&user, &shipped, takes).unwrap();
		let Read {
			shelf, replaced, ..
		} = read_shelf(std::slice::from_ref(&shipped), &user).unwrap();
		assert_eq!((shelf.packs.len(), replaced.len()), (1, 1));
		let item = game_packs(&user, RULESET).join("arbiter-x-test.cards");
		assert!(Path::new(&shelf.packs[0].label).starts_with(&item));
		// With no pack beside the program, the installed one is enough.
		let alone = read_shelf(&[dir.join("nowhere")], &user).unwrap();
		assert_eq!(alone.shelf.packs.len(), 1);
		assert!(alone.shelf.assemble(|_| true).is_ok());

		remove(&user, &item).unwrap();
		let Read { replaced, .. } = read_shelf(std::slice::from_ref(&shipped), &user).unwrap();
		assert!(replaced.is_empty());
		std::fs::remove_dir_all(&dir).unwrap();
	}

	/// Any list of cards that reads is one, with no deck: more of them add up, and one that
	/// repeats a card is left out alone.
	#[test]
	fn an_extension_adds_its_cards() {
		let dir = folder("extension");
		let user = dir.join("user");
		let mine = user_packs(&user);
		let made_up = "- id: x:one\n  name: Made Up\n  card_type: unit\n  energy_cost: 1\n  might: 1\n  status: implemented\n";
		let more = pack(
			&mine,
			("more", "cards", RULESET),
			&[("cards/x.yaml", made_up)],
		);
		let places = [shipped()];
		let cards = |read: &Read| read.shelf.assemble(|_| true).unwrap().pool.iter().count();
		let before = cards(&read_shelf(&places, &dir.join("nobody")).unwrap());
		let read = read_shelf(&places, &user).unwrap();
		assert_eq!((cards(&read), read.trouble), (before + 1, None));
		let alone = read_shelf(std::slice::from_ref(&more), &dir.join("nobody")).unwrap();
		assert_eq!(cards(&alone), 1);
		let catalog = crate::deckbuild::Catalog::read(&[more], dir.join("nobody"), &[]).unwrap();
		assert!(catalog.decks.is_empty(), "it opens without a deck");
		// Two players meet when they have the same lists, the added ones too.
		let made = |user: &Path| {
			let catalog = crate::deckbuild::Catalog::read(&places, user.into(), &[]).unwrap();
			let side = crate::meeting::Side {
				catalog: &catalog,
				nickname: "",
				terms: crate::meeting::Terms::default(),
				chosen: None,
			};
			side.made()
		};
		let (without, with) = (made(&dir.join("nobody")), made(&user));
		assert_eq!(with, format!("{without}, more 1"));
		// The same ones in files of other names, read in another order, are the same.
		let files = [("a", "first", "x:two"), ("b", "second", "x:three")];
		let player = |name: &str, swapped: bool| {
			let user = dir.join(name);
			for (place, id, card) in files {
				let cards = made_up.replace("x:one", card).replace("Made Up", id);
				let pack = pack(&user, (id, "cards", RULESET), &[("cards/x.yaml", &cards)]);
				let place = if swapped {
					format!("z{id}")
				} else {
					place.into()
				};
				let place = if swapped && id == "second" {
					"0".into()
				} else {
					place
				};
				std::fs::create_dir_all(user_packs(&user)).unwrap();
				std::fs::rename(pack, user_packs(&user).join(place)).unwrap();
			}
			made(&user)
		};
		let one = player("one", false);
		assert!(one.contains("first 1") && one.contains("second 1"), "{one}");
		assert_eq!(one, player("two", true));
		pack(
			&mine,
			("z-again", "cards", RULESET),
			&[("cards/x.yaml", made_up)],
		);
		let read = read_shelf(&places, &user).unwrap();
		assert_eq!(cards(&read), before + 1);
		assert!(read.trouble.unwrap().contains("x:one"));
		std::fs::remove_dir_all(&dir).unwrap();
	}

	/// The player's folder has the packs of every game, and some that do not read: the game
	/// opens with its own.
	#[test]
	fn no_other_pack_keeps_the_game_from_its_own() {
		let dir = folder("others");
		let user = dir.join("user");
		let mine = user_packs(&user);
		let broken = [("cards/a.yaml", "not: cards")];
		pack(&mine, ("theirs", "cards", "elsewhere"), &broken);
		pack(&mine, ("broken", "cards", RULESET), &broken);
		pack(&mine, ("waits", "decks", RULESET), &[]);
		let read = read_shelf(&[shipped()], &user).unwrap();
		assert_eq!(read.shelf.packs.len(), 1);
		assert!(read.shelf.assemble(|_| true).is_ok());
		let trouble = read.trouble.unwrap();
		assert!(trouble.contains("broken.cards"), "{trouble}");
		assert!(trouble.contains("needs the card pack `base`"), "{trouble}");
		assert!(!trouble.contains("theirs"), "{trouble}");
		// What does not read is not installed in the first place.
		let source = pack(&dir, ("broken", "cards", RULESET), &broken);
		assert!(install(&dir.join("other"), &source, takes).is_err());
		std::fs::remove_dir_all(&dir).unwrap();
	}

	/// A pack may read and its cards not be ones the game plays: it is not installed, and one that
	/// is there all the same (put there by hand, or by an older version) keeps nothing else from the
	/// game.
	#[test]
	fn a_pack_the_rules_refuse_keeps_no_other_from_the_game() {
		let dir = folder("refused");
		let user = dir.join("user");
		let mine = user_packs(&user);
		let card = |id: &str, might: u32| {
			format!(
				"- {{ id: {id}, name: {id}, card_type: unit, energy_cost: 1, might: {might}, status: implemented }}\n"
			)
		};
		let (bad, good) = (card("x:bad", 1000), card("x:good", 1));
		pack(
			&mine,
			("a-bad", "cards", RULESET),
			&[("cards/x.yaml", &bad)],
		);
		pack(
			&mine,
			("b-good", "cards", RULESET),
			&[("cards/x.yaml", &good)],
		);
		let catalog = crate::deckbuild::Catalog::read(&[shipped()], user.clone(), &[]).unwrap();
		let has = |id: &str| {
			catalog
				.pool()
				.get(&arbiter_x_kernel::CardId::new(id))
				.is_some()
		};
		assert!(has("x:good") && !has("x:bad"));
		let trouble = catalog.trouble.unwrap();
		assert!(
			trouble.contains("a-bad") && trouble.contains("might: 1000"),
			"{trouble}"
		);
		assert!(!trouble.contains("b-good"), "{trouble}");

		let source = pack(&dir, ("bad", "cards", RULESET), &[("cards/x.yaml", &bad)]);
		let error = install(&dir.join("other"), &source, takes).unwrap_err();
		assert!(error.contains("over the limit"), "{error}");
		std::fs::remove_dir_all(&dir).unwrap();
	}
}
