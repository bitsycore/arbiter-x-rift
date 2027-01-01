//! A game in progress, independent of drawing: who plays, the bot, the legal choices of the
//! human, the narrated log, bot pacing and undo. The GUI only reads the human's redacted view
//! and sends choices from the legal list.

use std::sync::Arc;
use std::time::Duration;

use arbiter_x_play::time::Instant;

use arbiter_x_kernel::{JournalEntry, ObjectId, Pending, PlayerId, Policy, ProposalKind, Viewer};
use arbiter_x_kernel_rift::narrate::Narrator;
use arbiter_x_kernel_rift::state::{ChainItem, PaidAction, Prompt};
use arbiter_x_kernel_rift::{CardPool, Choice, Decision, Game, GameSetup, GameView};
use arbiter_x_play::chat::Chat;
use arbiter_x_play::lockstep::Refusals;

mod log;
mod remote;
mod replay;
mod undo;

pub use log::*;
pub use replay::*;
pub use undo::*;

thread_local! {
	/// The seat of the game on screen: 0 against the bot and when hosting, 1 when joining a
	/// game on the local network (`App::enter` sets it).
	static SEAT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The player at this screen.
pub fn me() -> PlayerId {
	PlayerId(SEAT.with(std::cell::Cell::get))
}

/// The player across the table.
pub fn them() -> PlayerId {
	PlayerId(1 - SEAT.with(std::cell::Cell::get))
}

/// Seats this screen's player (`me`).
pub fn set_seat(seat: PlayerId) {
	SEAT.with(|cell| cell.set(seat.0));
}

thread_local! {
	/// What the other player is called on screen: "Opponent", or a LAN player's nickname.
	static OPPONENT: std::cell::RefCell<String> = std::cell::RefCell::new("Opponent".into());
}

/// The other player's name on screen ("Opponent" against a bot).
pub fn opponent() -> String {
	OPPONENT.with(|name| name.borrow().clone())
}

pub fn set_opponent(name: &str) {
	OPPONENT.with(|cell| *cell.borrow_mut() = name.to_string());
}

/// Sits at `seat` across from `name`, then makes the game read from there: its log is told as it
/// is made. One that can't be made leaves the seat and the name of this thread as they were.
fn seated<T>(
	seat: PlayerId,
	name: &str,
	make: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
	let before = (me(), opponent());
	set_seat(seat);
	set_opponent(name);
	let made = make();
	if made.is_err() {
		set_seat(before.0);
		set_opponent(&before.1);
	}
	made
}

/// The opponent's name in a game on the local network (and in its history record).
pub const LAN_OPPONENT: &str = "LAN player";

/// How a custom bot's name starts in a kept game; its settings follow.
const CUSTOM_LABEL: &str = "custom bot ";

/// A bot the player sets on the Play page: each field is an index in its table of choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
	pub sight: u8,
	pub slips: u8,
	pub worlds: u8,
	pub rethink: bool,
}

