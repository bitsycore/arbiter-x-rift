//! Screenshots for eyeballing, written to `target/gui-shots`.

use super::*;

/// Real decks with the art pack (when built): both card styles, a drag in progress and the
/// react popup, as PNG in `target/gui-shots`.
#[test]
#[ignore = "pictures for a look, with the art pack"]
fn real_screenshots() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
	let packs = root.join("games/riftbound/data/packs");
	if !packs.exists() {
		return;
	}
	let dir = root.join("target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	let art = root.join("target/art/riftbound-arts.axpak");
	let fresh = |seed: u64| {
		let mut app = App::new(real_cards(), seed);
		if art.exists()
			&& let Ok(pack) = art::ArtPack::load(&art)
		{
			app.set_art(pack);
		}
		let decks = (
			find_deck(&app, "ogn-251-298").unwrap(),
			find_deck(&app, "ogn-265-298").unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		app
	};
	for style in [paint::CardStyle::Clean, paint::CardStyle::FullArt] {
		let mut app = fresh(4);
		app.painter.style = style;
		play_for_human(&mut app, 30);
		let name = format!("real-{style:?}.png").to_lowercase();
		picture(&mut app, dir.join(name), (1600, 900));
	}
	// A drag held over its first target.
	'games: for seed in 0..10 {
		let mut app = fresh(seed);
		for _ in 0..60 {
			play_for_human(&mut app, 1);
			let board = app.board.as_ref().unwrap();
			if !matches!(
				app.session.as_ref().unwrap().decision(),
				Some(arbiter_x_kernel_rift::Decision::MainAction)
			) {
				continue;
			}
			let found = board.view.players["P1"]
				.hand
				.cards
				.iter()
				.filter(|card| board.legal.contains(&Choice::Play { card: card.id }))
				.find_map(|card| board.element(Key::Object(card.id)))
				.map(|element| element.rect.center());
			let Some(from) = found else {
				continue;
			};
			app.pressed(from.x, from.y);
			app.pointer_moved(from.x, from.y - 30.0);
			let Some(target) = app.drag.as_ref().and_then(|drag| {
				drag.targets
					.iter()
					.find(|target| target.what.key.is_some())
					.cloned()
			}) else {
				app.back();
				continue;
			};
			let to = target.rect.center();
			app.pointer_moved(to.x, to.y);
			picture(&mut app, dir.join("real-drag.png"), (1600, 900));
			break 'games;
		}
	}
	// The react popup.
	'react: for seed in 0..30 {
		let mut app = fresh(seed);
		for _ in 0..600 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			if session.deciding().is_none() {
				break;
			}
			if app.react.is_some() {
				app.animate = false;
				picture(&mut app, dir.join("real-react.png"), (1600, 900));
				break 'react;
			}
			let human_turn = app.session.as_ref().unwrap().human_turn();
			if human_turn && app.legal_has_public(&Choice::EndTurn) {
				app.session.as_mut().unwrap().apply(Choice::EndTurn);
				app.refresh();
			} else if human_turn {
				play_for_human(&mut app, 1);
				app.refresh();
			} else {
				app.tick();
			}
		}
	}
}

