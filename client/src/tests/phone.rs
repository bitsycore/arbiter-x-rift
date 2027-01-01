//! The phone layout: the action bar, edge to edge, sheets, touches.

use super::*;

/// A phone's card sheet fills the screen: a tap on it keeps it (a drag scrolls), its X
/// closes it, and so does Back (Esc).
#[test]
fn phone_facedown_cards_sit_on_the_right_edge() {
	if !packs().exists() {
		return;
	}
	// Starters full of Hidden cards.
	let probe = App::new(real_cards(), 0);
	let Cards::Pack(catalog) = &probe.cards else {
		return;
	};
	let find = |legend: &str| {
		catalog
			.decks
			.iter()
			.position(|deck| deck.legend() == Some(&id_of(legend)) && deck.list.is_some())
			.expect("the starter")
	};
	let (yours, theirs) = (find("rad-153-167"), find("ven-143-166"));
	let mut seen = 0;
	'seeds: for seed in 0..8 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		app.start(Some((yours, theirs)), BotKind::Tactical).unwrap();
		for _ in 0..800 {
			// Hide a card whenever one can be hidden, else play on.
			let session = app.session.as_mut().unwrap();
			match session
				.legal()
				.into_iter()
				.find(|choice| matches!(choice, Choice::Hide { .. }))
			{
				Some(hide) if session.human_turn() => {
					session.apply(hide);
					play_for_human(&mut app, 0);
				}
				_ => play_for_human(&mut app, 6),
			}
			if app.session.as_ref().is_none_or(session::Session::over) {
				continue 'seeds;
			}
			draw_at(&mut app, 390, 844);
			let board = app.board.as_ref().unwrap();
			let hidden: Vec<_> = board
				.view
				.battlefields
				.iter()
				.flat_map(|field| field.facedown.cards.iter().map(|card| card.id))
				.collect();
			if hidden.is_empty() {
				continue;
			}
			let rect_of = |id| board.element(Key::Object(id)).map(|element| element.rect);
			let units: Vec<skia_safe::Rect> = board
				.view
				.battlefields
				.iter()
				.flat_map(|field| field.units.cards.iter().filter_map(|card| rect_of(card.id)))
				.collect();
			for id in &hidden {
				let rect = rect_of(*id).expect("a facedown card is drawn");
				assert!(
					rect.height() <= 44.0,
					"seed {seed}: facedown card too large"
				);
				for unit in &units {
					assert!(
						!skia_safe::Rect::intersects(&rect, unit),
						"seed {seed}: a facedown card covers a unit"
					);
				}
			}
			if seen == 0 {
				let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
				std::fs::create_dir_all(&dir).unwrap();
				picture(&mut app, dir.join("facedown-phone.png"), (390, 844));
			}
			seen += 1;
			continue 'seeds;
		}
	}
	assert!(seen >= 2, "only {seen} games with facedown cards");
}

/// A phone's action bar: End with its turn circle; the chain in a dialog that minimizes to
/// an icon (and opens again on a new item); a reaction that waits, then minimizes to an
/// icon and comes back from it.
#[test]
fn phone_action_bar_holds_the_minimized() {
	use skia_safe::Contains;
	let (mut chain_done, mut react_done, mut end_done) = (false, false, false);
	for seed in 0..12 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::from_secs(5));
		draw_at(&mut app, 390, 844);
		for _ in 0..300 {
			drive_human(&mut app, 1, false);
			app.board = None;
			app.refresh();
			draw_at(&mut app, 390, 844);
			let board = app.board.as_ref().unwrap();
			assert!(board.layout.compact);
			let end = board.elements.iter().find(
				|element| matches!(element.key, Key::End(index) if board.legal[index] == Choice::EndTurn),
			);
			if !end_done && let Some(end) = end {
				assert!(
					board.layout.bar.contains(end.rect),
					"End sits in the action bar"
				);
				picture(&mut app, shots_dir().join("bar-end-phone.png"), (390, 844));
				end_done = true;
			}
			// Few test cards react: the popup is opened on the chain's top item.
			if !react_done && let Some(top) = app.board.as_ref().unwrap().view.chain.last() {
				app.react = Some(app::React {
					since: crate::platform::Instant::now(),
					card: top.card.clone(),
					ability: top.ability,
					focus: None,
					yours: top.controller == session::me(),
					waiting: false,
					waits_since: crate::platform::Instant::now(),
					hidden: false,
					moved: skia_safe::Point::default(),
					effect: None,
					extra: 0.0,
					sides: None,
				});
			}
			if !react_done && app.react_shown() {
				picture(
					&mut app,
					shots_dir().join("bar-react-phone.png"),
					(390, 844),
				);
				let (_, wait, _) = app.react_rects();
				click(&mut app, wait.center_x(), wait.center_y());
				assert!(
					app.react.as_ref().unwrap().waiting,
					"Wait stops the countdown"
				);
				assert!(!app.react_shown(), "Wait drops it into the action bar");
				assert!(
					app.board
						.as_ref()
						.unwrap()
						.element(Key::BarIcon(board::BarIcon::React))
						.is_some()
				);
				picture(
					&mut app,
					shots_dir().join("bar-react-hidden-phone.png"),
					(390, 844),
				);
				click_key(&mut app, Key::BarIcon(board::BarIcon::React));
				assert!(app.react_shown(), "the icon brings it back");
				react_done = true;
			}
			if !chain_done && app.chain_box().is_some() {
				picture(
					&mut app,
					shots_dir().join("bar-chain-phone.png"),
					(390, 844),
				);
				let hide = app
					.panels
					.rect_of(&app::pause::Panel::ChainHide)
					.expect("drawn");
				click(&mut app, hide.center_x(), hide.center_y());
				assert!(app.chain_box().is_none());
				assert!(
					app.board
						.as_ref()
						.unwrap()
						.element(Key::BarIcon(board::BarIcon::Chain))
						.is_some()
				);
				picture(
					&mut app,
					shots_dir().join("bar-chain-hidden-phone.png"),
					(390, 844),
				);
				click_key(&mut app, Key::BarIcon(board::BarIcon::Chain));
				assert!(app.chain_box().is_some());
				chain_done = true;
			}
			if chain_done && react_done && end_done {
				return;
			}
			if app.session.as_ref().is_none_or(session::Session::over) {
				break;
			}
		}
	}
	panic!("seen: chain {chain_done}, react {react_done}, end {end_done}");
}

