//! A game on the local network: the other player's choices arriving, and falling out of
//! step.

use super::*;

use arbiter_x_play::lockstep::{self, Beside, undo_fits};

impl Session {
	/// Takes what the other player sent: their choices and concession, or the end of the
	/// link (they left: you win; this side's connection lost for good, or the two games out
	/// of step: the game stops, and nobody wins). True if something moved.
	pub(super) fn remote_tick(&mut self) -> bool {
		let Some(link) = &mut self.link else {
			return false;
		};
		let message = link.poll();
		let reset = link.take_reset();
		let lost = link.lost.clone();
		let (standing, left, apart) = (link.standing(), link.other_left(), link.went_apart());
		let them = them();
		if reset && lost.is_none() {
			self.sync_start();
			if message.is_none() {
				return true;
			}
		}
		// Online, a cut connection is waited for: the table says who is coming back.
		if standing != self.standing && lost.is_none() && !self.over() {
			use crate::lan::Standing;
			self.status = Some(match standing {
				Standing::Rejoining => "Connection lost: coming back to the game…".to_string(),
				Standing::Away => format!(
					"{} lost the connection: waiting for them to come back…",
					self.opponent_name
				),
				Standing::Up => "Connected again: the game goes on.".to_string(),
			});
			self.standing = standing;
			self.revision += 1;
			if message.is_none() {
				return true;
			}
		}
		match message {
			Some(crate::lan::Message::Choice { at, choice, hash }) => {
				let journal = self.game.journal().len();
				// They made a choice: an undo they were asked about is refused (they say so
				// first), and nothing they asked can still be pending.
				if matches!(self.undo_ask, Some(UndoAsk::Theirs { .. })) {
					self.undo_ask = None;
				}
				// Worded only once it is known to be an answer to what is asked.
				if at == journal && self.game.legal_choices(them).contains(&choice) {
					self.note_label(&choice);
				}
				match lockstep::hear(&mut self.game, them, (at, choice.clone(), hash)) {
					Ok(_) => {
						self.undo_refused.clear();
						self.redo.follow(them, &choice);
					}
					Err(why) => self.out_of_step(&why),
				}
			}
			Some(crate::lan::Message::Concede) => {
				let _ = self.game.concede(them);
			}
			Some(crate::lan::Message::UndoAsk { to, at }) => {
				// Asked at the step this game shows them (picks not sent yet don't count): kept
				// for an answer; anything else crossed a choice on the way and is refused.
				let shown = self
					.batch
					.as_ref()
					.map_or(self.game.journal().len(), |batch| batch.from);
				let floor = self.game.undo_range().start;
				if undo_fits(to, at, shown, floor) && self.undo_ask.is_none() && !self.over() {
					self.undo_ask = Some(UndoAsk::Theirs { to });
				} else if self.undo_refused.answers()
					&& let Some(link) = &mut self.link
				{
					link.send(&crate::lan::Message::UndoAnswer {
						yes: false,
						to,
						hash: 0,
					});
				}
				return true;
			}
			Some(crate::lan::Message::UndoAnswer { yes, to, hash }) => {
				if self.undo_ask != Some(UndoAsk::Mine { to }) {
					return false;
				}
				self.undo_ask = None;
				if !yes {
					self.status = Some(format!("{} said no to the undo.", self.opponent_name));
					self.revision += 1;
					return true;
				}
				self.undo_to(to, "Undone.");
				if self.game.state_hash() != hash {
					self.out_of_step("the undo left the two games apart");
				}
				return true;
			}
			Some(crate::lan::Message::Battlefield { card }) => {
				self.early_battlefield = Some(card);
			}
			Some(crate::lan::Message::Chat { text }) => {
				return self.chat.hear(&text);
			}
			Some(crate::lan::Message::Sync { game, len, hash }) => {
				if !self.syncing {
					return false;
				}
				if game != self.seed {
					// They wait at the next game of the match, this one over for both.
					if self.over() && game == self.seed.wrapping_add(1) && len == 0 {
						self.synced();
					} else {
						self.out_of_step("the other player is at another game of the match");
						self.after_change();
					}
					return true;
				}
				let fresh = || self.at_its_start();
				match lockstep::compare(&self.game, (len, hash), fresh) {
					// What is missing comes next (`History`).
					Ok(Beside::Ahead) => return false,
					Ok(Beside::Behind) => self.send_history(len),
					// Who takes a seat waits for a word, in a game nobody has played yet too.
					Ok(Beside::Same) if self.seating => self.send_history(len),
					Ok(Beside::Same) => {}
					Err(why) => {
						self.out_of_step(&why);
						self.after_change();
						return true;
					}
				}
				self.synced();
				return true;
			}
			Some(crate::lan::Message::History {
				from,
				entries,
				hash,
			}) => {
				if let Err(why) = self.take_history(from, &entries, hash) {
					self.out_of_step(&why);
				}
			}
			Some(_) => return false,
			None => {
				let Some(reason) = lost else {
					return false;
				};
				if self.over() {
					// A match taken up between two games, and nobody there.
					if !self.syncing {
						return false;
					}
					self.status = Some(format!("This match can't be taken up again ({reason})."));
					self.link = None;
					self.syncing = false;
					self.revision += 1;
					return true;
				}
				if apart {
					// Their game stopped out of step: this one stops the same way.
					self.out_of_step("the other game said so");
				} else if left {
					let _ = self.game.concede(them);
					self.status = Some(format!("The opponent left ({reason}): you win."));
				} else if self.syncing {
					self.status = Some(format!("This game can't be taken up again ({reason})."));
					self.revision += 1;
				} else {
					self.status = Some(format!(
						"The connection was lost ({reason}): the game can't go on."
					));
					self.revision += 1;
				}
				self.link = None;
				self.undo_ask = None;
				self.syncing = false;
			}
		}
		self.last_bot_action = Instant::now();
		self.after_change();
		true
	}

