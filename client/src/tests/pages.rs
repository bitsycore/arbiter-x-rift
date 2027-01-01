//! The front pages: decks, the builder, Play, Settings.

use super::*;

/// The About page says what the program is built from: the build, every library once, and
/// the card pack; its Copy button copies what the page shows.
#[test]
fn the_about_page_names_the_build_and_every_library() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 0);
	click_front(&mut app, front::Hit::Go(Page::About));
	assert_eq!(app.front.page, Page::About);
	for (w, h) in [(1600, 900), (390, 844)] {
		draw_at(&mut app, w, h);
	}
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let sections = front::about_sections(&app.painter, catalog);
	let text = arbiter_x_table::about::report(&sections);
	assert!(
		text.contains(&format!("Build: {}", arbiter_x_table::BUILD)),
		"{text}"
	);
	for (name, version) in arbiter_x_table::about::all_libraries() {
		assert_eq!(
			text.matches(&format!("  {name}: {version}\n")).count(),
			1,
			"{name} in {text}"
		);
	}
	for name in [
		"arbiter-x-table",
		"arbiter-x-kit",
		"arbiter-x-kernel",
		"arbiter-x-kernel-rift",
		"arbiter-x-table-rift",
	] {
		assert!(text.contains(&format!("  {name}: ")), "{name} in {text}");
	}
	let manifest = &catalog.pack.manifest;
	assert!(
		text.contains(&format!("  {}: {}\n", manifest.name, manifest.version)),
		"{text}"
	);
}

/// A deck list in the usual format ("Legend:", "MainDeck:", "Runes:", "Sideboard:")
/// comes into the import dialog and opens in the builder; a deck exported reads back the
/// same. Shots: the dialog and a phone's deck page.
#[test]
fn deck_lists_import_and_export() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 0);
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let list = said(
		"Legend:\n1 {unl-183-219}\n\nChampion:\n1 {unl-120-219}\n\n\
		MainDeck:\n3 {ogn-132-298}\n3 {ogn-156-298}\n3 {sfd-097-221}\n3 {unl-021-219}\n\
		3 {unl-097-219}\n3 {unl-112-219}\n3 {unl-184-219}\n2 {ogn-012-298}\n\
		2 {ogn-024-298}\n2 {ogn-136-298}\n2 {unl-002-219}\n2 {ven-083-166}\n2 {rad-081-167}\n3 {ogn-039-298}\n\
		3 {unl-114-219}\n\nBattlefields:\n1 {sfd-217-221}\n1 {ven-164-166}\n\
		1 {rad-163-167}\n\nRunes:\n7 Body Rune\n5 Fury Rune\n\nSideboard:\n\
		3 {sfd-021-221}\n2 {rad-084-167}\n",
	);
	// The dialog opens, the clipboard's list comes into its text, Import reads it.
	app.front.import_text = Some(String::new());
	app.front.import_wanted.ask();
	crate::platform::clipboard::pasted(list.clone());
	assert!(app.front.poll_import());
	let text = app.front.import_text.clone().unwrap();
	assert_eq!(text, list);
	app.front.import_list(&text, catalog);
	assert_eq!(app.front.page, Page::Builder, "{:?}", app.front.said);
	assert!(app.front.import_text.is_none(), "the dialog closes");
	let draft = app.front.draft.clone().unwrap();
	assert_eq!(draft.main.len(), 39);
	assert_eq!(draft.runes.len(), 12);
	assert_eq!(draft.battlefields.len(), 3);
	assert_eq!(draft.sideboard.len(), 5);
	assert_eq!(draft.problem(catalog.pool()), None);
	// A sideboard holds 10 cards at most, and its copies count with the main deck's.
	let mut full = draft.clone();
	let side = deckbuild::Section::Sideboard;
	let (forerunner, first_mate) = (full.sideboard[0].clone(), full.main[0].clone());
	let error = full.add(catalog.pool(), side, &forerunner).unwrap_err();
	assert!(error.contains("3 copies"), "{error}");
	let error = full.add(catalog.pool(), side, &first_mate).unwrap_err();
	assert!(error.contains("3 copies"), "{error}");
	let more: Vec<_> = catalog
		.collection
		.iter()
		.filter(|id| {
			let card = catalog.pool().get(id).unwrap();
			full.fits(catalog.pool(), side, card)
				&& full.copies_named(catalog.pool(), &card.name) == 0
		})
		.take(6)
		.cloned()
		.collect();
	for id in &more[..5] {
		full.add(catalog.pool(), side, id).unwrap();
	}
	let error = full.add(catalog.pool(), side, &more[5]).unwrap_err();
	assert!(error.contains("sideboard is full"), "{error}");
	assert!(full.remove(side, &more[0]));
	assert_eq!(full.sideboard.len(), 9);
	// Exported, it reads back as the same deck.
	let text = draft.text(catalog.pool());
	assert!(
		text.starts_with(&said("Legend:\n1 {unl-183-219}")),
		"{text}"
	);
	assert!(text.contains("MainDeck:\n") && text.contains("Runes:\n"));
	assert!(
		text.contains(&said("Sideboard:\n3 {sfd-021-221}\n")),
		"{text}"
	);
	let again = arbiter_x_kernel_rift::library::parse_deck(&text, &catalog.library).unwrap();
	// The same cards (the export sorts them by type and cost).
	let sorted = |list: arbiter_x_kernel_rift::DeckList| {
		let mut parts = [
			list.main_deck,
			list.rune_deck,
			list.battlefields,
			list.sideboard,
		];
		for part in &mut parts {
			part.sort();
		}
		(list.legend, list.champion, parts)
	};
	assert_eq!(sorted(again), sorted(draft.list().unwrap()));
	// The dialog with a list in it, on a desktop and a phone; a phone's deck page.
	app.front.still = true;
	app.front.input.hush();
	app.front.go(Page::Decks);
	app.front.import_text = Some(list.clone());
	app.front.set_focus(Some(front::Field::DeckText));
	for (w, h, name) in [
		(1600, 900, "import-dialog.png"),
		(390, 844, "import-dialog-phone.png"),
	] {
		picture(&mut app, shots_dir().join(name), (w, h));
	}
	app.front.import_text = None;
	app.front.set_focus(None);
	// The builder on its Sideboard part, wide, narrow and on a phone.
	app.front.go(Page::Builder);
	app.front.section = deckbuild::Section::Sideboard;
	for (w, h, name) in [
		(1600, 900, "builder-sideboard.png"),
		(1200, 900, "builder-sideboard-narrow.png"),
		(390, 844, "builder-sideboard-phone.png"),
	] {
		picture(&mut app, shots_dir().join(name), (w, h));
	}
	app.front.go(Page::Deck(0));
	picture(
		&mut app,
		shots_dir().join("deck-page-phone.png"),
		(390, 844),
	);
}

/// The pause menu is the kit's buttons: Return resumes, Tab goes through them, a press
/// lights the one under it and a click still acts.
#[test]
fn the_pause_menu_takes_the_keyboard_and_the_pointer() {
	use crate::client::{Client, Key};
	let mut app = test_app(3);
	app.open_pause();
	draw_at(&mut app, 1600, 900);
	assert!(Client::key(&mut app, Key::Confirm), "Return resumes");
	assert!(!app.pause);
	// Tab twice: past History, which a game just begun cannot open, to Concede.
	app.open_pause();
	draw_at(&mut app, 1600, 900);
	app.tab(false);
	app.tab(false);
	assert_eq!(
		app.panels.focus(),
		Some(&app::pause::Panel::Pause(app::PauseButton::Concede))
	);
	// A letter of the table does nothing behind the menu.
	assert!(!Client::key(&mut app, Key::Letter('t')));
	assert!(app.pause);
	// The pointer: lit under it, and the click acts.
	let (_, buttons) = app.pause_rects();
	let at = buttons[0].1.center();
	app.pointer_moved(at.x, at.y);
	assert_eq!(
		app.panels.hover(),
		Some(&app::pause::Panel::Pause(app::PauseButton::Resume))
	);
	click(&mut app, at.x, at.y);
	assert!(!app.pause);
}

