//! The table: drags, effects, the chain and piles, hidden cards.

use super::*;

/// A unit given Might by another card (a battlefield, a unit, an Equipment) lists each
/// source in its large view. Shot: the large view.
#[test]
fn large_card_lists_might_sources() {
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, false);
			let session = app.session.as_ref().unwrap();
			let board = app.board.as_ref().unwrap();
			let found = board
				.elements
				.iter()
				.find_map(|element| match &element.kind {
					board::Kind::Card { view }
						if view.might.is_some()
							&& !arbiter_x_kernel_rift::might_sources(
								&session.pool,
								session.game.state(),
								view.id,
							)
							.is_empty() =>
					{
						Some(view.clone())
					}
					_ => None,
				});
			let Some(view) = found else {
				continue;
			};
			let inspect = inspect::Inspect {
				card: view.card.clone(),
				live: Some(view),
			};
			let facts = app.inspect_facts(&inspect);
			assert!(!facts.might_from.is_empty());
			app.inspect = Some(inspect);
			picture(
				&mut app,
				shots_dir().join("inspect-might-sources.png"),
				(1600, 900),
			);
			return;
		}
	}
	panic!("no unit with Might from another card in 40 games");
}

/// A card in hand whose cost is changed (a card on the table, "your next card costs less")
/// shows what it costs now, and its large view says what changes it. Shot: the table.
#[test]
fn hand_card_shows_its_changed_cost() {
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, false);
			let board = app.board.as_ref().unwrap();
			let found = board
				.elements
				.iter()
				.find_map(|element| match &element.kind {
					board::Kind::Card { view } if view.cost.is_some() => Some(view.clone()),
					_ => None,
				});
			let Some(view) = found else {
				continue;
			};
			let inspect = inspect::Inspect {
				card: view.card.clone(),
				live: Some(view),
			};
			let facts = app.inspect_facts(&inspect);
			assert!(!facts.cost_from.is_empty());
			picture(
				&mut app,
				shots_dir().join("hand-changed-cost.png"),
				(1600, 900),
			);
			app.inspect = Some(inspect);
			picture(
				&mut app,
				shots_dir().join("inspect-changed-cost.png"),
				(1600, 900),
			);
			return;
		}
	}
	panic!("no card in hand with a changed cost in 40 games");
}

/// Damage, deaths, fights, targets and cards changing zones play effects on the table.
#[test]
fn fights_and_deaths_play_effects() {
	let mut app = test_app(4);
	let mut seen = std::collections::BTreeSet::new();
	for _ in 0..400 {
		drive_human(&mut app, 1, true);
		assert!(app.stamps_at_once() <= 1, "two stamps on one battlefield");
		let names = app.fx_names();
		if names.contains(&"kill") && !seen.contains("kill") {
			picture(&mut app, shots_dir().join("fx-kill.png"), (1600, 900));
		}
		let fight = |names: &[&str]| names.contains(&"Fight") || names.contains(&"Showdown");
		if fight(&names)
			&& !seen
				.iter()
				.any(|name| *name == "Fight" || *name == "Showdown")
		{
			picture(&mut app, shots_dir().join("fx-fight.png"), (1600, 900));
		}
		if names.contains(&"aim") && !seen.contains("aim") {
			app.age_fx(Duration::from_millis(500));
			picture(&mut app, shots_dir().join("fx-aim.png"), (1600, 900));
		}
		if names.contains(&"fly") && !seen.contains("fly") {
			app.age_fx(Duration::from_millis(250));
			picture(&mut app, shots_dir().join("fx-fly.png"), (1600, 900));
		}
		seen.extend(app.fx_names());
		// A card you drew is not in your hand until its flight lands, then it is.
		let board = app.board.as_ref().unwrap();
		if let Some(waiting) = board
			.hand
			.iter()
			.copied()
			.find(|key| app.awaits_flight(*key))
		{
			app.age_fx(Duration::from_secs(2));
			app.prune_fx();
			assert!(!app.awaits_flight(waiting), "it lands");
			seen.insert("landed");
		}
		let all: Vec<&str> = seen.iter().copied().collect();
		if seen.contains("kill")
			&& fight(&all)
			&& seen.contains("damage")
			&& seen.contains("aim")
			&& seen.contains("fly")
			&& seen.contains("landed")
		{
			return;
		}
		if app.session.as_ref().is_none_or(session::Session::over) {
			break;
		}
	}
	panic!("effects seen: {seen:?}");
}

/// A card on the chain (the panel on the desktop's right) zooms under the pointer and opens
/// whole on a right click, as a card on the board does.
#[test]
fn chain_cards_zoom_and_open() {
	for seed in 0..12 {
		let mut app = test_app(seed);
		draw_at(&mut app, 1600, 900);
		for _ in 0..300 {
			drive_human(&mut app, 1, false);
			if app
				.session
				.as_ref()
				.is_none_or(crate::riftbound::session::Session::over)
			{
				break;
			}
			draw_at(&mut app, 1600, 900);
			let board = app.board.as_ref().unwrap();
			let Some(top) = board.view.chain.last().map(|item| item.card.clone()) else {
				continue;
			};
			// The top item's row: the first under the panel's label.
			let chain = board.layout.chain;
			let row = skia_safe::Point::new(chain.left + 30.0, chain.top + 12.0 + 18.0 + 23.0);
			app.pointer_moved(row.x, row.y);
			assert_eq!(app.detail.as_ref().map(|(card, _)| card), Some(&top));
			app.right_click(row.x, row.y);
			assert_eq!(
				app.inspect.as_ref().map(|inspect| &inspect.card),
				Some(&top)
			);
			return;
		}
	}
	panic!("no game put a card on the chain");
}

/// A click on a plate opens that player's trash and banished cards; a card there opens the
/// card sheet, a click elsewhere closes the panel.
#[test]
fn the_piles_open_the_trash_and_a_bar_the_log() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.react_time = None;
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	for _ in 0..400 {
		play_for_human(&mut app, 6);
		let view = app.session.as_ref().unwrap().view();
		if !view.players[&crate::riftbound::session::me().to_string()]
			.trash
			.cards
			.is_empty()
		{
			break;
		}
	}
	draw_at(&mut app, 1600, 900);
	let piles = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Piles(crate::riftbound::session::me()))
		.unwrap()
		.rect;
	// The trash, beside the deck at the end of your hand.
	let trash = board::pile_spots(piles)[1];
	click(&mut app, trash.center_x(), trash.center_y());
	assert_eq!(app.pile, Some(crate::riftbound::session::me()));
	let layout = app.pile_layout().unwrap();
	assert!(!layout.cards.is_empty());
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	picture(&mut app, dir.join("pile.png"), (1600, 900));
	let card = layout.cards[0].0.center();
	click(&mut app, card.x, card.y);
	assert!(app.inspect.is_some());
	app.inspect = None;
	click(&mut app, 4.0, 4.0);
	assert_eq!(app.pile, None);
	// A phone: a tap on a player's bar opens the log, a tap anywhere else closes it.
	draw_at(&mut app, 390, 844);
	let bar = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Hero(crate::riftbound::session::them()))
		.unwrap()
		.rect;
	click(&mut app, bar.left + 30.0, bar.center_y());
	assert!(app.log_open, "the bar opens the log");
	picture(&mut app, dir.join("log-phone.png"), (390, 844));
	let hand = app.layout().hand;
	click(&mut app, hand.center_x(), hand.bottom - 4.0);
	assert!(!app.log_open, "a tap elsewhere closes it");
}

