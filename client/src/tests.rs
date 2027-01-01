//! The client's tests (with the test cards): shared helpers here, the tests by topic in the
//! modules below.

mod asked;
mod cardwalk;
mod display;
mod frames;
mod games;
mod menu_fixes;
mod menus;
mod pages;
mod panels;
mod phone;
mod positions;
mod questions;
mod records;
mod reports;
mod shots;
mod speed;
mod stats;
mod table;
mod table_fixes;
mod undo;

use super::*;
use crate::design::HEIGHT;
use crate::riftbound::app::{App, Cards, Screen};
use crate::riftbound::front::Page;
use crate::riftbound::launch::*;
use crate::riftbound::session::BotKind;
use crate::riftbound::*;
use crate::theme;
use arbiter_x_play::rooms::{Act, Dialog as RoomDialog};
use skia_safe::{EncodedImageFormat, surfaces};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use arbiter_x_kernel::CardId;
use arbiter_x_kernel_rift::{CardPool, Choice};

use board::{Action, Key};

fn test_app(seed: u64) -> App {
	let mut app = App::new(Cards::Test, seed);
	app.react_time = None;
	app.start(None, BotKind::Tactical).unwrap();
	app
}

/// Clicks an answer on the board, hiding the question window first when it covers it.
fn click_answer(app: &mut App, key: Key) {
	let board = app.board.as_ref().unwrap();
	let element = board.element(key).unwrap().clone();
	let rect = board.shown_rect(&element, app.list.offset());
	let point = visible_point(board, &element, rect, app.list.offset());
	if board.ask.is_some()
		&& board
			.hit(point.x, point.y, app.list.offset())
			.is_none_or(|index| board.elements[index].key != key)
	{
		click_key(app, Key::AskToggle);
	}
	click_key(app, key);
}

/// Draws a frame when the kit's widgets show: they are clicked where the last frame drew
/// them.
fn frame(app: &App) {
	if app.kit_shown() {
		let mut surface = surfaces::raster_n32_premul((64, 64)).unwrap();
		app.draw(surface.canvas());
	}
}

/// The cards just revealed are read and gone: the first click would only close them.
fn past_reveal(app: &mut App) {
	if let Some(session) = &mut app.session {
		session.reveal = None;
	}
}

fn click(app: &mut App, x: f32, y: f32) {
	past_reveal(app);
	frame(app);
	app.pressed(x, y);
	// A phone's End turn is held until it fills: as if held long enough.
	if let Some((key, _)) = app.end_hold {
		app.end_hold = Some((key, platform::Instant::now() - app::END_HOLD));
		app.tick();
	}
	app.released(x, y);
}

/// Clicks an element of the board where it is not covered.
fn click_key(app: &mut App, key: Key) {
	let board = app.board.as_ref().unwrap();
	let element = board.element(key).unwrap().clone();
	let rect = board.shown_rect(&element, app.list.offset());
	let point = visible_point(board, &element, rect, app.list.offset());
	click(app, point.x, point.y);
}

fn packs() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs")
}

/// The checkout's packs, with no player decks (a scratch folder that stays empty).
fn real_cards() -> Cards {
	cards_for(player_files())
}

/// The checkout's packs for the player's folder `dir`. They are read once for all the tests;
/// a folder with packs installed in it is read as the program does.
fn cards_for(dir: PathBuf) -> Cards {
	static READ: LazyLock<crate::riftbound::deckbuild::Catalog> = LazyLock::new(
		|| match load_cards(&packs(), player_files(), false).unwrap() {
			Cards::Pack(catalog) => *catalog,
			Cards::Test => panic!("no pack"),
		},
	);
	if arbiter_x_table::packs::game_packs(&dir, "riftbound").exists() {
		return load_cards(&packs(), dir, false).unwrap();
	}
	Cards::Pack(Box::new(READ.for_user(dir)))
}

/// The engine's id of a printing key.
fn id_of(key: &str) -> CardId {
	CardId::new(format!("rb:{key}"))
}

