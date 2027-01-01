//! `pack unread`: the card text the recognizer does not read yet, for `ax.py rift unread` and
//! `ax.py rift census`.

use std::path::{Path, PathBuf};

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel_rift::CardType;
use arbiter_x_kernel_rift::library::parse_deck;
use arbiter_x_kernel_rift::setup::validate_deck;

use crate::args::{Args, Done};
use crate::lists::PACKS;

/// Prints every line left unread, or writes it into `FILE`: `UNPARSED`, the card's id, its type
/// and the line, tab-separated. Its summary goes to stderr: the cards of each type and how many
/// are fully read, then every deck list (`*.txt` at any depth) under the packs checked against
/// them.
pub(crate) fn unread(args: &[String]) -> Done {
	let mut paths = Vec::new();
	let mut out = None;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--out" => out = Some(args.path()?),
			_ => paths.push(args.place()?),
		}
	}
	let mut paths = paths.into_iter();
	let cards = paths
		.next()
		.unwrap_or_else(|| PathBuf::from("games/riftbound/data/cards"));
	let mut packs: Vec<PathBuf> = paths.collect();
	if packs.is_empty() {
		packs.push(PathBuf::from(PACKS));
	}
	let library = arbiter_x_kernel_rift_recognizer::load_dir(&cards)?;
	let lines: String = arbiter_x_kernel_rift_recognizer::unread_lines()
		.iter()
		.map(|line| format!("{line}\n"))
		.collect();
	match out {
		Some(file) => {
			std::fs::write(&file, &lines).map_err(|error| format!("{}: {error}", file.display()))?
		}
		None => print!("{lines}"),
	}

	let all: Vec<_> = library.pool.iter().collect();
	for kind in [
		CardType::Unit,
		CardType::Spell,
		CardType::Gear,
		CardType::Legend,
		CardType::Battlefield,
	] {
		let cards: Vec<_> = all.iter().filter(|def| def.card_type == kind).collect();
		let full = cards.iter().filter(|def| !def.partial).count();
		eprintln!("{kind:?}: {} cards, {full} fully implemented", cards.len());
	}
	let mut files = Vec::new();
	for dir in &packs {
		deck_lists(dir, &mut files);
	}
	files.sort();
	let mut ok = 0;
	for path in &files {
		let legend = path.parent().and_then(Path::file_name).unwrap_or_default();
		let name = format!(
			"{}--{}",
			legend.to_string_lossy(),
			path.file_stem().unwrap_or_default().to_string_lossy()
		);
		let text = std::fs::read_to_string(path)
			.map_err(|error| format!("{}: {error}", path.display()))?;
		match parse_deck(&text, &library) {
			Ok(deck) => match validate_deck(&library.pool, PlayerId(0), &deck) {
				Ok(()) => {
					ok += 1;
					let cards = deck.main_deck.iter().chain([&deck.champion]);
					let full = cards
						.clone()
						.filter(|id| library.pool.get(id).is_some_and(|def| !def.partial))
						.count();
					eprintln!(
						"ok    {name}: {full}/{} main-deck cards fully implemented",
						cards.count()
					);
				}
				Err(error) => eprintln!("BAD   {name}: {error}"),
			},
			Err(error) => eprintln!("ERR   {name}: {error}"),
		}
	}
	eprintln!("{ok}/{} decks playable", files.len());
	Ok(())
}

/// Every `*.txt` under `dir`, at any depth.
fn deck_lists(dir: &Path, files: &mut Vec<PathBuf>) {
	for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
		let path = entry.path();
		if path.is_dir() {
			// A card pack's ban lists are names, not decks.
			if path.file_name().is_some_and(|name| name != "bans") {
				deck_lists(&path, files);
			}
		} else if path.extension().is_some_and(|ext| ext == "txt") {
			files.push(path);
		}
	}
}
