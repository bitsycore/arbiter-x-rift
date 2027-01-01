//! What keys and menu buttons do in a game: Escape and Back, Pass, the toggles, a new game.

use super::*;

impl App {
	/// Esc: leave a field or a page, cancel in a game; on the hub, quit (a computer, and Android's Back).
	pub fn escape(&mut self) {
		if self.inspect.take().is_some() {
			return;
		}
		match self.screen {
			// The waiting room closes as its button does: the room, or this player's place.
			Screen::Front if self.front.lobby.is_some() => self.cancel_lan(),
			Screen::Front => {
				if self.front.leave_to_game() {
					self.front_action(FrontAction::Resume);
				} else if !self.front.back()
					&& (crate::platform::CAN_QUIT || cfg!(target_os = "android"))
				{
					// Android's Back on the hub leaves the app, as its apps do.
					self.quit = true;
				}
			}
			Screen::Game if self.pile.is_some() => self.pile = None,
			Screen::Game if self.pause => self.pause = false,
			Screen::Game if self.undo_open => self.undo_open = false,
			// The other player's question about an undo waits for its answer.
			Screen::Game if self.undo_shown() => {}
			Screen::Game if self.chat_open => self.toggle_chat(),
			Screen::Game if self.kickoff.is_some() => self.open_menu(),
			Screen::Game => {
				if !self.back() {
					self.open_pause();
				}
			}
		}
	}

	/// F11: the window fills the screen, or not (kept in the settings).
	pub fn toggle_fullscreen(&mut self) {
		self.fullscreen = !self.fullscreen;
		self.front.settings.fullscreen = self.fullscreen;
		self.save_settings();
	}

	/// Compact layout: opens or closes the log over the board (the tips list closes).
	pub fn toggle_log(&mut self) {
		self.log_open = !self.log_open;
		if self.log_open && self.tips {
			self.tips = false;
		}
		self.rebuild();
	}

	pub fn toggle_tips(&mut self) {
		self.tips = !self.tips;
		if self.tips {
			self.log_open = false;
		}
		self.front.settings.tips = self.tips;
		self.save_settings();
		self.list.reset();
		self.rebuild();
	}

	pub fn toggle_style(&mut self) {
		self.painter.style = match self.painter.style {
			CardStyle::Clean => CardStyle::FullArt,
			CardStyle::FullArt => CardStyle::Clean,
		};
		self.front.settings.card_style = self.painter.style;
		self.save_settings();
		if self.painter.art.is_none() {
			self.set_status("No art pack found: cards stay drawn (see docs/TABLE.md).");
		}
		self.rebuild();
	}

	// ==================
	// MARK: Drag and drop
	// ==================
}

impl App {
	/// Right click, Esc or back: drop the held card, close the popup, else cancel the play or
	/// move in progress. False when there was nothing to cancel.
	pub fn back(&mut self) -> bool {
		if self.pause {
			self.pause = false;
			return true;
		}
		if self.undo_open {
			self.undo_open = false;
			return true;
		}
		if self.inspect.take().is_some() {
			return true;
		}
		if self.drag.take().is_some() || self.popup.take().is_some() || self.pile.take().is_some() {
			self.dropped = None;
			return true;
		}
		if !self.plan.is_empty() {
			self.plan.clear();
			self.rebuild();
			return true;
		}
		// Picks held: the last one is taken back first, then the action.
		if let Some(session) = &mut self.session
			&& session.cancels()
		{
			match session.marks().len() {
				0 => {
					session.cancel_open();
				}
				count => session.unpick(count - 1),
			}
			self.refresh();
			return true;
		}
		// A payment's own Cancel: with what was used to pay it.
		if self.payment_cancels() {
			self.payment_cancel();
			return true;
		}
		let cancel = self.board.as_ref().and_then(|board| {
			board
				.legal
				.iter()
				.find(|choice| matches!(choice, Choice::CancelPlay | Choice::CancelMove))
				.cloned()
		});
		match cancel {
			Some(choice) => {
				self.send(choice);
				true
			}
			None => false,
		}
	}

