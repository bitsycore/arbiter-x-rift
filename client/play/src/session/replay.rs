//! A game played again from its record: a saved game taken up, a replay with its marks,
//! seeking, speed.

use super::*;
use arbiter_x_play::journal;

pub use arbiter_x_play::replay::policy as replay_policy;
pub use arbiter_x_play::timeline::{Mark, MarkKind};

/// A finished game being watched.
pub type Replay = arbiter_x_play::replay::Replay<Choice>;

impl Session {
	/// Takes up a game left running (`history::current_path`): its decisions are played again
	/// from its setup and seed, quietly, and it goes on in its seat against a bot of the same
	/// kind.
	pub fn restore(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
	) -> Result<Session, String> {
		Session::restore_facing(pool, record, "Opponent")
	}

	/// A recorded game where it stood, read from its seat, the other player called `name`.
	pub(crate) fn restore_facing(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
		name: &str,
	) -> Result<Session, String> {
		let seat = PlayerId(record.seat.min(1));
		seated(seat, name, || {
			let mut session = Session::played_again(pool, record)?;
			session.seat = seat;
			session.opponent_name = name.into();
			Ok(session)
		})
	}

	fn played_again(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
	) -> Result<Session, String> {
		let bot_kind = BotKind::labeled(&record.bot);
		let mut session = Session::new(
			pool,
			record.setup.clone(),
			record.seed,
			bot_kind,
			record.deck_names.clone(),
		)?;
		for (index, entry) in record.journal.iter().enumerate() {
			journal::apply(&mut session.game, entry)
				.map_err(|error| format!("step {}: {error}", index + 1))?;
		}
		session.reread(false);
		Ok(session)
	}

	/// Opens a finished game to watch, at its start; reads every step once for the timeline.
	pub fn replay(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
	) -> Result<Session, String> {
		let named = record.bot != LAN_OPPONENT && BotKind::named(&record.bot).is_none();
		let opponent_name = if named {
			record.bot.clone()
		} else {
			"Opponent".to_string()
		};
		let seat = PlayerId(record.seat.min(1));
		seated(seat, &opponent_name, || {
			let mut session = Session::watched_again(pool, record)?;
			session.seat = seat;
			session.opponent_name = opponent_name.clone();
			session.on_lan = named || record.bot == LAN_OPPONENT;
			Ok(session)
		})
	}

	fn watched_again(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
	) -> Result<Session, String> {
		let bot_kind = BotKind::labeled(&record.bot);
		let mut session = Session::new(
			pool.clone(),
			record.setup.clone(),
			record.seed,
			bot_kind,
			record.deck_names.clone(),
		)?;
		session.game = arbiter_x_kernel_rift::new_game(
			record.setup.clone(),
			pool,
			record.seed,
			replay_policy(),
		)
		.map_err(|error| error.to_string())?;
		let mut marks = Vec::new();
		let mut seen = 0;
		for (index, entry) in record.journal.iter().enumerate() {
			journal::apply(&mut session.game, entry)
				.map_err(|error| format!("step {}: {error}", index + 1))?;
			session.mark(&mut marks, seen, index + 1);
			seen = session.game.log().len();
		}
		let ends_apart = record.hash_differs(session.game.state_hash());
		session.replay = Some(Replay::played(record.journal.clone(), marks, ends_apart));
		session.seek(0);
		Ok(session)
	}

	/// The timeline marks for the events from `from` in the log, after `at` steps.
	pub(super) fn mark(&self, marks: &mut Vec<Mark>, from: usize, at: usize) {
		use arbiter_x_kernel_rift::Event;
		let viewer = self.viewer();
		let events = self.game.events_for(&self.game.log()[from..], viewer);
		let narrator = Narrator::new(&self.pool, self.game.state(), viewer);
		let said = |event: &Event| {
			narrator
				.event(event)
				.map(|line| personal(&plain(&line.text)))
				.unwrap_or_default()
		};
		let mut kills = Vec::new();
		let mut fight = false;
		for event in &events {
			let (kind, mine) = match event {
				Event::TurnStarted { player, number } => {
					marks.push(Mark {
						at,
						kind: MarkKind::Turn,
						mine: Some(*player == me()),
						label: format!(
							"Turn {number} · {}",
							if *player == me() {
								"You".to_string()
							} else {
								opponent()
							}
						),
					});
					continue;
				}
				Event::PointsGained { player, .. } => (MarkKind::Score, Some(*player == me())),
				Event::GameWon { player } => (MarkKind::End, Some(*player == me())),
				Event::ShowdownStarted { .. } | Event::CombatStarted { .. } if !fight => {
					fight = true;
					(MarkKind::Fight, None)
				}
				Event::UnitKilled { .. } => {
					kills.push(said(event));
					continue;
				}
				_ => continue,
			};
			marks.push(Mark {
				at,
				kind,
				mine,
				label: said(event),
			});
		}
		if !kills.is_empty() {
			let label = if kills.len() == 1 {
				kills.remove(0)
			} else {
				format!("{} units die.", kills.len())
			};
			marks.push(Mark {
				at,
				kind: MarkKind::Kill,
				mine: None,
				label,
			});
		}
	}

	/// Moves the replay to after `at` steps: forward by applying them, back by an undo jump.
	pub fn seek(&mut self, at: usize) {
		let Some(replay) = self.replay.as_mut() else {
			return;
		};
		let at = at.min(replay.journal.len());
		if at == replay.at {
			return;
		}
		if at < replay.at {
			let again = || {
				let (setup, pool) = (self.setup.clone(), self.pool.clone());
				arbiter_x_kernel_rift::new_game(setup, pool, self.seed, replay_policy())
					.map_err(|error| error.to_string())
			};
			if let Err(error) = replay.back(&mut self.game, at, again) {
				self.status = Some(format!("Replay failed: {error}"));
				return;
			}
			self.log.clear();
			self.narrated = 0;
		}
		while replay.at < at {
			if let Err(error) = replay.forward(&mut self.game) {
				self.status = Some(format!("Replay stopped: {error}"));
				break;
			}
		}
		if replay.ended() && replay.ends_apart {
			self.status = Some("This replay ends differently than the game did".into());
		}
		self.after_change();
	}

	pub(super) fn replay_tick(&mut self, hold: bool) -> bool {
		let Some(replay) = self.replay.as_mut() else {
			return false;
		};
		let Some(to) = replay.due(self.bot_delay, hold) else {
			return false;
		};
		self.seek(to);
		true
	}

	/// Starts or stops the replay playing (from the start again when it had ended).
	pub fn toggle_play(&mut self) {
		let Some(replay) = self.replay.as_mut() else {
			return;
		};
		if replay.toggle() {
			self.seek(0);
		}
	}

	/// The next speed, after the last one the first.
	pub fn cycle_speed(&mut self) {
		if let Some(replay) = self.replay.as_mut() {
			replay.cycle_speed();
		}
	}
}
