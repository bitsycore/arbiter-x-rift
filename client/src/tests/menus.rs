//! A click on a card of the board opens the menu of its abilities.

use super::*;
use arbiter_x_kernel_rift::Decision;

/// The cards of the board whose menu opens now, with how many of its rows can be used.
fn menus(app: &App) -> Vec<(Key, usize)> {
	let Some(board) = &app.board else {
		return Vec::new();
	};
	board
		.elements
		.iter()
		.filter_map(|element| {
			let menu = app.card_menu(element.key)?;
			let usable = menu
				.items
				.iter()
				.filter(|item| item.ability.is_some() && item.note.is_none())
				.count();
			Some((element.key, usable))
		})
		.collect()
}

/// Games played until `found` says the table shows what a test is about.
fn until(found: impl Fn(&App) -> bool) -> Option<App> {
	for seed in 0..80 {
		let mut app = test_app(seed);
		app.animate = false;
		for _ in 0..500 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if session.human_turn() && matches!(session.decision(), Some(Decision::MainAction)) {
				app.refresh();
				if found(&app) {
					return Some(app);
				}
			}
			drive_human(&mut app, 1, false);
		}
	}
	None
}

/// A click on a card with an ability opens its menu beside it, a row per ability with its
/// cost and effect; a click on a row uses that ability (sent, or the card held to aim it).
/// Shot: the menu open.
#[test]
fn a_click_on_a_card_opens_its_abilities() {
	let mut app = until(|app| menus(app).iter().any(|(_, usable)| *usable > 0))
		.expect("no game had an ability to use");
	let (key, _) = menus(&app)
		.into_iter()
		.find(|(_, usable)| *usable > 0)
		.unwrap();
	let journal = app.session.as_ref().unwrap().game.journal().len();
	click_key(&mut app, key);
	let popup = app.popup.clone().expect("the menu opens");
	assert_eq!(
		app.session.as_ref().unwrap().game.journal().len(),
		journal,
		"a click on a card uses nothing by itself"
	);
	let card = app.board.as_ref().unwrap().element(key).unwrap().rect;
	let frame = popup.frame(app.width, app.height).unwrap();
	assert!(!frame.intersects(card), "the menu covers its card");
	// Each row names its own ability: no two read alike.
	let mut labels: Vec<&str> = popup.items.iter().map(|item| item.label.as_str()).collect();
	assert!(labels.iter().all(|label| !label.is_empty()));
	labels.sort_unstable();
	labels.dedup();
	assert_eq!(labels.len(), popup.items.len(), "two rows read alike");
	picture(&mut app, shots_dir().join("card-menu.png"), (1600, 900));
	let at = popup
		.items
		.iter()
		.position(|item| item.ability.is_some() && item.note.is_none())
		.unwrap();
	let row = popup.rows(app.width, app.height).nth(at).unwrap();
	click(&mut app, row.center_x(), row.center_y());
	assert!(app.popup.is_none() || app.popup.as_ref().unwrap().beside.is_none());
	let sent = app.session.as_ref().unwrap().game.journal().len() > journal;
	assert!(
		sent || app.drag.is_some() || app.popup.is_some(),
		"the row did nothing"
	);
	// Held to aim: Esc gives the card back and sends nothing.
	if app.drag.is_some() {
		app.escape();
		assert!(app.drag.is_none());
		assert_eq!(app.session.as_ref().unwrap().game.journal().len(), journal);
	}
}

/// With Tap to target, a tap on a unit that has abilities opens its menu too, and its last
/// row picks the unit up to move it, as a tap on any other unit does.
#[test]
fn tap_to_target_moves_from_the_menu() {
	let movable = |app: &App| {
		let board = app.board.as_ref()?;
		board.elements.iter().find_map(|element| {
			let Key::Object(id) = element.key else {
				return None;
			};
			(app.card_menu(element.key).is_some()
				&& element.action == Action::Drag
				&& board
					.reach
					.get(&id)
					.is_some_and(|places| !places.is_empty()))
			.then_some(element.key)
		})
	};
	let mut app = until(|app| movable(app).is_some()).expect("no unit with an ability could move");
	let key = movable(&app).unwrap();
	assert!(
		app.card_menu(key)
			.unwrap()
			.items
			.iter()
			.all(|item| item.pickup.is_none()),
		"no Move row while a drag moves it"
	);
	app.front.settings.tap_to_target = true;
	click_key(&mut app, key);
	let popup = app.popup.clone().expect("the menu opens");
	let at = popup
		.items
		.iter()
		.position(|item| item.pickup == Some(key))
		.expect("a Move row");
	assert_eq!(at, popup.items.len() - 1);
	let row = popup.rows(app.width, app.height).nth(at).unwrap();
	click(&mut app, row.center_x(), row.center_y());
	let held = app.drag.as_ref().expect("the unit is picked up");
	assert!(held.tapped && held.from == key);
	assert!(held.targets.iter().any(|target| target.what.plan.is_some()));
}