	/// The two clients no longer agree: the other is told so (which is not leaving: its game
	/// stops the same way), the link is let go, and a note says so (the game can still be
	/// left or conceded; nobody wins it).
	pub(super) fn out_of_step(&mut self, why: &str) {
		self.status = Some(format!(
			"The games went out of step ({why}); the game stops."
		));
		if let Some(mut link) = self.link.take() {
			link.apart();
		}
		self.undo_ask = None;
		self.syncing = false;
	}

	/// This game with nothing played.
	fn at_its_start(&self) -> Option<Game> {
		let (setup, pool) = (self.setup.clone(), self.pool.clone());
		arbiter_x_kernel_rift::new_game(setup, pool, self.seed, Policy::solo()).ok()
	}

	/// One of the two came back from a saved game, which may lack the last choices or hold
	/// some the other never got: each says where its game is. Picks not sent yet are
	/// dropped (the other game never saw them), and nothing is played until both stand the
	/// same.
	fn sync_start(&mut self) {
		if let Some(batch) = self.batch.take()
			&& !batch.applied.is_empty()
		{
			self.rewind(batch.from);
		}
		self.undo_ask = None;
		// Their battlefield for the next game is chosen again.
		self.early_battlefield = None;
		self.syncing = true;
		self.status = Some(format!("Catching up with {}…", self.opponent_name));
		self.revision += 1;
		let (game, len, hash) = (self.seed, self.game.journal().len(), self.game.state_hash());
		if let Some(link) = &mut self.link {
			link.send(&crate::lan::Message::Sync { game, len, hash });
		}
	}

	/// The two games stand the same: the game goes on.
	fn synced(&mut self) {
		self.syncing = false;
		self.seating = false;
		self.restored = false;
		self.status = Some(if self.over() {
			format!("Back in the match with {}.", self.opponent_name)
		} else {
			"Back in step: the game goes on.".into()
		});
		self.revision += 1;
	}

	/// Sends the other player the journal from entry `from`, in parts that fit a frame.
	fn send_history(&mut self, from: usize) {
		let Some(link) = &mut self.link else {
			return;
		};
		for (from, entries, hash) in lockstep::parts(&self.game, from) {
			link.send(&crate::lan::Message::History {
				from,
				entries,
				hash,
			});
		}
	}

	/// Plays the entries the other player's game has and this one lacks. Only a player who
	/// took a seat in the host's game (`take_seat`) is told choices of its own seat: anyone
	/// else is told theirs by nobody, a game back from its own save too (what the other
	/// player says this one chose is not believed).
	fn take_history(
		&mut self,
		from: usize,
		entries: &[JournalEntry<Choice>],
		hash: Option<u64>,
	) -> Result<(), String> {
		if !self.syncing {
			return Err("a catch-up that was not asked".into());
		}
		let mine = (!self.restored).then(me);
		lockstep::catch_up(&mut self.game, mine, (from, entries), hash)?;
		if hash.is_some() {
			self.reread(false);
			self.synced();
		}
		Ok(())
	}

	/// Puts a recorded game back where it stood, in its seat: against a bot, or online, where
	/// the server is asked for the seat this player (`id`, `lan::player_id`) left. A game that
	/// can't be put back leaves the seat and the opponent's name of this thread as they were.
	pub fn take_up(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
		id: impl FnOnce() -> Result<String, String>,
	) -> Result<Session, String> {
		match &record.online {
			Some(kept) => id()
				.and_then(|id| crate::lan::Link::back(kept, &id))
				.and_then(|link| Session::restore_online(pool, record, link)),
			None => Session::restore(pool, record),
		}
	}

	/// Takes up an online game from its save (`record.online`): the game is played again
	/// as `restore` does, and `link` asks for its seat back. Nothing is played until the
	/// two games stand the same.
	pub fn restore_online(
		pool: Arc<CardPool>,
		record: &crate::history::GameRecord,
		link: crate::lan::Link,
	) -> Result<Session, String> {
		let name = if record.bot == LAN_OPPONENT {
			"Opponent"
		} else {
			&record.bot
		};
		let mut session = Session::restore_facing(pool, record, name)?;
		session.link = Some(link);
		session.on_lan = true;
		session.online = true;
		session.bot_delay = Duration::ZERO;
		session.standing = crate::lan::Standing::Rejoining;
		session.syncing = true;
		session.status = Some(format!(
			"Coming back to the game with {}…",
			session.opponent_name
		));
		Ok(session)
	}

	/// A person takes the other seat of this game, taken up from a save: `link` is theirs.
	/// Nothing is played until they have its choices so far and both stand the same (they
	/// ask: `take_seat`).
	pub fn host_saved(&mut self, link: crate::lan::Link, opponent_name: String) {
		set_opponent(&opponent_name);
		self.online = link.kept().is_some();
		self.link = Some(link);
		self.on_lan = true;
		self.bot_delay = Duration::ZERO;
		self.syncing = true;
		self.seating = true;
		self.status = Some(format!("{opponent_name} is catching up with the game…"));
		self.opponent_name = opponent_name;
		self.revision += 1;
	}

	/// This player takes a seat in a game under way (the host's save), its own game still
	/// at the start: the host is asked for every choice so far, this seat's included.
	pub fn take_seat(&mut self) {
		self.restored = true;
		self.sync_start();
	}
}

