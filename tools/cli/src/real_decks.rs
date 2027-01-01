//! `selfplay --real-decks`: every valid deck of the packs plays `games` games as the first
//! seat, each against another deck of the packs, `TacticalBot` against `EagerBot`. The packs
//! are read at runtime; nothing is compiled in.
//!
//! Deck `i`'s game `g` (from 0) uses the seed `seed + i * games + g`, so no two games share a
//! seed; a failing game prints its seed, deck and game number, and the same arguments replay
//! it, with `--only` for it alone.

use std::path::PathBuf;

use arbiter_x_kernel::bot::run_jobs;
use arbiter_x_kernel::{Decider, Policy, check_replay, play_checked};
use arbiter_x_kernel_rift::{Riftbound, new_game};
use arbiter_x_kernel_rift_bots::{EagerBot, TacticalBot};

use crate::args::{Done, Stop};
use crate::lists::{duel, load, valid};
use crate::trace;

/// What the run was asked for.
pub(crate) struct RealDecks {
	/// Games of each deck as the first seat.
	pub(crate) games: u64,
	pub(crate) seed: u64,
	pub(crate) threads: usize,
	pub(crate) every: u64,
	/// Decisions between two checks of the rules; 0: none.
	pub(crate) check_every: u32,
	pub(crate) only: Option<u64>,
	pub(crate) packs: PathBuf,
}

/// How a game ended.
enum End {
	Won,
	Capped,
	/// Its decks can't be played.
	Setup(String),
	Failed(String),
}

pub(crate) fn real_decks(asked: &RealDecks) -> Done {
	let &RealDecks {
		games,
		seed: base,
		check_every,
		..
	} = asked;
	let pack = load(&asked.packs)?;
	let pool = pack.pool.clone();
	let decks = valid(&pack);
	let count = decks.len() as u64 * games;
	println!(
		"{} decks, {games} games per deck ({count} games), seed {base}{}",
		decks.len(),
		if check_every > 0 {
			format!(", rules checked every {check_every} decisions and replayed")
		} else {
			String::new()
		}
	);
	let (first, last) = match asked.only {
		Some(index) if index < count => (index, index + 1),
		Some(index) => return Err(Stop::Usage(format!("no game {index} in {count}"))),
		None => (0, count),
	};
	// Game `index`: its deck, which of that deck's games it is, and the other deck.
	let pairing = |index: u64| {
		let (deck, game) = ((index / games) as usize, index % games);
		(deck, game, (deck + 1 + game as usize * 7) % decks.len())
	};
	let play = |index: u64| {
		let (deck, _, other) = pairing(index);
		let seed = base.wrapping_add(index);
		let setup = duel(decks[deck].1.clone(), decks[other].1.clone());
		let policy = Policy::default();
		let mut engine = match new_game(setup.clone(), pool.clone(), seed, policy.clone()) {
			Ok(engine) => engine,
			Err(error) => return End::Setup(error.to_string()),
		};
		let mut deciders: Vec<Box<dyn Decider<Riftbound>>> = vec![
			Box::new(TacticalBot::new(pool.clone())),
			Box::new(EagerBot::new(seed).with_pool(pool.clone())),
		];
		let outcome =
			play_checked(&mut engine, &mut deciders, 20_000, check_every).and_then(|result| {
				if check_every > 0 {
					check_replay(&engine, Riftbound::new(pool.clone()), setup, seed, policy)?;
				}
				Ok(result.winner)
			});
		if trace::on() && !matches!(outcome, Ok(Some(_))) {
			trace::last(&engine);
		}
		match outcome {
			Ok(Some(_)) => End::Won,
			Ok(None) => End::Capped,
			Err(error) => End::Failed(error),
		}
	};
	let results = run_jobs(
		last - first,
		asked.threads,
		asked.every,
		|index| play(first + index),
		|_| false,
	);
	let (mut finished, mut capped, mut errors) = (0, 0, 0);
	for (index, end) in results {
		let index = first + index;
		let (deck, game, other) = pairing(index);
		let (name, other) = (&decks[deck].0.name, &decks[other].0.name);
		let seed = base.wrapping_add(index);
		let place = format!("(seed {seed}, deck {deck}, game {game}, --only {index})");
		match end {
			End::Won => finished += 1,
			End::Capped => {
				capped += 1;
				println!("CAP   {name} vs {other} {place}");
			}
			End::Setup(error) => {
				errors += 1;
				println!("SETUP {name}: {error}");
			}
			End::Failed(error) => {
				errors += 1;
				println!("ERROR {name} vs {other} {place}: {error}");
			}
		}
	}
	println!("finished {finished}, hit the cap {capped}, errors {errors}");
	if errors > 0 { Err(Stop::Said) } else { Ok(()) }
}
