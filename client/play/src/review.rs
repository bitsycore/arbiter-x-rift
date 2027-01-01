//! The key moments of a finished game, for its player to look at once it is over: a win that
//! was there, an answer the searching bot would have given instead, a turn that left cards
//! and Energy. Each decision of the player's turns is searched again as they saw it (what was
//! hidden is guessed anew, never read), and only large gaps are told.
//!
//! The search runs on a few threads of its own, each taking its share of the decisions; a
//! browser's page has one thread and searches one decision a frame.

use std::sync::Arc;

use arbiter_x_kernel::search::{Budget, Found, Step, WIN, turn_search};
use arbiter_x_kernel::{JournalEntry, Pending, PlayerId, Policy, Viewer};
use arbiter_x_kernel_rift::narrate::Narrator;
use arbiter_x_kernel_rift::{CardPool, Choice, Decision, Game, Riftbound};
use arbiter_x_kernel_rift_bots::search::{RiftEvaluator, RiftPrior};
use arbiter_x_play::journal;

use crate::history::GameRecord;
#[cfg(target_arch = "wasm32")]
use crate::session::{me, opponent};
use crate::session::{personal, set_opponent, set_seat};
use crate::stats::{GameStats, POINT};

/// What an answer must lose against the bot's, in points, to be told.
const GAP: f32 = 0.9;
/// The bot's other answers told, and the turns left unused.
const MOST_OTHERS: usize = 3;
const MOST_IDLE: usize = 3;
/// The Energy left in a turn that is worth a line.
const MUCH_UNUSED: u32 = 3;
/// A win must be there whatever the hidden cards were: the guesses it is looked for on.
const WIN_WORLDS: u64 = 3;
/// The actions told of a line.
const LINE_SHOWN: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// The game could be won in this turn.
	Win,
	/// The bot would have answered otherwise.
	Other,
	/// Cards or Energy were left.
	Unused,
}

/// A moment of the game to look at again.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
	/// The journal's length there.
	pub at: usize,
	pub turn: u32,
	pub kind: Kind,
	pub title: String,
	pub text: String,
	/// What the answer given lost, in points (of an `Other`).
	pub loss: f32,
}

/// The turns that left cards or Energy: facts, read from the game's own numbers.
fn unused(stats: &GameStats) -> Vec<Moment> {
	let mut found: Vec<(u32, Moment)> = stats
		.turns
		.iter()
		.filter(|turn| turn.mine && (turn.idle || turn.unused >= MUCH_UNUSED))
		.map(|turn| {
			let title = if turn.idle {
				"A card to play, and none played".to_string()
			} else {
				format!("{} Energy left unused", turn.unused)
			};
			let text = if turn.idle && turn.unused > 0 {
				format!("{} Energy left unused", turn.unused)
			} else {
				String::new()
			};
			(
				turn.unused + if turn.idle { 100 } else { 0 },
				Moment {
					at: turn.at,
					turn: turn.number,
					kind: Kind::Unused,
					title,
					text,
					loss: 0.0,
				},
			)
		})
		.collect();
	found.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
	found.truncate(MOST_IDLE);
	found.into_iter().map(|(_, moment)| moment).collect()
}

/// The moments shown, in the game's order: every win missed, the largest gaps (one a turn),
/// and what was left unused.
fn chosen(found: &[Moment], facts: &[Moment]) -> Vec<Moment> {
	let mut shown: Vec<Moment> = Vec::new();
	let mut searched = found.to_vec();
	searched.sort_by(|a, b| {
		let win = |moment: &Moment| moment.kind != Kind::Win;
		win(a)
			.cmp(&win(b))
			.then(b.loss.total_cmp(&a.loss))
			.then(a.at.cmp(&b.at))
	});
	let mut others = 0;
	for moment in searched {
		let other = moment.kind == Kind::Other;
		if shown.iter().any(|held| held.turn == moment.turn) || (other && others >= MOST_OTHERS) {
			continue;
		}
		others += usize::from(other);
		shown.push(moment);
	}
	shown.extend_from_slice(facts);
	shown.sort_by_key(|moment| moment.at);
	shown
}

// ==================
// MARK: The search
// ==================

