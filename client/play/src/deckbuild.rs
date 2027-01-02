//! Decks outside a game: the catalog the front screens browse (the card pack, its deck lists and
//! the player's own), a deck being built, and the numbers a deck page shows. Deck rules come from
//! the engine (`validate_deck`); this module only keeps a draft that may be incomplete.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel::{CardId, PlayerId};
use arbiter_x_kernel_rift::cards::{CardDef, CardType, Domain, Keyword};
use arbiter_x_kernel_rift::library::{CardLibrary, parse_deck};
use arbiter_x_kernel_rift::pack::{CardPack, Manifest, PackKind, PackShelf, Status, pack_name};
use arbiter_x_kernel_rift::setup::validate_deck;
use arbiter_x_kernel_rift::{CardPool, DeckList};

/// Where a deck comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
	/// An official starter (level 1).
	Starter,
	/// A researched list (levels 2 to 4, from its `# level:` line).
	Level(u8),
	/// The player's own file.
	Mine,
}

#[derive(Clone)]
pub struct DeckEntry {
	pub name: String,
	pub label: String,
	pub origin: Origin,
	pub path: Option<PathBuf>,
	pub list: Option<DeckList>,
	/// Why it can't be played, if so.
	pub problem: Option<String>,
	/// Main deck copies the engine plays only in part or not at all.
	pub unfinished: usize,
	/// It holds a card a ban list names (`Catalog::banned`).
	pub banned: bool,
}

impl DeckEntry {
	pub fn playable(&self) -> bool {
		self.list.is_some() && self.problem.is_none()
	}

	pub fn legend(&self) -> Option<&CardId> {
		self.list.as_ref().map(|list| &list.legend)
	}
}

pub struct Catalog {
	pub pack: Arc<CardPack>,
	pub library: CardLibrary,
	pub statuses: BTreeMap<CardId, Status>,
	pub user_dir: PathBuf,
	pub decks: Vec<DeckEntry>,
	/// Every card a collection shows (one printing per name, no tokens), in collection order.
	pub collection: Vec<CardId>,
	/// What a search looks through, per card of `collection` (same order): its name, text and
	/// tags in lowercase, one per line, made once so a search allocates nothing per card.
	pub search_text: Vec<String>,
	/// `user_dir` as a full path, for showing (found once: it asks the file system).
	user_dir_shown: std::sync::OnceLock<String>,
	/// Another number for every catalog made: what a screen worked out of one is worked out
	/// again when it changes.
	pub stamp: u64,
	/// Every pack read, to turn card and deck packs on and off (Settings, Packs tab) without
	/// reading them again; none when the pack was made another way.
	pub shelf: Option<Arc<PackShelf>>,
	/// The packs turned off when `pack` was put together (`Settings::packs_off`).
	pub off: Vec<String>,
	/// Where the packs that come with the program were read (the player's installed packs are
	/// read after them, from `user_dir`), to read them all again after an install.
	pub places: Vec<PathBuf>,
	/// The names (`id.kind`) of packs that came with the program and that an installed pack of
	/// the same name replaces.
	pub replaced: Vec<String>,
	/// Why the player's installed packs could not be read, when they could not.
	pub trouble: Option<String>,
}

/// The catalogs made so far (`Catalog::stamp`).
static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The ruleset a pack of this game names.
pub const RULESET: &str = "riftbound";

/// Which packs the client uses: this game's that are not turned off
/// (`off`: folder names, `id.kind`). Art packs are only listed here, and turned on and off
/// by the art loader.
pub fn keeps(off: &[String]) -> impl Fn(&Manifest) -> bool + '_ {
	move |manifest| {
		manifest.kind == PackKind::Arts
			|| (manifest.ruleset == RULESET && !off.contains(&pack_name(manifest)))
	}
}

/// The packs of `shelf` the client uses with `off` turned off. With every card pack turned off,
/// an empty pool (named after the first card pack): no card, no deck, so no game starts.
fn assemble(shelf: &PackShelf, off: &[String]) -> Result<CardPack, String> {
	let keep = keeps(off);
	let any_cards = shelf
		.packs
		.iter()
		.any(|shelved| shelved.manifest.kind == PackKind::Cards && keep(&shelved.manifest));
	if !any_cards
		&& let Some(first) = shelf.packs.iter().find(|shelved| {
			shelved.manifest.kind == PackKind::Cards && shelved.manifest.ruleset == RULESET
		}) {
		return CardPack::new(first.manifest.clone(), Vec::new());
	}
	shelf.assemble(keep)
}

