//! Kept games: records, replays, the History page, the running game on disk.

use super::*;

/// A finished game is kept as a record; replayed, it reaches the same end, its timeline marks
/// every turn and the end, and seeking back and forth lands on the same games.
#[test]
fn finished_games_replay_and_seek() {
	for seed in 0..3 {
		let mut app = test_app(seed);
		play_for_human(&mut app, 100_000);
		let session = app.session.as_ref().unwrap();
		let record = history::GameRecord::of(session).expect("the game ended");
		let text = serde_json::to_string(&record).unwrap();
		let record: history::GameRecord = serde_json::from_str(&text).unwrap();
		let started = std::time::Instant::now();
		let mut replay = session::Session::replay(session.pool.clone(), &record).unwrap();
		let opened = started.elapsed();
		let total = record.journal.len();
		let marks = &replay.replay.as_ref().unwrap().marks;
		let turns = marks
			.iter()
			.filter(|mark| mark.kind == session::MarkKind::Turn)
			.count();
		assert_eq!(turns as u32, record.turns, "seed {seed}: one mark per turn");
		assert!(marks.iter().any(|mark| mark.kind == session::MarkKind::End));
		assert_eq!(replay.replay.as_ref().unwrap().at, 0);
		replay.seek(total);
		assert_eq!(replay.game.journal(), &record.journal[..]);
		assert!(matches!(
			replay.game.pending(),
			arbiter_x_kernel::Pending::GameOver { .. }
		));
		let end_hash = replay.game.state_hash();
		let started = std::time::Instant::now();
		replay.seek(total / 3);
		let back = started.elapsed();
		assert_eq!(replay.game.journal(), &record.journal[..total / 3]);
		replay.seek(total);
		assert_eq!(replay.game.state_hash(), end_hash, "seed {seed}");
		assert!(replay.legal().is_empty(), "nobody decides in a replay");
		eprintln!("seed {seed}: {total} steps, opened in {opened:?}, back a third in {back:?}");
		// The record keeps the engine and the end's hash; the replay reached it.
		assert_eq!(record.engine, arbiter_x_kernel_rift::VERSION);
		assert_eq!(record.state_hash, Some(end_hash), "seed {seed}");
		assert!(
			replay.status.is_none(),
			"seed {seed}: the same end, nothing said"
		);
	}
}

/// A record kept by another engine, another card pack or with another end says so: a toast
/// when it opens, and one when its replay reaches an end that is not the one kept. An older
/// file without these fields still reads.
#[test]
fn records_from_elsewhere_say_so() {
	let mut app = test_app(4);
	play_for_human(&mut app, 100_000);
	let session = app.session.as_ref().unwrap();
	let record = history::GameRecord::of(session).expect("the game ended");
	assert_eq!(record.made_apart(None), None, "this engine, no pack");
	let manifest = |version: &str| arbiter_x_kernel_rift::pack::Manifest {
		format: arbiter_x_kernel_rift::pack::PACK_FORMAT,
		kind: arbiter_x_kernel_rift::pack::PackKind::Cards,
		id: "riftbound".into(),
		name: "Riftbound".into(),
		version: version.into(),
		ruleset: "riftbound".into(),
		requires: Default::default(),
		uses: Vec::new(),
		notes: None,
	};
	let kept = record.clone().with_pack(&manifest("0.1.0"));
	assert_eq!(kept.made_apart(Some(&manifest("0.1.0"))), None);
	assert!(
		kept.made_apart(Some(&manifest("0.2.0")))
			.is_some_and(|note| note.contains("cards 0.1.0"))
	);
	let mut older = record.clone();
	older.engine = "0.0.1".into();
	assert!(
		older
			.made_apart(None)
			.is_some_and(|note| note.contains("engine 0.0.1"))
	);
	// A file of before the fields: no engine, no hash.
	let mut text: serde_json::Value = serde_json::to_value(&record).unwrap();
	for field in ["engine", "pack_id", "pack_version", "state_hash"] {
		text.as_object_mut().unwrap().remove(field);
	}
	let old: history::GameRecord = serde_json::from_value(text).unwrap();
	assert!(old.made_apart(None).is_some() && !old.hash_differs(1));
	// Another end: said once the replay gets there.
	let mut moved = record.clone();
	moved.state_hash = moved.state_hash.map(|hash| hash ^ 1);
	let mut replay = session::Session::replay(session.pool.clone(), &moved).unwrap();
	assert!(replay.status.is_none());
	replay.seek(moved.journal.len());
	assert!(
		replay
			.status
			.as_deref()
			.is_some_and(|text| text.contains("ends differently"))
	);
}