#[cfg(all(test, feature = "test-cards", not(target_arch = "wasm32")))]
mod tests {
	use super::*;
	use arbiter_x_play::chat::LINES;
	use arbiter_x_play::lockstep::ENTRIES;

	use crate::lan::{Host, Join, Link, test_server_with};
	use std::sync::atomic::Ordering;

	/// The state `session` had after its first `len` entries.
	fn hash_at(session: &Session, len: usize) -> Option<u64> {
		lockstep::hash_at(session.at_its_start()?, session.game.journal(), len)
	}

	const HOST_ID: &str = "000102030405060708090a0b0c0d0e0f";
	const GUEST_ID: &str = "f0e0d0c0b0a090807060504030201000";

	/// Two links of one online game, the host's first, on a server that waits `away` for a
	/// player who dropped.
	fn links(away: Duration) -> (Link, Link) {
		// These players answer as fast as the machine goes, far past the frames a person's
		// game sends: the server's rate limit has its own test (`relay/server/tests/relay.rs`).
		let address = test_server_with(arbiter_x_relay_client::Limits {
			away_time: away,
			frames_per_second: 100_000,
			..arbiter_x_relay_client::Limits::default()
		});
		let mut host = Host::online(&address, HOST_ID, &Default::default()).unwrap();
		let started = std::time::Instant::now();
		let patient = move || {
			assert!(started.elapsed() < Duration::from_secs(10), "never met");
			std::thread::sleep(Duration::from_millis(5));
		};
		while host.code.is_empty() {
			assert!(host.poll().is_none());
			patient();
		}
		let mut join = Join::online(&address, &host.code, GUEST_ID, "").unwrap();
		let (mut hosted, mut guest) = (None, None);
		while hosted.is_none() || guest.is_none() {
			if hosted.is_none() {
				hosted = host.poll().map(Result::unwrap);
			}
			if guest.is_none() {
				guest = join.poll().map(Result::unwrap);
			}
			patient();
		}
		(hosted.unwrap(), guest.unwrap())
	}

	/// The game of the player at `seat`, on this thread (a seat is its thread's).
	fn seated(seat: u8, link: Link) -> Session {
		let deck = arbiter_x_kernel_rift::mixed_test_deck();
		let mut setup = GameSetup {
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: arbiter_x_kernel_rift::TestOverrides::default(),
			ask_single: vec![PlayerId(0), PlayerId(1)],
		};
		setup.overrides.first_player = Some(PlayerId(0));
		Session::lan(
			Arc::new(CardPool::test_pool()),
			setup,
			17,
			PlayerId(seat),
			["Mine".into(), "Theirs".into()],
			link,
			"Opponent".into(),
		)
		.unwrap()
	}

	/// How a player's save stands against the other player's game when their app closes.
	#[derive(Clone, Copy, PartialEq)]
	enum Leave {
		/// Closed before the last choices were written.
		Behind,
		Even,
		/// A choice made as the connection went: the other never got it.
		Ahead,
	}

	/// The player's app closes with the game saved, opens again and takes the game up.
	fn closed_and_back(mut session: Session, seat: u8, how: Leave) -> Session {
		if how == Leave::Ahead {
			session.link.as_mut().unwrap().cut();
			let choice = session.game.legal_choices(me())[0].clone();
			session.apply(choice);
		}
		let mut record = crate::history::GameRecord::snapshot(&session);
		if how == Leave::Behind {
			// Only the other player's last choices: a save that lacks its own player's is
			// not caught up (`only_a_seat_taken_is_told_its_own_choices`).
			let theirs = |entry: &JournalEntry<Choice>| matches!(entry, JournalEntry::Choice { player, .. } if *player != me());
			for _ in 0..3 {
				if record.journal.last().is_some_and(theirs) {
					record.journal.pop();
				}
			}
		}
		let kept = record.online.clone().expect("an online game");
		session.link.as_mut().unwrap().park();
		drop(session);
		let id = [HOST_ID, GUEST_ID][usize::from(seat)];
		Session::restore_online(
			Arc::new(CardPool::test_pool()),
			&record,
			Link::back(&kept, id).unwrap(),
		)
		.unwrap()
	}

	/// Said last by `plays` when the game was won by its points.
	const WON: &str = "won by points";

	/// The end of a game two threads play with `plays`.
	struct End {
		/// How many of the two have their whole part and have listened a moment.
		ready: std::sync::atomic::AtomicUsize,
		/// Both are past their last tick: the games can be let go.
		over: std::sync::Barrier,
	}

	impl End {
		fn new() -> Self {
			Self {
				ready: std::sync::atomic::AtomicUsize::new(0),
				over: std::sync::Barrier::new(2),
			}
		}
	}