impl Catalog {
	/// The packs of `shelf` the client uses with `off` turned off, as a catalog.
	pub fn from_shelf(
		shelf: PackShelf,
		user_dir: PathBuf,
		off: &[String],
	) -> Result<Catalog, String> {
		let shelf = Arc::new(shelf);
		let mut catalog = Catalog::new(assemble(&shelf, off)?, user_dir);
		catalog.shelf = Some(shelf);
		catalog.off = off.to_vec();
		Ok(catalog)
	}

	/// The packs at `places` (they come with the program) and the player's installed ones
	/// (`user_dir/packs`, replacing those of the same name), with `off` turned off.
	pub fn read(places: &[PathBuf], user_dir: PathBuf, off: &[String]) -> Result<Catalog, String> {
		let of = |read: crate::packs::Read| {
			let mut catalog = Catalog::from_shelf(read.shelf, user_dir.clone(), off)?;
			catalog.places = places.to_vec();
			catalog.replaced = read.replaced;
			catalog.trouble = read.trouble;
			Ok(catalog)
		};
		of(crate::packs::read_shelf(places, &user_dir)?).or_else(|_: String| {
			// One installed pack the rules refuse would stop them all: each is tried on its own.
			let fits = |shelf: &PackShelf| assemble(shelf, off).map(drop);
			of(crate::packs::read_fitting(places, &user_dir, fits)?)
		})
	}

	/// The same shelf put together again with `off` turned off.
	pub fn with_off(&self, off: &[String]) -> Result<Catalog, String> {
		let shelf = self.shelf.clone().ok_or("no packs to choose from")?;
		let mut catalog = Catalog::new(assemble(&shelf, off)?, self.user_dir.clone());
		catalog.shelf = Some(shelf);
		catalog.off = off.to_vec();
		catalog.places = self.places.clone();
		catalog.replaced = self.replaced.clone();
		catalog.trouble = self.trouble.clone();
		Ok(catalog)
	}

	/// The same packs for another player's folder, whose own decks are read. Packs installed
	/// there are not: `read` takes those.
	pub fn for_user(&self, user_dir: PathBuf) -> Catalog {
		let mut catalog = Catalog {
			pack: self.pack.clone(),
			library: self.library.clone(),
			statuses: self.statuses.clone(),
			user_dir,
			decks: self.decks.clone(),
			collection: self.collection.clone(),
			search_text: self.search_text.clone(),
			user_dir_shown: std::sync::OnceLock::new(),
			stamp: MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
			shelf: self.shelf.clone(),
			off: self.off.clone(),
			places: self.places.clone(),
			replaced: self.replaced.clone(),
			trouble: self.trouble.clone(),
		};
		catalog.reload();
		catalog
	}

	pub fn new(pack: CardPack, user_dir: PathBuf) -> Catalog {
		let mut collection: Vec<&CardDef> = pack
			.pool
			.iter()
			.filter(|card| !token_printing(card))
			.collect();
		collection.sort_by_key(|card| collection_order(card));
		collection.dedup_by_key(|card| card.name.clone());
		let search_text = collection
			.iter()
			.map(|card| {
				let mut text = card.name.to_lowercase();
				for part in card.text.iter().chain(&card.tags) {
					text.push('\n');
					text.push_str(&part.to_lowercase());
				}
				text
			})
			.collect();
		let collection = collection.into_iter().map(|card| card.id.clone()).collect();
		let mut catalog = Catalog {
			library: pack.library(),
			statuses: pack
				.cards
				.iter()
				.map(|card| (card.card.id.clone(), card.status))
				.collect(),
			pack: Arc::new(pack),
			user_dir,
			decks: Vec::new(),
			collection,
			search_text,
			user_dir_shown: std::sync::OnceLock::new(),
			stamp: MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
			shelf: None,
			off: Vec::new(),
			places: Vec::new(),
			replaced: Vec::new(),
			trouble: None,
		};
		catalog.reload();
		catalog
	}

