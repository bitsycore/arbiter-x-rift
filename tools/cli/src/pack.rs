//! `pack`: builds, checks and zips packs.
//!
//! `build` runs the text recognizer over imported card data and writes a card pack folder: the
//! manifest and one file per set, every card with its printed text, behavior and a status
//! (implemented, partial, missing) for review. A deck pack is a folder kept by hand: its
//! manifest and one list per file, a folder per legend. The card pack's `bans/standard.txt` (one
//! `- name` line per banned card) is kept by hand too: `build` leaves it as it is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel::decks::BanList;
use arbiter_x_kernel_rift::library::parse_deck;
use arbiter_x_kernel_rift::pack::{
	PackDeck, PackKind, PackShelf, pack_from_pool, test_pack, zip_packs,
};
use arbiter_x_kernel_rift::setup::validate_deck_with;

use crate::args::{Args, Done, Stop};
use crate::lists::lists;

pub(crate) const USAGE: &str = "\
pack build --from DIR --out DIR [--id ID] [--name NAME] [--version V]
pack check PATH
pack usage --from PATH --out DIR [--id ID] [--name NAME] [--version V]
pack zip PATH... --out FILE
pack unread [CARDS] [PACKS]... [--out FILE]
pack test-manifest --out DIR

  build          reads the card list of a folder and writes a card pack folder from it
  check          loads a pack folder, a zipped pack or every pack of a folder, and checks
                 every deck list against the cards, and those of levels 2 to 4 against
                 the card pack's ban list
  usage          writes the bots' knowledge pack from the deck lists of the packs at PATH: by
                 legend, how often its lists play each card
  zip            writes the packs at each PATH into one *.axpak
  unread         the card text the recognizer does not read yet, in the card list CARDS
                 (games/riftbound/data/cards), and the deck lists of PACKS
                 (games/riftbound/data/packs) checked against what is read
  test-manifest  writes the manifest of the test pack
  --id, --name, --version  the pack's (riftbound, Riftbound; riftbound-bot, Riftbound bot
                 knowledge; 0.1.0)";

pub(crate) fn pack(args: &[String]) -> Done {
	let what = args.first().map_or("", String::as_str);
	if what == "unread" {
		return crate::unread::unread(&args[1..]);
	}
	let mut paths = Vec::new();
	let (mut from, mut out) = (None, None);
	let (mut id, mut name, mut version) = (None, None, "0.1.0");
	let mut args = Args::new(args.get(1..).unwrap_or_default());
	while let Some(arg) = args.next() {
		match arg {
			"--from" => from = Some(args.path()?),
			"--out" => out = Some(args.path()?),
			"--id" => id = Some(args.value()?),
			"--name" => name = Some(args.value()?),
			"--version" => version = args.value()?,
			_ => paths.push(args.place()?),
		}
	}
	match (what, from, out, &paths[..]) {
		("build", Some(from), Some(out), []) => {
			let (id, name) = (id.unwrap_or("riftbound"), name.unwrap_or("Riftbound"));
			build(&from, &out, id, name, version)?;
		}
		("usage", Some(from), Some(out), []) => {
			let id = id.unwrap_or("riftbound-bot");
			let name = name.unwrap_or("Riftbound bot knowledge");
			usage(&from, &out, id, name, version)?;
		}
		("check", None, None, [path]) => check(path)?,
		("test-manifest", None, Some(out), []) => test_manifest(&out)?,
		("zip", None, Some(out), [_, ..]) => zip(&paths, &out)?,
		_ => {
			return Err(Stop::Usage(
				"pack build, check, usage, zip, unread or test-manifest, each as below".into(),
			));
		}
	}
	Ok(())
}

