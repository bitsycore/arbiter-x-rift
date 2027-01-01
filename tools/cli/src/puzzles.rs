//! `puzzles`: positions with one right play, given to the bots.
//!
//! A puzzle is a scenario file with a `bot:` step (`- bot: P1`): the bot plays that player's
//! decisions until the turn ends, the other players only pass, and the scenario's `expect:`
//! says what a good turn leaves (a winner, a dead unit, a point). A puzzle has no snapshot:
//! what is checked is the outcome, not the road.
//!
//! The bot `solver` is no bot: it tries every line of the turn on copies of the game until one
//! meets the puzzle's `expect:` (it reads the answer, and proves a puzzle can be solved).
//!
//! The command is here; the solver is `puzzles/solver.rs`, a bot's turn `puzzles/turn.rs`.
//!
//! Prints which bot solves which puzzle. A bot is not required to solve them all: the score is
//! the measure, compared from one bot to the next.
//!
//! `--check FILE` fails when a bot no longer solves a puzzle the file lists for it (one
//! `bot puzzle` a line: what the bots solved when it was written), and names what they solve
//! besides; `--write FILE` writes that list. `ax.py verify` checks `tests/puzzles/solved.txt`:
//! a change that makes a bot play a known position worse does not pass unseen.

use std::path::PathBuf;
use std::sync::Arc;

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel_rift::{CardPool, Choice};

use crate::args::{Args, Done, Stop};
use crate::bots::make_bot;

mod solver;
mod turn;

pub(crate) const USAGE: &str = "\
puzzles [DIR] [--bot BOT]... [--why] [--check FILE] [--write FILE]

Which bot solves which puzzle of DIR (games/riftbound/tests/puzzles): a scenario with a `bot:`
step, whose `expect:` says what a good turn leaves. The bot `solver` tries every line of the
turn: it proves that a puzzle can be solved.
  --bot BOT     that bot, or `solver`; again for another (solver, random, eager, tactical,
                skilled, expert)
  --why         what an unsolved puzzle lacked
  --check FILE  fail when a bot no longer solves a puzzle FILE lists for it
  --write FILE  write that list: one `bot puzzle` a line
AX_TRACE=1 prints each answer of the bots and how it was found.";

const SOLVER: &str = "solver";

const BOTS: [&str; 6] = [SOLVER, "random", "eager", "tactical", "skilled", "expert"];

pub(crate) fn puzzles(args: &[String]) -> Done {
	let mut root = PathBuf::from("games/riftbound/tests/puzzles");
	let mut bots: Vec<String> = Vec::new();
	let mut verbose = false;
	let mut check: Option<PathBuf> = None;
	let mut write: Option<PathBuf> = None;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--bot" => bots.push(args.value()?.to_string()),
			"--why" => verbose = true,
			"--check" => check = Some(args.path()?),
			"--write" => write = Some(args.path()?),
			_ => root = args.place()?,
		}
	}
	if bots.is_empty() {
		bots = BOTS.iter().map(ToString::to_string).collect();
	}
	let pool = Arc::new(CardPool::test_pool());
	for name in &bots {
		if name != SOLVER && make_bot(name, &pool, 1).is_none() {
			return Err(Stop::Usage(format!("unknown bot `{name}`")));
		}
	}
	let mut solved = vec![0u32; bots.len()];
	// Every (bot, puzzle) solved, as the list file writes them.
	let mut pairs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
	let mut count = 0u32;
	let mut broken = 0u32;
	for path in arbiter_x_kernel_rift_scenario::discover(&root) {
		let scenario = match arbiter_x_kernel_rift_scenario::load(&path) {
			Ok(scenario) => scenario,
			Err(error) => {
				println!("LOAD  {error}");
				broken += 1;
				continue;
			}
		};
		count += 1;
		let mut marks = String::new();
		let mut whys = Vec::new();
		for (slot, name) in bots.iter().enumerate() {
			let result = arbiter_x_kernel_rift_scenario::run_with(&scenario, &mut |game, step| {
				if name == SOLVER {
					solver::solve(game, step, &scenario.expect)
				} else {
					turn::play_turn(game, step, name, &pool, scenario.seed)
				}
			});
			let passed = result.passed();
			marks.push_str(&format!("{:<10}", if passed { "solved" } else { "-" }));
			if passed {
				solved[slot] += 1;
				pairs.insert(format!("{name} {}", scenario.id));
			} else if verbose {
				whys.push((name, result.failures));
			}
		}
		println!("{marks}{}", scenario.id);
		for (name, failures) in whys {
			for failure in failures {
				println!("          {name}: {failure}");
			}
		}
	}
	println!();
	for (name, solved) in bots.iter().zip(&solved) {
		println!("{name}: {solved} of {count} solved");
	}
	if broken > 0 {
		return Err(format!("{broken} puzzles could not be read").into());
	}
	if let Some(file) = write {
		let text: String = pairs.iter().map(|pair| format!("{pair}\n")).collect();
		std::fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
		println!("wrote {} ({} solved)", file.display(), pairs.len());
	}
	if let Some(file) = check {
		let listed = std::fs::read_to_string(&file)
			.map_err(|error| format!("{}: {error}", file.display()))?;
		let listed: std::collections::BTreeSet<String> = listed
			.lines()
			.map(str::trim)
			.filter(|line| !line.is_empty())
			.map(str::to_string)
			.collect();
		// Only the bots that played are compared.
		let played = |pair: &&String| {
			pair.split(' ')
				.next()
				.is_some_and(|bot| bots.iter().any(|name| name == bot))
		};
		let lost: Vec<&String> = listed.difference(&pairs).filter(played).collect();
		let gained: Vec<&String> = pairs.difference(&listed).collect();
		for pair in &gained {
			println!("solved now, not listed: {pair}");
		}
		for pair in &lost {
			println!("NO LONGER SOLVED: {pair}");
		}
		if !lost.is_empty() {
			println!(
				"{} lost (if it is meant, write the list again: --write {})",
				lost.len(),
				file.display()
			);
			return Err(Stop::Said);
		}
		println!("every listed puzzle is still solved ({})", listed.len());
	}
	Ok(())
}

/// The player a `bot:` step names.
fn seat_of(step: &serde_norway::Value) -> Result<PlayerId, String> {
	step.as_str()
		.or_else(|| step.get("player").and_then(serde_norway::Value::as_str))
		.and_then(PlayerId::parse)
		.ok_or_else(|| "a `bot` step names its player: `- bot: P1`".to_string())
}

/// The other players' answer while a bot plays its turn: they pass.
fn quiet(legal: &[Choice]) -> usize {
	legal
		.iter()
		.position(|choice| matches!(choice, Choice::Pass))
		.unwrap_or(0)
}
