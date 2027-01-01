//! A bot's turn in `puzzles`: the named bot answers its player's decisions until the turn
//! ends, the other players only pass.

use std::ops::ControlFlow;
use std::sync::Arc;

use arbiter_x_kernel::Decider;
use arbiter_x_kernel::play_until;
use arbiter_x_kernel_rift::{CardPool, Choice, Game, GameView, Riftbound};

use super::{quiet, seat_of};

/// The most decisions a `bot:` step plays (a turn is far shorter).
const MOST_DECISIONS: u32 = 300;

/// The other players while a bot plays its turn: they pass.
struct Quiet;

impl Decider<Riftbound> for Quiet {
	fn decide(&mut self, _view: &GameView, legal: &[Choice]) -> usize {
		quiet(legal)
	}
}

/// Plays a `bot:` step: the named bot answers its player's decisions until the turn ends, the
/// game ends or [`MOST_DECISIONS`] were taken; the other players pass.
pub(super) fn play_turn(
	game: &mut Game,
	step: &serde_norway::Value,
	name: &str,
	pool: &Arc<CardPool>,
	seed: u64,
) -> Result<(), String> {
	let seat = seat_of(step)?;
	let mut deciders: Vec<Box<dyn Decider<Riftbound>>> = Vec::new();
	for player in &game.state().players {
		deciders.push(if player.id == seat {
			crate::bots::make_bot(name, pool, seed).ok_or("unknown bot")?
		} else {
			Box::new(Quiet)
		});
	}
	let turn = game.state().turn.number;
	let trace = crate::trace::on();
	let played = play_until(
		game,
		&mut deciders,
		MOST_DECISIONS,
		0,
		&mut |waiting| {
			if waiting.engine.state().turn.number == turn {
				ControlFlow::Continue(())
			} else {
				ControlFlow::Break(())
			}
		},
		&mut |asked| {
			if !trace || asked.player != seat {
				return;
			}
			let how = match asked.decider.explain() {
				Some(said) if said.planned => "its line".to_string(),
				Some(said) => format!(
					"score {}, line of {}, {} nodes, gains {:?}",
					said.score,
					said.line.len(),
					said.nodes,
					said.gains
				),
				None => "no search".to_string(),
			};
			println!(
				"    {name}: {} ({how})",
				serde_json::to_string(asked.choice()).unwrap_or_default()
			);
		},
	)
	.map_err(|error| format!("the bot's turn failed: {error}"))?;
	if played.decisions < MOST_DECISIONS {
		Ok(())
	} else {
		Err(format!(
			"the turn did not end in {MOST_DECISIONS} decisions"
		))
	}
}