/// Writes boards as PNG in `target/gui-shots` for eyeballing (not compared).
#[test]
fn screenshots() {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	for after in [0, 12, 40] {
		let mut app = test_app(10);
		play_for_human(&mut app, after);
		let png = render_png(&mut app, 1600, 900);
		assert!(png.len() > 10_000);
		std::fs::write(dir.join(format!("test-board-{after}.png")), png).unwrap();
	}
	// A window between the two layouts, and a very tall phone: the table takes the height
	// the window has, with no bar above and below it.
	let mut app = test_app(10);
	play_for_human(&mut app, 12);
	// A phone on its side: the wide table packed for its height, everything on it larger.
	for (w, h) in [(800, 360), (915, 412)] {
		let png = render_png(&mut app, w, h);
		std::fs::write(dir.join(format!("test-board-low-{w}x{h}.png")), png).unwrap();
		assert_eq!(app.height, board::LOW_HEIGHT);
		let layout = app.layout();
		assert!(layout.low && !layout.compact && layout.their_hand.is_empty());
		assert!(layout.chain.height() >= 130.0, "two rows of the chain");
		assert!(layout.hand.bottom <= app.height + 0.5 && layout.hand.height() > 90.0);
		let piles = app
			.board
			.as_ref()
			.unwrap()
			.element(board::Key::Piles(crate::riftbound::session::me()))
			.expect("your piles")
			.rect;
		assert!(piles.top >= layout.your_base.0 && piles.bottom <= layout.your_base.1);
	}
	// A window wider than the widest table: a shorter table, shown larger.
	for (w, h) in [(2000, 700), (1800, 640)] {
		let png = render_png(&mut app, w, h);
		std::fs::write(dir.join(format!("test-board-short-{w}x{h}.png")), png).unwrap();
		assert!(app.height < board::HEIGHT && app.height >= board::SHORTEST);
		let layout = app.layout();
		assert!(layout.fields.1 - layout.fields.0 > 2.0 * crate::cardkit::sizes::CARD_SMALL_H);
		assert!((layout.play.bottom - app.height).abs() < 0.5);
	}
	for (w, h) in [(1032, 900), (1200, 1000), (360, 900)] {
		let png = render_png(&mut app, w, h);
		std::fs::write(dir.join(format!("test-board-tall-{w}x{h}.png")), png).unwrap();
		let scale = w as f32 / app.width;
		assert!(app.height > board::HEIGHT, "{w}x{h}: {}", app.height);
		let covered = app.height * scale;
		assert!(
			(covered - h as f32).abs() < 1.0 || app.height >= board::TALLEST,
			"the table leaves a bar at {w}x{h}"
		);
		let layout = app.layout();
		assert!((layout.play.bottom - app.height).abs() < 0.5);
		assert!(layout.hand.bottom <= app.height + 0.5);
	}
	'react: for seed in 0..40 {
		let mut app = test_app(seed);
		app.react_time = Some(REACT_TIME_FOR_SHOT);
		for _ in 0..600 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			if session.deciding().is_none() {
				break;
			}
			if app.react.is_some() {
				app.animate = false;
				let png = render_png(&mut app, 1600, 900);
				std::fs::write(dir.join("test-react.png"), png).unwrap();
				break 'react;
			}
			let human_turn = app.session.as_ref().unwrap().human_turn();
			if human_turn && app.legal_has_public(&Choice::EndTurn) {
				app.session.as_mut().unwrap().apply(Choice::EndTurn);
				app.refresh();
			} else if human_turn {
				play_for_human(&mut app, 1);
				app.refresh();
			} else {
				app.tick();
			}
		}
	}
}

/// A hovered hand card is shown enlarged, nothing drawn over it.
#[test]
fn hovered_hand_card_screenshot() {
	let mut app = test_app(10);
	play_for_human(&mut app, 12);
	draw_at(&mut app, 1600, 900);
	let board = app.board.as_ref().unwrap();
	let id = board.view.players["P1"].hand.cards[0].id;
	let center = board.element(Key::Object(id)).unwrap().rect.center();
	app.pointer_moved(center.x, center.y);
	picture(&mut app, shots_dir().join("hover-hand.png"), (1600, 900));
	// Resting on it opens it large above the hand.
	app.rest_pointer();
	picture(
		&mut app,
		shots_dir().join("hover-hand-zoom.png"),
		(1600, 900),
	);
}

/// A right click on a card in play, on a battlefield and on a collection card opens the card
/// sheet (PNG in `target/gui-shots`); a click or Esc closes it.
#[test]
#[ignore = "writes PNG files for a look"]
fn keyword_sheets() {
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
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let mut cards: Vec<_> = catalog
		.pool()
		.iter()
		.map(|card| {
			let text = card.text.as_deref().map_or(0, str::len);
			(
				crate::riftbound::keywords::on_card(card, &[]).len() * 400 + text,
				card.id.clone(),
			)
		})
		.collect();
	cards.sort_by_key(|card| std::cmp::Reverse(card.0));
	for (index, (_, card)) in cards.into_iter().take(4).enumerate() {
		app.inspect = Some(crate::riftbound::inspect::Inspect { card, live: None });
		picture(
			&mut app,
			dir.join(format!("sheet-keywords-{index}.png")),
			(1600, 900),
		);
	}
}

