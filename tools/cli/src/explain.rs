//! `explain`: one game, each answer of a bot printed with why it chose it.

use std::path::PathBuf;
use std::time::Instant;

use arbiter_x_kernel::{PlayerId, Policy, play_watched};
use arbiter_x_kernel_rift::library::parse_deck;

use crate::args::{Args, Done, Stop};
use crate::bots::make_bot;
use crate::lists::{PACKS, duel, load};

pub(crate) const USAGE: &str = "\
explain [--bot BOT] [--against BOT] [--seed N] [--decks A,B] [--most N] [--pack PATH]

One game, each answer of --bot printed with why it chose it (a searching bot: its line, the
score, what the line gains, how much it searched), and how long the game took.
  --bot BOT      the bot explained, in the first seat (skilled)
  --against BOT  the other (tactical)
  --seed N       the game's seed (1)
  --decks A,B    the decks of the packs whose names hold A and B (the first two starters)
  --most N       the most answers played (2000)
  --pack PATH    the packs (games/riftbound/data/packs)";

pub(crate) fn explain(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut bots = ["skilled".to_string(), "tactical".to_string()];
	let mut seed = 1u64;
	let mut wanted: Vec<String> = Vec::new();
	let mut most = 2_000u32;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--bot" => bots[0] = args.value()?.to_string(),
			"--against" => bots[1] = args.value()?.to_string(),
			"--seed" => seed = args.number()?,
			"--decks" => wanted = args.value()?.split(',').map(str::to_string).collect(),
			"--most" => most = args.number()?,
			"--pack" => pack_dir = args.path()?,
			_ => return Err(args.unknown()),
		}
	}
	let pack = load(&pack_dir)?;
	let library = pack.library();
	let pool = pack.pool.clone();
	let mut decks = Vec::new();
	for (seat, bot) in bots.iter().enumerate() {
		let entry = match wanted.get(seat) {
			Some(name) => pack.decks.iter().find(|entry| entry.name.contains(name)),
			None => pack.decks.iter().filter(|entry| entry.level == 1).nth(seat),
		};
		let Some(entry) = entry else {
			return Err(Stop::Usage(format!("no deck for seat {}", seat + 1)));
		};
		decks.push(
			parse_deck(&entry.text, &library)
				.map_err(|error| format!("{}: {error}", entry.name))?,
		);
		println!("P{}: {bot} ({})", seat + 1, entry.name);
	}
	let setup = duel(decks.remove(0), decks.remove(0));
	let mut game = arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, Policy::solo())
		.map_err(|error| format!("setup: {error}"))?;
	let mut deciders = Vec::new();
	for (seat, name) in bots.iter().enumerate() {
		let bot = make_bot(name, &pool, seed.wrapping_mul(2) + seat as u64);
		deciders.push(bot.ok_or_else(|| Stop::Usage(format!("unknown bot `{name}`")))?);
	}
	let started = Instant::now();
	let (mut searches, mut nodes) = (0u32, 0u64);
	let mut watch = |asked: &arbiter_x_kernel::Asked<arbiter_x_kernel_rift::Riftbound>| {
		if asked.player != PlayerId(0) {
			return;
		}
		let turn = asked.engine.state().turn.number;
		let kind = serde_json::to_value(asked.decision)
			.ok()
			.and_then(|value| {
				value
					.get("kind")
					.and_then(|kind| kind.as_str().map(str::to_string))
			})
			.unwrap_or_default();
		let answer = serde_json::to_string(asked.choice()).unwrap_or_default();
		match asked.decider.explain() {
			Some(said) if said.planned => println!("turn {turn} {kind}: {answer}   (its line)"),
			Some(said) => {
				searches += 1;
				nodes += u64::from(said.nodes);
				let gains: Vec<String> = said
					.gains
					.iter()
					.map(|(name, gain)| format!("{name} {gain:+}"))
					.collect();
				println!(
					"turn {turn} {kind}: {answer}\n    line of {} answers, score {}, {} ({} nodes{}), {} other answers weighed",
					said.line.len(),
					said.score,
					if gains.is_empty() {
						"no change".to_string()
					} else {
						gains.join(", ")
					},
					said.nodes,
					if said.complete { ", complete" } else { "" },
					said.others.len(),
				);
			}
			None => println!("turn {turn} {kind}: {answer}   (no search)"),
		}
	};
	let decisions = play_watched(&mut game, &mut deciders, most, 0, &mut watch)?.decisions;
	let points: Vec<u32> = game
		.state()
		.players
		.iter()
		.map(|player| player.points)
		.collect();
	println!(
		"{decisions} decisions in {:?}; {searches} searches, {nodes} nodes; turn {}, points {points:?}, {:?}",
		started.elapsed(),
		game.state().turn.number,
		game.pending().player().map_or("over", |_| "not over"),
	);
	Ok(())
}
