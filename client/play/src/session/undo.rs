//! Undo and Redo: one step back or forward, the timeline of decisions, undo agreed on the
//! local network, a payment canceled.

use super::*;
use arbiter_x_play::undo::last_choice;

/// An undo of a game with someone: both games go back together, so the other player agrees first.
pub use arbiter_x_play::lockstep::UndoAsk;

/// A row of the undo timeline: a decision, whose it was, and whether undo took it back
/// (Redo plays it again).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
	/// Its journal entry (undo goes back to before it); for an undone one, its place in Redo.
	pub entry: usize,
	pub label: String,
	pub mine: bool,
	pub undone: bool,
	/// The turn it was made in (0 for one taken back: it is no longer in the game).
	pub turn: u32,
}

/// After an Undo or Redo step, how long the bot and your automatic pass wait, so that the
/// button can be pressed again to go further.
pub const STEP_HOLD: Duration = Duration::from_millis(1000);

impl Session {
	/// An Undo or Redo step was just taken: the bot and the automatic pass wait (not when the
	/// bot plays without a delay: tests, a game watched).
	pub fn holding_step(&self) -> bool {
		!self.bot_delay.is_zero() && self.stepped.is_some_and(|at| at.elapsed() < STEP_HOLD)
	}

	/// Undo, one step: the last decision is taken back, yours or the bot's, and nothing
	/// automatic follows for `STEP_HOLD`. Picks not confirmed yet are dropped first; on the
	/// local network it asks to go back to your last decision.
	pub fn step_back(&mut self) {
		if self.batch.is_some() || self.link.is_some() {
			self.undo();
			return;
		}
		if self.over() || self.stopped() {
			return;
		}
		let Some(to_entry) = last_choice(&self.game, None) else {
			self.status = Some("Nothing to undo.".into());
			return;
		};
		self.undo_to(to_entry, "Undone.");
		self.stepped = Some(Instant::now());
	}

	/// Redo, one step: the next decision undo took back is played again.
	pub fn step_forward(&mut self) {
		if !self.can_redo() {
			self.status = Some("Nothing to redo.".into());
			return;
		}
		match self.redo.forward(&mut self.game) {
			Ok(Some(_)) => {}
			Ok(None) => {
				self.status = Some("Nothing to redo.".into());
				return;
			}
			Err(error) => self.status = Some(format!("Redo stopped: {error}")),
		}
		self.last_bot_action = Instant::now();
		self.stepped = Some(Instant::now());
		self.after_change();
	}

	/// Whether there is a decision of the human to go back to (the game is not over).
	/// Whether the game has ended (a finished game is not offered to resume: it is in History).
	pub fn over(&self) -> bool {
		matches!(self.game.pending(), Pending::GameOver { .. })
	}

	pub fn can_undo(&self) -> bool {
		self.batch.is_some()
			|| (self.link.is_none() || self.undo_ask.is_none())
				&& self.replay.is_none()
				&& !self.over()
				&& !self.stopped()
				&& if self.link.is_some() {
					last_choice(&self.game, Some(me())).is_some()
				} else {
					last_choice(&self.game, None).is_some()
				}
	}
}

impl Session {
	pub fn can_redo(&self) -> bool {
		self.link.is_none() && !self.stopped() && !self.redo.is_empty()
	}

	/// Plays again what the last undo took back: the human's decision and the moves after it,
	/// up to the human's next decision.
	pub fn redo(&mut self) {
		if !self.can_redo() {
			self.status = Some("Nothing to redo.".into());
			return;
		}
		loop {
			if let Err(error) = self.redo.forward(&mut self.game) {
				self.status = Some(format!("Redo stopped: {error}"));
			}
			if self.redo.next().is_none_or(|(player, _)| player == me()) {
				break;
			}
		}
		self.last_bot_action = Instant::now();
		self.after_change();
	}