	/// Plays the seat's part of a game up to `until` journal entries, any legal answer at
	/// each question, cutting its own connection every `cut_every` answers. Then goes on
	/// listening a moment. Its journal's length, its state and what the table last said.
	/// Both go on until the other is done too, as an open app does: one whose connection was
	/// cut at its last answer still has to come back and send it. Then both wait before
	/// their game is let go (letting go tells the other player, who would take it for a win).
	fn plays(
		seat: u8,
		link: Link,
		until: usize,
		cut_every: usize,
		mut leave: Option<(usize, Leave)>,
		end: &End,
	) -> (usize, u64, String) {
		let mut session = seated(seat, link);
		let mut dice = 0x9E37_79B9_7F4A_7C15u64 ^ u64::from(seat);
		let (mut answers, mut said) = (0, Vec::new());
		let started = std::time::Instant::now();
		let mut done: Option<std::time::Instant> = None;
		let mut ready = false;
		loop {
			if !ready && done.is_some_and(|done| done.elapsed() >= Duration::from_millis(1500)) {
				ready = true;
				end.ready.fetch_add(1, Ordering::SeqCst);
			}
			if end.ready.load(Ordering::SeqCst) == 2 {
				break;
			}
			assert!(
				started.elapsed() < Duration::from_secs(120),
				"stuck at {}: {said:?}",
				session.game.journal().len()
			);
			session.tick(false);
			if let Some(status) = session.status.clone()
				&& said.last() != Some(&status)
			{
				said.push(status);
			}
			if session.game.journal().len() >= until || session.over() || session.link.is_none() {
				done.get_or_insert_with(std::time::Instant::now);
			} else if let Some((_, how)) =
				leave.filter(|(at, _)| session.human_turn() && session.game.journal().len() >= *at)
			{
				leave = None;
				session = closed_and_back(session, seat, how);
			} else if session.human_turn() {
				let choices = session.game.legal_choices(me());
				dice = dice
					.wrapping_mul(0x5851_F42D_4C95_7F2D)
					.wrapping_add(0x1405_7B7E_F767_814F);
				let choice = choices[(dice >> 33) as usize % choices.len()].clone();
				session.apply(choice);
				answers += 1;
				if cut_every > 0
					&& answers % cut_every == 0
					&& let Some(link) = &mut session.link
				{
					link.cut();
				}
			} else {
				std::thread::sleep(Duration::from_millis(1));
			}
		}
		// A game of chance may be won before `until`.
		if session
			.game
			.state()
			.players
			.iter()
			.any(|player| player.points >= 8)
		{
			said.push(WON.into());
		}
		let ended = (
			session.game.journal().len(),
			session.game.state_hash(),
			said.join(" | "),
		);
		end.over.wait();
		ended
	}

	/// A catch-up longer than any game is refused before a single entry is played (a
	/// hostile host cannot make a guest play without end).
	#[test]
	fn a_catch_up_without_end_is_refused() {
		set_seat(PlayerId(1));
		let deck = arbiter_x_kernel_rift::mixed_test_deck();
		let setup = GameSetup {
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: arbiter_x_kernel_rift::TestOverrides::default(),
			ask_single: vec![PlayerId(0), PlayerId(1)],
		};
		let mut session = Session::new(
			Arc::new(CardPool::test_pool()),
			setup,
			17,
			BotKind::Tactical,
			["Mine".into(), "Theirs".into()],
		)
		.unwrap();
		session.syncing = true;
		session.restored = true;
		let entries = vec![
			JournalEntry::Concede {
				player: PlayerId(0)
			};
			ENTRIES + 1
		];
		let refused = session.take_history(0, &entries, None).unwrap_err();
		assert!(refused.contains("longer than any game"), "{refused}");
		assert_eq!(session.game.journal().len(), 0, "nothing was played");
		assert!(!session.over());
		// One that was not asked is refused too.
		session.syncing = false;
		assert!(session.take_history(0, &entries[..1], None).is_err());
	}

	/// A flood of undo questions that fit no step (a hostile peer) is told no a few times,
	/// then left unanswered: it can neither spend this player's messages on the server nor
	/// reach the journal, and a yes to a step that does not exist changes nothing.
	#[test]
	fn a_flood_of_undo_questions_is_answered_a_few_times() {
		use crate::lan::Message;
		set_seat(PlayerId(0));
		let (host, mut guest) = links(Duration::from_secs(1));
		let mut session = seated(0, host);
		for _ in 0..40 {
			guest.send(&Message::UndoAsk {
				to: usize::MAX,
				at: 0,
			});
		}
		let started = std::time::Instant::now();
		let mut refusals = 0;
		while started.elapsed() < Duration::from_millis(1500) {
			session.remote_tick();
			if let Some(Message::UndoAnswer { yes, .. }) = guest.poll() {
				assert!(!yes);
				refusals += 1;
			}
			std::thread::sleep(Duration::from_millis(1));
		}
		assert_eq!(refusals, usize::from(lockstep::REFUSALS));
		assert!(session.undo_ask.is_none(), "none was kept for an answer");
		// Were one kept all the same, a yes takes nothing back.
		let journal = session.game.journal().len();
		session.undo_ask = Some(UndoAsk::Theirs { to: usize::MAX });
		session.answer_undo(true);
		assert_eq!(session.game.journal().len(), journal);
	}

	/// A yes to an undo this game cannot make is told as a no: the player who asked would
	/// take back choices this side still holds.
	#[test]
	fn an_undo_that_could_not_be_made_is_answered_no() {
		use crate::lan::Message;
		set_seat(PlayerId(0));
		let (host, mut guest) = links(Duration::from_secs(1));
		let mut session = seated(0, host);
		session.undo_ask = Some(UndoAsk::Theirs { to: usize::MAX });
		session.answer_undo(true);
		assert!(session.undo_ask.is_none());
		let started = std::time::Instant::now();
		let yes = loop {
			assert!(started.elapsed() < Duration::from_secs(10), "no answer");
			if let Some(Message::UndoAnswer { yes, .. }) = guest.poll() {
				break yes;
			}
			std::thread::sleep(Duration::from_millis(1));
		};
		assert!(!yes, "nothing was undone");
	}

