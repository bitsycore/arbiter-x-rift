//! `cards`: does a bot use every card? Each card is counted: the turns it could be played, how
//! often it was, the turns ended with it still playable; the same for activated abilities and
//! Hide, and the cards hidden that were played from face down. Local numbers, for the bots'
//! work only.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use arbiter_x_kernel::{Decider, GameRng, Pending, Policy, play_watched};
use arbiter_x_kernel_rift::cards::CardType;
use arbiter_x_kernel_rift::setup::DeckList;
use arbiter_x_kernel_rift::state::Zone;
use arbiter_x_kernel_rift::{CardPool, Choice, Riftbound};

use crate::args::{Args, Done, Stop, cores};
use crate::bots::make_bot;
use crate::lists::{PACKS, duel, lists, load};
use crate::random_decks::RandomDecks;

pub(crate) const USAGE: &str = "\
cards [--bot BOT] [--games N] [--random N] [--seed N] [--pack PATH] [--card NAME] [--out FILE]

Does a bot use every card? It plays both seats, and the report lists the cards no game made
playable, those never played though they could be, and those played rarely. Local numbers.
  --bot BOT    the bot (skilled)
  --games N    games on each deck list of the packs (4)
  --random N   games on random legal decks of every implemented card (600)
  --seed N     the first game's seed (1)
  --pack PATH  the packs (games/riftbound/data/packs)
  --card NAME  only random decks that hold that card (every copy allowed, or that legend), and
               print its counts
  --out FILE   the report (target/runs/cards.md)";

const MAX_DECISIONS: u32 = 20_000;
/// Turns a card must have been usable before its use is judged.
const ENOUGH: u32 = 8;

/// What happened to one card name (or one ability's source).
#[derive(Default, Clone, Copy)]
struct Count {
	/// Turns of a player in which it could be used.
	turns: u32,
	used: u32,
	/// Turns ended while it could be played.
	left: u32,
}

#[derive(Default)]
struct Game {
	plays: BTreeMap<String, Count>,
	abilities: BTreeMap<String, Count>,
	hides: BTreeMap<String, Count>,
	/// Plays from face down, by card name.
	ambushes: BTreeMap<String, u32>,
	/// Each kind of question the bot answered.
	asked: BTreeMap<String, u32>,
	capped: bool,
	error: Option<String>,
}

fn play_one(pool: &Arc<CardPool>, decks: [DeckList; 2], bot: &str, seed: u64) -> Game {
	let mut out = Game::default();
	let [first, second] = decks;
	let setup = duel(first, second);
	let mut game =
		match arbiter_x_kernel_rift::new_game(setup, pool.clone(), seed, Policy::default()) {
			Ok(game) => game,
			Err(error) => {
				out.error = Some(format!("setup: {error}"));
				return out;
			}
		};
	let mut deciders: Vec<Box<dyn Decider<Riftbound>>> = Vec::new();
	for seat in 0..2 {
		match make_bot(bot, pool, seed.wrapping_mul(2) + seat) {
			Some(decider) => deciders.push(decider),
			None => {
				out.error = Some(format!("unknown bot `{bot}`"));
				return out;
			}
		}
	}
	// What was already counted as usable this turn, by player.
	let mut seen: BTreeSet<(u32, usize, u8, String)> = BTreeSet::new();
	let mut watch = |asked: &arbiter_x_kernel::Asked<Riftbound>| {
		let state = asked.engine.state();
		let player = asked.player;
		let legal = asked.legal;
		let kind = serde_json::to_value(asked.decision)
			.ok()
			.and_then(|value| value.get("kind")?.as_str().map(str::to_string))
			.unwrap_or_default();
		*out.asked.entry(kind).or_default() += 1;
		let turn = state.turn.number;
		let name = |card| {
			pool.get(&state.object(card).card)
				.map(|def| def.name.clone())
		};
		for one in legal {
			let (table, which, card) = match one {
				Choice::Play { card } => (&mut out.plays, 0, *card),
				Choice::Activate { source, .. } => (&mut out.abilities, 1, *source),
				Choice::Hide { card, .. } => (&mut out.hides, 2, *card),
				_ => continue,
			};
			if let Some(name) = name(card)
				&& seen.insert((turn, player.index(), which, name.clone()))
			{
				table.entry(name).or_default().turns += 1;
			}
		}
		match asked.choice() {
			Choice::Play { card } => {
				if let Some(name) = name(*card) {
					if matches!(state.object(*card).zone, Zone::Facedown(_)) {
						*out.ambushes.entry(name.clone()).or_default() += 1;
					}
					out.plays.entry(name).or_default().used += 1;
				}
			}
			Choice::Activate { source, .. } => {
				if let Some(name) = name(*source) {
					out.abilities.entry(name).or_default().used += 1;
				}
			}
			Choice::Hide { card, .. } => {
				if let Some(name) = name(*card) {
					out.hides.entry(name).or_default().used += 1;
				}
			}
			Choice::EndTurn => {
				let mut left = BTreeSet::new();
				for one in legal {
					if let Choice::Play { card } = one
						&& let Some(name) = name(*card)
					{
						left.insert(name);
					}
				}
				for name in left {
					out.plays.entry(name).or_default().left += 1;
				}
			}
			_ => {}
		}
	};
	match play_watched(&mut game, &mut deciders, MAX_DECISIONS, 0, &mut watch) {
		Ok(_) => out.capped = matches!(game.pending(), Pending::Awaiting { .. }),
		Err(error) => out.error = Some(error),
	}
	out
}