/// The History page lists a kept game; Watch opens it with its timeline, a click on the
/// track travels, Play steps on, Leave goes back to the page and the waiting game.
#[test]
fn history_watch_and_timeline() {
	if !packs().exists() {
		return;
	}
	let scratch = std::env::temp_dir().join("axtable-history-test");
	let _ = std::fs::remove_dir_all(&scratch);
	let mut app = App::new(cards_for(scratch.clone()), 3);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	play_for_human(&mut app, 100_000);
	app.refresh();
	let kept = history::list(&scratch);
	assert_eq!(kept.len(), 1, "the finished game is kept");
	// A finished game is in History, not offered to resume.
	app.open_menu();
	assert!(!app.front.resumable, "a finished game is not resumable");
	// A new game waits aside while the old one is watched.
	app.new_game();
	play_for_human(&mut app, 3);
	app.front.history = kept;
	app.front.go(Page::History);
	app.screen = Screen::Front;
	picture(&mut app, shots_dir().join("history-page.png"), (1600, 900));
	app.watch(0);
	assert!(app.replaying() && matches!(app.screen, Screen::Game));
	let timeline = app.timeline().unwrap();
	let middle = skia_safe::Point::new(timeline.track.center_x(), timeline.track.center_y());
	frame(&app);
	app.pressed(middle.x, middle.y);
	app.released(middle.x, middle.y);
	let replay = app.session.as_ref().unwrap().replay.as_ref().unwrap();
	let half = replay.journal.len() / 2;
	assert!(
		replay.at.abs_diff(half) <= 2,
		"at {} of {}",
		replay.at,
		replay.journal.len()
	);
	app.pointer_moved(middle.x, middle.y);
	picture(
		&mut app,
		shots_dir().join("replay-timeline.png"),
		(1600, 900),
	);
	let play = timeline.play.center();
	frame(&app);
	app.pressed(play.x, play.y);
	app.released(play.x, play.y);
	assert!(
		app.session
			.as_ref()
			.unwrap()
			.replay
			.as_ref()
			.unwrap()
			.playing
	);
	let leave = timeline.leave.center();
	frame(&app);
	app.pressed(leave.x, leave.y);
	app.released(leave.x, leave.y);
	assert!(!app.replaying() && matches!(app.screen, Screen::Front));
	assert!(app.front.resumable, "the game in progress came back");
	let _ = std::fs::remove_dir_all(&scratch);
}

/// The running game is kept after every change: a new app on the same folder offers to
/// resume it and takes it up where it was; once it ends it leaves the folder.
#[test]
fn a_running_game_survives_closing_the_app() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-resume-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.clone()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 12, false);
	app.flush_saves();
	let before = app.session.as_ref().unwrap();
	let (journal, view) = (before.game.journal().len(), before.view());
	assert!(history::current_path(&dir).exists());
	assert!(
		!dir.join("current-game.json.tmp").exists(),
		"written whole, then swapped in"
	);
	// Closed and opened again.
	let mut again = App::new(cards_for(dir.clone()), 6);
	assert!(again.front.resumable, "the hub offers to resume");
	assert!(again.resume_saved());
	let after = again.session.as_ref().unwrap();
	assert_eq!(after.game.journal().len(), journal);
	assert_eq!(after.view(), view, "the same game");
	assert!(after.fresh.is_empty(), "nothing plays again");
	// Played to its end: the save is gone (the game is in the history).
	drive_human(&mut again, 100_000, false);
	again.flush_saves();
	assert!(again.session.as_ref().unwrap().over());
	assert!(!history::current_path(&dir).exists());
	let _ = std::fs::remove_dir_all(&dir);
}

/// A running game that cannot be played again with the packs of now stays for when it can.
#[test]
fn a_running_game_of_other_cards_is_kept() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-othercards-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.clone()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 4, false);
	app.flush_saves();
	let file = history::current_path(&dir);
	let text = std::fs::read_to_string(&file).unwrap();
	std::fs::write(&file, text.replace("rb:", "gone:")).unwrap();
	let mut again = App::new(cards_for(dir.clone()), 6);
	assert!(!again.resume_saved());
	again.flush_saves();
	assert!(file.exists() && again.front.resumable);
	std::fs::write(&file, text).unwrap();
	assert!(again.resume_saved(), "its cards are back");
	let _ = std::fs::remove_dir_all(&dir);
}

/// A running game whose file can't be read is said so, and is not offered again.
#[test]
fn a_running_game_that_cant_be_read_is_told() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-unreadable-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(history::current_path(&dir), "{ cut").unwrap();
	let mut app = App::new(cards_for(dir.clone()), 5);
	assert!(app.front.resumable, "the hub offers to resume");
	assert!(!app.resume_saved());
	assert!(!app.front.resumable);
	let _ = std::fs::remove_dir_all(&dir);
}