/// The game's end is the kit's buttons too: Tab comes to one and Return presses it, and
/// Return alone starts nothing.
#[test]
fn the_end_panel_takes_tab_then_return() {
	use crate::client::{Client, Key};
	let mut app = test_app(3);
	app.open_pause();
	let (_, buttons) = app.pause_rects();
	let (_, concede) = buttons
		.iter()
		.find(|(button, _)| *button == app::PauseButton::Concede)
		.expect("a Concede button");
	// Conceding takes two presses: the first only asks.
	click(&mut app, concede.center_x(), concede.center_y());
	assert!(app.pause && !app.finish_shown(), "one press conceded");
	click(&mut app, concede.center_x(), concede.center_y());
	assert!(app.finish_shown());
	draw_at(&mut app, 1600, 900);
	assert!(
		!Client::key(&mut app, Key::Confirm),
		"Return alone does nothing"
	);
	assert!(app.finish_shown());
	app.tab(false);
	assert!(
		Client::key(&mut app, Key::Confirm),
		"Play again has the keyboard"
	);
	assert!(!app.finish_shown(), "a new game began");
	app.tick();
	assert!(app.panels.focus().is_none(), "nothing keeps the keyboard");
}

/// A press that slides to another button, or that began off the panel, clicks nothing.
#[test]
fn a_panel_clicks_only_where_the_press_began() {
	let mut app = test_app(3);
	app.open_pause();
	frame(&app);
	let (sheet, buttons) = app.pause_rects();
	let panel = sheet.panel;
	let center = |wanted: app::PauseButton| {
		buttons
			.iter()
			.find(|(button, _)| *button == wanted)
			.map(|(_, rect)| rect.center())
			.expect("the button")
	};
	let (resume, concede) = (
		center(app::PauseButton::Resume),
		center(app::PauseButton::Concede),
	);
	app.pressed(resume.x, resume.y);
	app.released(concede.x, concede.y);
	assert!(app.pause && !app.finish_shown(), "a slide conceded");
	app.pressed(panel.left - 20.0, panel.top);
	app.released(concede.x, concede.y);
	assert!(app.pause && !app.finish_shown(), "a press outside conceded");
	app.pressed(panel.left - 20.0, panel.top);
	app.released(panel.left - 30.0, panel.top);
	assert!(!app.pause, "a click outside closes the menu");
}

/// Settings opened from the pause menu go back to the game (button or Esc), not the hub.
#[test]
fn settings_from_a_game_go_back_to_it() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.start(Some((0, 1)), BotKind::Tactical).unwrap();
	for escape in [false, true] {
		app.open_pause();
		let (_, buttons) = app.pause_rects();
		let (_, rect) = buttons
			.iter()
			.find(|(button, _)| *button == app::PauseButton::Settings)
			.expect("a Settings button");
		click(&mut app, rect.center_x(), rect.center_y());
		assert!(matches!(app.screen, Screen::Front));
		assert_eq!(app.front.page, Page::Settings);
		if escape {
			app.escape();
			assert!(
				matches!(app.screen, Screen::Game),
				"back went to {:?}",
				app.front.page
			);
		} else {
			// The page's back button asks the same and resumes.
			assert!(app.front.leave_to_game());
			app.escape();
			assert!(matches!(app.screen, Screen::Front), "asked once only");
			app.open_pause();
			app.screen = Screen::Game;
		}
	}
	// Settings opened from the hub still go back to the hub.
	app.open_menu();
	app.front.go(Page::Settings);
	app.escape();
	assert!(matches!(app.screen, Screen::Front));
	assert_eq!(app.front.page, Page::Hub);
}

/// A champion with two legends shows the legend's subtitle on its decks; one
/// with a single legend shows the champion only.
#[test]
fn deck_labels_name_the_legend_when_needed() {
	let Cards::Pack(catalog) = real_cards() else {
		panic!("the packs");
	};
	let labels: Vec<&str> = catalog
		.decks
		.iter()
		.map(|deck| deck.label.as_str())
		.collect();
	let yi: Vec<&&str> = labels
		.iter()
		.filter(|label| label.starts_with(&champion("ogs-019-024")))
		.collect();
	assert!(!yi.is_empty(), "{labels:?}");
	assert!(
		yi.iter()
			.all(|label| label.starts_with(&(champion("ogs-019-024") + ", "))),
		"{yi:?}"
	);
	assert!(
		labels
			.iter()
			.any(|label| label.starts_with(&(champion("ogs-017-024") + " · "))),
		"{labels:?}"
	);
}

/// The opponent's deck is picked from a grid: Choose opens it, a deck box picks and goes
/// back to Play; Back keeps the choice, Random clears it.
#[test]
fn the_opponent_is_picked_from_a_grid() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	click_front(&mut app, front::Hit::Go(Page::Play));
	click_front(&mut app, front::Hit::PickOpponent(true));
	assert!(app.front.picking_theirs);
	let annie = find_deck(&app, "ogs-017-024").unwrap();
	click_front(&mut app, front::Hit::TheirDeck(Some(annie)));
	assert_eq!(app.front.theirs, Some(annie));
	assert!(!app.front.picking_theirs);
	assert_eq!(app.front.page, Page::Play);
	click_front(&mut app, front::Hit::PickOpponent(true));
	assert!(app.front.back());
	assert_eq!(
		(app.front.page, app.front.theirs),
		(Page::Play, Some(annie))
	);
	click_front(&mut app, front::Hit::PickOpponent(true));
	click_front(&mut app, front::Hit::TheirDeck(None));
	assert_eq!(app.front.theirs, None);
}

/// The hub leads to Play, a deck box picks your deck, and Play starts a game; the menu
/// button goes back to the hub, which resumes it.
#[test]
fn front_clicks_start_and_resume_a_game() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	assert!(matches!(app.screen, Screen::Front));
	click_front(&mut app, front::Hit::Go(Page::Play));
	assert_eq!(app.front.page, Page::Play);
	let yours = find_deck(&app, "ogn-251-298").unwrap();
	click_front(&mut app, front::Hit::PickYours(true));
	assert!(app.front.picking_yours);
	app.front.deck_filter = front::DeckFilter::Level(1);
	draw_at(&mut app, 1600, 900);
	while app
		.front
		.input
		.rect_of(&front::Hit::YourDeck(yours))
		.is_none()
	{
		// The wheel over the grid, until the box is in view.
		let center = app.front.grid().viewport().center();
		let before = app.front.grid().offset();
		app.front.wheel(center, -2.0);
		std::thread::sleep(std::time::Duration::from_millis(500));
		draw_at(&mut app, 1600, 900);
		assert!(
			app.front.grid().offset() > before,
			"the deck box is not shown"
		);
	}
	click_front(&mut app, front::Hit::YourDeck(yours));
	assert_eq!(app.front.yours, Some(yours));
	assert!(!app.front.picking_yours, "a deck picked closes the picker");
	click_front(&mut app, front::Hit::Start);
	assert!(matches!(app.screen, Screen::Game));
	let session = app.session.as_ref().unwrap();
	assert!(session.deck_names[0].starts_with(&champion("ogn-251-298")));
	// Menu opens the pause panel over the table; its Main menu goes to the hub, then Resume.
	draw_at(&mut app, 1600, 900);
	let menu = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Menu)
		.unwrap()
		.rect
		.center();
	click(&mut app, menu.x, menu.y);
	assert!(app.pause && matches!(app.screen, Screen::Game));
	picture(&mut app, shots_dir().join("pause-menu.png"), (1600, 900));
	let (_, buttons) = app.pause_rects();
	let main_menu = buttons
		.iter()
		.find(|(button, _)| *button == app::PauseButton::MainMenu)
		.unwrap()
		.1
		.center();
	click(&mut app, main_menu.x, main_menu.y);
	assert!(matches!(app.screen, Screen::Front));
	assert!(app.front.resumable);
	click_front(&mut app, front::Hit::Resume);
	assert!(matches!(app.screen, Screen::Game));
}

