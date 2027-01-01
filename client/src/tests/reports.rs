//! The bug report: from a game its game is in it, from the menus one is chosen; what is sent
//! reaches the server's folder, and what is not sent is kept to send again.

use super::*;
use crate::riftbound::front::{Field, Hit};
use crate::riftbound::history::{self, GameRecord};
use crate::riftbound::lan;
use arbiter_x_play::report::From;

/// A folder of this test's own, empty: the player's files are never touched.
fn scratch(name: &str) -> PathBuf {
	let dir = std::env::temp_dir().join(format!("axtable-report-{name}-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	dir
}

/// An app on the checkout's packs, its player's files in `dir`, a game begun.
fn app_in(dir: &Path) -> App {
	let mut app = App::new(cards_for(dir.to_path_buf()), 5);
	app.react_time = None;
	app.front.still = true;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 6, false);
	app
}

/// The page as it stands, wide and on a phone, into `report-NAME-SIZE.png`.
fn shoot(app: &mut App, name: &str) {
	for (size, (width, height)) in [
		("wide", (1600, 900)),
		("phone", (390, 844)),
		("short", (1200, 560)),
	] {
		draw_at(app, width, height);
		std::thread::sleep(Duration::from_millis(400));
		picture(
			app,
			shots_dir().join(format!("report-{name}-{size}.png")),
			(width, height),
		);
	}
}

/// Presses a button of the pause menu.
fn pause(app: &mut App, wanted: app::PauseButton) {
	app.open_pause();
	draw_at(app, 1600, 900);
	let (_, buttons) = app.pause_rects();
	let (_, rect) = buttons
		.iter()
		.find(|(button, _)| *button == wanted)
		.unwrap();
	click(app, rect.center_x(), rect.center_y());
}

/// A report's files, the game read as the History page's Import does.
struct Written {
	message: String,
	info: String,
	game: Option<(GameRecord, bool)>,
}

/// The report as it would be sent, read back.
fn written(app: &App) -> Written {
	let mut files = app.report_files(&app.front.report).unwrap().into_iter();
	let (Some(("message.txt", message)), Some(("info.txt", info))) = (files.next(), files.next())
	else {
		panic!("the words, then the facts");
	};
	let game = files.next().map(|(name, game)| {
		assert_eq!(name, "game.axgame");
		history::imported(&game).unwrap()
	});
	Written {
		message,
		info,
		game,
	}
}

/// Waits for the server's answer.
fn answered(app: &mut App) {
	let started = std::time::Instant::now();
	while app.front.report.sending() {
		assert!(started.elapsed() < Duration::from_secs(10), "no answer");
		app.tick();
		std::thread::sleep(Duration::from_millis(5));
	}
}

#[test]
fn a_report_from_a_game_holds_it_and_reaches_the_server() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("game");
	let folder = dir.join("server");
	let mut app = app_in(&dir);
	app.front.settings.nickname = "Ann".into();
	app.front.settings.server = lan::test_server_with(lan::Limits {
		reports: Some(folder.clone()),
		..Default::default()
	});
	app.open_pause();
	shoot(&mut app, "pause");
	app.pause = false;
	let played = GameRecord::snapshot(app.session.as_ref().unwrap());
	pause(&mut app, app::PauseButton::Report);
	assert_eq!(app.front.page, Page::Report);
	let about = app.front.report.game().map(|game| game.from);
	assert_eq!(about, Some(From::Table));
	assert_eq!(app.front.focus(), Some(Field::Report));
	// Nothing written: nothing to send.
	click_front(&mut app, Hit::ReportSend);
	assert!(!app.front.report.sending());
	click_front(&mut app, Hit::Field(Field::Report));
	app.text("The unit did not move.");
	app.enter_text();
	app.text("It should have.");
	assert_eq!(
		app.front.report.text,
		"The unit did not move.\nIt should have."
	);
	shoot(&mut app, "game");
	// The game is there whole, as an exported one: it can be imported and played again.
	let said = written(&app);
	assert_eq!(said.message, format!("{}\n", app.front.report.text));
	assert!(said.info.contains("Game: riftbound\n"), "{}", said.info);
	assert!(said.info.contains("Player: Ann\n"));
	let (record, finished) = said.game.unwrap();
	assert!(!finished);
	assert_eq!(record.seed, played.seed);
	assert_eq!(record.state_hash, played.state_hash);
	assert_eq!(record.journal.len(), played.journal.len());
	// The player's id is theirs alone: a tag stands for it.
	let id = lan::player_id(&dir).unwrap();
	let tag = format!("Player id: {}\n", lan::player_tag(&id));
	assert!(said.info.contains(&tag));
	for (name, text) in app.report_files(&app.front.report).unwrap() {
		assert!(!text.contains(&id), "the secret id is sent in {name}");
	}
	std::fs::write(shots_dir().join("report-info.txt"), &said.info).unwrap();
	// Back with the caret in the field leaves at once, and what was written is kept.
	click_front(&mut app, Hit::Back);
	assert!(matches!(app.screen, Screen::Game));
	pause(&mut app, app::PauseButton::Report);
	assert!(app.front.report.text.starts_with("The unit"));
	click_front(&mut app, Hit::ReportSend);
	assert!(app.front.report.sending());
	// Pressed again meanwhile, it is not sent twice.
	click_front(&mut app, Hit::ReportSend);
	answered(&mut app);
	assert_eq!(app.front.said.as_deref(), Some("Report sent. Thank you!"));
	assert!(app.front.report.text.is_empty());
	assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
	// Back goes to the game it came from.
	click_front(&mut app, Hit::Back);
	assert!(matches!(app.screen, Screen::Game));
	app.flush_saves();
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_report_from_the_menus_is_about_the_game_chosen() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("menu");
	let mut app = app_in(&dir);
	let record = GameRecord::snapshot(app.session.as_ref().unwrap());
	for (finished, won) in [(1_000, Some(true)), (2_000, Some(false))] {
		let game = GameRecord {
			finished,
			won,
			..record.clone()
		};
		history::save(&dir, &game).unwrap();
	}
	history::save_as(&dir, &record).unwrap();
	app.open_menu();
	shoot(&mut app, "hub");
	click_front(&mut app, Hit::Report);
	// None is chosen for the player; the game left is there to choose.
	assert_eq!(app.front.report.about, None);
	let from: Vec<From> = (app.front.report.games.iter())
		.map(|game| game.from)
		.collect();
	assert_eq!(
		from,
		[From::Table, From::Save, From::Finished, From::Finished]
	);
	assert!(written(&app).game.is_none());
	shoot(&mut app, "menu");
	click_front(&mut app, Hit::ReportAbout(Some(3)));
	let (chosen, finished) = written(&app).game.unwrap();
	assert_eq!((chosen.finished, finished), (1_000, true));
	click_front(&mut app, Hit::ReportAbout(Some(1)));
	assert!(!written(&app).game.unwrap().1);
	shoot(&mut app, "chosen");
	// A server that takes none: said, and the words are kept.
	app.front.settings.server = lan::test_server();
	app.front.report.text = "Kept".into();
	click_front(&mut app, Hit::ReportSend);
	answered(&mut app);
	assert_eq!(
		app.front.report.trouble,
		"Report not sent: this server takes no bug reports"
	);
	shoot(&mut app, "refused");
	assert_eq!(app.front.report.text, "Kept");
	click_front(&mut app, Hit::Back);
	assert_eq!(app.front.page, Page::Hub);
	app.flush_saves();
	let _ = std::fs::remove_dir_all(&dir);
}

/// A replay is reported whole, with the step it was at.
#[test]
fn a_report_from_a_replay_holds_the_whole_game() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("replay");
	let mut app = app_in(&dir);
	let record = GameRecord::snapshot(app.session.as_ref().unwrap());
	history::save(&dir, &record).unwrap();
	app.open_menu();
	click_front(&mut app, Hit::Go(Page::History));
	click_front(&mut app, Hit::Watch(0));
	pause(&mut app, app::PauseButton::Report);
	let said = written(&app);
	let (sent, finished) = said.game.unwrap();
	assert!(finished);
	assert_eq!(sent.journal.len(), record.journal.len());
	assert!(said.info.contains("Replay: step "), "{}", said.info);
	app.flush_saves();
	let _ = std::fs::remove_dir_all(&dir);
}
