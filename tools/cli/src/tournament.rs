//! `tournament`: a long local tournament to tune the bots. Each game records its winner,
//! length, points and what each bot chose (plays, moves, abilities, and turns ended while a
//! play or a move was still open). The results stay local: never publish win rates from bot
//! games.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel::{Decider, PairScore, Pending, PlayerId, Policy, play_watched};
use arbiter_x_kernel_rift::{
	CardPool, Choice, Decision, DeckList, GameSetup, Riftbound, TestOverrides,
};

use crate::args::{Args, Done, Stop, cores};
use crate::bots::make_bot;
use crate::lists::{PACKS, duel, load, valid};

pub(crate) const USAGE: &str = "\
tournament [--only PARTS] [--pair BOT,BOT] [--fuzz N] [--decks N] [--bots N] [--seed N]
           [--level N] [--deck NAME] [--all-decks] [--threads N] [--pack PATH] [--out DIR]

A long tournament in three parts, to tune the bots. Writes games.csv and report.md. The results
stay local: win rates from bot games are never published.
  fuzz   every pair of random, eager and tactical on the test cards' deck, seats swapped
  decks  every deck of the packs against every other, both seats, both played by tactical
  bots   two bots on every pair of decks, seats swapped
  --only PARTS     some parts only, as in fuzz,bots
  --pair BOT,BOT   the two bots of `bots` (tactical,eager)
  --fuzz N         games for each pair in `fuzz` (2000)
  --decks N        games for each pair in `decks` (4)
  --bots N         pairs of games for each pair of decks in `bots` (1)
  --seed N         the first game's seed (from the clock)
  --level N        the deck lists of one level (1: the starters)
  --deck NAME      the games of the decks whose name holds NAME, and only their cards listed
  --all-decks      decks with cards not fully implemented too: they skew the results
  --threads N      games at once (every core)
  --pack PATH      the packs (games/riftbound/data/packs)
  --out DIR        the folder written (target/runs/tournament)";

const BOTS: [&str; 3] = ["random", "eager", "tactical"];
const FUZZ_DECK: &str = "fuzz";
const MAX_DECISIONS: u32 = 20_000;

/// What one bot did in one game.
#[derive(Default, Clone, Copy)]
struct Habits {
	/// Its own turn actions (`Decision::MainAction`).
	main_actions: u32,
	plays: u32,
	moves: u32,
	activations: u32,
	hides: u32,
	/// Turns ended while a card could still be played.
	ended_with_play: u32,
	/// Turns ended while a unit could still move.
	ended_with_move: u32,
	/// Priority passed (outside its turn action) while a card could be played.
	passed_with_play: u32,
}

impl Habits {
	fn add(&mut self, other: &Habits) {
		self.main_actions += other.main_actions;
		self.plays += other.plays;
		self.moves += other.moves;
		self.activations += other.activations;
		self.hides += other.hides;
		self.ended_with_play += other.ended_with_play;
		self.ended_with_move += other.ended_with_move;
		self.passed_with_play += other.passed_with_play;
	}
}