/// A deck is never saved over another deck's file: two decks of one name would be one. Its
/// own file is written again freely, and a card that says any number is not held to three.
#[test]
fn a_deck_is_not_saved_over_another() {
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 5);
	let Cards::Pack(catalog) = &app.cards else {
		unreachable!()
	};
	let pool = catalog.pool();
	let jinx = find_deck(&app, "ogn-251-298").unwrap();
	let list = catalog.decks[jinx].list.clone().unwrap();
	let dir = std::env::temp_dir().join(format!("axtable-decks-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	let mut first = deckbuild::Draft::from_list("New deck", &list, None);
	let path = first.save(pool, &dir).unwrap();
	let second = deckbuild::Draft::from_list("New deck", &list, None);
	assert!(second.save(pool, &dir).is_err());
	first.path = Some(path.clone());
	assert_eq!(first.save(pool, &dir).unwrap(), path);
	// Renamed to a free name, it moves.
	first.name = "Another".into();
	let moved = first.save(pool, &dir).unwrap();
	assert_ne!(moved, path);
	assert!(!path.exists());
	let _ = std::fs::remove_dir_all(&dir);
	// Any number of copies.
	if let Some(card) = pool.iter().find(|card| {
		card.has_keyword(arbiter_x_kernel_rift::cards::Keyword::AnyNumber)
			&& card.card_type == arbiter_x_kernel_rift::cards::CardType::Unit
	}) {
		let mut many = deckbuild::Draft::from_list("Many", &list, None);
		many.main = vec![card.id.clone(); 5];
		assert!(!many.full_of(pool, card));
	}
}

/// A deck with a card that asks for them gets a part for its extra legends (rules:
/// deck.extra-legends): three legends of other names, written to the deck file and read back,
/// gone with the card that asked.
#[test]
fn builder_chooses_extra_legends() {
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 5);
	let Cards::Pack(catalog) = &app.cards else {
		unreachable!()
	};
	let pool = catalog.pool();
	let jinx = find_deck(&app, "ogn-251-298").unwrap();
	let list = catalog.decks[jinx].list.clone().unwrap();
	let mut draft = deckbuild::Draft::from_list("A copy", &list, None);
	let extras = deckbuild::Section::ExtraLegends;
	assert!(!draft.sections(pool).contains(&extras));
	let legends: Vec<_> = pool
		.iter()
		.filter(|card| draft.fits(pool, extras, card))
		.fold(
			Vec::new(),
			|mut kept: Vec<&arbiter_x_kernel_rift::cards::CardDef>, card| {
				if kept.iter().all(|other| other.name != card.name) {
					kept.push(card);
				}
				kept
			},
		);
	assert!(
		draft.add(pool, extras, &legends[0].id).is_err(),
		"no card asks"
	);
	let asker = pool
		.iter()
		.find(|card| card.has_keyword(arbiter_x_kernel_rift::cards::Keyword::ExtraLegends))
		.expect("a card that asks for extra legends");
	let last = draft.main.last().cloned().unwrap();
	draft.remove(deckbuild::Section::Main, &last);
	draft
		.add(pool, deckbuild::Section::Main, &asker.id)
		.unwrap();
	assert!(draft.sections(pool).contains(&extras));
	for legend in &legends[..3] {
		draft.add(pool, extras, &legend.id).unwrap();
	}
	assert!(draft.add(pool, extras, &legends[0].id).is_err(), "twice");
	assert!(draft.add(pool, extras, &legends[3].id).is_err(), "a fourth");
	assert_eq!(draft.problem(pool), None);
	let read =
		arbiter_x_kernel_rift::library::parse_deck(&draft.text(pool), &catalog.library).unwrap();
	assert_eq!(read.extra_legends.len(), 3);
	let asker = asker.id.clone();
	let shown = draft.clone();
	assert!(draft.remove_from(pool, deckbuild::Section::Main, &asker));
	assert!(draft.extra_legends.is_empty());
	// The part is drawn, wide and narrow.
	let mut app = app;
	app.front.draft = Some(shown);
	app.front.go(Page::Builder);
	app.front.section = extras;
	for (width, height) in [(1600, 900), (390, 844)] {
		let png = render_png(&mut app, width, height);
		if let Ok(dir) = std::env::var("AX_TEST_SHOTS") {
			std::fs::write(format!("{dir}/builder-extras-{width}.png"), png).unwrap();
		}
		assert!(
			app.front
				.input
				.rect_of(&front::Hit::Section(extras))
				.is_some()
		);
	}
}

/// Leaving the builder with a deck that changed asks first; one that did not change leaves
/// at once. A right click that misses a card stays in the builder.
#[test]
fn the_builder_asks_before_dropping_a_changed_deck() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	click_front(&mut app, front::Hit::Go(Page::Decks));
	click_front(&mut app, front::Hit::NewDeck);
	assert!(!app.front.unsaved());
	app.right_click(2.0, 2.0);
	assert_eq!(app.front.page, Page::Builder, "a missed right click left");
	assert!(app.front.back());
	assert_eq!(app.front.page, Page::Decks, "nothing to lose: no question");
	click_front(&mut app, front::Hit::NewDeck);
	app.front.draft.as_mut().unwrap().name.push_str(" two");
	assert!(app.front.unsaved());
	assert!(app.front.back());
	assert_eq!(app.front.ask, Some(front::Ask::DropDeck));
	assert_eq!(app.front.page, Page::Builder);
	for (w, h, name) in [(1600, 900, "ask.png"), (390, 844, "ask-phone.png")] {
		picture(&mut app, shots_dir().join(name), (w, h));
	}
	click_front(&mut app, front::Hit::AskNo);
	assert!(app.front.ask.is_none() && app.front.draft.is_some());
	assert!(app.front.back());
	click_front(&mut app, front::Hit::AskYes);
	assert_eq!(app.front.page, Page::Decks);
	assert!(app.front.draft.is_none());
}

/// The builder: a legend, then a champion, then main deck cards, by clicks on the binder.
#[test]
fn builder_adds_cards_by_clicks() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	click_front(&mut app, front::Hit::Go(Page::Decks));
	click_front(&mut app, front::Hit::NewDeck);
	assert_eq!(app.front.page, Page::Builder);
	let first_card = |app: &mut App| {
		draw_at(app, 1600, 900);
		let Cards::Pack(catalog) = &app.cards else {
			unreachable!()
		};
		catalog
			.collection
			.iter()
			.find(|id| {
				app.front
					.input
					.rect_of(&front::Hit::Card((*id).clone()))
					.is_some()
			})
			.cloned()
			.expect("a card on the page")
	};
	let legend = first_card(&mut app);
	click_front(&mut app, front::Hit::Card(legend.clone()));
	let draft = app.front.draft.as_ref().unwrap();
	assert_eq!(draft.legend.as_ref(), Some(&legend));
	assert_eq!(
		draft.runes.len(),
		12,
		"runes filled from the legend's domains"
	);
	assert_eq!(app.front.section, deckbuild::Section::Champion);
	let champion = first_card(&mut app);
	click_front(&mut app, front::Hit::Card(champion));
	assert!(app.front.draft.as_ref().unwrap().champion.is_some());
	assert_eq!(app.front.section, deckbuild::Section::Main);
	let card = first_card(&mut app);
	for _ in 0..4 {
		click_front(&mut app, front::Hit::Card(card.clone()));
	}
	assert_eq!(
		app.front.draft.as_ref().unwrap().main.len(),
		3,
		"three copies at most"
	);
	picture(
		&mut app,
		shots_dir().join("front-builder-filled.png"),
		(1600, 900),
	);
}