	/// The player's folder as a full path, for showing.
	pub fn user_dir_shown(&self) -> &str {
		self.user_dir_shown.get_or_init(|| {
			arbiter_x_pack::installed::tidy(
				&std::fs::canonicalize(&self.user_dir).unwrap_or_else(|_| self.user_dir.clone()),
			)
			.display()
			.to_string()
		})
	}

	pub fn pool(&self) -> &CardPool {
		&self.pack.pool
	}

	/// Reads the player's files again. The decks of the packs are read once: they stay what
	/// they were.
	pub fn reload(&mut self) {
		let mut decks = std::mem::take(&mut self.decks);
		decks.retain(|deck| deck.origin != Origin::Mine);
		if decks.is_empty() {
			decks = self.pack_decks();
		}
		for (path, text) in arbiter_x_play::files::list(&self.user_dir, "txt") {
			let name = path
				.file_stem()
				.map(|stem| stem.to_string_lossy().to_string())
				.unwrap_or_default();
			decks.push(self.entry(name, Origin::Mine, Some(path), text));
		}
		// Starters first (the simplest), then the researched lists by level, then the player's own.
		decks.sort_by_key(|deck| {
			let rank = match deck.origin {
				Origin::Starter => 0,
				Origin::Level(level) => level,
				Origin::Mine => u8::MAX,
			};
			(rank, deck.label.clone())
		});
		self.decks = decks;
	}

	/// The decks of the packs, as a list shows them.
	fn pack_decks(&self) -> Vec<DeckEntry> {
		let origin = |level| match level {
			0 | 1 => Origin::Starter,
			level => Origin::Level(level),
		};
		(self.pack.decks.iter())
			.map(|deck| {
				let (name, text) = (deck.name.clone(), deck.text.clone());
				self.entry(name, origin(deck.level), None, text)
			})
			.collect()
	}

	fn entry(
		&self,
		name: String,
		origin: Origin,
		path: Option<PathBuf>,
		text: String,
	) -> DeckEntry {
		let (list, problem) = match parse_deck(&text, &self.library) {
			Ok(list) => {
				let problem = check(self.pool(), &list).err();
				(Some(list), problem)
			}
			Err(error) => (None, Some(error)),
		};
		let unfinished = list.as_ref().map_or(0, |list| {
			list.main_deck
				.iter()
				.chain(std::iter::once(&list.champion))
				.filter(|id| self.status(id) != Status::Implemented)
				.count()
		});
		let banned = list.as_ref().is_some_and(|list| self.holds_banned(list));
		let legend = list.as_ref().and_then(|list| self.pool().get(&list.legend));
		// Two legends of one champion (a starter's and a later one): the label keeps the legend's subtitle.
		let shared = legend.is_some_and(|legend| {
			let champion = champion_of(&legend.name);
			self.pool()
				.iter()
				.filter(|card| {
					card.card_type == CardType::Legend && champion_of(&card.name) == champion
				})
				.map(|card| card.name.as_str())
				.collect::<std::collections::HashSet<_>>()
				.len()
				> 1
		});
		let label = label(&name, legend, shared);
		DeckEntry {
			name,
			label,
			origin,
			path,
			list,
			problem,
			unfinished,
			banned,
		}
	}

	/// A deck holds a card a ban list names, its sideboard included.
	pub fn holds_banned(&self, list: &DeckList) -> bool {
		[&list.legend, &list.champion]
			.into_iter()
			.chain(&list.main_deck)
			.chain(&list.rune_deck)
			.chain(&list.battlefields)
			.chain(&list.extra_legends)
			.chain(&list.sideboard)
			.any(|id| self.banned(id))
	}

	/// A card pack's ban list names this card (rules: deck.ban-list): shown, and
	/// nothing is refused for it.
	pub fn banned(&self, id: &CardId) -> bool {
		self.pool()
			.get(id)
			.is_some_and(|card| self.pack.banned.holds(&card.name))
	}

	pub fn status(&self, id: &CardId) -> Status {
		self.statuses.get(id).copied().unwrap_or_default()
	}
}

