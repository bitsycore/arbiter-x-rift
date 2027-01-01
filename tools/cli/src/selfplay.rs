//! `selfplay`: many games between bots, to find what breaks the rules.

use std::path::PathBuf;
use std::sync::Arc;

use arbiter_x_kernel::{Decider, Policy, RandomBot};
use arbiter_x_kernel_rift::{CardPool, GameSetup, Riftbound, TestOverrides, mixed_test_deck};
use arbiter_x_kernel_rift_bots::{EagerBot, TacticalBot};

use crate::args::{Args, Done, Stop, cores};
use crate::lists::{PACKS, duel};
use crate::random_decks::RandomDecks;
use crate::real_decks::RealDecks;
use crate::trace;

pub(crate) const USAGE: &str = "\
selfplay [GAMES] [SEED] [--random-decks | --real-decks] [--pack PATH] [--check]
         [--check-every N] [--threads N] [--every N] [--only INDEX]

Random bots on the test cards, GAMES games (100): game i uses the seed SEED + i (1), so the
results do not depend on the threads. The first error ends the run.
  --random-decks   on random legal decks of every implemented card of the packs: tactical
                   against eager (even games), random bots (odd games). Plays on after an error
  --real-decks     every valid deck list of the packs, GAMES games each (2) as the first
                   seat against the others, tactical against eager, from the seed SEED (0)
  --pack PATH      the packs (games/riftbound/data/packs)
  --check          check the rules' invariants after every decision, then replay the game's
                   journal from its setup: it must reach the same state
  --check-every N  the same, the invariants after every N decisions
  --threads N      games at once (every core)
  --every N        say the progress every N games (1000)
  --only INDEX     that game alone, as it is in the full run: a failing game prints its index
AX_TRACE=1 prints the last events and answers of a game that failed or hit the cap of
decisions (counted, not an error).";

/// A game that takes longer is named, with its index.
const SLOW_GAME: std::time::Duration = std::time::Duration::from_secs(5);

pub(crate) fn selfplay(args: &[String]) -> Done {
	let mut numbers = Vec::new();
	let mut threads = cores();
	let mut every: u64 = 1000;
	let mut check_every: u32 = 0;
	let mut only: Option<u64> = None;
	let mut random_decks = false;
	let mut real_decks = false;
	let mut pack_path = PathBuf::from(PACKS);
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--random-decks" => random_decks = true,
			"--real-decks" => real_decks = true,
			"--pack" => pack_path = args.path()?,
			"--check" => check_every = check_every.max(1),
			"--check-every" => check_every = args.number::<u32>()?.max(1),
			"--threads" => threads = args.number()?,
			"--only" => only = Some(args.number()?),
			"--every" => every = args.number()?,
			_ => numbers.push(args.word::<u64>()?),
		}
	}
	if real_decks {
		return crate::real_decks::real_decks(&RealDecks {
			games: numbers.first().copied().unwrap_or(2),
			seed: numbers.get(1).copied().unwrap_or(0),
			threads,
			every,
			check_every,
			only,
			packs: pack_path,
		});
	}
	let games = numbers.first().copied().unwrap_or(100);
	// `--only N`: game N alone (its seed and bots as in the full run), to replay a failure.
	let (first, games) = match only {
		Some(index) => (index, index + 1),
		None => (0, games),
	};
	let count = games - first;
	let seed = numbers.get(1).copied().unwrap_or(1);
	let threads = threads.clamp(1, (games - first).max(1) as usize);
	let every = every.max(1);
	let games_kind = if random_decks {
		let decks = RandomDecks::new(&crate::lists::load(&pack_path)?)?;
		let (legends, cards) = decks.sizes();
		println!(
			"random decks: {legends} legends, {cards} Main Deck cards (implemented, {})",
			pack_path.display()
		);
		Games::Decks(decks)
	} else {
		Games::Fuzz(Arc::new(CardPool::test_pool()))
	};
	let started = std::time::Instant::now();
	println!(
		"{count} games from seed {seed} on {threads} threads{}",
		if check_every > 0 {
			format!(", rules checked every {check_every} decisions and replayed")
		} else {
			String::new()
		}
	);
	// The fuzz stops at the first error; random decks play on and report every failing game.
	let results = arbiter_x_kernel::bot::run_jobs(
		count,
		threads,
		every,
		|index| {
			let began = std::time::Instant::now();
			let result = play_one(&games_kind, seed, first + index, check_every);
			// A game far slower than the others is worth a look: name it.
			if began.elapsed() > SLOW_GAME {
				println!(
					"SLOW game {} ({:.0?}, replay: --only {})",
					first + index,
					began.elapsed(),
					first + index
				);
			}
			result
		},
		|result| result.is_err() && !random_decks,
	);
	let mut wins = [0u64; 2];
	let mut capped = 0u64;
	// The failed games: (index, message), the lowest index first.
	let mut failures: Vec<(u64, String)> = Vec::new();
	for (index, result) in results {
		match result {
			Ok(Some(winner)) => wins[winner] += 1,
			Ok(None) => capped += 1,
			Err(error) => failures.push((first + index, error)),
		}
	}
	if !failures.is_empty() {
		for (game_index, error) in failures.iter().take(50) {
			println!(
				"ERROR game {game_index} (seed {}, replay: selfplay 1 {seed}{} --only {game_index}): {error}",
				seed.wrapping_add(*game_index),
				if random_decks { " --random-decks" } else { "" }
			);
		}
		println!(
			"{} games failed{}",
			failures.len(),
			if failures.len() > 50 {
				" (the first 50 shown)"
			} else {
				""
			}
		);
		return Err(Stop::Said);
	}
	println!(
		"{count} games in {:?}: P1 won {}, P2 won {}, {} without a winner, 0 errors",
		started.elapsed(),
		wins[0],
		wins[1],
		capped
	);
	Ok(())
}

