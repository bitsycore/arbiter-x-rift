//! Knowledge packs: what bots know beyond the rules (how often the decks of a legend play
//! each card).

use super::*;

/// How often the decks of a legend play each card: one file of a knowledge pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Usage {
	/// The legend's name.
	pub legend: String,
	/// How many decks were counted.
	pub decks: u32,
	/// The Main Deck, the Chosen Champion included.
	pub cards: Vec<UsageCard>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub runes: Vec<UsageCard>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageCard {
	/// The card's name, as in a deck list.
	pub card: String,
	/// Out of 100 decks, how many play it.
	pub share: u32,
	/// Its average copies in the decks that play it.
	pub copies: f32,
}

/// How often `decks` (the lists of one legend) play each card: every list counts once.
pub fn known_usage(decks: &[&DeckList]) -> crate::cards::KnownUsage {
	use crate::cards::UsedCard;
	let table = |lists: Vec<Vec<&CardId>>| -> Vec<UsedCard> {
		// By card: the decks that play it, and its copies in them.
		let mut counts: BTreeMap<&CardId, (u32, u32)> = BTreeMap::new();
		for list in &lists {
			let mut copies: BTreeMap<&CardId, u32> = BTreeMap::new();
			for card in list {
				*copies.entry(card).or_default() += 1;
			}
			for (card, copies) in copies {
				let count = counts.entry(card).or_default();
				count.0 += 1;
				count.1 += copies;
			}
		}
		let all = lists.len().max(1) as u32;
		counts
			.into_iter()
			.map(|(card, (decks, copies))| UsedCard {
				card: card.clone(),
				share: (decks * 100 + all / 2) / all,
				copies: (copies * 10 + decks / 2) / decks,
			})
			.collect()
	};
	crate::cards::KnownUsage {
		main: table(
			decks
				.iter()
				.map(|deck| {
					deck.main_deck
						.iter()
						.chain(std::iter::once(&deck.champion))
						.collect()
				})
				.collect(),
		),
		runes: table(
			decks
				.iter()
				.map(|deck| deck.rune_deck.iter().collect())
				.collect(),
		),
	}
}

/// The usage tables of `decks`, a legend each, as a knowledge pack writes them. `name` gives
/// a card's name.
pub fn usage_of(decks: &[DeckList], name: impl Fn(&CardId) -> String) -> Vec<Usage> {
	let mut by_legend: BTreeMap<&CardId, Vec<&DeckList>> = BTreeMap::new();
	for deck in decks {
		by_legend.entry(&deck.legend).or_default().push(deck);
	}
	let named = |cards: Vec<crate::cards::UsedCard>| -> Vec<UsageCard> {
		let mut cards: Vec<UsageCard> = cards
			.into_iter()
			.map(|used| UsageCard {
				card: name(&used.card),
				share: used.share,
				copies: used.copies as f32 / 10.0,
			})
			.collect();
		cards.sort_by(|one, other| {
			other
				.share
				.cmp(&one.share)
				.then_with(|| one.card.cmp(&other.card))
		});
		cards
	};
	by_legend
		.into_iter()
		.map(|(legend, decks)| {
			let usage = known_usage(&decks);
			Usage {
				legend: name(legend),
				decks: decks.len() as u32,
				cards: named(usage.main),
				runes: named(usage.runes),
			}
		})
		.collect()
}

/// A file name for a card's name: `mira-tide-caller`.
#[cfg(feature = "yaml")]
pub(super) fn slug(name: &str) -> String {
	let mut slug = String::new();
	for letter in name.chars() {
		if letter.is_ascii_alphanumeric() {
			slug.push(letter.to_ascii_lowercase());
		} else if !slug.ends_with('-') && !slug.is_empty() {
			slug.push('-');
		}
	}
	slug.trim_end_matches('-').to_string()
}

/// Writes a knowledge pack folder: one usage file per legend (`usage/mira-tide-caller.yaml`).
#[cfg(feature = "yaml")]
pub fn write_knowledge(dir: &Path, manifest: Manifest, usage: &[Usage]) -> Result<(), String> {
	if manifest.kind != PackKind::Knowledges {
		return Err(format!("pack `{}` is not a knowledge pack", manifest.id));
	}
	let mut files = Files::new();
	files.insert(MANIFEST_FILE.into(), manifest_text(&manifest)?);
	for table in usage {
		let text = serde_norway::to_string(table).map_err(|error| error.to_string())?;
		files.insert(format!("usage/{}.yaml", slug(&table.legend)), text);
	}
	write_folder(dir, &files)
}