/// One game to play.
struct Job {
	part: &'static str,
	decks: [usize; 2],
	bots: [&'static str; 2],
	seed: u64,
}

/// One game played.
struct Record {
	part: &'static str,
	decks: [usize; 2],
	bots: [&'static str; 2],
	seed: u64,
	winner: Option<usize>,
	capped: bool,
	error: Option<String>,
	turns: u32,
	points: [u32; 2],
	decisions: u32,
	habits: [Habits; 2],
	/// Cards each player could still play as it ended its turn.
	left: [Vec<String>; 2],
	/// The cards whose abilities each player used.
	used: [Vec<String>; 2],
}

/// The decks: index 0 is the fuzz deck (test cards), the rest come from the pack.
struct Field {
	names: Vec<String>,
	lists: Vec<DeckList>,
	test_pool: Arc<CardPool>,
	pack_pool: Arc<CardPool>,
}

pub(crate) fn tournament(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut out = PathBuf::from("target/runs/tournament");
	let mut threads = cores();
	let mut fuzz_games: u64 = 2000;
	let mut deck_games: u64 = 4;
	let mut bot_games: u64 = 1;
	let mut seed: Option<u64> = None;
	let mut parts = vec!["fuzz", "decks", "bots"];
	let mut pair: [&'static str; 2] = ["tactical", "eager"];
	let mut all_decks = false;
	let mut level: Option<u8> = None;
	let mut focus: Option<String> = None;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--out" => out = args.path()?,
			"--threads" => threads = args.number()?,
			"--fuzz" => fuzz_games = args.number()?,
			"--decks" => deck_games = args.number()?,
			"--bots" => bot_games = args.number()?,
			"--seed" => seed = Some(args.number()?),
			"--all-decks" => all_decks = true,
			"--level" => level = Some(args.number()?),
			"--deck" => focus = Some(args.value()?.to_string()),
			"--pair" => {
				let names: Vec<&'static str> = args
					.value()?
					.split(',')
					.map(|name| &*Box::leak(name.to_string().into_boxed_str()))
					.collect();
				let [first, second] = names[..] else {
					return Err(Stop::Usage("--pair takes two bots: BOT,BOT".into()));
				};
				pair = [first, second];
			}
			"--only" => {
				let wanted = args.value()?;
				parts.retain(|part| wanted.split(',').any(|name| name == *part));
			}
			_ => return Err(args.unknown()),
		}
	}
	let seed = seed.unwrap_or_else(|| {
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(1, |time| time.as_secs() % 1_000_000_007)
	});
	let field = load_field(&pack_dir, all_decks, level)?;
	let mut jobs = make_jobs(
		&field,
		&parts,
		seed,
		[fuzz_games, deck_games, bot_games],
		pair,
	);
	// One deck: only its games, and only its cards in the lists.
	let focused = |deck: usize| {
		focus
			.as_deref()
			.is_none_or(|name| field.names[deck].contains(name))
	};
	jobs.retain(|job| job.decks.iter().any(|deck| focused(*deck)));
	println!(
		"tournament seed {seed}: {} games ({} decks, parts {}) on {threads} threads",
		jobs.len(),
		field.names.len() - 1,
		parts.join(", ")
	);
	let started = std::time::Instant::now();
	let mut records = run(&field, &jobs, threads);
	for record in &mut records {
		for seat in 0..2 {
			if !focused(record.decks[seat]) {
				record.left[seat].clear();
				record.used[seat].clear();
			}
		}
	}
	println!(
		"{} games in {:.0} s",
		records.len(),
		started.elapsed().as_secs_f64()
	);
	std::fs::create_dir_all(&out)
		.and_then(|()| std::fs::write(out.join("games.csv"), csv(&field, &records)))
		.and_then(|()| std::fs::write(out.join("report.md"), report(&field, &records, seed)))
		.map_err(|error| format!("cannot write {}: {error}", out.display()))?;
	let errors = records
		.iter()
		.filter(|record| record.error.is_some())
		.count();
	println!(
		"wrote {} and {} ({errors} errors)",
		out.join("report.md").display(),
		out.join("games.csv").display()
	);
	if errors > 0 { Err(Stop::Said) } else { Ok(()) }
}

fn load_field(pack_dir: &Path, all_decks: bool, level: Option<u8>) -> Result<Field, String> {
	let pack = load(pack_dir)?;
	let complete: std::collections::HashSet<&arbiter_x_kernel::CardId> = pack
		.cards
		.iter()
		.filter(|card| card.status == arbiter_x_kernel_rift::pack::Status::Implemented)
		.map(|card| &card.card.id)
		.collect();
	let pack_pool = pack.pool.clone();
	let mut names = vec![FUZZ_DECK.to_string()];
	let mut lists = vec![arbiter_x_kernel_rift::mixed_test_deck()];
	for (entry, deck) in valid(&pack) {
		let complete_deck = [&deck.legend, &deck.champion]
			.into_iter()
			.chain(&deck.main_deck)
			.chain(&deck.rune_deck)
			.chain(&deck.battlefields)
			.all(|card| complete.contains(card));
		if !all_decks && !complete_deck {
			continue;
		}
		if level.is_some_and(|level| entry.level != level) {
			continue;
		}
		names.push(entry.name.clone());
		lists.push(deck);
	}
	Ok(Field {
		names,
		lists,
		test_pool: Arc::new(CardPool::test_pool()),
		pack_pool,
	})
}

fn make_jobs(
	field: &Field,
	parts: &[&str],
	seed: u64,
	[fuzz_games, deck_games, bot_games]: [u64; 3],
	pair: [&'static str; 2],
) -> Vec<Job> {
	let mut jobs = Vec::new();
	let mut next_seed = seed;
	let mut push = |jobs: &mut Vec<Job>, part, decks, bots| {
		jobs.push(Job {
			part,
			decks,
			bots,
			seed: next_seed,
		});
		next_seed = next_seed.wrapping_add(1);
	};
	let decks = 1..field.names.len();
	if parts.contains(&"fuzz") {
		for (index, first) in BOTS.iter().enumerate() {
			for second in &BOTS[index..] {
				for _ in 0..fuzz_games {
					push(&mut jobs, "fuzz", [0, 0], [*first, *second]);
					if first != second {
						push(&mut jobs, "fuzz", [0, 0], [*second, *first]);
					}
				}
			}
		}
	}
	if parts.contains(&"decks") {
		for first in decks.clone() {
			for second in decks.clone().filter(|second| *second != first) {
				for _ in 0..deck_games {
					push(
						&mut jobs,
						"decks",
						[first, second],
						["tactical", "tactical"],
					);
				}
			}
		}
	}
	if parts.contains(&"bots") {
		for first in decks.clone() {
			for second in decks.clone() {
				for _ in 0..bot_games {
					// A pair of games: the same decks and the same seed (the same shuffles, the
					// same first player), the bots in each other's seat. Luck weighs the same
					// on both, so equal bots split the pair.
					push(&mut jobs, "bots", [first, second], pair);
					push(&mut jobs, "bots", [first, second], [pair[1], pair[0]]);
					if let [.., one, other] = &mut jobs[..] {
						other.seed = one.seed;
					}
				}
			}
		}
	}
	jobs
}

fn run(field: &Field, jobs: &[Job], threads: usize) -> Vec<Record> {
	let mut records: Vec<Record> = arbiter_x_kernel::bot::run_jobs(
		jobs.len() as u64,
		threads,
		(jobs.len() as u64 / 20).max(1),
		|index| play_one(field, &jobs[index as usize]),
		|_| false,
	)
	.into_iter()
	.map(|(_, record)| record)
	.collect();
	records.sort_by_key(|record| record.seed);
	records
}

fn play_one(field: &Field, job: &Job) -> Record {
	let fuzz = job.decks[0] == 0;
	let pool = if fuzz {
		&field.test_pool
	} else {
		&field.pack_pool
	};
	let mut record = Record {
		part: job.part,
		decks: job.decks,
		bots: job.bots,
		seed: job.seed,
		winner: None,
		capped: false,
		error: None,
		turns: 0,
		points: [0; 2],
		decisions: 0,
		habits: [Habits::default(); 2],
		left: [Vec::new(), Vec::new()],
		used: [Vec::new(), Vec::new()],
	};
	let [first, second] = job.decks.map(|deck| field.lists[deck].clone());
	let setup = GameSetup {
		overrides: TestOverrides {
			skip_deck_validation: fuzz,
			..Default::default()
		},
		..duel(first, second)
	};
	let policy = if fuzz {
		Policy::competitive()
	} else {
		Policy::default()
	};
	let mut engine = match arbiter_x_kernel_rift::new_game(setup, pool.clone(), job.seed, policy) {
		Ok(engine) => engine,
		Err(error) => {
			record.error = Some(format!("setup: {error}"));
			return record;
		}
	};
	let (Some(first), Some(second)) = (
		make_bot(job.bots[0], pool, job.seed.wrapping_mul(2)),
		make_bot(job.bots[1], pool, job.seed.wrapping_mul(2) + 1),
	) else {
		record.error = Some("unknown bot".into());
		return record;
	};
	let mut deciders: Vec<Box<dyn Decider<Riftbound>>> = vec![first, second];
	let mut watch = |asked: &arbiter_x_kernel::Asked<Riftbound>| {
		let seat = asked.player.index();
		let state = asked.engine.state();
		let choice = asked.choice();
		record.decisions = asked.decisions + 1;
		note(
			&mut record.habits[seat],
			asked.decision,
			asked.legal,
			choice,
		);
		if let Choice::Activate { source, .. } = choice
			&& let Some(def) = pool.get(&state.object(*source).card)
		{
			record.used[seat].push(def.name.clone());
		}
		if *choice == Choice::EndTurn {
			for one in asked.legal {
				if let Choice::Play { card } = one
					&& let Some(def) = pool.get(&state.object(*card).card)
				{
					record.left[seat].push(def.name.clone());
				}
			}
		}
	};
	match play_watched(&mut engine, &mut deciders, MAX_DECISIONS, 0, &mut watch) {
		Ok(result) => {
			record.winner = result.winner.map(PlayerId::index);
			record.capped = matches!(engine.pending(), Pending::Awaiting { .. });
		}
		Err(error) => record.error = Some(error),
	}
	let state = engine.state();
	record.turns = state.turn.number;
	record.points = [
		state.player(PlayerId(0)).points,
		state.player(PlayerId(1)).points,
	];
	record
}

fn note(habits: &mut Habits, decision: &Decision, legal: &[Choice], choice: &Choice) {
	let can_play = legal.iter().any(|one| matches!(one, Choice::Play { .. }));
	let can_move = legal
		.iter()
		.any(|one| matches!(one, Choice::StartMove { .. }));
	if matches!(decision, Decision::MainAction) {
		habits.main_actions += 1;
	}
	match choice {
		Choice::Play { .. } => habits.plays += 1,
		Choice::ConfirmMove => habits.moves += 1,
		Choice::Activate { .. } => habits.activations += 1,
		Choice::EndTurn => {
			habits.ended_with_play += u32::from(can_play);
			habits.ended_with_move += u32::from(can_move);
		}
		Choice::Pass => habits.passed_with_play += u32::from(can_play),
		other if format!("{other:?}").starts_with("Hide") => habits.hides += 1,
		_ => {}
	}
}

fn csv(field: &Field, records: &[Record]) -> String {
	let mut text = String::from(
		"part,seed,deck1,deck2,bot1,bot2,winner,capped,error,turns,points1,points2,decisions,plays1,plays2,moves1,moves2,ended_with_play1,ended_with_play2,ended_with_move1,ended_with_move2\n",
	);
	for record in records {
		let [one, two] = &record.habits;
		let _ = writeln!(
			text,
			"{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
			record.part,
			record.seed,
			field.names[record.decks[0]],
			field.names[record.decks[1]],
			record.bots[0],
			record.bots[1],
			record
				.winner
				.map_or_else(String::new, |seat| format!("P{}", seat + 1)),
			record.capped,
			record
				.error
				.as_deref()
				.unwrap_or("")
				.replace([',', '\n'], ";"),
			record.turns,
			record.points[0],
			record.points[1],
			record.decisions,
			one.plays,
			two.plays,
			one.moves,
			two.moves,
			one.ended_with_play,
			two.ended_with_play,
			one.ended_with_move,
			two.ended_with_move,
		);
	}
	text
}

/// Wins and games of one side (a bot or a deck) in one part.
#[derive(Default)]
struct Tally {
	games: u32,
	wins: u32,
	first_games: u32,
	first_wins: u32,
	turns: u64,
	points: u64,
	habits: Habits,
}

impl Tally {
	fn add(&mut self, record: &Record, seat: usize) {
		self.games += 1;
		self.wins += u32::from(record.winner == Some(seat));
		if seat == 0 {
			self.first_games += 1;
			self.first_wins += u32::from(record.winner == Some(0));
		}
		self.turns += u64::from(record.turns);
		self.points += u64::from(record.points[seat]);
		self.habits.add(&record.habits[seat]);
	}

	fn rate(&self) -> f64 {
		percent(self.wins, self.games)
	}
}

fn percent(part: u32, whole: u32) -> f64 {
	if whole == 0 {
		0.0
	} else {
		f64::from(part) * 100.0 / f64::from(whole)
	}
}

fn per_game(count: u32, games: u32) -> f64 {
	if games == 0 {
		0.0
	} else {
		f64::from(count) / f64::from(games)
	}
}

fn report(field: &Field, records: &[Record], seed: u64) -> String {
	let mut text = String::new();
	let _ = writeln!(
		text,
		"# Bot tournament (seed {seed})\n\nLocal results only: never publish win rates from bot games.\n"
	);
	for part in ["fuzz", "decks", "bots"] {
		let games: Vec<&Record> = records
			.iter()
			.filter(|record| record.part == part)
			.collect();
		if games.is_empty() {
			continue;
		}
		let finished = games
			.iter()
			.filter(|record| record.winner.is_some())
			.count();
		let capped = games.iter().filter(|record| record.capped).count();
		let errors = games.iter().filter(|record| record.error.is_some()).count();
		let first_wins = games
			.iter()
			.filter(|record| record.winner == Some(0))
			.count();
		let turns: u64 = games.iter().map(|record| u64::from(record.turns)).sum();
		let _ = writeln!(
			text,
			"## Part `{part}`\n\n{} games: {finished} finished, {capped} capped, {errors} errors; the first player won {:.1}% of the finished games; {:.1} turns a game on average.\n",
			games.len(),
			percent(first_wins as u32, finished as u32),
			turns as f64 / games.len() as f64,
		);
		bots_table(&mut text, &games);
		if part == "bots" {
			pairs_line(&mut text, &games);
		}
		if part != "fuzz" {
			decks_table(&mut text, field, &games);
		}
		left_in_hand(&mut text, &games);
		problems(&mut text, field, &games);
	}
	text
}

/// The pairs of games played with the same decks and seed, the bots swapped: who won both,
/// and the first bot's share of the games with the error left once luck is taken out.
fn pairs_line(text: &mut String, games: &[&Record]) {
	let mut by_pair: BTreeMap<(u64, [usize; 2]), Vec<&Record>> = BTreeMap::new();
	for record in games {
		by_pair
			.entry((record.seed, record.decks))
			.or_default()
			.push(record);
	}
	let Some(name) = games.first().map(|record| record.bots[0]) else {
		return;
	};
	let other = games
		.iter()
		.flat_map(|record| record.bots)
		.find(|bot| *bot != name)
		.unwrap_or(name);
	let mut score = PairScore::default();
	for pair in by_pair.values() {
		let [one, two] = pair[..] else {
			continue;
		};
		if one.bots == two.bots {
			continue;
		}
		// A capped game has no winner: its pair is split.
		let won = |record: &Record| record.winner.map(|winner| record.bots[winner] == name);
		score.add([won(one), won(two)]);
	}
	let Some((share, margin)) = score.share() else {
		return;
	};
	let PairScore {
		both,
		neither,
		split,
	} = score;
	let _ = writeln!(
		text,
		"Pairs (same decks and seed, seats swapped): {name} won both games of {both}, {other} both of {neither}, {split} split. {name}: {share:.1}% of the games, give or take {margin:.1}.\n",
	);
}

/// The cards each bot most often still could play as it ended its turn.
fn left_in_hand(text: &mut String, games: &[&Record]) {
	for (what, pick) in [
		(
			"left playable at the end of its turn",
			(|record: &Record, seat: usize| &record.left[seat])
				as fn(&Record, usize) -> &Vec<String>,
		),
		("used the abilities of", |record: &Record, seat: usize| {
			&record.used[seat]
		}),
	] {
		top_cards(text, games, what, pick);
	}
}

fn top_cards(
	text: &mut String,
	games: &[&Record],
	what: &str,
	pick: fn(&Record, usize) -> &Vec<String>,
) {
	let mut left: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
	for record in games {
		for seat in 0..2 {
			let counts = left.entry(record.bots[seat]).or_default();
			for name in pick(record, seat) {
				*counts.entry(name.as_str()).or_default() += 1;
			}
		}
	}
	for (bot, counts) in left {
		let mut rows: Vec<(&str, u32)> = counts.into_iter().collect();
		rows.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
		let top: Vec<String> = rows
			.iter()
			.take(25)
			.map(|(name, count)| format!("{name} {count}"))
			.collect();
		let _ = writeln!(
			text,
			"Cards {bot} {what} (most often): {}.\n",
			top.join(", ")
		);
	}
}

fn bots_table(text: &mut String, games: &[&Record]) {
	// Pairs of different bots: how each fared against the other.
	let mut pairs: BTreeMap<(&str, &str), Tally> = BTreeMap::new();
	let mut habits: BTreeMap<&str, Tally> = BTreeMap::new();
	for record in games {
		for seat in 0..2 {
			habits
				.entry(record.bots[seat])
				.or_default()
				.add(record, seat);
			if record.bots[0] != record.bots[1] {
				pairs
					.entry((record.bots[seat], record.bots[1 - seat]))
					.or_default()
					.add(record, seat);
			}
		}
	}
	if !pairs.is_empty() {
		let _ = writeln!(
			text,
			"| bot | against | games | won | won going first | points |"
		);
		let _ = writeln!(text, "|---|---|---:|---:|---:|---:|");
		for ((bot, other), tally) in &pairs {
			let _ = writeln!(
				text,
				"| {bot} | {other} | {} | {:.1}% | {:.1}% | {:.2} |",
				tally.games,
				tally.rate(),
				percent(tally.first_wins, tally.first_games),
				per_game(tally.points as u32, tally.games),
			);
		}
		let _ = writeln!(text);
	}
	let _ = writeln!(
		text,
		"| bot habits | games | plays | moves | abilities | hides | turn actions | turns ended with a play open | with a move open | priority passed with a play open |"
	);
	let _ = writeln!(text, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
	for (bot, tally) in &habits {
		let h = &tally.habits;
		let ends = h.main_actions.max(1);
		let _ = writeln!(
			text,
			"| {bot} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1}% of turn actions | {:.1}% | {:.2} a game |",
			tally.games,
			per_game(h.plays, tally.games),
			per_game(h.moves, tally.games),
			per_game(h.activations, tally.games),
			per_game(h.hides, tally.games),
			per_game(h.main_actions, tally.games),
			percent(h.ended_with_play, ends),
			percent(h.ended_with_move, ends),
			per_game(h.passed_with_play, tally.games),
		);
	}
	let _ = writeln!(text);
}

fn decks_table(text: &mut String, field: &Field, games: &[&Record]) {
	let mut decks: BTreeMap<usize, Tally> = BTreeMap::new();
	let lead = games.first().map(|record| record.bots[0]);
	for record in games {
		// In the bots part, a deck is counted with the first bot of the pair only (the first
		// game has the pair in order).
		for seat in 0..2 {
			if record.part == "bots" && Some(record.bots[seat]) != lead {
				continue;
			}
			decks
				.entry(record.decks[seat])
				.or_default()
				.add(record, seat);
		}
	}
	let mut rows: Vec<(&usize, &Tally)> = decks.iter().collect();
	rows.sort_by(|a, b| b.1.rate().total_cmp(&a.1.rate()));
	let _ = writeln!(
		text,
		"| deck | games | won | won going first | turns | points | plays | moves |"
	);
	let _ = writeln!(text, "|---|---:|---:|---:|---:|---:|---:|---:|");
	for (deck, tally) in rows {
		let _ = writeln!(
			text,
			"| {} | {} | {:.1}% | {:.1}% | {:.1} | {:.2} | {:.1} | {:.1} |",
			field.names[*deck],
			tally.games,
			tally.rate(),
			percent(tally.first_wins, tally.first_games),
			per_game(tally.turns as u32, tally.games),
			per_game(tally.points as u32, tally.games),
			per_game(tally.habits.plays, tally.games),
			per_game(tally.habits.moves, tally.games),
		);
	}
	let _ = writeln!(text);
}

/// Errors, capped games and the longest games, with seeds to replay them.
fn problems(text: &mut String, field: &Field, games: &[&Record]) {
	let name = |record: &Record| {
		format!(
			"{} ({}) vs {} ({}), seed {}",
			field.names[record.decks[0]],
			record.bots[0],
			field.names[record.decks[1]],
			record.bots[1],
			record.seed
		)
	};
	for record in games
		.iter()
		.filter(|record| record.error.is_some())
		.take(20)
	{
		let _ = writeln!(
			text,
			"- ERROR {}: {}",
			name(record),
			record.error.as_deref().unwrap_or("")
		);
	}
	for record in games.iter().filter(|record| record.capped).take(20) {
		let _ = writeln!(text, "- CAPPED {}", name(record));
	}
	let mut longest: Vec<&&Record> = games
		.iter()
		.filter(|record| record.winner.is_some())
		.collect();
	longest.sort_by_key(|record| std::cmp::Reverse(record.turns));
	for record in longest.iter().take(5) {
		let _ = writeln!(text, "- long: {} turns, {}", record.turns, name(record));
	}
	let _ = writeln!(text);
}