impl Recipe {
	/// How much of its turn it sees: the positions searched for one answer.
	pub const SIGHT: [(&'static str, u32); 4] = [
		("Quick", 250),
		("Normal", 1_500),
		("Deep", 6_000),
		("Deepest", 12_000),
	];
	/// Out of 100 answers, how many are its second best on purpose.
	pub const SLIPS: [(&'static str, u32); 3] = [("Never", 0), ("Sometimes", 30), ("Often", 60)];
	/// The hands it imagines you may hold, each searched with the whole budget.
	pub const WORLDS: [(&'static str, u32); 3] = [("1", 1), ("2", 2), ("3", 3)];

	/// The skilled bot's settings.
	pub const DEFAULT: Recipe = Recipe {
		sight: 1,
		slips: 0,
		worlds: 0,
		rethink: false,
	};

	/// Its four settings as kept in a file ("1.0.0.0"); none when one is unknown.
	pub fn parsed(text: &str) -> Option<Recipe> {
		let parts: Vec<u8> = text
			.split('.')
			.map(|part| part.trim().parse().ok())
			.collect::<Option<_>>()?;
		let [sight, slips, worlds, rethink] = parts[..] else {
			return None;
		};
		(usize::from(sight) < Self::SIGHT.len()
			&& usize::from(slips) < Self::SLIPS.len()
			&& usize::from(worlds) < Self::WORLDS.len()
			&& rethink <= 1)
			.then_some(Recipe {
				sight,
				slips,
				worlds,
				rethink: rethink == 1,
			})
	}

	pub fn text(self) -> String {
		format!(
			"{}.{}.{}.{}",
			self.sight,
			self.slips,
			self.worlds,
			u8::from(self.rethink)
		)
	}

	fn level(self) -> arbiter_x_kernel::search::Level {
		let nodes = Self::SIGHT[usize::from(self.sight)].1;
		let widest = if nodes < 1_000 { 4 } else { 6 };
		let budget = arbiter_x_kernel::search::Budget::within(nodes, widest, 40);
		arbiter_x_kernel::search::Level {
			worlds: Self::WORLDS[usize::from(self.worlds)].1,
			noise: Self::SLIPS[usize::from(self.slips)].1,
			slip: arbiter_x_kernel_rift_bots::search::SLIP,
			rethink: self.rethink,
			..arbiter_x_kernel::search::Level::new("custom", budget)
		}
	}
}

/// Which bot plays the other seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotKind {
	Novice,
	Casual,
	Skilled,
	Expert,
	/// The searching bot as the player set it.
	Custom(Recipe),
	/// The bot of habits, which answers at once: for tests and screenshots, not offered.
	Tactical,
}

impl BotKind {
	/// The levels a player picks from, the weakest first.
	pub const LEVELS: [BotKind; 4] = [
		BotKind::Novice,
		BotKind::Casual,
		BotKind::Skilled,
		BotKind::Expert,
	];

	/// Its name in a kept game (a custom bot's with its settings).
	pub fn label(self) -> String {
		match self {
			BotKind::Novice => "novice bot".into(),
			BotKind::Casual => "casual bot".into(),
			BotKind::Skilled => "skilled bot".into(),
			BotKind::Expert => "expert bot".into(),
			BotKind::Custom(recipe) => format!("{CUSTOM_LABEL}{}", recipe.text()),
			BotKind::Tactical => "tactical bot".into(),
		}
	}

	/// Its name on a button.
	pub fn title(self) -> &'static str {
		match self {
			BotKind::Novice => "Novice",
			BotKind::Casual => "Casual",
			BotKind::Skilled => "Skilled",
			BotKind::Expert => "Expert",
			BotKind::Custom(_) => "Custom",
			BotKind::Tactical => "Tactical",
		}
	}

	/// The bot of that name in a kept game, when it names one.
	pub fn named(label: &str) -> Option<BotKind> {
		if let Some(recipe) = label.strip_prefix(CUSTOM_LABEL) {
			return Recipe::parsed(recipe).map(BotKind::Custom);
		}
		[BotKind::Tactical]
			.into_iter()
			.chain(BotKind::LEVELS)
			.find(|kind| kind.label() == label)
	}

	/// The bot a kept game was played against (one this build no longer has: Skilled).
	pub fn labeled(label: &str) -> BotKind {
		BotKind::named(label).unwrap_or(BotKind::Skilled)
	}

	/// How the searching bot plays at this level (none: the bot of habits).
	pub fn level(self) -> Option<arbiter_x_kernel::search::Level> {
		use arbiter_x_kernel_rift_bots::search;
		match self {
			BotKind::Novice => Some(search::NOVICE),
			BotKind::Casual => Some(search::CASUAL),
			BotKind::Skilled => Some(search::SKILLED),
			BotKind::Expert => Some(search::EXPERT),
			BotKind::Custom(recipe) => Some(recipe.level()),
			BotKind::Tactical => None,
		}
	}
}

/// When the game stops for you in a window where you may react (rules: priority, Focus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stops {
	/// Every window is yours to answer.
	Always,
	/// Passed for you when passing is all you can do.
	#[default]
	CanAct,
	/// Passed for you too when what the opponent put on the chain chose targets and none is
	/// yours. What chooses nothing (it may still hit everything) stops.
	Mine,
}

impl Stops {
	/// Its word in the settings file.
	pub fn name(self) -> &'static str {
		match self {
			Stops::Always => "always",
			Stops::CanAct => "act",
			Stops::Mine => "mine",
		}
	}
}

/// A running game against a bot.
pub struct Session {
	pub pool: Arc<CardPool>,
	pub setup: GameSetup,
	pub game: Game,
	pub seed: u64,
	pub bot_kind: BotKind,
	bot: crate::thinker::Thinker,
	/// A bot in your seat: the game is watched, not played (Bot v Bot).
	stand_in: Option<crate::thinker::Thinker>,
	/// Deck names, yours first.
	pub deck_names: [String; 2],
	/// Your seat (P2 when you joined a game on the local network).
	pub seat: PlayerId,
	/// The other player on the local network, who decides instead of the bot.
	pub link: Option<crate::lan::Link>,
	/// How that link stood when last looked at: a change is said on the table.
	standing: crate::lan::Standing,
	/// The battlefield the other player already chose for the next game of the match (they
	/// went on while this game's end was still looked at).
	pub early_battlefield: Option<arbiter_x_kernel::CardId>,
	/// A game on the local network (true even once the link is gone).
	pub on_lan: bool,
	/// A game on the common server (true even once the link is gone): it is saved with
	/// what brings its player back.
	pub online: bool,
	/// One of the two came back from a saved game: nothing is played until the two games
	/// are compared and stand the same (`sync_start`).
	pub syncing: bool,
	/// The other player takes a seat of this game and has not said yet where theirs is.
	seating: bool,
	/// A choice of this player is saved before it is sent: whoever keeps the save sets this,
	/// and lets the link go once it is written (`Link::release`).
	pub saves_first: bool,
	/// A seat taken in a game already running: until it is in step, the other player
	/// tells it this seat's choices too. Never a game taken up from its own save, which
	/// knows its own choices.
	restored: bool,
	/// The other player's name on screen: "Opponent", or a LAN player's nickname.
	pub opponent_name: String,
	/// What the two players of a game with someone said.
	pub chat: Chat,
	/// The last cards revealed (`Reveal`), shown a few seconds.
	pub reveal: Option<Reveal>,
	/// Who went first (from the game's start; a badge on their plate).
	pub first_player: Option<PlayerId>,
	/// The events since the app last took them, as the human sees them (the table's effects).
	pub fresh: Vec<arbiter_x_kernel_rift::Event>,
	/// The log is being read again after an undo: its events do not play again.
	quiet: bool,
	/// Narrated log lines for the human.
	pub log: Vec<LogLine>,
	narrated: usize,
	/// Pause between bot actions, so the human can follow.
	pub bot_delay: Duration,
	last_bot_action: Instant,
	/// One-line feedback (errors, undo).
	pub status: Option<String>,
	/// Pass by itself when passing is the only answer.
	pub stops: Stops,
	/// Engine changes so far (the board rebuilds when it moves).
	pub revision: u64,
	/// Where undos landed: how many of the game's events had happened then (a mark in the
	/// log after that event).
	undone: Vec<usize>,
	/// The question window's question at a revision (`app::question_of`, asked every frame).
	pub question: std::cell::RefCell<Option<(u64, Option<crate::question::Question>)>>,
	/// What undo took back, oldest first: Redo plays it again. A different choice drops it.
	redo: arbiter_x_play::undo::Redo<Choice>,
	/// When Undo or Redo last went one step: nothing automatic follows for `STEP_HOLD`.
	stepped: Option<Instant>,
	/// A finished game watched again (no one decides; the timeline moves it).
	pub replay: Option<Replay>,
	/// Picks made but not confirmed (select, then confirm).
	pub batch: Option<Batch>,
	/// An undo on the local network waiting for an answer: asked by you or by the other player.
	pub undo_ask: Option<UndoAsk>,
	/// The other player's undo questions refused since the game last moved.
	undo_refused: Refusals,
	/// Each decision in words as it was asked, by journal entry (the undo timeline's rows).
	labels: std::collections::HashMap<usize, String>,
}

/// The human's picks in a run of questions, held until Confirm. The picks before the last are
/// applied here (so the board shows what comes next) but not sent to the other player; the
/// last one, which would finish the action, waits in `held`. Cancel takes it all back.
pub struct Batch {
	/// The journal length when it opened (Cancel goes back there).
	from: usize,
	/// The choices applied so far, in order (the play, ability or Hide that started it first).
	applied: Vec<Pick>,
	/// The local-network messages for them, sent on Confirm.
	unsent: Vec<crate::lan::Message>,
	/// The pick that finishes the action, sent on Confirm.
	pub held: Option<Choice>,
}

/// A choice of the open batch, and the action it was a pick of.
struct Pick {
	choice: Choice,
	action: Option<OpenAction>,
}

/// What a question is about: a batch can run through several (a unit played, then the trigger
/// of its arrival), and only the picks of the one asked now are marked.
#[derive(Debug, Clone, PartialEq)]
enum OpenAction {
	Play(ObjectId),
	/// A trigger or an activated ability, by its source and its place on the chain.
	Ability(ObjectId, usize),
	Hide(ObjectId),
	/// An instruction of this card that resolves, with so many items on the chain.
	Resolving(ObjectId, usize),
	/// "You may … instead" for this unit.
	Replacing(ObjectId),
	/// Any other question, by its kind (damage, discards, the order of triggers).
	Asked(std::mem::Discriminant<Decision>),
}

/// Whether a decision is a question about an action under way (targets, discards, damage,
/// triggers, payments), not the open turn, a reaction window, a move or the mulligan.
pub fn is_question(decision: &Decision) -> bool {
	!matches!(
		decision,
		Decision::MainAction
			| Decision::Priority
			| Decision::Focus { .. }
			| Decision::SelectMovers { .. }
			| Decision::Mulligan { .. }
	)
}

/// What is pending is a question for the human.
fn asks(pending: &Pending<Decision>) -> bool {
	matches!(pending, Pending::Awaiting { player, decision, .. } if *player == me() && is_question(decision))
}

/// A choice that starts an action asked in steps.
fn starts_action(choice: &Choice) -> bool {
	matches!(
		choice,
		Choice::Play { .. } | Choice::Activate { .. } | Choice::Hide { .. }
	)
}

/// Mixed into the seed of the bot in your seat, so the two bots differ.
const STAND_IN_SEED: u64 = 0x5EA7_0B07;
/// The toast of a window passed for the player that they could have answered.
pub const AUTO_PASS_TOAST: &str = "Passed for you · Undo takes it back";

impl Session {
	pub fn new(
		pool: Arc<CardPool>,
		setup: GameSetup,
		seed: u64,
		bot_kind: BotKind,
		deck_names: [String; 2],
	) -> Result<Session, String> {
		let game =
			arbiter_x_kernel_rift::new_game(setup.clone(), pool.clone(), seed, Policy::solo())
				.map_err(|error| error.to_string())?;
		let mut session = Session {
			bot: crate::thinker::thinker(bot_kind, &pool, seed),
			stand_in: None,
			pool,
			setup,
			game,
			seed,
			bot_kind,
			deck_names,
			seat: PlayerId(0),
			link: None,
			standing: crate::lan::Standing::Up,
			early_battlefield: None,
			on_lan: false,
			online: false,
			syncing: false,
			seating: false,
			saves_first: false,
			restored: false,
			opponent_name: "Opponent".into(),
			chat: Chat::default(),
			reveal: None,
			first_player: None,
			fresh: Vec::new(),
			quiet: false,
			log: Vec::new(),
			narrated: 0,
			bot_delay: Duration::from_millis(500),
			last_bot_action: Instant::now(),
			status: None,
			stops: Stops::CanAct,
			revision: 0,
			undone: Vec::new(),
			question: Default::default(),
			redo: arbiter_x_play::undo::Redo::default(),
			stepped: None,
			batch: None,
			replay: None,
			undo_ask: None,
			undo_refused: Refusals::default(),
			labels: Default::default(),
		};
		session.after_change();
		Ok(session)
	}