fn name_of<'a>(pool: &'a CardPool, key: &str) -> Option<&'a str> {
	pool.get(&id_of(key)).map(|card| card.name.as_str())
}

/// `text` with each `{ID}` as the card's name; other braces are costs (`{1}`) and stay.
fn spelled(pool: &CardPool, text: &str) -> String {
	let mut parts = text.split('{');
	let mut said = parts.next().unwrap_or_default().to_string();
	for part in parts {
		match part.split_once('}') {
			Some((key, rest)) if key.contains('-') => {
				said += name_of(pool, key).unwrap_or_else(|| panic!("no card has the id {key:?}"));
				said += rest;
			}
			_ => {
				said.push('{');
				said += part;
			}
		}
	}
	said
}

/// The cards of the checkout's packs, read once.
static POOL: LazyLock<std::sync::Arc<CardPool>> = LazyLock::new(|| match real_cards() {
	Cards::Pack(catalog) => catalog.pack.pool.clone(),
	_ => panic!("no pack"),
});

/// `text` with each `{ID}` as the name its card has in the checkout's packs.
fn said(text: &str) -> String {
	spelled(&POOL, text)
}

/// The champion of a card: its name before the comma.
fn champion(key: &str) -> String {
	let name = name_of(&POOL, key).unwrap_or_else(|| panic!("no card has the id {key:?}"));
	name.split(',').next().unwrap_or(name).to_string()
}

/// An empty folder for a player's files, one per call: named after the test and its count in
/// it, so a run empties the last one's and no test reads another's games.
fn player_files() -> PathBuf {
	use std::collections::HashMap;
	use std::sync::{LazyLock, Mutex};
	static GIVEN: LazyLock<Mutex<HashMap<String, usize>>> = LazyLock::new(Mutex::default);
	let test = std::thread::current()
		.name()
		.unwrap_or("unnamed")
		.replace("::", "-");
	let nth = {
		let mut given = GIVEN.lock().unwrap();
		let count = given.entry(test.clone()).or_default();
		*count += 1;
		*count
	};
	let folder = std::env::temp_dir()
		.join("axtable-tests")
		.join(format!("{test}-{nth}"));
	if folder.exists() {
		std::fs::remove_dir_all(&folder).unwrap();
	}
	folder
}

fn play_by_clicks(app: App, seed: u64) {
	play_watched(app, seed, &mut |_, _, wanted| Some(wanted));
}