/// An online game is kept too, with what brings its player back: the app closes without a
/// word to the other player, a new app on the same folder resumes it on the server and the
/// two games are compared. Left inside the app, it is over: the other player wins, and
/// nothing is left to resume.
#[test]
fn an_online_game_survives_closing_the_app() {
	use crate::riftbound::lan::{Host, Join, player_id, test_server};
	use crate::riftbound::session::Session;
	use arbiter_x_kernel::PlayerId;
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-online-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let cards = cards_for(dir.clone());
	let Cards::Pack(catalog) = &cards else {
		panic!("no pack");
	};
	let deck = |index: usize| catalog.decks[index].list.clone().unwrap();
	let setup = arbiter_x_kernel_rift::GameSetup {
		ask_single: vec![PlayerId(0), PlayerId(1)],
		mode: arbiter_x_kernel_rift::Mode::Duel,
		decks: vec![deck(0), deck(1)],
		overrides: arbiter_x_kernel_rift::TestOverrides::default(),
	};
	let names = ["Mine".to_string(), "Theirs".to_string()];
	// The two meet on the server; the host's id is the one its folder keeps.
	let address = test_server();
	let mut host = Host::online(&address, &player_id(&dir).unwrap(), &Default::default()).unwrap();
	let started = std::time::Instant::now();
	let patient = move || {
		assert!(started.elapsed() < Duration::from_secs(10), "never met");
		std::thread::sleep(Duration::from_millis(5));
	};
	while host.code.is_empty() {
		assert!(host.poll().is_none());
		patient();
	}
	let mut join =
		Join::online(&address, &host.code, "f0e0d0c0b0a090807060504030201000", "").unwrap();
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
	let mut app = App::new(cards, 5);
	let pool = app.pool();
	// The other player, on a thread of its own (a seat is its thread's): what its table
	// said until the game ended.
	let (gone, told) = std::sync::mpsc::channel();
	let other = {
		let (pool, setup, names, link) = (pool.clone(), setup.clone(), names.clone(), guest);
		std::thread::spawn(move || {
			let mut session = Session::lan(
				pool,
				setup,
				17,
				PlayerId(1),
				names,
				link.unwrap(),
				"Host".into(),
			)
			.unwrap();
			let mut said: Vec<String> = Vec::new();
			let started = std::time::Instant::now();
			while !session.over() && started.elapsed() < Duration::from_secs(30) {
				session.tick(false);
				if let Some(status) = session.status.clone()
					&& said.last() != Some(&status)
				{
					if status.contains("waiting for them") {
						gone.send(()).unwrap();
					}
					said.push(status);
				}
				std::thread::sleep(Duration::from_millis(5));
			}
			(session.over(), said.join(" | "))
		})
	};
	app.enter(
		Session::lan(
			pool,
			setup,
			17,
			PlayerId(0),
			names,
			hosted.unwrap(),
			"Guest".into(),
		)
		.unwrap(),
	);
	app.flush_saves();
	let record = history::load_current(&dir).expect("kept");
	assert_eq!(
		record.online.as_ref().map(|kept| &kept.code),
		Some(&host.code)
	);
	assert_eq!(record.bot, "Guest");
	// Closed, and opened again once the other player was told.
	drop(app);
	(told.recv_timeout(Duration::from_secs(10))).expect("they are waited for");
	let mut again = App::new(cards_for(dir.clone()), 6);
	assert!(again.front.resumable, "the hub offers to resume");
	assert!(again.resume_saved(), "{:?}", again.front.said);
	let session = again.session.as_ref().unwrap();
	assert!(session.online && session.syncing && !session.human_turn());
	assert_eq!(session.opponent_name, "Guest");
	let started = std::time::Instant::now();
	while again
		.session
		.as_ref()
		.is_some_and(|session| session.syncing)
	{
		again.tick();
		assert!(started.elapsed() < Duration::from_secs(10), "never in step");
		std::thread::sleep(Duration::from_millis(5));
	}
	// A moment more: what this game said of itself reaches the other.
	for _ in 0..100 {
		again.tick();
		std::thread::sleep(Duration::from_millis(5));
	}
	let session = again.session.as_ref().unwrap();
	assert!(session.link.is_some(), "{:?}", session.status);
	again.flush_saves();
	let kept = history::load_current(&dir).and_then(|record| record.online);
	assert!(kept.is_some_and(|kept| kept.line > 0), "on its new line");
	// Left for another game: nothing to come back to, and the other player is told.
	again.start(Some((0, 1)), BotKind::Tactical).unwrap();
	again.flush_saves();
	assert!(history::load_current(&dir).is_none_or(|record| record.online.is_none()));
	let (over, said) = other.join().unwrap();
	assert!(over, "{said}");
	let order = ["waiting for them to come back", "Back in step", "you win"]
		.map(|part| said.find(part).unwrap_or_else(|| panic!("{part}: {said}")));
	assert!(order[0] < order[1] && order[1] < order[2], "{said}");
	let _ = std::fs::remove_dir_all(&dir);
}

