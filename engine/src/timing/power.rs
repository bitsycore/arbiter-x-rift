//! The rune pool and Power: what a player has to pay with, which symbols it matches and
//! the ways to pay them.

use super::*;

/// Energy a player can pay right now: rune pool + ready runes in their base.
pub(crate) fn energy_available(pool: &CardPool, state: &GameState, player: PlayerId) -> u32 {
	let ready_runes = state
		.player(player)
		.base
		.iter()
		.filter(|id| {
			card_type(pool, state, **id) == Some(CardType::Rune) && !state.object(**id).exhausted
		})
		.count() as u32;
	// rules: add.showdown-only.
	let showdown = if state.showdown.is_some() {
		state.player(player).rune_pool.showdown_energy
	} else {
		0
	};
	state.player(player).rune_pool.energy + ready_runes + showdown
}

/// The domain of a rune object (`None` if it is not a rune).
pub(super) fn rune_domain(pool: &CardPool, state: &GameState, id: ObjectId) -> Option<Domain> {
	let card = pool.get(&state.object(id).card)?;
	(card.card_type == CardType::Rune)
		.then(|| card.domains.first().copied())
		.flatten()
}

/// Power already in the rune pool that pays some of these symbols (spent first, greedily): the
/// domains used, how many [A] (any domain) used, and the symbols left for runes.
pub(super) fn pool_power(
	state: &GameState,
	player: PlayerId,
	symbols: &[Power],
	card_domains: &[Domain],
	paying: Paying,
) -> (Vec<Domain>, u32, Vec<Power>) {
	let (used, rest) = pool_domain_power(state, player, symbols, card_domains);
	let any = (usable_any(state, player, paying) as usize).min(rest.len());
	(used, any as u32, rest[any..].to_vec())
}

/// The [A] of the pool that may pay for this.
pub(super) fn usable_any(state: &GameState, player: PlayerId, paying: Paying) -> u32 {
	let pool = &state.player(player).rune_pool;
	pool.any
		+ match paying {
			Paying::Spell => pool.spell_any,
			Paying::Gear | Paying::UnitGearAbility => pool.gear_any,
			Paying::GearPlay | Paying::UnitGear => pool.gear_any + pool.unit_gear_any,
			Paying::Unit => pool.unit_gear_any,
			Paying::UnitAbility | Paying::Other => 0,
		}
}

/// The domain Power of the pool that pays some of these symbols, and the symbols left.
pub(super) fn pool_domain_power(
	state: &GameState,
	player: PlayerId,
	symbols: &[Power],
	card_domains: &[Domain],
) -> (Vec<Domain>, Vec<Power>) {
	let mut available = state.player(player).rune_pool.power.clone();
	let mut used = Vec::new();
	let mut rest = Vec::new();
	for symbol in symbols {
		let domain = available
			.iter()
			.find(|(domain, amount)| **amount > 0 && symbol.accepts(**domain, card_domains))
			.map(|(domain, _)| *domain);
		match domain {
			Some(domain) => {
				*available.get_mut(&domain).expect("present") -= 1;
				used.push(domain);
			}
			None => rest.push(*symbol),
		}
	}
	(used, rest)
}

/// Can each symbol be paid by a distinct one of these domains? (Bipartite matching; a cost has
/// a handful of symbols.)
pub(super) fn symbols_match(
	symbols: &[Power],
	card_domains: &[Domain],
	domains: &[Domain],
) -> bool {
	fn augment(
		symbol: usize,
		symbols: &[Power],
		card_domains: &[Domain],
		domains: &[Domain],
		owner: &mut [Option<usize>],
		seen: &mut [bool],
	) -> bool {
		for (index, domain) in domains.iter().enumerate() {
			if seen[index] || !symbols[symbol].accepts(*domain, card_domains) {
				continue;
			}
			seen[index] = true;
			let free = match owner[index] {
				None => true,
				Some(other) => augment(other, symbols, card_domains, domains, owner, seen),
			};
			if free {
				owner[index] = Some(symbol);
				return true;
			}
		}
		false
	}
	if symbols.len() != domains.len() {
		return false;
	}
	let mut owner = vec![None; domains.len()];
	(0..symbols.len()).all(|symbol| {
		let mut seen = vec![false; domains.len()];
		augment(
			symbol,
			symbols,
			card_domains,
			domains,
			&mut owner,
			&mut seen,
		)
	})
}

