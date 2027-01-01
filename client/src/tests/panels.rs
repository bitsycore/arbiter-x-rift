//! What the table draws with the kit's widgets and takes through their input (`App::panels`):
//! the chat, the close buttons, the lists that scroll, the panels' buttons.

use super::*;
use crate::riftbound::app::pause::Panel;
use arbiter_x_kit::hits::Cursor;
use skia_safe::Contains;

/// A game with the chat of a game against a person (no link: a line said is only kept),
/// drawn once.
fn chat_app() -> App {
	let mut app = test_app(7);
	app.session.as_mut().unwrap().on_lan = true;
	app.refresh();
	draw_at(&mut app, 1600, 900);
	app
}

/// The chat's field is a field of the kit: a click places the caret, a drag selects, the
/// pointer is the text's over it, Ctrl+Z takes what was typed back, and a line holds `CHAT_MAX`
/// letters. Send is a button: it sends when the press began on it.
#[test]
fn the_chat_field_is_edited_as_every_field() {
	use crate::client::EditKey;
	use crate::riftbound::app::ChatHit;
	let mut app = chat_app();
	let icon = app.chat_button().unwrap().center();
	click(&mut app, icon.x, icon.y);
	assert!(app.chat_open && app.wants_text(), "the icon opens the chat");
	app.text("brave world");
	draw_at(&mut app, 1600, 900);
	let rects = app.chat_rects().unwrap();
	let (field, send) = (rects.field, rects.send.center());
	assert_eq!(
		app.panels.rect_of(&Panel::Chat(ChatHit::Field)),
		Some(field)
	);
	let y = field.center_y();
	// A click at its start puts the caret there.
	click(&mut app, field.left + 14.0, y);
	draw_at(&mut app, 1600, 900);
	app.text("hello ");
	assert_eq!(app.chat_draft, "hello brave world");
	// The text's pointer over the field, the arrow over the table.
	app.pointer_moved(field.center_x(), y);
	assert_eq!(app.cursor(), Cursor::Text);
	app.pointer_moved(field.center_x(), 600.0);
	assert_eq!(app.cursor(), Cursor::Arrow);
	// A drag from its start past its end selects it all: what is typed takes its place,
	// and nothing behind the chat follows the pointer meanwhile.
	app.pressed(field.left + 2.0, y);
	draw_at(&mut app, 1600, 900);
	app.pointer_moved(field.right - 4.0, y);
	app.pointer_moved(field.right - 4.0, 600.0);
	assert!(
		app.hover.is_none(),
		"the table is not lit under a selection"
	);
	draw_at(&mut app, 1600, 900);
	app.released(field.right - 4.0, 600.0);
	assert_eq!(
		app.panels.copy(&mut app.chat_draft, false).as_deref(),
		Some("hello brave world")
	);
	app.text("x");
	assert_eq!(app.chat_draft, "x");
	// Ctrl+Z takes back what was typed without a pause, Ctrl+Y gives it again. The pictures
	// drawn between the letters above may each have been a pause: a step for each.
	let mut steps = 0;
	while !app.chat_draft.is_empty() && steps < 4 {
		app.edit_key(EditKey::Undo, false);
		steps += 1;
	}
	assert_eq!(app.chat_draft, "");
	for _ in 0..steps {
		app.edit_key(EditKey::Redo, false);
	}
	assert_eq!(app.chat_draft, "x");
	app.edit_key(EditKey::SelectAll, false);
	app.text("hello brave world");
	draw_at(&mut app, 1600, 900);
	// A drag over a part of it selects that part (from its end: a second press where the
	// last one was takes the word).
	let size = app.panels.rect_of(&Panel::Chat(ChatHit::Field)).unwrap();
	let brave = size.left
		+ 12.0
		+ app.painter.width(
			"hello brave",
			(size.height() * 0.4).min(15.0),
			crate::text::Face::Regular,
		);
	app.pressed(brave, y);
	draw_at(&mut app, 1600, 900);
	app.pointer_moved(field.left + 2.0, y);
	draw_at(&mut app, 1600, 900);
	app.released(field.left + 2.0, y);
	assert_eq!(
		app.panels.copy(&mut app.chat_draft, false).as_deref(),
		Some("hello brave")
	);
	// No more letters than a line holds, what is selected making room.
	app.edit_key(EditKey::SelectAll, false);
	app.text(&"long ".repeat(100));
	assert_eq!(
		app.chat_draft.chars().count(),
		crate::riftbound::lan::CHAT_MAX
	);
	app.text("more");
	assert_eq!(
		app.chat_draft.chars().count(),
		crate::riftbound::lan::CHAT_MAX
	);
	picture(&mut app, shots_dir().join("chat-field.png"), (1600, 900));
	// A press on the table let go on Send sends nothing; a click on Send does, and the
	// field keeps the keyboard.
	app.pressed(send.x, 600.0);
	app.released(send.x, send.y);
	assert!(app.session.as_ref().unwrap().chat.lines.is_empty());
	draw_at(&mut app, 1600, 900);
	click(&mut app, send.x, send.y);
	assert_eq!(app.session.as_ref().unwrap().chat.lines.len(), 1);
	assert!(app.chat_draft.is_empty() && app.wants_text());
	app.text("again");
	assert_eq!(app.chat_draft, "again");
	// Escape closes it, and the keys are the game's again.
	app.escape();
	assert!(!app.chat_open && !app.wants_text());
	app.tick();
	assert!(app.panels.focus().is_none());
}