/// The opponent's facedown cards are drawn as card backs at their battlefield: one back for
/// each card the view counts but does not show.
#[test]
fn opponent_facedown_cards_show_as_backs() {
	if !packs().exists() {
		return;
	}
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
	// You play a deck of Hidden cards and hide whenever you can; the board is then seen from the other
	// seat, where those cards are the opponent's.
	let (yours, theirs) = (find("rad-153-167"), find("ven-143-166"));
	for seed in 0..8 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		app.start(Some((yours, theirs)), BotKind::Tactical).unwrap();
		for _ in 0..800 {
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
				break;
			}
			let hider = crate::riftbound::session::me();
			crate::riftbound::session::set_seat(crate::riftbound::session::them());
			app.board = None;
			app.refresh();
			draw_at(&mut app, 1600, 900);
			let board = app.board.as_ref().unwrap();
			let mut found = false;
			for (index, field) in board.view.battlefields.iter().enumerate() {
				let unseen = field.facedown.count - field.facedown.cards.len();
				let backs = (0..unseen)
					.filter(|position| {
						board
							.element(Key::Hidden(hider, 10 + index as u8, *position))
							.is_some()
					})
					.count();
				assert_eq!(backs, unseen, "seed {seed}: battlefield {index}");
				found |= unseen > 0;
			}
			if found {
				let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
				std::fs::create_dir_all(&dir).unwrap();
				picture(&mut app, dir.join("facedown-theirs.png"), (1600, 900));
				crate::riftbound::session::set_seat(hider);
				return;
			}
			crate::riftbound::session::set_seat(hider);
			app.board = None;
			app.refresh();
			draw_at(&mut app, 1600, 900);
		}
	}
	panic!("no card was hidden");
}

/// No element shows the opponent's hidden cards.
#[test]
fn opponent_hand_stays_hidden() {
	let mut app = test_app(3);
	play_for_human(&mut app, 30);
	let board = app.board.as_ref().unwrap();
	let theirs = &board.view.players["P2"].hand;
	assert!(theirs.cards.is_empty());
	let backs = board
		.elements
		.iter()
		.filter(|element| matches!(element.key, Key::Hidden(..)))
		.count();
	assert_eq!(backs, theirs.count);
}

/// A move planned by drags: the unit stands as a ghost where it was dropped and nothing is
/// sent; dropped back home, the plan is gone; Confirm sends it.
#[test]
fn moves_are_planned_by_drags_then_confirmed() {
	use skia_safe::Contains;
	let mut moved = 0;
	for seed in 0..20 {
		let mut app = test_app(seed);
		for _ in 0..80 {
			let board = app.board.as_ref().unwrap();
			let Some(places) = board.reach.values().next() else {
				play_for_human(&mut app, 1);
				continue;
			};
			let to = places[0];
			let before = app.session.as_ref().unwrap().revision;
			let (from, at) = drag_for(&app, &Choice::StartMove { to }).unwrap();
			// The first unit offering that place may not be `unit`: follow what was planned.
			drag(&mut app, from, at);
			let board = app.board.as_ref().unwrap();
			assert_eq!(
				app.session.as_ref().unwrap().revision,
				before,
				"seed {seed}: sent"
			);
			assert_eq!(board.plan.len(), 1, "seed {seed}: not planned");
			let (unit, planned) = board.plan[0];
			assert_eq!(planned, to);
			let home = board.located[&unit];
			// The ghost stands in its new place's lane.
			let ghost = board.element(Key::Object(unit)).unwrap().rect;
			assert!(
				board
					.element(Key::Place(to))
					.unwrap()
					.rect
					.contains(ghost.center())
			);
			// Dropped back home: no plan.
			let ghost_point =
				visible_point(board, board.element(Key::Object(unit)).unwrap(), ghost, 0.0);
			let home_rect = board.element(Key::Place(home)).unwrap().rect;
			let home_point = skia_safe::Point::new(home_rect.left + 20.0, home_rect.bottom - 10.0);
			drag(&mut app, ghost_point, home_point);
			assert!(
				app.board.as_ref().unwrap().plan.is_empty(),
				"seed {seed}: still planned"
			);
			// Planned again, then confirmed.
			let (from, at) = drag_for(&app, &Choice::StartMove { to }).unwrap();
			drag(&mut app, from, at);
			let unit = app.board.as_ref().unwrap().plan[0].0;
			click_key(&mut app, Key::MoveGo);
			let board = app.board.as_ref().unwrap();
			assert!(board.plan.is_empty(), "seed {seed}: the plan stays");
			// A move tax paid with Power asks how to pay first: the plan was sent.
			if matches!(
				app.session.as_ref().unwrap().decision(),
				Some(arbiter_x_kernel_rift::Decision::PayPower { .. })
			) {
				moved += 1;
				break;
			}
			assert_eq!(
				board.located.get(&unit),
				Some(&to),
				"seed {seed}: the unit did not move"
			);
			moved += 1;
			break;
		}
	}
	assert!(moved >= 5, "only {moved} planned moves");
}

/// Hand cards are played by dragging them onto a drop target: every drag offered can be
/// dropped, and dropping sends the play (or opens its popup).
#[test]
fn hand_cards_play_by_drag_and_drop() {
	let mut dropped = 0;
	for seed in 0..8 {
		let mut app = test_app(seed);
		for _ in 0..40 {
			play_for_human(&mut app, 1);
			let session = app.session.as_ref().unwrap();
			if !matches!(
				session.decision(),
				Some(arbiter_x_kernel_rift::Decision::MainAction)
			) {
				continue;
			}
			let board = app.board.as_ref().unwrap();
			let hand: Vec<(Key, skia_safe::Point)> = board.view.players["P1"]
				.hand
				.cards
				.iter()
				.filter(|card| board.legal.contains(&Choice::Play { card: card.id }))
				.filter_map(|card| {
					board
						.element(Key::Object(card.id))
						.map(|element| (element.key, element.rect.center()))
				})
				.collect();
			let Some((key, from)) = hand.first().copied() else {
				continue;
			};
			app.pressed(from.x, from.y);
			app.pointer_moved(from.x, from.y - 40.0);
			let held = app
				.drag
				.as_ref()
				.expect("a playable hand card can be dragged");
			assert_eq!(held.from, key);
			let target = held.targets[0].clone();
			let to = target.rect.center();
			app.back();
			let before = app.session.as_ref().unwrap().revision;
			drag(&mut app, from, to);
			if let Some(popup) = &app.popup {
				let row = app.popup_rows(popup)[0].center();
				click(&mut app, row.x, row.y);
			}
			assert_ne!(
				app.session.as_ref().unwrap().revision,
				before,
				"seed {seed}: the drop sent nothing"
			);
			assert!(
				app.session
					.as_ref()
					.unwrap()
					.batch
					.as_ref()
					.is_none_or(|batch| batch.held.is_none()),
				"seed {seed}: the drop's last answer waits for Confirm"
			);
			dropped += 1;
			// Finish whatever the play still asks, by the bot.
			break;
		}
	}
	assert!(dropped >= 6, "only {dropped} drops tried");
}

