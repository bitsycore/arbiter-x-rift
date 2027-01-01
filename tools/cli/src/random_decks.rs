//! Random legal decks from every implemented card of a card pack, for `selfplay
//! --random-decks`: the long runs then play cards no deck list holds.

use std::collections::BTreeMap;
use std::sync::Arc;

use arbiter_x_kernel::{CardId, GameRng, PlayerId};
use arbiter_x_kernel_rift::CardPool;
use arbiter_x_kernel_rift::cards::{CardDef, CardType, Keyword};
use arbiter_x_kernel_rift::pack::{CardPack, Status};
use arbiter_x_kernel_rift::setup::{DeckList, champion_tag, validate_deck};

/// The implemented cards of a pack, sorted for deck building.
pub struct RandomDecks {
	pub pool: Arc<CardPool>,
	/// Legends with at least one implemented champion unit of their tag, with those champions.
	legends: Vec<(CardDef, Vec<CardId>)>,
	/// Main Deck cards (units, spells, gear; no tokens).
	main: Vec<CardDef>,
	runes: Vec<CardDef>,
	battlefields: Vec<CardDef>,
}

impl RandomDecks {
	/// Sorts the implemented cards of `pack` (one printing per name).
	pub fn new(pack: &CardPack) -> Result<RandomDecks, String> {
		let mut by_name: BTreeMap<String, CardDef> = BTreeMap::new();
		for card in &pack.cards {
			if card.status == Status::Implemented && !card.card.token {
				by_name
					.entry(card.card.name.clone())
					.or_insert_with(|| card.card.clone());
			}
		}
		let cards: Vec<CardDef> = by_name.into_values().collect();
		let of_type = |card_type: CardType| -> Vec<CardDef> {
			cards
				.iter()
				.filter(|card| card.card_type == card_type)
				.cloned()
				.collect()
		};
		let legends: Vec<(CardDef, Vec<CardId>)> = of_type(CardType::Legend)
			.into_iter()
			.filter_map(|legend| {
				let tag = champion_tag(&legend).to_lowercase();
				let champions: Vec<CardId> = cards
					.iter()
					.filter(|card| {
						card.card_type == CardType::Unit
							&& card.champion
							&& !card.signature
							&& card
								.tags
								.iter()
								.any(|written| written.to_lowercase() == tag)
					})
					.map(|card| card.id.clone())
					.collect();
				(!champions.is_empty()).then_some((legend, champions))
			})
			.collect();
		let main: Vec<CardDef> = cards
			.iter()
			.filter(|card| {
				matches!(
					card.card_type,
					CardType::Unit | CardType::Spell | CardType::Gear
				)
			})
			.cloned()
			.collect();
		let decks = RandomDecks {
			pool: pack.pool.clone(),
			legends,
			main,
			runes: of_type(CardType::Rune),
			battlefields: of_type(CardType::Battlefield),
		};
		if decks.legends.is_empty() || decks.battlefields.len() < 3 {
			return Err("the pack has too few implemented legends or battlefields".into());
		}
		Ok(decks)
	}

	/// How many legends can lead a random deck, and the Main Deck cards to pick from.
	pub fn sizes(&self) -> (usize, usize) {
		(self.legends.len(), self.main.len())
	}

	/// A random deck, valid under `validate_deck`: a legend and one of its champions, 39 more
	/// cards of its domains (1 to 3 copies of a name, one of a Unique card, at most 3
	/// Signature cards of its champion), 12 runes of its domains, 3 battlefields. A legend
	/// whose domains hold too few cards is drawn again.
	pub fn deck(&self, rng: &mut GameRng) -> Result<DeckList, String> {
		self.deck_with(rng, None)
	}

	/// A random deck as `deck` gives, holding `must` when it is named: every copy the rules
	/// allow of a Main Deck card, or the legend of that name.
	pub fn deck_with(&self, rng: &mut GameRng, must: Option<&str>) -> Result<DeckList, String> {
		let legends: Vec<&(CardDef, Vec<CardId>)> = self
			.legends
			.iter()
			.filter(|(legend, _)| {
				let Some(name) = must else { return true };
				if self.legends.iter().any(|(other, _)| other.name == name) {
					return legend.name == name;
				}
				let tag = champion_tag(legend).to_lowercase();
				self.main.iter().any(|card| {
					card.name == name
						&& card
							.domains
							.iter()
							.all(|domain| legend.domains.contains(domain))
						&& (!card.signature
							|| card
								.tags
								.iter()
								.any(|written| written.to_lowercase() == tag))
				})
			})
			.collect();
		if legends.is_empty() {
			return Err(format!("no legend can hold `{}`", must.unwrap_or_default()));
		}
		for _ in 0..50 {
			let (legend, champions) = legends[pick(rng, legends.len())];
			if let Some(deck) = self.try_deck(rng, legend, champions, must)
				&& validate_deck(&self.pool, PlayerId(0), &deck).is_ok()
			{
				return Ok(deck);
			}
		}
		Err("no legal random deck after 50 tries".into())
	}