thread_local! {
	/// Part of the label of the place or the card a card is dropped on: any that plays it when
	/// none is said.
	static DROP_ON: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// What `play_watched` asks before each answer.
type Pick<'a> = dyn FnMut(&mut App, &[Choice], usize) -> Option<usize> + 'a;

/// A game played by clicks, the tactical bot choosing: before each of the human's answers,
/// `pick` sees the table, the legal answers and the one the bot wants, and gives the one to
/// click, or `None` to stop there.
fn play_watched(app: App, seed: u64, pick: &mut Pick) -> App {
	play_both(app, seed, pick, &mut |_| false)
}

/// As `play_watched`, the other player's answers given by `other`: `false` leaves one to its
/// bot.
fn play_both(
	mut app: App,
	seed: u64,
	pick: &mut Pick,
	other: &mut dyn FnMut(&mut App) -> bool,
) -> App {
	use arbiter_x_kernel::Decider;
	use arbiter_x_kernel_rift_bots::TacticalBot;
	{
		app.animate = false;
		let session = app.session.as_mut().unwrap();
		session.bot_delay = Duration::ZERO;
		let mut advisor = TacticalBot::new(session.pool.clone());
		let mut clicks = 0;
		while app.session.as_ref().unwrap().deciding().is_some() {
			assert!(clicks < 5_000, "seed {seed}: the game does not end");
			let session = app.session.as_ref().unwrap();
			if !session.human_turn() {
				if !other(&mut app) {
					app.tick();
				}
				continue;
			}
			let legal = session.legal();
			let wanted = advisor.decide(&session.view(), &legal).min(legal.len() - 1);
			let before = session.revision;
			let Some(wanted) = pick(&mut app, &legal, wanted) else {
				return app;
			};
			// The react offer answers first: its Pass, or React to answer on the board.
			if app.react_shown() {
				let (_, react, pass) = app.react_rects();
				if legal[wanted] == Choice::Pass {
					click(&mut app, pass.center_x(), pass.center_y());
					assert_ne!(app.session.as_ref().unwrap().revision, before);
					clicks += 1;
					continue;
				}
				click(&mut app, react.center_x(), react.center_y());
			}
			// The menu that asks which Equip cost, opened by the gear's drop: answered there, or
			// closed.
			if let Some(popup) = app.popup.take() {
				let asked = popup
					.items
					.iter()
					.position(|item| item.choices.first() == Some(&legal[wanted]));
				if let Some(at) = asked {
					let row = app.popup_rows(&popup)[at].center();
					app.popup = Some(popup);
					click(&mut app, row.x, row.y);
					assert_ne!(app.session.as_ref().unwrap().revision, before);
					clicks += 1;
					continue;
				}
			}
			let board = app.board.as_ref().unwrap();
			if let Choice::Mulligan { set_aside } = &legal[wanted] {
				let set_aside = set_aside.clone();
				for id in set_aside {
					let board = app.board.as_ref().unwrap();
					let element = board
						.elements
						.iter()
						.find(|element| element.key == Key::Object(id))
						.unwrap();
					let center = element.rect.center();
					click(&mut app, center.x, center.y);
				}
				let board = app.board.as_ref().unwrap();
				let confirm = board
					.elements
					.iter()
					.find(|element| element.key == Key::Confirm)
					.unwrap();
				let center = confirm.rect.center();
				click(&mut app, center.x, center.y);
			} else if let Some(button) = app.payment_button_for_test(wanted) {
				// A payment's answers are on its panel.
				click(&mut app, button.center_x(), button.center_y());
			} else if dragged(board, wanted) && !only_in_menu(&app, wanted) {
				let (from, to) = drag_for(&app, &legal[wanted])
					.unwrap_or_else(|| panic!("seed {seed}: no drag sends {:?}", legal[wanted]));
				drag(&mut app, from, to);
				// A move is planned by the drag and sent by Confirm.
				if matches!(legal[wanted], Choice::StartMove { .. }) {
					click_key(&mut app, Key::MoveGo);
				}
				if let Some(popup) = &app.popup {
					let position = popup
						.items
						.iter()
						.position(|item| item.choices.first() == Some(&legal[wanted]))
						.unwrap();
					let row = app.popup_rows(popup)[position].center();
					click(&mut app, row.x, row.y);
				}
			} else if click_in_menu(&mut app, wanted) {
			} else {
				let board = app.board.as_ref().unwrap();
				let offers = |element: &&board::Element| matches!(&element.action, Action::Choices(choices) if choices.contains(&wanted));
				let element = board
					.elements
					.iter()
					.filter(offers)
					.find(|element| !matches!(element.key, Key::Action(_)))
					.or_else(|| board.elements.iter().find(offers))
					.unwrap()
					.clone();
				// Scrolled so its row shows.
				if element.listed() {
					let top = element.rect.top - board.list_area.top;
					app.list.reveal(top, top + element.rect.height());
					app.list.settle();
				}
				let rect = app
					.board
					.as_ref()
					.unwrap()
					.shown_rect(&element, app.list.offset());
				let mut center = visible_point(
					app.board.as_ref().unwrap(),
					&element,
					rect,
					app.list.offset(),
				);
				// An answer under the question window: hide the window first.
				let board = app.board.as_ref().unwrap();
				if board.ask.is_some()
					&& board
						.hit(center.x, center.y, app.list.offset())
						.is_none_or(|index| board.elements[index].key != element.key)
				{
					click_key(&mut app, Key::AskToggle);
					let board = app.board.as_ref().unwrap();
					center = visible_point(board, &element, rect, app.list.offset());
				}
				click(&mut app, center.x, center.y);
				if let Some(popup) = &app.popup {
					let position = popup
						.items
						.iter()
						.position(|item| item.choices == [legal[wanted].clone()])
						.unwrap_or_else(|| {
							panic!(
								"seed {seed}: {:?} not in the popup of {:?} at {center:?}: {:?}",
								legal[wanted],
								element.key,
								popup
									.items
									.iter()
									.map(|item| &item.label)
									.collect::<Vec<_>>()
							)
						});
					let row = app.popup_rows(popup)[position].center();
					click(&mut app, row.x, row.y);
				}
			}
			// A pick held waits for Confirm.
			if app.board.as_ref().unwrap().element(Key::BatchGo).is_some() {
				click_key(&mut app, Key::BatchGo);
			}
			assert_ne!(
				app.session.as_ref().unwrap().revision,
				before,
				"seed {seed}: clicking did not send {:?} (deciding {:?})",
				legal[wanted],
				app.session.as_ref().unwrap().decision()
			);
			clicks += 1;
		}
	}
	app
}

/// Sends a legal answer no element of the board offers by itself: a play from outside the
/// hand, once its window is open (then the board offers it: `false`), or a row of a card's
/// menu, then the target it holds the card for.
fn click_in_menu(app: &mut App, wanted: usize) -> bool {
	let offered = |app: &App| {
		app.board.as_ref().unwrap().elements.iter().any(
			|element| matches!(&element.action, Action::Choices(choices) if choices.contains(&wanted)),
		)
	};
	if offered(app) {
		return false;
	}
	let board = app.board.as_ref().unwrap();
	let toggle = board
		.elements
		.iter()
		.find(|element| matches!(element.action, Action::ToggleElsewhere))
		.map(|element| element.key);
	if let Some(key) = toggle {
		click_key(app, key);
		app.refresh();
		if offered(app) {
			return false;
		}
	}
	let board = app.board.as_ref().unwrap();
	let choice = board.legal[wanted].clone();
	let found = board.elements.iter().find_map(|element| {
		let menu = app.card_menu(element.key)?;
		let row = menu.items.iter().position(|item| {
			item.choices.contains(&choice)
				|| matches!(&choice, Choice::Activate { source, index, .. }
						if item.ability == Some((*source, *index)))
		})?;
		Some((element.key, row))
	});
	let Some((key, row)) = found else {
		return false;
	};
	click_key(app, key);
	let popup = app.popup.as_ref().expect("the card's menu opens");
	let at = app.popup_rows(popup)[row].center();
	click(app, at.x, at.y);
	// A row whose ability chooses a target holds the card: a click on the target sends it.
	let target = app.drag.as_ref().and_then(|drag| {
		drag.targets
			.iter()
			.find(|target| {
				target
					.what
					.items
					.iter()
					.any(|item| item.choices.first() == Some(&choice))
			})
			.map(|target| target.rect.center())
	});
	if let Some(point) = target {
		click(app, point.x, point.y);
	}
	// Targets that are not all on the board are listed.
	let listed = app.popup.as_ref().and_then(|popup| {
		let row = popup
			.items
			.iter()
			.position(|item| item.choices.first() == Some(&choice))?;
		Some(app.popup_rows(popup)[row].center())
	});
	if let Some(point) = listed {
		click(app, point.x, point.y);
	}
	true
}

/// A drag that sends `choice` first: from a unit the pointer can grab, to the center of the
/// drop target that offers it.
fn drag_for(app: &App, choice: &Choice) -> Option<(skia_safe::Point, skia_safe::Point)> {
	let on = DROP_ON.with_borrow(Clone::clone);
	let board = app.board.as_ref()?;
	board.elements.iter().find_map(|element| {
		if !matches!(element.key, Key::Object(_)) {
			return None;
		}
		let rect = board.shown_rect(element, app.list.offset());
		let from = visible_point(board, element, rect, app.list.offset());
		let drag = app.drag_from(element.key, from)?;
		let target = drag
			.targets
			.iter()
			.find(|target| match (choice, target.what.plan) {
				(Choice::StartMove { to }, Some(planned)) => planned == *to,
				_ => target
					.what
					.items
					.iter()
					.filter(|item| on.as_ref().is_none_or(|on| item.label.contains(on)))
					.any(|item| item.choices.first() == Some(choice)),
			})?;
		// A point of the target that no smaller target covers.
		let to = [0.5f32, 0.2, 0.8, 0.1, 0.9]
			.iter()
			.flat_map(|y| [0.5f32, 0.1, 0.9].map(|x| (x, *y)))
			.map(|(x, y)| {
				skia_safe::Point::new(
					target.rect.left + target.rect.width() * x,
					target.rect.top + target.rect.height() * y,
				)
			})
			.find(|point| {
				drag.target_at(*point)
					.is_some_and(|found| std::ptr::eq(found, target))
			})?;
		Some((from, to))
	})
}

/// An ability no drag uses: a unit's that chooses nothing on the board, a row of its menu.
fn only_in_menu(app: &App, index: usize) -> bool {
	let choice = &app.board.as_ref().unwrap().legal[index];
	let Choice::Activate { source, index, .. } = choice else {
		return false;
	};
	drag_for(app, choice).is_none()
		&& app.card_menu(Key::Object(*source)).is_some_and(|menu| {
			let ability = Some((*source, *index));
			menu.items.iter().any(|item| item.ability == ability)
		})
}

/// Whether a legal choice is made by a drag: a move, or a card's own action (a play, Hide,
/// an ability) on a card shown on the board.
fn dragged(board: &board::Board, index: usize) -> bool {
	let choice = &board.legal[index];
	board::drag_only(choice)
		|| (board::by_drag(choice)
			&& board
				.anchors
				.get(&index)
				.is_some_and(|key| matches!(key, Key::Object(_))))
}

fn drag(app: &mut App, from: skia_safe::Point, to: skia_safe::Point) {
	past_reveal(app);
	app.pressed(from.x, from.y);
	for step in 1..=8 {
		let t = step as f32 / 8.0;
		app.pointer_moved(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
	}
	app.released(to.x, to.y);
}

/// A point of the element that hit testing gives to it (cards overlap in crowded rows).
fn visible_point(
	board: &board::Board,
	element: &board::Element,
	rect: skia_safe::Rect,
	scroll: f32,
) -> skia_safe::Point {
	let mut points = vec![rect.center()];
	for row in 1..8 {
		for column in 1..8 {
			points.push(skia_safe::Point::new(
				rect.left + rect.width() * column as f32 / 8.0,
				rect.top + rect.height() * row as f32 / 8.0,
			));
		}
	}
	points
		.into_iter()
		.find(|point| {
			board
				.hit(point.x, point.y, scroll)
				.is_some_and(|index| board.elements[index].key == element.key)
		})
		.unwrap_or(rect.center())
}

const REACT_TIME_FOR_SHOT: Duration = Duration::from_secs(60);

fn shots_dir() -> PathBuf {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

/// Draws the app, and keeps the picture in `path` when pictures are asked for (`AX_SHOTS=1`):
/// making a PNG takes longer than drawing it, and no test reads these.
fn picture(app: &mut App, path: PathBuf, (width, height): (i32, i32)) {
	if std::env::var_os("AX_SHOTS").is_some() {
		std::fs::write(path, render_png(app, width, height)).unwrap();
	} else {
		draw_at(app, width, height);
	}
}

/// Draws the app at a size, for what only a frame tells: no picture is made.
fn draw_at(app: &mut App, width: i32, height: i32) {
	arbiter_x_table::shot_drawn(app, width, height, (0.0, 0.0));
}

/// Clicks a front hit where it was last drawn (draws first).
fn click_front(app: &mut App, hit: front::Hit) {
	draw_at(app, 1600, 900);
	let rect = app
		.front
		.input
		.rect_of(&hit)
		.unwrap_or_else(|| panic!("{hit:?} is not drawn on {:?}", app.front.page));
	let center = rect.center();
	click(app, center.x, center.y);
}
