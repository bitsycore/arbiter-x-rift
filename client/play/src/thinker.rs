//! The bot of the other seat, thinking off the drawing thread: the shell's thinker
//! (`arbiter_x_play::thinker`: a thread of its own, or a browser's worker) with what is this game's:
//! its bots by kind and how its games are dealt again there.

use std::sync::Arc;

use arbiter_x_kernel::search::Level;
use arbiter_x_kernel::{Decider, Policy};
use arbiter_x_kernel_rift::{CardPool, Choice, GameSetup, Riftbound};
use arbiter_x_kernel_rift_bots::TacticalBot;
use arbiter_x_kernel_rift_bots::search::search_bot;
use arbiter_x_play::thinker::{fitted, timed};

use crate::session::BotKind;

pub use arbiter_x_play::thinker::Worlds as WorldsOf;
#[cfg(target_arch = "wasm32")]
pub use arbiter_x_play::thinker::post;

pub type Worlds = WorldsOf<Riftbound>;
/// A game as it travels to a browser's worker.
pub type Script = arbiter_x_play::thinker::Script<GameSetup, Choice>;
pub type Ask = arbiter_x_play::thinker::Ask<Riftbound, Script>;
pub type Thinker = arbiter_x_play::thinker::Thinker<Riftbound, Script>;
/// The games a worker plays again.
pub type Replayed = arbiter_x_play::thinker::Replayed<Riftbound, GameSetup>;
/// The bots of a browser's worker.
pub type Brain = arbiter_x_play::thinker::Brain<Riftbound, Replayed>;

/// A searching bot of `level` as this device runs it.
fn searching(pool: &Arc<CardPool>, level: Level, seed: u64) -> Box<dyn Decider<Riftbound>> {
	Box::new(timed(search_bot(pool, level, seed)))
}

/// The thinker of a bot of `kind`: one that searches thinks apart from the drawing, the
/// tactical one answers at once.
pub fn thinker(kind: BotKind, pool: &Arc<CardPool>, seed: u64) -> Thinker {
	let Some(level) = kind.level() else {
		return Thinker::here(Box::new(TacticalBot::new(pool.clone())));
	};
	let (pool, level) = (pool.clone(), fitted(level));
	Thinker::apart(move || searching(&pool, level, seed), kind.label(), seed)
}

/// A browser's worker for this game: it answers the page's thinkers.
pub fn brain(pool: Arc<CardPool>) -> Brain {
	let cards = pool.clone();
	let deals = move |setup: &GameSetup, seed: u64| {
		arbiter_x_kernel_rift::new_game(setup.clone(), cards.clone(), seed, Policy::solo()).ok()
	};
	let bots = move |label: &str, seed: u64| {
		let level = BotKind::named(label)?.level()?;
		Some(searching(&pool, level, seed))
	};
	Brain::new(Replayed::new(Box::new(deals), Box::new(bots)))
}