	/// A game against another player on the local network, seated at `seat`.
	pub fn lan(
		pool: Arc<CardPool>,
		setup: GameSetup,
		seed: u64,
		seat: PlayerId,
		deck_names: [String; 2],
		link: crate::lan::Link,
		opponent_name: String,
	) -> Result<Session, String> {
		let mut session = seated(seat, &opponent_name, || {
			Session::new(pool, setup, seed, BotKind::Tactical, deck_names)
		})?;
		session.seat = seat;
		session.online = link.kept().is_some();
		session.link = Some(link);
		session.on_lan = true;
		session.opponent_name = opponent_name;
		session.bot_delay = Duration::ZERO;
		session.after_change();
		Ok(session)
	}

	/// A bot of the same level takes your seat: you watch the game.
	pub fn watch(&mut self) {
		self.stand_in = Some(crate::thinker::thinker(
			self.bot_kind,
			&self.pool,
			self.seed ^ STAND_IN_SEED,
		));
	}

	/// Bots play both seats.
	pub fn watched(&self) -> bool {
		self.stand_in.is_some()
	}

	/// The question a bot in `player`'s seat is asked now; `far`: for a bot that shares no
	/// memory with the table, with the game's script.
	pub fn bot_ask(&self, player: PlayerId, far: bool) -> crate::thinker::Ask {
		let script = far
			.then(|| crate::thinker::Script::of(&self.game, player, self.setup.clone(), self.seed));
		crate::thinker::Ask::of(&self.game, player, script)
	}