/// UX survey (ignored: run by hand): games at many points, for several deck pairs and window
/// shapes, as PNG in `target/gui-shots/survey`.
#[test]
#[ignore = "writes pictures"]
fn ux_survey() {
	if !packs().exists() {
		return;
	}
	let dir = shots_dir().join("survey");
	std::fs::create_dir_all(&dir).unwrap();
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	let sizes = [(1280, 720), (1600, 900), (1920, 1200), (2560, 1080)];
	for (pair, (yours, theirs)) in [
		("ogn-251-298", "ogn-265-298"),
		("ogs-021-024", "ogs-023-024"),
		("ven-147-166", "ven-143-166"),
		("rad-151-167", "rad-153-167"),
	]
	.into_iter()
	.enumerate()
	{
		for (step, after) in [0usize, 4, 12, 24, 40, 400].into_iter().enumerate() {
			let mut app = App::new(real_cards(), 11 + pair as u64);
			if art.exists()
				&& let Ok(pack) = art::ArtPack::load(&art)
			{
				app.set_art(pack);
			}
			let decks = (
				find_deck(&app, yours).unwrap(),
				find_deck(&app, theirs).unwrap(),
			);
			app.start(Some(decks), BotKind::Tactical).unwrap();
			play_for_human(&mut app, after);
			let (w, h) = sizes[(pair + step) % sizes.len()];
			draw_at(&mut app, w, h);
			picture(
				&mut app,
				dir.join(format!("{yours}-{step}-{after}-{w}x{h}.png")),
				(w, h),
			);
		}
	}
}

/// The compact layout of a portrait window: a game at several points (a phone and a tablet),
/// the log and tips open, a staged play, the end, the card sheet and the front pages, as PNG
/// in `target/gui-shots/mobile`.
#[test]
#[ignore = "writes PNG files for a look"]
fn mobile_survey() {
	survey("mobile", (390, 844));
}

/// The same on a phone on its side, in `target/gui-shots/low`.
#[test]
#[ignore = "writes PNG files for a look"]
fn low_survey() {
	survey("low", (800, 360));
}

fn survey(folder: &str, phone: (i32, i32)) {
	if !packs().exists() {
		return;
	}
	let dir = shots_dir().join(folder);
	std::fs::create_dir_all(&dir).unwrap();
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	let fresh = |seed: u64, yours: &str, theirs: &str| {
		let mut app = App::new(real_cards(), seed);
		if art.exists()
			&& let Ok(pack) = art::ArtPack::load(&art)
		{
			app.set_art(pack);
		}
		let decks = (
			find_deck(&app, yours).unwrap(),
			find_deck(&app, theirs).unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		app
	};
	let shot = |app: &mut App, name: &str, (w, h): (i32, i32)| {
		draw_at(app, w, h);
		picture(app, dir.join(format!("{name}-{w}x{h}.png")), (w, h));
	};
	let tablet = (820, 1180);
	for (step, after) in [0usize, 6, 16, 30, 400].into_iter().enumerate() {
		let mut app = fresh(21, "rad-151-167", "rad-153-167");
		play_for_human(&mut app, after);
		shot(&mut app, &format!("game-{step}"), phone);
		if step == 2 {
			shot(&mut app, "game-tablet", tablet);
			app.toggle_log();
			shot(&mut app, "log", phone);
			app.toggle_tips();
			shot(&mut app, "tips", phone);
			app.toggle_tips();
		}
	}
	// A staged play: the question in the prompt.
	let mut app = fresh(4, "ogn-251-298", "ogn-265-298");
	for _ in 0..80 {
		play_for_human(&mut app, 1);
		draw_at(&mut app, phone.0, phone.1);
		if app
			.board
			.as_ref()
			.is_some_and(|board| board.stage.is_some())
		{
			shot(&mut app, "staged", phone);
			break;
		}
	}
	// The card sheet and the front pages.
	let mut app = fresh(5, "ogs-021-024", "ogs-023-024");
	play_for_human(&mut app, 10);
	draw_at(&mut app, phone.0, phone.1);
	let unit = app
		.board
		.as_ref()
		.unwrap()
		.elements
		.iter()
		.find(|element| matches!(element.kind, board::Kind::Card { .. }))
		.map(|element| element.rect.center())
		.unwrap();
	app.right_click(unit.x, unit.y);
	shot(&mut app, "sheet", phone);
	app.escape();
	app.open_menu();
	for (name, page) in [
		("hub", Page::Hub),
		("play", Page::Play),
		("decks", Page::Decks),
		("collection", Page::Collection),
		("settings", Page::Settings),
	] {
		app.front.go(page);
		shot(&mut app, &format!("front-{name}"), phone);
	}
}

/// A battlefield at zoom and popup sizes: its picture only, under a solid strip.
#[test]
fn battlefield_faces_screenshot() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	let Ok(pack) = art::ArtPack::load(&art) else {
		return;
	};
	app.set_art(pack);
	let Cards::Pack(catalog) = &app.cards else {
		return;
	};
	let card = catalog
		.pool()
		.iter()
		.find(|card| card.id == id_of("ogn-288-298"))
		.or_else(|| {
			catalog
				.pool()
				.iter()
				.find(|card| card.card_type == arbiter_x_kernel_rift::cards::CardType::Battlefield)
		})
		.unwrap()
		.clone();
	let mut surface = surfaces::raster_n32_premul((700, 420)).unwrap();
	let canvas = surface.canvas();
	canvas.clear(theme::table());
	paint::card_face(
		&app.painter,
		canvas,
		skia_safe::Rect::from_xywh(20.0, 20.0, 440.0, 440.0 * board::CARD_RATIO),
		&card,
		None,
		paint::CardSize::Full,
	);
	paint::card_face(
		&app.painter,
		canvas,
		skia_safe::Rect::from_xywh(480.0, 20.0, 140.0, 100.0),
		&card,
		None,
		paint::CardSize::Small,
	);
	let png = surface
		.image_snapshot()
		.encode(None, EncodedImageFormat::PNG, 100)
		.unwrap();
	std::fs::write(shots_dir().join("battlefield-faces.png"), png.as_bytes()).unwrap();
}