/// The Packs tab turns a deck pack off and on again (its lists leave the catalog and come
/// back, no pack read again); the last card pack goes too, and every deck with it.
#[test]
fn deck_and_card_packs_turn_off_in_the_settings() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::settings::Change;
	let mut app = App::new(real_cards(), 1);
	app.front.settings = crate::riftbound::settings::Settings::default();
	let decks = |app: &App| match &app.cards {
		Cards::Pack(catalog) => catalog
			.pack
			.decks
			.iter()
			.filter(|deck| deck.pack == "riftbound-meta")
			.count(),
		Cards::Test => 0,
	};
	let all = decks(&app);
	assert!(all > 0);
	app.front
		.settings
		.apply(&Change::Pack("riftbound-meta.decks".into(), false));
	app.apply_settings();
	assert_eq!(decks(&app), 0);
	assert!(
		app.front
			.settings
			.text()
			.contains("packs_off = riftbound-meta.decks")
	);
	app.front
		.settings
		.apply(&Change::Pack("riftbound-meta.decks".into(), true));
	app.apply_settings();
	assert_eq!(decks(&app), all);
	app.front
		.settings
		.apply(&Change::Pack("riftbound.cards".into(), false));
	app.apply_settings();
	assert_eq!(app.front.settings.packs_off, ["riftbound.cards"]);
	assert_eq!(decks(&app), 0, "no card pack, no deck");
	app.front
		.settings
		.apply(&Change::Pack("riftbound.cards".into(), true));
	app.apply_settings();
	assert_eq!(decks(&app), all);
}

/// The Packs tab turns an art pack off: its card comes from the pack before it again, and
/// the choice is kept in the settings.
#[test]
fn art_packs_turn_off_in_the_settings() {
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-switch-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	for (id, artist) in [("first", "First"), ("second", "Second")] {
		let pack = dir.join(format!("{id}.arts"));
		std::fs::create_dir_all(&pack).unwrap();
		std::fs::write(
			pack.join("manifest.json"),
			art::built(&format!(
				"format: 3\nkind: arts\nid: {id}\nname: {id}\nversion: 1\nruleset: riftbound\n"
			)),
		)
		.unwrap();
		std::fs::write(
			pack.join("index.json"),
			art::built(&format!(
				"cards:\n  ogn-001-298: {{file: art/a.jpg, artist: \"{artist}\"}}\n"
			)),
		)
		.unwrap();
	}
	let mut app = App::new(real_cards(), 1);
	app.front.settings = crate::riftbound::settings::Settings::default();
	app.set_art(art::ArtPack::load(&dir).unwrap());
	let card = arbiter_x_kernel::CardId("rb:ogn-001-298".into());
	let artist = |app: &App| {
		app.painter
			.art
			.as_ref()
			.unwrap()
			.artist(&card)
			.map(str::to_string)
	};
	assert_eq!(artist(&app).as_deref(), Some("Second"));
	app.front
		.settings
		.apply(&crate::riftbound::settings::Change::Art(
			"second".into(),
			false,
		));
	app.apply_settings();
	assert_eq!(artist(&app).as_deref(), Some("First"));
	assert!(app.front.settings.text().contains("art_off = second"));
	app.front
		.settings
		.apply(&crate::riftbound::settings::Change::Art(
			"second".into(),
			true,
		));
	app.apply_settings();
	assert_eq!(artist(&app).as_deref(), Some("Second"));
	let _ = std::fs::remove_dir_all(&dir);
}