/// Runes in `player`'s base, by domain.
pub(super) fn runes_by_domain(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
) -> BTreeMap<Domain, u32> {
	let mut counts = BTreeMap::new();
	for &rune in &state.player(player).base {
		if let Some(domain) = rune_domain(pool, state, rune) {
			*counts.entry(domain).or_default() += 1;
		}
	}
	counts
}

/// Every distinct way to pay these Power symbols with runes: the domains of the runes to recycle
/// (sorted), after Power already in the pool. Empty = the cost can't be paid; `[[]]` = no rune
/// needed. Which rune of a domain doesn't matter: exhausted ones go first (a rune can be
/// exhausted for Energy and still be recycled), see `runes_to_recycle`.
pub(crate) fn power_options(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	symbols: &[Power],
	card_domains: &[Domain],
) -> Vec<Vec<Domain>> {
	power_options_for(pool, state, player, symbols, card_domains, Paying::Other)
}

/// `power_options` for a cost that pays for `paying`.
pub(crate) fn power_options_for(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	symbols: &[Power],
	card_domains: &[Domain],
	paying: Paying,
) -> Vec<Vec<Domain>> {
	arbiter_x_kernel::prof!("power_options");
	let (_, _, rest) = pool_power(state, player, symbols, card_domains, paying);
	if rest.is_empty() {
		return vec![Vec::new()];
	}
	let counts: Vec<(Domain, u32)> = runes_by_domain(pool, state, player).into_iter().collect();
	// Multisets of `rest.len()` domains within the rune counts.
	fn multisets(
		counts: &[(Domain, u32)],
		size: usize,
		current: &mut Vec<Domain>,
		out: &mut Vec<Vec<Domain>>,
	) {
		if current.len() == size {
			out.push(current.clone());
			return;
		}
		let Some(((domain, count), others)) = counts.split_first() else {
			return;
		};
		let room = size - current.len();
		for take in (0..=(*count as usize).min(room)).rev() {
			current.extend(std::iter::repeat_n(*domain, take));
			multisets(others, size, current, out);
			current.truncate(current.len() - take);
		}
	}
	let mut all = Vec::new();
	multisets(&counts, rest.len(), &mut Vec::new(), &mut all);
	all.into_iter()
		.filter(|domains| symbols_match(&rest, card_domains, domains))
		.collect()
}

/// The runes to recycle for these domains: exhausted ones first, then ready ones, in base order.
pub(super) fn runes_to_recycle(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	domains: &[Domain],
) -> Vec<(ObjectId, Domain)> {
	let mut wanted: BTreeMap<Domain, usize> = BTreeMap::new();
	for domain in domains {
		*wanted.entry(*domain).or_default() += 1;
	}
	let mut chosen = Vec::new();
	for exhausted in [true, false] {
		for &rune in &state.player(player).base {
			if state.object(rune).exhausted != exhausted {
				continue;
			}
			if let Some(domain) = rune_domain(pool, state, rune)
				&& let Some(left) = wanted.get_mut(&domain).filter(|left| **left > 0)
			{
				*left -= 1;
				chosen.push((rune, domain));
			}
		}
	}
	chosen
}

/// Can `player` pay this cost now?
/// The domains of a card on the board (for [C] symbols).
pub(super) fn card_domains(pool: &CardPool, state: &GameState, id: ObjectId) -> Vec<Domain> {
	pool.get(&state.object(id).card)
		.map(|card| card.domains.clone())
		.unwrap_or_default()
}