/// A match online is kept between two of its games as well: on the end of a game, and while
/// the next one's battlefields are chosen, the app closes without a word and comes back to
/// the end of the last game, the choices of the next made again by both. Left inside the
/// app, the match is over.
#[test]
fn an_online_match_survives_closing_the_app_between_games() {
	use crate::riftbound::lan::{Host, Join, Link, Message, player_id, test_server};
	use crate::riftbound::session::Session;
	use arbiter_x_kernel::PlayerId;
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-match-online-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let cards = cards_for(dir.clone());
	let Cards::Pack(catalog) = &cards else {
		panic!("no pack");
	};
	let deck = |index: usize| catalog.decks[index].list.clone().unwrap();
	let setup = arbiter_x_kernel_rift::GameSetup {
		ask_single: vec![PlayerId(0), PlayerId(1)],
		mode: arbiter_x_kernel_rift::Mode::Duel,
		decks: vec![deck(0), deck(1)],
		overrides: arbiter_x_kernel_rift::TestOverrides::default(),
	};
	let theirs = setup.decks[1].battlefields[0].clone();
	let address = test_server();
	let mut host = Host::online(&address, &player_id(&dir).unwrap(), &Default::default()).unwrap();
	let started = std::time::Instant::now();
	let patient = move || {
		assert!(started.elapsed() < Duration::from_secs(10), "never met");
		std::thread::sleep(Duration::from_millis(5));
	};
	while host.code.is_empty() {
		assert!(host.poll().is_none());
		patient();
	}
	let mut join =
		Join::online(&address, &host.code, "f0e0d0c0b0a090807060504030201000", "").unwrap();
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
	// The other player is this test: it says what their app would.
	let mut guest: Link = guest.unwrap();
	/// Runs the app until `done`, and gives what the other player heard meanwhile.
	fn runs(
		app: &mut App,
		guest: &mut Link,
		done: impl Fn(&App, &[Message]) -> bool,
	) -> Vec<Message> {
		let mut heard = Vec::new();
		let started = std::time::Instant::now();
		while !done(app, &heard) {
			assert!(
				started.elapsed() < Duration::from_secs(10),
				"never: {:?} {heard:?}",
				app.session
					.as_ref()
					.and_then(|session| session.status.clone())
			);
			app.tick();
			heard.extend(guest.poll());
			std::thread::sleep(Duration::from_millis(3));
		}
		heard
	}
	let synced =
		|app: &App, _: &[Message]| app.session.as_ref().is_some_and(|session| !session.syncing);
	let sync = |heard: &[Message]| {
		heard.iter().find_map(|message| match message {
			Message::Sync { game, len, hash } => Some((*game, *len, *hash)),
			_ => None,
		})
	};
	let mut app = App::new(cards, 5);
	app.series = Some(Series::new(3));
	let pool = app.pool();
	app.enter(
		Session::lan(
			pool,
			setup,
			17,
			PlayerId(0),
			["Mine".to_string(), "Theirs".to_string()],
			hosted.unwrap(),
			"Guest".into(),
		)
		.unwrap(),
	);
	// The other player gives the first game up.
	guest.send(&Message::Concede);
	runs(&mut app, &mut guest, |app, _| {
		app.session.as_ref().is_some_and(Session::over)
	});
	assert_eq!(app.series.as_ref().unwrap().wins, [1, 0]);
	app.flush_saves();
	let record = history::load_current(&dir).expect("kept between two games");
	assert!(record.online.is_some() && record.won == Some(true));
	let kept = history::list(&dir);
	assert!(
		kept.iter().all(|entry| entry.record.online.is_none()),
		"no code in the history"
	);

	// ============
	//  Closed on the end of the game
	drop(app);
	let mut app = App::new(cards_for(dir.clone()), 6);
	assert!(app.resume_saved(), "{:?}", app.front.said);
	assert!(
		app.session
			.as_ref()
			.is_some_and(|session| session.over() && session.syncing)
	);
	app.next_game();
	assert!(app.kickoff.is_none(), "not before the two stand the same");
	// The other player is on the end of the game too.
	let heard = runs(&mut app, &mut guest, |_, heard| sync(heard).is_some());
	let (game, len, hash) = sync(&heard).unwrap();
	assert_eq!(game, 17);
	guest.send(&Message::Sync { game, len, hash });
	runs(&mut app, &mut guest, synced);
	let said = app
		.session
		.as_ref()
		.unwrap()
		.status
		.clone()
		.unwrap_or_default();
	assert!(said.contains("Back in the match"), "{said}");
	assert!(guest.lost.is_none(), "{:?}", guest.lost);
	assert_eq!(app.series.as_ref().unwrap().wins, [1, 0], "counted once");

	// ============
	//  Closed while the next game's battlefields are chosen
	app.next_game();
	assert!(matches!(&app.kickoff, Some(kickoff) if kickoff.choosing()));
	guest.send(&Message::Battlefield {
		card: theirs.clone(),
	});
	let chosen = |app: &App, _: &[Message]| {
		app.kickoff
			.as_ref()
			.is_some_and(|kickoff| kickoff.picked(PlayerId(1)).is_some())
	};
	runs(&mut app, &mut guest, chosen);
	drop(app);
	let mut app = App::new(cards_for(dir.clone()), 7);
	assert!(app.resume_saved(), "{:?}", app.front.said);
	let heard = runs(&mut app, &mut guest, |_, heard| sync(heard).is_some());
	assert_eq!(sync(&heard).unwrap().0, 17);
	// The other player waits at the next game.
	guest.send(&Message::Sync {
		game: 18,
		len: 0,
		hash: 0,
	});
	runs(&mut app, &mut guest, synced);
	assert!(guest.lost.is_none(), "{:?}", guest.lost);
	app.next_game();
	let kickoff = app.kickoff.as_ref().expect("the next game's battlefields");
	assert!(kickoff.choosing() && kickoff.picked(PlayerId(1)).is_none());
	guest.send(&Message::Battlefield { card: theirs });
	runs(&mut app, &mut guest, chosen);

	// ============
	//  The other player comes back from their own save: both choose again
	guest.send_raw(r#"{"resume":0,"e":9000000000}"#);
	let heard = runs(&mut app, &mut guest, |_, heard| sync(heard).is_some());
	assert_eq!(sync(&heard).unwrap(), (18, 0, 0));
	assert!(app.kickoff.as_ref().unwrap().picked(PlayerId(1)).is_none());

	// ============
	//  Left inside the app: the other player is told, nothing is kept
	app.open_menu();
	app.flush_saves();
	assert!(history::load_current(&dir).is_none());
	assert!(!app.front.resumable);
	let started = std::time::Instant::now();
	while guest.lost.is_none() {
		guest.poll();
		assert!(started.elapsed() < Duration::from_secs(10), "never told");
		std::thread::sleep(Duration::from_millis(3));
	}
	assert!(guest.other_left(), "{:?}", guest.lost);
	let _ = std::fs::remove_dir_all(&dir);
}

/// A running game is saved from the pause menu and listed on the History page; Resume takes
/// it up where it stood, saving the game that was on the table first; Remove deletes it.
#[test]
fn a_game_is_saved_and_taken_up_at_will() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-saves-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.clone()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 12, false);
	app.open_pause();
	let (_, buttons) = app.pause_rects();
	let save = buttons
		.iter()
		.find(|(button, _)| *button == app::PauseButton::Save)
		.expect("the pause menu saves")
		.1;
	click(&mut app, save.center_x(), save.center_y());
	let session = app.session.as_ref().unwrap();
	let (steps, hash) = (session.game.journal().len(), session.game.state_hash());
	let saves = history::saves(&dir);
	assert_eq!(saves.len(), 1);
	// The whole lists are kept, not the decks' names alone.
	assert_eq!(saves[0].record.setup, session.setup);
	assert!(
		history::list(&dir).is_empty(),
		"a save is not a finished game"
	);
	// The game goes on, then the save is taken up from the History page.
	app.pause = false;
	drive_human(&mut app, 10, false);
	let later = app.session.as_ref().unwrap().game.journal().len();
	assert!(later > steps);
	app.open_menu();
	click_front(&mut app, front::Hit::Go(Page::History));
	std::thread::sleep(Duration::from_millis(500));
	picture(&mut app, shots_dir().join("history-saves.png"), (1600, 900));
	click_front(&mut app, front::Hit::LoadSave(0));
	assert!(matches!(app.screen, Screen::Game));
	let session = app.session.as_ref().unwrap();
	assert_eq!(session.game.journal().len(), steps);
	assert_eq!(session.game.state_hash(), hash, "where it stood");
	assert!(session.fresh.is_empty(), "nothing plays again");
	// The game left is saved too, and the first save is still there.
	let saves = history::saves(&dir);
	assert_eq!(saves.len(), 2);
	assert!(
		saves
			.iter()
			.any(|saved| saved.record.journal.len() == later)
	);
	// It plays on from there.
	drive_human(&mut app, 6, false);
	assert!(app.session.as_ref().unwrap().game.journal().len() > steps);
	app.open_menu();
	click_front(&mut app, front::Hit::Go(Page::History));
	// Removing a save asks first.
	click_front(&mut app, front::Hit::DeleteSave(0));
	assert_eq!(history::saves(&dir).len(), 2, "one click removed a save");
	click_front(&mut app, front::Hit::AskNo);
	assert_eq!(history::saves(&dir).len(), 2);
	for _ in 0..2 {
		click_front(&mut app, front::Hit::DeleteSave(0));
		click_front(&mut app, front::Hit::AskYes);
	}
	assert!(history::saves(&dir).is_empty() && app.front.saves.is_empty());
	assert!(app.session.is_some(), "the game on the table stays");
	let _ = std::fs::remove_dir_all(&dir);
}