	fn thinker(&mut self, player: PlayerId) -> &mut crate::thinker::Thinker {
		match &mut self.stand_in {
			Some(bot) if player == me() => bot,
			_ => &mut self.bot,
		}
	}

	/// Who plays the other seat, in words ("tactical bot", or a LAN player's name).
	pub fn opponent_label(&self) -> String {
		match (self.on_lan, self.opponent_name.as_str()) {
			(true, "Opponent") => LAN_OPPONENT.into(),
			(true, name) => name.into(),
			(false, _) => self.bot_kind.label(),
		}
	}

	/// Sends a chat line to the other player on the local network.
	pub fn say(&mut self, text: &str) {
		if let Some(text) = self.chat.say(text)
			&& let Some(link) = &mut self.link
		{
			link.send(&crate::lan::Message::Chat { text });
		}
	}

	/// The same decks, the next seed.
	pub fn restart(&mut self) -> Result<(), String> {
		let next = Session::new(
			self.pool.clone(),
			self.setup.clone(),
			self.seed + 1,
			self.bot_kind,
			self.deck_names.clone(),
		)?;
		let revision = self.revision + 1;
		*self = next;
		self.revision = revision;
		Ok(())
	}

	pub fn viewer(&self) -> Viewer {
		Viewer::Player(me())
	}

	/// What you see of the game, with the changed costs of the cards in your hand.
	pub fn view(&self) -> GameView {
		self.game
			.view(self.viewer())
			.with_costs(&self.pool, self.game.state(), me())
	}

	pub fn narrator(&self) -> Narrator<'_> {
		Narrator::new(&self.pool, self.game.state(), self.viewer())
	}

	/// The player who must decide now, if any.
	pub fn deciding(&self) -> Option<PlayerId> {
		self.game.pending().player()
	}

	/// A game with someone whose link is gone: it stays as it is, and can only be left or given
	/// up. Nobody answers for the other player.
	pub fn stopped(&self) -> bool {
		self.on_lan && self.link.is_none() && self.replay.is_none() && !self.over()
	}

	pub fn human_turn(&self) -> bool {
		self.replay.is_none()
			&& self.stand_in.is_none()
			&& !self.syncing
			&& !self.stopped()
			&& self.deciding() == Some(me())
	}

	pub fn decision(&self) -> Option<&Decision> {
		match self.game.pending() {
			Pending::Awaiting { decision, .. } => Some(decision),
			Pending::GameOver { .. } => None,
		}
	}

	/// The other player is choosing their mulligan and yours is still to come: you may pick
	/// yours now (`App::early_mulligan`), sent as soon as you are asked.
	pub fn mulligan_early(&self) -> Option<u32> {
		if self.replay.is_some() || self.stand_in.is_some() {
			return None;
		}
		match self.game.pending() {
			Pending::Awaiting {
				player,
				decision: Decision::Mulligan { max },
			} if *player != me() && !self.game.state().player(me()).mulligan_done => Some(u32::from(*max)),
			_ => None,
		}
	}

	/// The human's legal choices now (empty when it is not their turn to decide).
	pub fn legal(&self) -> Vec<Choice> {
		if self.human_turn() {
			self.game.legal_choices(me())
		} else {
			Vec::new()
		}
	}

	/// A choice in words, for buttons and popups.
	pub fn label(&self, choice: &Choice) -> String {
		match (choice, self.decision()) {
			// Named for what it let through: the undo timeline lists your passes.
			(Choice::Pass, Some(Decision::Priority)) => match self.view().chain.last() {
				Some(top) => format!(
					"Pass: let {} resolve",
					self.pool
						.get(&top.card)
						.map_or("it", |card| card.name.as_str())
				),
				None => "Pass (let the chain resolve)".into(),
			},
			(Choice::Pass, Some(Decision::Focus { battlefield })) => {
				format!("Pass Focus · {}", self.narrator().battlefield(*battlefield))
			}
			(Choice::KeepOnTop, Some(Decision::Predict { .. })) if self.puts_back() => {
				"Put it on the top".into()
			}
			(Choice::Recycle, Some(Decision::Predict { .. })) if self.puts_back() => {
				"Put it on the bottom".into()
			}
			_ => personal(&self.narrator().choice(choice)),
		}
	}

