//! Sending answers: a run of choices, a tick on a card, an early mulligan, the status line.

use super::*;

impl App {
	/// Sends choices in order while each is legal; a move whose unit can't go is cancelled.
	pub(super) fn run(&mut self, choices: Vec<Choice>) {
		self.elsewhere_open = false;
		for (position, choice) in choices.into_iter().enumerate() {
			let Some(session) = &mut self.session else {
				return;
			};
			let legal = session.legal();
			if !legal.contains(&choice) {
				if matches!(choice, Choice::SelectMover { .. })
					&& legal.contains(&Choice::CancelMove)
				{
					session.apply(Choice::CancelMove);
					session.status = Some("That unit can't move there now.".into());
				} else if position == 0 {
					session.status = Some("Not possible now.".into());
				}
				break;
			}
			// A drop is its own confirmation: its last answer is sent at once.
			session.pick(choice, true);
		}
		// A move with no other unit that could join goes at once.
		if let Some(session) = &mut self.session
			&& matches!(session.decision(), Some(Decision::SelectMovers { .. }))
			&& session.human_turn()
		{
			let legal = session.legal();
			let more = legal
				.iter()
				.any(|choice| matches!(choice, Choice::SelectMover { .. }));
			if !more && legal.contains(&Choice::ConfirmMove) {
				session.apply(Choice::ConfirmMove);
			}
		}
		self.refresh();
	}

	/// A status line; the same text again shows it for its full time again.
	/// Full control, for this game: every window where you may react stops for you, whatever
	/// Settings say ("Stop to react"); again, and the game passes for you as Settings say.
	pub(crate) fn toggle_full_control(&mut self) {
		use crate::riftbound::session::Stops;
		let usual = self.front.settings.stops;
		let Some(session) = &mut self.session else {
			return;
		};
		let said = if usual == Stops::Always {
			"Every window already stops for you (Settings)"
		} else if session.stops == Stops::Always {
			session.stops = usual;
			"Full control off"
		} else {
			session.stops = Stops::Always;
			"Full control: every window stops for you"
		};
		self.set_status(said);
	}

	pub(super) fn set_status(&mut self, text: &str) {
		if let Some(session) = &mut self.session {
			session.status = Some(text.into());
		}
		self.status_seen = None;
	}

	/// The status line's opacity: 1, then fading over its last moments.
	pub fn status_alpha(&self) -> f32 {
		self.status_seen.as_ref().map_or(1.0, |(_, since)| {
			let left = STATUS_TIME.saturating_sub(since.elapsed()).as_secs_f32();
			(left / STATUS_FADE.as_secs_f32()).clamp(0.0, 1.0)
		})
	}

	/// Sends the mulligan chosen early once you are asked for it. True when it went.
	pub(super) fn send_early_mulligan(&mut self) -> bool {
		let Some(set_aside) = self.early_mulligan.as_ref() else {
			return false;
		};
		let Some(session) = self.session.as_ref() else {
			self.early_mulligan = None;
			return false;
		};
		if session.mulligan_early().is_some() {
			return false;
		}
		let mut wanted = set_aside.clone();
		wanted.sort();
		let choice = session.legal().into_iter().find(|choice| {
			matches!(choice, Choice::Mulligan { set_aside } if {
				let mut offered = set_aside.clone();
				offered.sort();
				offered == wanted
			})
		});
		self.early_mulligan = None;
		match choice {
			Some(choice) => {
				self.send(choice);
				true
			}
			None => {
				self.board = None;
				self.refresh();
				false
			}
		}
	}

	pub(super) fn toggle(&mut self, id: ObjectId) {
		let early = self.session.as_ref().and_then(Session::mulligan_early);
		if let Some(position) = self.checked.iter().position(|checked| *checked == id) {
			self.checked.remove(position);
		} else if let Some(max) = early {
			// Picked before you are asked: as many as the mulligan allows.
			if self.checked.len() >= max as usize {
				self.set_status("No more cards to pick");
				return;
			}
			self.checked.push(id);
		} else {
			self.checked.push(id);
			let allowed = self.board.as_ref().is_some_and(|board| {
				board.legal.iter().any(|choice| {
					matches!(choice, Choice::Mulligan { set_aside } if self.checked.iter().all(|id| set_aside.contains(id)))
				})
			});
			if !allowed {
				self.checked.pop();
				self.set_status("No more cards to pick");
				return;
			}
		}
		self.rebuild();
	}

	/// A legal choice clicked: closing buttons go at once, a play's Cancel drops the picks
	/// held, anything else is a pick (select, then confirm; `row` for a listed answer).
	pub(super) fn choose(&mut self, index: usize, row: bool) {
		self.reveal_away();
		let Some(choice) = self
			.board
			.as_ref()
			.and_then(|board| board.legal.get(index))
			.cloned()
		else {
			return;
		};
		let Some(session) = &mut self.session else {
			return;
		};
		match choice {
			Choice::CancelPlay if session.batch.is_some() => session.cancel_batch(),
			choice if board::is_closing(&choice) => session.apply(choice),
			choice => session.pick(choice, row),
		}
		self.refresh();
	}

	pub(super) fn send(&mut self, choice: Choice) {
		self.reveal_away();
		if let Some(session) = &mut self.session {
			session.apply(choice);
		}
		self.refresh();
	}
}
