//! `replay`: a game AxTable exported played again, each answer and what it did in words. For a
//! bug report: what the rules did, step by step.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arbiter_x_kernel::{Decider, JournalEntry, PlayerId, Policy, Viewer};
use arbiter_x_kernel_rift::narrate::Narrator;
use arbiter_x_kernel_rift::{Choice, GameSetup, Riftbound};

use crate::args::{Args, Done, Stop};
use crate::bots::make_bot;
use crate::lists::{PACKS, load};

pub(crate) const USAGE: &str = "\
replay FILE [--from STEP] [--to STEP] [--ask BOT] [--pack PATH]

Plays an exported game (*.axgame) again: each answer and what it did in words, both hands
shown, then whether the state the file names was reached.
  --from STEP  print from that answer on (the first)
  --to STEP    stop after that answer (the last)
  --ask BOT    before each answer printed, what that bot would answer there and why: its
               score, what its line gains, the other answers weighed
  --pack PATH  the packs (games/riftbound/data/packs)";

pub(crate) fn replay(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut file = None;
	let mut ask = None;
	let (mut from, mut to) = (0usize, usize::MAX);
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--from" => from = args.number()?,
			"--to" => to = args.number()?,
			"--ask" => ask = Some(args.value()?),
			_ => file = Some(args.place()?),
		}
	}
	let file = file.ok_or_else(|| Stop::Usage("replay needs a file".into()))?;
	println!(
		"{}",
		match play_again(&file, &pack_dir, from, to, ask)? {
			Some(true) => "the same state as the file's",
			Some(false) => "NOT the file's state: the rules or the pack changed since",
			None =>
				"no state to compare: the file names none, or the replay stopped before the end",
		}
	);
	Ok(())
}

/// Whether the replay reached the state the file names (`None`: it names none, or the replay
/// stopped before the end).
fn play_again(
	file: &Path,
	pack_dir: &Path,
	from: usize,
	to: usize,
	ask: Option<&str>,
) -> Result<Option<bool>, String> {
	let text =
		std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
	let value: serde_json::Value =
		serde_json::from_str(&text).map_err(|error| error.to_string())?;
	let record = value.get("record").unwrap_or(&value);
	let part = |name: &str| {
		record
			.get(name)
			.cloned()
			.ok_or_else(|| format!("no `{name}` in the file"))
	};
	let setup: GameSetup =
		serde_json::from_value(part("setup")?).map_err(|error| error.to_string())?;
	let journal: Vec<JournalEntry<Choice>> =
		serde_json::from_value(part("journal")?).map_err(|error| error.to_string())?;
	let seed = part("seed")?.as_u64().ok_or("the seed is not a number")?;
	let pack = load(pack_dir)?;
	let pool = pack.pool.clone();
	let policy = Policy {
		max_history: 1 << 20,
		..Policy::solo()
	};
	let mut game = arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, policy)
		.map_err(|error| error.to_string())?;
	let mut bot = match ask {
		Some(name) => Some(make_bot(name, &pool, seed).ok_or(format!("unknown bot `{name}`"))?),
		None => None,
	};
	let mut seen = 0;
	for (index, entry) in journal.iter().enumerate() {
		let step = index + 1;
		if step > to {
			return Ok(None);
		}
		let asked = match entry {
			JournalEntry::Choice { player, choice } => {
				if let Some(bot) = bot.as_mut().filter(|_| step >= from) {
					advise(bot.as_mut(), &game, &pool, *player);
				}
				let said = Narrator::new(&pool, game.state(), Viewer::Omniscient).choice(choice);
				game.apply(*player, choice.clone())
					.map_err(|error| format!("step {step}: {error}"))?;
				format!("P{}: {said}", player.0 + 1)
			}
			JournalEntry::Concede { player } => {
				game.concede(*player)
					.map_err(|error| format!("step {step}: {error}"))?;
				format!("P{} concedes", player.0 + 1)
			}
			other => return Err(format!("step {step}: not replayable here: {other:?}")),
		};
		let events = &game.log()[seen..];
		if step >= from {
			println!("#{step} {asked}");
			let narrator = Narrator::new(&pool, game.state(), Viewer::Omniscient);
			for line in events.iter().filter_map(|event| narrator.event(event)) {
				println!("      {}", line.text);
			}
		}
		seen = game.log().len();
	}
	let kept = record.get("state_hash").and_then(serde_json::Value::as_u64);
	Ok(kept
		.filter(|hash| *hash != 0)
		.map(|hash| hash == game.state_hash()))
}

/// What `bot` would answer where the game stands, and why.
fn advise(
	bot: &mut dyn Decider<Riftbound>,
	game: &arbiter_x_kernel_rift::Game,
	pool: &Arc<arbiter_x_kernel_rift::cards::CardPool>,
	player: PlayerId,
) {
	let legal = game.legal_choices(player);
	if legal.len() < 2 {
		return;
	}
	let view = game.view(Viewer::Player(player));
	let index = bot.decide_with(&view, &legal, &|seed| game.imagine(player, seed));
	let narrator = Narrator::new(pool, game.state(), Viewer::Omniscient);
	let Some(choice) = legal.get(index) else {
		return;
	};
	print!("   ? the bot: {}", narrator.choice(choice));
	match bot.explain() {
		Some(said) if said.planned => println!("   (its line)"),
		Some(said) => {
			let gains: Vec<String> = said
				.gains
				.iter()
				.map(|(name, gain)| format!("{name} {gain:+}"))
				.collect();
			println!(
				"   score {}, {} nodes{}; {}",
				said.score,
				said.nodes,
				if said.complete { ", complete" } else { "" },
				gains.join(", ")
			);
			for (other, score) in said.others.iter().take(6) {
				println!("        or {score}: {}", narrator.choice(other));
			}
		}
		None => println!(),
	}
}