	/// A pick of the human (select, then confirm). It is applied at once when it is not part
	/// of a question; a play, ability or Hide that leads into questions opens a batch. In a
	/// question, a pick after which more is asked is applied but not sent; one that finishes
	/// the action waits for Confirm, unless it is a listed answer (`row`: a labeled button is
	/// its own confirmation). The held pick picked again is dropped.
	pub fn pick(&mut self, choice: Choice, row: bool) {
		if self.replay.is_some() || !self.human_turn() {
			return;
		}
		if self.waiting_undo() {
			self.status = Some(format!(
				"Waiting for {} to answer your undo.",
				self.opponent_name
			));
			return;
		}
		let question = self.decision().is_some_and(is_question);
		if !question {
			if self.batch.is_none() && starts_action(&choice) && self.leads_on(&choice) {
				self.batch = Some(Batch {
					from: self.game.journal().len(),
					applied: Vec::new(),
					unsent: Vec::new(),
					held: None,
				});
				self.apply_held(choice);
			} else {
				self.apply(choice);
			}
			return;
		}
		if let Some(batch) = &mut self.batch
			&& batch.held.as_ref() == Some(&choice)
		{
			batch.held = None;
			self.revision += 1;
			return;
		}
		// Tried on the game as it is now only (`Engine::sim`): not on a copy of its history.
		let mut preview = self.game.sim();
		if preview.player() != Some(me()) || !preview.legal().contains(&choice) {
			self.status = Some("Rejected: not an answer to this question".to_string());
			return;
		}
		preview.apply(choice.clone());
		let more = asks(preview.pending());
		if !more && row {
			self.apply(choice);
			return;
		}
		let from = self.game.journal().len();
		let batch = self.batch.get_or_insert_with(|| Batch {
			from,
			applied: Vec::new(),
			unsent: Vec::new(),
			held: None,
		});
		batch.held = None;
		if more {
			self.apply_held(choice);
		} else {
			batch.held = Some(choice);
			self.revision += 1;
		}
	}

	/// Whether a choice leads into a question for the human (tried on the game as it is now,
	/// without its history).
	fn leads_on(&self, choice: &Choice) -> bool {
		let mut preview = self.game.sim();
		if preview.player() != Some(me()) || !preview.legal().contains(choice) {
			return false;
		}
		preview.apply(choice.clone());
		asks(preview.pending())
	}

	/// The action the question asked now belongs to.
	fn open_action(&self) -> Option<OpenAction> {
		if !self.decision().is_some_and(is_question) {
			return None;
		}
		let state = self.game.state();
		let depth = state.chain.len();
		let resolving = |item: &ChainItem| OpenAction::Resolving(item.card, depth);
		Some(match &state.prompt {
			Some(Prompt::Play(draft)) => OpenAction::Play(draft.card),
			Some(Prompt::Target(trigger) | Prompt::UseAbility(trigger) | Prompt::Mode(trigger)) => {
				OpenAction::Ability(trigger.source, depth)
			}
			Some(Prompt::Activate(activation)) => OpenAction::Ability(activation.source, depth),
			Some(Prompt::Destination(at)) => {
				OpenAction::Ability(state.chain.get(*at).map(|item| item.card)?, *at)
			}
			Some(Prompt::Pay(payment)) => match &payment.action {
				PaidAction::Play(draft) => OpenAction::Play(draft.card),
				PaidAction::Activate { source, .. } => OpenAction::Ability(*source, depth),
				PaidAction::Hide { card, .. } => OpenAction::Hide(*card),
				PaidAction::Trigger { trigger, .. } => OpenAction::Ability(trigger.source, depth),
				PaidAction::Resolving { item, .. } => resolving(item),
				PaidAction::Move(_) => OpenAction::Asked(std::mem::discriminant(self.decision()?)),
			},
			Some(Prompt::Token(placing)) => resolving(&placing.item),
			Some(Prompt::Resolve(step)) => resolving(&step.item),
			Some(Prompt::PayOr { item, .. }) => resolving(item),
			Some(Prompt::Pick(picking)) => resolving(&picking.item),
			_ => match self.decision()? {
				Decision::UseReplacement { unit, .. } => OpenAction::Replacing(*unit),
				decision => OpenAction::Asked(std::mem::discriminant(decision)),
			},
		})
	}

	/// Applies a pick of the open batch: the board moves on, the other player hears of it on
	/// Confirm.
	fn apply_held(&mut self, choice: Choice) {
		let at = self.game.journal().len();
		self.note_label(&choice);
		let asked = self.open_action();
		match self.game.apply(me(), choice.clone()) {
			Ok(_) => {
				self.status = None;
				self.redo.follow(me(), &choice);
				let hash = self.game.state_hash();
				// The choice that starts an action belongs to the one it opened.
				let action = asked.or_else(|| self.open_action());
				if let Some(batch) = &mut self.batch {
					batch.unsent.push(crate::lan::Message::Choice {
						at,
						choice: choice.clone(),
						hash,
					});
					batch.applied.push(Pick { choice, action });
				}
			}
			Err(error) => self.status = Some(format!("Rejected: {error}")),
		}
		self.after_change();
	}

	/// Where the open action's marks are in the batch's applied picks.
	fn marked(&self) -> Vec<usize> {
		let Some(batch) = &self.batch else {
			return Vec::new();
		};
		let open = self.open_action();
		batch
			.applied
			.iter()
			.enumerate()
			.filter(|(_, pick)| {
				pick.action == open
					&& (!starts_action(&pick.choice)
						|| matches!(
							pick.choice,
							Choice::Activate {
								target: Some(_),
								..
							}
						))
			})
			.map(|(position, _)| position)
			.collect()
	}

	/// The picks of the open action to mark on the board, in order, the held one last. The
	/// choice that started it is one only when it named a target.
	pub fn marks(&self) -> Vec<Choice> {
		let Some(batch) = &self.batch else {
			return Vec::new();
		};
		self.marked()
			.into_iter()
			.map(|position| &batch.applied[position].choice)
			.chain(batch.held.iter())
			.cloned()
			.collect()
	}

	/// Where the open action begins in the batch's applied picks.
	fn open_from(&self) -> Option<usize> {
		let open = self.open_action();
		self.batch
			.as_ref()?
			.applied
			.iter()
			.position(|pick| pick.action == open)
	}