	fn try_deck(
		&self,
		rng: &mut GameRng,
		legend: &CardDef,
		champions: &[CardId],
		must: Option<&str>,
	) -> Option<DeckList> {
		let in_identity = |card: &CardDef| {
			card.domains
				.iter()
				.all(|domain| legend.domains.contains(domain))
		};
		let tag = champion_tag(legend).to_lowercase();
		let champion = champions[pick(rng, champions.len())].clone();
		let champion_name = self.pool.get(&champion)?.name.clone();
		let mut candidates: Vec<&CardDef> = self
			.main
			.iter()
			.filter(|card| {
				in_identity(card)
					&& (!card.signature
						|| card
							.tags
							.iter()
							.any(|written| written.to_lowercase() == tag))
			})
			.collect();
		rng.shuffle(&mut candidates);
		candidates.sort_by_key(|card| Some(card.name.as_str()) != must);
		let mut main_deck = Vec::new();
		let mut signatures = 0;
		for card in candidates {
			if main_deck.len() >= 39 {
				break;
			}
			let mut limit = if card.has_keyword(Keyword::Unique) {
				1
			} else {
				3
			};
			if card.name == champion_name {
				limit -= 1;
			}
			if card.signature {
				limit = limit.min(3 - signatures);
			}
			if limit == 0 {
				continue;
			}
			let copies = if Some(card.name.as_str()) == must {
				limit
			} else {
				(1 + pick(rng, limit)).min(39 - main_deck.len())
			};
			if card.signature {
				signatures += copies;
			}
			main_deck.extend(std::iter::repeat_n(card.id.clone(), copies));
		}
		if main_deck.len() < 39 {
			return None;
		}
		let runes: Vec<&CardDef> = self.runes.iter().filter(|card| in_identity(card)).collect();
		if runes.is_empty() {
			return None;
		}
		let rune_deck = (0..12)
			.map(|_| runes[pick(rng, runes.len())].id.clone())
			.collect();
		let mut battlefields: Vec<&CardDef> = self
			.battlefields
			.iter()
			.filter(|card| in_identity(card))
			.collect();
		rng.shuffle(&mut battlefields);
		Some(DeckList {
			sideboard: Vec::new(),
			extra_legends: Vec::new(),
			legend: legend.id.clone(),
			champion,
			main_deck,
			rune_deck,
			battlefields: battlefields
				.iter()
				.take(3)
				.map(|card| card.id.clone())
				.collect(),
		})
	}
}

fn pick(rng: &mut GameRng, count: usize) -> usize {
	rng.below(count as u32) as usize
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn random_decks_are_legal_and_varied() {
		let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
		let pack = CardPack::load(&root.join("games/riftbound/data/packs")).expect("card pack");
		let decks = RandomDecks::new(&pack).expect("random decks");
		let mut legends = std::collections::BTreeSet::new();
		let mut cards = std::collections::BTreeSet::new();
		for seed in 0..200 {
			let deck = decks
				.deck(&mut GameRng::from_seed(seed))
				.expect("a random deck");
			validate_deck(&decks.pool, PlayerId(0), &deck).expect("legal");
			legends.insert(deck.legend.clone());
			cards.extend(deck.main_deck.iter().cloned());
		}
		assert!(legends.len() > 30, "{} legends", legends.len());
		assert!(cards.len() > 500, "{} cards", cards.len());
	}

	#[test]
	fn a_named_card_is_in_the_deck() {
		let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
		let pack = CardPack::load(&root.join("games/riftbound/data/packs")).expect("card pack");
		let decks = RandomDecks::new(&pack).expect("random decks");
		let named = |id: &CardId| decks.pool.get(id).map(|card| card.name.clone());
		let name_of = |id: &str| pack.pool.get(&CardId::new(id)).unwrap().name.clone();
		let (spell, legend) = (name_of("rb:ogn-250-298"), name_of("rb:sfd-195-221"));
		for seed in 0..20 {
			// A Signature spell: three copies, under a legend of its champion.
			let deck = decks
				.deck_with(&mut GameRng::from_seed(seed), Some(&spell))
				.expect("a deck with the card");
			validate_deck(&decks.pool, PlayerId(0), &deck).expect("legal");
			let copies = deck
				.main_deck
				.iter()
				.filter(|id| named(id).as_deref() == Some(&*spell))
				.count();
			assert_eq!(copies, 3);
			let deck = decks
				.deck_with(&mut GameRng::from_seed(seed), Some(&legend))
				.expect("a deck of the legend");
			assert_eq!(named(&deck.legend).as_deref(), Some(&*legend));
		}
		assert!(
			decks
				.deck_with(&mut GameRng::from_seed(1), Some("No Such Card"))
				.is_err()
		);
	}
}