	/// Space: end the turn or pass, when legal.
	pub fn pass(&mut self) {
		if self.replaying() {
			self.replay_key(None);
			return;
		}
		self.react = None;
		// Picks held: Enter sends them.
		if let Some(session) = &mut self.session
			&& session
				.batch
				.as_ref()
				.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
			self.refresh();
			return;
		}
		let choice = self.board.as_ref().and_then(|board| {
			board
				.legal
				.iter()
				.find(|choice| matches!(choice, Choice::EndTurn | Choice::Pass))
				.cloned()
		});
		if let Some(choice) = choice {
			self.send(choice);
		}
	}

	/// The Undo button: one decision back (`Session::step_back`).
	pub fn step_back(&mut self) {
		if let Some(session) = &mut self.session {
			session.step_back();
		}
		self.refresh();
	}

	/// The Redo button: one decision forward.
	pub fn step_forward(&mut self) {
		if let Some(session) = &mut self.session {
			session.step_forward();
		}
		self.refresh();
	}

	/// The N key: a new game, only once this one is over (it never throws a game away).
	pub fn new_game_key(&mut self) {
		let running = self
			.session
			.as_ref()
			.is_some_and(|session| session.replay.is_none() && !session.over());
		if running && matches!(self.screen, Screen::Game) {
			self.set_status("Leave the game from the Menu first");
		} else {
			self.new_game();
		}
	}

	pub fn new_game(&mut self) {
		self.watch = self.session.as_ref().is_some_and(Session::watched);
		// A match not decided yet goes on with its next game.
		if self
			.series
			.as_ref()
			.is_some_and(|series| series.winner().is_none())
			&& self.session.as_ref().is_some_and(Session::over)
			&& self.dice_roll
		{
			return self.next_game();
		}
		// A new match starts from the decks as they were registered, not as sideboarded.
		if let Some(series) = &mut self.series {
			let registered = series.registered.take();
			*series = kickoff::Series::new(series.best_of);
			if let (Some(decks), Some(session)) = (registered, &mut self.session) {
				session.setup.decks = decks;
			}
		}
		if self.session.as_ref().is_some_and(|session| session.on_lan) {
			// Another game on the network is hosted or joined again from the Play page.
			self.open_menu();
			self.front.lan = true;
			self.front.go(Page::Play);
			return;
		}
		if self.dice_roll
			&& let Some(session) = &self.session
		{
			let (setup, names, bot, seed) = (
				session.setup.clone(),
				session.deck_names.clone(),
				session.bot_kind,
				session.seed + 1,
			);
			if let Err(error) = self.begin(setup, names, bot, seed) {
				self.set_status(&error);
			}
			return;
		}
		self.finish_hidden = false;
		self.saved_game = false;
		self.seen_turn = None;
		if let Some(session) = &mut self.session
			&& let Err(error) = session.restart()
		{
			session.status = Some(error);
		}
		self.apply_settings();
		self.clear_motion();
		self.refresh();
	}

	/// Back to the hub; the game can be resumed from there.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub fn open_menu(&mut self) {
		if let Cards::Pack(catalog) = &self.cards {
			// Left before a game of an online match: the other player is told, and the
			// game kept to come back to the match leads nowhere.
			if self.kickoff.as_ref().is_some_and(kickoff::Kickoff::online)
				&& self.series.as_ref().is_some_and(kickoff::Series::begun)
			{
				self.autosave
					.remove(crate::riftbound::history::current_path(&catalog.user_dir));
			}
			self.kickoff = None;
			self.screen = Screen::Front;
			self.front.resumable = match &self.session {
				Some(session) => !session.over() || self.match_goes_on(),
				// Left before a game began (the dice, the battlefields, sideboarding): the
				// game kept on disk, as after the app closed. A match comes back at the end
				// of its last game.
				None => {
					self.autosave.flush();
					crate::platform::files::read(&crate::riftbound::history::current_path(
						&catalog.user_dir,
					))
					.is_some()
				}
			};
			self.front.go(Page::Hub);
			self.drag = None;
			self.popup = None;
			self.react = None;
		}
	}
}