/// A game left unfinished for another one is kept in History by itself, and taken up where
/// it stood.
#[test]
fn a_game_left_for_another_is_kept() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-left-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.clone()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 12, false);
	let session = app.session.as_ref().unwrap();
	let (steps, hash) = (session.game.journal().len(), session.game.state_hash());
	assert!(history::saves(&dir).is_empty());
	// Another game starts: the first is not lost.
	app.start(Some((1, 0)), BotKind::Tactical).unwrap();
	let saves = history::saves(&dir);
	assert_eq!(saves.len(), 1);
	assert_eq!(saves[0].record.journal.len(), steps);
	assert!(!saves[0].record.against_person());
	assert_eq!(app.front.saves.len(), 1);
	drive_human(&mut app, 4, false);
	app.open_menu();
	click_front(&mut app, front::Hit::Go(Page::History));
	click_front(&mut app, front::Hit::LoadSave(0));
	let session = app.session.as_ref().unwrap();
	assert_eq!(session.game.state_hash(), hash, "where it stood");
	let _ = std::fs::remove_dir_all(&dir);
}

/// A best of three is kept with its games: closed after a game of a match not yet decided,
/// the app offers to resume, the wins are as they were (the game is not counted or kept
/// twice) and the next game starts.
#[test]
fn a_match_survives_closing_the_app() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-match-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.clone()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	app.series = Some(Series::new(3));
	drive_human(&mut app, 8, false);
	// A save in the middle of a match keeps the match.
	assert!(app.save_game());
	let saved = &history::saves(&dir)[0].record;
	assert_eq!(saved.series, app.series);
	assert_eq!(
		saved.match_line().as_deref(),
		Some("Game 1 of a best of 3 · 0–0")
	);
	app.session.as_mut().unwrap().concede();
	app.refresh();
	app.flush_saves();
	let wins = app.series.as_ref().unwrap().wins;
	assert_eq!(wins[usize::from(session::them().0)], 1);
	assert_eq!(history::list(&dir).len(), 1);
	assert!(
		history::current_path(&dir).exists(),
		"the match is not over"
	);
	// Closed and opened again.
	let mut again = App::new(cards_for(dir.clone()), 6);
	again.react_time = None;
	again.dice_roll = true;
	assert!(again.front.resumable, "the hub offers to resume the match");
	assert!(again.resume_saved());
	again.refresh();
	assert!(again.session.as_ref().unwrap().over());
	assert_eq!(again.series.as_ref().unwrap().wins, wins, "counted once");
	assert_eq!(history::list(&dir).len(), 1, "kept once");
	// The finish dialog's first button starts the next game of the match.
	let (_, buttons) = again.finish_rects();
	let next = buttons[0].1;
	click(&mut again, next.center_x(), next.center_y());
	assert!(again.kickoff.is_some(), "the next game's start");
	assert_eq!(again.series.as_ref().unwrap().wins, wins);
	// Left for the menu before that game began: the match is still offered, and comes back
	// at the end of its last game, the same dice to come (they follow the seed).
	let rolls = again.kickoff.as_ref().unwrap().rolls;
	again.open_menu();
	assert!(again.front.resumable);
	assert!(again.resume_saved());
	assert_eq!(again.series.as_ref().unwrap().wins, wins);
	let (_, buttons) = again.finish_rects();
	let next = buttons[0].1;
	click(&mut again, next.center_x(), next.center_y());
	assert_eq!(again.kickoff.as_ref().unwrap().rolls, rolls);
	let _ = std::fs::remove_dir_all(&dir);
}

