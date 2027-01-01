//! The pages of a finished game's numbers and of every game's, by clicks.

use super::*;
use crate::riftbound::stats::{self, Against, Scope};
use front::{Hit, Page, StatsTab};

/// From the end of a game to its page, a turn of it on the table, and back; then History
/// and the Statistics page, which counts what the history held. With pictures.
#[test]
fn from_the_end_of_a_game_to_the_statistics() {
	if !packs().exists() {
		return;
	}
	let shot = |app: &mut App, name: &str| {
		for (w, h) in [(1600, 900), (390, 844)] {
			// Once the page has faded in.
			draw_at(app, w, h);
			std::thread::sleep(Duration::from_millis(400));
			let png = render_png(app, w, h);
			std::fs::write(shots_dir().join(format!("stats-{name}-{w}x{h}.png")), png).unwrap();
		}
	};
	let mut app = App::new(real_cards(), 3);
	let Cards::Pack(catalog) = &app.cards else {
		panic!()
	};
	let dir = catalog.user_dir.clone();
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	play_for_human(&mut app, 100_000);
	app.refresh();
	app.tick();
	past_reveal(&mut app);
	assert!(stats::load(&dir).is_empty(), "the bot of the tests");
	shot(&mut app, "end");
	draw_at(&mut app, 1600, 900);
	let (_, buttons) = app.finish_rects();
	let (_, rect) = buttons
		.into_iter()
		.find(|(button, _)| *button == app::finish::FinishButton::Stats)
		.unwrap();
	let center = rect.center();
	click(&mut app, center.x, center.y);
	assert_eq!(app.front.page, Page::Game);
	shot(&mut app, "game");

	// A turn of the chart opens the game there; leaving comes back to the page.
	let turn = {
		let read = app.front.game.as_ref().unwrap().stats.as_ref().unwrap();
		read.turns[read.turns.len() / 2].at
	};
	click_front(&mut app, Hit::WatchAt(turn));
	assert!(app.replaying());
	let replay = app.session.as_ref().unwrap().replay.as_ref().unwrap();
	assert_eq!(replay.at, turn);
	app.leave_replay();
	assert_eq!(app.front.page, Page::Game);

	click_front(&mut app, Hit::Review);
	assert!(app.front.game.as_ref().unwrap().review.is_some());
	std::thread::sleep(Duration::from_secs(1));
	app.tick();
	shot(&mut app, "reviewing");
	if std::env::var("AX_SHOTS").is_ok() {
		let running = |app: &App| {
			let game = app.front.game.as_ref().unwrap();
			game.review.as_ref().unwrap().progress().is_some()
		};
		while running(&app) {
			app.tick();
			std::thread::sleep(Duration::from_millis(5));
		}
		shot(&mut app, "reviewed");
	}

	// The history's games, as if a player had played them before statistics were kept.
	let record = app.front.game.as_ref().unwrap().record.clone();
	let count = 14;
	for past in 0..count {
		let mut other = record.clone();
		other.finished -= past * 3_600;
		other.won = Some(past % 3 != 1);
		other.bot = ["skilled bot", "expert bot", "Robin"][past as usize % 3].into();
		history::save(&dir, &other).unwrap();
	}
	app.open_menu();
	let game = app.front.game.as_ref().unwrap();
	let searching = |review: &review::Review| review.progress().is_some();
	assert!(!game.review.as_ref().is_some_and(searching));
	shot(&mut app, "hub");
	click_front(&mut app, Hit::Go(Page::History));
	shot(&mut app, "history");
	click_front(&mut app, Hit::Game(1));
	assert_eq!(app.front.page, Page::Game);
	app.open_menu();
	click_front(&mut app, Hit::Go(Page::Statistics));
	assert!(!app.front.stats.waiting.is_empty());
	while !app.front.stats.waiting.is_empty() {
		assert!(app.tick());
	}
	assert_eq!(stats::load(&dir).len(), count as usize);
	for (tab, name) in [
		(StatsTab::Overview, "overview"),
		(StatsTab::Legends, "legends"),
		(StatsTab::Decks, "decks"),
		(StatsTab::Cards, "cards"),
	] {
		click_front(&mut app, Hit::StatsTab(tab));
		shot(&mut app, name);
	}
	let bots = Scope {
		against: Against::Bots,
		..Scope::default()
	};
	click_front(&mut app, Hit::StatsTab(StatsTab::Overview));
	click_front(&mut app, Hit::StatsScope(bots));
	assert_eq!(app.front.stats.scope, bots);
	shot(&mut app, "bots");
	app.flush_saves();
}