/// An ability that cannot be used now still shows, dimmed, with why; a click on it does
/// nothing and the menu stays, a click beside the menu closes it.
#[test]
fn a_row_that_cannot_be_used_says_why() {
	let dimmed = |app: &App| {
		app.board.as_ref().and_then(|board| {
			board.elements.iter().find_map(|element| {
				let menu = app.card_menu(element.key)?;
				menu.items
					.iter()
					.position(|item| item.note.is_some())
					.map(|at| (element.key, at))
			})
		})
	};
	let mut app = until(|app| dimmed(app).is_some()).expect("no game had an unusable ability");
	let (key, at) = dimmed(&app).unwrap();
	let journal = app.session.as_ref().unwrap().game.journal().len();
	click_key(&mut app, key);
	let popup = app.popup.clone().expect("the menu opens");
	assert!(!popup.items[at].note.as_ref().unwrap().is_empty());
	picture(
		&mut app,
		shots_dir().join("card-menu-dimmed.png"),
		(1600, 900),
	);
	let row = popup.rows(app.width, app.height).nth(at).unwrap();
	click(&mut app, row.center_x(), row.center_y());
	assert!(app.popup.is_some(), "the menu stays");
	assert_eq!(app.session.as_ref().unwrap().game.journal().len(), journal);
	let frame = popup.frame(app.width, app.height).unwrap();
	let beside = if frame.top > 40.0 {
		(frame.center_x(), frame.top - 20.0)
	} else {
		(frame.center_x(), frame.bottom + 20.0)
	};
	click(&mut app, beside.0, beside.1);
	assert!(app.popup.is_none(), "a click beside the menu closes it");
	assert_eq!(app.session.as_ref().unwrap().game.journal().len(), journal);
}

/// The pointer over an open menu asks for a new frame when the row under it changes, and only
/// then: the row lights. With animations the menu slides out first, and is live at once.
#[test]
fn the_row_under_the_pointer_lights() {
	let mut app = until(|app| menus(app).iter().any(|(_, usable)| *usable > 0))
		.expect("no game had an ability to use");
	let (key, _) = menus(&app)
		.into_iter()
		.find(|(_, usable)| *usable > 0)
		.unwrap();
	click_key(&mut app, key);
	let popup = app.popup.clone().expect("the menu opens");
	assert!(!popup.opening(), "nothing moves without animations");
	let row = popup.rows(app.width, app.height).next().unwrap();
	app.pointer_moved(row.left - 60.0, row.top - 60.0);
	let dark = render_png(&mut app, 1600, 900);
	assert!(app.pointer_moved(row.center_x(), row.center_y()));
	assert!(!app.pointer_moved(row.center_x() + 2.0, row.center_y()));
	assert!(
		dark != render_png(&mut app, 1600, 900),
		"the row is not lit"
	);
	assert!(app.pointer_moved(row.left - 60.0, row.top - 60.0));
	app.popup = None;
	app.animate = true;
	assert!(app.card_menu(key).unwrap().opening());
}

/// While a question is open, a click on a card answers it: no menu.
#[test]
fn a_question_wins_over_the_menu() {
	let mut questions = 0;
	for seed in 0..40 {
		let mut app = test_app(seed);
		app.animate = false;
		for _ in 0..300 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if session.human_turn() && !matches!(session.decision(), Some(Decision::MainAction)) {
				app.refresh();
				let asked = !matches!(
					session_decision(&app),
					Some(Decision::Focus { .. } | Decision::Priority)
				);
				if asked {
					questions += 1;
					assert!(
						menus(&app).is_empty(),
						"seed {seed}: a menu during a question"
					);
				}
			}
			drive_human(&mut app, 1, false);
		}
	}
	assert!(questions > 100, "{questions} questions");
}

fn session_decision(app: &App) -> Option<Decision> {
	app.session.as_ref().unwrap().decision().cloned()
}