/// The champion of a legend's name: `Old Wei, Reed Blade` -> `Old Wei`.
fn champion_of(name: &str) -> &str {
	name.split([',', '(']).next().unwrap_or(name).trim()
}

/// A deck's title: the legend's champion and the tier from the file name
/// (`mira-tide-caller--champion` -> `Mira · champion`); the legend's whole name when its
/// champion has several legends (`shared`: `Old Wei, Reed Blade · beginner`); a
/// player's deck keeps its own name.
fn label(name: &str, legend: Option<&CardDef>, shared: bool) -> String {
	let champion = legend.map(|card| champion_of(&card.name).to_string());
	let title = |champion: &str| match legend {
		Some(card) if shared => card.name.trim().to_string(),
		_ => champion.to_string(),
	};
	match (champion, name.split_once("--")) {
		(Some(champion), Some((_, tier))) => format!("{} · {tier}", title(&champion)),
		(Some(champion), None) if name.contains(&champion.to_lowercase()) => title(&champion),
		_ => name.replace('-', " "),
	}
}

pub fn check(pool: &CardPool, list: &DeckList) -> Result<(), String> {
	validate_deck(pool, PlayerId(0), list).map_err(|error| {
		let text = error.to_string();
		text.strip_prefix("invalid deck for P1: ")
			.map_or(text.clone(), str::to_string)
	})
}

pub fn type_rank(card_type: CardType) -> u8 {
	match card_type {
		CardType::Legend => 0,
		CardType::Unit => 1,
		CardType::Spell => 2,
		CardType::Gear => 3,
		CardType::Battlefield => 4,
		CardType::Rune => 5,
	}
}

/// Collection order: domain, Energy cost, name (as card games sort a binder page).
fn collection_order(card: &CardDef) -> (u8, u8, u32, String) {
	let domain = card.domains.first().map_or(9, |domain| *domain as u8);
	(
		domain,
		type_rank(card.card_type),
		card.energy_cost,
		card.name.clone(),
	)
}

/// Tokens and other printings no deck can hold.
pub fn token_printing(card: &CardDef) -> bool {
	let token_number = card.id.0.rsplit('-').any(|part| {
		part.strip_prefix('t')
			.is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
	});
	let free = card.domains.is_empty()
		&& card.energy_cost == 0
		&& card.power_cost == 0
		&& matches!(
			card.card_type,
			CardType::Unit | CardType::Spell | CardType::Gear
		);
	card.token || token_number || free || card.name.contains(" // ")
}

/// The set code of a card id (`rb:ogn-001-298` -> `OGN`).
pub fn set_code(id: &CardId) -> String {
	let bare = id.0.split_once(':').map_or(id.0.as_ref(), |(_, rest)| rest);
	bare.split('-').next().unwrap_or("").to_uppercase()
}

/// The part of a deck a card goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
	Legend,
	Champion,
	Main,
	Battlefields,
	Runes,
	/// The legends chosen besides the starting one (rules: deck.extra-legends): shown only
	/// for a deck with a card that asks for them.
	ExtraLegends,
	/// The cards kept beside the deck for a match of several games (rules: deck.sideboard).
	Sideboard,
}

impl Section {
	pub const ALL: [Section; 7] = [
		Section::Legend,
		Section::Champion,
		Section::Main,
		Section::Battlefields,
		Section::Runes,
		Section::ExtraLegends,
		Section::Sideboard,
	];

	pub fn label(self) -> &'static str {
		match self {
			Section::Legend => "Legend",
			Section::Champion => "Champion",
			Section::Main => "Main deck",
			Section::Battlefields => "Battlefields",
			Section::Runes => "Runes",
			Section::ExtraLegends => "Extra legends",
			Section::Sideboard => "Sideboard",
		}
	}

	/// The label on a narrow screen.
	pub fn short(self) -> &'static str {
		match self {
			Section::Legend => "Legend",
			Section::Champion => "Champ",
			Section::Main => "Main",
			Section::Battlefields => "Fields",
			Section::Runes => "Runes",
			Section::ExtraLegends => "Extras",
			Section::Sideboard => "Side",
		}
	}

	/// Whether `count` cards fill the section (a sideboard may hold fewer, or none).
	pub fn complete(self, count: usize) -> bool {
		match self {
			Section::Sideboard => count <= self.size(),
			_ => count == self.size(),
		}
	}

	/// How many cards the section holds when complete (a sideboard: at most).
	pub fn size(self) -> usize {
		match self {
			Section::Sideboard => DeckList::SIDEBOARD,
			Section::Legend | Section::Champion => 1,
			Section::Main => 39,
			Section::Battlefields | Section::ExtraLegends => 3,
			Section::Runes => 12,
		}
	}
}