/// A panel over a dimmed table (a pile, the pause menu, the undo timeline) keeps the pointer
/// and the keys from the table behind it: no card is lit, picked up or played, and no turn is
/// ended, through the dim. A click on the dim closes the panel and does nothing else.
#[test]
fn nothing_behind_a_dimmed_panel_answers() {
	use crate::client::{Client, Key as Pressed};
	let mut app = test_app(0);
	let mut found = None;
	for _ in 0..80 {
		play_for_human(&mut app, 1);
		let session = app.session.as_ref().unwrap();
		if !matches!(
			session.decision(),
			Some(arbiter_x_kernel_rift::Decision::MainAction)
		) {
			continue;
		}
		let board = app.board.as_ref().unwrap();
		found = board.view.players["P1"]
			.hand
			.cards
			.iter()
			.filter(|card| board.legal.contains(&Choice::Play { card: card.id }))
			.find_map(|card| board.element(Key::Object(card.id)))
			.map(|element| element.rect.center());
		if found.is_some() {
			break;
		}
	}
	let from = found.expect("a hand card to play");
	// The table alone: the card is lit and picked up.
	app.pointer_moved(from.x, from.y);
	assert!(app.hover.is_some());
	app.pressed(from.x, from.y);
	app.pointer_moved(from.x, from.y - 40.0);
	let to = app.drag.as_ref().expect("picked up").targets[0]
		.rect
		.center();
	app.back();
	type Open = fn(&mut App);
	type IsOpen = fn(&App) -> bool;
	let panels: [(&str, Open, IsOpen); 3] = [
		(
			"pile",
			|app| app.pile = Some(crate::riftbound::session::me()),
			|app| app.pile.is_some(),
		),
		("pause", |app| app.open_pause(), |app| app.pause),
		("undo", |app| app.undo_open = true, |app| app.undo_open),
	];
	for (name, open, is_open) in panels {
		// The pointer rests on the card when the panel opens.
		app.pointer_moved(from.x, from.y);
		open(&mut app);
		assert!(is_open(&app), "{name}: open");
		assert!(app.modal().is_some(), "{name}: a panel over the table");
		app.tick();
		assert_eq!(app.hover, None, "{name}: nothing stays lit behind");
		app.pointer_moved(from.x, from.y);
		assert_eq!(app.hover, None, "{name}: nothing is lit behind");
		assert!(app.detail.is_none(), "{name}: no card is zoomed behind");
		assert_eq!(app.pointer_under(), None, "{name}");
		let before = app.session.as_ref().unwrap().revision;
		// Keys and the wheel.
		for key in [Pressed::Confirm, Pressed::Letter('u'), Pressed::Letter('r')] {
			assert!(
				!Client::key(&mut app, key),
				"{name}: {key:?} is not the table's"
			);
		}
		let scroll = (app.hand_scroll, app.list.offset());
		app.wheel(from.x, from.y, -3.0);
		assert_eq!(
			(app.hand_scroll, app.list.offset()),
			scroll,
			"{name}: the wheel"
		);
		assert!(!app.list.animating(), "{name}: the wheel");
		// A press and a drag from the card to its drop.
		app.pressed(from.x, from.y);
		app.pointer_moved(from.x, from.y - 40.0);
		assert!(
			app.drag.is_none(),
			"{name}: no card is picked up through the dim"
		);
		app.pointer_moved(to.x, to.y);
		app.released(to.x, to.y);
		assert!(app.drag.is_none() && app.popup.is_none(), "{name}");
		assert_eq!(
			app.session.as_ref().unwrap().revision,
			before,
			"{name}: nothing was played through the dim"
		);
		// Whatever that click on the dim did, the panel closes by Escape at the latest.
		if is_open(&app) {
			app.escape();
		}
		assert!(!is_open(&app), "{name}: closed");
		assert_eq!(app.modal(), None, "{name}");
	}
	// The table answers again.
	app.pointer_moved(from.x, from.y);
	assert!(app.hover.is_some());
	app.pressed(from.x, from.y);
	app.pointer_moved(from.x, from.y - 40.0);
	assert!(app.drag.is_some(), "picked up again");
	app.back();
}

/// The window's surface hands SDL bytes in B, G, R, A order (its ARGB8888 texture), on every
/// platform: red and blue swapped on macOS when the surface used Skia's native order.
#[test]
fn window_pixels_are_bgra() {
	let mut surface = crate::desktop::window_surface(2, 2).unwrap();
	surface
		.canvas()
		.clear(skia_safe::Color::from_rgb(200, 10, 20));
	let pixels = surface.peek_pixels().unwrap();
	assert_eq!(&pixels.bytes().unwrap()[..4], &[20, 10, 200, 255]);
}

/// A card whose ability chooses another (Equip a unit) is dragged onto it to use it.
#[test]
fn abilities_with_a_target_by_drag() {
	let mut used = 0;
	for seed in 0..30 {
		let mut app = test_app(seed);
		for _ in 0..80 {
			play_for_human(&mut app, 1);
			let board = app.board.as_ref().unwrap();
			let Some(choice) = board
				.legal
				.iter()
				.find(|choice| {
					matches!(
						choice,
						Choice::Activate {
							target: Some(_),
							..
						}
					)
				})
				.cloned()
			else {
				continue;
			};
			let Some((from, to)) = drag_for(&app, &choice) else {
				continue;
			};
			let before = app.session.as_ref().unwrap().revision;
			drag(&mut app, from, to);
			if let Some(popup) = &app.popup {
				let position = popup
					.items
					.iter()
					.position(|item| item.choices.first() == Some(&choice))
					.unwrap();
				let row = app.popup_rows(popup)[position].center();
				click(&mut app, row.x, row.y);
			}
			assert_ne!(
				app.session.as_ref().unwrap().revision,
				before,
				"seed {seed}: {choice:?}"
			);
			used += 1;
			break;
		}
	}
	assert!(used > 0, "no ability with a target was dragged");
}

/// Equipment never covers its unit's Might badge: the top right corner of an upright unit,
/// the bottom right one of an exhausted unit (turned clockwise).
#[test]
fn equipment_leaves_the_might_visible() {
	if !packs().exists() {
		return;
	}
	let mut seen = (0, 0);
	for seed in 0..8 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let decks = (
			find_deck(&app, "sfd-205-221").unwrap(),
			find_deck(&app, "ogs-023-024").unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		for _ in 0..80 {
			play_for_human(&mut app, 1);
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			let board = app.board.as_ref().unwrap();
			let mut shot = false;
			for element in &board.elements {
				let Some(gear) = element.card_view() else {
					continue;
				};
				let Some(unit) = gear
					.attached_to
					.and_then(|id| board.element(Key::Object(id)))
				else {
					continue;
				};
				let exhausted = unit.card_view().is_some_and(|view| view.exhausted);
				let rect = unit.rect;
				let badge = if exhausted {
					skia_safe::Rect::from_ltrb(
						rect.right - rect.width() * 0.25,
						rect.bottom - rect.height() * 0.3,
						rect.right,
						rect.bottom,
					)
				} else {
					skia_safe::Rect::from_ltrb(
						rect.right - rect.width() * 0.3,
						rect.top,
						rect.right,
						rect.top + rect.height() * 0.25,
					)
				};
				assert!(
					!skia_safe::Rect::intersects2(badge, element.rect),
					"seed {seed}: an Equipment covers the Might of {:?} (exhausted {exhausted})",
					unit.key
				);
				if exhausted {
					seen.1 += 1;
					shot |= seen.1 == 1;
				} else {
					seen.0 += 1;
				}
			}
			if shot {
				let png = render_png(&mut app, 1600, 900);
				std::fs::write(shots_dir().join("equipped-exhausted.png"), png).unwrap();
			}
		}
	}
	eprintln!(
		"equipped units seen: upright {}, exhausted {}",
		seen.0, seen.1
	);
	assert!(seen.0 + seen.1 > 0, "no equipped unit in 12 games");
}

#[test]
fn right_click_shows_the_card_sheet() {
	if !packs().exists() {
		return;
	}
	let dir = shots_dir();
	let mut app = App::new(real_cards(), 3);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if art.exists()
		&& let Ok(pack) = art::ArtPack::load(&art)
	{
		app.set_art(pack);
	}
	let decks = (
		find_deck(&app, "sfd-205-221").unwrap(),
		find_deck(&app, "sfd-181-221").unwrap(),
	);
	app.start(Some(decks), BotKind::Tactical).unwrap();
	play_for_human(&mut app, 14);
	draw_at(&mut app, 1600, 900);
	// A card on the board (not in a hand).
	let board = app.board.as_ref().unwrap();
	let hand: Vec<_> = board.view.players[&crate::riftbound::session::me().to_string()]
		.hand
		.cards
		.iter()
		.map(|card| card.id)
		.collect();
	let unit = board
		.elements
		.iter()
		.find(|element| {
			matches!(element.key, Key::Object(id) if !hand.contains(&id))
				&& element.card_view().is_some()
		})
		.map(|element| element.rect.center())
		.expect("a card on the board");
	app.right_click(unit.x, unit.y);
	assert!(
		app.inspect
			.as_ref()
			.is_some_and(|sheet| sheet.live.is_some())
	);
	picture(&mut app, dir.join("sheet-unit.png"), (1600, 900));
	app.escape();
	assert!(app.inspect.is_none());
	// A touch held still opens the same sheet; lifting the finger keeps it open.
	app.pressed(unit.x, unit.y);
	app.long_press(unit.x, unit.y);
	app.released(unit.x, unit.y);
	assert!(app.inspect.is_some());
	app.escape();
	// The game times a held finger itself, on every build.
	app.touched(unit.x, unit.y);
	std::thread::sleep(crate::riftbound::app::LONG_PRESS + std::time::Duration::from_millis(30));
	assert!(app.tick());
	app.released(unit.x, unit.y);
	assert!(app.inspect.is_some());
	app.escape();
	// A finger that wanders is a drag or a scroll, not a read.
	app.touched(unit.x, unit.y);
	app.pointer_moved(unit.x + 30.0, unit.y);
	std::thread::sleep(crate::riftbound::app::LONG_PRESS + std::time::Duration::from_millis(30));
	app.tick();
	app.released(unit.x + 30.0, unit.y);
	assert!(app.inspect.is_none());
	// A battlefield, right clicked away from its units.
	let field = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Place(arbiter_x_kernel_rift::Location::Battlefield(0)))
		.unwrap()
		.rect;
	app.right_click(field.left + 12.0, field.bottom - 12.0);
	assert!(
		app.inspect
			.as_ref()
			.is_some_and(|sheet| sheet.live.is_none())
	);
	picture(&mut app, dir.join("sheet-battlefield.png"), (1600, 900));
	// A click closes it without doing anything else.
	app.pressed(10.0, 10.0);
	app.released(10.0, 10.0);
	assert!(app.inspect.is_none());
	// A card of the collection.
	app.screen = Screen::Front;
	app.front.go(Page::Collection);
	draw_at(&mut app, 1600, 900);
	let spot = (0..40)
		.flat_map(|row| (0..60).map(move |column| (column as f32 * 26.0, row as f32 * 22.0)))
		.find(|&(x, y)| {
			app.pointer_moved(x, y);
			matches!(app.front.input.hover(), Some(front::Hit::Card(_)))
		})
		.expect("a card in the collection");
	app.right_click(spot.0, spot.1);
	assert!(app.inspect.is_some());
	picture(&mut app, dir.join("sheet-collection.png"), (1600, 900));
	app.right_click(spot.0, spot.1);
	assert!(app.inspect.is_none());
}