/// Searches again the decisions of a finished game that fall to it: one in `of`, from `slot`.
struct Reviewer {
	game: Game,
	journal: Vec<JournalEntry<Choice>>,
	at: usize,
	seat: PlayerId,
	slot: usize,
	of: usize,
	/// The decisions met.
	met: usize,
	/// The turn the player won in, where nothing was missed.
	won_in: Option<u32>,
	evaluator: RiftEvaluator,
	prior: RiftPrior,
	budget: Budget,
	worlds: u64,
}

impl Reviewer {
	fn new(
		pool: &Arc<CardPool>,
		record: &GameRecord,
		(slot, of): (usize, usize),
	) -> Result<Reviewer, String> {
		let game = arbiter_x_kernel_rift::new_game(
			record.setup.clone(),
			pool.clone(),
			record.seed,
			Policy::solo(),
		)
		.map_err(|error| error.to_string())?;
		let (nodes, worlds) = if cfg!(target_arch = "wasm32") {
			(800, 1)
		} else if arbiter_x_play::host::PHONE {
			(2_000, 2)
		} else {
			(6_000, 2)
		};
		Ok(Reviewer {
			game,
			journal: record.journal.clone(),
			at: 0,
			seat: PlayerId(record.seat),
			slot,
			of,
			met: 0,
			won_in: (record.won == Some(true)).then_some(record.turns),
			evaluator: RiftEvaluator::new(pool.clone()),
			prior: RiftPrior::new(pool.clone()),
			budget: Budget {
				nodes,
				time: None,
				widest: 8,
				deepest: 40,
			},
			worlds,
		})
	}

	/// Goes on to the next decision of its share and searches it. None: the game is through.
	fn step(&mut self) -> Option<Option<Moment>> {
		loop {
			let entry = self.journal.get(self.at)?.clone();
			let mut moment = None;
			let mut searched = false;
			if let JournalEntry::Choice { player, choice } = &entry
				&& *player == self.seat
				&& self.game.state().turn.player == self.seat
				&& !matches!(
					self.game.pending(),
					Pending::Awaiting {
						decision: Decision::Mulligan { .. },
						..
					}
				) {
				let legal = self.game.legal_choices(self.seat);
				if legal.len() > 1 {
					searched = self.met % self.of == self.slot;
					self.met += 1;
					if searched && let Some(picked) = legal.iter().position(|item| item == choice) {
						moment = self.judge(&legal, picked);
					}
				}
			}
			journal::apply(&mut self.game, &entry).ok()?;
			self.at += 1;
			if searched {
				return Some(moment);
			}
		}
	}

	/// The turn searched on a game the player could not tell from theirs.
	fn search(&self, seed: u64) -> Option<Found<Riftbound>> {
		let world = self.game.imagine(self.seat, seed)?;
		(world.legal() == self.game.legal_choices(self.seat)).then_some(())?;
		turn_search(&world, &self.evaluator, &self.prior, self.budget)
	}

	fn judge(&self, legal: &[Choice], picked: usize) -> Option<Moment> {
		let turn = self.game.state().turn.number;
		let seed = |world: u64| (self.at as u64) << 8 | world;
		let mut found = vec![self.search(seed(0))?];
		let best = found[0].best()?;
		let wins = |found: &Found<Riftbound>, index: usize| {
			found.scores[index].is_some_and(|score| score >= WIN / 2)
		};
		if wins(&found[0], best) {
			if self.won_in == Some(turn) || wins(&found[0], picked) {
				return None;
			}
			// Sure of it only when no guess of the hidden cards stops it.
			for world in 1..WIN_WORLDS {
				let again = self.search(seed(world))?;
				if !wins(&again, again.best()?) || wins(&again, picked) {
					return None;
				}
			}
			return self.missed_win(turn);
		}
		for world in 1..self.worlds {
			found.push(self.search(seed(world))?);
		}
		// The answer best on average, among those every guess tried.
		let average = |index: usize| {
			let mut total = 0i64;
			for found in &found {
				total += i64::from(found.scores[index]?.clamp(-WIN / 2, WIN / 2));
			}
			Some(total as f32 / found.len() as f32)
		};
		let given = average(picked)?;
		let (best, score) = (0..legal.len())
			.filter_map(|index| Some((index, average(index)?)))
			.max_by(|a, b| a.1.total_cmp(&b.1))?;
		let loss = (score - given) / POINT;
		// A game lost whatever is played says nothing of the answer.
		if loss < GAP || given <= (-WIN / 4) as f32 {
			return None;
		}
		// Taking back what was begun is no other play.
		if matches!(legal[best], Choice::CancelPlay | Choice::CancelMove) {
			return None;
		}
		let line = found[0].lines[best].as_ref()?;
		let given = self.journal[self.at..]
			.iter()
			.filter_map(|entry| match entry {
				JournalEntry::Choice { player, choice } => Some((*player, choice.clone())),
				_ => None,
			});
		// In the middle of an action (a target, a mode), the answer alone is told.
		let (instead, did, what) = if begins(self.game.pending()) {
			let line = line.iter().cloned();
			(self.told(line, 1), self.told(given, 1), "play")
		} else {
			let words = |index: usize| self.words(&self.game, &legal[index]);
			(words(best), words(picked), "choice")
		};
		(instead != did && !instead.is_empty()).then(|| Moment {
			at: self.at,
			turn,
			kind: Kind::Other,
			title: format!("The bot's {what}: {instead}"),
			text: format!("You: {did}"),
			loss,
		})
	}

