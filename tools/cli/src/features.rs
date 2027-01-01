//! `features`: what a position looks like when a turn ends, and who won, for `ax.py rift fit`.
//! Local numbers only.

use std::path::PathBuf;
use std::sync::Arc;

use arbiter_x_kernel::{PlayerId, Policy, play_watched};
use arbiter_x_kernel_rift::cards::CardType;
use arbiter_x_kernel_rift::view::{GameView, PlayerView};
use arbiter_x_kernel_rift::{CardPool, Choice, GameSetup};

use crate::args::{Args, Done, cores};
use crate::bots::make_bot;
use crate::lists::{PACKS, duel, load, of_level};

pub(crate) const USAGE: &str = "\
features [--bot BOT] [--games N] [--seed N] [--level N] [--pack PATH] [--out FILE]

A bot plays itself on every pair of a level's decks. Each time a player ends a turn, one line
goes to FILE: the parts of the position, each as that player's count less the other's, and
whether that player won the game. ax.py rift fit fits the evaluation's weights to it. Local
numbers only.
  --bot BOT    the bot (skilled)
  --games N    games for each pair of decks (1)
  --seed N     the first game's seed (1)
  --level N    the level of the deck lists (1: the starters)
  --pack PATH  the packs (games/riftbound/data/packs)
  --out FILE   where the lines go (target/runs/features.csv)";

/// The parts counted, in the file's order.
const NAMES: [&str; 17] = [
	"points",
	"fields",
	"units",
	"might",
	"forward",
	"forward_might",
	"hand",
	"gear",
	"runes",
	"facedown",
	"ready",
	"safe",
	"alone",
	"last",
	"close",
	"deck",
	"first3",
];

/// One player's counts (`NAMES`).
fn counts(pool: &CardPool, view: &GameView, player: PlayerId) -> [i32; 17] {
	let mut found = [0i32; 17];
	let Some(seat): Option<&PlayerView> = view.players.get(&player.to_string()) else {
		return found;
	};
	let kind = |card: &arbiter_x_kernel_rift::view::CardView| {
		pool.get(&card.card).map(|def| def.card_type)
	};
	found[0] = seat.points as i32;
	found[6] = seat.hand.count as i32;
	found[15] = seat.main_deck.count as i32;
	found[16] = (seat.hand.count as i32).min(3);
	found[14] = (seat.points as i32 + 3 - view.victory_score as i32).clamp(0, 3);
	for card in &seat.base.cards {
		match (card.might, kind(card)) {
			(Some(might), _) => {
				found[2] += 1;
				found[3] += might as i32;
				found[10] += i32::from(!card.exhausted);
			}
			(None, Some(CardType::Gear)) => found[7] += 1,
			(None, Some(CardType::Rune)) => found[8] += 1,
			_ => {}
		}
	}
	// The other players' Might on the whole board.
	let others: i32 = view
		.players
		.values()
		.flat_map(|other| &other.base.cards)
		.chain(
			view.battlefields
				.iter()
				.flat_map(|field| &field.units.cards),
		)
		.filter(|card| card.controller != player)
		.filter_map(|card| card.might)
		.sum::<u32>() as i32;
	for field in &view.battlefields {
		let mut there = 0;
		let mut enemies = 0;
		for card in &field.units.cards {
			match (card.might, card.controller == player) {
				(Some(might), true) => {
					found[2] += 1;
					found[3] += might as i32;
					found[4] += 1;
					found[5] += might as i32;
					found[10] += i32::from(!card.exhausted);
					there += might as i32;
				}
				(Some(_), false) => enemies += 1,
				(None, true) if kind(card) == Some(CardType::Gear) => found[7] += 1,
				_ => {}
			}
		}
		found[9] += field
			.facedown
			.cards
			.iter()
			.filter(|card| card.controller == player)
			.count() as i32;
		if field.controller == Some(player) {
			found[1] += 1;
			found[11] += i32::from(there > 0 && there >= others);
			found[12] += i32::from(enemies == 0);
			found[13] += i32::from(seat.points + 1 >= view.victory_score);
		}
	}
	found
}

const MOST_DECISIONS: u32 = 20_000;

/// A turn ended: who ended it, and the counts' differences.
type Line = (PlayerId, [i32; 17]);

/// One game: a line for each turn a player ended (who, the counts' differences), and the winner.
fn play_one(
	pool: &Arc<CardPool>,
	setup: GameSetup,
	bot: &str,
	seed: u64,
) -> Option<(Vec<Line>, PlayerId)> {
	let mut game =
		arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, Policy::competitive()).ok()?;
	let mut bots = vec![
		make_bot(bot, pool, seed ^ 1)?,
		make_bot(bot, pool, seed ^ 2)?,
	];
	let mut lines = Vec::new();
	let mut watch = |asked: &arbiter_x_kernel::Asked<arbiter_x_kernel_rift::Riftbound>| {
		if !matches!(asked.choice(), Choice::EndTurn) {
			return;
		}
		let (view, player) = (asked.view, asked.player);
		let mine = counts(pool, view, player);
		let mut line = [0i32; 17];
		for other in view.turn_order.iter().filter(|other| **other != player) {
			let theirs = counts(pool, view, *other);
			for (index, value) in line.iter_mut().enumerate() {
				*value = mine[index] - theirs[index];
			}
		}
		lines.push((player, line));
	};
	let result = play_watched(&mut game, &mut bots, MOST_DECISIONS, 0, &mut watch).ok()?;
	// A game that took every decision allowed is not kept, even if the last one ended it.
	if result.decisions >= MOST_DECISIONS {
		return None;
	}
	result.winner.map(|winner| (lines, winner))
}

pub(crate) fn features(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut out = PathBuf::from("target/runs/features.csv");
	let mut bot = String::from("skilled");
	let mut seed = 1u64;
	let mut level = 1u8;
	let mut games = 1u64;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--out" => out = args.path()?,
			"--bot" => bot = args.value()?.to_string(),
			"--seed" => seed = args.number()?,
			"--level" => level = args.number()?,
			"--games" => games = args.number()?,
			_ => return Err(args.unknown()),
		}
	}
	let pack = load(&pack_dir)?;
	let pool = pack.pool.clone();
	let decks = of_level(&pack, level);
	let pairs: Vec<(usize, usize)> = (0..decks.len())
		.flat_map(|first| (0..decks.len()).map(move |second| (first, second)))
		.filter(|(first, second)| first != second)
		.collect();
	let count = pairs.len() as u64 * games;
	println!("{count} games of {bot} against itself (local numbers only)");
	let results = arbiter_x_kernel::bot::run_jobs(
		count,
		cores(),
		(count / 20).max(1),
		|index| {
			let (first, second) = pairs[(index % pairs.len() as u64) as usize];
			let setup = duel(decks[first].1.clone(), decks[second].1.clone());
			play_one(&pool, setup, &bot, seed.wrapping_add(index))
		},
		|_| false,
	);
	let mut text = format!("game,turn,won,{}\n", NAMES.join(","));
	let mut finished = 0;
	for (game, result) in results {
		let Some((lines, winner)) = result else {
			continue;
		};
		finished += 1;
		for (turn, (player, line)) in lines.iter().enumerate() {
			let values: Vec<String> = line.iter().map(i32::to_string).collect();
			text.push_str(&format!(
				"{game},{turn},{},{}\n",
				u8::from(*player == winner),
				values.join(",")
			));
		}
	}
	std::fs::write(&out, text).map_err(|error| format!("{}: {error}", out.display()))?;
	println!("{finished} games finished; wrote {}", out.display());
	Ok(())
}