	/// A test game against a bot, nothing played, and the first choice asked in it.
	fn fresh() -> (Session, PlayerId, Choice) {
		let deck = arbiter_x_kernel_rift::mixed_test_deck();
		let setup = GameSetup {
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: arbiter_x_kernel_rift::TestOverrides::default(),
			ask_single: vec![PlayerId(0), PlayerId(1)],
		};
		let session = Session::new(
			Arc::new(CardPool::test_pool()),
			setup,
			17,
			BotKind::Tactical,
			["Mine".into(), "Theirs".into()],
		)
		.unwrap();
		let (player, choice) = [PlayerId(0), PlayerId(1)]
			.into_iter()
			.find_map(|player| {
				let choice = session.game.legal_choices(player).into_iter().next()?;
				Some((player, choice))
			})
			.unwrap();
		(session, player, choice)
	}

	/// A game back from its own save is not told its player's choices by the other player
	/// (who could play this seat with them); a player who took a seat in the host's game
	/// is, the game being the host's.
	#[test]
	fn only_a_seat_taken_is_told_its_own_choices() {
		let (_, player, choice) = fresh();
		set_seat(player);
		let (mut session, ..) = fresh();
		let entries = [JournalEntry::Choice { player, choice }];
		session.syncing = true;
		let refused = session.take_history(0, &entries, None).unwrap_err();
		assert!(refused.contains("choices of yours"), "{refused}");
		assert_eq!(session.game.journal().len(), 0, "nothing was played");
		session.restored = true;
		session.take_history(0, &entries, None).unwrap();
		assert_eq!(session.game.journal().len(), 1);
	}

	/// A seat of a saved game nobody has played yet is taken: both games go on.
	#[test]
	fn a_seat_of_a_game_not_begun_is_taken() {
		let (host, guest) = links(Duration::from_secs(5));
		let seats = std::sync::Barrier::new(2);
		let goes_on = |seat: u8, link: Link| {
			set_seat(PlayerId(seat));
			let mut session = if seat == 0 {
				let (mut saved, ..) = fresh();
				saved.host_saved(link, "Bo".into());
				saved
			} else {
				let (mut taken, ..) = fresh();
				taken.host_saved(link, "Ann".into());
				taken.seating = false;
				taken.take_seat();
				taken
			};
			let started = std::time::Instant::now();
			while session.syncing {
				session.tick(false);
				let waited = started.elapsed();
				assert!(waited < Duration::from_secs(20), "seat {seat} waits");
				std::thread::sleep(Duration::from_millis(5));
			}
			assert!(session.link.is_some(), "{:?}", session.status);
			seats.wait();
		};
		std::thread::scope(|scope| {
			scope.spawn(|| goes_on(0, host));
			scope.spawn(|| goes_on(1, guest));
		});
	}

	/// The other player's chat is kept as text, a line's length, and only so many lines.
	#[test]
	fn the_other_players_chat_is_cleaned_and_capped() {
		let (mut session, ..) = fresh();
		assert!(!session.chat.hear("\u{7}\u{202E}\n"));
		assert!(session.chat.lines.is_empty());
		assert!(
			session
				.chat
				.hear(&format!("a\u{1b}[31m\u{202E}b{}", "c".repeat(500)))
		);
		let line = &session.chat.lines[0].text;
		assert!(line.starts_with("a[31mb"), "{line}");
		assert_eq!(line.chars().count(), crate::lan::CHAT_MAX);
		for index in 0..LINES + 50 {
			assert!(session.chat.hear(&index.to_string()));
		}
		assert_eq!(session.chat.lines.len(), LINES);
		assert_eq!(session.chat.unread, LINES);
		let last = (LINES + 49).to_string();
		assert_eq!(
			session.chat.lines.last().map(|line| line.text.as_str()),
			Some(last.as_str())
		);
	}

	/// The state of a game's past is the one a game played that far has: what `Sync`
	/// compares when the other player's game is shorter.
	#[test]
	fn the_state_of_a_games_past_is_found_again() {
		let (mut session, player, choice) = fresh();
		let start = session.game.state_hash();
		assert!(session.game.apply(player, choice).is_ok());
		let len = session.game.journal().len();
		assert_eq!(hash_at(&session, 0), Some(start));
		assert_eq!(hash_at(&session, len), Some(session.game.state_hash()));
		assert_eq!(hash_at(&session, len + 1), None);
	}

	/// Both players' connections are cut again and again in a game: each comes back by
	/// itself, nothing is lost or played twice, and the two games stay the same.
	#[test]
	fn a_game_goes_on_through_cut_connections() {
		let (hosted, guest) = links(Duration::from_secs(180));
		let end = Arc::new(End::new());
		let (first, second) = (end.clone(), end);
		let host = std::thread::spawn(move || plays(0, hosted, 160, 7, None, &first));
		let guest = std::thread::spawn(move || plays(1, guest, 160, 5, None, &second));
		let (host, guest) = (host.join().unwrap(), guest.join().unwrap());
		assert!(host.0 >= 160 || host.2.ends_with(WON), "{host:?}");
		assert_eq!((host.0, host.1), (guest.0, guest.1), "{host:?} {guest:?}");
		for said in [&host.2, &guest.2] {
			assert!(
				!said.contains("out of step") && !said.contains("you win"),
				"{said}"
			);
			assert!(said.contains("coming back"), "{said}");
		}
	}

