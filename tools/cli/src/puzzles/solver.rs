//! The solver of `puzzles`: no bot, it tries every line of the turn on copies of the game until
//! one meets what the puzzle expects.

use arbiter_x_kernel::Pending;
use arbiter_x_kernel_rift::Game;

use super::{quiet, seat_of};

/// The most positions the solver tries for one puzzle.
const MOST_POSITIONS: u32 = 200_000;

/// Plays a `bot:` step as the solver: every line of the turn, depth first, until one meets
/// `expect`; the game is left at the end of that line (or as it was).
pub(super) fn solve(
	game: &mut Game,
	step: &serde_norway::Value,
	expect: &arbiter_x_kernel_rift_scenario::Expect,
) -> Result<(), String> {
	let seat = seat_of(step)?;
	let turn = game.state().turn.number;
	let mut seen = std::collections::BTreeSet::new();
	let mut left = MOST_POSITIONS;
	let mut lines = vec![game.clone()];
	while let Some(mut line) = lines.pop() {
		// The other players' passes are not a branch.
		let legal = loop {
			let ended = line.state().turn.number != turn;
			match line.pending().clone() {
				Pending::Awaiting { player, .. } if !ended && player != seat => {
					let legal = line.legal_choices(player);
					let choice = legal[quiet(&legal)].clone();
					line.apply(player, choice)
						.map_err(|error| error.to_string())?;
				}
				Pending::Awaiting { .. } if !ended => break line.legal_choices(seat),
				_ => break Vec::new(),
			}
		};
		if legal.is_empty() {
			if arbiter_x_kernel_rift_scenario::unmet(&line, expect, "goal").is_empty() {
				*game = line;
				return Ok(());
			}
			continue;
		}
		if !seen.insert(line.state_hash()) {
			continue;
		}
		if left == 0 {
			return Err(format!("no line found in {MOST_POSITIONS} positions"));
		}
		left -= 1;
		for choice in legal.into_iter().rev() {
			let mut next = line.clone();
			next.apply(seat, choice)
				.map_err(|error| error.to_string())?;
			lines.push(next);
		}
	}
	Ok(())
}