/// An open pile's close button is the kit's: it lights under the pointer and closes the
/// pile; nothing under the pile is lit meanwhile.
#[test]
fn a_pile_closes_by_the_kits_button() {
	for (width, height) in [(1600, 900), (390, 844)] {
		let mut app = chat_app();
		play_for_human(&mut app, 12);
		draw_at(&mut app, width, height);
		app.pile = Some(session::me());
		let shot = render_png(&mut app, width, height);
		if width == 390 {
			std::fs::write(shots_dir().join("pile-phone.png"), shot).unwrap();
		} else {
			std::fs::write(shots_dir().join("pile-wide.png"), shot).unwrap();
		}
		let close = app.panels.rect_of(&Panel::PileClose).expect("drawn");
		assert_eq!(Some(close), app.pile_layout().map(|layout| layout.close));
		app.pointer_moved(close.center_x(), close.center_y());
		assert_eq!(app.panels.hover(), Some(&Panel::PileClose));
		// The chat's icon is under the pile: it takes no pointer.
		let icon = app.chat_button().unwrap().center();
		if !close.contains(icon) {
			app.pointer_moved(icon.x, icon.y);
			assert_eq!(
				app.panels.hover(),
				Some(&Panel::Away),
				"{width}: lit under the pile"
			);
		}
		click(&mut app, close.center_x(), close.center_y());
		assert!(app.pile.is_none(), "{width}: the button did not close it");
	}
}

/// A phone's card sheet closes by its X, a button of the kit: lit when pressed, it closes
/// when the press that began on it ends on it.
#[test]
fn a_phones_card_sheet_closes_by_the_kits_button() {
	let mut app = test_app(4);
	play_for_human(&mut app, 12);
	draw_at(&mut app, 390, 844);
	let board = app.board.as_ref().unwrap();
	let unit = board
		.elements
		.iter()
		.find(|element| element.card_view().is_some() && !board.hand.contains(&element.key))
		.map(|element| element.rect.center())
		.expect("a card on the board");
	app.long_press(unit.x, unit.y);
	app.released(unit.x, unit.y);
	draw_at(&mut app, 390, 844);
	let close = app.panels.rect_of(&Panel::SheetClose).expect("drawn");
	assert_eq!(
		close,
		crate::riftbound::inspect::close_rect(app.screen_rect())
	);
	let at = close.center();
	// Slid off it, the press closes nothing.
	app.touched(at.x, at.y);
	assert!(app.inspect.is_some(), "it closes when the finger lifts");
	app.pointer_moved(at.x - 200.0, at.y + 300.0);
	app.released(at.x - 200.0, at.y + 300.0);
	assert!(app.inspect.is_some());
	app.touched(at.x, at.y);
	app.released(at.x, at.y);
	assert!(app.inspect.is_none());
	// The table's long press is the kit's: one time, one reach.
	assert_eq!(app::LONG_PRESS, arbiter_x_kit::input::LONG_PRESS);
}