	/// A player away longer than the server waits: the one who stayed wins, and the one
	/// whose connection was lost is told so, with no win.
	#[test]
	fn only_the_player_who_stayed_wins() {
		let (hosted, mut guest) = links(Duration::from_millis(400));
		let host = std::thread::spawn(move || {
			let mut session = seated(0, hosted);
			let started = std::time::Instant::now();
			while !session.over() {
				session.tick(false);
				assert!(started.elapsed() < Duration::from_secs(20), "never told");
				std::thread::sleep(Duration::from_millis(5));
			}
			session.status.clone().unwrap_or_default()
		});
		let guest = std::thread::spawn(move || {
			// Cut, and too long before the next try.
			guest.cut();
			std::thread::sleep(Duration::from_millis(1500));
			let mut session = seated(1, guest);
			let started = std::time::Instant::now();
			while session.link.is_some() {
				session.tick(false);
				assert!(started.elapsed() < Duration::from_secs(20), "never told");
				std::thread::sleep(Duration::from_millis(5));
			}
			(session.over(), session.status.clone().unwrap_or_default())
		});
		let said = host.join().unwrap();
		assert!(said.contains("you win"), "{said}");
		let (over, said) = guest.join().unwrap();
		assert!(!over, "{said}");
		assert!(said.contains("The connection was lost"), "{said}");
	}

	/// A player's app closes in a game and opens again: the game is taken up from its
	/// save, whichever of the two games was ahead, and goes on the same for both. Nobody
	/// is told the other left.
	#[test]
	fn a_game_is_taken_up_from_its_save() {
		for (how, by) in [(Leave::Behind, 0), (Leave::Even, 1), (Leave::Ahead, 0)] {
			let (hosted, guest) = links(Duration::from_secs(180));
			let end = Arc::new(End::new());
			let (first, second) = (end.clone(), end);
			let leaves = |seat: u8| (seat == by).then_some((40, how));
			let (host_leaves, guest_leaves) = (leaves(0), leaves(1));
			let host = std::thread::spawn(move || plays(0, hosted, 120, 0, host_leaves, &first));
			let guest = std::thread::spawn(move || plays(1, guest, 120, 0, guest_leaves, &second));
			let (host, guest) = (host.join().unwrap(), guest.join().unwrap());
			assert!(host.0 >= 120, "{host:?} {guest:?}");
			assert_eq!((host.0, host.1), (guest.0, guest.1), "{host:?} {guest:?}");
			for said in [&host.2, &guest.2] {
				assert!(
					!said.contains("out of step") && !said.contains("you win"),
					"{said}"
				);
				assert!(said.contains("Back in step"), "{said}");
			}
		}
	}

	/// Ticks `session` until `done`, a few seconds at most; what the table said last.
	fn until(session: &mut Session, done: impl Fn(&Session) -> bool) -> String {
		let started = std::time::Instant::now();
		while !done(session) {
			assert!(
				started.elapsed() < Duration::from_secs(20),
				"{} stuck at {} (over {}, syncing {}): {:?}",
				me(),
				session.game.journal().len(),
				session.over(),
				session.syncing,
				session.status
			);
			session.tick(false);
			std::thread::sleep(Duration::from_millis(2));
		}
		session.status.clone().unwrap_or_default()
	}

	/// A game that ended while its other player's app was closed: taken up from its save,
	/// that player's game is told the end. And a match between two of its games (the game
	/// over for both) is taken up as it stands, the next game waiting.
	#[test]
	fn a_game_ended_meanwhile_and_a_match_between_games_are_taken_up() {
		use std::sync::mpsc::channel;
		let (hosted, guest) = links(Duration::from_secs(180));
		let end = Arc::new(std::sync::Barrier::new(2));
		let (first, second) = (end.clone(), end);
		let (closed, is_closed) = channel::<()>();
		let (ended, has_ended) = channel::<()>();
		let host = std::thread::spawn(move || {
			let mut session = seated(0, hosted);
			// The guest's app is closed: the host gives the game up.
			until(&mut session, |_| is_closed.try_recv().is_ok());
			session.concede();
			assert!(session.over());
			ended.send(()).unwrap();
			let said = until(&mut session, |session| {
				session
					.status
					.as_deref()
					.is_some_and(|said| said.contains("Back in the match"))
			});
			// The guest's app closes again, the game over for both, and comes back.
			until(&mut session, |session| session.syncing);
			let again = until(&mut session, |session| !session.syncing);
			let state = (session.game.journal().len(), session.game.state_hash());
			first.wait();
			(state, said, again, session.link.is_some())
		});
		let guest = std::thread::spawn(move || {
			let mut session = seated(1, guest);
			until(&mut session, |session| {
				session
					.link
					.as_ref()
					.is_some_and(|link| link.kept().is_some())
			});
			let record = crate::history::GameRecord::snapshot(&session);
			let kept = record.online.clone().expect("an online game");
			session.link.as_mut().unwrap().park();
			drop(session);
			closed.send(()).unwrap();
			has_ended.recv().unwrap();
			let mut session = Session::restore_online(
				Arc::new(CardPool::test_pool()),
				&record,
				Link::back(&kept, GUEST_ID).unwrap(),
			)
			.unwrap();
			assert!(!session.over());
			let said = until(&mut session, |session| !session.syncing);
			assert!(session.over(), "{said}");
			// Closed again, on the end of the game.
			let session = closed_and_back(session, 1, Leave::Even);
			let mut session = session;
			assert!(session.over() && session.syncing);
			let again = until(&mut session, |session| !session.syncing);
			// What it still has to say goes out as its game goes on.
			let said_all = std::time::Instant::now();
			until(&mut session, |_| {
				said_all.elapsed() > Duration::from_millis(600)
			});
			let state = (session.game.journal().len(), session.game.state_hash());
			second.wait();
			(state, said, again, session.link.is_some())
		});
		let (host, guest) = (host.join().unwrap(), guest.join().unwrap());
		assert_eq!(host.0, guest.0, "{host:?} {guest:?}");
		for (_, said, again, linked) in [&host, &guest] {
			assert!(said.contains("Back in the match"), "{said}");
			assert!(again.contains("Back in the match"), "{again}");
			assert!(linked, "{said} | {again}");
		}
	}