/// The hub in motion: the wall slid so its seam is mid-screen, and the cards half dealt.
#[test]
fn hub_motion_screenshots() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 5);
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if art.exists()
		&& let Ok(pack) = art::ArtPack::load(&art)
	{
		app.set_art(pack);
	}
	app.front.settings.animations = true;
	app.front.go(Page::Hub);
	// 1600 wide: a tile is 12 columns of 160; 1100 pixels slid puts the seam at x 820.
	draw_at(&mut app, 1600, 900);
	app.front.rewind(1100.0 / 9.0, 0.3);
	picture(
		&mut app,
		shots_dir().join("hub-motion-1600x900.png"),
		(1600, 900),
	);
	app.front.rewind(0.0, 2.0);
	assert!(app.animating(), "the wall keeps drifting");
}

/// Every front page as PNG in `target/gui-shots`, at two window shapes.
#[test]
fn front_screenshots() {
	if !packs().exists() {
		return;
	}
	let dir = shots_dir();
	let mut app = App::new(real_cards(), 5);
	app.front.still = true;
	let art =
		Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/art/riftbound-arts.axpak");
	if art.exists()
		&& let Ok(pack) = art::ArtPack::load(&art)
	{
		app.set_art(pack);
	}
	let jinx = find_deck(&app, "ogn-251-298").unwrap();
	app.front.yours = Some(jinx);
	for (name, page) in [
		("hub", Page::Hub),
		("play", Page::Play),
		("collection", Page::Collection),
		("decks", Page::Decks),
		("deck", Page::Deck(jinx)),
		("settings", Page::Settings),
	] {
		app.front.go(page);
		for (w, h) in [(1600, 900), (2560, 1080), (390, 844)] {
			let png = render_png(&mut app, w, h);
			assert!(png.len() > 10_000);
			std::fs::write(dir.join(format!("front-{name}-{w}x{h}.png")), png).unwrap();
		}
		// One shape at two sizes, and a window between the two layouts: a page follows
		// the window's size, so a larger one shows more of it and none leaves a bar.
		if !matches!(page, Page::Hub | Page::Decks | Page::Settings) {
			continue;
		}
		let mut heights = Vec::new();
		for (w, h) in [(1280, 720), (1920, 1080), (1100, 1400)] {
			let png = render_png(&mut app, w, h);
			assert!(png.len() > 10_000);
			std::fs::write(dir.join(format!("front-{name}-{w}x{h}.png")), png).unwrap();
			heights.push(app.height);
			let scale = w as f32 / app.width;
			assert!(
				(app.height * scale - h as f32).abs() < 1.0,
				"the {name} page leaves a bar at {w}x{h}"
			);
		}
		assert!(
			heights[0] < heights[1],
			"a larger window shows more of the {name} page: {heights:?}"
		);
	}
	// A short window (a phone on its side) and an upright tablet: a shorter page, not a
	// smaller one, and a tablet's own columns.
	for (name, page) in [
		("hub", Page::Hub),
		("play", Page::Play),
		("collection", Page::Collection),
		("decks", Page::Decks),
		("deck", Page::Deck(jinx)),
		("settings", Page::Settings),
		("history", Page::History),
		("about", Page::About),
	] {
		app.front.go(page);
		for (w, h) in [(1280, 576), (800, 360), (768, 1024)] {
			let png = render_png(&mut app, w, h);
			std::fs::write(dir.join(format!("front-{name}-{w}x{h}.png")), png).unwrap();
		}
	}
	// A grid part way down: what leaves at the top goes under the strip of tools.
	for (name, page) in [("collection", Page::Collection), ("decks", Page::Decks)] {
		app.front.go(page);
		draw_at(&mut app, 1600, 900);
		let center = app.front.grid().viewport().center();
		app.front.wheel(center, -1.0);
		std::thread::sleep(std::time::Duration::from_millis(500));
		let png = render_png(&mut app, 1600, 900);
		assert!(
			app.front.grid().offset() > 0.0,
			"the {name} grid did not scroll"
		);
		std::fs::write(dir.join(format!("front-{name}-scrolled-1600x900.png")), png).unwrap();
	}
	app.front.go(Page::Settings);
	app.front.settings_tab = front::SettingsTab::Display;
	for (w, h) in [(1600, 900), (390, 844)] {
		picture(
			&mut app,
			dir.join(format!("front-settings-display-{w}x{h}.png")),
			(w, h),
		);
	}
	// Larger text, on the pages that show it.
	app.front
		.settings
		.apply(&settings::Change::UiSize(settings::UiSize::Larger));
	app.apply_settings();
	for (name, page) in [
		("hub", Page::Hub),
		("decks", Page::Decks),
		("collection", Page::Collection),
		("settings", Page::Settings),
	] {
		app.front.go(page);
		picture(
			&mut app,
			dir.join(format!("front-{name}-large-1600x900.png")),
			(1600, 900),
		);
	}
	app.front.settings = settings::Settings::default();
	app.apply_settings();
	app.front.go(Page::Settings);
	app.front.settings_tab = front::SettingsTab::Packs;
	picture(
		&mut app,
		dir.join("front-settings-packs-1600x900.png"),
		(1600, 900),
	);
	picture(
		&mut app,
		dir.join("front-settings-packs-390x844.png"),
		(390, 844),
	);
	app.front.settings_tab = front::SettingsTab::General;
	// Online: the Play page's choice, a hosted code, and the dialog of another server.
	app.front.go(Page::Play);
	app.front.lan = true;
	app.front.desk.net = lan::Net::Online;
	for (name, shown) in [
		("idle", front::LanShown::Idle),
		("hosting", front::LanShown::Hosting("KQXMRD".into())),
	] {
		app.front.lan_shown = shown;
		for (w, h) in [(1600, 900), (390, 844)] {
			picture(
				&mut app,
				dir.join(format!("front-play-online-{name}-{w}x{h}.png")),
				(w, h),
			);
		}
	}
	app.front.lan_shown = front::LanShown::Idle;
	app.front.lan = false;
	app.front.go(Page::Settings);
	for (name, edit) in [
		("warning", front::ServerEdit::default()),
		(
			"address",
			front::ServerEdit {
				agreed: true,
				text: "wss://play.example.org".into(),
			},
		),
	] {
		app.front.server_edit = Some(edit);
		for (w, h) in [(1600, 900), (390, 844)] {
			picture(
				&mut app,
				dir.join(format!("front-settings-server-{name}-{w}x{h}.png")),
				(w, h),
			);
		}
	}
	app.front.server_edit = None;
	let Cards::Pack(catalog) = &app.cards else {
		unreachable!()
	};
	let list = catalog.decks[jinx].list.clone().unwrap();
	app.front.draft = Some(deckbuild::Draft::from_list("A copy", &list, None));
	app.front.go(Page::Builder);
	picture(
		&mut app,
		dir.join("front-builder-1600x900.png"),
		(1600, 900),
	);
}