/// A game played on until its listed answers are more than fit: the list of every choice
/// (`tips`), or a question's window on a screen `width` wide.
fn list_app(tips: bool, width: i32, height: i32) -> Option<App> {
	for seed in 1..40 {
		let mut app = test_app(seed);
		app.animate = false;
		app.tips = tips;
		draw_at(&mut app, width, height);
		for _ in 0..60 {
			play_for_human(&mut app, 1);
			// The list is measured when it is drawn: a list that scrolled may be the last picture's.
			if app.list.scrolls() {
				draw_at(&mut app, width, height);
			}
			let board = app.board.as_ref().unwrap();
			// By a row at least: the last one is then out of view.
			let over = app.list.content_height() - app.list.viewport().height();
			let whole = app.list.viewport() == board.list_area
				&& board.list_area.height() >= board.list_row;
			if app.list.scrolls()
				&& whole
				&& over >= board.list_row
				&& (tips || board.ask.is_some())
			{
				return Some(app);
			}
			if app.session.as_ref().unwrap().over() {
				break;
			}
		}
	}
	None
}

/// The listed answers scroll as every list of the kit: a row a notch of the wheel, a drag
/// that is no click, a bar that is held, rows cut at the list's edges and clicked where
/// they show. A click on a row still answers.
#[test]
fn the_listed_answers_scroll_by_the_wheel_a_drag_and_the_bar() {
	use skia_safe::Point;
	let lists = [
		("list-tips-wide", true, 1600, 900),
		("list-ask-wide", false, 1600, 900),
		("list-ask-phone", false, 390, 844),
	];
	for (name, tips, width, height) in lists {
		let mut app = list_app(tips, width, height)
			.unwrap_or_else(|| panic!("{name}: no game listed more answers than fit"));
		draw_at(&mut app, width, height);
		let board = app.board.as_ref().unwrap();
		let (view, row) = (board.list_area, board.list_row);
		assert_eq!(app.list.viewport(), view, "{name}");
		let most = app.list.content_height() - view.height();
		assert!(most > 0.0);
		let listed: Vec<Key> = board
			.elements
			.iter()
			.filter(|element| element.listed())
			.map(|element| element.key)
			.collect();
		let shown = |app: &App, key: Key| {
			let board = app.board.as_ref().unwrap();
			board.shown_rect(board.element(key).unwrap(), app.list.offset())
		};
		assert!((shown(&app, listed[0]).top - view.top).abs() < row);
		assert!(
			shown(&app, *listed.last().unwrap()).is_empty(),
			"{name}: the last row shows before any scroll"
		);
		let revision = app.session.as_ref().unwrap().revision;
		let at = Point::new(view.center_x(), view.center_y());
		// The wheel: a row a notch, eased.
		app.wheel(at.x, at.y, -1.0);
		assert!(app.animating(), "{name}: the wheel's ease is drawn");
		app.list.settle();
		assert!((app.list.offset() - row.min(most)).abs() < 0.01, "{name}");
		app.wheel(at.x, at.y, 1.0);
		app.list.settle();
		assert_eq!(app.list.offset(), 0.0);
		// A drag moves the rows with the pointer, by any part of a row, and is no click.
		app.pressed(at.x, at.y);
		app.pointer_moved(at.x, at.y - row * 0.5);
		let dragged = app.list.offset();
		assert!((dragged - (row * 0.5).min(most)).abs() < 0.01, "{name}");
		picture(
			&mut app,
			shots_dir().join(format!("{name}.png")),
			(width, height),
		);
		app.released(at.x, at.y - row * 0.5);
		app.list.settle();
		assert_eq!(app.session.as_ref().unwrap().revision, revision);
		assert!(app.popup.is_none() && app.drag.is_none(), "{name}");
		// The first row is cut at the list's top edge, and clicked only where it shows.
		let offset = app.list.offset();
		let first = shown(&app, listed[0]);
		assert!(first.top >= view.top && first.height() > 0.0, "{name}");
		let board = app.board.as_ref().unwrap();
		let whole = board.element(listed[0]).unwrap().rect;
		assert!(first.height() < whole.height(), "{name}: the row is cut");
		let above = board.hit(first.center_x(), view.top - 3.0, offset);
		assert!(
			above.is_none_or(|index| board.elements[index].key != listed[0]),
			"{name}: a row is clicked outside the list"
		);
		// The bar, drawn beside the rows: a press on its track brings the thumb there, and
		// the held thumb follows the pointer.
		draw_at(&mut app, width, height);
		let bar = Point::new(view.right + 6.0, view.bottom - 3.0);
		assert!(app.list.on_bar(bar), "{name}: no bar");
		app.pressed(bar.x, bar.y);
		assert!(app.list.bar_held(), "{name}");
		assert!((app.list.offset() - most).abs() < 0.01, "{name}");
		assert!(!shown(&app, *listed.last().unwrap()).is_empty());
		app.pointer_moved(bar.x + 30.0, view.top);
		assert_eq!(app.list.offset(), 0.0, "{name}");
		app.released(bar.x + 30.0, view.top);
		assert_eq!(app.session.as_ref().unwrap().revision, revision);
		// A click on a row answers.
		click_key(&mut app, listed[0]);
		assert!(
			app.session.as_ref().unwrap().revision != revision || app.popup.is_some(),
			"{name}: a click on a row did nothing"
		);
	}
}