/// A deck being built: like a `DeckList`, but parts may be missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
	pub name: String,
	pub legend: Option<CardId>,
	pub champion: Option<CardId>,
	pub main: Vec<CardId>,
	pub runes: Vec<CardId>,
	pub battlefields: Vec<CardId>,
	pub extra_legends: Vec<CardId>,
	pub sideboard: Vec<CardId>,
	/// The file it was opened from (saving replaces it).
	pub path: Option<PathBuf>,
}

impl Draft {
	pub fn from_list(name: &str, list: &DeckList, path: Option<PathBuf>) -> Draft {
		Draft {
			name: name.to_string(),
			legend: Some(list.legend.clone()),
			champion: Some(list.champion.clone()),
			main: list.main_deck.clone(),
			runes: list.rune_deck.clone(),
			battlefields: list.battlefields.clone(),
			extra_legends: list.extra_legends.clone(),
			sideboard: list.sideboard.clone(),
			path,
		}
	}

	pub fn list(&self) -> Result<DeckList, String> {
		Ok(DeckList {
			extra_legends: self.extra_legends.clone(),
			sideboard: self.sideboard.clone(),
			legend: self.legend.clone().ok_or("choose a legend")?,
			champion: self.champion.clone().ok_or("choose a champion")?,
			main_deck: self.main.clone(),
			rune_deck: self.runes.clone(),
			battlefields: self.battlefields.clone(),
		})
	}

	pub fn problem(&self, pool: &CardPool) -> Option<String> {
		match self.list() {
			Ok(list) => check(pool, &list).err(),
			Err(error) => Some(error),
		}
	}

	pub fn cards(&self, section: Section) -> Vec<CardId> {
		match section {
			Section::Legend => self.legend.iter().cloned().collect(),
			Section::Champion => self.champion.iter().cloned().collect(),
			Section::Main => self.main.clone(),
			Section::Battlefields => self.battlefields.clone(),
			Section::Runes => self.runes.clone(),
			Section::ExtraLegends => self.extra_legends.clone(),
			Section::Sideboard => self.sideboard.clone(),
		}
	}

	/// Whether a card of the deck asks for extra legends ("If this is in your deck, choose 3
	/// different legends in addition to your starting legend.").
	pub fn wants_extra_legends(&self, pool: &CardPool) -> bool {
		self.main
			.iter()
			.chain(&self.champion)
			.filter_map(|id| pool.get(id))
			.any(|card| card.has_keyword(Keyword::ExtraLegends))
	}

	/// The parts of this deck: the extra legends only when a card asks for them (or some are
	/// there already).
	pub fn sections(&self, pool: &CardPool) -> Vec<Section> {
		let extras = self.wants_extra_legends(pool) || !self.extra_legends.is_empty();
		Section::ALL
			.into_iter()
			.filter(|section| *section != Section::ExtraLegends || extras)
			.collect()
	}

	pub fn count(&self, section: Section) -> usize {
		self.cards(section).len()
	}

	/// Copies of a card by name in the main deck, the champion slot and the sideboard (the
	/// 3-copy rule counts them together).
	/// Whether the deck holds every copy of `card` it may: three of a name, unless the card
	/// says any number.
	pub fn full_of(&self, pool: &CardPool, card: &CardDef) -> bool {
		!card.has_keyword(Keyword::AnyNumber) && self.copies_named(pool, &card.name) >= 3
	}

	pub fn copies_named(&self, pool: &CardPool, name: &str) -> usize {
		self.main
			.iter()
			.chain(&self.champion)
			.chain(&self.sideboard)
			.filter(|id| pool.get(id).is_some_and(|card| card.name == name))
			.count()
	}

	pub fn identity(&self, pool: &CardPool) -> Option<Vec<Domain>> {
		self.legend
			.as_ref()
			.and_then(|id| pool.get(id))
			.map(|card| card.domains.clone())
	}

