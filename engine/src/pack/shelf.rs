//! The packs of a place, read but not yet combined (`PackShelf`): what is there, which
//! replaces which.

use std::sync::Arc;

use arbiter_x_kernel::decks::BanList;

use super::*;

/// The manifest, then the cards (`cards/*.yaml`, or `*.json` in a built pack) with their ban
/// list (`bans/standard.txt`), the deck lists (`decks/<legend>/*.txt`, in a deck pack or beside the
/// cards) or the usage tables (`usage/*.yaml`, `*.json`).
pub(super) fn parse(source: &PackSource) -> Result<Parsed, String> {
	let at =
		|file: &str, error: &dyn std::fmt::Display| format!("{}/{file}: {error}", source.label);
	let manifest: Manifest = source.manifest()?;
	let mut cards = Vec::new();
	let mut decks = Vec::new();
	let mut usage = Vec::new();
	let mut banned = BanList::default();
	for (file, text) in &source.files {
		let parts: Vec<&str> = file.split('/').collect();
		match (manifest.kind, parts.as_slice()) {
			(PackKind::Cards, ["cards", name]) if arbiter_x_pack::data_stem(name).is_some() => {
				let set: Vec<PackCard> =
					arbiter_x_pack::read(name, text).map_err(|error| at(file, &error))?;
				cards.extend(set);
			}
			(PackKind::Cards, _) if file == BAN_LIST => banned = BanList::read(text),
			(PackKind::Cards | PackKind::Decks, ["decks", legend, name]) => {
				let Some(stem) = name.strip_suffix(".txt") else {
					continue;
				};
				let level = deck_level(stem, text)
					.filter(|level| (1..=4).contains(level))
					.ok_or_else(|| at(file, &"no level (1 to 4)"))?;
				decks.push(PackDeck {
					name: format!("{legend}--{stem}"),
					level,
					text: text.replace("\r\n", "\n"),
					pack: String::new(),
				});
			}
			(PackKind::Knowledges, ["usage", name])
				if arbiter_x_pack::data_stem(name).is_some() =>
			{
				let table: Usage =
					arbiter_x_pack::read(name, text).map_err(|error| at(file, &error))?;
				usage.push(table);
			}
			_ => {}
		}
	}
	if decks.len() > DECKS_MAX {
		return Err(format!("{}: more than {DECKS_MAX} decks", source.label));
	}
	Ok(Parsed {
		manifest,
		cards,
		decks,
		usage,
		banned,
	})
}

/// The most deck lists a pack has: each one is read at every start.
const DECKS_MAX: usize = 2_000;

/// The most copies of a card a usage table may say (as the numbers of a card: `limits.rs`).
const COPIES_MOST: f32 = 99.0;

/// A card pack's ban list for Standard: one `- name` line per banned card (rules:
/// deck.ban-list). In a folder of its own: a zip leaves out the loose files of a pack.
pub const BAN_LIST: &str = "bans/standard.txt";

/// What a pack's files hold.
pub(super) struct Parsed {
	manifest: Manifest,
	pub cards: Vec<PackCard>,
	decks: Vec<PackDeck>,
	usage: Vec<Usage>,
	banned: BanList,
}

/// One pack read from a place: its manifest, cards and deck lists, not yet checked or combined.
#[derive(Debug, Clone)]
pub struct ShelfPack {
	/// Where it was read (a folder, or a zip and its folder in it), for messages.
	pub label: String,
	pub manifest: Manifest,
	pub cards: Vec<PackCard>,
	decks: Vec<PackDeck>,
	usage: Vec<Usage>,
	/// The cards its ban list names, for a card pack.
	banned: BanList,
}

impl ShelfPack {
	/// The pack's folder name in a pack set (`riftbound.cards`, `riftbound-meta.decks`): its
	/// id and kind, unique where ids of two kinds may be the same.
	pub fn name(&self) -> String {
		pack_name(&self.manifest)
	}

	/// How many cards (a card pack), deck lists (a deck pack) or usage tables (a knowledge
	/// pack) it has.
	pub fn size(&self) -> usize {
		match self.manifest.kind {
			PackKind::Decks => self.decks.len(),
			PackKind::Knowledges => self.usage.len(),
			_ => self.cards.len(),
		}
	}
}

/// The deck lists of `shelved`, added to those of `pack`.
fn add_decks(pack: &mut CardPack, shelved: &ShelfPack) {
	pack.decks.extend(shelved.decks.iter().map(|deck| PackDeck {
		pack: shelved.manifest.id.clone(),
		..deck.clone()
	}));
}

/// Every pack read from a place (a folder of packs, a `*.axpak`, its bytes), parsed once, so a
/// host can turn packs on and off and combine them again without reading them again.
#[derive(Debug, Clone)]
pub struct PackShelf {
	pub label: String,
	/// Where it was read from (a pack file or a folder of them); none for bytes.
	pub path: Option<PathBuf>,
	pub packs: Vec<ShelfPack>,
}

impl PackShelf {
	/// Reads a pack folder, a zipped pack (`*.axpak`) or every pack of a folder.
	pub fn read(path: &Path) -> Result<PackShelf, String> {
		let mut shelf = PackShelf::from_sources(&path.display().to_string(), read_packs(path)?)?;
		shelf.path = Some(path.to_path_buf());
		Ok(shelf)
	}