/// A panel's buttons are clicked where the last frame drew them, by the kit's input: one
/// not drawn yet takes no click, a press that slides to another clicks nothing, a click
/// away closes the pause menu and hides the game's end, and one on the panel itself does
/// nothing.
#[test]
fn a_panels_buttons_answer_through_the_kits_input() {
	use crate::riftbound::app::PauseButton;
	let mut app = test_app(3);
	app.open_pause();
	let (sheet, buttons) = app.pause_rects();
	let panel = sheet.panel;
	let center = |wanted: PauseButton| {
		buttons
			.iter()
			.find(|(button, _)| *button == wanted)
			.map(|(_, rect)| rect.center())
			.expect("the button")
	};
	let (resume, concede) = (center(PauseButton::Resume), center(PauseButton::Concede));
	// No frame yet: the menu is not on screen, nothing of it is clicked.
	app.pressed(resume.x, resume.y);
	app.released(resume.x, resume.y);
	assert!(app.pause, "a button no frame drew was clicked");
	frame(&app);
	assert_eq!(
		app.panels.rect_of(&Panel::Pause(PauseButton::Resume)),
		buttons
			.iter()
			.find(|(button, _)| *button == PauseButton::Resume)
			.map(|(_, rect)| *rect),
		"the button is where the layout says"
	);
	app.pressed(panel.center_x(), panel.top + 30.0);
	app.released(panel.center_x(), panel.top + 30.0);
	assert!(app.pause, "a click on the panel closed it");
	app.pressed(concede.x, concede.y);
	app.released(resume.x, resume.y);
	assert!(app.pause && !app.finish_shown(), "a slide clicked");
	click(&mut app, panel.left - 30.0, panel.top);
	assert!(!app.pause, "a click away closes the menu");
	app.open_pause();
	click(&mut app, concede.x, concede.y);
	assert!(app.pause && !app.finish_shown(), "one press conceded");
	click(&mut app, concede.x, concede.y);
	assert!(!app.pause && app.finish_shown(), "Concede ends the game");
	// The game's end: its body takes the click and keeps the panel, a click away hides it.
	let (sheet, _) = app.finish_rects();
	let panel = sheet.panel;
	click(&mut app, panel.center_x(), panel.top + 20.0);
	assert!(app.finish_shown(), "a click on the end panel hid it");
	click(&mut app, panel.left - 30.0, panel.top);
	assert!(!app.finish_shown(), "a click away shows the board");
}
