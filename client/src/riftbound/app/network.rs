//! Meeting the other player of a game, from the Play page to the dice: what the pages ask of
//! the meeting (`arbiter_x_play_rift::meeting`) and what they show of it, the list of open
//! rooms.

use super::*;
use crate::riftbound::lan::{Net, Room};
use arbiter_x_play_rift::meeting::{At, Meeting, Side, Step, Terms};

/// The longest text said in a toast; a longer one opens a popup.
const TOAST_CHARS: usize = 60;

impl App {
	/// The server online games meet on, or what to do when none is set.
	pub(super) fn server(&self) -> Result<String, String> {
		self.front
			.settings
			.server_address()
			.map(str::to_string)
			.ok_or_else(|| "no online server is set (Settings, Game, Online server)".to_string())
	}

	/// This player's id for online games (`lan::player_id`).
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn player_id(&self) -> Result<String, String> {
		let Cards::Pack(catalog) = &self.cards else {
			return Err("no place to keep your player id".into());
		};
		crate::riftbound::lan::player_id(&catalog.user_dir)
	}

	/// Makes a meeting on `net`: online, with the server's address and this player's id.
	fn meet(
		&self,
		net: Net,
		make: impl FnOnce(At) -> Result<Meeting, String>,
	) -> Result<Meeting, String> {
		match net {
			Net::Lan => make(At::Lan),
			Net::Online => {
				let (address, id) = (self.server()?, self.player_id()?);
				make(At::Online {
					address: &address,
					id: &id,
				})
			}
		}
	}

	/// The meeting made is on, or `what` can't be done.
	fn met(&mut self, made: Result<Meeting, String>, what: &str) -> bool {
		match made {
			Ok(meeting) => {
				self.meeting = Some(meeting);
				self.front.inviting = None;
				self.front.lobby = None;
				self.show_meeting();
				true
			}
			Err(error) => {
				self.front.say(format!("Can't {what}: {error}"));
				false
			}
		}
	}

	/// The Play page shows the meeting as it stands.
	fn show_meeting(&mut self) {
		let Some(meeting) = &self.meeting else {
			return;
		};
		self.front.lan_shown.clone_from(meeting.stage());
		if self.front.lobby.as_ref() == meeting.lobby() {
			return;
		}
		// A room just entered takes the place of the dialog that led to it.
		if self.front.lobby.is_none() {
			self.front.desk.came_in();
			self.front.set_focus(None);
		}
		self.front.lobby = meeting.lobby().cloned();
	}

	/// Opens a room on the saved game `Front.saves[index]`: the player who joins takes its
	/// other seat (a bot's, or a person's who left), online when a server is set, else on
	/// the local network. The Play page shows the code.
	pub fn invite_to_save(&mut self, index: usize) {
		let Some(saved) = self.front.saves.get(index) else {
			return;
		};
		let record = saved.record.clone();
		let net = if self.front.no_lan || self.server().is_ok() {
			Net::Online
		} else {
			Net::Lan
		};
		let theirs = record.deck_names[1].clone();
		let made = self.meet(net, |at| Meeting::invite(at, record));
		if self.met(made, "invite") {
			self.front.go(Page::Play);
			self.front.lan = true;
			self.front.desk.net = net;
			self.front.inviting = Some(theirs);
		}
	}

	pub fn host_lan(&mut self, deck: usize, net: Net) {
		let made = self.meet(net, |at| Meeting::host(at, deck));
		self.met(made, "host");
	}

	pub fn join_lan(&mut self, deck: usize, code: String, net: Net) {
		let made = self.meet(net, |at| Meeting::join(at, deck, code, ""));
		self.met(made, "join");
	}

	/// Opens `room` on the common server with the deck `deck`: this player waits in it, and
	/// starts the game once someone came in.
	pub fn host_room(&mut self, deck: usize, room: Room) {
		let made = self.meet(Net::Online, |at| Meeting::room(at, deck, room));
		self.met(made, "open a room");
	}