/// The hub decodes the cards it shows and no deck's legend: the Decks page asks for those of
/// the boxes in view.
#[test]
fn the_hub_leaves_the_decks_legends_alone() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let shown: Vec<_> = front::hub_fan(catalog)
		.into_iter()
		.chain(front::hub_tiles(catalog))
		.map(|card| card.id.clone())
		.collect();
	let key = |card: &arbiter_x_kernel::CardId| card.0.trim_start_matches("rb:").to_string();
	let mut legends: Vec<String> = catalog
		.decks
		.iter()
		.filter_map(|deck| deck.legend())
		.filter(|legend| !shown.contains(legend))
		.map(key)
		.collect();
	legends.sort();
	legends.dedup();
	assert!(legends.len() > 3, "{legends:?}");
	// A pack that names every picture: what is looked for is known, its file there or not.
	let dir = std::env::temp_dir().join(format!("axtable-legends-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let pack = dir.join("a.arts");
	std::fs::create_dir_all(&pack).unwrap();
	std::fs::write(
		pack.join("manifest.json"),
		art::built("format: 3\nkind: arts\nid: a\nname: a\nversion: 1\nruleset: riftbound\n"),
	)
	.unwrap();
	let mut index = String::from("cards:\n");
	for card in legends.iter().cloned().chain(shown.iter().map(key)) {
		if !index.contains(&format!("  {card}: ")) {
			index.push_str(&format!("  {card}: {{file: art/{card}.jpg}}\n"));
		}
	}
	std::fs::write(pack.join("index.json"), art::built(&index)).unwrap();
	app.set_art(art::ArtPack::load(&dir).unwrap());
	let known = |app: &App, key: &str| app.painter.art.as_ref().unwrap().pictures.known(key);
	let waits = |app: &mut App, done: &dyn Fn(&App) -> bool| {
		for _ in 0..100 {
			app.tick();
			draw_at(app, 1600, 900);
			if done(app) {
				return true;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		false
	};
	assert_eq!(app.front.page, Page::Hub);
	let fan = key(&shown[0]);
	assert!(waits(&mut app, &|app| known(app, &fan)), "the hub's cards");
	waits(&mut app, &|app| legends.iter().any(|card| known(app, card)));
	let decoded: Vec<_> = legends.iter().filter(|card| known(&app, card)).collect();
	assert!(decoded.is_empty(), "{decoded:?}");
	app.front.go(Page::Decks);
	assert!(
		waits(&mut app, &|app| legends.iter().any(|card| known(app, card))),
		"the boxes in view"
	);
	let _ = std::fs::remove_dir_all(&dir);
}

/// The deck grid's zoom slider: a press on its track and a drag to its right end make the
/// boxes their largest (fewer columns), kept in the settings file; the cards' slider is
/// drawn under the collection.
#[test]
fn zoom_sliders_size_the_grids() {
	if !packs().exists() {
		return;
	}
	// Its own folder: the settings it saves must not reach the other tests.
	let scratch = std::env::temp_dir().join("axtable-zoom-test");
	let _ = std::fs::remove_dir_all(&scratch);
	let cards = cards_for(scratch.clone());
	let mut app = App::new(cards, 2);
	app.front.go(Page::Decks);
	draw_at(&mut app, 1600, 900);
	let columns = |app: &App| {
		let Cards::Pack(catalog) = &app.cards else {
			unreachable!()
		};
		let deck = app.front.shown_decks(catalog, false)[0];
		let first = app.front.input.rect_of(&front::Hit::DeckBox(deck)).unwrap();
		(app.front.grid().viewport().width() / first.width()).floor()
	};
	let before = columns(&app);
	let slider = app
		.front
		.input
		.rect_of(&front::Hit::Zoom(front::Zoom::Decks))
		.expect("the deck zoom slider is drawn");
	let at = slider.center();
	app.pressed(at.x, at.y);
	app.pointer_moved(slider.right + 40.0, at.y);
	app.released(slider.right + 40.0, at.y);
	assert_eq!(app.front.settings.deck_zoom, settings::ZOOM_MAX);
	draw_at(&mut app, 1600, 900);
	assert!(
		columns(&app) < before,
		"{} columns, then {}",
		before,
		columns(&app)
	);
	let saved = settings::Settings::load(&scratch);
	assert_eq!(saved.deck_zoom, settings::ZOOM_MAX);
	app.front.go(Page::Collection);
	draw_at(&mut app, 1600, 900);
	assert!(
		app.front
			.input
			.rect_of(&front::Hit::Zoom(front::Zoom::Cards))
			.is_some()
	);
	let _ = std::fs::remove_dir_all(&scratch);
}

/// The deck picker's grid scrolls in design units: a drag moves it by as much and picks
/// no deck, a click then lands on the deck drawn under the pointer, the wheel eases on.
#[test]
fn the_deck_grid_scrolls_by_drag_and_wheel() {
	if !packs().exists() {
		return;
	}
	let dir = shots_dir();
	let mut app = App::new(real_cards(), 2);
	app.front.go(Page::Play);
	app.front.picking_yours = true;
	draw_at(&mut app, 1600, 900);
	let view = app.front.grid().viewport();
	assert!(app.front.grid().scrolls(), "more decks than fit");
	let from = skia_safe::Point::new(view.left + 100.0, view.bottom - 40.0);
	app.pressed(from.x, from.y);
	app.pointer_moved(from.x, from.y - 60.0);
	app.pointer_moved(from.x, from.y - 150.0);
	app.released(from.x, from.y - 150.0);
	assert!(app.front.yours.is_none(), "a drag is not a click");
	let offset = app.front.grid().offset();
	assert!((offset - 150.0).abs() < 40.0, "offset {offset}");
	picture(
		&mut app,
		dir.join("front-play-scrolled-1600x900.png"),
		(1600, 900),
	);
	// A click on the first deck box seen at the top lands on the deck drawn there (found by
	// its hit area, as the scroll may leave a row gap under a fixed point).
	let at = (0..40)
		.map(|step| skia_safe::Point::new(view.left + 100.0, view.top + 20.0 + step as f32 * 8.0))
		.find(|point| matches!(app.front.input.at(*point), Some(front::Hit::YourDeck(_))))
		.expect("a deck box under the top of the grid");
	app.pointer_moved(at.x, at.y);
	app.pressed(at.x, at.y);
	app.released(at.x, at.y);
	assert!(app.front.yours.is_some());
	assert!(!app.front.picking_yours, "a pick goes back to the settings");
	app.front.picking_yours = true;
	draw_at(&mut app, 1600, 900);
	app.front.wheel(
		skia_safe::Point::new(view.left + 100.0, view.top + 100.0),
		-3.0,
	);
	std::thread::sleep(std::time::Duration::from_millis(600));
	assert!(app.front.grid().offset() > offset + 100.0);
}

/// The deck filters: a level (1 the starters), the legend's domains, a legend's name.
#[test]
fn decks_filter_by_level_domain_and_legend() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 2);
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let all = app.front.shown_decks(catalog, false).len();
	app.front.deck_filter = front::DeckFilter::Level(1);
	assert_eq!(app.front.shown_decks(catalog, false).len(), 15);
	app.front.deck_filter = front::DeckFilter::Level(4);
	let champions = app.front.shown_decks(catalog, false).len();
	assert!(champions > 0 && champions < all);
	app.front.deck_filter = front::DeckFilter::All;
	app.front.deck_domains = vec![arbiter_x_kernel_rift::cards::Domain::Fury];
	let fury = app.front.shown_decks(catalog, false);
	assert!(!fury.is_empty() && fury.len() < all);
	for index in &fury {
		let legend = catalog.decks[*index]
			.legend()
			.and_then(|id| catalog.pool().get(id));
		assert!(
			legend
				.unwrap()
				.domains
				.contains(&arbiter_x_kernel_rift::cards::Domain::Fury)
		);
	}
	app.front.deck_domains.clear();
	let name = said("{ogn-251-298}");
	let title = name.split_once(", ").unwrap().1;
	app.front.deck_search = title.to_lowercase();
	let found = app.front.shown_decks(catalog, false);
	assert!(!found.is_empty());
	for index in &found {
		let legend = catalog.decks[*index]
			.legend()
			.and_then(|id| catalog.pool().get(id));
		assert!(legend.unwrap().name.contains(title));
	}
	app.front.deck_search.clear();
}

/// The Packs tab with an installed pack (removable, unlike the others), as PNG in
/// `target/gui-shots`.
#[test]
fn installed_pack_shows_in_the_list() {
	if !packs().exists() {
		return;
	}
	let user = std::env::temp_dir().join(format!("axtable-installed-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&user);
	let test_pack =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/packs/arbiter-x-test.cards");
	arbiter_x_table::packs::install(&user, &test_pack).unwrap();
	let mut app = App::new(cards_for(user.clone()), 5);
	app.front.still = true;
	let Cards::Pack(catalog) = &app.cards else {
		panic!("the packs");
	};
	let installed: Vec<_> = catalog
		.shelf
		.iter()
		.flat_map(|shelf| shelf.packs.iter())
		.filter_map(|pack| arbiter_x_table::packs::installed_item(&catalog.user_dir, &pack.label))
		.collect();
	assert_eq!(
		installed,
		[arbiter_x_table::packs::game_packs(&user, "riftbound").join("arbiter-x-test.cards")]
	);
	app.front.go(Page::Settings);
	app.front.settings_tab = front::SettingsTab::Packs;
	let png = render_png(&mut app, 1600, 900);
	std::fs::write(
		shots_dir().join("front-settings-packs-installed-1600x900.png"),
		png,
	)
	.unwrap();
	// "?" opens the help; a click anywhere closes it.
	click_front(&mut app, front::Hit::Help(front::Help::Packs));
	assert_eq!(app.front.help, Some(front::Help::Packs));
	for (w, h) in [(1600, 900), (390, 844)] {
		picture(
			&mut app,
			shots_dir().join(format!("front-settings-packs-help-{w}x{h}.png")),
			(w, h),
		);
	}
	click(&mut app, 20.0, 880.0);
	assert_eq!(app.front.help, None);
	let _ = std::fs::remove_dir_all(&user);
}

/// The base pack alone is enough, with no deck in it: every page opens, and Play leads to the
/// packs and the builder.
#[test]
fn a_base_pack_without_a_deck_still_opens() {
	let user = std::env::temp_dir().join(format!("axtable-no-deck-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&user);
	let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/packs/arbiter-x-test.cards");
	let mut app = App::new(load_cards(&base, user.clone(), false).unwrap(), 5);
	app.front.still = true;
	let Cards::Pack(catalog) = &app.cards else {
		panic!("the packs");
	};
	assert!(catalog.decks.is_empty() && !catalog.pool().is_empty());
	for page in [Page::Hub, Page::Play, Page::Decks, Page::Settings] {
		app.front.go(page);
		draw_at(&mut app, 1600, 900);
	}
	app.front.go(Page::Play);
	app.front.picking_yours = true;
	draw_at(&mut app, 1600, 900);
	let packs = front::Hit::SettingsTab(front::SettingsTab::Packs);
	assert!(
		app.front.input.rect_of(&packs).is_some(),
		"a way to the packs"
	);
	let _ = std::fs::remove_dir_all(&user);
}

/// The deck packs' ban list reaches the menus: a banned card and a deck that holds one are
/// marked, and the deck stays playable.
#[test]
fn banned_cards_and_their_decks_are_marked() {
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 5);
	let Cards::Pack(catalog) = &app.cards else {
		panic!("the packs");
	};
	let banned: Vec<_> = catalog
		.pool()
		.iter()
		.filter(|card| catalog.banned(&card.id))
		.collect();
	assert!(banned.iter().any(|card| *card.id.0 == *"rb:ogn-168-298"));
	assert!(banned.iter().all(|card| app.painter.banned(&card.id)));
	let marked: Vec<_> = catalog.decks.iter().filter(|deck| deck.banned).collect();
	assert!(!marked.is_empty(), "a starter holds a banned card");
	assert!(
		marked
			.iter()
			.all(|deck| deck.origin == deckbuild::Origin::Starter)
	);
	assert!(marked.iter().all(|deck| deck.playable()));
}

/// The ban list on (the Play page's switch): a deck with a banned card starts no game, and a
/// deck taken at random for the bot holds none.
#[test]
fn the_ban_list_keeps_banned_decks_out_of_a_game() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	click_front(&mut app, front::Hit::Go(Page::Play));
	let jinx = find_deck(&app, "ogn-251-298").unwrap();
	let annie = find_deck(&app, "ogs-017-024").unwrap();
	// Off: any deck plays. Chosen before the switch, the deck is refused at Start.
	app.front.yours = Some(jinx);
	click_front(&mut app, front::Hit::BanList(true));
	assert!(app.front.ban_list && app.front.settings.ban_list);
	click_front(&mut app, front::Hit::Start);
	assert!(
		matches!(app.screen, Screen::Front),
		"no game with a banned card"
	);
	assert!(
		app.front
			.said
			.as_deref()
			.is_some_and(|said| said.contains("banned"))
	);
	// The bot's deck too.
	app.front.yours = Some(annie);
	app.front.theirs = Some(jinx);
	click_front(&mut app, front::Hit::Start);
	assert!(matches!(app.screen, Screen::Front));
	// At random: never one with a banned card.
	app.front.theirs = None;
	let Cards::Pack(catalog) = &mut app.cards else {
		panic!("the packs");
	};
	for _ in 0..200 {
		let front::FrontAction::Start { theirs, .. } = app.front.click(front::Hit::Start, catalog)
		else {
			panic!("the game starts");
		};
		assert!(!catalog.decks[theirs].banned);
	}
}

/// Every card pack can be turned off: no card, no deck, every page still draws.
#[test]
fn every_card_pack_off_leaves_no_deck() {
	if !packs().exists() {
		return;
	}
	let user = std::env::temp_dir().join(format!("axtable-no-cards-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&user);
	let mut app = App::new(cards_for(user.clone()), 5);
	app.front.still = true;
	app.front.settings.packs_off = vec!["riftbound.cards".into()];
	app.apply_settings();
	let Cards::Pack(catalog) = &app.cards else {
		panic!("the packs");
	};
	assert!(catalog.pool().is_empty(), "no card left");
	assert!(catalog.decks.is_empty(), "no deck left");
	assert!(playable_decks(&app).is_empty());
	for page in [
		Page::Hub,
		Page::Play,
		Page::Collection,
		Page::Decks,
		Page::Builder,
		Page::History,
		Page::Settings,
		Page::About,
	] {
		if page == Page::Builder {
			app.front.new_draft();
		}
		app.front.go(page);
		for (w, h) in [(1600, 900), (390, 844)] {
			draw_at(&mut app, w, h);
		}
	}
	app.front.settings_tab = front::SettingsTab::Packs;
	picture(
		&mut app,
		shots_dir().join("front-settings-packs-no-cards-1600x900.png"),
		(1600, 900),
	);
	let _ = std::fs::remove_dir_all(&user);
}

/// Decks kept beside the packs by older builds come to the player's folder once: copied with
/// the other files (settings, games), the old folder left as it was; not again once the
/// player's folder has decks.
#[test]
fn old_decks_are_copied_once() {
	let root = std::env::temp_dir().join(format!("axtable-adopt-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&root);
	let old = root.join("play/decks");
	std::fs::create_dir_all(old.join("games")).unwrap();
	std::fs::write(old.join("Mine.txt"), "Legend: x").unwrap();
	std::fs::write(old.join("settings.cfg"), "tips = true").unwrap();
	std::fs::write(old.join("games/1-2.json"), "{}").unwrap();
	let user_dir = root.join("prefs");
	std::fs::create_dir_all(&user_dir).unwrap();
	std::fs::write(user_dir.join("settings.cfg"), "kept").unwrap();
	let pack = root.join("play/riftbound.axpak");
	assert_eq!(adopt_old_files(&user_dir, &pack), Some(old.clone()));
	assert_eq!(
		std::fs::read_to_string(user_dir.join("Mine.txt")).unwrap(),
		"Legend: x"
	);
	assert!(user_dir.join("games/1-2.json").exists());
	assert_eq!(
		std::fs::read_to_string(user_dir.join("settings.cfg")).unwrap(),
		"kept",
		"a file already there stays"
	);
	assert!(old.join("Mine.txt").exists(), "the old folder stays");
	assert_eq!(adopt_old_files(&user_dir, &pack), None, "only once");
	let _ = std::fs::remove_dir_all(&root);
}

/// The code of a game has Paste beside Join and, once hosted, Copy; the levels have names;
/// a page on a public site offers no game on the local network.
#[test]
fn the_code_has_copy_and_paste_and_a_public_page_no_lan() {
	use crate::client::Client;
	use front::{Hit, LanShown};
	if !packs().exists() {
		return;
	}
	let scratch = std::env::temp_dir().join("axtable-code-test");
	let _ = std::fs::remove_dir_all(&scratch);
	let mut app = App::new(cards_for(scratch), 2);
	app.front.go(Page::Play);
	app.front.lan = true;
	draw_at(&mut app, 1600, 900);
	assert!(app.front.input.rect_of(&Hit::Lan).is_some());
	// Two bots to watch: in a development build only.
	assert_eq!(
		app.front.input.rect_of(&Hit::Versus(true)).is_some(),
		front::WATCHABLE
	);
	assert!(app.front.input.rect_of(&Hit::Room(Act::Paste)).is_some());
	assert!(app.front.input.rect_of(&Hit::Room(Act::Copy)).is_none());
	let paste = app.front.input.rect_of(&Hit::Room(Act::Paste)).unwrap();
	let join = app.front.input.rect_of(&Hit::Room(Act::Join)).unwrap();
	assert!(paste.right < join.left, "Paste and Join side by side");
	app.front.lan_shown = LanShown::Hosting("ABCDEF".into());
	draw_at(&mut app, 1600, 900);
	assert!(app.front.input.rect_of(&Hit::Room(Act::Copy)).is_some());
	assert!(app.front.input.rect_of(&Hit::Room(Act::Paste)).is_none());
	// A phone's width keeps them inside the panel.
	app.front.lan_shown = LanShown::Idle;
	draw_at(&mut app, 390, 844);
	if let (Some(paste), Some(join)) = (
		app.front.input.rect_of(&Hit::Room(Act::Paste)),
		app.front.input.rect_of(&Hit::Room(Act::Join)),
	) {
		assert!(paste.left >= 0.0 && paste.right < join.left && join.right <= 390.0);
	}
	app.set_hosted();
	draw_at(&mut app, 1600, 900);
	assert!(app.front.input.rect_of(&Hit::Lan).is_none());
	assert!(app.front.input.rect_of(&Hit::Online).is_some());
	assert_eq!(app.front.desk.net, crate::riftbound::lan::Net::Online);
}

/// Another online server is named only after its warning was accepted, and only an address
/// that passes the checks is kept; Default brings AxTable's own back.
#[test]
fn another_server_is_named_only_after_its_warning() {
	use front::{Field, Hit};
	if !packs().exists() {
		return;
	}
	// Its own folder: the settings it saves must not reach the other tests.
	let scratch = std::env::temp_dir().join("axtable-server-test");
	let _ = std::fs::remove_dir_all(&scratch);
	let cards = cards_for(scratch.clone());
	let mut app = App::new(cards, 2);
	app.front.go(Page::Settings);
	let press = |app: &mut App, hit: Hit| {
		draw_at(app, 1600, 900);
		let at = app
			.front
			.input
			.rect_of(&hit)
			.unwrap_or_else(|| panic!("{hit:?} is not drawn"))
			.center();
		click(app, at.x, at.y);
		draw_at(app, 1600, 900);
	};
	press(&mut app, Hit::ServerEdit);
	// The warning first: no field to type in, nothing typed is kept.
	let edit = app.front.server_edit.clone().expect("the dialog");
	assert!(!edit.agreed);
	assert!(
		app.front
			.input
			.rect_of(&Hit::Field(Field::Server))
			.is_none()
	);
	assert!(app.front.input.rect_of(&Hit::ServerConfirm).is_none());
	app.front.set_focus(Some(Field::Server));
	app.front.text("wss://sneaky.example.org");
	assert_eq!(app.front.server_edit.as_ref().unwrap().text, "");
	// Cancel leaves everything as it was.
	press(&mut app, Hit::ServerCancel);
	assert!(app.front.server_edit.is_none());
	assert_eq!(app.front.settings.server, "");
	// Accepted: an address that is not one can't be used.
	press(&mut app, Hit::ServerEdit);
	press(&mut app, Hit::ServerAgree);
	assert_eq!(app.front.focus(), Some(Field::Server));
	app.front.text("http://example.org/ a\u{7}b");
	assert_eq!(
		app.front.server_edit.as_ref().unwrap().text,
		"http://example.org/ab"
	);
	press(&mut app, Hit::ServerConfirm);
	assert!(app.front.server_edit.is_some(), "the dialog stays");
	assert_eq!(app.front.settings.server, "");
	// A proper one is kept and saved.
	press(&mut app, Hit::Field(Field::Server));
	app.front.edit_key(crate::client::EditKey::End, false);
	for _ in 0.."http://example.org/ab".len() {
		app.front.edit_key(crate::client::EditKey::Backspace, false);
	}
	app.front.text("wss://play.example.org");
	press(&mut app, Hit::ServerConfirm);
	assert!(app.front.server_edit.is_none());
	assert_eq!(app.front.settings.server, "wss://play.example.org");
	assert_eq!(
		settings::Settings::load(&scratch).server,
		"wss://play.example.org"
	);
	// Default: AxTable's own again.
	press(
		&mut app,
		Hit::Setting(settings::Change::Server(String::new())),
	);
	assert_eq!(app.front.settings.server, "");
	assert_eq!(settings::Settings::load(&scratch).server, "");
	let _ = std::fs::remove_dir_all(&scratch);
}

/// A server of another relay protocol: the player reads which is older in a popup, and
/// closes it; a short reason stays a toast.
#[test]
fn an_old_server_is_told_in_a_popup() {
	use crate::riftbound::lan::{Greeting, PROTOCOL, greeting};
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 2);
	app.front.go(Page::Play);
	let Some(Greeting::Error(why)) =
		greeting(r#"{"error":"the game is older than this server: update the game","protocol":1}"#)
	else {
		panic!("a refusal");
	};
	assert!(why.contains(&format!("needs {PROTOCOL}")), "{why}");
	app.lan_failed(why.clone());
	assert_eq!(app.front.notice.as_ref().map(|(_, text)| text), Some(&why));
	for (w, h) in [(1600, 900), (390, 844)] {
		picture(
			&mut app,
			shots_dir().join(format!("front-old-server-{w}x{h}.png")),
			(w, h),
		);
	}
	click(&mut app, 20.0, 880.0);
	assert_eq!(app.front.notice, None);
	app.lan_failed("no game with this code".to_string());
	assert_eq!(app.front.notice, None, "a short reason is a toast");
}

/// A button of the menus says what it does once the pointer rests on it: the tooltip is
/// drawn then, not before, and never under a finger.
#[test]
fn a_menu_button_shows_its_tooltip_at_rest() {
	use front::Hit;
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.front.still = true;
	app.front.go(Page::Decks);
	let before = render_png(&mut app, 1600, 900);
	let pad = app.front.pad.0;
	let button = app.front.input.rect_of(&Hit::NewDeck).expect("New deck");
	app.pointer_moved(button.center_x(), button.center_y() + pad);
	assert_eq!(app.front.input.hover(), Some(&Hit::NewDeck));
	let lit = render_png(&mut app, 1600, 900);
	app.front.input.rest();
	let shown = render_png(&mut app, 1600, 900);
	assert_ne!(lit, before, "the button lights under the pointer");
	assert_ne!(shown, lit, "its tooltip shows once the pointer rested");
	std::fs::write(shots_dir().join("menu-tooltip.png"), &shown).unwrap();
	// A finger has no hover: no tooltip.
	app.front.input.touch = true;
	assert_eq!(render_png(&mut app, 1600, 900), lit);
}

/// What a keyboard and a mouse expect of a screen: Ctrl+Z and Ctrl+Y in a field, the
/// pointer's look over a field and over a button, Tab from a field to the next (on a
/// dialog, among its own), and a scroll bar that is held and dragged.
#[test]
fn fields_undo_tab_and_the_pointer_shows_what_it_is_on() {
	use crate::client::EditKey;
	use arbiter_x_kit::hits::Cursor;
	use front::{Field, Hit};
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.front.still = true;
	app.front.go(Page::Collection);
	draw_at(&mut app, 1600, 900);
	let pad = app.front.pad.0;
	let field = app
		.front
		.input
		.rect_of(&Hit::Field(Field::Search))
		.expect("the search field");
	let y = field.center_y() + pad;
	// The pointer: the text's over a field, a hand over a button, the arrow elsewhere.
	app.pointer_moved(field.left + 20.0, y);
	assert_eq!(app.cursor(), Cursor::Text);
	let back = app.front.input.rect_of(&Hit::Back).expect("Back");
	app.pointer_moved(back.center_x(), back.center_y() + pad);
	assert_eq!(app.cursor(), Cursor::Hand);
	app.pointer_moved(back.right + 400.0, back.center_y() + pad);
	assert_eq!(app.cursor(), Cursor::Arrow);
	// Letters typed in a row are one step back; after a pause, another.
	app.pressed(field.left + 20.0, y);
	app.released(field.left + 20.0, y);
	app.text("one");
	app.text(" two");
	std::thread::sleep(Duration::from_millis(750));
	app.text(" three");
	app.edit_key(EditKey::Undo, false);
	assert_eq!(app.front.filter.search, "one two");
	app.edit_key(EditKey::Undo, false);
	assert_eq!(app.front.filter.search, "");
	app.edit_key(EditKey::Undo, false);
	assert_eq!(app.front.filter.search, "", "nothing before");
	app.edit_key(EditKey::Redo, false);
	app.edit_key(EditKey::Redo, false);
	assert_eq!(app.front.filter.search, "one two three");
	app.edit_key(EditKey::SelectAll, false);
	app.edit_key(EditKey::Backspace, false);
	assert_eq!(app.front.filter.search, "");
	// The grid's bar: a press low on its track brings the cards there, and is no click.
	app.escape();
	draw_at(&mut app, 1600, 900);
	let view = app.front.grid().viewport();
	assert_eq!(app.front.grid().offset(), 0.0);
	let (x, low) = (view.right + 6.0, view.bottom - 30.0 + pad);
	app.pressed(x, low);
	assert!(app.front.grid().bar_held());
	let pressed = app.front.grid().offset();
	assert!(
		pressed > 100.0,
		"the thumb came under the pointer: {pressed}"
	);
	app.pointer_moved(x, low - 200.0);
	assert!(
		app.front.grid().offset() < pressed,
		"the thumb follows the pointer"
	);
	app.released(x, low - 200.0);
	assert!(!app.front.grid().bar_held());
	assert_eq!(app.front.page, Page::Collection);
	picture(
		&mut app,
		shots_dir().join("scroll-bar-dragged.png"),
		(1600, 900),
	);
	// Tab on a dialog goes around its own fields, not to the page's behind it.
	app.front.go(Page::Play);
	app.front.lan = true;
	app.front.desk.net = crate::riftbound::lan::Net::Online;
	app.front.yours = Some(0);
	click_front(&mut app, Hit::Room(Act::Host));
	assert_eq!(app.front.desk.dialog, Some(RoomDialog::Create));
	assert_eq!(app.front.focus(), Some(Field::RoomName));
	draw_at(&mut app, 1600, 900);
	app.tab(false);
	assert_eq!(app.front.focus(), Some(Field::RoomPass));
	app.text("sesame");
	app.tab(false);
	assert_eq!(app.front.focus(), Some(Field::RoomName), "around");
	// A field come to by Tab has its text selected: typing replaces it.
	app.text("Den");
	assert_eq!(app.front.desk.name, "Den");
	app.tab(true);
	assert_eq!(app.front.focus(), Some(Field::RoomPass));
	assert_eq!(app.front.desk.pass, "sesame");
}

/// A text field is edited as anywhere else: the caret moves and types in the middle, Shift
/// and a drag select, typing replaces what is selected, Ctrl+A takes it all, a click puts
/// the caret under the pointer, a second one takes the word; a long text stays inside its
/// field with the caret in view; the import dialog's list wraps and moves by lines.
#[test]
fn text_fields_are_edited_freely() {
	use crate::client::EditKey;
	use front::{Field, Hit};
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.front.still = true;
	app.front.go(Page::Collection);
	draw_at(&mut app, 1600, 900);
	let field = app
		.front
		.input
		.rect_of(&Hit::Field(Field::Search))
		.expect("the search field");
	let y = field.center_y() + app.front.pad.0;
	// A click gives it the keyboard, at once.
	app.pressed(field.left + 20.0, y);
	app.released(field.left + 20.0, y);
	assert_eq!(app.front.focus(), Some(Field::Search));
	app.text("dragon mech");
	for _ in 0..4 {
		app.edit_key(EditKey::Left, false);
	}
	app.text("fly ");
	assert_eq!(app.front.filter.search, "dragon fly mech");
	app.edit_key(EditKey::WordLeft, true);
	app.text("big ");
	assert_eq!(app.front.filter.search, "dragon big mech");
	app.edit_key(EditKey::Home, false);
	app.edit_key(EditKey::Delete, false);
	assert_eq!(app.front.filter.search, "ragon big mech");
	app.edit_key(EditKey::SelectAll, false);
	assert_eq!(app.front.copy(false).as_deref(), Some("ragon big mech"));
	assert_eq!(app.front.copy(true).as_deref(), Some("ragon big mech"));
	assert_eq!(app.front.filter.search, "");
	// The pointer: a click near the start puts the caret there, a drag to the end selects.
	app.text("one two three");
	draw_at(&mut app, 1600, 900);
	app.pressed(field.left + 13.0, y);
	draw_at(&mut app, 1600, 900);
	app.pointer_moved(field.right - 4.0, y);
	draw_at(&mut app, 1600, 900);
	app.released(field.right - 4.0, y);
	assert_eq!(app.front.copy(false).as_deref(), Some("one two three"));
	picture(
		&mut app,
		shots_dir().join("field-selection.png"),
		(1600, 900),
	);
	// Typing over the selection, then two presses at once on a word.
	app.text("alpha beta");
	assert_eq!(app.front.filter.search, "alpha beta");
	// On a busy machine the picture between the two may take longer than a double press
	// allows: tried again then.
	for _ in 0..4 {
		for _ in 0..2 {
			app.pressed(field.left + 20.0, y);
			draw_at(&mut app, 1600, 900);
			app.released(field.left + 20.0, y);
		}
		if app.front.copy(false).is_some() {
			break;
		}
	}
	assert_eq!(app.front.copy(false).as_deref(), Some("alpha"));
	// Longer than its field: nothing leaves it, and the caret shows (seen on the picture).
	app.edit_key(EditKey::SelectAll, false);
	app.text("a search far longer than the field it is typed in, word after word after word");
	picture(&mut app, shots_dir().join("field-long.png"), (1600, 900));
	// The import dialog: lines wrap, Up and Down move by a line, Home and End stay on it.
	app.front.go(Page::Decks);
	app.front.import_text = Some(String::new());
	app.front.set_focus(Some(Field::DeckText));
	app.text("Legend:\n1 Mira, Storm Caller\nMainDeck:\n3 A card with a name so long that it has to go on to a second line of the list, and then some more of it\n3 Another");
	app.edit_step(false, false);
	draw_at(&mut app, 1600, 900);
	app.edit_key(EditKey::Home, false);
	app.text(">");
	let text = app.front.import_text.clone().unwrap();
	assert!(text.contains("\n>3 A card with a name"), "{text}");
	app.edit_key(EditKey::Top, false);
	app.edit_step(true, true);
	draw_at(&mut app, 1600, 900);
	assert_eq!(app.front.copy(false).as_deref(), Some("Legend:\n"));
	picture(
		&mut app,
		shots_dir().join("import-dialog-edited.png"),
		(1600, 900),
	);
}

/// A short window (a phone on its side) gets a shorter page at the same size, and every
/// page keeps what it is for in view: the settings scroll, a deck keeps its buttons, the
/// Play page its main button.
#[test]
fn a_short_window_keeps_every_page_whole() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	app.front.still = true;
	let jinx = find_deck(&app, "ogn-251-298").unwrap();
	app.front.yours = Some(jinx);
	let shown = |app: &App, hit: front::Hit| {
		let rect = app.front.input.rect_of(&hit).expect("drawn");
		assert!(
			rect.top >= 0.0 && rect.bottom <= app.front.height(),
			"{hit:?} is out of the page: {rect:?}"
		);
		rect
	};
	app.front.go(Page::Deck(jinx));
	draw_at(&mut app, 800, 360);
	assert_eq!((app.width, app.height), (1280.0, 576.0));
	shown(&app, front::Hit::PlayDeck(jinx));
	shown(&app, front::Hit::EditDeck(jinx));
	// The Play page with the tallest settings: a bot made by hand.
	app.front.go(Page::Play);
	app.front.bot = BotKind::Custom(app.front.settings.custom);
	draw_at(&mut app, 800, 360);
	let start = shown(&app, front::Hit::Start);
	let formats = shown(&app, front::Hit::BestOf(1));
	assert!(formats.bottom <= start.top, "{formats:?} over {start:?}");
	// The settings: more rows than the window shows, and they scroll.
	app.front.go(Page::Settings);
	draw_at(&mut app, 800, 360);
	shown(&app, front::Hit::Setting(settings::Change::Reset));
	let center = {
		let list = app.front.list();
		assert!(list.content_height() > list.viewport().height());
		list.viewport().center()
	};
	app.front.wheel(center, -1.0);
	std::thread::sleep(std::time::Duration::from_millis(300));
	draw_at(&mut app, 800, 360);
	assert!(
		app.front.list().offset() > 0.0,
		"the settings did not scroll"
	);
}

/// An upright tablet is one column as a phone is, with what its width has room for: three
/// cards a row or more, and a deck larger on the Play page.
#[test]
fn a_tablet_gets_more_columns_than_a_phone() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	app.front.still = true;
	let across = |app: &mut App, w, h| {
		app.front.go(Page::Collection);
		draw_at(app, w, h);
		let Cards::Pack(catalog) = &app.cards else {
			unreachable!()
		};
		let width = catalog
			.collection
			.iter()
			.find_map(|id| app.front.input.rect_of(&front::Hit::Card(id.clone())))
			.expect("a card on the page")
			.width();
		(app.front.grid().viewport().width() / width).floor()
	};
	assert_eq!(across(&mut app, 390, 844), 2.0);
	assert_eq!(across(&mut app, 768, 1024), 3.0);
	assert!(app.front.upright() && !app.front.phone());
	// A wide window keeps its own layout, whatever its height.
	draw_at(&mut app, 1280, 576);
	assert!(!app.front.upright());
}

/// Writes the About page's pictures (a desktop's and a phone's) for a look.
#[test]
#[ignore = "writes pictures"]
fn about_shots() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 0);
	app.front.go(Page::About);
	let dir = shots_dir();
	// Past the page's coming in.
	draw_at(&mut app, 1600, 900);
	std::thread::sleep(std::time::Duration::from_millis(500));
	for (w, h) in [(1600, 900), (390, 844)] {
		let png = render_png(&mut app, w, h);
		std::fs::write(dir.join(format!("front-about-{w}x{h}.png")), png).unwrap();
	}
	app.front.go(Page::Hub);
	for (w, h) in [(1600, 900), (390, 844)] {
		let png = render_png(&mut app, w, h);
		std::fs::write(dir.join(format!("front-hub-about-{w}x{h}.png")), png).unwrap();
	}
}

/// Enter in the field of a code joins, as its button does.
#[test]
fn enter_in_the_code_joins() {
	use front::Field;
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 2);
	app.front.go(Page::Play);
	app.front.lan = true;
	app.front.yours = Some(0);
	app.front.set_focus(Some(Field::Code));
	app.text("ABC");
	app.enter_text();
	assert_eq!(
		app.front.said.as_deref(),
		Some("Type the letters the host sees.")
	);
}