	/// Whether Cancel has something of the open action to take back.
	pub fn cancels(&self) -> bool {
		self.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
			|| self.open_from().is_some()
	}

	/// Whether taking the open question's picks back goes to an earlier one, or to before the
	/// card whose ability asks was played: nothing asked now is given up by it.
	pub fn goes_back(&self) -> bool {
		let Some(batch) = &self.batch else {
			return false;
		};
		let first = self.open_from().map(|position| &batch.applied[position]);
		first.is_some_and(|pick| match pick.choice {
			Choice::Play { .. } => !matches!(pick.action, Some(OpenAction::Play(_))),
			_ => !starts_action(&pick.choice),
		})
	}

	fn hold_sends(&mut self) {
		if self.saves_first
			&& let Some(link) = &mut self.link
		{
			link.hold();
		}
	}

	/// Sends the batch: the picks applied so far to the other player, then the held one.
	pub fn confirm(&mut self) {
		if self.waiting_undo() || self.stopped() {
			return;
		}
		let Some(batch) = self.batch.take() else {
			return;
		};
		self.refuse_undo();
		self.hold_sends();
		if let Some(link) = &mut self.link {
			for message in &batch.unsent {
				link.send(message);
			}
		}
		match batch.held {
			Some(choice) => self.apply(choice),
			None => self.revision += 1,
		}
	}

	/// Drops every pick of the batch: back to before the first.
	pub fn cancel_batch(&mut self) {
		let Some(batch) = self.batch.take() else {
			return;
		};
		if !batch.applied.is_empty() {
			self.rewind(batch.from);
		}
		self.status = Some("Picks cleared.".into());
		self.revision += 1;
	}

	/// Drops the picks of the open action, and keeps those of the actions before it. False
	/// when it has none.
	pub fn cancel_open(&mut self) -> bool {
		if !self.cancels() {
			return false;
		}
		match self.open_from() {
			Some(0) => self.cancel_batch(),
			Some(position) => {
				self.pick_again(|picks| picks.truncate(position));
				self.status = Some("Picks cleared.".into());
			}
			None => self.drop_held(),
		}
		true
	}

	fn drop_held(&mut self) {
		if let Some(batch) = &mut self.batch {
			batch.held = None;
			if batch.applied.is_empty() {
				self.batch = None;
			}
		}
		self.revision += 1;
	}

	/// Takes the batch back and makes again the picks `keep` leaves, until one no longer fits
	/// (then false).
	fn pick_again(&mut self, keep: impl FnOnce(&mut Vec<Choice>)) -> bool {
		let Some(batch) = &mut self.batch else {
			return true;
		};
		let mut picks: Vec<Choice> = std::mem::take(&mut batch.applied)
			.into_iter()
			.map(|pick| pick.choice)
			.collect();
		keep(&mut picks);
		let from = batch.from;
		batch.unsent.clear();
		batch.held = None;
		self.rewind(from);
		let mut fits = true;
		for choice in picks {
			fits = self.legal().contains(&choice);
			if !fits {
				break;
			}
			self.apply_held(choice);
		}
		if self
			.batch
			.as_ref()
			.is_some_and(|batch| batch.applied.is_empty())
		{
			self.batch = None;
		}
		self.revision += 1;
		fits
	}

	/// The place in the applied picks of the mark at `index`, when taking it back means
	/// picking again; the held pick and an action's own target are taken back here.
	fn mark_taken_back(&mut self, index: usize) -> Option<usize> {
		let marked = self.marked();
		let Some(position) = marked.get(index).copied() else {
			if index == marked.len() {
				self.drop_held();
			}
			return None;
		};
		if starts_action(&self.batch.as_ref()?.applied[position].choice) {
			self.cancel_open();
			return None;
		}
		Some(position)
	}

	/// Goes back to the pick at `index` (of `marks`): it and every pick after it are taken
	/// back, the ones before it made again, so that one is asked again.
	pub fn unpick_from(&mut self, index: usize) {
		if let Some(position) = self.mark_taken_back(index) {
			self.pick_again(|picks| picks.truncate(position));
			self.status = None;
		}
	}

	/// Takes back the mark at `index` (of `marks`): the picks are made again without it, and
	/// any that no longer fits is dropped with the rest after it.
	pub fn unpick(&mut self, index: usize) {
		if let Some(position) = self.mark_taken_back(index) {
			let fits = self.pick_again(|picks| {
				picks.remove(position);
			});
			if !fits {
				self.status = Some("A later pick no longer fits: pick again.".into());
			}
		}
	}

	/// Goes back to journal entry `to` without touching Redo (picks never sent).
	fn rewind(&mut self, to: usize) {
		if self.game.journal().len() > to
			&& let Err(error) = self.game.propose(me(), ProposalKind::Undo { to_entry: to })
		{
			self.status = Some(format!("Could not take the picks back: {error}"));
		}
		self.reread(false);
	}

	/// Applies a choice of the human (and tells the other player on the local network). An open
	/// batch is sent first.
	pub fn apply(&mut self, choice: Choice) {
		if self.syncing {
			self.status = Some(format!("Catching up with {}…", self.opponent_name));
			return;
		}
		if self.stopped() {
			self.status = Some("The game has stopped: it can't go on.".into());
			return;
		}
		if self.waiting_undo() {
			self.status = Some(format!(
				"Waiting for {} to answer your undo.",
				self.opponent_name
			));
			return;
		}
		self.refuse_undo();
		self.stepped = None;
		self.hold_sends();
		if let Some(batch) = self.batch.take()
			&& let Some(link) = &mut self.link
		{
			for message in &batch.unsent {
				link.send(message);
			}
		}
		let at = self.game.journal().len();
		self.note_label(&choice);
		match self.game.apply(me(), choice.clone()) {
			Ok(_) => {
				self.status = None;
				self.redo.follow(me(), &choice);
				let hash = self.game.state_hash();
				if let Some(link) = &mut self.link {
					link.send(&crate::lan::Message::Choice { at, choice, hash });
				}
			}
			Err(error) => self.status = Some(format!("Rejected: {error}")),
		}
		self.last_bot_action = Instant::now();
		self.after_change();
	}