#[test]
fn dice_choose_who_goes_first() {
	if !packs().exists() {
		return;
	}
	let (mut won, mut lost) = (false, false);
	for seed in 0..40u64 {
		let mut app = App::new(real_cards(), seed);
		app.dice_roll = true;
		app.react_time = None;
		let decks = playable_decks(&app);
		app.start(Some((decks[0], decks[1])), BotKind::Tactical)
			.unwrap();
		assert!(app.session.is_none(), "the dice come first");
		let you_won = app.kickoff.as_ref().unwrap().you_won();
		if (you_won && won) || (!you_won && lost) {
			continue;
		}
		let name = if you_won { "won" } else { "lost" };
		picture(
			&mut app,
			shots_dir().join(format!("dice-rolling-{name}.png")),
			(1600, 900),
		);
		app.kickoff
			.as_mut()
			.unwrap()
			.age(Duration::from_millis(1400));
		picture(
			&mut app,
			shots_dir().join(format!("dice-{name}.png")),
			(1600, 900),
		);
		let rects = app.kickoff_rects();
		let expected = if you_won {
			// You send the opponent first.
			click(&mut app, rects.second.center_x(), rects.second.center_y());
			arbiter_x_kernel::PlayerId(1)
		} else {
			// The tactical bot starts, by itself after a moment.
			app.kickoff
				.as_mut()
				.unwrap()
				.age(Duration::from_millis(2000));
			app.tick();
			arbiter_x_kernel::PlayerId(1)
		};
		let session = app.session.as_ref().expect("the game started");
		assert_eq!(session.game.state().turn.player, expected, "seed {seed}");
		assert_eq!(session.setup.overrides.first_player, Some(expected));
		if let Some(question) = app::question_of(session) {
			assert!(question.text.starts_with("The opponent goes first."));
		}
		won |= you_won;
		lost |= !you_won;
		if won && lost {
			return;
		}
	}
	panic!("both outcomes of the dice were not seen");
}

/// Tap to target (Settings, off by default): a tap on a card that is dragged to act picks it
/// up with the same drops lit as a drag; a tap on a drop does exactly what dropping it there
/// by a drag does (the same choices sent, popup or planned move), a tap elsewhere puts it
/// back. Checked for every drop of the cards of several states, each against a twin app that
/// drags.
#[test]
fn tap_to_target_matches_drag_and_drop() {
	// The app after `steps` of the bot playing your seat, with Tap to target on or off.
	let at = |seed: u64, steps: usize, tap: bool| {
		let mut app = test_app(seed);
		app.front.settings.tap_to_target = tap;
		play_for_human(&mut app, steps);
		app
	};
	// What a drop led to: the journal, a popup's answers, the planned moves, a held drag.
	let outcome = |app: &App| {
		let session = app.session.as_ref().unwrap();
		(
			session.game.journal().len(),
			session.game.state_hash(),
			app.popup.as_ref().map(|popup| {
				popup
					.items
					.iter()
					.map(|item| (item.label.clone(), item.choices.clone()))
					.collect::<Vec<_>>()
			}),
			format!("{:?}", app.plan),
			app.drag.is_some(),
		)
	};
	let mut compared = 0;
	// Enough random games that at least ten drops come up whatever the fuzz deck holds.
	for seed in 0..6 {
		for steps in [2usize, 6, 12, 20] {
			let probe = at(seed, steps, false);
			let Some(board) = probe.board.as_ref() else {
				continue;
			};
			// Each card dragged to act, from a point hit testing gives it, and each of its
			// drops at a point no smaller drop covers.
			let mut cases = Vec::new();
			for element in &board.elements {
				// A card with abilities opens its menu on a tap (`tests/menus.rs`).
				if element.action != Action::Drag || probe.card_menu(element.key).is_some() {
					continue;
				}
				let rect = board.shown_rect(element, probe.list.offset());
				let from = visible_point(board, element, rect, probe.list.offset());
				let Some(drag) = probe.drag_from(element.key, from) else {
					continue;
				};
				for target in &drag.targets {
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
						});
					if let Some(to) = to {
						cases.push((element.key, from, to));
					}
				}
			}
			for (key, from, to) in cases.into_iter().take(6) {
				let mut dragged = at(seed, steps, false);
				let mut tapped = at(seed, steps, true);
				assert_eq!(outcome(&dragged), outcome(&tapped), "seed {seed}: twins");
				drag(&mut dragged, from, to);
				click(&mut tapped, from.x, from.y);
				let held = tapped.drag.as_ref().expect("a tap picks the card up");
				assert!(held.tapped && held.from == key);
				let lit = |app: &App| {
					app.drag_from(key, from).map(|drag| {
						drag.targets
							.iter()
							.map(|target| (target.rect, target.what.plan, target.what.items.len()))
							.collect::<Vec<_>>()
					})
				};
				assert_eq!(
					Some(
						held.targets
							.iter()
							.map(|target| (target.rect, target.what.plan, target.what.items.len()))
							.collect::<Vec<_>>()
					),
					lit(&tapped),
					"seed {seed}: the drops a drag lights"
				);
				click(&mut tapped, to.x, to.y);
				assert_eq!(
					outcome(&dragged),
					outcome(&tapped),
					"seed {seed}, {steps} steps: a tap on a drop is that drop"
				);
				compared += 1;
			}
			// A tap elsewhere puts the card back and sends nothing.
			let mut tapped = at(seed, steps, true);
			let before = outcome(&tapped);
			if let Some(element) = tapped
				.board
				.as_ref()
				.unwrap()
				.elements
				.iter()
				.find(|element| element.action == Action::Drag)
			{
				let from = element.rect.center();
				click(&mut tapped, from.x, from.y);
				if tapped.drag.is_some() {
					click(&mut tapped, 2.0, 2.0);
					assert!(tapped.drag.is_none(), "seed {seed}: put back");
					assert_eq!(outcome(&tapped), before);
				}
			}
		}
	}
	assert!(compared >= 10, "only {compared} drops compared");
	// Off (the default), a tap on such a card only says to drag it.
	let mut app = at(0, 6, false);
	assert!(!app.front.settings.tap_to_target);
	if let Some(element) = app
		.board
		.as_ref()
		.unwrap()
		.elements
		.iter()
		.find(|element| element.action == Action::Drag)
	{
		let from = element.rect.center();
		click(&mut app, from.x, from.y);
		assert!(app.drag.is_none());
	}
}