/// A game of the History page is exported as a file and imported in the same place: the
/// same game, to resume or to watch. What comes in is read as a stranger's file: nothing
/// that is not an exported game of this version, no server to go back to, plain names.
#[test]
fn a_game_is_exported_and_imported() {
	use crate::riftbound::front::Hit;
	use crate::riftbound::history;
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-export-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut app = App::new(cards_for(dir.join("one")), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 14, false);
	assert!(app.save_game());
	let session = app.session.as_ref().unwrap();
	let (steps, hash) = (session.game.journal().len(), session.game.state_hash());
	app.open_menu();
	click_front(&mut app, Hit::Go(Page::History));
	for _ in 0..40 {
		app.tick();
		std::thread::sleep(std::time::Duration::from_millis(10));
	}
	picture(
		&mut app,
		shots_dir().join("history-export.png"),
		(1600, 900),
	);
	picture(
		&mut app,
		shots_dir().join("history-export-phone.png"),
		(390, 844),
	);
	click_front(
		&mut app,
		Hit::ExportGame {
			saved: true,
			index: 0,
		},
	);
	let name = history::export_name(&app.front.saves[0].record);
	assert_eq!(app.front.said.clone(), Some(format!("Exported: {name}")));
	assert!(name.ends_with(".axgame"));
	let text = std::fs::read_to_string(dir.join("one").join("exports").join(&name)).unwrap();
	// Another player's files: the game comes in by its file dropped on the window.
	let mut other = App::new(cards_for(dir.join("two")), 9);
	other.react_time = None;
	assert!(other.front.saves.is_empty());
	let dropped = dir.join("sent.AXGAME");
	std::fs::write(&dropped, &text).unwrap();
	crate::client::Client::files_opened(&mut other, vec![dropped]);
	assert_eq!(other.front.page, Page::History, "{:?}", other.front.said);
	assert_eq!(other.front.saves.len(), 1);
	click_front(&mut other, Hit::LoadSave(0));
	let session = other.session.as_ref().expect("the game is taken up");
	assert_eq!(
		(session.game.journal().len(), session.game.state_hash()),
		(steps, hash),
		"the same game"
	);
	// By the clipboard too: Import waits for its text.
	other.open_menu();
	click_front(&mut other, Hit::Go(Page::History));
	other.front.game_wanted.ask();
	crate::platform::clipboard::pasted(format!("\n {text}\n"));
	assert!(other.tick());
	assert!(!other.front.game_wanted.on());
	assert_eq!(other.front.saves.len(), 2);
	// A finished game goes with the finished games.
	let record = other.front.saves[0].record.clone();
	let finished = history::exported(&record, true).unwrap();
	other.import_game(&finished);
	assert_eq!(other.front.history.len(), 1);
	assert_eq!(other.front.saves.len(), 2);
	// What is sent holds no server and no code, and none comes in.
	let mut online = record.clone();
	online.online = Some(crate::riftbound::lan::Kept {
		server: "wss://example.org/".into(),
		code: "ABCDEF".into(),
		key: "00112233445566778899aabbccddeeff".into(),
		line: 3,
	});
	let sent = history::exported(&online, false).unwrap();
	assert!(!sent.contains("example.org") && !sent.contains("ABCDEF"));
	assert!(!sent.contains("00112233445566778899aabbccddeeff"));
	let mut rigged: serde_json::Value = serde_json::from_str(&sent).unwrap();
	rigged["record"]["online"] =
		serde_json::json!({ "server": "wss://evil.example/", "code": "ABCDEF", "line": 1 });
	rigged["record"]["bot"] = "a\u{7}b\n".repeat(100).into();
	rigged["record"]["deck_names"] = serde_json::json!(["x\u{1b}[31m", "y".repeat(500)]);
	let (read, was_finished) = history::imported(&rigged.to_string()).unwrap();
	assert!(!was_finished);
	assert!(read.online.is_none() && read.series.is_none());
	assert_eq!(read.bot.chars().count(), 60);
	assert!(!read.bot.contains(['\u{7}', '\n']));
	assert_eq!(read.deck_names[0], "x[31m");
	assert_eq!(read.deck_names[1].len(), 60);
	// What is no game of this version is refused, and nothing is kept.
	let before = (other.front.saves.len(), other.front.history.len());
	let mut odd = Vec::new();
	for (field, value) in [
		("axgame", serde_json::json!(2)),
		("finished", serde_json::json!("yes")),
		("record", serde_json::json!({})),
	] {
		let mut changed: serde_json::Value = serde_json::from_str(&sent).unwrap();
		changed[field] = value;
		odd.push(changed.to_string());
	}
	for (field, value) in [
		("version", serde_json::json!(99)),
		("seat", serde_json::json!(2)),
		("journal", serde_json::json!("none")),
	] {
		let mut changed: serde_json::Value = serde_json::from_str(&sent).unwrap();
		changed["record"][field] = value;
		odd.push(changed.to_string());
	}
	// A setup that names a player who is not there, or is not a regular game.
	for (field, value) in [
		("points", serde_json::json!({ "9": 1 })),
		("first_player", serde_json::json!(9)),
	] {
		let mut changed: serde_json::Value = serde_json::from_str(&sent).unwrap();
		changed["record"]["setup"]["overrides"][field] = value;
		odd.push(changed.to_string());
	}
	let mut three: serde_json::Value = serde_json::from_str(&sent).unwrap();
	let deck = three["record"]["setup"]["decks"][0].clone();
	three["record"]["setup"]["decks"]
		.as_array_mut()
		.unwrap()
		.push(deck);
	odd.push(three.to_string());
	odd.extend([
		String::new(),
		"hello".into(),
		"[]".into(),
		"{}".into(),
		serde_json::to_string(&record).unwrap(),
		" ".repeat(9 << 20),
	]);
	for bad in odd {
		assert!(
			history::imported(&bad).is_err(),
			"{}",
			&bad[..bad.len().min(80)]
		);
		other.import_game(&bad);
		assert!(
			other
				.front
				.said
				.as_ref()
				.is_some_and(|said| said.starts_with("Not imported: ")),
			"{:?}",
			other.front.said
		);
	}
	assert_eq!((other.front.saves.len(), other.front.history.len()), before);
	let _ = std::fs::remove_dir_all(&dir);
}

