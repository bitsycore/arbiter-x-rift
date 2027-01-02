//! Card packs: a card with its status (`PackCard`), the loaded and checked packs
//! (`CardPack`), a pack built from a pool.

use std::sync::Arc;

use super::*;

/// How many of a pack's faults are said at once.
const ERRORS_SHOWN: usize = 50;

/// The most cards a pack has: each one is read at every start.
const CARDS_MAX: usize = 10_000;

/// How much of a card's printed text its behavior covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
	/// The behavior does everything the card says.
	#[default]
	Implemented,
	/// Some of the card's text is not in the behavior (that part does nothing).
	Partial,
	/// Only the characteristics (stats, type) are there.
	Missing,
}

/// One card in a pack file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackCard {
	#[serde(flatten)]
	pub card: CardDef,
	#[serde(default)]
	pub status: Status,
}

/// The set a card's file is named after: its three-letter set code (`rb:ogn-001-298` and the
/// token `rb:unl-t01`), else its id's namespace (`test:legend-butcher` is in `test`).
#[cfg(feature = "yaml")]
pub(super) fn card_set(id: &str) -> String {
	let (space, rest) = id.split_once(':').unwrap_or(("cards", id));
	let number = |text: &str| {
		let text = text
			.strip_prefix(|c: char| c.is_ascii_alphabetic())
			.unwrap_or(text);
		text.starts_with(|c: char| c.is_ascii_digit())
	};
	match rest.split_once('-') {
		Some((set, rest))
			if set.len() == 3 && set.chars().all(|c| c.is_ascii_alphabetic()) && number(rest) =>
		{
			set.to_lowercase()
		}
		_ => space.to_lowercase(),
	}
}

/// Loaded, checked packs: the cards of every card pack and the lists of every deck pack.
#[derive(Debug, Clone)]
pub struct CardPack {
	/// The first card pack (the one a game names).
	pub manifest: Manifest,
	/// Every pack loaded, card packs first.
	pub parts: Vec<Manifest>,
	pub cards: Vec<PackCard>,
	/// Shared with every game and deck library made of the pack.
	pub pool: Arc<CardPool>,
	/// Normalized name → card id, for deck lists.
	pub by_name: BTreeMap<String, CardId>,
	/// Content hash of the card packs (16 hex digits; printed text left out); saves pin it.
	pub hash: String,
	/// Deck lists from the deck packs, in pack order.
	pub decks: Vec<PackDeck>,
	/// The cards the card packs' ban lists name (rules: deck.ban-list).
	pub banned: arbiter_x_kernel::decks::BanList,
	/// Where it was loaded from (a pack file or a folder of them).
	pub path: Option<PathBuf>,
}

impl CardPack {
	/// Builds and checks a card pack from a manifest and its cards.
	pub fn new(manifest: Manifest, mut cards: Vec<PackCard>) -> Result<CardPack, String> {
		if manifest.format != PACK_FORMAT {
			return Err(format!(
				"pack `{}` has format {}, this engine reads format {PACK_FORMAT}",
				manifest.id, manifest.format
			));
		}
		if cards.len() > CARDS_MAX {
			return Err(format!(
				"pack `{}` has more than {CARDS_MAX} cards",
				manifest.id
			));
		}
		if manifest.kind != PackKind::Cards {
			return Err(format!("pack `{}` is not a card pack", manifest.id));
		}
		if manifest.ruleset != "riftbound" {
			return Err(format!(
				"pack `{}` is for the `{}` ruleset, not riftbound",
				manifest.id, manifest.ruleset
			));
		}
		let missing = manifest.requires.missing_from(&capabilities());
		if !missing.is_empty() {
			return Err(format!(
				"pack `{}` needs blocks this engine does not have: {}",
				manifest.id,
				missing.join(", ")
			));
		}
		cards.sort_by(|a, b| a.card.id.cmp(&b.card.id));
		let mut pool = CardPool::new();
		let mut by_name = BTreeMap::new();
		let mut errors = Vec::new();
		for entry in &mut cards {
			let card = &mut entry.card;
			if pool.get(&card.id).is_some() {
				errors.push(format!("{}: duplicate card id", card.id));
				continue;
			}
			let undeclared = Blocks::of_card(card).missing_from(&manifest.requires);
			if !undeclared.is_empty() {
				errors.push(format!(
					"{} ({}): uses blocks the manifest does not declare: {}",
					card.id,
					card.name,
					undeclared.join(", ")
				));
			}
			if let Some(why) = limits::out_of_bounds(card) {
				errors.push(format!("{} ({}): {why}", card.id, card.name));
			}
			card.partial = false;
			by_name
				.entry(crate::library::normalize_name(&card.name))
				.or_insert_with(|| card.id.clone());
			let mut playing = card.clone();
			playing.partial = entry.status != Status::Implemented;
			pool.insert(playing);
		}
		if !errors.is_empty() {
			let more = errors.len().saturating_sub(ERRORS_SHOWN);
			errors.truncate(ERRORS_SHOWN);
			if more > 0 {
				errors.push(format!("and {more} more"));
			}
			return Err(format!(
				"pack `{}` is not valid:\n  {}",
				manifest.id,
				errors.join("\n  ")
			));
		}
		let mut hasher = StableHasher::new();
		let behavior: Vec<PackCard> = cards
			.iter()
			.map(|entry| {
				let mut entry = entry.clone();
				entry.card.text = None;
				entry
			})
			.collect();
		hasher.write(
			serde_json::to_string(&(&manifest, &behavior))
				.map_err(|error| error.to_string())?
				.as_bytes(),
		);
		Ok(CardPack {
			parts: vec![manifest.clone()],
			manifest,
			cards,
			pool: Arc::new(pool),
			by_name,
			hash: format!("{:016x}", hasher.finish()),
			decks: Vec::new(),
			banned: arbiter_x_kernel::decks::BanList::default(),
			path: None,
		})
	}