	/// The win that was there, once its line was played to the end on the game as it was.
	fn missed_win(&self, turn: u32) -> Option<Moment> {
		let found = turn_search(&self.game.sim(), &self.evaluator, &self.prior, self.budget)?;
		let line = found.lines[found.best()?].as_ref()?;
		let mut game = self.game.clone();
		let mut answers = false;
		for (player, choice) in line {
			if *player != self.seat {
				answers |= game.legal_choices(*player).len() > 1;
			}
			game.apply(*player, choice.clone()).ok()?;
		}
		if !matches!(game.pending(), Pending::GameOver { winner: Some(winner) } if *winner == self.seat)
		{
			return None;
		}
		let mut text = self.told(line.iter().cloned(), LINE_SHOWN);
		if answers {
			text.push_str(". They had a card that could answer.");
		}
		Some(Moment {
			at: self.at,
			turn,
			kind: Kind::Win,
			title: "You could have won this turn".into(),
			text,
			loss: 0.0,
		})
	}

	/// The first `most` actions of a line from here, in words: the player's own, a card with
	/// its targets or a move with its units as one.
	fn told(&self, line: impl Iterator<Item = Step<Riftbound>>, most: usize) -> String {
		let mut game = self.game.clone();
		let mut actions: Vec<String> = Vec::new();
		for (player, choice) in line {
			if player == self.seat {
				let words = || self.words(&game, &choice);
				if begins(game.pending()) {
					if actions.len() == most {
						if most > 1 {
							actions.push("…".into());
						}
						break;
					}
					if choice != Choice::Pass || actions.is_empty() {
						actions.push(words());
					}
				} else if let Some(action) = actions.last_mut()
					&& matches!(
						choice,
						Choice::SelectMover { .. }
							| Choice::Target { .. }
							| Choice::Destination { .. }
					) {
					let words = words();
					// "Play it → your base": where to is enough.
					match (&choice, words.split_once("→")) {
						(Choice::Destination { .. }, Some((_, place))) => {
							action.push_str(" →");
							action.push_str(place);
						}
						_ => {
							action.push_str(", ");
							action.push_str(words.strip_prefix("Choose ").unwrap_or(&words));
						}
					}
				}
			}
			if game.apply(player, choice).is_err() {
				break;
			}
		}
		actions.join(" · ")
	}

	/// One answer in words.
	fn words(&self, game: &Game, choice: &Choice) -> String {
		let narrator = Narrator::new(game.rules().pool(), game.state(), Viewer::Player(self.seat));
		personal(&match choice {
			Choice::SelectMover { unit } | Choice::Target { unit } => narrator.card(*unit),
			choice => narrator.choice(choice),
		})
	}
}

/// Whether what is asked begins an action (else it is a part of one: a target, a mode).
fn begins(pending: &Pending<Decision>) -> bool {
	matches!(
		pending,
		Pending::Awaiting {
			decision: Decision::MainAction | Decision::Priority | Decision::Focus { .. },
			..
		}
	)
}

/// The decision `record` stands at after `at` entries, searched again.
#[cfg(any(test, feature = "testing"))]
pub fn judged(pool: &Arc<CardPool>, record: &GameRecord, at: usize) -> Option<Moment> {
	let mut reviewer = Reviewer::new(pool, record, (0, 1)).unwrap();
	for entry in &record.journal[..at] {
		journal::apply(&mut reviewer.game, entry).unwrap();
	}
	reviewer.at = at;
	let JournalEntry::Choice { choice, .. } = &record.journal[at] else {
		return None;
	};
	let legal = reviewer.game.legal_choices(reviewer.seat);
	let picked = legal.iter().position(|item| item == choice)?;
	reviewer.judge(&legal, picked)
}