	/// Whether a card can go in a section, given the legend chosen so far.
	pub fn fits(&self, pool: &CardPool, section: Section, card: &CardDef) -> bool {
		let inside = self
			.identity(pool)
			.is_none_or(|identity| card.domains.iter().all(|domain| identity.contains(domain)));
		match section {
			Section::Legend => card.card_type == CardType::Legend,
			Section::Champion => card.card_type == CardType::Unit && card.champion && inside,
			Section::Main | Section::Sideboard => {
				matches!(
					card.card_type,
					CardType::Unit | CardType::Spell | CardType::Gear
				) && inside
			}
			Section::Battlefields => card.card_type == CardType::Battlefield,
			Section::Runes => card.card_type == CardType::Rune && inside,
			// Legends of other names than the starting one.
			Section::ExtraLegends => {
				card.card_type == CardType::Legend
					&& self
						.legend
						.as_ref()
						.and_then(|id| pool.get(id))
						.is_none_or(|legend| legend.name != card.name)
			}
		}
	}

	/// The section a clicked card goes to: the one shown, else the natural one for its type.
	pub fn section_for(&self, pool: &CardPool, shown: Section, card: &CardDef) -> Option<Section> {
		if self.fits(pool, shown, card) {
			return Some(shown);
		}
		[
			Section::Legend,
			Section::Main,
			Section::Battlefields,
			Section::Runes,
		]
		.into_iter()
		.find(|section| self.fits(pool, *section, card))
	}

	/// Adds a copy (a legend or champion replaces the one chosen). A new legend drops the cards
	/// outside its domains and fills an empty rune deck evenly.
	pub fn add(&mut self, pool: &CardPool, section: Section, id: &CardId) -> Result<(), String> {
		let card = pool.get(id).ok_or("unknown card")?;
		if !self.fits(pool, section, card) {
			return Err(format!("{} does not go in {}", card.name, section.label()));
		}
		match section {
			Section::Legend => {
				self.legend = Some(id.clone());
				self.extra_legends
					.retain(|extra| pool.get(extra).is_some_and(|extra| extra.name != card.name));
				let identity = card.domains.clone();
				let inside = |other: &CardId| {
					pool.get(other).is_some_and(|other| {
						other.domains.iter().all(|domain| identity.contains(domain))
					})
				};
				if self.champion.as_ref().is_some_and(|other| !inside(other)) {
					self.champion = None;
				}
				self.main.retain(&inside);
				self.sideboard.retain(&inside);
				self.runes.retain(&inside);
				if self.runes.is_empty() {
					let runes: Vec<CardId> = pool
						.iter()
						.filter(|rune| rune.card_type == CardType::Rune && !token_printing(rune))
						.filter(|rune| rune.domains.iter().all(|domain| identity.contains(domain)))
						.map(|rune| rune.id.clone())
						.collect();
					let mut by_domain: BTreeMap<Domain, CardId> = BTreeMap::new();
					for rune in runes {
						if let Some(domain) = pool.get(&rune).and_then(|card| card.domains.first())
						{
							by_domain.entry(*domain).or_insert(rune);
						}
					}
					let picks: Vec<CardId> = by_domain.into_values().collect();
					for index in 0..12 {
						if let Some(rune) = picks.get(index % picks.len().max(1)) {
							self.runes.push(rune.clone());
						}
					}
				}
			}
			Section::Champion => {
				if self.champion.is_none() && self.full_of(pool, card) {
					return Err(format!("already 3 copies of {}", card.name));
				}
				self.champion = Some(id.clone());
			}
			Section::Main => {
				if self.full_of(pool, card) {
					return Err(format!("already 3 copies of {}", card.name));
				}
				if self.main.len() >= 39 {
					return Err("the main deck is full (40 with the champion)".into());
				}
				self.main.push(id.clone());
			}
			Section::Sideboard => {
				if self.full_of(pool, card) {
					return Err(format!("already 3 copies of {}", card.name));
				}
				if self.sideboard.len() >= DeckList::SIDEBOARD {
					return Err(format!(
						"the sideboard is full ({} cards)",
						DeckList::SIDEBOARD
					));
				}
				self.sideboard.push(id.clone());
			}
			Section::Runes => {
				if self.runes.len() >= 12 {
					return Err("12 runes already: remove one first".into());
				}
				self.runes.push(id.clone());
			}
			Section::Battlefields => {
				if self.battlefields.contains(id) {
					return Err(format!("{} is already in", card.name));
				}
				if self.battlefields.len() >= 3 {
					return Err("3 battlefields already: remove one first".into());
				}
				self.battlefields.push(id.clone());
			}
			Section::ExtraLegends => {
				if !self.wants_extra_legends(pool) {
					return Err("no card of this deck asks for extra legends".into());
				}
				let named =
					|other: &CardId| pool.get(other).is_some_and(|other| other.name == card.name);
				if self.extra_legends.iter().any(named) {
					return Err(format!("{} is already in", card.name));
				}
				if self.extra_legends.len() >= 3 {
					return Err("3 extra legends already: remove one first".into());
				}
				self.extra_legends.push(id.clone());
			}
		}
		Ok(())
	}

