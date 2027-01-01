//! `judge`: how good a bot's moves are, as a chess engine marks a game. Before each of its
//! answers, a search far larger than any bot's scores every legal answer by where the turn
//! can end after it: what the bot's answer loses against the best one is its mark. The judge
//! shares the bots' evaluation: it tells a move that throws something away within the turn,
//! not a plan that is wrong for later turns.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use arbiter_x_kernel::search::{self, Budget};
use arbiter_x_kernel::{PlayerId, Policy, play_watched};
use arbiter_x_kernel_rift::{CardPool, DeckList};
use arbiter_x_kernel_rift_bots::search::{RiftEvaluator, RiftPrior};

use crate::args::{Args, Done, Stop, cores};
use crate::bots::make_bot;
use crate::lists::{PACKS, duel, load, of_level};

pub(crate) const USAGE: &str = "\
judge [--bot BOT] [--against BOT] [--games N] [--seed N] [--nodes N] [--level N] [--worst N]
      [--pack PATH]

Marks each answer of a bot by what it loses against the best one a far larger search finds: an
inaccuracy (100, about a unit), a mistake (350, a battlefield), a blunder (1000, a point), a
missed win. Local numbers only.
  --bot BOT      the bot judged, in the first seat (expert)
  --against BOT  the other (tactical)
  --games N      the games, on the level's decks (60)
  --seed N       the first game's seed (1)
  --nodes N      what the judge searches for one answer, on the real state (30000)
  --level N      the level of the deck lists (1: the starters)
  --worst N      how many of the worst answers are listed (12)
  --pack PATH    the packs (games/riftbound/data/packs)";

const INACCURACY: i32 = 100;
const MISTAKE: i32 = 350;
const BLUNDER: i32 = 1_000;

/// One judged answer.
struct Mark {
	seed: u64,
	turn: u32,
	/// What was asked (`main_action`, `priority`, `choose_target`…).
	asked: String,
	/// The kind of the answer (`play`, `start_move`, `pass`…).
	kind: String,
	answer: String,
	best: String,
	loss: i32,
	missed_win: bool,
}

#[derive(Default)]
struct Game {
	marks: Vec<Mark>,
	/// Answers the judge could not score (no line from them ended within its budget).
	unjudged: u32,
	error: Option<String>,
}

fn kind_of(value: Option<serde_json::Value>, key: &str) -> String {
	value
		.and_then(|value| {
			value
				.get(key)
				.and_then(|kind| kind.as_str().map(str::to_string))
		})
		.unwrap_or_default()
}

fn play_one(
	pool: &Arc<CardPool>,
	decks: [&DeckList; 2],
	bots: [&str; 2],
	seed: u64,
	budget: Budget,
) -> Game {
	let mut out = Game::default();
	let setup = duel(decks[0].clone(), decks[1].clone());
	let mut game = match arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, Policy::solo())
	{
		Ok(game) => game,
		Err(error) => {
			out.error = Some(format!("setup: {error}"));
			return out;
		}
	};
	let mut deciders = Vec::new();
	for (seat, name) in bots.iter().enumerate() {
		match make_bot(name, pool, seed.wrapping_mul(2) + seat as u64) {
			Some(bot) => deciders.push(bot),
			None => {
				out.error = Some(format!("unknown bot `{name}`"));
				return out;
			}
		}
	}
	let evaluator = RiftEvaluator::new(pool.clone());
	let prior = RiftPrior::new(pool.clone());
	let mut watch = |asked: &arbiter_x_kernel::Asked<arbiter_x_kernel_rift::Riftbound>| {
		if asked.player != PlayerId(0) || asked.legal.len() < 2 {
			return;
		}
		let sim = asked.engine.sim();
		match search::judge(&sim, &evaluator, &prior, budget, asked.picked) {
			Some(judged) => out.marks.push(Mark {
				seed,
				turn: asked.engine.state().turn.number,
				asked: kind_of(serde_json::to_value(asked.decision).ok(), "kind"),
				kind: kind_of(serde_json::to_value(asked.choice()).ok(), "choice"),
				answer: serde_json::to_string(asked.choice()).unwrap_or_default(),
				best: serde_json::to_string(&asked.legal[judged.best]).unwrap_or_default(),
				loss: judged.loss.min(10 * BLUNDER),
				missed_win: judged.missed_win,
			}),
			None => out.unjudged += 1,
		}
	};
	if let Err(error) = play_watched(&mut game, &mut deciders, 3_000, 0, &mut watch) {
		out.error = Some(error);
	}
	out
}