	/// Adds the packs of `other` (read from another place, like a player's own folder) after
	/// these; one with the name (`id.kind`) of a pack already here takes its place. Returns
	/// the packs it replaced.
	pub fn extend(&mut self, other: PackShelf) -> Vec<ShelfPack> {
		let mut replaced = Vec::new();
		for pack in other.packs {
			let name = pack.name();
			if let Some(position) = self.packs.iter().position(|known| known.name() == name) {
				replaced.push(std::mem::replace(&mut self.packs[position], pack));
			} else {
				self.packs.push(pack);
			}
		}
		replaced
	}

	/// Reads a zipped pack (`*.axpak`) from its bytes, for hosts without files (the browser).
	pub fn read_zip_bytes(label: &str, bytes: Vec<u8>) -> Result<PackShelf, String> {
		let files = read_zip_from(label, std::io::Cursor::new(bytes))?;
		PackShelf::from_sources(label, split_packs(label, files, |_| Origin::Memory))
	}

	/// The packs of `sources`, read from `label`.
	pub fn from_sources(label: &str, sources: Vec<PackSource>) -> Result<PackShelf, String> {
		let mut packs = Vec::new();
		for source in sources {
			let parsed = parse(&source)?;
			packs.push(ShelfPack {
				label: source.label,
				manifest: parsed.manifest,
				cards: parsed.cards,
				decks: parsed.decks,
				usage: parsed.usage,
				banned: parsed.banned,
			});
		}
		Ok(PackShelf {
			label: label.to_string(),
			path: None,
			packs,
		})
	}

	/// The packs `keep` keeps, combined and checked: card packs merged, then the lists of the
	/// decks, theirs and the deck packs'. A deck pack that uses a card pack left out is left out too (an error only when
	/// that card pack is nowhere on the shelf).
	pub fn assemble(&self, keep: impl Fn(&Manifest) -> bool) -> Result<CardPack, String> {
		let mut cards: Option<CardPack> = None;
		for shelved in self.packs.iter().filter(|shelved| keep(&shelved.manifest)) {
			if shelved.manifest.kind != PackKind::Cards {
				continue;
			}
			let pack = CardPack::new(shelved.manifest.clone(), shelved.cards.clone())
				.map_err(|error| format!("{}: {error}", shelved.label))?;
			cards = Some(match cards {
				None => pack,
				Some(mut all) => {
					all.add(pack)?;
					all
				}
			});
		}
		let Some(mut pack) = cards else {
			return Err(format!("{}: no card pack", self.label));
		};
		let shelved_cards = |id: &String| {
			self.packs
				.iter()
				.any(|other| other.manifest.kind == PackKind::Cards && &other.manifest.id == id)
		};
		let mut art_packs = Vec::new();
		let mut tables: Vec<(&str, &Usage)> = Vec::new();
		for shelved in self.packs.iter().filter(|shelved| keep(&shelved.manifest)) {
			let manifest = &shelved.manifest;
			match manifest.kind {
				PackKind::Cards => {
					pack.banned.extend(shelved.banned.clone());
					add_decks(&mut pack, shelved);
				}
				PackKind::Arts => art_packs.push(manifest.clone()),
				PackKind::Decks | PackKind::Knowledges => {
					if let Some(missing) = manifest
						.uses
						.iter()
						.find(|id| !pack.parts.iter().any(|part| &&part.id == id))
					{
						if shelved_cards(missing) {
							continue;
						}
						return Err(format!(
							"{}: pack `{}` uses the card pack `{missing}`, which is not loaded",
							shelved.label, manifest.id
						));
					}
					tables.extend(
						shelved
							.usage
							.iter()
							.map(|table| (shelved.label.as_str(), table)),
					);
					add_decks(&mut pack, shelved);
					pack.parts.push(manifest.clone());
				}
			}
		}
		// The lists are what a player may know of another's deck (`CardPool::known_lists`).
		let library = pack.library();
		let lists: Vec<_> = (pack.decks.iter())
			.filter_map(|deck| crate::library::parse_deck(&deck.text, &library).ok())
			.collect();
		// It shares the pool, which would be copied to change it.
		drop(library);
		let pool = Arc::make_mut(&mut pack.pool);
		for list in &lists {
			pool.add_list(list);
		}
		// What the knowledge packs say of each legend's decks (`CardPool::known_usage`).
		for (label, table) in tables {
			let id = |name: &str| {
				pack.by_name
					.get(&crate::library::normalize_name(name))
					.cloned()
					.ok_or_else(|| format!("{label}: usage of {}: no card `{name}`", table.legend))
			};
			// A pack's numbers and its length are limited: a bot builds a deck from them.
			let used = |cards: &[UsageCard]| {
				cards
					.iter()
					.take(crate::DeckList::MOST)
					.map(|used| {
						Ok(crate::cards::UsedCard {
							card: id(&used.card)?,
							share: used.share.min(100),
							copies: (used.copies * 10.0).round().clamp(0.0, 10.0 * COPIES_MOST)
								as u32,
						})
					})
					.collect::<Result<Vec<_>, String>>()
			};
			let usage = crate::cards::KnownUsage {
				main: used(&table.cards)?,
				runes: used(&table.runes)?,
			};
			pool.add_usage(id(&table.legend)?, usage);
		}
		// Art packs are listed (the graphical client reads their images).
		pack.parts.extend(art_packs);
		pack.path = self.path.clone();
		Ok(pack)
	}
}