	/// Undoes back to the human's last decision (bot moves after it too).
	/// The human's choice that started what is being paid for: the play, the ability or the
	/// Hide; for a trigger's cost or one paid while resolving, the "yes" just given to it
	/// (never an older action: Cancel takes back what is being paid, nothing before it). A
	/// taxed move and a play an effect started have none: the rules' own Cancel is theirs.
	pub fn payment_start(&self) -> Option<usize> {
		use arbiter_x_kernel_rift::state::{PaidAction, Prompt};
		let journal = self.game.journal();
		let range = self.game.undo_range();
		let Some(Prompt::Pay(payment)) = &self.game.state().prompt else {
			return None;
		};
		// Whether the "yes" to a cost is what is looked for (else the action's own start).
		let answered = match &payment.action {
			PaidAction::Play(draft) if draft.by_effect.is_some() => return None,
			PaidAction::Move(_) => return None,
			PaidAction::Trigger { .. } | PaidAction::Resolving { .. } => true,
			_ => false,
		};
		// Never the ability that adds used since (a Seal, a Gold): it goes back with the rest.
		let starts = |choice: &Choice| match (&payment.action, choice) {
			(PaidAction::Play(_), Choice::Play { .. })
			| (PaidAction::Hide { .. }, Choice::Hide { .. }) => true,
			(
				PaidAction::Activate { source, index, .. },
				Choice::Activate {
					source: from,
					index: nth,
					..
				},
			) => source == from && index == nth,
			_ => false,
		};
		for (index, entry) in journal.iter().enumerate().rev() {
			if !range.contains(&index) {
				break;
			}
			let JournalEntry::Choice { player, choice } = entry else {
				continue;
			};
			if *player != me() {
				continue;
			}
			match choice {
				Choice::Use if answered => return Some(index),
				_ if !answered && starts(choice) => return Some(index),
				// Since that yes: what it chose, the passes that let it resolve, and what was
				// added to pay it (a Seal, a Gold).
				Choice::Activate { .. }
				| Choice::PayPower { .. }
				| Choice::Pass
				| Choice::Target { .. }
				| Choice::NoTarget
				| Choice::Destination { .. }
				| Choice::Player { .. }
				| Choice::Mode { .. }
					if answered => {}
				_ if answered => return None,
				_ => {}
			}
		}
		None
	}

	pub fn can_cancel_payment(&self) -> bool {
		self.link.is_none() && !self.stopped() && self.payment_start().is_some()
	}

	/// Gives up a Power payment: back to before the card was played or the ability used.
	pub fn cancel_payment(&mut self) {
		match self.payment_start() {
			Some(to_entry) => {
				self.undo_to(to_entry, "Payment canceled.");
			}
			None => self.status = Some("Nothing to cancel.".into()),
		}
	}

	pub fn undo(&mut self) {
		// Picks not confirmed yet are taken back first (also on the local network: never sent).
		if self.batch.is_some() {
			self.cancel_batch();
			return;
		}
		let Some(to_entry) = last_choice(&self.game, Some(me())) else {
			self.status = Some("Nothing to undo.".into());
			return;
		};
		self.go_back(to_entry);
	}

	/// Goes back to before the decision at journal entry `to`; on the local network, asks the
	/// other player first (`UndoAsk`).
	pub fn go_back(&mut self, to: usize) {
		if self.batch.is_some() {
			self.cancel_batch();
		}
		if self.over() || self.syncing || self.stopped() || !self.game.undo_range().contains(&to) {
			return;
		}
		let Some(link) = &mut self.link else {
			self.undo_to(to, "Undone.");
			return;
		};
		if self.undo_ask.is_some() {
			return;
		}
		link.send(&crate::lan::Message::UndoAsk {
			to,
			at: self.game.journal().len(),
		});
		self.undo_ask = Some(UndoAsk::Mine { to });
		self.status = Some(format!("Asked {} to undo.", self.opponent_name));
		self.revision += 1;
	}

	/// Plays again the first `count` decisions of yours that undo took back.
	pub fn go_forward(&mut self, count: usize) {
		for _ in 0..count {
			if !self.can_redo() {
				break;
			}
			self.redo();
		}
	}

	/// You asked for an undo and wait for the other player's answer.
	pub fn waiting_undo(&self) -> bool {
		matches!(self.undo_ask, Some(UndoAsk::Mine { .. }))
	}

	/// The other player asked for an undo: the journal entry it goes back to.
	pub fn undo_asked(&self) -> Option<usize> {
		match self.undo_ask {
			Some(UndoAsk::Theirs { to }) => Some(to),
			_ => None,
		}
	}