	/// Joins the room `code` on the common server with the deck `deck`, giving `pass` (empty:
	/// none). A room that asks for a password it was not given asks the player for it.
	pub fn join_room(&mut self, deck: usize, code: String, pass: String) {
		let made = self.meet(Net::Online, |at| Meeting::join(at, deck, code, &pass));
		self.met(made, "join");
	}

	/// The list of open rooms, while it is shown. True when something changed.
	pub(super) fn rooms_tick(&mut self) -> bool {
		if !matches!(self.screen, Screen::Front) || self.front.desk.dialog.is_none() {
			return false;
		}
		let server = self.server();
		self.front.desk.tick(|| server)
	}

	/// Says `text` in the waiting room.
	pub fn lobby_say(&mut self, text: String) {
		if let Some(meeting) = &mut self.meeting {
			meeting.say(&text);
			self.show_meeting();
		}
	}

	/// The host starts the game with the guest in its room.
	pub fn lobby_start(&mut self) {
		self.meeting_step(Meeting::start);
	}

	pub(super) fn cancel_lan(&mut self) {
		self.meeting = None;
		self.front.inviting = None;
		self.front.lobby = None;
		self.front.lan_shown = front::LanShown::Idle;
	}

	pub(crate) fn lan_failed(&mut self, why: String) {
		self.cancel_lan();
		// A toast is one line: what does not fit it is read in a popup, and closed.
		if why.chars().count() > TOAST_CHARS {
			self.front.notice = Some(("The game did not start", why));
		} else {
			self.front.say(why);
		}
	}

	/// Moves the meeting on; true when something changed.
	pub(super) fn meeting_tick(&mut self) -> bool {
		if !(matches!(self.screen, Screen::Front)
			&& self.front.page == Page::Play
			&& self.front.lan)
		{
			// Leaving the Play page (or its LAN choice) stops hosting or looking.
			self.cancel_lan();
			return true;
		}
		self.meeting_step(Meeting::tick)
	}

	/// Asks the meeting for its next step and does it; true when something changed.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	fn meeting_step(&mut self, ask: impl FnOnce(&mut Meeting, Side) -> Step) -> bool {
		let Some(meeting) = &mut self.meeting else {
			return false;
		};
		let Cards::Pack(catalog) = &self.cards else {
			self.lan_failed("no card pack".into());
			return true;
		};
		let side = Side {
			catalog,
			nickname: &self.front.settings.nickname,
			terms: Terms {
				best_of: self.front.best_of,
				ban_list: self.front.ban_list,
			},
			chosen: self.front.yours,
		};
		let step = ask(meeting, side);
		self.show_meeting();
		match step {
			Step::Waits => return false,
			Step::Changed => {}
			Step::TurnedAway(why) => {
				crate::note(&format!("lan: a guest was turned away: {why}"));
				// A room says it among its lines.
				if self.front.lobby.is_none() {
					self.front.say(why);
				}
			}
			Step::DeckKept { deck, why } => {
				self.front.yours = Some(deck);
				self.front.say(why);
			}
			Step::AsksPass { code, wrong } => {
				self.cancel_lan();
				self.front.ask_room_pass(code);
				if wrong {
					self.front.say("Wrong password.");
				}
			}
			Step::Agreed(agreed) => {
				self.cancel_lan();
				if agreed.deck.is_some() {
					self.front.yours = agreed.deck;
				}
				self.watch = false;
				self.series = kickoff::Series::of(agreed.best_of);
				self.kickoff = Some(agreed.kickoff(self.series.as_mut()));
				self.show_kickoff();
			}
			Step::TakesSeat { session, playing } => {
				self.take_table(*session);
				self.front
					.say(format!("A game under way: you play {playing}"));
			}
			Step::Seated(session) => self.take_table(*session),
			Step::Failed(why) => self.lan_failed(why),
		}
		true
	}

	/// A game under way with someone takes the table.
	fn take_table(&mut self, session: Session) {
		self.cancel_lan();
		self.kickoff = None;
		self.stashed = None;
		self.series = None;
		self.enter(session);
	}
}