	/// The other player's choice, given by a test in the place of their bot.
	#[cfg(any(test, feature = "testing"))]
	pub fn apply_theirs(&mut self, choice: Choice) {
		self.note_label(&choice);
		self.game.apply(them(), choice).unwrap();
		self.after_change();
	}

	/// Serves the link of a game with someone, and nothing else: what a menu over the
	/// table still lets through. True if something moved.
	pub fn link_tick(&mut self) -> bool {
		self.replay.is_none() && self.link.is_some() && self.remote_tick()
	}

	/// Lets the bot act (or auto-pass the human) once the delay passed. True if something moved.
	pub fn tick(&mut self, hold: bool) -> bool {
		if self.replay.is_some() {
			return self.replay_tick(hold);
		}
		if self.link.is_some() && !hold && self.remote_tick() {
			return true;
		}
		if self.syncing || self.stopped() {
			return false;
		}
		let Some(player) = self.deciding() else {
			return false;
		};
		if self.link.is_some() && player != me() {
			return false;
		}
		// The bot thinks while the table waits.
		let at = self.game.journal().len();
		let by_bot = player != me() || self.stand_in.is_some();
		if by_bot && !self.thinker(player).asked(at) {
			let far = self.thinker(player).wants_script();
			let ask = self.bot_ask(player, far);
			if ask.legal.is_empty() {
				self.status = Some(format!("Engine bug: {player} has no legal choice"));
				return false;
			}
			self.thinker(player).ask(ask);
		}
		if hold || self.last_bot_action.elapsed() < self.bot_delay || self.holding_step() {
			return false;
		}
		if !by_bot {
			return self.auto_pass_now();
		}
		// With no delay (tests, a game played out at once) the answer is waited for.
		let wait = self.bot_delay.is_zero();
		let Some(answer) = self.thinker(player).answer(at, wait) else {
			return false;
		};
		self.note_label(&answer.choice);
		match self.game.apply(player, answer.choice.clone()) {
			Ok(_) => self.redo.follow(player, &answer.choice),
			Err(error) => self.status = Some(format!("Bot choice rejected: {error}")),
		}
		self.last_bot_action = Instant::now();
		self.after_change();
		true
	}

	/// Passes a window for the player (`passed_for_you`). When they could have answered it
	/// (an opponent's item that aims at nothing of theirs), a toast says so and how to take
	/// it back; a pass that was the only answer says nothing.
	fn auto_pass_now(&mut self) -> bool {
		if !self.passed_for_you() {
			return false;
		}
		let could_react = self.legal().len() > 1;
		self.apply(Choice::Pass);
		if could_react {
			self.status = Some(AUTO_PASS_TOAST.to_string());
		}
		true
	}

	/// Whether the window open now is one the game passes for the player (`stops`), so it
	/// is no call for them.
	pub fn passed_for_you(&self) -> bool {
		// A pass would answer an undo question (no) or wait on yours: you decide.
		if self.undo_ask.is_some() {
			return false;
		}
		let reacting = matches!(
			self.decision(),
			Some(Decision::Priority | Decision::Focus { .. })
		);
		if self.stops == Stops::Always || !reacting {
			return false;
		}
		let legal = self.legal();
		if !legal.contains(&Choice::Pass) {
			return false;
		}
		legal.len() == 1 || (self.stops == Stops::Mine && self.chain_spares_you())
	}

	/// The window answers an opponent's spell or ability that chose targets, none of them
	/// yours (a unit, a gear, your legend): `Stops::Mine` passes it. A showdown's Focus, your
	/// own items and what chose nothing (it may hit everything) are not spared.
	pub fn chain_spares_you(&self) -> bool {
		if !matches!(self.decision(), Some(Decision::Priority)) {
			return false;
		}
		let state = self.game.state();
		let Some(item) = state.chain.last() else {
			return false;
		};
		if item.controller == me() {
			return false;
		}
		let targets: Vec<_> = std::iter::once(item.target)
			.chain(item.later_targets.iter().copied())
			.chain(
				item.repeats
					.iter()
					.flat_map(|repeat| repeat.targets.iter().copied()),
			)
			.flatten()
			.collect();
		!targets.is_empty()
			&& targets
				.iter()
				.all(|target| state.object(*target).controller != me())
	}

	/// The human gives up: the game ends at once.
	pub fn concede(&mut self) {
		match self.game.concede(me()) {
			Ok(_) => {
				if let Some(link) = &mut self.link {
					link.send(&crate::lan::Message::Concede);
				}
			}
			Err(error) => self.status = Some(format!("Concede refused: {error}")),
		}
		self.after_change();
	}

