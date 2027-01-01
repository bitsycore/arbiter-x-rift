//! The statistics' work: a game counted as it ends, the history's earlier games counted
//! while the Statistics page shows, a game's page opened, its review followed.

use super::*;
use crate::riftbound::front::GamePage;
use crate::riftbound::history::{self, GameRecord};
use crate::riftbound::review::Review;
use crate::riftbound::stats::{self, Reader, Summary};

impl App {
	/// Counts a game that just ended, keeps its summary, and leaves its page ready for the
	/// end panel.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn count_game(&mut self, record: GameRecord) {
		let Cards::Pack(catalog) = &self.cards else {
			return;
		};
		let read = Reader::read(self.pool(), &record);
		if stats::counts(&record)
			&& let Some(summary) = Summary::of(&record, read.as_ref().ok())
			&& let Err(error) = stats::add(&catalog.user_dir, vec![summary])
			&& let Some(session) = &mut self.session
		{
			session.status = Some(format!("This game was not counted: {error}"));
		}
		self.front.game = Some(GamePage {
			record,
			stats: read,
			review: None,
		});
	}

	/// The page of the game that just ended; Back returns to its table.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn open_finished(&mut self) {
		if self.front.game.is_none() {
			return;
		}
		self.open_menu();
		if let Cards::Pack(catalog) = &self.cards {
			self.front.history = history::list(&catalog.user_dir);
			self.front.saves = history::saves(&catalog.user_dir);
		}
		self.front.go(front::Page::Game);
		self.front.from_game = self.session.is_some();
	}

	/// The page of `Front.history[index]`.
	pub(super) fn open_game(&mut self, index: usize) {
		let Some(saved) = self.front.history.get(index) else {
			return;
		};
		let record = saved.record.clone();
		self.front.game = Some(GamePage {
			stats: Reader::read(self.pool(), &record),
			record,
			review: None,
		});
		self.front.go(front::Page::Game);
	}

	/// Starts the review of the game shown.
	pub(super) fn review_game(&mut self) {
		let pool = self.pool();
		if let Some(game) = &mut self.front.game
			&& let Ok(read) = &game.stats
		{
			game.review = Some(Review::start(&pool, &game.record, read));
		}
	}

	/// Goes on with what the page shown waits for; true when it changed.
	#[cfg_attr(not(feature = "test-cards"), allow(irrefutable_let_patterns))]
	pub(super) fn stats_tick(&mut self) -> bool {
		let shown = matches!(self.screen, Screen::Front).then_some(self.front.page);
		match shown {
			Some(front::Page::Game) => self
				.front
				.game
				.as_mut()
				.and_then(|game| game.review.as_mut())
				.is_some_and(Review::poll),
			Some(front::Page::Statistics) => {
				let Some(record) = self.front.stats.waiting.pop() else {
					return false;
				};
				let read = Reader::read(self.pool(), &record).ok();
				self.front
					.stats
					.games
					.extend(Summary::of(&record, read.as_ref()));
				if self.front.stats.waiting.is_empty()
					&& let Cards::Pack(catalog) = &self.cards
				{
					let page = &mut self.front.stats;
					match stats::add(&catalog.user_dir, std::mem::take(&mut page.games)) {
						Ok(()) => page.games = stats::load(&catalog.user_dir),
						Err(error) => self.front.say(format!("Not kept: {error}")),
					}
				}
				true
			}
			_ => false,
		}
	}
}