/// When the last motion ends, the table at rest is drawn once more: the frame before it could
/// still hide a card waiting for its flight (drawn cards missing from the hand until a touch).
#[test]
fn a_frame_is_drawn_when_motion_ends() {
	let mut app = test_app(1);
	app.pause = true;
	for _ in 0..400 {
		if !app.tick() && !app.animating() {
			break;
		}
		std::thread::sleep(Duration::from_millis(20));
	}
	assert!(!app.tick() && !app.animating(), "the table rests");
	app.asked = Some(crate::platform::Instant::now());
	assert!(app.animating());
	assert!(!app.tick(), "moving: frames are drawn anyway");
	app.asked = Some(crate::platform::Instant::now() - Duration::from_secs(60));
	assert!(!app.animating());
	assert!(app.tick(), "one more frame once it stopped");
	assert!(!app.tick(), "then none");
}

/// A unit held over a battlefield where "Units can't be played here." says why in a few words
/// ("No units here"); the place is not a drop. Shot: the held unit over it.
#[test]
fn a_refusing_battlefield_says_why() {
	for seed in 0..40 {
		let mut app = App::new(Cards::Test, seed);
		app.react_time = None;
		app.start_at(["test:battlefield-38"; 3]).unwrap();
		for _ in 0..120 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, false);
			let board = app.board.as_ref().unwrap();
			let found = board.elements.iter().find_map(|element| {
				if element.action != Action::Drag {
					return None;
				}
				let rect = board.shown_rect(element, app.list.offset());
				let from = visible_point(board, element, rect, app.list.offset());
				let drag = app.drag_from(element.key, from)?;
				let (place, why) = drag.refused.first()?.clone();
				Some((from, place, why, drag))
			});
			let Some((from, place, why, held)) = found else {
				continue;
			};
			assert_eq!(why, "No units here");
			assert!(held.targets.iter().all(|target| target.rect != place));
			let to = place.center();
			assert!(held.target_at(to).is_none());
			app.pressed(from.x, from.y);
			app.pointer_moved(to.x, to.y);
			app.pointer_moved(to.x, to.y);
			picture(&mut app, shots_dir().join("refused-place.png"), (1600, 900));
			let before = app.session.as_ref().unwrap().game.journal().len();
			app.released(to.x, to.y);
			assert_eq!(app.session.as_ref().unwrap().game.journal().len(), before);
			return;
		}
	}
	panic!("no unit held over a battlefield that refuses units in 40 games");
}

/// A best of three against a bot: before each game you choose a battlefield of your three,
/// the bot brings one of its own, and neither brings again one from a decided game; from the
/// second game the loser chooses who goes first; the match ends at two games won.
#[test]
fn a_best_of_three_chooses_its_battlefields() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::session::{me, them};
	use arbiter_x_kernel::CardId;
	let mut app = App::new(real_cards(), 11);
	app.dice_roll = true;
	app.react_time = None;
	app.front.best_of = 3;
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	let mut brought: Vec<[CardId; 2]> = Vec::new();
	for game in 0..2 {
		let kickoff = app.kickoff.as_ref().expect("the battlefields come first");
		assert!(kickoff.choosing());
		assert!(kickoff.picked(them()).is_some(), "the bot has chosen");
		let fields = app.kickoff_fields();
		assert_eq!(fields.len(), 3);
		assert_eq!(fields.iter().filter(|field| !field.free).count(), game);
		picture(
			&mut app,
			shots_dir().join(format!("match-fields-{game}.png")),
			(1600, 900),
		);
		// One already brought can't be chosen again.
		if let Some(used) = fields.iter().find(|field| !field.free) {
			click(&mut app, used.rect.center_x(), used.rect.center_y());
			assert!(app.kickoff.as_ref().unwrap().choosing());
		}
		let field = fields.iter().find(|field| field.free).unwrap();
		click(&mut app, field.rect.center_x(), field.rect.center_y());
		let kickoff = app.kickoff.as_mut().unwrap();
		assert!(!kickoff.choosing());
		// Game 1: the dice. Game 2: you lost game 1, so you choose.
		assert_eq!(kickoff.settled(), game == 1);
		if game == 1 {
			assert!(kickoff.you_won());
			picture(
				&mut app,
				shots_dir().join("match-loser-chooses.png"),
				(1600, 900),
			);
		}
		let kickoff = app.kickoff.as_mut().unwrap();
		kickoff.age(Duration::from_millis(1400));
		if kickoff.you_won() {
			let rects = app.kickoff_rects();
			click(&mut app, rects.first.center_x(), rects.first.center_y());
		} else {
			app.kickoff
				.as_mut()
				.unwrap()
				.age(Duration::from_millis(2000));
			app.tick();
		}
		let session = app.session.as_mut().expect("the game started");
		let chosen = &session.setup.overrides.battlefields;
		assert_eq!(chosen.get(&me()), Some(&field.card));
		let pair = [chosen[&me()].clone(), chosen[&them()].clone()];
		let state = session.game.state();
		let on_table: Vec<CardId> = state
			.battlefields
			.iter()
			.map(|field| state.object(field.object).card.clone())
			.collect();
		assert_eq!(on_table, pair.to_vec());
		for earlier in &brought {
			assert_ne!(earlier[0], pair[0]);
			assert_ne!(earlier[1], pair[1]);
		}
		brought.push(pair);
		// You give the game up: the match goes on, or is lost at two.
		session.concede();
		app.refresh();
		let series = app.series.as_ref().unwrap();
		assert_eq!(series.wins[usize::from(them().0)], game as u8 + 1);
		assert_eq!(series.winner().is_some(), game == 1);
		picture(
			&mut app,
			shots_dir().join(format!("match-end-{game}.png")),
			(1600, 900),
		);
		let (_, buttons) = app.finish_rects();
		let again = buttons[0].1;
		click(&mut app, again.center_x(), again.center_y());
	}
	// The match was decided: Play again starts a new one, every battlefield free again.
	let series = app.series.as_ref().unwrap();
	assert_eq!(series.wins, [0, 0]);
	assert!(app.kickoff.as_ref().unwrap().choosing());
	assert!(app.kickoff_fields().iter().all(|field| field.free));
}