pub(crate) fn judge(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut bots = ["expert".to_string(), "tactical".to_string()];
	let (mut games, mut seed, mut nodes, mut level, mut worst) = (60u64, 1u64, 30_000u32, 1u8, 12);
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--bot" => bots[0] = args.value()?.to_string(),
			"--against" => bots[1] = args.value()?.to_string(),
			"--games" => games = args.number()?,
			"--seed" => seed = args.number()?,
			"--nodes" => nodes = args.number()?,
			"--level" => level = args.number()?,
			"--worst" => worst = args.number()?,
			_ => return Err(args.unknown()),
		}
	}
	let pack = load(&pack_dir)?;
	let pool = pack.pool.clone();
	let decks = of_level(&pack, level);
	if decks.len() < 2 {
		return Err(Stop::Usage(format!(
			"fewer than two decks of level {level}"
		)));
	}
	let budget = Budget {
		nodes,
		time: None,
		widest: 12,
		deepest: 60,
	};
	// Game `index`: a deck each, every pairing in turn.
	let pairing = |index: u64| {
		let count = decks.len() as u64;
		let first = index % count;
		let second = (first + 1 + (index / count) % (count - 1)) % count;
		(first as usize, second as usize)
	};
	let results = arbiter_x_kernel::bot::run_jobs(
		games,
		cores(),
		(games / 10).max(1),
		|index| {
			let (first, second) = pairing(index);
			play_one(
				&pool,
				[&decks[first].1, &decks[second].1],
				[bots[0].as_str(), bots[1].as_str()],
				seed.wrapping_add(index),
				budget,
			)
		},
		|_| false,
	);
	let mut marks: Vec<&Mark> = Vec::new();
	let (mut unjudged, mut errors) = (0u32, 0u32);
	for (_, game) in &results {
		marks.extend(&game.marks);
		unjudged += game.unjudged;
		if let Some(error) = &game.error {
			errors += 1;
			eprintln!("error: {error}");
		}
	}
	let total = marks.len().max(1) as f64;
	let share = |count: usize| count as f64 * 100.0 / total;
	let at_least = |least: i32| marks.iter().filter(|mark| mark.loss >= least).count();
	let lost: i64 = marks.iter().map(|mark| i64::from(mark.loss)).sum();
	println!(
		"\n{} against {}: {games} games, {} answers judged with {nodes} nodes ({unjudged} not judged, {errors} errors). Local numbers only.",
		bots[0],
		bots[1],
		marks.len()
	);
	let between = |least: i32, below: i32| {
		marks
			.iter()
			.filter(|mark| mark.loss >= least && mark.loss < below)
			.count()
	};
	println!(
		"  best {:.1}% · small loss {:.1}% · inaccuracies ({INACCURACY} to {MISTAKE}) {:.1}% · mistakes ({MISTAKE} to {BLUNDER}) {:.1}% · blunders ({BLUNDER} and more) {:.1}% · missed wins {}",
		share(between(i32::MIN, 1)),
		share(between(1, INACCURACY)),
		share(between(INACCURACY, MISTAKE)),
		share(between(MISTAKE, BLUNDER)),
		share(at_least(BLUNDER)),
		marks.iter().filter(|mark| mark.missed_win).count(),
	);
	println!(
		"  lost a game: {:.0} (a point is 1000) · mistakes and blunders a game: {:.2}",
		lost as f64 / games.max(1) as f64,
		at_least(MISTAKE) as f64 / games.max(1) as f64,
	);
	// Where the mistakes are: by what was asked and what was answered.
	let mut places: BTreeMap<(String, String), (u32, i64)> = BTreeMap::new();
	for mark in marks.iter().filter(|mark| mark.loss >= MISTAKE) {
		let place = places
			.entry((mark.asked.clone(), mark.kind.clone()))
			.or_default();
		place.0 += 1;
		place.1 += i64::from(mark.loss);
	}
	let mut places: Vec<_> = places.into_iter().collect();
	places.sort_by_key(|(_, (_, lost))| std::cmp::Reverse(*lost));
	println!("  mistakes by question and answer:");
	for ((asked, kind), (count, lost)) in places.iter().take(12) {
		println!("    {asked} -> {kind}: {count} ({lost} lost)");
	}
	marks.sort_by_key(|mark| std::cmp::Reverse((mark.missed_win, mark.loss)));
	println!(
		"  worst answers (replay: explain --bot {} --seed N --decks FIRST,SECOND):",
		bots[0]
	);
	for mark in marks.iter().take(worst) {
		let (first, second) = pairing(mark.seed.wrapping_sub(seed));
		println!(
			"    seed {} turn {} {}: lost {}{} · answered {} · best {} · {} vs {}",
			mark.seed,
			mark.turn,
			mark.asked,
			mark.loss,
			if mark.missed_win { " (missed win)" } else { "" },
			mark.answer,
			mark.best,
			decks[first].0.name,
			decks[second].0.name,
		);
	}
	if errors > 0 { Err(Stop::Said) } else { Ok(()) }
}
