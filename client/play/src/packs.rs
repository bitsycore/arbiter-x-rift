//! Riftbound's packs, those that come with the program and the player's own (where they are kept
//! and how one is installed: `arbiter_x_pack::installed`), on one shelf.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use arbiter_x_kernel_rift::pack::{PackKind, PackShelf, ShelfPack};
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
	let read = Shelf::read(places, Some(user_dir), RULESET)?;
	let first = places.first().ok_or("no packs")?;
	let mut shelf = PackShelf::from_sources(&first.display().to_string(), read.shipped)?;
	shelf.path = Some(first.clone());
	let (mut replaced, mut troubles) = (Vec::new(), read.troubles);
	let mut mine = Vec::new();
	for source in read.installed {
		let label = source.label.clone();
		// A broken installed pack must not stop the game from starting.
		match PackShelf::from_sources(&label, vec![source]) {
			Ok(one) if let Some(card) = twice(&shelf, &one) => {
				troubles.push(format!("{label}: {card} is already in another pack"));
			}
			Ok(one) => {
				mine.extend(one.packs.iter().map(ShelfPack::name));
				replaced.extend(shelf.extend(one).iter().map(ShelfPack::name));
			}
			Err(error) => troubles.push(error),
		}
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

/// Whether these packs of the game read, before they are installed. The pictures are read by
/// the client, one at a time.
pub fn check(packs: &[PackSource]) -> Result<(), String> {
	PackShelf::from_sources("the pack", packs.to_vec()).map(|_| ())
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
}