/// On a phone whose own bars cover the top and bottom, the table runs edge to edge: the
/// layout keeps its bars out of what the screen covers, the bar rows run under it.
#[test]
fn phone_runs_edge_to_edge() {
	let mut app = test_app(4);
	play_for_human(&mut app, 12);
	let shot = render_png_inset(&mut app, 390, 844, (47.0, 34.0));
	let layout = app.layout();
	assert!(
		app.safe.0 > 40.0 && app.safe.1 > 30.0,
		"safe {:?}",
		app.safe
	);
	assert!(layout.bars[0].top >= app.safe.0);
	assert!(layout.bars[1].bottom <= HEIGHT - app.safe.1);
	assert!(app.frame.top <= 0.0 && app.frame.bottom >= HEIGHT);
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("edge-phone.png"), shot).unwrap();
	// The loading screen, on the same phone.
	let mut surface = surfaces::raster_n32_premul((390, 844)).unwrap();
	loading::draw(surface.canvas(), 390.0, 844.0);
	let png = surface
		.image_snapshot()
		.encode(None, EncodedImageFormat::PNG, 100)
		.unwrap();
	std::fs::write(dir.join("loading-phone.png"), png.as_bytes()).unwrap();
}

/// A finger pressed on one menu row and slid onto another lights neither the other row nor
/// opens anything when it lifts there: as on a phone, a press slid off is cancelled.
#[test]
fn a_finger_slid_off_a_row_cancels_it() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	draw_at(&mut app, 390, 844);
	let rect = |hit| app.front.input.rect_of(&hit).expect("the hub's row");
	let decks = rect(front::Hit::Go(Page::Decks)).center();
	let collection = rect(front::Hit::Go(Page::Collection)).center();
	app.touched(decks.x - 40.0, decks.y);
	assert_eq!(app.front.input.hover(), Some(&front::Hit::Go(Page::Decks)));
	// Held, it shows the press ripple.
	app.front.still = true;
	picture(
		&mut app,
		shots_dir().join("press-ripple-phone.png"),
		(390, 844),
	);
	app.front.still = false;
	app.pointer_moved(collection.x, collection.y);
	assert_eq!(
		app.front.input.hover(),
		None,
		"the row under the finger lit"
	);
	app.released(collection.x, collection.y);
	assert_eq!(app.front.page, Page::Hub, "a slid-off press opened a page");
	// Pressed and lifted on the same row, it opens it.
	app.touched(collection.x, collection.y);
	app.released(collection.x, collection.y);
	assert_eq!(app.front.page, Page::Collection);
}

/// A phone's collection: the filter panel opens from its button, and every filter in it
/// fits on the screen; a filter tapped there applies, Done closes it.
#[test]
fn phone_collection_filters_fit() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	app.front.still = true;
	app.front.go(Page::Collection);
	draw_at(&mut app, 390, 844);
	let button = app
		.front
		.input
		.rect_of(&front::Hit::Filters)
		.expect("a Filters button");
	assert!(button.right <= app.width);
	click(&mut app, button.center_x(), button.center_y());
	assert!(app.front.filters_open);
	let shot = render_png(&mut app, 390, 844);
	for hit in [
		front::Hit::Cost(7),
		front::Hit::Set("VEN"),
		front::Hit::ClearFilters,
		front::Hit::Domain(arbiter_x_kernel_rift::cards::Domain::Order),
	] {
		let rect = app
			.front
			.input
			.rect_of(&hit)
			.expect("a filter in the panel");
		assert!(
			rect.left >= 0.0 && rect.right <= app.width,
			"{hit:?} off the screen: {rect:?}"
		);
	}
	let cost = app
		.front
		.input
		.rect_of(&front::Hit::Cost(3))
		.unwrap()
		.center();
	click(&mut app, cost.x, cost.y);
	assert_eq!(app.front.filter.cost, Some(3));
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("collection-filters-phone.png"), shot).unwrap();
	draw_at(&mut app, 390, 844);
	let done = app.front.input.rect_of(&front::Hit::Filters).unwrap();
	click(&mut app, done.center_x(), done.center_y());
	assert!(!app.front.filters_open);
}