fn build(from: &Path, out: &Path, id: &str, name: &str, version: &str) -> Result<(), String> {
	let library = arbiter_x_kernel_rift_recognizer::load_dir(from)?;
	let from = from.display();
	// An erratum whose printed clause no card has: the card list changed under it.
	let errata = arbiter_x_kernel_rift_recognizer::unused_errata();
	if !errata.is_empty() {
		return Err(format!(
			"errata of the recognizer (`errata.rs`) matched no card text: {}",
			errata.join(", ")
		));
	}
	// A hand-read line no card matched: its card's text changed and the card lost the
	// behavior written for it.
	let unused = arbiter_x_kernel_rift_recognizer::unused_manual_lines();
	if !unused.is_empty() {
		for text in &unused {
			eprintln!("manual line matched no card: {text}");
		}
		return Err(format!(
			"{} hand-read line(s) of the recognizer (`manual.yaml`) matched no card of {from}: \
			 fix the line to the card's new text, remove it, or list it in `MANUAL_UNUSED_OK` \
			 with the reason",
			unused.len()
		));
	}
	let notes = Some(format!(
		"Built by `arbiter-x-kernel-rift-cli pack build` from {from}: behaviors come from the text \
		 recognizer and need review. Status says how much of each card's text is covered."
	));
	let pack = pack_from_pool(&library.pool, id, name, version, notes)?;
	pack.write(out)?;
	println!("wrote {}", out.display());
	check(out)
}

/// Writes the knowledge pack `out` from the deck lists of the packs at `from`: by legend, how
/// often its lists play each card. The knowledge pack already there is left out of the read.
fn usage(from: &Path, out: &Path, id: &str, name: &str, version: &str) -> Result<(), String> {
	let pack = PackShelf::read(from)?.assemble(|manifest| manifest.kind != PackKind::Knowledges)?;
	let decks: Vec<_> = lists(&pack).into_iter().map(|(_, deck)| deck).collect();
	let tables = arbiter_x_kernel_rift::pack::usage_of(&decks, |card| {
		pack.pool
			.get(card)
			.map_or_else(|| card.0.to_string(), |def| def.name.clone())
	});
	let manifest = arbiter_x_kernel_rift::pack::Manifest {
		format: arbiter_x_kernel_rift::pack::PACK_FORMAT,
		kind: PackKind::Knowledges,
		id: id.into(),
		name: name.into(),
		version: version.into(),
		ruleset: "riftbound".into(),
		requires: Default::default(),
		uses: vec![pack.manifest.id.clone()],
		notes: Some(
			"What bots know beyond the rules. usage/: by legend, how often its decks play each \
			 card (share: out of 100 decks; copies: the average in those decks). Written by \
			 `arbiter-x-kernel-rift-cli pack usage` over the deck lists of the packs beside it."
				.into(),
		),
	};
	arbiter_x_kernel_rift::pack::write_knowledge(out, manifest, &tables)?;
	println!(
		"wrote {} ({} legends, {} lists)",
		out.display(),
		tables.len(),
		decks.len()
	);
	Ok(())
}

/// Zips the packs at `from` into `out`, then reads it: with cards, as the game does; extras alone
/// are only parsed.
fn zip(from: &[PathBuf], out: &Path) -> Result<(), String> {
	let from: Vec<&Path> = from.iter().map(PathBuf::as_path).collect();
	let count = zip_packs(&from, out)?;
	println!("wrote {} ({count} packs)", out.display());
	let shelf = PackShelf::read(out)?;
	let is_cards = |kind| kind == PackKind::Cards;
	if shelf.packs.iter().any(|pack| is_cards(pack.manifest.kind)) {
		check(out)?;
	}
	Ok(())
}