	/// Loads a pack folder, a zipped pack (`*.axpak`) or every pack of a folder: card packs add
	/// their cards (an id may appear once), deck packs their lists (each needs the card packs it
	/// uses).
	pub fn load(path: &Path) -> Result<CardPack, String> {
		PackShelf::read(path)?.assemble(|_| true)
	}

	/// Adds another card pack's cards.
	pub(super) fn add(&mut self, other: CardPack) -> Result<(), String> {
		let pool = Arc::make_mut(&mut self.pool);
		for card in other.pool.iter() {
			if pool.get(&card.id).is_some() {
				return Err(format!(
					"{}: in both `{}` and `{}`",
					card.id, self.manifest.id, other.manifest.id
				));
			}
			pool.insert(card.clone());
		}
		for (name, id) in other.by_name {
			self.by_name.entry(name).or_insert(id);
		}
		self.cards.extend(other.cards);
		self.parts.extend(other.parts);
		let mut hasher = StableHasher::new();
		hasher.write(format!("{}+{}", self.hash, other.hash).as_bytes());
		self.hash = format!("{:016x}", hasher.finish());
		Ok(())
	}

	/// Writes a card pack folder (only its own cards; the pack must be a single card pack): the
	/// manifest, then `cards/<set>.yaml` per set.
	#[cfg(feature = "yaml")]
	pub fn write(&self, dir: &Path) -> Result<(), String> {
		let mut sets: BTreeMap<String, Vec<&PackCard>> = BTreeMap::new();
		for card in &self.cards {
			sets.entry(card_set(&card.card.id.0))
				.or_default()
				.push(card);
		}
		let mut files = Files::new();
		files.insert(MANIFEST_FILE.into(), manifest_text(&self.manifest)?);
		for (set, cards) in sets {
			files.insert(
				format!("cards/{set}.yaml"),
				serde_norway::to_string(&cards).map_err(|error| error.to_string())?,
			);
		}
		write_folder(dir, &files)
	}

	/// Writes only the manifest of a pack folder, whose card files are written by hand.
	#[cfg(feature = "yaml")]
	pub fn write_manifest(&self, dir: &Path) -> Result<(), String> {
		let path = dir.join(MANIFEST_FILE);
		std::fs::write(&path, manifest_text(&self.manifest)?)
			.map_err(|error| format!("{}: {error}", path.display()))
	}

	/// The library view used by deck parsing.
	pub fn library(&self) -> crate::library::CardLibrary {
		crate::library::CardLibrary {
			pool: self.pool.clone(),
			by_name: self.by_name.clone(),
		}
	}

	/// Card counts by status.
	pub fn coverage(&self) -> (usize, usize, usize) {
		let count = |status| {
			self.cards
				.iter()
				.filter(|card| card.status == status)
				.count()
		};
		(
			count(Status::Implemented),
			count(Status::Partial),
			count(Status::Missing),
		)
	}
}

/// Builds a card pack from a card pool: status from `partial`, the manifest's `requires`
/// computed from the cards. Printed text is kept.
pub fn pack_from_pool(
	pool: &CardPool,
	id: &str,
	name: &str,
	version: &str,
	notes: Option<String>,
) -> Result<CardPack, String> {
	let mut requires = Blocks::default();
	let cards: Vec<PackCard> = pool
		.packed()
		.map(|card| {
			let mut card = card.clone();
			let status = if !card.partial {
				Status::Implemented
			} else if card.keywords.is_empty()
				&& card.effect.is_none()
				&& card.triggers.is_empty()
				&& card.activated.is_empty()
				&& card.empowered.is_none()
				&& card.equipment.is_none()
				&& card.auras.is_empty()
				&& card.discounts.is_empty()
				&& card.repeat.is_empty()
				&& card.additional.is_none()
				&& card.flow.is_none()
			{
				Status::Missing
			} else {
				Status::Partial
			};
			card.partial = false;
			requires.extend(Blocks::of_card(&card));
			PackCard { card, status }
		})
		.collect();
	CardPack::new(
		Manifest {
			format: PACK_FORMAT,
			kind: PackKind::Cards,
			id: id.into(),
			name: name.into(),
			version: version.into(),
			ruleset: "riftbound".into(),
			requires,
			uses: Vec::new(),
			notes,
		},
		cards,
	)
}

/// The test cards as a pack: the manifest of `tests/packs/arbiter-x-test.cards`.
#[cfg(feature = "test-cards")]
pub fn test_pack() -> Result<CardPack, String> {
	pack_from_pool(
		&CardPool::test_pool(),
		"arbiter-x-test",
		"Arbiter X test cards",
		"1.0.0",
		Some("The engine's own test cards (no Riot data).".into()),
	)
}
