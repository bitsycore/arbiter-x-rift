//! A bug report: its page opened with the game on the table in it, then sent to the server
//! of online games, which keeps it (`arbiter-x-relay-client`, `Report`).

use super::*;
use crate::riftbound::history::{self, GameRecord};
use crate::riftbound::lan;
use arbiter_x_play::report::From;

impl App {
	/// The game on the table, or the one left there, and whether it is finished. A replay is
	/// the whole game watched, not the part seen.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	fn table_record(&self) -> Option<(GameRecord, bool)> {
		let Cards::Pack(catalog) = &self.cards else {
			return None;
		};
		let Some(session) = &self.session else {
			// Left before the app closed: the game kept on disk.
			let kept = self.front.resumable && self.kickoff.is_none();
			return kept
				.then(|| history::load_current(&catalog.user_dir))
				.flatten()
				.map(|record| (record, false));
		};
		let mut record = GameRecord::snapshot(session)
			.with_pack(&catalog.pack.manifest)
			.with_series(self.series.as_ref());
		if let Some(replay) = &session.replay {
			record.journal.clone_from(&replay.journal);
			// The hash is of the step shown, not of the end.
			record.state_hash = None;
			return Some((record, true));
		}
		Some((record, session.over()))
	}

	/// Opens the bug report's page: from a game, with that game chosen, and Back returns to it.
	/// What was typed before and not sent is still there.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn open_report(&mut self) {
		let table = self.table_record();
		let from_game = matches!(self.screen, Screen::Game);
		if from_game {
			self.open_menu();
		}
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let saves = history::saves(&catalog.user_dir);
		let finished = history::list(&catalog.user_dir);
		self.front.report.opens(table, from_game, saves, finished);
		self.front.go(front::Page::Report);
		self.front.from_game = from_game && self.session.is_some();
		// A finger's keyboard would cover the games: it comes when the field is touched.
		if !self.front.input.touch {
			self.front.set_focus(Some(front::Field::Report));
		}
	}

	/// The report as it is sent: the player's words, the game chosen, and what this program
	/// knows of itself.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(crate) fn report_files(
		&self,
		form: &front::ReportForm,
	) -> Result<Vec<lan::ReportFile>, String> {
		let Cards::Pack(catalog) = &self.cards else {
			return Err("no card pack".into());
		};
		let game = form.game();
		let record = game
			.map(|game| history::exported(&game.record, game.over))
			.transpose()?;
		let mut place = vec![
			("Window", format!("{:.0}x{:.0}", self.width, self.height)),
			("Touch", self.front.input.touch.to_string()),
		];
		if game.is_some_and(|game| game.from == From::Table)
			&& let Some(session) = &self.session
		{
			let decisions = session.game.journal().len();
			place.push(match &session.replay {
				Some(replay) => (
					"Replay",
					format!("step {decisions} of {}", replay.journal.len()),
				),
				None => ("Game", format!("after {decisions} decisions")),
			});
		}
		// The id itself is a secret of this player's: a tag made from it tells them apart.
		let id = lan::player_id(&catalog.user_dir).map(|id| lan::player_tag(&id));
		let settings = &self.front.settings;
		Ok(arbiter_x_table::report::Report {
			game: "riftbound",
			message: &form.text,
			player: (id.as_deref().unwrap_or_default(), settings.nickname.trim()),
			about: &front::about_sections(&self.painter, catalog),
			place: &place,
			settings: &settings.text(),
			record,
		}
		.files())
	}

	/// Sends the report written, once: the answer comes to `report_tick`.
	pub(super) fn send_report(&mut self) {
		let address = self.server();
		let mut form = std::mem::take(&mut self.front.report);
		let left = form.send(address, |form| self.report_files(form));
		self.front.report = form;
		if left {
			self.front.set_focus(None);
		}
	}

	/// The server's answer to the report sent: true when it came. The page says why it was not
	/// taken; what is said elsewhere is on the menus or the table.
	pub(super) fn report_tick(&mut self) -> bool {
		let Some(took) = self.front.report.poll() else {
			return false;
		};
		let front = matches!(self.screen, Screen::Front);
		if took {
			self.report_said("Report sent. Thank you!");
		} else if !front || self.front.page != front::Page::Report {
			let why = self.front.report.trouble.clone();
			self.report_said(&why);
		}
		true
	}

	/// Said where the player is: a toast on the menus, the status line on the table.
	fn report_said(&mut self, text: &str) {
		if matches!(self.screen, Screen::Front) {
			self.front.say(text);
		} else {
			self.set_status(text);
		}
	}
}