/// Checks the packs at `path` (a pack folder, a zipped pack, every pack of a folder) together:
/// the cards load, and every deck list may be played: under the ban list too, but for the
/// official decks, which never change.
fn check(path: &Path) -> Result<(), String> {
	let shelf = PackShelf::read(path)?;
	let pack = shelf.assemble(|_| true)?;
	for part in &pack.parts {
		let what = match part.kind {
			PackKind::Cards => "cards",
			PackKind::Decks => "decks",
			PackKind::Arts => "arts",
			PackKind::Knowledges => "knowledges",
		};
		println!("{what} {} {} ({})", part.id, part.version, part.name);
	}
	let (implemented, partial, missing) = pack.coverage();
	println!(
		"{} cards: {implemented} implemented, {partial} partial, {missing} missing · hash {}",
		pack.cards.len(),
		pack.hash
	);
	let requires = &pack.manifest.requires;
	println!(
		"needs {} effects, {} abilities, {} keywords, {} native handlers: all present",
		requires.effects.len(),
		requires.abilities.len(),
		requires.keywords.len(),
		requires.native.len()
	);
	let missed: Vec<&str> = pack
		.pool
		.iter()
		.filter(|card| {
			card.effects()
				.iter()
				.any(|effect| effect.misses_its_group())
		})
		.map(|card| card.name.as_str())
		.collect();
	if !missed.is_empty() {
		return Err(format!(
			"an \"each\" does not take what its group holds: {}",
			missed.join(", ")
		));
	}
	if !pack.decks.is_empty() {
		let library = pack.library();
		let no_rules = BanList::default();
		let mut ok = 0;
		let mut levels: BTreeMap<u8, usize> = BTreeMap::new();
		for deck in &pack.decks {
			*levels.entry(deck.level).or_default() += 1;
			match parse_deck(&deck.text, &library).and_then(|list| {
				let rules = if deck.level == 1 {
					&no_rules
				} else {
					&pack.banned
				};
				validate_deck_with(&pack.pool, PlayerId(0), &list, rules)
					.map_err(|error| error.to_string())
			}) {
				Ok(()) => ok += 1,
				Err(error) => println!("  deck {} ({}): {error}", deck.name, deck.pack),
			}
		}
		let levels: Vec<String> = levels
			.iter()
			.map(|(level, count)| format!("{count} {}", PackDeck::level_name(*level)))
			.collect();
		println!(
			"{ok}/{} decks valid ({}) · {} banned cards",
			pack.decks.len(),
			levels.join(", "),
			pack.banned.len()
		);
		if ok < pack.decks.len() {
			return Err("some deck lists are not valid".into());
		}
	}
	Ok(())
}

/// The test pack's cards are its files; only the manifest (the blocks they use) is written.
fn test_manifest(out: &Path) -> Result<(), String> {
	test_pack()?.write_manifest(out)?;
	println!("wrote {}", out.join("manifest.yaml").display());
	check(out)
}

#[cfg(test)]
mod tests {
	use arbiter_x_kernel_rift::pack::BAN_LIST;

	use super::*;

	/// The card pack's ban list is held to, a folder or zipped, by every list but an official one.
	#[test]
	fn a_ban_list_counts_in_a_folder_and_in_a_zip() {
		let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/packs");
		let (cards, starters) = (
			packs.join("riftbound.cards"),
			packs.join("riftbound-starter.decks"),
		);
		let shelf = PackShelf::read(&packs).unwrap();
		let all = shelf.assemble(|_| true).unwrap();
		let (entry, deck) = crate::lists::of_level(&all, 1).remove(0);
		let banned = &all.pool.get(&deck.main_deck[0]).unwrap().name;
		let dir = std::env::temp_dir().join(format!("arbiter-x-bans-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		let mine = dir.join("mine.decks");
		std::fs::create_dir_all(mine.join("decks/one")).unwrap();
		std::fs::write(
			mine.join("manifest.yaml"),
			"format: 3\nkind: decks\nid: mine\nname: Mine\nversion: 1.0.0\nruleset: riftbound\nuses: [riftbound]\n",
		)
		.unwrap();
		let official = mine.join("decks/one/official.txt");
		std::fs::write(&official, &entry.text).unwrap();
		let zipped = dir.join("all.axpak");
		let mut files = arbiter_x_pack::read_folder(&cards).unwrap();
		files.insert(BAN_LIST.into(), format!("- {banned}\n"));
		let cards = dir.join("riftbound.cards");
		arbiter_x_pack::write_folder(&cards, &files).unwrap();
		let sources = [cards, starters, mine.clone()];
		zip(&sources, &zipped).unwrap();
		check(&zipped).unwrap();
		let text = entry.text.replace("# level: 1", "# level: 2");
		std::fs::write(mine.join("decks/one/intermediate.txt"), text).unwrap();
		std::fs::remove_file(official).unwrap();
		let error = zip(&sources, &zipped).unwrap_err();
		assert_eq!(error, "some deck lists are not valid");
		assert!(check(&zipped).is_err());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