#[test]
fn phone_card_sheet_closes_by_its_x() {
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
	assert!(app.inspect.is_some());
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	picture(&mut app, dir.join("sheet-phone.png"), (390, 844));
	click(&mut app, 200.0, 450.0);
	assert!(app.inspect.is_some(), "a tap closed the phone's sheet");
	let close = crate::riftbound::inspect::close_rect(app.screen_rect()).center();
	click(&mut app, close.x, close.y);
	assert!(app.inspect.is_none(), "the X did not close it");
	app.long_press(unit.x, unit.y);
	app.escape();
	assert!(app.inspect.is_none());
	// The mulligan asks in the middle of a phone's screen.
	let mut app = test_app(4);
	draw_at(&mut app, 390, 844);
	picture(&mut app, dir.join("mulligan-phone.png"), (390, 844));
}

/// A finger held on a card opens that card, on a phone and on a tablet: the one drawn on top
/// where the finger is, whatever a tap there would do (a unit on a battlefield that answers a
/// question opened the battlefield, or nothing). Panels over the table are left out here.
#[test]
fn a_long_press_opens_the_card_under_the_finger() {
	let held: Vec<(usize, usize)> = std::thread::scope(|scope| {
		let games: Vec<_> = [(390, 844), (1180, 820)]
			.into_iter()
			.flat_map(|size| (0..3).map(move |seed| (size, seed)))
			.map(|(size, seed)| scope.spawn(move || cards_held(size, seed)))
			.collect();
		games.into_iter().map(|game| game.join().unwrap()).collect()
	});
	let total: usize = held.iter().map(|(total, _)| total).sum();
	let staged: usize = held.iter().map(|(_, staged)| staged).sum();
	assert!(
		total > 500 && staged > 20,
		"{total} cards held, {staged} during a question"
	);
}

/// Plays a seed's game on a screen of `w` by `h` and holds every card in reach, now and then:
/// how many, and how many of them during a question.
fn cards_held((w, h): (i32, i32), seed: u64) -> (usize, usize) {
	use skia_safe::Contains;
	let (mut total, mut staged) = (0, 0);
	let mut app = test_app(seed);
	for step in 0..120 {
		if app.session.as_ref().unwrap().deciding().is_none() {
			break;
		}
		play_for_human(&mut app, 1);
		if step % 4 != 0 {
			continue;
		}
		// A reveal stays by the clock: it would cover the table in some pictures only.
		app.session.as_mut().unwrap().reveal = None;
		draw_at(&mut app, w, h);
		let board = app.board.as_ref().unwrap();
		let scroll = app.list.offset();
		// Each card, at a point where it is the last element drawn.
		let mut cases = Vec::new();
		for (index, element) in board.elements.iter().enumerate() {
			let board::Kind::Card { view } = &element.kind else {
				continue;
			};
			let rect = board.shown_rect(element, scroll);
			let point = (1..6)
				.flat_map(|row| (1..6).map(move |column| (row, column)))
				.map(|(row, column)| {
					skia_safe::Point::new(
						rect.left + rect.width() * column as f32 / 6.0,
						rect.top + rect.height() * row as f32 / 6.0,
					)
				})
				.find(|point| {
					board
						.elements
						.iter()
						.rposition(|other| board.shown_rect(other, scroll).contains(*point))
						== Some(index)
				});
			if let Some(point) = point {
				cases.push((view.card.clone(), point));
			}
		}
		for (card, point) in cases {
			draw_at(&mut app, w, h);
			let board = app.board.as_ref().unwrap();
			let covered = app.pile.is_some()
				|| app.popup.is_some()
				|| app.pause
				|| app.chat_open
				|| app.log_open
				|| app.finish_shown()
				|| app.damage_shown()
				|| app.payment_shown()
				|| app.timeline().is_some()
				|| app.react.is_some()
				|| app.chain_box().is_some_and(|panel| panel.contains(point))
				|| board.ask.is_some_and(|ask| ask.rect.contains(point))
				|| (board.layout.compact && board.layout.prompt.contains(point));
			if covered {
				continue;
			}
			let question = board.stage.is_some();
			app.touched(point.x, point.y);
			app.long_press(point.x, point.y);
			let opened = app.inspect.take().map(|inspect| inspect.card);
			app.released(point.x, point.y);
			app.pointer_gone();
			assert_eq!(
				opened.as_ref(),
				Some(&card),
				"{w}x{h} seed {seed} step {step}: held at {point:?}"
			);
			total += 1;
			staged += question as usize;
		}
	}
	(total, staged)
}