/// What `selfplay` plays.
enum Games {
	/// Random bots on the fuzz deck of the test cards.
	Fuzz(Arc<CardPool>),
	/// Bots on random legal decks of a card pack.
	Decks(RandomDecks),
}

/// One game of `selfplay`: the winner's seat index, if any. With `check_every` above 0, the
/// invariants are checked that often and the journal is replayed at the end.
fn play_one(
	games: &Games,
	seed: u64,
	game_index: u64,
	check_every: u32,
) -> Result<Option<usize>, String> {
	let game_seed = seed.wrapping_add(game_index);
	let (pool, setup, mut deciders, cap): (_, _, Vec<Box<dyn Decider<Riftbound>>>, _) = match games
	{
		Games::Fuzz(pool) => (
			pool.clone(),
			GameSetup {
				overrides: TestOverrides {
					skip_deck_validation: true,
					..Default::default()
				},
				..duel(mixed_test_deck(), mixed_test_deck())
			},
			vec![
				Box::new(RandomBot::new(seed ^ (game_index * 2 + 1))),
				Box::new(RandomBot::new(seed ^ (game_index * 2 + 2))),
			],
			100_000,
		),
		Games::Decks(decks) => {
			let mut rng = arbiter_x_kernel::GameRng::from_seed(game_seed ^ 0xDEC4_5EED);
			let ours = decks.deck(&mut rng)?;
			let theirs = decks.deck(&mut rng)?;
			let pool = decks.pool.clone();
			(
				pool.clone(),
				duel(ours, theirs),
				// Even games: the bots that play to win; odd games: random bots, which try
				// what the others never would.
				if game_index.is_multiple_of(2) {
					vec![
						Box::new(TacticalBot::new(pool.clone())),
						Box::new(EagerBot::new(game_seed).with_pool(pool.clone())),
					]
				} else {
					vec![
						Box::new(RandomBot::new(game_seed ^ 1)),
						Box::new(RandomBot::new(game_seed ^ 2)),
					]
				},
				if game_index.is_multiple_of(2) {
					20_000
				} else {
					100_000
				},
			)
		}
	};
	let legends = |setup: &GameSetup| {
		setup
			.decks
			.iter()
			.map(|deck| deck.legend.0.clone())
			.collect::<Vec<_>>()
			.join(" vs ")
	};
	let mut game = arbiter_x_kernel_rift::new_game(
		setup.clone(),
		pool.clone(),
		game_seed,
		Policy::competitive(),
	)
	.map_err(|error| error.to_string())?;
	let result = arbiter_x_kernel::play_checked(&mut game, &mut deciders, cap, check_every)
		.inspect_err(|_| {
			if trace::on() {
				trace::last(&game);
			}
		})
		.map_err(|error| match games {
			Games::Fuzz(_) => error,
			Games::Decks(_) => format!(
				"{} (turn {}): {error}",
				legends(&setup),
				game.state().turn.number
			),
		})?;
	if result.winner.is_none() && trace::on() {
		trace::last(&game);
	}
	if check_every > 0 {
		arbiter_x_kernel::check_replay(
			&game,
			Riftbound::new(pool.clone()),
			setup,
			game_seed,
			Policy::competitive(),
		)?;
	}
	Ok(result.winner.map(arbiter_x_kernel::PlayerId::index))
}
