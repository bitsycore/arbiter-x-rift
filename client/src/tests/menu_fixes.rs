//! The menus' small jobs: a finished game removed, the key list, a picker with no deck, a
//! file dropped during a game, the domains' names.

use super::*;
use crate::client::Client;
use crate::riftbound::front::{DeckFilter, Hit, KEYS, SettingsTab};
use crate::riftbound::history::{self, GameRecord};

/// A folder of this test's own, empty: the player's files are never touched.
fn scratch(name: &str) -> PathBuf {
	let dir = std::env::temp_dir().join(format!("axtable-menu-{name}-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	dir
}

/// An app on the checkout's packs, its player's files in `dir`.
fn app_in(dir: &Path) -> App {
	let mut app = App::new(cards_for(dir.to_path_buf()), 5);
	app.react_time = None;
	app
}

/// The page as it stands, wide and on a phone, into `menu-NAME.png`.
fn shoot(app: &mut App, name: &str) {
	for (size, (width, height)) in [("wide", (1600, 900)), ("phone", (390, 844))] {
		// The page has come in, and what it kept from the other size is drawn again.
		draw_at(app, width, height);
		std::thread::sleep(Duration::from_millis(400));
		picture(
			app,
			shots_dir().join(format!("menu-{name}-{size}.png")),
			(width, height),
		);
	}
}

/// Remove on a finished game asks first, then removes that game's file and no other: the
/// other games and the saves stay. A file dropped while it asks takes the question back.
#[test]
fn a_finished_game_is_removed() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("remove");
	let mut app = app_in(&dir);
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 4, false);
	let record = GameRecord::snapshot(app.session.as_ref().unwrap());
	for (finished, won) in [(1_000, Some(true)), (2_000, Some(false)), (3_000, None)] {
		let game = GameRecord {
			finished,
			won,
			..record.clone()
		};
		history::save(&dir, &game).unwrap();
	}
	history::save_as(&dir, &record).unwrap();
	let ends = |dir: &Path| -> Vec<u64> {
		history::list(dir)
			.iter()
			.map(|saved| saved.record.finished)
			.collect()
	};
	app.open_menu();
	click_front(&mut app, Hit::Go(Page::History));
	shoot(&mut app, "history");
	click_front(&mut app, Hit::DeleteGame(1));
	assert_eq!(
		ends(&dir),
		[3_000, 2_000, 1_000],
		"one click removed a game"
	);
	shoot(&mut app, "history-ask");
	click_front(&mut app, Hit::AskNo);
	assert_eq!(ends(&dir), [3_000, 2_000, 1_000]);
	click_front(&mut app, Hit::DeleteGame(1));
	click_front(&mut app, Hit::AskYes);
	assert_eq!(ends(&dir), [3_000, 1_000]);
	assert_eq!(app.front.history.len(), 2);
	assert_eq!(history::saves(&dir).len(), 1, "the save stays");
	// Another game comes into the list while one is asked about.
	click_front(&mut app, Hit::DeleteGame(0));
	app.import_game(&history::exported(&record, true).unwrap());
	assert!(app.front.ask.is_none(), "the list moved under the question");
	assert_eq!(ends(&dir).len(), 3);
	// A phone's row opens the game's page, clear of its buttons; Watch is there.
	draw_at(&mut app, 390, 844);
	let row = app.front.input.rect_of(&Hit::Game(0)).unwrap().center();
	click(&mut app, row.x, row.y);
	assert_eq!(app.front.page, Page::Game);
	click_front(&mut app, Hit::WatchAt(0));
	assert!(app.session.as_ref().unwrap().replay.is_some());
	app.flush_saves();
	let _ = std::fs::remove_dir_all(&dir);
}

/// Every key the table takes is in the Settings page's list, and no letter it does not take.
#[test]
fn the_key_list_is_whole() {
	let listed = |key: &str| KEYS.iter().any(|(name, _)| *name == key);
	for letter in 'a'..='z' {
		let mut app = test_app(5);
		let taken = app.key(crate::client::Key::Letter(letter));
		assert_eq!(
			listed(&letter.to_uppercase().to_string()),
			taken,
			"the key {letter}"
		);
	}
	for key in ["Space", "Esc", "← →", "F11"] {
		assert!(listed(key), "{key}");
	}
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	click_front(&mut app, Hit::Go(Page::Settings));
	for (tab, name) in [
		(SettingsTab::General, "keys-game"),
		(SettingsTab::Display, "keys-display"),
	] {
		click_front(&mut app, Hit::SettingsTab(tab));
		shoot(&mut app, name);
	}
}

