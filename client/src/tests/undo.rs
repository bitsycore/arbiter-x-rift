//! Undo, Redo and the undo timeline.

use super::*;

/// Undo takes back one decision at a time, the bot's too; Redo plays them again one at a
/// time until the game is exactly where it was, and a new choice after an undo drops what
/// Redo kept.
#[test]
fn undo_then_redo_comes_back() {
	for seed in 0..6 {
		let mut app = test_app(seed);
		play_for_human(&mut app, 30);
		let journal = |app: &App| app.session.as_ref().unwrap().game.journal().to_vec();
		let before = journal(&app);
		for step in 1..=3 {
			app.step_back();
			assert_eq!(
				journal(&app).len(),
				before.len() - step,
				"seed {seed}: one decision a step"
			);
		}
		assert!(app.session.as_ref().unwrap().can_redo());
		app.step_forward();
		assert_eq!(journal(&app).len(), before.len() - 2);
		for _ in 0..10 {
			if !app.session.as_ref().unwrap().can_redo() {
				break;
			}
			app.step_forward();
		}
		assert_eq!(journal(&app), before, "seed {seed}: redo did not come back");
		// Another choice after an undo forgets the redo.
		for _ in 0..40 {
			app.step_back();
			if app.session.as_ref().unwrap().human_turn() {
				break;
			}
		}
		let session = app.session.as_mut().unwrap();
		assert!(
			session.human_turn(),
			"seed {seed}: no decision of yours in reach"
		);
		let legal = session.legal();
		let other = legal.last().cloned().unwrap();
		session.apply(other);
		let session = app.session.as_ref().unwrap();
		let kept = session.can_redo();
		let same = session.game.journal().len() <= before.len()
			&& session.game.journal()[..] == before[..session.game.journal().len()];
		assert!(
			!kept || same,
			"seed {seed}: a different choice kept the redo"
		);
	}
}

/// An undo leaves a mark in the log where it landed, and the mark stays there as the game
/// goes on; a mark further on than a later undo goes with what that undo took back.
#[test]
fn an_undo_is_marked_in_the_log() {
	use crate::riftbound::session::LogKind;
	let marks = |app: &App| {
		app.session
			.as_ref()
			.unwrap()
			.log
			.iter()
			.filter(|line| line.kind == LogKind::Undo)
			.count()
	};
	let mut app = test_app(3);
	play_for_human(&mut app, 20);
	assert_eq!(marks(&app), 0);
	app.step_back();
	let session = app.session.as_ref().unwrap();
	let first = session.game.journal().len();
	assert_eq!(
		session.log.last().map(|line| line.kind),
		Some(LogKind::Undo)
	);
	play_for_human(&mut app, 6);
	let session = app.session.as_ref().unwrap();
	assert_eq!(marks(&app), 1, "the mark stays as the game goes on");
	assert_ne!(
		session.log.last().map(|line| line.kind),
		Some(LogKind::Undo)
	);
	// Back past the first mark: only the new one is left, at the end.
	let journal = |app: &App| app.session.as_ref().unwrap().game.journal().len();
	for _ in 0..200 {
		if journal(&app) < first {
			break;
		}
		app.step_back();
	}
	assert!(journal(&app) < first, "back past the first mark");
	assert_eq!(marks(&app), 1);
	let session = app.session.as_ref().unwrap();
	assert_eq!(
		session.log.last().map(|line| line.kind),
		Some(LogKind::Undo)
	);
}

/// After an Undo step the bot waits (`STEP_HOLD`), so Undo can be pressed again; the Undo
/// button goes one step without opening the timeline, which has its own button.
#[test]
fn an_undo_step_holds_the_bot_and_history_has_a_button() {
	let mut app = test_app(4);
	play_for_human(&mut app, 20);
	app.refresh();
	let len = |app: &App| app.session.as_ref().unwrap().game.journal().len();
	let before = len(&app);
	draw_at(&mut app, 1600, 900);
	click_key(&mut app, Key::Undo);
	assert!(!app.undo_open, "Undo goes back at once");
	assert_eq!(len(&app), before - 1);
	// With a bot that takes its time, nothing moves during the hold.
	app.session.as_mut().unwrap().bot_delay = Duration::from_millis(1);
	for _ in 0..40 {
		app.step_back();
		if !app.session.as_ref().unwrap().human_turn() {
			break;
		}
	}
	let session = app.session.as_ref().unwrap();
	assert!(!session.human_turn(), "no decision of the bot in reach");
	assert!(session.holding_step());
	let held = len(&app);
	std::thread::sleep(Duration::from_millis(20));
	app.tick();
	assert_eq!(len(&app), held, "the bot waits after an undo step");
	picture(&mut app, shots_dir().join("undo-step.png"), (1600, 900));
	click_key(&mut app, Key::History);
	assert!(app.undo_open, "the clock opens the timeline");
}

