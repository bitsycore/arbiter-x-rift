//! What is asked next: the open prompt, the Main Phase and other phases.

use super::*;

impl Ctx<'_> {
	/// Whether `player` is asked a question with one answer (a person: `PlayerState.ask_single`).
	pub(super) fn asks_single(&self, player: PlayerId) -> bool {
		self.state.player(player).ask_single.0
	}

	/// The question of the open prompt, if any: asked first, in and out of the Main Phase (a
	/// `pay_or` or a spell's targets chosen again also happen in a Beginning or Ending Phase
	/// chain).
	pub(super) fn prompt_step(&self) -> Option<Pending<Decision>> {
		self.replace_step()
			.or_else(|| self.pay_step())
			.or_else(|| self.play_step())
			.or_else(|| self.activation_step())
			.or_else(|| self.predict_step())
			.or_else(|| self.discard_step())
			.or_else(|| self.dig_step())
			.or_else(|| self.token_step())
			.or_else(|| self.resolve_step())
			.or_else(|| self.unless_step())
			.or_else(|| self.pay_or_step())
			.or_else(|| self.pick_step())
			.or_else(|| self.rechoose_step())
	}

	/// Main Phase decision points, in order: move selection, combat damage, chain (priority),
	/// showdown (Focus), staged fights, then the turn player's free action.
	pub(crate) fn main_phase_step(&mut self) -> Option<Pending<Decision>> {
		arbiter_x_kernel::prof!("main_phase_step");
		if let Some(pending) = self.prompt_step() {
			return Some(pending);
		}
		if let Some(Prompt::Move(draft)) = &self.state.prompt {
			return Some(Pending::Awaiting {
				player: draft.player,
				decision: Decision::SelectMovers {
					to: draft.to,
					selected: draft.selected.clone(),
				},
			});
		}
		if let Some(pending) = self.step_combat() {
			return Some(pending);
		}
		if let Some(pending) = self.flush_triggers() {
			return Some(pending);
		}
		if self.state.winner.is_some() {
			return None;
		}
		if self.state.is_closed() {
			let player = self.state.priority.unwrap_or(self.state.turn.player);
			return Some(Pending::Awaiting {
				player,
				decision: Decision::Priority,
			});
		}
		if let Some(showdown) = &self.state.showdown
			&& showdown
				.combat
				.as_ref()
				.is_none_or(|combat| combat.damage.is_none())
		{
			return Some(Pending::Awaiting {
				player: showdown.focus,
				decision: Decision::Focus {
					battlefield: showdown.battlefield,
				},
			});
		}
		// rules: combat.resolution. The chain is empty: the combat's next task.
		if self.state.combat_ending.is_some() {
			self.combat_resolution();
			return None;
		}
		let mut staged = staged_fights(self.pool, &self.state);
		// rules: showdown.staged-order. Staged showdowns with no combat come before staged
		// combats (rules 323.11, 323.12).
		let combat = |index: &u8| {
			let contester = self.state.battlefields[*index as usize].contested_by;
			self.state.active_players().any(|player| {
				Some(player) != contester
					&& !units_of_at(
						self.pool,
						&self.state,
						player,
						Location::Battlefield(*index),
					)
					.is_empty()
			})
		};
		if staged.iter().any(|index| !combat(index)) {
			staged.retain(|index| !combat(index));
		}
		match staged.len() {
			0 => Some(Pending::Awaiting {
				player: self.state.turn.player,
				decision: Decision::MainAction,
			}),
			1 => {
				self.start_fight(staged[0]);
				None
			}
			_ => Some(Pending::Awaiting {
				player: self.state.turn.player,
				decision: Decision::ChooseFight {
					battlefields: staged,
				},
			}),
		}
	}

	/// A chain window outside the Main Phase (Beginning, Scoring, Ending): pending triggers go on
	/// the chain and players get priority until it is empty. `None` = the phase may go on.
	pub(crate) fn phase_window(&mut self) -> Option<Pending<Decision>> {
		if let Some(pending) = self.prompt_step() {
			return Some(pending);
		}
		if let Some(pending) = self.flush_triggers() {
			return Some(pending);
		}
		if self.state.winner.is_some() || !self.state.is_closed() {
			return None;
		}
		Some(Pending::Awaiting {
			player: self.state.priority.unwrap_or(self.state.turn.player),
			decision: Decision::Priority,
		})
	}
}