	/// Removes a copy; the extra legends go with the last card that asks for them.
	pub fn remove_from(&mut self, pool: &CardPool, section: Section, id: &CardId) -> bool {
		let removed = self.remove(section, id);
		if removed && !self.wants_extra_legends(pool) {
			self.extra_legends.clear();
		}
		removed
	}

	pub fn remove(&mut self, section: Section, id: &CardId) -> bool {
		let cards = match section {
			Section::Legend => return self.legend.take_if(|card| card == id).is_some(),
			Section::Champion => return self.champion.take_if(|card| card == id).is_some(),
			Section::Main => &mut self.main,
			Section::Runes => &mut self.runes,
			Section::Battlefields => &mut self.battlefields,
			Section::ExtraLegends => &mut self.extra_legends,
			Section::Sideboard => &mut self.sideboard,
		};
		match cards.iter().rposition(|card| card == id) {
			Some(index) => {
				cards.remove(index);
				true
			}
			None => false,
		}
	}

	/// The deck as a deck list in the usual format ("Legend:", "MainDeck:", "Runes:"…), what
	/// `parse_deck` reads and other deck sites import.
	pub fn text(&self, pool: &CardPool) -> String {
		let mut text = String::new();
		let mut section = |title: &str, ids: &[CardId]| {
			if ids.is_empty() {
				return;
			}
			text.push_str(title);
			text.push_str(":\n");
			for (count, card) in grouped(pool, ids) {
				text.push_str(&format!("{count} {}\n", card.name));
			}
			text.push('\n');
		};
		section("Legend", self.legend.as_slice());
		section("Extra Legends", &self.extra_legends);
		section("Champion", self.champion.as_slice());
		section("MainDeck", &self.main);
		section("Battlefields", &self.battlefields);
		section("Runes", &self.runes);
		section("Sideboard", &self.sideboard);
		text
	}

	/// Writes the deck into `dir` (replacing the file it came from). Returns its path.
	pub fn save(&self, pool: &CardPool, dir: &Path) -> Result<PathBuf, String> {
		arbiter_x_play::decks::save(dir, &self.name, &self.text(pool), self.path.as_deref())
	}
}

/// Cards with their copies, in play order: type, cost, name.
pub fn grouped<'a>(pool: &'a CardPool, ids: &[CardId]) -> Vec<(usize, &'a CardDef)> {
	let mut counts: BTreeMap<&CardId, usize> = BTreeMap::new();
	for id in ids {
		*counts.entry(id).or_insert(0) += 1;
	}
	let mut cards: Vec<(usize, &CardDef)> = counts
		.into_iter()
		.filter_map(|(id, count)| Some((count, pool.get(id)?)))
		.collect();
	cards.sort_by_key(|(_, card)| {
		(
			type_rank(card.card_type),
			card.energy_cost,
			card.name.clone(),
		)
	});
	cards
}

/// Main deck cards by Energy cost: 0 to 6, then 7 and more.
pub fn curve(pool: &CardPool, ids: &[CardId]) -> [usize; 8] {
	let cards = ids.iter().filter_map(|id| pool.get(id));
	arbiter_x_play::decks::curve(cards.map(|card| card.energy_cost))
}
