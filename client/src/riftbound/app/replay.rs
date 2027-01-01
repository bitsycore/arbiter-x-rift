//! Watching a finished game: the History page opens it here, at its start. A timeline on top of
//! the table marks its turns, scores, fights, deaths and end; a click or a drag on it jumps
//! anywhere (dragging scrubs through the game quickly), Play steps on by itself at a chosen
//! speed. The game in progress, if any, waits aside and comes back when the replay is left.

use crate::cardkit::timeline;

use super::*;

/// The timeline's buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplayButton {
	Play,
	Speed,
	Leave,
	/// The track: held and dragged, it scrubs.
	Track,
}

pub use crate::cardkit::timeline::Timeline;

impl App {
	/// Opens `Front.history[index]` to watch; a game in progress waits aside.
	pub fn watch(&mut self, index: usize) {
		if let Some(saved) = self.front.history.get(index).cloned() {
			self.watch_record(&saved.record, 0);
		}
	}

	/// Watches the game whose page shows, from its step `at`; leaving comes back to the page.
	pub fn watch_game(&mut self, at: usize) {
		if let Some(record) = self.front.game.as_ref().map(|game| game.record.clone()) {
			self.watch_record(&record, at);
		}
	}

	fn watch_record(&mut self, record: &crate::riftbound::history::GameRecord, at: usize) {
		let mut session = match Session::replay(self.pool(), record) {
			Ok(session) => session,
			Err(error) => {
				self.front
					.say(format!("This game can't be replayed: {error}"));
				return;
			}
		};
		session.seek(at);
		if self.session.as_ref().is_some_and(|running| {
			running.replay.is_none() && (!running.over() || self.match_goes_on())
		}) {
			self.stashed = self.session.take();
		}
		self.enter(session);
		// Another engine or card pack may replay it differently (its end is checked too:
		// `Replay.ends_apart`).
		let pack = match &self.cards {
			Cards::Pack(catalog) => Some(&catalog.pack.manifest),
			#[cfg(feature = "test-cards")]
			Cards::Test => None,
		};
		if let Some(note) = record.made_apart(pack) {
			self.set_status(&note);
		}
	}

	/// Leaves the replay for the History page; the game that waited aside is resumable again.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn leave_replay(&mut self) {
		self.session = self.stashed.take();
		if let Some(session) = &self.session {
			crate::riftbound::session::set_seat(session.seat);
			crate::riftbound::session::set_opponent(&session.opponent_name);
		}
		self.board = None;
		self.scrub = false;
		if let Cards::Pack(_) = &self.cards {
			self.screen = Screen::Front;
			self.front.resumable = self
				.session
				.as_ref()
				.is_some_and(|session| !session.over() || self.match_goes_on());
			// Back to the page it was opened from.
			let page = match self.front.page {
				crate::riftbound::front::Page::Game => crate::riftbound::front::Page::Game,
				_ => crate::riftbound::front::Page::History,
			};
			self.front.go(page);
		}
	}

	pub fn replaying(&self) -> bool {
		self.session
			.as_ref()
			.is_some_and(|session| session.replay.is_some())
	}

	/// The timeline at the top of the table (desktop and compact), if a replay is open.
	pub fn timeline(&self) -> Option<Timeline> {
		if !self.replaying() {
			return None;
		}
		Some(timeline::lay(self.layout().play))
	}

	/// Goes to where the pointer holds the track, if it does: true when it holds it.
	fn scrub_on(&mut self) -> bool {
		let Some((super::pause::Panel::Replay(ReplayButton::Track), t)) = self.panels.sliding()
		else {
			return false;
		};
		if let Some(session) = &mut self.session {
			let total = session
				.replay
				.as_ref()
				.map_or(0, |replay| replay.journal.len());
			session.seek(timeline::step_at(t, total));
		}
		self.refresh();
		true
	}

	/// A press on the timeline: the track starts a scrub (the track and the buttons are the
	/// kit's: the buttons act when the press is let go on them). True when it was on the
	/// timeline (nothing else gets it).
	pub fn timeline_pressed(&mut self, point: Point, touch: bool) -> bool {
		let Some(timeline) = self.timeline() else {
			return false;
		};
		if !timeline.panel.contains(point) {
			return false;
		}
		self.panels.touch = touch;
		self.panels.press(point);
		if self.scrub_on() {
			self.scrub = true;
			if let Some(replay) = self.session.as_mut().and_then(|s| s.replay.as_mut()) {
				replay.playing = false;
			}
		}
		true
	}

	/// A press let go at `point` on the timeline, on none of its buttons: nothing else
	/// gets it.
	pub(super) fn timeline_click(&self, point: Point) -> bool {
		self.timeline()
			.is_some_and(|timeline| timeline.panel.contains(point))
	}

	/// What a button of the timeline does.
	pub(super) fn replay_press(&mut self, button: ReplayButton) {
		match button {
			ReplayButton::Play => {
				if let Some(session) = &mut self.session {
					session.toggle_play();
				}
			}
			ReplayButton::Speed => {
				if let Some(session) = &mut self.session {
					session.cycle_speed();
				}
			}
			ReplayButton::Leave => self.leave_replay(),
			ReplayButton::Track => {}
		}
	}

	/// Dragging along the track scrubs.
	pub fn timeline_dragged(&mut self) -> bool {
		self.scrub && {
			self.scrub_on();
			true
		}
	}

	/// Space: play or pause; arrows: the previous or next turn.
	pub fn replay_key(&mut self, forward: Option<bool>) {
		let Some(session) = &mut self.session else {
			return;
		};
		let Some(replay) = &session.replay else {
			return;
		};
		match forward {
			None => session.toggle_play(),
			Some(forward) => {
				let to = replay.next_turn(forward);
				session.seek(to);
			}
		}
		self.refresh();
	}

	pub(super) fn draw_timeline(&self, canvas: &Canvas) {
		let (Some(timeline), Some(session)) = (self.timeline(), self.session.as_ref()) else {
			return;
		};
		let Some(replay) = &session.replay else {
			return;
		};
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, &self.painter, &self.panels, self.frame);
		let [mine, theirs] = &session.deck_names;
		let now = timeline::Now {
			at: replay.at,
			total: replay.journal.len(),
			playing: replay.playing,
			speed: replay.speed,
			marks: &replay.marks,
			title: &format!("{mine} against {theirs}"),
			pointer: (!self.scrub).then(|| self.panels.pointer()),
		};
		let hit = super::pause::Panel::Replay;
		let hits = timeline::Hits {
			play: hit(ReplayButton::Play),
			track: hit(ReplayButton::Track),
			speed: hit(ReplayButton::Speed),
			leave: hit(ReplayButton::Leave),
		};
		timeline.draw(&kit, &now, hits);
	}
}