// ==================
// MARK: Running
// ==================

#[cfg(not(target_arch = "wasm32"))]
type Told = (usize, usize, Option<Moment>);

/// A review going on, or done: what it found so far.
pub struct Review {
	found: Vec<Moment>,
	facts: Vec<Moment>,
	/// The journal's length, and how far each share is.
	total: usize,
	places: Vec<usize>,
	done: bool,
	#[cfg(not(target_arch = "wasm32"))]
	from: std::sync::mpsc::Receiver<Told>,
	#[cfg(not(target_arch = "wasm32"))]
	stop: Arc<std::sync::atomic::AtomicBool>,
	#[cfg(target_arch = "wasm32")]
	reviewer: Option<(Reviewer, u8, String)>,
}

/// What the other player is called in the review's sentences.
fn their_name(record: &GameRecord) -> String {
	if record.against_person() && record.bot != crate::session::LAN_OPPONENT {
		record.bot.clone()
	} else {
		"Opponent".into()
	}
}

impl Review {
	pub fn start(pool: &Arc<CardPool>, record: &GameRecord, stats: &GameStats) -> Review {
		let facts = unused(stats);
		let total = record.journal.len().max(1);
		#[cfg(not(target_arch = "wasm32"))]
		{
			let cores = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
			let shares = if arbiter_x_play::host::PHONE {
				2
			} else {
				(cores / 2).clamp(1, 6)
			};
			let (to, from) = std::sync::mpsc::channel();
			let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
			for slot in 0..shares {
				let (pool, record) = (pool.clone(), record.clone());
				let (to, stop) = (to.clone(), stop.clone());
				std::thread::spawn(move || {
					set_seat(PlayerId(record.seat));
					set_opponent(&their_name(&record));
					let Ok(mut reviewer) = Reviewer::new(&pool, &record, (slot, shares)) else {
						return;
					};
					while !stop.load(std::sync::atomic::Ordering::Relaxed)
						&& let Some(moment) = reviewer.step()
					{
						if to.send((slot, reviewer.at, moment)).is_err() {
							return;
						}
					}
				});
			}
			Review {
				found: Vec::new(),
				facts,
				total,
				places: vec![0; shares],
				done: false,
				from,
				stop,
			}
		}
		#[cfg(target_arch = "wasm32")]
		Review {
			found: Vec::new(),
			facts,
			total,
			places: vec![0],
			done: false,
			reviewer: Reviewer::new(pool, record, (0, 1))
				.ok()
				.map(|reviewer| (reviewer, record.seat, their_name(record))),
		}
	}

	/// Takes what was found since; true when something changed.
	#[cfg(not(target_arch = "wasm32"))]
	pub fn poll(&mut self) -> bool {
		use std::sync::mpsc::TryRecvError;
		let mut changed = false;
		while !self.done {
			match self.from.try_recv() {
				Ok((slot, at, moment)) => {
					self.places[slot] = at;
					self.found.extend(moment);
				}
				Err(TryRecvError::Empty) => break,
				Err(TryRecvError::Disconnected) => self.done = true,
			}
			changed = true;
		}
		changed
	}

	/// Searches the next decision; true while there was one.
	#[cfg(target_arch = "wasm32")]
	pub fn poll(&mut self) -> bool {
		if self.done {
			return false;
		}
		self.done = match &mut self.reviewer {
			Some((reviewer, seat, name)) => {
				// The table behind the page keeps its seat and its names.
				let before = (me(), opponent());
				set_seat(PlayerId(*seat));
				set_opponent(name);
				let step = reviewer.step();
				set_seat(before.0);
				set_opponent(&before.1);
				self.places[0] = reviewer.at;
				let ended = step.is_none();
				self.found.extend(step.flatten());
				ended
			}
			None => true,
		};
		true
	}

	/// How far it is, 0 to 1; none once it is done.
	pub fn progress(&self) -> Option<f32> {
		(!self.done).then(|| {
			let sum: usize = self.places.iter().sum();
			sum as f32 / (self.total * self.places.len()) as f32
		})
	}

	pub fn moments(&self) -> Vec<Moment> {
		chosen(&self.found, &self.facts)
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Review {
	/// The threads end with the page that asked.
	fn drop(&mut self) {
		self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
	}
}