	/// Answers the other player's undo: yes goes back (picks not sent are dropped first), no
	/// leaves the game as it is. They are told whether it was undone: a yes to a step this
	/// game cannot go back to is a no.
	pub fn answer_undo(&mut self, yes: bool) {
		let Some(to) = self.undo_asked() else {
			return;
		};
		self.undo_ask = None;
		let undone = yes && {
			if self.batch.is_some() {
				self.cancel_batch();
			}
			self.undo_to(to, "Undone.")
		};
		if !yes {
			self.status = Some("Undo refused.".into());
			self.revision += 1;
		}
		let hash = self.game.state_hash();
		if let Some(link) = &mut self.link {
			link.send(&crate::lan::Message::UndoAnswer {
				yes: undone,
				to,
				hash,
			});
		}
	}

	/// A choice of yours while the other player's undo waits says no to it.
	pub(super) fn refuse_undo(&mut self) {
		if self.undo_asked().is_some() {
			self.answer_undo(false);
		}
	}
}

impl Session {
	pub(super) fn note_label(&mut self, choice: &Choice) {
		let at = self.game.journal().len();
		let label = self.label(choice);
		self.labels.retain(|entry, _| *entry < at);
		self.labels.insert(at, label);
	}

	/// A journal entry's decision in words (kept when it was made, else worded now).
	pub(super) fn step_label(&self, entry: usize, player: PlayerId, choice: &Choice) -> String {
		let label = self
			.labels
			.get(&entry)
			.cloned()
			.unwrap_or_else(|| self.label(choice));
		if player == me() {
			label
		} else {
			format!("{}: {label}", self.opponent_name)
		}
	}

	/// The undo timeline, newest first: the decisions undo took back (Redo plays them again;
	/// yours only), then the decisions still in the game that undo can reach, both players'.
	/// Your passes are listed (each was a chance to react: going back before one lets you
	/// react), the other player's are left out. Each with its turn: the turns ended after it
	/// are counted back from the one being played.
	pub fn timeline(&self) -> Vec<Step> {
		let mut steps = Vec::new();
		if self.link.is_none() {
			let mut mine = 0;
			for (player, choice) in self.redo.choices() {
				if player == me() {
					mine += 1;
					steps.push(Step {
						entry: mine,
						// What a pass let through is no longer known once taken back.
						label: if *choice == Choice::Pass {
							"Pass".into()
						} else {
							self.label(choice)
						},
						mine: true,
						undone: true,
						turn: 0,
					});
				}
			}
			steps.reverse();
		}
		let range = self.game.undo_range();
		// A decision's turn: the turns ended from it on (its own "End turn" included) are
		// counted back from the last turn that ended, which is the one being played while
		// the player who ended it is still the turn's player.
		let now = self.game.state().turn.number;
		let last_ended = self
			.game
			.journal()
			.iter()
			.rev()
			.find_map(|entry| match entry {
				JournalEntry::Choice {
					player,
					choice: Choice::EndTurn,
				} => Some(*player),
				_ => None,
			});
		let still = u32::from(last_ended == Some(self.game.state().turn.player));
		let mut ended = 0;
		let kept = self
			.game
			.journal()
			.iter()
			.enumerate()
			.rev()
			.take_while(|(index, _)| range.contains(index))
			.filter_map(|(index, entry)| {
				let JournalEntry::Choice { player, choice } = entry else {
					return None;
				};
				if *choice == Choice::EndTurn {
					ended += 1;
				}
				let turn = match ended {
					0 => now,
					ended => (now + still).saturating_sub(ended),
				};
				(*choice != Choice::Pass || *player == me()).then(|| Step {
					entry: index,
					label: self.step_label(index, *player, choice),
					mine: *player == me(),
					undone: false,
					turn,
				})
			});
		steps.extend(kept);
		steps
	}

	/// What going back to `to` takes back, newest first (passes left out): the other player's
	/// undo question lists it.
	pub fn taken_back(&self, to: usize) -> Vec<Step> {
		self.timeline()
			.into_iter()
			.filter(|step| !step.undone && step.entry >= to)
			.collect()
	}

	/// Goes back to the journal entry `to_entry` and says `done`, or why not. True when the
	/// game went back.
	pub(super) fn undo_to(&mut self, to_entry: usize, done: &str) -> bool {
		if to_entry > self.game.journal().len() {
			self.status = Some("Undo refused.".into());
			self.revision += 1;
			return false;
		}
		let by = self.deciding().unwrap_or(me());
		let back = self.redo.back(&mut self.game, by, to_entry);
		let undone = back.is_ok();
		self.status = Some(match back {
			Ok(()) => done.into(),
			Err(error) => format!("Undo refused: {error}"),
		});
		self.reread(true);
		undone
	}
}