/// The panels before a game are drawn again only when something on them moves: they rest while
/// a battlefield or who goes first is chosen, and move while the dice roll or the bot's choice
/// counts down.
#[test]
fn the_panels_before_a_game_rest_while_they_wait() {
	if !packs().exists() {
		return;
	}
	let rests = |app: &mut App, what: &str| {
		for _ in 0..200 {
			if !app.tick() && !app.animating() {
				return;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		panic!("{what}: still drawn");
	};
	let (mut won, mut lost) = (false, false);
	for seed in 0..40u64 {
		let mut app = App::new(real_cards(), seed);
		app.dice_roll = true;
		app.react_time = None;
		app.front.best_of = 3;
		let decks = playable_decks(&app);
		app.start(Some((decks[0], decks[1])), BotKind::Tactical)
			.unwrap();
		let you_won = app.kickoff.as_ref().unwrap().you_won();
		if (you_won && won) || (!you_won && lost) {
			continue;
		}
		assert!(app.kickoff.as_ref().unwrap().choosing());
		rests(&mut app, "the battlefields");
		let fields = app.kickoff_fields();
		let field = fields.iter().find(|field| field.free).unwrap();
		click(&mut app, field.rect.center_x(), field.rect.center_y());
		assert!(!app.kickoff.as_ref().unwrap().settled());
		assert!(app.animating(), "the dice roll");
		app.tick();
		app.kickoff
			.as_mut()
			.unwrap()
			.age(Duration::from_millis(1400));
		if you_won {
			assert!(app.tick(), "one more frame, the dice settled");
			rests(&mut app, "who goes first");
			won = true;
		} else {
			assert!(app.animating(), "the bot's choice counts down");
			lost = true;
		}
		if won && lost {
			return;
		}
	}
	panic!("a roll won and one lost");
}

/// Between two games of a best of three, a deck with a sideboard swaps cards one for one
/// (rules: deck.sideboard): not before the first game; the deck of the next game changes and
/// the registered one does not; Reset goes back; a new match starts from the registered deck.
#[test]
fn a_best_of_three_sideboards_between_games() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::session::me;
	use arbiter_x_kernel::CardId;
	use skia_safe::Contains;
	let mut app = App::new(real_cards(), 11);
	app.dice_roll = true;
	app.react_time = None;
	app.front.best_of = 3;
	let decks = playable_decks(&app);
	let sided = decks
		.iter()
		.copied()
		.find(|index| match &app.cards {
			Cards::Pack(catalog) => catalog.decks[*index]
				.list
				.as_ref()
				.is_some_and(|list| list.sideboard.len() >= 2),
			Cards::Test => false,
		})
		.expect("a deck with a sideboard");
	app.start(Some((sided, decks[0])), BotKind::Tactical)
		.unwrap();
	let registered = app.kickoff.as_ref().unwrap().deck_of(me()).clone();
	// To the table: the battlefield, then who goes first.
	let to_table = |app: &mut App| {
		let kickoff = app.kickoff.as_mut().unwrap();
		assert!(!kickoff.choosing() && !kickoff.siding());
		kickoff.age(Duration::from_millis(1400));
		if kickoff.you_won() {
			let rects = app.kickoff_rects();
			click(app, rects.first.center_x(), rects.first.center_y());
		} else {
			app.kickoff
				.as_mut()
				.unwrap()
				.age(Duration::from_millis(2000));
			app.tick();
		}
		assert!(app.session.is_some(), "the game started");
	};
	let pick_field = |app: &mut App| {
		let fields = app.kickoff_fields();
		let field = fields.iter().find(|field| field.free).unwrap();
		click(app, field.rect.center_x(), field.rect.center_y());
		assert!(!app.kickoff.as_ref().unwrap().choosing());
	};
	let lose = |app: &mut App| {
		app.session.as_mut().unwrap().concede();
		app.refresh();
		let (_, buttons) = app.finish_rects();
		let again = buttons[0].1;
		click(app, again.center_x(), again.center_y());
	};
	// Game 1: no sideboarding.
	pick_field(&mut app);
	assert!(app.siding_rects().is_none());
	to_table(&mut app);
	assert_eq!(app.session.as_ref().unwrap().setup.decks[0], registered);
	lose(&mut app);
	// Game 2: the battlefield, then the sideboard.
	pick_field(&mut app);
	assert!(app.kickoff.as_ref().unwrap().siding());
	let rects = app.siding_rects().expect("the sideboard panel");
	let inside = rects
		.rows
		.iter()
		.all(|row| rects.panel.contains(row.rect) && row.rect.bottom <= rects.done.top);
	assert!(inside, "every row is on the panel, above its buttons");
	picture(
		&mut app,
		shots_dir().join("match-sideboard.png"),
		(1600, 900),
	);
	let main = rects
		.rows
		.iter()
		.find(|row| !row.side && !row.champion && row.card.is_some())
		.unwrap();
	let side = rects
		.rows
		.iter()
		.find(|row| row.side && row.card.is_some() && row.card != main.card)
		.unwrap();
	let (out, into) = (main.card.clone().unwrap(), side.card.clone().unwrap());
	// The eye opens the card; a tap elsewhere on the row picks it.
	click(&mut app, side.eye.center_x(), side.eye.center_y());
	assert_eq!(
		app.inspect.as_ref().map(|inspect| &inspect.card),
		Some(&into)
	);
	app.inspect = None;
	click(&mut app, main.rect.left + 20.0, main.rect.center_y());
	assert_eq!(
		app.kickoff.as_ref().unwrap().side_picked(),
		Some(&(false, out.clone()))
	);
	click(&mut app, side.rect.left + 20.0, side.rect.center_y());
	let count = |cards: &[CardId], card: &CardId| cards.iter().filter(|each| *each == card).count();
	let deck = app.kickoff.as_ref().unwrap().deck_of(me()).clone();
	assert_eq!(
		count(&deck.main_deck, &into),
		count(&registered.main_deck, &into) + 1
	);
	assert_eq!(
		count(&deck.sideboard, &out),
		count(&registered.sideboard, &out) + 1
	);
	assert_eq!(deck.main_deck.len(), registered.main_deck.len());
	assert!(deck.same_cards(&registered));
	picture(
		&mut app,
		shots_dir().join("match-sideboard-swapped.png"),
		(1600, 900),
	);
	picture(
		&mut app,
		shots_dir().join("match-sideboard-phone.png"),
		(420, 900),
	);
	// Reset: the registered deck again. Then the swap once more, and Done.
	let rects = app.siding_rects().unwrap();
	click(&mut app, rects.reset.center_x(), rects.reset.center_y());
	assert_eq!(*app.kickoff.as_ref().unwrap().deck_of(me()), registered);
	app.kickoff.as_mut().unwrap().side_pick(
		&match &app.cards {
			Cards::Pack(catalog) => catalog.pool().clone(),
			Cards::Test => unreachable!(),
		},
		false,
		&out,
	);
	let rects = app.siding_rects().unwrap();
	let side = rects
		.rows
		.iter()
		.find(|row| row.side && row.card.as_ref() == Some(&into))
		.unwrap();
	click(&mut app, side.rect.left + 20.0, side.rect.center_y());
	let rects = app.siding_rects().unwrap();
	click(&mut app, rects.done.center_x(), rects.done.center_y());
	assert!(!app.kickoff.as_ref().unwrap().siding());
	to_table(&mut app);
	// The game is played with the sideboarded deck; the match remembers the registered one.
	let played = app.session.as_ref().unwrap().setup.decks[0].clone();
	assert_eq!(played, deck);
	assert_eq!(
		app.series.as_ref().unwrap().registered.as_ref().unwrap()[0],
		registered
	);
	// The match is lost at two: a new one starts from the registered deck.
	lose(&mut app);
	assert_eq!(app.series.as_ref().unwrap().wins, [0, 0]);
	assert_eq!(*app.kickoff.as_ref().unwrap().deck_of(me()), registered);
}

/// A hand card that can't be played says why when it is clicked (its cost, the moment); one
/// that can be played says nothing of the kind.
#[test]
fn a_hand_card_says_why_it_cannot_be_played() {
	let mut seen = std::collections::BTreeSet::new();
	let mut said = 0;
	for seed in 0..12 {
		let mut app = test_app(seed);
		for _ in 0..60 {
			drive_human(&mut app, 1, false);
			app.refresh();
			if app.session.as_ref().unwrap().over() {
				break;
			}
			let board = app.board.as_ref().unwrap();
			let hand: Vec<_> = board.view.players[&session::me().to_string()]
				.hand
				.cards
				.iter()
				.map(|card| card.id)
				.collect();
			for id in hand {
				let key = Key::Object(id);
				let legal = app
					.board
					.as_ref()
					.unwrap()
					.legal
					.contains(&Choice::Play { card: id });
				let why = app.why_not(key);
				assert!(!(legal && why.is_some()), "a playable card has no reason");
				if let Some(why) = why {
					seen.insert(why);
				}
			}
		}
		// A click on one says it on the status line.
		let board = app.board.as_ref().unwrap();
		let refused = board.view.players[&session::me().to_string()]
			.hand
			.cards
			.iter()
			.map(|card| Key::Object(card.id))
			.find(|key| app.why_not(*key).is_some() && board.element(*key).is_some());
		if let Some(key) = refused
			&& app.popup.is_none()
			&& !app.react_shown()
			&& !app.finish_shown()
			&& !app.payment_shown()
		{
			let why = app.why_not(key).unwrap();
			let board = app.board.as_ref().unwrap();
			let element = board.element(key).unwrap().clone();
			let rect = board.shown_rect(&element, app.list.offset());
			let point = visible_point(board, &element, rect, app.list.offset());
			click(&mut app, point.x, point.y);
			if app.drag.is_none() {
				assert_eq!(
					app.session.as_ref().unwrap().status.as_deref(),
					Some(why),
					"seed {seed}"
				);
				said += 1;
			}
		}
	}
	assert!(seen.contains("You can't pay its cost"), "{seen:?}");
	assert!(said > 0, "a click said it");
	assert!(seen.len() >= 2, "more than one reason is met: {seen:?}");
}

/// A chain item says what it aims at, and its row under the pointer points at it again.
#[test]
fn a_chain_row_names_and_shows_its_targets() {
	for seed in 0..12 {
		let mut app = test_app(seed);
		app.react_time = None;
		for _ in 0..300 {
			drive_human(&mut app, 1, false);
			app.board = None;
			app.refresh();
			draw_at(&mut app, 1600, 900);
			let board = app.board.as_ref().unwrap();
			let Some(top) = board.view.chain.last() else {
				continue;
			};
			let on_table: Vec<_> = top
				.targets()
				.into_iter()
				.filter(|id| board.element(Key::Object(*id)).is_some())
				.collect();
			if on_table.is_empty() || app.popup.is_some() {
				continue;
			}
			let session = app.session.as_ref().unwrap();
			let aims = app::chain_aims(session, top, true).expect("its targets are named");
			assert!(aims.starts_with("→ "), "{aims}");
			// The top item is the first row of the chain's panel.
			let inner = board.layout.chain.with_inset((14.0, 12.0));
			app.pointer_moved(inner.center_x(), inner.top + 18.0 + 23.0);
			draw_at(&mut app, 1600, 900);
			let board = app.board.as_ref().unwrap();
			let (_, targets) = app.chain_row_aimed(board).expect("the row is pointed at");
			assert_eq!(targets.len(), on_table.len(), "seed {seed}");
			picture(
				&mut app,
				shots_dir().join("chain-row-aims.png"),
				(1600, 900),
			);
			return;
		}
	}
	panic!("no chain item with a target on the table was met");
}

/// A legend's cost on a spell ("exhaust me and three friendly units") is asked in
/// the legend's name: its card on the window, a short question, and answers that say what
/// each one does.
#[test]
fn a_legends_cost_is_asked_in_its_name() {
	use arbiter_x_kernel_rift::{Decision, PlayStep};
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 0);
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let yours = catalog
		.decks
		.iter()
		.position(|deck| deck.legend() == Some(&id_of("rad-151-167")))
		.expect("a deck of the legend");
	let theirs = playable_decks(&app)
		.into_iter()
		.find(|index| *index != yours)
		.unwrap();
	for seed in 1..40 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		app.start(Some((yours, theirs)), BotKind::Tactical).unwrap();
		for _ in 0..400 {
			play_for_human(&mut app, 1);
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			let asked = matches!(
				session.game.pending(),
				arbiter_x_kernel::Pending::Awaiting {
					decision: Decision::Play {
						step: PlayStep::Exhaust,
						..
					},
					..
				}
			);
			if !asked || !session.human_turn() {
				continue;
			}
			let question = app::question_of(session).expect("a question");
			let legend = question
				.card
				.as_ref()
				.and_then(|card| session.pool.get(card));
			assert!(
				legend.is_some_and(|card| card.id == id_of("rad-151-167")),
				"the window shows the legend"
			);
			assert!(
				question
					.text
					.starts_with("Exhaust me and 3 friendly units?"),
				"{}",
				question.text
			);
			let labels: Vec<String> = session
				.legal()
				.iter()
				.map(|choice| session.narrator().choice(choice))
				.collect();
			assert!(
				labels.iter().any(|label| label == "Pay the full cost"),
				"{labels:?}"
			);
			assert!(
				labels
					.iter()
					.any(|label| label.starts_with("Exhaust them: costs")),
				"{labels:?}"
			);
			picture(
				&mut app,
				shots_dir().join("legend-cost-ask.png"),
				(1600, 900),
			);
			return;
		}
	}
	panic!("the legend's cost was never offered");
}