/// Staged questions with their stage card: a play with a target chosen and one more asked,
/// and a Predict.
#[test]
fn staged_screenshots() {
	if !packs().exists() {
		return;
	}
	use arbiter_x_kernel::Decider;
	use arbiter_x_kernel_rift_bots::TacticalBot;
	let dir = shots_dir();
	let mut found = (false, false);
	'games: for seed in 0..40 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let decks = playable_decks(&app);
		let (yours, theirs) = (
			decks[seed as usize % decks.len()],
			decks[(seed as usize * 7 + 3) % decks.len()],
		);
		app.start(Some((yours, theirs)), BotKind::Tactical).unwrap();
		app.animate = false;
		let mut advisor = TacticalBot::new(app.session.as_ref().unwrap().pool.clone());
		for _ in 0..800 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			session.stops = crate::riftbound::session::Stops::Always;
			if session.deciding().is_none() {
				break;
			}
			if !session.human_turn() {
				session.tick(false);
				continue;
			}
			app.refresh();
			let board = app.board.as_ref().unwrap();
			let name = match app.session.as_ref().unwrap().decision() {
				Some(arbiter_x_kernel_rift::Decision::Play { targets, .. })
					if !found.0
						&& targets.iter().flatten().count() >= 1
						&& board.stage.is_some() =>
				{
					found.0 = true;
					Some("staged-second-target")
				}
				Some(arbiter_x_kernel_rift::Decision::Predict { .. }) if !found.1 => {
					found.1 = true;
					Some("staged-predict")
				}
				_ => None,
			};
			if let Some(name) = name {
				// Point at the first legal target so its arrow shows.
				if let Some(key) = board.anchors.values().next().copied()
					&& let Some(element) = board.element(key)
				{
					let center = element.rect.center();
					app.pointer_moved(center.x, center.y);
				}
				picture(&mut app, dir.join(format!("{name}.png")), (1600, 900));
				picture(&mut app, dir.join(format!("{name}-phone.png")), (390, 844));
				// Hidden (a wide table: a phone's question never covers the table), the
				// window is a pill and the board shows whole.
				draw_at(&mut app, 1600, 900);
				click_key(&mut app, Key::AskToggle);
				assert!(app.board.as_ref().unwrap().ask.is_none());
				picture(
					&mut app,
					dir.join(format!("{name}-hidden.png")),
					(1600, 900),
				);
				click_key(&mut app, Key::AskToggle);
				assert!(app.board.as_ref().unwrap().ask.is_some());
				if found.0 && found.1 {
					break 'games;
				}
			}
			let session = app.session.as_mut().unwrap();
			let legal = session.legal();
			let index = advisor.decide(&session.view(), &legal).min(legal.len() - 1);
			session.apply(legal[index].clone());
		}
	}
	eprintln!("staged shots: two targets {}, predict {}", found.0, found.1);
	assert!(found.0 || found.1, "no staged question in 40 games");
}