/// A deck picker with nothing in it says why and leads on: to the builder, the import and
/// the Packs tab with no deck at all, to Packs with no card, and to Clear when the filters
/// hide every deck.
#[test]
fn a_picker_without_a_deck_leads_to_one() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("no-deck");
	let mut app = app_in(&dir);
	app.front.go(Page::Play);
	app.front.picking_yours = true;
	app.front.deck_filter = DeckFilter::Mine;
	shoot(&mut app, "picker-filtered");
	click_front(&mut app, Hit::ClearDeckFilters);
	assert_eq!(app.front.deck_filter, DeckFilter::All);
	let Cards::Pack(catalog) = &mut app.cards else {
		unreachable!("the checkout's packs are read");
	};
	catalog.decks.clear();
	shoot(&mut app, "picker-empty");
	click_front(&mut app, Hit::ImportDeck);
	assert!(app.front.import_text.is_some());
	app.front.back();
	click_front(&mut app, Hit::SettingsTab(SettingsTab::Packs));
	assert_eq!(app.front.page, Page::Settings);
	assert_eq!(app.front.settings_tab, SettingsTab::Packs);
	app.front.go(Page::Play);
	app.front.picking_theirs = true;
	click_front(&mut app, Hit::NewDeck);
	assert_eq!(app.front.page, Page::Builder);
	// No card at all: a deck cannot be built, only a pack helps.
	let Cards::Pack(catalog) = &mut app.cards else {
		unreachable!("the checkout's packs are read");
	};
	catalog.collection.clear();
	app.front.go(Page::Play);
	app.front.picking_yours = true;
	shoot(&mut app, "picker-no-cards");
	assert!(app.front.input.rect_of(&Hit::NewDeck).is_none());
	let packs_tab = Hit::SettingsTab(SettingsTab::Packs);
	assert!(app.front.input.rect_of(&packs_tab).is_some());
	let _ = std::fs::remove_dir_all(&dir);
}

/// A file dropped during a game: the table stays, the game too, and the status line says
/// what became of the file.
#[test]
fn a_file_dropped_during_a_game_is_answered() {
	if !packs().exists() {
		return;
	}
	let dir = scratch("drop");
	let mut app = app_in(&dir);
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 4, false);
	let session = app.session.as_ref().unwrap();
	let hash = session.game.state_hash();
	let text = history::exported(&GameRecord::snapshot(session), true).unwrap();
	let (game, bad, pack) = (
		dir.join("sent.axgame"),
		dir.join("bad.axgame"),
		dir.join("notes.txt"),
	);
	// The autosave makes the folder too, on its own thread: maybe later than this.
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(&game, text).unwrap();
	std::fs::write(&bad, "hello").unwrap();
	std::fs::write(&pack, "hello").unwrap();
	for (file, said, shot) in [
		(game, "Game imported", "drop-game"),
		(bad, "Not imported: ", "drop-bad"),
		(pack, "Not installed: ", "drop-pack"),
	] {
		app.session.as_mut().unwrap().status = None;
		app.files_opened(vec![file]);
		assert!(matches!(app.screen, Screen::Game));
		let session = app.session.as_ref().unwrap();
		assert_eq!(session.game.state_hash(), hash);
		let status = session.status.clone().unwrap_or_default();
		assert!(status.starts_with(said), "{status:?}");
		assert!(!status.contains(&*dir.to_string_lossy()), "{status:?}");
		shoot(&mut app, shot);
	}
	assert_eq!(history::list(&dir).len(), 1, "the game is in the history");
	app.flush_saves();
	let _ = std::fs::remove_dir_all(&dir);
}

/// A domain's name is the one its icon is found by in a text.
#[test]
fn domains_have_names() {
	use arbiter_x_kernel_rift::cards::Domain;
	for domain in [
		Domain::Fury,
		Domain::Calm,
		Domain::Mind,
		Domain::Body,
		Domain::Chaos,
		Domain::Order,
	] {
		let name = domains::domain_name(domain);
		assert_eq!(Domain::named(name), Some(domain));
	}
}

/// With other games in the program the hub has a way back to their choice: the running game is
/// on disk as when the window closes, and Riftbound opened again resumes it.
#[test]
fn the_choice_of_a_game_is_one_click_from_the_hub_and_loses_nothing() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	draw_at(&mut app, 1600, 900);
	assert!(app.front.input.rect_of(&Hit::Games).is_none(), "alone");
	arbiter_x_table::games::offer(|| {
		let game = arbiter_x_table::games::entries()[0].game();
		let open = || Err::<Box<dyn Client>, String>("closed".into());
		vec![(game, Box::new(open)), (game, Box::new(open))]
	});
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Novice)
		.unwrap();
	drive_human(&mut app, 6, false);
	let hash = app.session.as_ref().unwrap().game.state_hash();
	let Cards::Pack(catalog) = &app.cards else {
		unreachable!("real cards")
	};
	let files = catalog.user_dir.clone();
	app.open_menu();
	for (width, height) in [(390, 844), (1280, 900)] {
		draw_at(&mut app, width, height);
		assert!(app.front.input.rect_of(&Hit::Games).is_some());
	}
	click_front(&mut app, Hit::Games);
	let chooser = Client::next(&mut app).expect("the choice of a game");
	assert!(Client::next(&mut app).is_none(), "once");
	drop(app);
	drop(chooser);
	let mut again = App::new(cards_for(files), 6);
	click_front(&mut again, Hit::Resume);
	assert_eq!(again.session.as_ref().unwrap().game.state_hash(), hash);
}
