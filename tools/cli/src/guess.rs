//! `guess`: how well a player guesses what another holds. Along each game the first player's
//! imagined game (`view::imagine`) is compared with the real one, card by card of the other
//! player's hand, for each source of knowledge. Local numbers only.

use std::path::PathBuf;

use arbiter_x_kernel::{CardId, Decider, PlayerId, Policy, Viewer, play_watched};
use arbiter_x_kernel_rift::pack::{PackKind, PackShelf};
use arbiter_x_kernel_rift::state::GameState;
use arbiter_x_kernel_rift::{CardPool, Riftbound, view};

use crate::args::{Args, Done};
use crate::lists::{PACKS, duel, lists, of_level};

pub(crate) const USAGE: &str = "\
guess [--seed N] [--level N] [--pack PATH]

How well a player guesses the other's hand, along games of tactical bots on every pair of a
level's decks, by what it knows: the usage tables of a knowledge pack, the known lists alone,
both, the legend's colors alone; then with the other's own list unknown, usage counted over
the other lists, the other lists alone, and the other lists with the pack's tables. Local
numbers only.
  --seed N     the seed of the games (1)
  --level N    the level of the deck lists (1: the starters)
  --pack PATH  the packs (games/riftbound/data/packs)";

/// The cards `viewer` does not see in the other player's hand.
fn hidden_hand(state: &GameState, viewer: PlayerId) -> Vec<arbiter_x_kernel::ObjectId> {
	state
		.players
		.iter()
		.filter(|player| player.id != viewer)
		.flat_map(|player| player.hand.iter().copied())
		.filter(|id| !view::can_see(Viewer::Player(viewer), state.object(*id)))
		.collect()
}

pub(crate) fn guess(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut seed = 1u64;
	let mut level = 1u8;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--seed" => seed = args.number()?,
			"--level" => level = args.number()?,
			_ => return Err(args.unknown()),
		}
	}
	let pools = PackShelf::read(&pack_dir).and_then(|shelf| {
		let full = shelf.assemble(|_| true)?;
		let lists = shelf.assemble(|manifest| manifest.kind != PackKind::Knowledges)?;
		let colors = shelf.assemble(|manifest| {
			!matches!(manifest.kind, PackKind::Knowledges | PackKind::Decks)
		})?;
		// The knowledge pack's tables alone (a list is read before them).
		let usage = shelf.assemble(|manifest| manifest.kind != PackKind::Decks)?;
		Ok((full, lists.pool, colors.pool, usage.pool))
	});
	let (pack, known, colors, usage) = pools.map_err(|error| format!("packs: {error}"))?;
	let pool = pack.pool.clone();
	let all: Vec<_> = lists(&pack).into_iter().map(|(_, deck)| deck).collect();
	let decks = of_level(&pack, level);
	let sources: [(&str, &CardPool); 4] = [
		("usage", &usage),
		("lists", &known),
		("lists and usage", &pack.pool),
		("colors", &colors),
	];
	// By source: hand cards guessed right, and hand cards guessed. The last three: without
	// the other player's own list.
	let mut right = [0u64; 7];
	let mut asked = 0u64;
	let mut games = 0u32;
	for (first, (_, one)) in decks.iter().enumerate() {
		for (second, (_, other)) in decks.iter().enumerate() {
			if first == second {
				continue;
			}
			let setup = duel(one.clone(), other.clone());
			seed = seed.wrapping_add(1);
			let Ok(mut game) =
				arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, Policy::solo())
			else {
				continue;
			};
			games += 1;
			// What is known when `other` was never seen: every other list.
			let mut unseen_lists = CardPool::clone(&colors);
			let mut by_legend: std::collections::BTreeMap<&CardId, Vec<_>> = Default::default();
			for deck in all.iter().filter(|deck| *deck != other) {
				unseen_lists.add_list(deck);
				by_legend.entry(&deck.legend).or_default().push(deck);
			}
			let mut unseen_usage = CardPool::clone(&colors);
			for (legend, lists) in by_legend {
				unseen_usage.add_usage(
					legend.clone(),
					arbiter_x_kernel_rift::pack::known_usage(&lists),
				);
			}
			// The same lists, with the pack's tables behind them.
			let mut unseen_both = unseen_lists.clone();
			for deck in &all {
				if let Some(table) = usage.known_usage(&deck.legend) {
					unseen_both.add_usage(deck.legend.clone(), table.clone());
				}
			}
			let held_out: [&CardPool; 3] = [&unseen_usage, &unseen_lists, &unseen_both];
			let mut bots: Vec<Box<dyn Decider<Riftbound>>> = vec![
				Box::new(arbiter_x_kernel_rift_bots::TacticalBot::new(pool.clone())),
				Box::new(arbiter_x_kernel_rift_bots::TacticalBot::new(pool.clone())),
			];
			let mut watch = |now: &arbiter_x_kernel::Asked<Riftbound>| {
				let viewer = PlayerId(0);
				let step = u64::from(now.decisions);
				if step % 8 != 0 || now.player != viewer {
					return;
				}
				let state = now.engine.state();
				let hand = hidden_hand(state, viewer);
				let real: Vec<&CardId> = hand.iter().map(|id| &state.object(*id).card).collect();
				asked += real.len() as u64;
				let every = sources.iter().map(|(_, source)| *source).chain(held_out);
				for (index, source) in every.enumerate() {
					let imagined = view::imagine(state, source, viewer, seed ^ step);
					let mut left = real.clone();
					for id in &hand {
						let card = &imagined.object(*id).card;
						if let Some(place) = left.iter().position(|held| *held == card) {
							left.swap_remove(place);
							right[index] += 1;
						}
					}
				}
			};
			// A game that breaks is left where it broke: what was guessed until then counts.
			let _ = play_watched(&mut game, &mut bots, 3_000, 0, &mut watch);
		}
	}
	println!("{games} games, {asked} hidden hand cards guessed (local numbers only)");
	let names = sources.iter().map(|(name, _)| *name).chain([
		"our usage, unseen",
		"lists, list unseen",
		"both, list unseen",
	]);
	for (name, right) in names.zip(right) {
		println!(
			"{name:>18}: {:.1}% of the cards really in the hand",
			right as f64 * 100.0 / asked.max(1) as f64
		);
	}
	Ok(())
}