/// One shot per kind of question the human is asked (real decks, art), to look at how a
/// waiting question shows: `target/gui-shots/waiting-*.png`.
#[test]
#[ignore = "writes pictures"]
fn waiting_shots() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
	if !root.join("games/riftbound/data/packs").exists() {
		return;
	}
	let dir = shots_dir();
	let art = root.join("target/art/riftbound-arts.axpak");
	let mut seen = std::collections::BTreeSet::new();
	let pairs = [
		("ogn-251-298", "ogn-265-298"),
		("ogs-021-024", "ogs-023-024"),
		("rad-151-167", "rad-153-167"),
		("ven-143-166", "ven-147-166"),
		("unl-193-219", "unl-187-219"),
		("ogs-017-024", "ogn-257-298"),
	];
	for seed in 0..30u64 {
		let (yours, theirs) = pairs[seed as usize % pairs.len()];
		let mut app = App::new(real_cards(), seed);
		if art.exists()
			&& let Ok(pack) = art::ArtPack::load(&art)
		{
			app.set_art(pack);
		}
		let decks = (
			find_deck(&app, yours).unwrap(),
			find_deck(&app, theirs).unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		for _ in 0..400 {
			let Some(session) = app.session.as_ref() else {
				break;
			};
			if session.deciding().is_none() {
				break;
			}
			if session.human_turn()
				&& let Some(decision) = session.decision()
			{
				let text = format!("{decision:?}");
				let mut kind: String = text.chars().take_while(|c| c.is_alphanumeric()).collect();
				if let arbiter_x_kernel_rift::Decision::Play { step, .. } = decision {
					kind = format!(
						"Play-{}",
						format!("{step:?}")
							.chars()
							.take_while(|c| c.is_alphanumeric())
							.collect::<String>()
					);
					// A later target of several: the numbered lines.
					if matches!(step, arbiter_x_kernel_rift::PlayStep::Target { slot } if *slot > 0)
					{
						kind.push_str("-later");
					}
				}
				if !matches!(kind.as_str(), "MainAction" | "Mulligan") && seen.insert(kind.clone())
				{
					app.animate = false;
					app.refresh();
					let png = render_png(&mut app, 1600, 900);
					std::fs::write(dir.join(format!("waiting-{kind}.png")), png).unwrap();
					eprintln!(
						"{kind}: seed {seed} {yours} vs {theirs}: {}",
						app.session.as_ref().unwrap().prompt()
					);
				}
			}
			// A battlefield with units on both sides (Might totals), clean and Art styles,
			// then the zoom of a unit whose Might changed (live column beside it).
			if let Some(board) = app.board.as_ref()
				&& !seen.contains("battlefield")
				&& board.view.battlefields.iter().any(|field| {
					let sides: std::collections::BTreeSet<_> = field
						.units
						.cards
						.iter()
						.map(|unit| unit.controller)
						.collect();
					sides.len() == 2
				}) {
				seen.insert("battlefield".to_string());
				app.animate = false;
				app.refresh();
				picture(&mut app, dir.join("waiting-battlefield.png"), (1600, 900));
				app.painter.style = paint::CardStyle::FullArt;
				picture(
					&mut app,
					dir.join("waiting-battlefield-art.png"),
					(1600, 900),
				);
				app.painter.style = paint::CardStyle::Clean;
			}
			if let Some(session) = app.session.as_ref()
				&& !seen.contains("zoom")
				&& let Some(board) = app.board.as_ref()
				&& let Some(element) = board.elements.iter().find(|element| {
					element.card_view().is_some_and(|view| {
						let printed = session.pool.get(&view.card).and_then(|card| card.might);
						view.might.is_some() && view.might != printed
					})
				}) {
				seen.insert("zoom".to_string());
				let center = element.rect.center();
				app.animate = false;
				app.refresh();
				app.pointer_moved(center.x, center.y);
				picture(&mut app, dir.join("waiting-zoom.png"), (1600, 900));
				app.painter.style = paint::CardStyle::FullArt;
				app.pointer_moved(-10.0, -10.0);
				picture(
					&mut app,
					dir.join("waiting-zoom-art-board.png"),
					(1600, 900),
				);
				app.painter.style = paint::CardStyle::Clean;
				app.pointer_moved(-10.0, -10.0);
				eprintln!("zoom: seed {seed}");
			}
			// Cards with states (pills under them): a few shots.
			if let Some(board) = app.board.as_ref() {
				let states: std::collections::BTreeSet<String> = board
					.elements
					.iter()
					.filter_map(|element| element.card_view())
					.flat_map(|view| paint::status_words(view, false, &paint::Marks::default()))
					.collect();
				if !states.is_empty()
					&& seen.insert(format!(
						"status-{}",
						states.iter().cloned().collect::<Vec<_>>().join("-")
					))
					&& seen
						.iter()
						.filter(|kind| kind.starts_with("status-"))
						.count()
						<= 4
				{
					app.animate = false;
					app.refresh();
					let png = render_png(&mut app, 1600, 900);
					let count = seen
						.iter()
						.filter(|kind| kind.starts_with("status-"))
						.count();
					std::fs::write(dir.join(format!("waiting-status-{count}.png")), png).unwrap();
					eprintln!("status {count}: seed {seed}: {states:?}");
				}
			}
			play_for_human(&mut app, 1);
		}
	}
	eprintln!("kinds: {seen:?}");
}