	/// The game was taken back: the log is read again from the start, quietly, since those
	/// events already played (no cards fly, nothing is revealed again). `undone`: by an undo,
	/// which leaves a mark in the log where it landed (picks taken back and a game caught up
	/// leave none).
	fn reread(&mut self, undone: bool) {
		// What the bot planned and saw belongs to the game before: it starts over.
		self.bot = crate::thinker::thinker(
			self.bot_kind,
			&self.pool,
			self.seed ^ self.game.journal().len() as u64,
		);
		if self.stand_in.is_some() {
			self.watch();
		}
		// A reveal shown before the undo belongs to what was taken back.
		self.reveal = None;
		self.log.clear();
		self.narrated = 0;
		// Where the game was taken back to stays marked in the log; a mark further on went
		// with what was taken back.
		let at = self.game.log().len();
		self.undone
			.retain(|mark| *mark < at || (!undone && *mark == at));
		if undone {
			self.undone.push(at);
		}
		self.quiet = true;
		self.after_change();
		self.quiet = false;
	}

	fn after_change(&mut self) {
		self.revision += 1;
		let viewer = self.viewer();
		let start = self.narrated;
		let fresh = self
			.game
			.events_for(&self.game.log()[self.narrated..], viewer);
		self.narrated = self.game.log().len();
		if !self.quiet {
			self.note_reveals(&fresh);
			// Cards looked at with a question about them show in the question instead.
			if self.reveal.as_ref().is_some_and(|reveal| reveal.look)
				&& matches!(self.decision(), Some(Decision::Dig { .. }))
			{
				self.reveal = None;
			}
			self.fresh.extend(fresh.iter().cloned());
		}
		if self.fresh.len() > 400 {
			let excess = self.fresh.len() - 400;
			self.fresh.drain(..excess);
		}
		for event in &fresh {
			if let arbiter_x_kernel_rift::Event::GameStarted { first_player } = event {
				self.first_player = Some(*first_player);
			}
		}
		let narrator = Narrator::new(&self.pool, self.game.state(), viewer);
		let undone = LogLine {
			text: "Taken back to here".to_string(),
			card: None,
			links: Vec::new(),
			kind: LogKind::Undo,
			mine: None,
		};
		if start == 0 && self.log.is_empty() && self.undone.contains(&0) {
			self.log.push(undone.clone());
		}
		for (index, event) in fresh.iter().enumerate() {
			use arbiter_x_kernel_rift::Event;
			use arbiter_x_kernel_rift::narrate::Tone;
			if let Some(line) = narrator.event(event) {
				let kind = match event {
					Event::TurnStarted { .. } => LogKind::Turn,
					Event::ShowdownStarted { .. } | Event::CombatStarted { .. } => LogKind::Fight,
					Event::PointsGained { .. } => LogKind::Score,
					Event::GameWon { .. } => LogKind::Win,
					Event::UnitKilled { .. } => LogKind::Kill,
					_ => match line.tone {
						Tone::Detail => LogKind::Detail,
						Tone::Header => LogKind::Fight,
						Tone::Highlight | Tone::Normal => LogKind::Normal,
					},
				};
				let named = narrator.event_cards(event);
				let said = linked_line(
					&personal(&plain(&line.text)),
					named
						.iter()
						.filter_map(|card| {
							self.pool
								.get(card)
								.map(|def| (def.name.clone(), card.clone()))
						})
						.collect(),
				);
				self.log.push(LogLine {
					text: said.text,
					links: said.links,
					card: named.into_iter().next(),
					kind,
					mine: line.actor.map(|actor| actor == me()),
				});
			}
			// An undo landed after this event.
			if self.undone.contains(&(start + index + 1)) {
				self.log.push(undone.clone());
			}
		}
		if self.log.len() > 500 {
			let excess = self.log.len() - 500;
			self.log.drain(..excess);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::personal;

	#[test]
	fn the_log_speaks_to_the_player() {
		let cases = [
			("P1 passes.", "You pass."),
			("P1 draws a card.", "You draw a card."),
			("P1 banishes Mira.", "You banish Mira."),
			("P1 readies Bram.", "You ready Bram."),
			(
				"P2 plays Bram → P2's base.",
				"Opponent plays Bram → their base.",
			),
			("Combat: P1 attacks P2", "Combat: You attack the opponent"),
			("Turn 4 · P1", "Turn 4 · You"),
			("P1's Recruit dies.", "Your Recruit dies."),
			("Mira [P1] takes 2 damage.", "Mira [yours] takes 2 damage."),
			("Recruit [P2] dies.", "Recruit [theirs] dies."),
			("⇄ P1 takes control of Bolt.", "⇄ You take control of Bolt."),
			("P1 +1 for conquering → 3", "You +1 for conquering → 3"),
			("Drago plays.", "Drago plays."),
			("APP12 stays", "APP12 stays"),
			("P1 keeps their hand.", "You keep your hand."),
			("P2 keeps their hand.", "Opponent keeps their hand."),
			(
				"P1 looks at the top card of their deck. P2 passes.",
				"You look at the top card of your deck. Opponent passes.",
			),
			// Yours are "their" cards of a sentence about you; the other player's base is not.
			(
				"P1 moves their Bram → P2's base.",
				"You move your Bram → their base.",
			),
			("P1 takes P2's base now.", "You take their base now."),
		];
		for (line, want) in cases {
			assert_eq!(personal(line), want, "{line}");
		}
	}
	/// A log line has no symbols: a cost is said in words, any other bracket stays.
	#[test]
	fn a_cost_in_the_log_is_said_in_words() {
		for (line, want) in [
			("P1 adds [Mind].", "P1 adds 1 Mind Power."),
			(
				"P1 adds {1}[Fury][Fury] (only to play spells).",
				"P1 adds 1 Energy and 2 Fury Power (only to play spells).",
			),
			("add [Rainbow]", "add 1 Power of any domain"),
			(
				"Tilly [yours] is [Mighty] {x}",
				"Tilly [yours] is [Mighty] {x}",
			),
		] {
			assert_eq!(super::log::plain(line), want);
		}
	}
}