	/// What the other player's place in a match makes of a game taken up: waiting at the
	/// next game, they are joined there; at any other game, the two are out of step.
	#[test]
	fn a_match_taken_up_reads_where_the_other_player_is() {
		use crate::lan::Message;
		for (ahead, len, fits) in [(1, 0, true), (1, 4, false), (2, 0, false), (0, 0, true)] {
			let (hosted, mut guest) = links(Duration::from_secs(180));
			let mut session = seated(0, hosted);
			session.concede();
			assert!(session.over());
			let game = session.seed + ahead;
			// At this game, what they say of its start is checked against this one's.
			let hash = if ahead == 0 {
				hash_at(&session, len).unwrap()
			} else {
				0
			};
			// A new line: the game is compared again.
			guest.send_raw(r#"{"resume":0,"e":5}"#);
			let heard = listens(&mut session, &mut guest, |_, heard| {
				heard
					.iter()
					.any(|message| matches!(message, Message::Sync { .. }))
			});
			assert!(session.syncing, "{heard:?}");
			guest.send(&Message::Sync { game, len, hash });
			listens(&mut session, &mut guest, |session, _| !session.syncing);
			let said = session.status.clone().unwrap_or_default();
			assert_eq!(session.link.is_some(), fits, "{ahead} {len}: {said}");
			assert_eq!(
				said.contains("Back in the match"),
				fits,
				"{ahead} {len}: {said}"
			);
		}
	}

	/// Ticks `session` and reads what its game says to the other player, until `done` or a
	/// moment passed.
	fn listens(
		session: &mut Session,
		other: &mut Link,
		done: impl Fn(&Session, &[crate::lan::Message]) -> bool,
	) -> Vec<crate::lan::Message> {
		let mut heard = Vec::new();
		let started = std::time::Instant::now();
		while !done(session, &heard) && started.elapsed() < Duration::from_secs(5) {
			session.tick(false);
			heard.extend(other.poll());
			std::thread::sleep(Duration::from_millis(2));
		}
		heard
	}

	/// What a changed client could make of the catch-up: one nobody asked stops the game
	/// for nobody, a count with no new line is not answered, and no player is told choices
	/// of their own.
	#[test]
	fn a_catch_up_is_taken_only_when_due() {
		use crate::lan::Message;
		let history = |from: usize, entries| Message::History {
			from,
			entries,
			hash: None,
		};
		// Not asked.
		let (hosted, mut guest) = links(Duration::from_secs(180));
		let mut session = seated(0, hosted);
		guest.send(&Message::Sync {
			game: session.seed,
			len: 0,
			hash: 0,
		});
		let heard = listens(&mut session, &mut guest, |_, _| false);
		assert!(session.link.is_some() && !session.syncing);
		assert!(
			!heard
				.iter()
				.any(|message| matches!(message, Message::History { .. })),
			"{heard:?}"
		);
		guest.send(&history(session.game.journal().len(), Vec::new()));
		listens(&mut session, &mut guest, |session, _| {
			session.link.is_none()
		});
		let said = session.status.clone().unwrap_or_default();
		assert!(said.contains("not asked"), "{said}");
		assert!(!session.over());
		// On a new line, asked: but never this player's own choices.
		let (hosted, mut guest) = links(Duration::from_secs(180));
		let mut session = seated(0, hosted);
		guest.send_raw(r#"{"resume":0,"e":5}"#);
		let heard = listens(&mut session, &mut guest, |_, heard| !heard.is_empty());
		assert!(matches!(heard[..], [Message::Sync { .. }]), "{heard:?}");
		assert!(session.syncing && !session.human_turn());
		let choice = [PlayerId(0), PlayerId(1)]
			.into_iter()
			.find_map(|player| session.game.legal_choices(player).into_iter().next())
			.unwrap();
		let before = session.game.journal().len();
		guest.send(&history(
			before,
			vec![JournalEntry::Choice {
				player: PlayerId(0),
				choice,
			}],
		));
		listens(&mut session, &mut guest, |session, _| {
			session.link.is_none()
		});
		let said = session.status.clone().unwrap_or_default();
		assert!(said.contains("choices of yours"), "{said}");
		assert_eq!(session.game.journal().len(), before);
		assert!(!session.over());
	}

	// ============
	//  A saved game in its seat

	/// A game of `steps` answers as the player at `seat` kept it, and its log as they read it.
	fn kept(seat: u8, steps: usize) -> (crate::history::GameRecord, Vec<String>) {
		set_seat(PlayerId(seat));
		set_opponent("Opponent");
		let (mut session, ..) = fresh();
		session.seat = PlayerId(seat);
		for _ in 0..steps {
			let player = session.deciding().unwrap();
			let choice = session.game.legal_choices(player)[0].clone();
			session.game.apply(player, choice).unwrap();
		}
		session.reread(false);
		let record = crate::history::GameRecord::snapshot(&session);
		assert_eq!(record.seat, seat);
		(record, said(&session))
	}

	fn said(session: &Session) -> Vec<String> {
		session.log.iter().map(|line| line.text.clone()).collect()
	}

	fn pool() -> Arc<CardPool> {
		Arc::new(CardPool::test_pool())
	}

	fn no_id() -> Result<String, String> {
		Err("not asked".into())
	}

	/// A game kept from the second seat is taken up in it, whatever game was on screen before:
	/// its log tells what that seat saw, and the hand shown is its own.
	#[test]
	fn a_saved_game_is_taken_up_in_its_own_seat() {
		let (record, theirs) = kept(0, 30);
		let (record, mine) = (
			crate::history::GameRecord { seat: 1, ..record },
			kept(1, 30).1,
		);
		assert_ne!(mine, theirs);
		for before in [0, 1] {
			for alone in [false, true] {
				set_seat(PlayerId(before));
				set_opponent("Bo");
				let session = if alone {
					Session::restore(pool(), &record)
				} else {
					Session::take_up(pool(), &record, no_id)
				}
				.unwrap();
				assert_eq!((session.seat, me()), (PlayerId(1), PlayerId(1)));
				assert_eq!(opponent(), session.opponent_name);
				assert_eq!(said(&session), mine, "from seat {before}");
			}
		}
		// One that no longer plays leaves the game behind the menu as it was.
		let mut broken = record;
		broken.journal.push(broken.journal[0].clone());
		set_seat(PlayerId(0));
		set_opponent("Bo");
		assert!(Session::restore(pool(), &broken).is_err());
		assert_eq!((me(), opponent().as_str()), (PlayerId(0), "Bo"));
	}

	/// The host's save goes back on the table in its own seat before a word of it is told, and
	/// one that no longer plays leaves the seat and the name of this thread as they were.
	#[test]
	fn a_guest_is_seated_in_a_game_told_from_the_hosts_seat() {
		use arbiter_x_play::meeting::Party;
		let packs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/packs");
		let own = std::env::temp_dir().join("axplay-seat-none");
		let catalog = crate::deckbuild::Catalog::read(&[packs], own, &[]).unwrap();
		let side = crate::meeting::Side {
			catalog: &catalog,
			nickname: "Ann",
			terms: crate::meeting::Terms::default(),
			chosen: None,
		};
		let (record, mine) = kept(1, 30);
		let named: Vec<String> = mine
			.iter()
			.map(|line| line.replace("Opponent", "Bo"))
			.collect();
		let (host, _guest) = links(Duration::from_secs(5));
		set_seat(PlayerId(0));
		set_opponent("Someone");
		let session = crate::meeting::Rift::seat_guest(side, &record, host, "Bo".into()).unwrap();
		assert_eq!((session.seat, me()), (PlayerId(1), PlayerId(1)));
		assert_eq!(said(&session), named);
		assert!(session.syncing && session.seating);
		let mut broken = record;
		broken.journal.push(broken.journal[0].clone());
		let (host, _guest) = links(Duration::from_secs(5));
		set_seat(PlayerId(0));
		set_opponent("Someone");
		assert!(crate::meeting::Rift::seat_guest(side, &broken, host, "Bo".into()).is_err());
		assert_eq!((me(), opponent().as_str()), (PlayerId(0), "Someone"));
	}

	/// A game with a person that lost its link stays where it is: no bot answers for them, and
	/// this player answers nothing. Kept and taken up again, a bot plays the other seat.
	#[test]
	fn a_game_without_its_person_waits() {
		use crate::lan::Message;
		for seat in [0, 1] {
			let (one, two) = links(Duration::from_secs(5));
			let (link, mut other) = if seat == 0 { (one, two) } else { (two, one) };
			let mut session = seated(seat, link);
			let choice = Choice::Pass;
			other.send(&Message::Choice {
				at: 99,
				choice,
				hash: 1,
			});
			until(&mut session, |session| session.link.is_none());
			let at = session.game.journal().len();
			for _ in 0..50 {
				session.tick(false);
			}
			assert_eq!(session.game.journal().len(), at, "seat {seat}");
			assert!(!session.over() && !session.human_turn(), "seat {seat}");
			assert!(session.legal().is_empty() && !session.can_undo());
			if session.deciding() == Some(me()) {
				session.apply(session.game.legal_choices(me())[0].clone());
				assert_eq!(session.game.journal().len(), at);
			}
			let record = crate::history::GameRecord::snapshot(&session);
			assert!(record.online.is_none());
			let mut alone = Session::take_up(pool(), &record, no_id).unwrap();
			alone.bot_delay = Duration::ZERO;
			assert_eq!(alone.seat, PlayerId(seat));
			let started = std::time::Instant::now();
			while alone.game.journal().len() < at + 6 {
				assert!(
					started.elapsed() < Duration::from_secs(60),
					"nobody answers"
				);
				if !alone.tick(false) && alone.human_turn() {
					alone.apply(alone.legal()[0].clone());
				}
			}
			// It can still be given up.
			session.concede();
			assert!(session.over());
		}
	}

	/// Redo is for a game against a bot: with someone, a choice made again alone would leave
	/// the two games apart.
	#[test]
	fn what_an_agreed_undo_took_back_is_not_played_again_alone() {
		let (host, _guest) = links(Duration::from_secs(5));
		let mut session = seated(0, host);
		let (player, choice) = [PlayerId(0), PlayerId(1)]
			.into_iter()
			.find_map(|player| {
				let choice = session.game.legal_choices(player).into_iter().next()?;
				Some((player, choice))
			})
			.unwrap();
		session.game.apply(player, choice).unwrap();
		assert!(session.undo_to(0, "Undone."));
		assert!(!session.redo.is_empty() && !session.can_redo());
		session.step_forward();
		session.redo();
		assert_eq!(session.game.journal().len(), 0);
	}
}