/// A player's folder with a save, and a longer game left running as the app closed: opened
/// again. Gives how many entries each of the two has.
fn saved_and_left(dir: &Path) -> (App, [usize; 2]) {
	let _ = std::fs::remove_dir_all(dir);
	let mut app = App::new(cards_for(dir.to_path_buf()), 5);
	app.react_time = None;
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut app, 12, false);
	assert!(app.save_game());
	let steps = |app: &App| app.session.as_ref().unwrap().game.journal().len();
	let saved = steps(&app);
	drive_human(&mut app, 10, false);
	let left = steps(&app);
	app.flush_saves();
	drop(app);
	let mut again = App::new(cards_for(dir.to_path_buf()), 6);
	again.front.saves = history::saves(dir);
	assert!(again.front.resumable && again.front.saves.len() == 1);
	(again, [saved, left])
}

/// The game left running stays where it is while no copy of it could be written, and the one
/// asked for does not take its place.
#[test]
fn a_running_game_is_removed_only_once_its_copy_is_written() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-uncopied-{}", std::process::id()));
	let (mut app, [saved, left]) = saved_and_left(&dir);
	// Something that is no folder is where the saves go.
	let aside = dir.join("aside");
	std::fs::rename(dir.join("saves"), &aside).unwrap();
	std::fs::write(dir.join("saves"), "in the way").unwrap();
	app.load_save(0);
	app.flush_saves();
	let running = history::load_current(&dir).expect("the game left running");
	assert_eq!(running.journal.len(), left);
	assert!(app.session.is_none(), "{:?}", app.front.said);
	assert!(app.front.resumable);
	let said = app.front.said.clone().unwrap_or_default();
	assert!(said.contains("not kept"), "{said}");
	// The folder is back: the save is taken up, and the other one is listed.
	std::fs::remove_file(dir.join("saves")).unwrap();
	std::fs::rename(&aside, dir.join("saves")).unwrap();
	app.front.saves = history::saves(&dir);
	app.load_save(0);
	let steps = app.session.as_ref().unwrap().game.journal().len();
	assert_eq!(steps, saved);
	assert_eq!(app.front.saves.len(), 2);
	let _ = std::fs::remove_dir_all(&dir);
}