fn merge(into: &mut BTreeMap<String, Count>, from: &BTreeMap<String, Count>) {
	for (name, count) in from {
		let total = into.entry(name.clone()).or_default();
		total.turns += count.turns;
		total.used += count.used;
		total.left += count.left;
	}
}

/// The names usable on at least `ENOUGH` turns and used on at most `share` percent of them.
fn seldom(table: &BTreeMap<String, Count>, share: u32) -> Vec<(&String, &Count)> {
	let mut found: Vec<(&String, &Count)> = table
		.iter()
		.filter(|(_, count)| count.turns >= ENOUGH && count.used * 100 <= count.turns * share)
		.collect();
	found.sort_by_key(|(_, count)| {
		(
			count.used * 1000 / count.turns,
			std::cmp::Reverse(count.turns),
		)
	});
	found
}

fn listed(text: &mut String, rows: &[(&String, &Count)]) {
	for (name, count) in rows {
		text.push_str(&format!(
			"- {name}: usable on {} turns, used {}, left at the end of {} turns\n",
			count.turns, count.used, count.left
		));
	}
	if rows.is_empty() {
		text.push_str("- none\n");
	}
}

pub(crate) fn cards(args: &[String]) -> Done {
	let mut pack_dir = PathBuf::from(PACKS);
	let mut bot = "skilled".to_string();
	let (mut games, mut random, mut seed) = (4u64, 600u64, 1u64);
	let mut out_path = PathBuf::from("target/runs/cards.md");
	let mut only: Option<String> = None;
	let mut args = Args::new(args);
	while let Some(arg) = args.next() {
		match arg {
			"--pack" => pack_dir = args.path()?,
			"--bot" => bot = args.value()?.to_string(),
			"--card" => only = Some(args.value()?.to_string()),
			"--games" => games = args.number()?,
			"--random" => random = args.number()?,
			"--seed" => seed = args.number()?,
			"--out" => out_path = args.path()?,
			_ => return Err(args.unknown()),
		}
	}
	let pack = load(&pack_dir)?;
	let builder = RandomDecks::new(&pack)?;
	let pool = builder.pool.clone();
	let decks: Vec<DeckList> = lists(&pack).into_iter().map(|(_, deck)| deck).collect();
	let listed_games = if only.is_some() {
		0
	} else {
		decks.len() as u64 * games
	};
	let total = listed_games + random;
	println!(
		"{bot} on both seats: {listed_games} games on {} decks, {random} on random legal decks",
		decks.len()
	);
	let results = arbiter_x_kernel::bot::run_jobs(
		total,
		cores(),
		(total / 20).max(1),
		|index| {
			let game_seed = seed.wrapping_add(index);
			let pair = if index < listed_games {
				let first = (index % decks.len() as u64) as usize;
				let step = 1 + (index / decks.len() as u64) as usize;
				[
					decks[first].clone(),
					decks[(first + step) % decks.len()].clone(),
				]
			} else {
				let mut rng = GameRng::from_seed(game_seed ^ 0xDEC5);
				let must = only.as_deref();
				match (
					builder.deck_with(&mut rng, must),
					builder.deck_with(&mut rng, must),
				) {
					(Ok(first), Ok(second)) => [first, second],
					(Err(error), _) | (_, Err(error)) => {
						return Game {
							error: Some(error),
							..Default::default()
						};
					}
				}
			};
			play_one(&pool, pair, &bot, game_seed)
		},
		|_| false,
	);
	let mut all = Game::default();
	let (mut capped, mut errors) = (0u32, Vec::new());
	for (index, game) in &results {
		merge(&mut all.plays, &game.plays);
		merge(&mut all.abilities, &game.abilities);
		merge(&mut all.hides, &game.hides);
		for (name, count) in &game.ambushes {
			*all.ambushes.entry(name.clone()).or_default() += count;
		}
		for (kind, count) in &game.asked {
			*all.asked.entry(kind.clone()).or_default() += count;
		}
		capped += u32::from(game.capped);
		if let Some(error) = &game.error {
			errors.push(format!("seed {}: {error}", seed.wrapping_add(*index)));
		}
	}
	// Every card a deck can hold (one printing a name; no token, rune, legend or battlefield).
	let mut playable: BTreeSet<String> = BTreeSet::new();
	let mut with_ability: BTreeSet<String> = BTreeSet::new();
	for card in &pack.cards {
		let def = &card.card;
		if def.token {
			continue;
		}
		if matches!(
			def.card_type,
			CardType::Unit | CardType::Spell | CardType::Gear
		) {
			playable.insert(def.name.clone());
		}
		if !def.activated.is_empty() && def.card_type != CardType::Rune {
			with_ability.insert(def.name.clone());
		}
	}
	let never_seen: Vec<&String> = playable
		.iter()
		.filter(|name| !all.plays.contains_key(*name))
		.collect();
	let ability_unseen: Vec<&String> = with_ability
		.iter()
		.filter(|name| !all.abilities.contains_key(*name))
		.collect();
	let played = all.plays.values().filter(|count| count.used > 0).count();
	let mut text = format!(
		"# Cards under the bot `{bot}`\n\nLocal numbers, for the bots' work only.\n\n\
		 {total} games ({listed_games} on the {} deck lists, {random} on random legal decks), seed {seed}: \
		 {capped} capped, {} errors.\n\n\
		 {} cards a deck can hold: {} could be played in some game, {played} were played at least once.\n\n",
		decks.len(),
		errors.len(),
		playable.len(),
		all.plays.len(),
	);
	for error in &errors {
		text.push_str(&format!("- {error}\n"));
	}
	text.push_str(&format!(
		"\n## Never playable in any game ({})\n\nNo game drew them with the runes to pay: nothing is known about them.\n\n",
		never_seen.len()
	));
	for name in &never_seen {
		text.push_str(&format!("- {name}\n"));
	}
	let never = seldom(&all.plays, 0);
	text.push_str(&format!(
		"\n## Never played, though playable on {ENOUGH} turns or more ({})\n\n",
		never.len()
	));
	listed(&mut text, &never);
	let rare: Vec<(&String, &Count)> = seldom(&all.plays, 10)
		.into_iter()
		.filter(|(_, count)| count.used > 0)
		.collect();
	text.push_str(&format!(
		"\n## Played on one turn in ten or fewer ({})\n\n",
		rare.len()
	));
	listed(&mut text, &rare);
	let unused = seldom(&all.abilities, 0);
	text.push_str(&format!(
		"\n## Activated abilities never used, though usable on {ENOUGH} turns or more ({})\n\n",
		unused.len()
	));
	listed(&mut text, &unused);
	text.push_str(&format!(
		"\n## Cards with an activated ability no game made usable ({})\n\n",
		ability_unseen.len()
	));
	for name in &ability_unseen {
		text.push_str(&format!("- {name}\n"));
	}
	let hidden = seldom(&all.hides, 0);
	text.push_str(&format!(
		"\n## Never hidden, though it could be on {ENOUGH} turns or more ({})\n\n",
		hidden.len()
	));
	listed(&mut text, &hidden);
	let (hid, played_down): (u32, u32) = (
		all.hides.values().map(|count| count.used).sum(),
		all.ambushes.values().sum(),
	);
	text.push_str(&format!(
		"\n## Hidden, then played from face down\n\n{hid} cards hidden, {played_down} played from face down.\n\n"
	));
	for (name, count) in &all.hides {
		if count.used >= ENOUGH {
			text.push_str(&format!(
				"- {name}: hidden {}, played from face down {}\n",
				count.used,
				all.ambushes.get(name).copied().unwrap_or(0)
			));
		}
	}
	text.push_str("\n## Questions answered\n\n");
	for (kind, count) in &all.asked {
		text.push_str(&format!("- {kind}: {count}\n"));
	}
	if let Some(folder) = out_path.parent() {
		let _ = std::fs::create_dir_all(folder);
	}
	std::fs::write(&out_path, &text).map_err(|error| format!("{}: {error}", out_path.display()))?;
	println!(
		"{} cards: {} playable in some game, {played} played; never playable {}, never played {}, rarely {}; \
		 abilities never used {}; {capped} capped, {} errors\nreport: {}",
		playable.len(),
		all.plays.len(),
		never_seen.len(),
		never.len(),
		rare.len(),
		unused.len(),
		errors.len(),
		out_path.display()
	);
	if let Some(name) = &only {
		for (what, table) in [
			("played", &all.plays),
			("ability", &all.abilities),
			("hidden", &all.hides),
		] {
			if what == "hidden" {
				println!(
					"{name}, played from face down: {}",
					all.ambushes.get(name).copied().unwrap_or(0)
				);
			}
			if let Some(count) = table.get(name) {
				println!(
					"{name}, {what}: usable on {} turns, used {}, left at the end of {} turns",
					count.turns, count.used, count.left
				);
			}
		}
	}
	if errors.is_empty() {
		Ok(())
	} else {
		Err(Stop::Said)
	}
}
