//! The running game kept on disk after every change and taken up again at launch, and the
//! games saved at will (`history::saves_dir`): saved from the pause menu, taken up or removed
//! on the History page.

use super::kickoff::Series;
use super::*;

impl App {
	/// Keeps the running game after a change, so closing the app loses nothing; once it ends
	/// it is in the history instead. Not a replay. An online game is kept while its link
	/// stands, with what brings its player back to it (`Kept`): the server holds the seat for
	/// a while, and the other player's game fills what is missing. A game against a person
	/// with no way back to them (the local network, a dead link) is kept as it stands, alone:
	/// taken up again, a bot plays the other seat. Between two games of a match it is the
	/// game that just ended, as against a bot (not without the other player).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn save_running(&self) {
		let (Cards::Pack(catalog), Some(session)) = (&self.cards, &self.session) else {
			return;
		};
		if session.replay.is_some() {
			return;
		}
		let path = crate::riftbound::history::current_path(&catalog.user_dir);
		// Against a person, with nothing that brings them back.
		let gone = session.on_lan
			&& session
				.link
				.as_ref()
				.is_none_or(|link| link.kept().is_none());
		// A game that ended is in the history; one of a match still going is kept with the
		// match, so the next game can be played after the app closed.
		if session.over() && (gone || !self.match_goes_on()) {
			self.autosave.remove(path);
		} else {
			// Serialized on the writer thread, and only if no later change replaced it.
			let record = crate::riftbound::history::GameRecord::snapshot(session)
				.with_pack(&catalog.pack.manifest)
				.with_series(self.series.as_ref().filter(|_| !gone));
			self.autosave
				.write(path, move || serde_json::to_string(&record).ok());
		}
	}

	/// Takes up the game left running when the app closed (true when there was one).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn resume_saved(&mut self) -> bool {
		let Cards::Pack(catalog) = &self.cards else {
			return false;
		};
		let Some(record) = crate::riftbound::history::load_current(&catalog.user_dir) else {
			if self.front.resumable {
				self.front.resumable = false;
				self.front
					.say("The saved game can't be resumed: its file can't be read");
			}
			return false;
		};
		match self.take_up(&record) {
			Ok(()) => true,
			Err(error) => {
				let Cards::Pack(catalog) = &self.cards else {
					return false;
				};
				self.front
					.say(format!("The saved game can't be resumed: {error}"));
				self.autosave
					.remove(crate::riftbound::history::current_path(&catalog.user_dir));
				self.front.resumable = false;
				false
			}
		}
	}

	/// Puts a recorded game back on the table where it stood, with the match it is part of.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	fn take_up(&mut self, record: &crate::riftbound::history::GameRecord) -> Result<(), String> {
		let Cards::Pack(catalog) = &self.cards else {
			return Err("no card pack".into());
		};
		let made_apart = record.made_apart(Some(&catalog.pack.manifest));
		let session = Session::take_up(self.pool(), record, || self.player_id())?;
		if session.online {
			self.front.desk.net = crate::riftbound::lan::Net::Online;
		}
		let moved = record.hash_differs(session.game.state_hash());
		self.kickoff = None;
		self.stashed = None;
		self.series = record.series.clone();
		self.enter(session);
		// Played again with another engine or cards, it may not stand where it was.
		match (moved, made_apart) {
			(true, _) => self.set_status("It no longer stands as it was saved"),
			(false, Some(note)) => self.set_status(&note),
			(false, None) if record.online.is_none() && record.against_person() => {
				self.set_status("A bot plays the other seat now");
			}
			(false, None) => {}
		}
		Ok(())
	}

	/// A match of several games that no one has won yet.
	pub(super) fn match_goes_on(&self) -> bool {
		self.series
			.as_ref()
			.is_some_and(|series| series.winner().is_none())
	}

	/// The running game can be saved: a game of yours against a bot, not ended.
	pub fn can_save_game(&self) -> bool {
		matches!(self.cards, Cards::Pack(_))
			&& self.session.as_ref().is_some_and(|session| {
				session.replay.is_none() && !session.on_lan && !session.over()
			})
	}

	/// The app closes: an online game that is saved is left as a cut connection is, so
	/// the other player waits and Resume finds it again; so is a match between two of its
	/// games, on the end of a game or choosing before the next. (Leaving a game inside the
	/// app tells them at once.)
	pub(super) fn park(&mut self) {
		let between = self.match_goes_on();
		let link = match (&mut self.session, &mut self.kickoff) {
			(Some(session), _) if !session.over() || between => session.link.as_mut(),
			(None, Some(kickoff)) if self.series.as_ref().is_some_and(Series::begun) => {
				kickoff.link.as_mut()
			}
			_ => None,
		};
		if let Some(link) = link
			&& link.kept().is_some()
		{
			link.park();
		}
	}

	/// A game left unfinished for another one is kept for the History page (to take up
	/// later; one that was against a person, with a bot in their seat). False when it could not
	/// be written there: one left running when the app closed then stays where it is.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn keep_unfinished(&mut self) -> bool {
		let Cards::Pack(catalog) = &self.cards else {
			return true;
		};
		let record = match &self.session {
			Some(session) if session.replay.is_some() || session.over() => return true,
			Some(session) => crate::riftbound::history::GameRecord::snapshot(session)
				.with_pack(&catalog.pack.manifest)
				.with_series(self.series.as_ref().filter(|_| !session.on_lan)),
			// None on the table: the one left running when the app closed.
			None => {
				self.autosave.flush();
				match crate::riftbound::history::load_current(&catalog.user_dir) {
					Some(record) if record.won.is_none() => record,
					_ => return true,
				}
			}
		};
		// The other player is told this one left: there is no seat to come back to.
		let record = crate::riftbound::history::GameRecord {
			online: None,
			..record
		};
		if let Err(error) = crate::riftbound::history::save_as(&catalog.user_dir, &record) {
			self.front
				.say(format!("The game you left was not kept: {error}"));
			return false;
		}
		if self.session.is_none() {
			self.autosave
				.remove(crate::riftbound::history::current_path(&catalog.user_dir));
			self.front.resumable = false;
		}
		self.front.saves = crate::riftbound::history::saves(&catalog.user_dir);
		self.front
			.say("The game you left is in History".to_string());
		true
	}

	/// Saves the running game to take up later (the History page lists the saves).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn save_game(&mut self) -> bool {
		if !self.can_save_game() {
			return false;
		}
		let (Cards::Pack(catalog), Some(session)) = (&self.cards, &self.session) else {
			return false;
		};
		let record = crate::riftbound::history::GameRecord::snapshot(session)
			.with_pack(&catalog.pack.manifest)
			.with_series(self.series.as_ref());
		let saved = crate::riftbound::history::save_as(&catalog.user_dir, &record);
		match saved {
			Ok(_) => self.set_status("Game saved: History lists it"),
			Err(error) => self.set_status(&format!("This game was not saved: {error}")),
		}
		true
	}

	/// Takes up the saved game `Front.saves[index]`. The game that was running is kept in
	/// History, so loading never loses one.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn load_save(&mut self, index: usize) {
		let Some(saved) = self.front.saves.get(index).cloned() else {
			return;
		};
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let user_dir = catalog.user_dir.clone();
		// The one left running when the app closed; the one on the table is kept as the
		// other enters (`enter`).
		if self.session.is_none() && !self.keep_unfinished() {
			return;
		}
		if let Err(error) = self.take_up(&saved.record) {
			self.front
				.say(format!("This save can't be taken up: {error}"));
		}
		self.front.saves = crate::riftbound::history::saves(&user_dir);
	}

	/// Hands the player a game of the History page as a file, to send or keep
	/// (`Front.saves[index]` when `saved`, else `Front.history[index]`): a browser downloads
	/// it, a computer writes it in the player's `exports` folder and shows the folder, and
	/// where neither can be done its text goes to the clipboard.
	pub fn export_game(&mut self, saved: bool, index: usize) {
		use crate::riftbound::history;
		let listed = if saved {
			self.front.saves.get(index)
		} else {
			self.front.history.get(index)
		};
		let Some(record) = listed.map(|saved| &saved.record) else {
			return;
		};
		let name = history::export_name(record);
		let said = match history::exported(record, !saved) {
			Ok(text) => {
				let exports = match &self.cards {
					Cards::Pack(catalog) => Some(catalog.user_dir.join("exports")),
					#[cfg(feature = "test-cards")]
					_ => None,
				};
				// A test writes the file and opens no window.
				crate::platform::hand_over(exports.as_deref(), &name, &text, !cfg!(test))
			}
			Err(error) => format!("Not exported: {error}"),
		};
		self.front.say(said);
	}

	/// Takes in a game exported elsewhere (`history::imported`): it is listed on the History
	/// page, with the finished games or the saves.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn import_game(&mut self, text: &str) {
		use crate::riftbound::history;
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let user_dir = catalog.user_dir.clone();
		let kept = history::imported(text)
			.and_then(|(record, finished)| history::keep_import(&user_dir, &record, finished));
		match kept {
			Ok(_) => {
				self.front.history = history::list(&user_dir);
				self.front.saves = history::saves(&user_dir);
				self.front.go(Page::History);
				self.front.say("Game imported");
			}
			Err(error) => self.front.say(format!("Not imported: {error}")),
		}
	}

	/// Import was pressed on the History page: the clipboard's text, once it came, is taken
	/// in as a game. True when it was.
	pub(super) fn poll_game_import(&mut self) -> bool {
		let open = matches!(self.screen, Screen::Front) && self.front.page == Page::History;
		let Some(text) = self.front.game_wanted.poll(open) else {
			return false;
		};
		self.import_game(&text);
		true
	}

	/// Removes the saved game `Front.saves[index]`.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn delete_save(&mut self, index: usize) {
		let Some(saved) = self.front.saves.get(index) else {
			return;
		};
		if let Err(error) = crate::riftbound::history::remove_save(saved) {
			self.front
				.say(format!("This save was not removed: {error}"));
		}
		if let Cards::Pack(catalog) = &self.cards {
			self.front.saves = crate::riftbound::history::saves(&catalog.user_dir);
		}
	}

	/// Waits until the running game is written (leaving the app, tests).
	pub fn flush_saves(&self) {
		self.autosave.flush();
	}

	/// Keeps the game that just ended in the history (with a card pack: beside the decks).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn keep_game(&mut self) {
		self.saved_game = true;
		let (Cards::Pack(catalog), Some(session)) = (&self.cards, &self.session) else {
			return;
		};
		let Some(record) = crate::riftbound::history::GameRecord::of(session).map(|record| {
			record
				.with_pack(&catalog.pack.manifest)
				.with_series(self.series.as_ref())
		}) else {
			return;
		};
		if let Err(error) = crate::riftbound::history::save(&catalog.user_dir, &record)
			&& let Some(session) = &mut self.session
		{
			session.status = Some(format!("This game was not kept: {error}"));
		}
		self.count_game(record);
	}
}

impl Drop for App {
	fn drop(&mut self) {
		self.park();
	}
}