/// A point gained shows "+1 CONQUER" (or HOLD) at its player's plate, a showdown ending stamps
/// "END", and the undo timeline opens on its "NOW" line with your passes listed: screenshots of
/// the point mid-way and of the timeline.
#[test]
fn point_end_and_timeline_screenshots() {
	let dir = shots_dir();
	let (mut point, mut end) = (false, false);
	'seeds: for seed in 0..20 {
		let mut app = test_app(seed);
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, true);
			app.refresh();
			let names = app.fx_names();
			end |= names.contains(&"End");
			if !point && names.contains(&"gain") {
				point = true;
				app.age_fx(Duration::from_millis(900));
				app.animate = false;
				let png = render_png(&mut app, 1600, 900);
				std::fs::write(dir.join("test-point.png"), png).unwrap();
			}
			if point && end {
				app.open_undo();
				let png = render_png(&mut app, 1600, 900);
				std::fs::write(dir.join("test-undo-timeline.png"), png).unwrap();
				let steps = app.session.as_ref().unwrap().timeline();
				assert!(!steps.is_empty(), "seed {seed}: an empty timeline");
				break 'seeds;
			}
		}
	}
	assert!(point, "no point gained in the games played");
	assert!(end, "no showdown ended in the games played");
}

/// Pictures of an answer's preview (`app/aim.rs`): a held card over a target that would die,
/// take damage or change Might, on a wide table and on a phone
/// (`target/gui-shots/aim-*.png`).
#[test]
#[ignore = "slow: plays real decks until each preview comes up"]
fn aim_shots() {
	use crate::riftbound::app::aim;
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
	if !root.join("games/riftbound/data/packs").exists() {
		return;
	}
	let dir = shots_dir();
	let art = root.join("target/art/riftbound-arts.axpak");
	let mut seen = std::collections::BTreeSet::new();
	let pairs = [
		("ogn-251-298", "ogn-265-298"),
		("ogs-021-024", "ogs-023-024"),
		("ogs-017-024", "ogn-257-298"),
	];
	for seed in 0..24u64 {
		let (yours, theirs) = pairs[seed as usize % pairs.len()];
		let mut app = App::new(real_cards(), seed);
		if art.exists()
			&& let Ok(pack) = art::ArtPack::load(&art)
		{
			app.set_art(pack);
		}
		if seed % 2 == 1 {
			app.set_size(420.0, 900.0);
		}
		let decks = (
			find_deck(&app, yours).unwrap(),
			find_deck(&app, theirs).unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		app.react_time = None;
		'game: for _ in 0..150 {
			play_for_human(&mut app, 1);
			app.animate = false;
			app.refresh();
			let (Some(session), Some(board)) = (app.session.as_ref(), app.board.as_ref()) else {
				break;
			};
			if !session.human_turn() {
				continue;
			}
			let mut found = None;
			for element in &board.elements {
				if element.action != Action::Drag {
					continue;
				}
				let rect = board.shown_rect(element, app.list.offset());
				let from = visible_point(board, element, rect, app.list.offset());
				let Some(drag) = app.drag_from(element.key, from) else {
					continue;
				};
				for target in &drag.targets {
					let [item] = target.what.items.as_slice() else {
						continue;
					};
					let Some((_, outcome)) = aim::foresee(session, &item.choices).first().copied()
					else {
						continue;
					};
					let kind = match outcome {
						aim::Outcome {
							leaves: Some(_), ..
						} => "leaves",
						aim::Outcome { might: Some(_), .. } => "might",
						aim::Outcome { damage: 1.., .. } => "damage",
						_ => "state",
					};
					let name = format!("{kind}-{}", if seed % 2 == 1 { "phone" } else { "wide" });
					if !seen.contains(&name) {
						found = Some((name, from, target.rect.center()));
					}
				}
			}
			if let Some((name, from, to)) = found {
				app.pressed(from.x, from.y);
				for step in 1..=8 {
					let t = step as f32 / 8.0;
					app.pointer_moved(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
				}
				let (w, h) = if seed % 2 == 1 {
					(840, 1800)
				} else {
					(1600, 900)
				};
				picture(&mut app, dir.join(format!("aim-{name}.png")), (w, h));
				eprintln!("aim-{name}: seed {seed} {yours} vs {theirs}");
				seen.insert(name);
				break 'game;
			}
		}
	}
	assert!(!seen.is_empty(), "no preview came up");
}