/// A save that can't be taken up leaves no Resume that leads nowhere: the game left running
/// went to History.
#[test]
fn a_save_that_fails_leaves_no_resume() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-dead-save-{}", std::process::id()));
	let (mut app, [_, left]) = saved_and_left(&dir);
	app.front.saves[0].record.setup.decks.pop();
	app.load_save(0);
	app.flush_saves();
	assert!(app.session.is_none());
	let said = app.front.said.clone().unwrap_or_default();
	assert!(said.contains("can't be taken up"), "{said}");
	assert!(!history::current_path(&dir).exists());
	assert!(!app.front.resumable, "nothing is left to resume");
	let kept = |saved: &history::Saved| saved.record.journal.len() == left;
	assert!(app.front.saves.iter().any(kept));
	let _ = std::fs::remove_dir_all(&dir);
}

/// One of a thing is told as one: the turns of a game, in its row of History.
#[test]
fn a_game_of_one_turn_says_one_turn() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-one-turn-{}", std::process::id()));
	let (mut app, _) = saved_and_left(&dir);
	app.front.history = app.front.saves.clone();
	for (turns, said) in [(1, "1 turn ·"), (2, "2 turns ·")] {
		app.front.history[0].record.turns = turns;
		let row = app.front.game_row(0);
		assert!(row.detail.contains(said), "{}", row.detail);
	}
	let _ = std::fs::remove_dir_all(&dir);
}