/// A preview shows only what happens: every outcome foreseen for an answer (tried on games the
/// player cannot tell from this one) is what the answer does in the game itself, over the
/// drops and the candidates of many positions.
#[test]
fn a_preview_shows_only_what_happens() {
	use crate::riftbound::app::aim;
	let (mut tried, mut shown) = (0, 0);
	for seed in 0..10 {
		let mut app = test_app(seed);
		for _ in 0..40 {
			play_for_human(&mut app, 3);
			let (Some(session), Some(board)) = (app.session.as_ref(), app.board.as_ref()) else {
				break;
			};
			if !session.human_turn() {
				continue;
			}
			// What a drop sends, and what a click on a candidate sends.
			let mut answers: Vec<Vec<Choice>> = Vec::new();
			for element in &board.elements {
				match &element.action {
					Action::Drag => {
						let rect = board.shown_rect(element, app.list.offset());
						if let Some(drag) = app.drag_from(element.key, rect.center()) {
							answers.extend(
								drag.targets
									.iter()
									.filter(|target| target.what.items.len() == 1)
									.map(|target| target.what.items[0].choices.clone()),
							);
						}
					}
					Action::Choices(choices) if choices.len() == 1 => {
						answers.push(vec![board.legal[choices[0]].clone()]);
					}
					_ => {}
				}
			}
			for choices in answers {
				tried += 1;
				let foreseen = aim::foresee(session, &choices);
				if foreseen.is_empty() {
					continue;
				}
				shown += 1;
				let real = aim::happens(session, &choices)
					.unwrap_or_else(|| panic!("seed {seed}: {choices:?} foreseen, not played"));
				for outcome in &foreseen {
					assert!(
						real.contains(outcome),
						"seed {seed}: {choices:?} foreseen {outcome:?}, really {real:?}"
					);
				}
			}
		}
	}
	assert!(shown >= 20, "{shown} previews of {tried} answers");
}

/// A planned move the others rule out is refused when it is planned: whatever is planned
/// (every unit to the first place it reaches, then to its second), Confirm makes all of it.
#[test]
fn a_plan_that_stands_is_made_on_confirm() {
	let (mut made, mut refused) = (0, 0);
	for seed in 0..12 {
		let mut app = test_app(seed);
		for _ in 0..25 {
			play_for_human(&mut app, 4);
			let (Some(session), Some(board)) = (app.session.as_ref(), app.board.as_ref()) else {
				break;
			};
			if !session.human_turn()
				|| !matches!(
					session.decision(),
					Some(arbiter_x_kernel_rift::Decision::MainAction)
				) {
				continue;
			}
			let mut moves: Vec<(arbiter_x_kernel::ObjectId, arbiter_x_kernel_rift::Location)> =
				Vec::new();
			for pick in 0..2 {
				for (unit, places) in &board.reach {
					if let Some(to) = places.get(pick % places.len().max(1)) {
						moves.push((*unit, *to));
					}
				}
			}
			moves.sort_by_key(|(unit, _)| unit.0);
			for (unit, to) in moves {
				let before = app.plan.len();
				app.plan_move(unit, to);
				let reached = app
					.board
					.as_ref()
					.is_some_and(|board| board.plan.contains(&(unit, to)));
				if !reached && app.plan.len() <= before {
					refused += 1;
				}
			}
			if app.plan.is_empty() {
				continue;
			}
			let journal = app.session.as_ref().unwrap().game.journal().len();
			app.send_plan();
			let session = app.session.as_ref().unwrap();
			assert!(
				session.game.journal().len() > journal,
				"seed {seed}: the plan was sent"
			);
			assert!(
				!session
					.status
					.as_deref()
					.is_some_and(|status| status.contains("could not be made")),
				"seed {seed}: {:?}",
				session.status
			);
			made += 1;
		}
	}
	assert!(
		made >= 10 && refused >= 1,
		"{made} plans made, {refused} moves refused"
	);
}

