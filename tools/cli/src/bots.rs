//! The bots by name, as every command that plays takes them (`SYNTAX`).

use std::sync::Arc;

use arbiter_x_kernel::{Decider, RandomBot};
use arbiter_x_kernel_rift::{CardPool, Riftbound};
use arbiter_x_kernel_rift_bots::search::{EXPERT, LEVELS, Weights, search_bot_tuned};
use arbiter_x_kernel_rift_bots::{EagerBot, TacticalBot, Tuning};

/// How a bot is written, for the help of the commands that take one.
pub(crate) const SYNTAX: &str = "\
A BOT is:
  random                any legal answer
  eager                 acts as often as it can
  tactical              plays by its habits; +HABIT adds one it has not by default
  tactical-base         the same without a habit: spells, abilities, kills, costs, recursion,
                        cull, tokens, reinforce, might, deny, tricks, facedown, moves,
                        mulligan=COST, all (every habit `tactical` has)
  novice, casual, skilled, expert
                        the searching bot by its level; LEVEL@N: with a budget of N nodes
  search@NODES.WORLDS.REPLY.GUESSES.ANSWER
                        the searching bot by its numbers, without `rethink` and with no
                        limit on what a mistake on purpose may lose
To a searching bot, `+` adds what to measure:
  +rethink              search again at every answer
  +nomoves              without the habit that goes on with a move
  +NUMBER=N             nodes, widest, deepest, worlds, noise (mistakes on purpose, out of 100
                        answers), slip (the most one may lose), reply, guesses, answer
  +WEIGHT=N             point, field, unit, might, forward, card, gear, scarce, hidden, rune,
                        safe, race, last: what the evaluation gives each
As in tactical-base+all+tokens, or skilled@4000+noise=30+card=45.";

/// Builds the bot `name`; none if there is no such bot.
pub(crate) fn make_bot(
	name: &str,
	pool: &Arc<CardPool>,
	seed: u64,
) -> Option<Box<dyn Decider<Riftbound>>> {
	let mut options = name.split('+');
	let base = options.next()?;
	let (base, numbers) = match base.split_once('@') {
		Some((base, numbers)) => (base, Some(numbers)),
		None => (base, None),
	};
	let options: Vec<&str> = options.collect();
	let tactical = match (base, numbers) {
		("random", None) if options.is_empty() => return Some(Box::new(RandomBot::new(seed))),
		("eager", None) if options.is_empty() => {
			return Some(Box::new(EagerBot::new(seed).with_pool(pool.clone())));
		}
		("tactical", None) => Some(Tuning::default()),
		("tactical-base", None) => Some(Tuning::BASE),
		_ => None,
	};
	if let Some(mut tuning) = tactical {
		for habit in options {
			add_habit(&mut tuning, habit)?;
		}
		return Some(Box::new(TacticalBot::new(pool.clone()).with_tuning(tuning)));
	}
	let mut level = if base == "search" {
		let numbers: Vec<u32> = numbers?
			.split('.')
			.map(|number| number.parse().ok())
			.collect::<Option<_>>()?;
		let [nodes, worlds, reply, guesses, answer] = numbers[..] else {
			return None;
		};
		let mut level = EXPERT;
		level.budget.nodes = nodes;
		level.worlds = worlds;
		level.reply = reply;
		level.guesses = guesses;
		level.answer = answer;
		level.rethink = false;
		level.slip = i32::MAX;
		level
	} else {
		let mut level = *LEVELS.iter().find(|level| level.name == base)?;
		if let Some(nodes) = numbers {
			level.budget.nodes = nodes.parse().ok()?;
		}
		level
	};
	let (mut weights, mut tuning) = (Weights::default(), Tuning::default());
	for option in options {
		match option.split_once('=') {
			None if option == "rethink" => level.rethink = true,
			None if option == "nomoves" => tuning.resume_moves = false,
			Some((name, value)) => {
				let value = value.parse().ok()?;
				if !level.set(name, value) && !weights.set(name, value) {
					return None;
				}
			}
			None => return None,
		}
	}
	Some(Box::new(search_bot_tuned(
		pool, level, weights, tuning, seed,
	)))
}

fn add_habit(tuning: &mut Tuning, habit: &str) -> Option<()> {
	match habit {
		"spells" => tuning.spend_spells = true,
		"abilities" => tuning.spend_abilities = true,
		"kills" => tuning.sequence_kills = true,
		"costs" => tuning.cheap_costs = true,
		"recursion" => tuning.recursion = true,
		"cull" => tuning.cull = true,
		"tokens" => tuning.token_places = true,
		"reinforce" => tuning.reinforce = true,
		"might" => tuning.real_might = true,
		"deny" => tuning.deny = true,
		"tricks" => tuning.tricks = true,
		"facedown" => tuning.facedown = true,
		"moves" => tuning.resume_moves = true,
		"all" => *tuning = Tuning::default(),
		_ => tuning.mulligan = habit.strip_prefix("mulligan=")?.parse().ok()?,
	}
	Some(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_bot_the_syntax_names_is_made_and_no_other() {
		let pool = Arc::new(CardPool::test_pool());
		let made = |name: &str| make_bot(name, &pool, 1).is_some();
		for name in [
			"random",
			"eager",
			"tactical",
			"tactical+tokens",
			"tactical-base",
			"tactical-base+all+tokens",
			"tactical-base+spells+abilities+kills+costs+recursion+cull+reinforce+might+deny+tricks+facedown+moves+mulligan=3",
			"novice",
			"casual",
			"skilled",
			"expert",
			"skilled@4000+noise=30+card=45",
			"search@600.1.0.0.0",
			"search@600.2.3.4.5+rethink+nomoves+noise=3+slip=100+widest=4+deepest=9",
			"expert+nodes=10+worlds=2+reply=1+guesses=1+answer=5",
			"expert+point=1+field=1+unit=1+might=1+forward=1+gear=1+scarce=1+hidden=1+rune=1+safe=1+race=1+last=1",
		] {
			assert!(made(name), "{name}");
			for word in name
				.split(['+', '=', '@'])
				.filter(|word| !word.starts_with(char::is_numeric))
			{
				assert!(SYNTAX.contains(word), "{word} is not in the help");
			}
		}
		for name in [
			"",
			"nobody",
			"random+spells",
			"random@4",
			"eager+all",
			"tactical@4",
			"tactical-base+nothing",
			"tactical-baseline",
			"skilled@",
			"skilled@many",
			"skilled+",
			"skilled+spells",
			"skilled+nodes=-1",
			"skilled+nodes",
			"search",
			"search@600",
			"search@600.1.0.0.0.0",
		] {
			assert!(!made(name), "{name}");
		}
	}
}