/// Undo reads the game again from the start: its old draws and reveals do not play again.
#[test]
fn undo_replays_no_effects() {
	let mut app = test_app(2);
	let mut undone = 0;
	for _ in 0..60 {
		drive_human(&mut app, 1, true);
		app.age_fx(Duration::from_secs(10));
		app.prune_fx();
		if !app.board.as_ref().unwrap().can_undo {
			continue;
		}
		app.step_back();
		app.refresh();
		assert!(
			!app.fx_names().contains(&"fly"),
			"undo replayed: {:?}",
			app.fx_names()
		);
		assert!(app.session.as_ref().unwrap().reveal.is_none());
		undone += 1;
		if undone == 3 {
			return;
		}
	}
	panic!("only {undone} undos");
}

/// The timeline's Close is the kit's button: Tab comes to it and Return presses it, and
/// Return alone leaves the timeline open.
#[test]
fn the_timeline_closes_by_tab_then_return() {
	use crate::client::{Client, Key};
	let mut app = test_app(3);
	drive_human(&mut app, 4, false);
	app.refresh();
	app.open_undo();
	draw_at(&mut app, 1600, 900);
	let _ = Client::key(&mut app, Key::Confirm);
	assert!(app.undo_open, "Return alone closes nothing");
	app.tab(false);
	assert!(
		Client::key(&mut app, Key::Confirm),
		"Close has the keyboard"
	);
	assert!(!app.undo_open);
	app.tick();
	assert!(app.panels.focus().is_none(), "nothing keeps the keyboard");
}

/// The undo timeline lists your decisions and the opponent's; picking one of yours two back
/// goes back there and shows the decisions taken back above "Now", which play again when
/// picked. The other player's undo question on the local network lists what it takes back.
/// Cards looked at by a dig with nothing to take show a moment. Shots: the timeline before
/// and after, the question, the look.
#[test]
fn undo_timeline_goes_back_and_forward() {
	let mut app = test_app(3);
	drive_human(&mut app, 12, false);
	app.refresh();
	app.open_undo();
	assert!(app.undo_open);
	let steps = app.session.as_ref().unwrap().timeline();
	let mine: Vec<_> = steps.iter().filter(|step| step.mine).cloned().collect();
	assert!(mine.len() >= 2, "{steps:?}");
	picture(&mut app, shots_dir().join("undo-timeline.png"), (1600, 900));
	app.session.as_mut().unwrap().go_back(mine[1].entry);
	app.refresh();
	let session = app.session.as_ref().unwrap();
	assert_eq!(session.game.journal().len(), mine[1].entry);
	let undone: Vec<_> = session
		.timeline()
		.into_iter()
		.filter(|step| step.undone)
		.collect();
	assert!(undone.len() >= 2, "{undone:?}");
	picture(
		&mut app,
		shots_dir().join("undo-timeline-back.png"),
		(1600, 900),
	);
	picture(
		&mut app,
		shots_dir().join("undo-timeline-phone.png"),
		(390, 844),
	);
	// Forward again to the newest undone decision: the game is where it was.
	let all = undone.iter().map(|step| step.entry).max().unwrap();
	app.session.as_mut().unwrap().go_forward(all);
	assert!(
		app.session
			.as_ref()
			.unwrap()
			.timeline()
			.iter()
			.all(|step| !step.undone)
	);
	app.undo_open = false;
	// The other player's question.
	let session = app.session.as_mut().unwrap();
	session.opponent_name = "Bo".into();
	let to = session
		.timeline()
		.iter()
		.filter(|step| !step.mine)
		.map(|step| step.entry)
		.nth(1)
		.unwrap_or(0);
	session.undo_ask = Some(session::UndoAsk::Theirs { to });
	app.refresh();
	assert!(app.undo_shown());
	picture(&mut app, shots_dir().join("undo-asked.png"), (1600, 900));
	app.session.as_mut().unwrap().answer_undo(false);
	assert!(!app.undo_shown());
	// A look with nothing to take.
	let session = app.session.as_mut().unwrap();
	let deck = session.game.state().player(session::me()).main_deck.clone();
	let looked: Vec<_> = deck
		.iter()
		.take(4)
		.map(|object| (*object, session.game.state().object(*object).card.clone()))
		.collect();
	session.note_reveals(&[
		arbiter_x_kernel_rift::Event::Dug {
			player: session::me(),
			count: 4,
			looked,
			deck: None,
			revealed: false,
		},
		arbiter_x_kernel_rift::Event::Recycled {
			player: session::me(),
			count: 4,
			cards: Vec::new(),
			public: false,
		},
	]);
	let reveal = session.reveal.as_ref().unwrap();
	assert!(
		reveal.look
			&& reveal
				.cards
				.iter()
				.all(|(_, caption)| *caption == Some("recycled"))
	);
	app.refresh();
	picture(
		&mut app,
		shots_dir().join("look-nothing-to-take.png"),
		(1600, 900),
	);
}