/// A gear dropped on a unit is played, then attached to it once it stands in the base: one
/// drop for the rules' two actions.
#[test]
fn a_gear_dropped_on_a_unit_is_played_and_attached() {
	use arbiter_x_kernel_rift::Decision;
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..60 {
			play_for_human(&mut app, 2);
			let (Some(session), Some(board)) = (app.session.as_ref(), app.board.as_ref()) else {
				break;
			};
			if !session.human_turn() || !matches!(session.decision(), Some(Decision::MainAction)) {
				continue;
			}
			// A hand card with a drop that plays it and then attaches it.
			let found = board.elements.iter().find_map(|element| {
				if element.action != Action::Drag {
					return None;
				}
				let rect = board.shown_rect(element, app.list.offset());
				let from = visible_point(board, element, rect, app.list.offset());
				let held = app.drag_from(element.key, from)?;
				let target = held
					.targets
					.iter()
					.find(|target| target.what.equip.is_some())?;
				Some((
					held.card.clone(),
					from,
					target.rect.center(),
					target.what.equip?,
				))
			});
			let Some((card, from, to, unit)) = found else {
				continue;
			};
			drag(&mut app, from, to);
			for _ in 0..40 {
				let session = app.session.as_mut().unwrap();
				session.bot_delay = Duration::ZERO;
				if session.human_turn() && matches!(session.decision(), Some(Decision::Priority)) {
					session.apply(Choice::Pass);
					app.refresh();
				} else if session.human_turn() {
					break;
				} else {
					app.tick();
				}
			}
			let state = app.session.as_ref().unwrap().game.state();
			assert!(
				state
					.objects
					.iter()
					.any(|object| object.card == card && object.attached_to == Some(unit)),
				"seed {seed}: {card:?} is attached to the unit it was dropped on"
			);
			return;
		}
	}
	panic!("no gear to drop on a unit in 40 games");
}

/// The wheel over a board card scrolls its text a line a notch, as far as its last lines and
/// back to the first; a card whose text fits does not move. On the real cards, whose texts
/// are long enough.
#[test]
fn the_wheel_scrolls_a_board_cards_text() {
	let packs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs");
	if !packs.exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	app.react_time = None;
	let decks = (
		find_deck(&app, "ogn-251-298").unwrap(),
		find_deck(&app, "ogn-265-298").unwrap(),
	);
	app.start(Some(decks), BotKind::Tactical).unwrap();
	for _ in 0..80 {
		play_for_human(&mut app, 3);
		let Some(board) = app.board.as_ref() else {
			break;
		};
		let cards: Vec<(Key, skia_safe::Rect)> = board
			.elements
			.iter()
			.filter(|element| {
				matches!(element.kind, crate::riftbound::board::Kind::Card { .. })
					&& matches!(element.key, Key::Object(_))
					&& !board.hand.contains(&element.key)
			})
			.map(|element| (element.key, element.rect))
			.collect();
		for (key, rect) in cards {
			let Key::Object(card) = key else { continue };
			let at = rect.center();
			app.pointer_moved(at.x, at.y);
			if app.hover != Some(key) {
				continue;
			}
			for _ in 0..12 {
				app.wheel(at.x, at.y, -1.0);
			}
			draw_at(&mut app, 1600, 900);
			let line = app.text_scroll.line(card);
			assert!(line < 12, "it stops at its last lines ({line})");
			// Drawn again, it stays there.
			let png = render_png(&mut app, 1600, 900);
			assert_eq!(app.text_scroll.line(card), line);
			for _ in 0..12 {
				app.wheel(at.x, at.y, 1.0);
			}
			assert_eq!(app.text_scroll.line(card), 0);
			if line > 0 {
				std::fs::write(shots_dir().join("text-scrolled.png"), png).unwrap();
				eprintln!("scrolled to line {line} at {at:?}");
				return;
			}
		}
	}
	panic!("no board card with more text than fits");
}

/// The drop of an untargeted card ends where the hand starts: a card let go over the hand is
/// not played, whatever the window's shape.
#[test]
fn the_board_drop_stops_at_the_hand() {
	for (width, height) in [(1600, 900), (1280, 800), (1280, 960), (390, 844)] {
		let mut app = test_app(3);
		app.animate = false;
		drive_human(&mut app, 4, false);
		draw_at(&mut app, width, height);
		let board = app.board.as_ref().unwrap();
		assert!(!board.hand.is_empty());
		assert!(
			board.area.bottom <= board.layout.hand.top,
			"{width}x{height}: the drop runs under the hand"
		);
		for key in &board.hand {
			let card = board.element(*key).unwrap().rect;
			assert!(
				!card.intersects(board.area),
				"{width}x{height}: a hand card lies in the drop"
			);
		}
	}
}

/// A card whose cost acts on an object ("kill a friendly unit", "you may exhaust a friendly
/// unit") is dropped to be played, never on that object: the cost is asked next, by its
/// name, and nothing is killed or exhausted by the drop.
#[test]
fn a_cost_is_asked_after_the_drop() {
	use arbiter_x_kernel_rift::{Decision, PlayStep};
	let (mut asked, mut declined, mut lone) = (0, 0, 0);
	for seed in 0..200 {
		let mut app = test_app(seed);
		app.animate = false;
		for _ in 0..400 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if !(session.human_turn() && matches!(session.decision(), Some(Decision::MainAction))) {
				drive_human(&mut app, 1, false);
				continue;
			}
			app.refresh();
			let session = app.session.as_ref().unwrap();
			let board = app.board.as_ref().unwrap();
			let costly = board.hand.iter().copied().find_map(|key| {
				let Key::Object(id) = key else {
					return None;
				};
				let view = board.element(key)?.card_view()?;
				let def = session.pool.get(&view.card)?;
				(def.cost_action.is_some() && board.legal.contains(&Choice::Play { card: id }))
					.then_some((key, id))
			});
			let Some((key, card)) = costly else {
				drive_human(&mut app, 1, false);
				continue;
			};
			let Some((from, to)) = drag_for(&app, &Choice::Play { card }) else {
				drive_human(&mut app, 1, false);
				continue;
			};
			let held = app.drag_from(key, from).unwrap();
			for target in &held.targets {
				for item in &target.what.items {
					assert!(
						!item
							.choices
							.iter()
							.any(|choice| matches!(choice, Choice::Target { .. }))
							|| !matches!(
								arbiter_x_kernel_rift::PlayDraft::new(
									arbiter_x_kernel::PlayerId(0),
									card
								)
								.answers(&session.pool, session.game.state()),
								Some((PlayStep::CostAction, _))
							),
						"seed {seed}: a drop pays the cost"
					);
				}
			}
			let ready = |app: &App| {
				let state = app.session.as_ref().unwrap().game.state();
				state
					.objects
					.iter()
					.filter(|object| object.zone.is_board() && !object.exhausted)
					.count()
			};
			let before = ready(&app);
			drag(&mut app, from, to);
			let session = app.session.as_ref().unwrap();
			if let Some(Decision::Play {
				step: PlayStep::CostAction,
				..
			}) = session.decision()
			{
				assert_eq!(ready(&app), before, "seed {seed}: the drop paid the cost");
				let text = session.prompt();
				// The cost is a line of its own under its label, apart from the card's name.
				assert!(
					text.starts_with("[Cost] ") || text.starts_with("[Optional cost] "),
					"seed {seed}: {text}"
				);
				assert!(!text.contains("acts on"), "{text}");
				// The window's lines: the cost's, asked now, before any target's.
				let (_, lines) = session.play_lines();
				let cost = lines.first().expect("the cost has a line");
				assert!(cost.now && cost.label.starts_with('['), "{lines:?}");
				assert!(
					lines[1..]
						.iter()
						.all(|line| !line.now && line.chosen.is_none())
				);
				asked += 1;
				// The only unit it could kill or exhaust is asked too, never taken by itself.
				let objects = session
					.legal()
					.iter()
					.filter(|choice| matches!(choice, Choice::Target { .. }))
					.count();
				lone += usize::from(objects == 1);
				if asked == 1 {
					picture(&mut app, shots_dir().join("cost-asked.png"), (1600, 900));
				}
				app.refresh();
				let board = app.board.as_ref().unwrap();
				if let Some(skip) = board
					.legal
					.iter()
					.position(|choice| *choice == Choice::NoTarget)
				{
					let label = &board
						.elements
						.iter()
						.find_map(|element| match (&element.action, &element.kind) {
							(Action::Choices(choices), board::Kind::Button { label, .. })
								if choices == &vec![skip] =>
							{
								Some(label.clone())
							}
							_ => None,
						})
						.expect("a button declines the cost");
					assert!(label.starts_with("Don't "), "seed {seed}: {label}");
					declined += 1;
				}
			}
			break;
		}
		if asked >= 3 && declined >= 1 && lone >= 1 {
			return;
		}
	}
	panic!("{asked} costs asked, {declined} with a button to decline, {lone} with one object");
}
