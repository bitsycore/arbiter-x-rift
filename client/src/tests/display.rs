//! What the table shows: the log's rows, the marks of what is picked, the pool, a payment, the
//! grid of a question's cards, a card's menu, the faces of copies and tokens.

use super::questions::table_of;
use super::*;
use crate::riftbound::session::{LogKind, LogLine, me, them};
use arbiter_x_kernel::{CardId, ObjectId, PlayerId};
use arbiter_x_kernel_rift::cards::Domain;
use arbiter_x_kernel_rift::state::RunePool;
use arbiter_x_kernel_rift::{Decision, Location, TestOverrides};
use board::{PoolPart, Resource};
use skia_safe::{Contains, Rect};
use std::collections::BTreeMap;

const LUCIAN: &str = "rb:sfd-113-221";
const FIORA: &str = "rb:sfd-110-221";
const RUINED_KING: &str = "rb:sfd-178-221";
const GUST_MONK: &str = "rb:ven-101-166";
/// [Deflect].
const VEX: &str = "rb:unl-150-219";
/// "When you play me, give a unit -2 Might this turn".
const BLASTCONE: &str = "rb:ogn-097-298";
/// Two units of the other player to aim at.
const INCINERATE: &str = "rb:ogs-003-024";
/// Its Power is of either of its two domains.
const MOONFALL: &str = "rb:unl-198-219";
/// "Exhaust: [Add] [Mind]".
const SEAL_OF_INSIGHT: &str = "rb:ogn-120-298";

fn cards(ids: &[&str]) -> Vec<CardId> {
	ids.iter().map(|id| CardId::new(*id)).collect()
}

fn of(player: PlayerId, ids: &[&str]) -> BTreeMap<PlayerId, Vec<CardId>> {
	BTreeMap::from([(player, cards(ids))])
}

/// The object of this card on the table or in a trash, else in your hand.
fn object(app: &App, card: &str) -> ObjectId {
	use arbiter_x_kernel_rift::Zone;
	let state = app.session.as_ref().unwrap().game.state();
	let found = |wanted: fn(Zone) -> bool| {
		state
			.objects
			.iter()
			.position(|object| &*object.card.0 == card && wanted(object.zone))
	};
	let at = found(|zone| matches!(zone, Zone::Base(_) | Zone::Trash(_) | Zone::Battlefield(_)))
		.or_else(|| found(|zone| zone == Zone::Hand(me())))
		.unwrap_or_else(|| panic!("no {card}"));
	ObjectId(at as u32)
}

fn pick(app: &mut App, wanted: impl Fn(&Choice) -> bool) {
	let session = app.session.as_mut().unwrap();
	let choice = session
		.legal()
		.into_iter()
		.find(|choice| wanted(choice))
		.unwrap_or_else(|| panic!("not offered: {:?}", session.legal()));
	session.pick(choice, false);
	app.refresh();
}

fn shot(app: &mut App, name: &str) {
	let png = render_png(app, 1600, 900);
	std::fs::write(shots_dir().join(name), png).unwrap();
}

/// The same on a phone; the app is on the wide window again after it.
fn phone_shot(app: &mut App, name: &str) {
	let png = render_png(app, 390, 844);
	std::fs::write(shots_dir().join(name), png).unwrap();
	draw_at(app, 1600, 900);
}

/// The question window covers none of these cards, on a wide table and on a phone.
fn none_covered(app: &mut App, cards: &[ObjectId]) {
	for (width, height) in [(390, 844), (1600, 900)] {
		draw_at(app, width, height);
		let board = app.board.as_ref().unwrap();
		let ask = board.ask.unwrap().rect;
		for id in cards {
			let shown = board.element(Key::Object(*id)).unwrap().rect;
			assert!(!Rect::intersects(&ask, shown), "{width}: {shown:?}");
		}
	}
}

/// The small card of a name in rules text never stays alone at the end of a row.
#[test]
fn a_linked_name_keeps_its_small_card() {
	let painter = paint::Painter::new();
	let text = "Deal 2 to [[Ossian, Merciless]] and then to [[Nella, Victorious]] now";
	for width in 90..420 {
		let laid = painter.rules(text, width as f32, 13.0, theme::ink());
		let mut links = 0;
		for icon in &laid.1 {
			let paint::Icon::Link { thumb, spans, .. } = icon else {
				continue;
			};
			links += 1;
			let first = spans.first().expect("a name");
			assert!(
				first.top < thumb.center_y() && thumb.center_y() < first.bottom,
				"width {width}: {thumb:?} {first:?}"
			);
		}
		assert_eq!(links, 2);
	}
}

/// A log line with several cards takes the rows it needs at one size; each small card stands
/// right before its own name, on its row.
#[test]
fn a_long_log_line_is_not_squeezed() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(LUCIAN, TestOverrides::default());
	let session = app.session.as_mut().unwrap();
	let named = |card: &str| {
		let id = CardId::new(card);
		(session.pool.get(&id).unwrap().name.clone(), id)
	};
	let links = [named(LUCIAN), named(FIORA), named(VEX), named(BLASTCONE)];
	let list: Vec<String> = links
		.iter()
		.map(|(name, _)| format!("{name} [theirs]"))
		.collect();
	let text = format!("You use an ability on {}.", list.join(" and "));
	let said = crate::riftbound::session::linked_line(&text, links.to_vec());
	session.log.push(LogLine {
		text: said.text,
		card: None,
		links: said.links,
		kind: LogKind::Normal,
		mine: Some(true),
	});
	app.refresh();
	shot(&mut app, "display-log.png");
	let index = app.session.as_ref().unwrap().log.len() - 1;
	let row = app
		.panels
		.rect_of(&crate::riftbound::app::pause::Panel::Log(index))
		.unwrap();
	assert!(row.height() >= 48.0, "{row:?}");
	let shown = app.shown_cards.borrow();
	let shown: Vec<_> = shown
		.iter()
		.filter(|(rect, _)| row.contains(rect.center()))
		.collect();
	for (_, card) in &links {
		assert!(shown.iter().any(|(_, seen)| seen == card), "{card:?}");
	}
	for (index, (rect, card)) in shown.iter().enumerate() {
		assert!(rect.left >= row.left && rect.right <= row.right + 0.5);
		for (other, beside) in &shown[index + 1..] {
			let mut rect = *rect;
			assert!(
				card == beside || !rect.intersect(*other),
				"{card:?} over {beside:?}"
			);
		}
	}
}

/// The marks are those of the action asked about: the place a unit was played to is not a
/// pick of its own trigger, whose Cancel appears with its first pick and takes that back only.
#[test]
fn marks_belong_to_the_open_action() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		BLASTCONE,
		TestOverrides {
			hand: of(me(), &[BLASTCONE]),
			base: of(me(), &[LUCIAN]),
			battlefield_units: BTreeMap::from([(0, of(me(), &[FIORA]))]),
			battlefield_controllers: BTreeMap::from([(0, me())]),
			..Default::default()
		},
	);
	let card = object(&app, BLASTCONE);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	let home = Location::Base(me());
	pick(&mut app, |choice| {
		*choice == Choice::Destination { to: home }
	});
	shot(&mut app, "display-place.png");
	phone_shot(&mut app, "display-place-phone.png");
	// Whatever it asks next is another action once the unit is played.
	for _ in 0..6 {
		if matches!(
			app.session.as_ref().unwrap().decision(),
			Some(Decision::ChooseTarget { .. })
		) {
			break;
		}
		let session = app.session.as_mut().unwrap();
		assert!(
			session
				.marks()
				.iter()
				.all(|mark| !matches!(mark, Choice::Target { .. }))
		);
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
		} else {
			let choice = session.legal()[0].clone();
			session.pick(choice, false);
		}
		app.refresh();
	}
	let session = app.session.as_ref().unwrap();
	assert!(
		matches!(session.decision(), Some(Decision::ChooseTarget { .. })),
		"{:?}",
		session.decision()
	);
	assert_eq!(session.marks(), []);
	let board = app.board.as_ref().unwrap();
	assert!(board.picked.is_empty(), "{:?}", board.picked);
	assert!(board.element(Key::BatchCancel).is_none());
	let before = session.game.journal().len();
	let target = object(&app, LUCIAN);
	pick(&mut app, |choice| {
		*choice == Choice::Target { unit: target }
	});
	shot(&mut app, "display-trigger.png");
	let board = app.board.as_ref().unwrap();
	assert_eq!(board.picked, [(Key::Object(target), 0)]);
	assert!(board.element(Key::BatchCancel).is_some());
	click_key(&mut app, Key::BatchCancel);
	let session = app.session.as_ref().unwrap();
	assert_eq!(session.marks(), []);
	// The unit played stays played.
	assert_eq!(session.game.journal().len(), before);
	assert!(matches!(
		session.decision(),
		Some(Decision::ChooseTarget { .. })
	));
}

/// The unit that gets a gear is marked while the rest of the cost is chosen, and the payment
/// names it.
#[test]
fn the_unit_equipped_is_marked_and_named() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		RUINED_KING,
		TestOverrides {
			base: of(me(), &[RUINED_KING, LUCIAN, FIORA]),
			..Default::default()
		},
	);
	let (unit, killed) = (object(&app, LUCIAN), object(&app, FIORA));
	pick(
		&mut app,
		|choice| matches!(choice, Choice::Activate { target: Some(target), .. } if *target == unit),
	);
	assert_eq!(app.board.as_ref().unwrap().picked, [(Key::Object(unit), 0)]);
	shot(&mut app, "display-equip.png");
	pick(&mut app, |choice| {
		*choice == Choice::Target { unit: killed }
	});
	let session = app.session.as_mut().unwrap();
	if session
		.batch
		.as_ref()
		.is_some_and(|batch| batch.held.is_some())
	{
		assert_eq!(session.marks().len(), 2);
		// Taking the unit back gives the whole ability up.
		let journal = session.game.journal().len();
		session.unpick(0);
		assert!(session.batch.is_none());
		assert!(session.game.journal().len() < journal);
		return;
	}
	assert!(app.payment_shown());
	let title = app.payment_title();
	assert!(
		title.starts_with("Equip ") && title.ends_with(&said("→ {sfd-113-221}")),
		"{title}"
	);
	shot(&mut app, "display-equip-pay.png");
	app.session.as_mut().unwrap().unpick(0);
	let session = app.session.as_ref().unwrap();
	assert!(session.batch.is_none());
	assert!(matches!(session.decision(), Some(Decision::MainAction)));
}

/// A payment aimed at [Deflect] says what of the Power is for it, and the prompt shows the
/// card paid for.
#[test]
fn a_payment_says_what_deflect_adds() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		INCINERATE,
		TestOverrides {
			hand: of(me(), &[INCINERATE]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[VEX]))]),
			..Default::default()
		},
	);
	let card = object(&app, INCINERATE);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	let vex = object(&app, VEX);
	pick(&mut app, |choice| *choice == Choice::Target { unit: vex });
	assert!(app.payment_shown());
	let session = app.session.as_ref().unwrap();
	let Some(Decision::PayPower { power, .. }) = session.decision() else {
		panic!("nothing to pay");
	};
	assert_eq!(
		app.payment_deflect(power).as_deref(),
		Some("Deflect adds 1 Power")
	);
	let board = app.board.as_ref().unwrap();
	assert_eq!(
		app.prompt_card(session, board),
		Some(CardId::new(INCINERATE))
	);
	shot(&mut app, "display-deflect.png");
}

/// Two domains: the card's own Power is drawn in both.
#[test]
fn a_cost_of_two_domains_shows_both() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		MOONFALL,
		TestOverrides {
			hand: of(me(), &[MOONFALL]),
			battlefield_controllers: BTreeMap::from([(0, me()), (1, them())]),
			battlefield_units: BTreeMap::from([
				(0, of(me(), &[LUCIAN])),
				(1, of(them(), &[FIORA])),
			]),
			..Default::default()
		},
	);
	let card = object(&app, MOONFALL);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..6 {
		if app.payment_shown() {
			break;
		}
		let session = app.session.as_mut().unwrap();
		let choice = session.legal()[0].clone();
		session.pick(choice, false);
		app.refresh();
	}
	assert!(app.payment_shown());
	shot(&mut app, "display-two-domains.png");
}

/// What an ability adds is drawn with its symbol, not as "[Mind]".
#[test]
fn a_payment_draws_what_a_seal_adds() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		MOONFALL,
		TestOverrides {
			hand: of(me(), &[MOONFALL]),
			base: of(me(), &[SEAL_OF_INSIGHT]),
			battlefield_controllers: BTreeMap::from([(0, me()), (1, them())]),
			battlefield_units: BTreeMap::from([
				(0, of(me(), &[LUCIAN])),
				(1, of(them(), &[FIORA])),
			]),
			..Default::default()
		},
	);
	let card = object(&app, MOONFALL);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..6 {
		if app.payment_shown() {
			break;
		}
		let session = app.session.as_mut().unwrap();
		let choice = session.legal()[0].clone();
		session.pick(choice, false);
		app.refresh();
	}
	assert!(app.payment_shown());
	let png = render_png(&mut app, 1600, 900);
	std::fs::write(shots_dir().join("display-seal.png"), &png).unwrap();
	let (rows, _) = app.payment_rects_for_test();
	let (_, button) = rows.into_iter().find(|(pay, _)| !pay).expect("the seal");
	let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
	let mut surface = surfaces::raster_n32_premul((1600, 900)).unwrap();
	surface.canvas().draw_image(&image, (0, 0), None);
	let pixels = surface.peek_pixels().unwrap();
	// The line under the name: its words are grey, only a symbol has a color.
	let top = button.center_y() as i32;
	let colored = (top + 2..top + 19)
		.flat_map(|y| (button.left as i32 - 350..button.left as i32 - 12).map(move |x| (x, y)))
		.map(|at| pixels.get_color(at))
		.filter(|color| i32::from(color.b()) - i32::from(color.r()) > 80)
		.count();
	assert!(colored > 20, "{colored} colored pixels");
}

/// Everything in a pool is said: each domain by its rune, and what pays for some cards only
/// with a word.
#[test]
fn the_pool_says_all_it_holds() {
	let part = |amount, what, only| PoolPart { amount, what, only };
	let pool = RunePool {
		energy: 2,
		power: BTreeMap::from([(Domain::Order, 1), (Domain::Calm, 0)]),
		any: 1,
		spell_energy: 1,
		spell_any: 2,
		gear_any: 1,
		showdown_energy: 3,
		unit_gear_any: 1,
		unit_energy: 2,
	};
	let any = Resource::Power(None);
	let parts = board::pool_parts(&pool);
	assert_eq!(
		parts,
		[
			part(2, Resource::Energy, None),
			part(1, Resource::Power(Some(Domain::Order)), None),
			part(1, any, None),
			part(1, Resource::Energy, Some("spells")),
			part(2, any, Some("spells")),
			part(1, any, Some("gear")),
			part(1, any, Some("units, gear")),
			part(2, Resource::Energy, Some("units")),
			part(3, Resource::Energy, Some("showdown")),
		]
	);
	assert_eq!(board::pool_parts(&RunePool::default()), []);
	// It takes the room it needs, never more than it is given.
	let painter = paint::Painter::new();
	assert!(paint::pool_width(&painter, &parts[..2], 500.0) < 80.0);
	assert_eq!(paint::pool_width(&painter, &parts, 120.0), 120.0);
}

/// A question that lists cards of both players says whose each one is.
#[test]
fn a_grid_of_both_trashes_says_whose_cards() {
	if !packs().exists() {
		return;
	}
	let mut trash = of(me(), &[LUCIAN, INCINERATE]);
	trash.extend(of(them(), &[FIORA, VEX]));
	let mut app = table_of(
		GUST_MONK,
		TestOverrides {
			hand: of(me(), &[GUST_MONK]),
			trash,
			..Default::default()
		},
	);
	let card = object(&app, GUST_MONK);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..12 {
		if !app.board.as_ref().unwrap().sides.is_empty() {
			break;
		}
		let session = app.session.as_mut().unwrap();
		if !session.human_turn() {
			app.tick();
			app.refresh();
			continue;
		}
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
		} else {
			let choice = session
				.legal()
				.into_iter()
				.find(|choice| *choice != Choice::CancelPlay)
				.unwrap();
			session.pick(choice, false);
		}
		app.refresh();
	}
	let sides = &app.board.as_ref().unwrap().sides;
	assert!(sides.iter().any(|(_, yours)| *yours), "{sides:?}");
	assert!(sides.iter().any(|(_, yours)| !*yours), "{sides:?}");
	shot(&mut app, "display-grid.png");
	phone_shot(&mut app, "display-grid-phone.png");
}

/// A card's menu gives each row the height of its text, however long, and a refused row the
/// menu's ground.
#[test]
fn a_menu_row_is_as_high_as_its_text() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::app::PopupItem;
	let mut app = table_of(
		LUCIAN,
		TestOverrides {
			base: of(me(), &[LUCIAN]),
			..Default::default()
		},
	);
	let row = |label: &str, note: Option<&str>| PopupItem {
		label: label.into(),
		note: note.map(str::to_string),
		..PopupItem::default()
	};
	let long = "{2}[Order], Exhaust: Swap places with a friendly unit, then you may attach one of \
	            its Equipment to it, and give each other friendly unit there [Assault 2] this turn";
	let items = vec![
		row("{1}, Exhaust: Draw 1", None),
		row(long, None),
		row(long, Some("Used this turn")),
		row(
			"{4}, Exhaust: Play a ready 3 Might [[Ossian, Merciless]] with [Temporary] to your base",
			None,
		),
	];
	let card = Key::Object(object(&app, LUCIAN));
	let card = app.board.as_ref().unwrap().element(card).unwrap().rect;
	let menu = app.menu_beside(card, items);
	let rows: Vec<_> = menu.rows(app.width, app.height).collect();
	for (row, item) in rows.iter().zip(&menu.items) {
		let (laid, _) = app.menu_row(item, row.width(), theme::ink());
		assert!(laid.0.height() <= row.height(), "{}", item.label);
	}
	assert!(rows[1].height() > rows[0].height());
	assert!(rows[2].height() > rows[1].height(), "its note takes room");
	app.popup = Some(menu);
	app.pointer_moved(rows[3].center_x(), rows[3].center_y());
	shot(&mut app, "display-menu.png");
}

/// Every keyword's tag leaves the same room around its word, whatever its letters.
#[test]
fn keyword_tags_have_the_same_padding() {
	let app = test_app(1);
	let size = 14.0;
	let room = |word: &str, pointed: bool| {
		let word_w = app
			.painter
			.width(&word.to_uppercase(), size * 0.92, crate::text::Face::Bold);
		paint::tag_box(&app.painter, word, size, pointed).0 - word_w
	};
	let first = room("Temporary", false);
	assert!(first > size);
	for word in ["Tank", "Assault 2", "Deathknell", "Action", "Hidden"] {
		assert!((room(word, false) - first).abs() < 0.01, "{word}");
		assert!(room(word, true) > first, "{word}: its point takes room");
	}
}

/// The small card beside a name in a text has no mark on it: a Might disc would cover it.
#[test]
fn a_tiny_card_is_its_art_alone() {
	let app = test_app(1);
	let session = app.session.as_ref().unwrap();
	let mut card = session
		.pool
		.iter()
		.find(|card| card.might.is_some())
		.unwrap()
		.clone();
	let mut drawn = |might| {
		card.might = might;
		let mut surface = skia_safe::surfaces::raster_n32_premul((40, 40)).unwrap();
		let rect = Rect::from_xywh(10.0, 10.0, 13.0, 18.0);
		app.painter.link_card(surface.canvas(), rect, &card);
		surface
			.image_snapshot()
			.peek_pixels()
			.unwrap()
			.bytes()
			.unwrap()
			.to_vec()
	};
	assert!(drawn(Some(3)) == drawn(None));
}

/// A copy shows the card it is a copy of; a token with rules says them.
#[test]
fn copies_and_tokens_show_what_they_are() {
	if !packs().exists() {
		return;
	}
	let app = table_of(
		LUCIAN,
		TestOverrides {
			base: of(me(), &[LUCIAN]),
			..Default::default()
		},
	);
	let session = app.session.as_ref().unwrap();
	let view = session.view();
	let mut lucian = view.find(object(&app, LUCIAN)).unwrap().clone();
	let name = |view: &arbiter_x_kernel_rift::view::CardView| {
		board::face_of(&session.pool, view).unwrap().name.clone()
	};
	assert_eq!(name(&lucian), said("{sfd-113-221}"));
	lucian.copy_of = Some(CardId::new(FIORA));
	assert_ne!(name(&lucian), said("{sfd-113-221}"));
	let bomb = arbiter_x_kernel_rift::cards::TokenSpec::bomb();
	let card = bomb.card();
	let text = paint::face_text(&card).unwrap().into_owned();
	assert!(text.starts_with("[Deploy]\n"), "{text}");
	assert!(text.len() > 30, "{text}");
	let recruit = arbiter_x_kernel_rift::cards::TokenSpec {
		name: "Recruit".into(),
		keywords: Vec::new(),
		triggers: Vec::new(),
		..bomb
	};
	let card = recruit.card();
	assert_eq!(paint::face_text(&card).as_deref(), Some("Recruit token"));
}

/// A battlefield chosen as the destination wears its chip in its header, clear of the cards.
#[test]
fn a_battlefield_picked_is_marked_in_its_header() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		BLASTCONE,
		TestOverrides {
			hand: of(me(), &[BLASTCONE]),
			battlefield_units: BTreeMap::from([(0, of(me(), &[FIORA, LUCIAN]))]),
			battlefield_controllers: BTreeMap::from([(0, me())]),
			..Default::default()
		},
	);
	let card = object(&app, BLASTCONE);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	let to = Location::Battlefield(0);
	pick(&mut app, |choice| *choice == Choice::Destination { to });
	let key = Key::Place(to);
	assert_eq!(app.board.as_ref().unwrap().picked, [(key, 0)]);
	shot(&mut app, "display-battlefield.png");
	phone_shot(&mut app, "display-battlefield-phone.png");
	// Ivory where the chip is, at the header's right end.
	let place = app.board.as_ref().unwrap().element(key).unwrap().rect;
	let png = render_png(&mut app, 1600, 900);
	let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
	let mut surface = surfaces::raster_n32_premul((1600, 900)).unwrap();
	surface.canvas().draw_image(&image, (0, 0), None);
	let color = surface.peek_pixels().unwrap().get_color((
		(place.right - 21.0) as i32,
		(place.top + crate::riftbound::sizes::MAT_HEADER_H / 2.0 - 6.0) as i32,
	));
	assert!(color.r() > 200 && color.g() > 200, "{color:?}");
}

// ==================
// MARK: What a question shows
// ==================

const ASHE: &str = "rb:unl-169-219";
const INNOVATOR: &str = "rb:rad-105-167";
const CORSAIR: &str = "rb:ogn-130-298";
const SPRITE_BURST: &str = "rb:unl-069-219";
const SCORCHED_EARTH: &str = "rb:rad-006-167";
const HEIMERDINGER: &str = "rb:rad-132-167";
const ROYAL_GUARD: &str = "rb:sfd-157-221";
const FIORA_WORTHY: &str = "rb:sfd-180-221";
const FALLEN_FELINE: &str = "rb:ven-132-166";
const UNDYING_LOYALTY: &str = "rb:unl-168-219";
const CLAIRVOYANCE: &str = "rb:ven-056-166";
const IVERN: &str = "rb:unl-195-219";
const BLOOD_RUSH: &str = "rb:sfd-003-221";
const ACCELERATION_GATE: &str = "rb:ven-150-166";
const PRIMORDIAL_ROAR: &str = "rb:rad-082-167";
const VOID_ASSAULT: &str = "rb:unl-202-219";
const SHADOWS: &str = "rb:ven-103-166";
const ENTOURAGE: &str = "rb:sfd-039-221";
const HOURGLASS: &str = "rb:ogn-077-298";
const JUDGMENT: &str = "rb:ogn-244-298";
const ICATHIAN_RAIN: &str = "rb:ogn-248-298";
const PORO: &str = "rb:ogn-171-298";
const MERCHANT: &str = "rb:ogn-185-298";
const GAREN: &str = "rb:ogs-007-024";
const JINX: &str = "rb:ogn-030-298";
/// "Give a unit +3 Might this turn."
const CALL_TO_GLORY: &str = "rb:ogn-207-298";
/// "Deal 3 to all units in bases."
const AVALANCHE: &str = "rb:rad-079-167";
const RAGING_SOUL: &str = "rb:ogn-019-298";

/// Plays on, the first answer at each question, until `stop`.
fn until(app: &mut App, stop: impl Fn(&App) -> bool) {
	let since = std::time::Instant::now();
	let mut answers = 0;
	while answers < 60 && since.elapsed().as_secs() < 20 {
		if stop(app) {
			return;
		}
		let session = app.session.as_mut().unwrap();
		if !session.human_turn() {
			// The bot thinks beside the table.
			app.tick();
			std::thread::sleep(std::time::Duration::from_millis(5));
			app.refresh();
			continue;
		}
		answers += 1;
		let held = session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some());
		if held {
			session.confirm();
		} else {
			let choice = session
				.legal()
				.into_iter()
				.find(|choice| *choice != Choice::CancelPlay)
				.unwrap();
			session.pick(choice, false);
		}
		app.refresh();
	}
	let session = app.session.as_ref().unwrap();
	panic!("never came: {:?}", session.decision());
}

/// The question that waits, or what the game waits for.
fn asked(app: &App) -> Option<&Decision> {
	app.session
		.as_ref()
		.filter(|session| session.human_turn())?
		.decision()
}

/// Plays this card of your hand.
fn play(app: &mut App, card: &str) {
	let session = app.session.as_ref().unwrap();
	let hand = &session.view().players[&me().to_string()].hand.cards;
	let card = hand.iter().find(|held| &*held.card.0 == card).unwrap().id;
	pick(app, |choice| *choice == Choice::Play { card });
}

/// Pictures of the table as it is, wide and on a phone.
fn both_shots(app: &mut App, name: &str) {
	phone_shot(app, &format!("r2-{name}-phone.png"));
	shot(app, &format!("r2-{name}.png"));
}

/// A card revealed to be chosen is large, whole and on its panel, not a face at the edge.
#[test]
fn a_revealed_card_is_chosen_large() {
	if !packs().exists() {
		return;
	}
	let hands = of(me(), &[ASHE])
		.into_iter()
		.chain(of(them(), &[LUCIAN, FIORA, VEX, PORO, GAREN]))
		.collect();
	let mut app = table_of(
		ASHE,
		TestOverrides {
			hand: hands,
			..Default::default()
		},
	);
	play(&mut app, ASHE);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::Dig { .. }))
			|| app.session.as_ref().unwrap().legal().iter().any(
				|choice| matches!(choice, Choice::Target { unit } if *unit == object_in_their_hand(app)),
			)
	});
	both_shots(&mut app, "revealed");
	for (width, height) in [(1600, 900), (390, 844)] {
		draw_at(&mut app, width, height);
		let board = app.board.as_ref().unwrap();
		let shown: Vec<Rect> = board
			.elements
			.iter()
			.filter(|element| element.actionable() && element.card_view().is_some())
			.map(|element| element.rect)
			.collect();
		assert!(!shown.is_empty());
		for rect in shown {
			assert!(rect.top > 40.0 && rect.width() > 70.0, "{width}: {rect:?}");
		}
	}
}

fn object_in_their_hand(app: &App) -> ObjectId {
	let state = app.session.as_ref().unwrap().game.state();
	let at = state
		.objects
		.iter()
		.position(|object| object.zone == arbiter_x_kernel_rift::Zone::Hand(them()))
		.unwrap_or_default();
	ObjectId(at as u32)
}

/// A row with too many cards closes its gaps, then shrinks them, before any covers another.
#[test]
fn a_crowded_battlefield_shows_every_card() {
	if !packs().exists() {
		return;
	}
	let crowd = [JINX, LUCIAN, FIORA, VEX, GAREN, PORO];
	let mut app = table_of(
		CORSAIR,
		TestOverrides {
			hand: of(me(), &[INCINERATE]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &crowd))]),
			..Default::default()
		},
	);
	draw_at(&mut app, 1600, 900);
	let board = app.board.as_ref().unwrap();
	let mut row: Vec<Rect> = crowd
		.iter()
		.map(|card| board.element(Key::Object(object(&app, card))).unwrap().rect)
		.collect();
	row.sort_by(|a, b| a.left.total_cmp(&b.left));
	for pair in row.windows(2) {
		assert!(pair[0].right <= pair[1].left + 0.1, "{pair:?}");
	}
	assert!(row[0].width() >= 56.0, "its name and Might show: {row:?}");
	both_shots(&mut app, "crowded");
}

/// A place a second token may go to as well is open: its ring is the answer's.
#[test]
fn a_place_that_answers_again_is_open() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		SPRITE_BURST,
		TestOverrides {
			hand: of(me(), &[SPRITE_BURST]),
			battlefield_controllers: BTreeMap::from([(0, me())]),
			battlefield_units: BTreeMap::from([(0, of(me(), &[PORO]))]),
			..Default::default()
		},
	);
	play(&mut app, SPRITE_BURST);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::ChooseDestination { .. }))
	});
	let home = Location::Base(me());
	pick(&mut app, |choice| {
		*choice == Choice::Destination { to: home }
	});
	assert!(matches!(
		asked(&app),
		Some(Decision::ChooseDestination { .. })
	));
	both_shots(&mut app, "second-token");
	let board = app.board.as_ref().unwrap();
	assert!(board.picked.is_empty(), "{:?}", board.picked);
	assert!(board.element(Key::Place(home)).unwrap().actionable());
	// Picked for the last one, it is held: marked until it is sent or taken back.
	pick(&mut app, |choice| {
		*choice == Choice::Destination { to: home }
	});
	let board = app.board.as_ref().unwrap();
	assert_eq!(
		board.picked.first().map(|(key, _)| *key),
		Some(Key::Place(home))
	);
}

/// A point dealt by a click on a unit counts in the split's window: its row, what still
/// kills it, and the plan made before.
#[test]
fn a_click_counts_in_the_split() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		SCORCHED_EARTH,
		TestOverrides {
			hand: of(me(), &[SCORCHED_EARTH]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[JINX, LUCIAN, PORO]))]),
			..Default::default()
		},
	);
	play(&mut app, SCORCHED_EARTH);
	until(&mut app, App::damage_shown);
	let (jinx, poro) = (object(&app, JINX), object(&app, PORO));
	let row_of = |app: &App, unit: ObjectId| {
		let (_, rows) = app.damage_plan_for_test();
		rows.iter().position(|(row, _)| *row == unit).unwrap()
	};
	// Two points planned on the Poro, by its Lethal.
	let (_, _, hits) = app.damage_rects_for_test();
	let lethal = hits[row_of(&app, poro) * 4 + 3].center();
	click(&mut app, lethal.x, lethal.y);
	assert_eq!(app.damage_plan_for_test().0, [(poro, 2)]);
	// One dealt to a unit by a click on it.
	click_key(&mut app, Key::Object(jinx));
	app.pointer_moved(800.0, 420.0);
	let (plan, rows) = app.damage_plan_for_test();
	assert_eq!(plan, [(poro, 2)], "the plan stays");
	assert_eq!(rows[row_of(&app, jinx)].1, 3, "three more kill her");
	both_shots(&mut app, "split");
	// Her Lethal gives only the three left: not one is wasted.
	pick(&mut app, |choice| *choice == Choice::Target { unit: jinx });
	assert_eq!(app.damage_plan_for_test().0, [(poro, 2)]);
	pick(&mut app, |choice| *choice == Choice::Target { unit: jinx });
	let left = app.damage_plan_for_test().0;
	assert_eq!(left, [(poro, 2)], "what is left is what was planned");
}

/// "To that same location instead": the place and the card whose token it is are lit, not
/// only the unit that asks.
#[test]
fn the_place_of_a_replaced_token_is_marked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		HEIMERDINGER,
		TestOverrides {
			hand: of(me(), &[ROYAL_GUARD]),
			battlefield_controllers: BTreeMap::from([(0, me())]),
			battlefield_units: BTreeMap::from([(0, of(me(), &[HEIMERDINGER]))]),
			..Default::default()
		},
	);
	play(&mut app, ROYAL_GUARD);
	let home = Location::Base(me());
	until(&mut app, |app| {
		let session = app.session.as_ref().unwrap();
		arbiter_x_kernel_rift::open_token_instead(&session.pool, session.game.state()).is_some()
	});
	let guard = object(&app, ROYAL_GUARD);
	let keys: Vec<Key> = app
		.board
		.as_ref()
		.unwrap()
		.subjects
		.iter()
		.map(|subject| subject.key)
		.collect();
	assert_eq!(keys, [Key::Object(guard), Key::Place(home)]);
	both_shots(&mut app, "mech");
}

/// What the question is about, as the board has it.
fn subjects(app: &App) -> Vec<(Key, Option<&'static str>)> {
	let board = app.board.as_ref().unwrap();
	board
		.subjects
		.iter()
		.map(|subject| (subject.key, subject.word))
		.collect()
}

/// "Ready it": the unit it is, not the source.
#[test]
fn the_unit_an_ability_is_about_is_marked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		CALL_TO_GLORY,
		TestOverrides {
			hand: of(me(), &[CALL_TO_GLORY]),
			base: of(me(), &[FIORA_WORTHY, MERCHANT]),
			..Default::default()
		},
	);
	let (merchant, fiora) = (object(&app, MERCHANT), object(&app, FIORA_WORTHY));
	play(&mut app, CALL_TO_GLORY);
	pick(&mut app, |choice| {
		*choice == Choice::Target { unit: merchant }
	});
	until(
		&mut app,
		|app| matches!(asked(app), Some(Decision::UseAbility { source, .. }) if *source == fiora),
	);
	assert_eq!(subjects(&app), [(Key::Object(merchant), None)]);
	both_shots(&mut app, "ready-it");
}

/// A card chosen in a trash is under its top card: the payment names it.
#[test]
fn a_payment_names_the_card_chosen_in_a_trash() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		UNDYING_LOYALTY,
		TestOverrides {
			hand: of(me(), &[UNDYING_LOYALTY]),
			trash: of(me(), &[PORO, GAREN]),
			..Default::default()
		},
	);
	play(&mut app, UNDYING_LOYALTY);
	until(&mut app, App::payment_shown);
	assert_eq!(
		app.payment_title(),
		said("Pay for {unl-168-219} → {ogn-171-298}")
	);
	both_shots(&mut app, "from-trash");
}

/// "[Predict 5]": the five cards show from the first question, the one asked about ringed and
/// those kept named, none under the window.
#[test]
fn a_predict_shows_every_card_looked_at() {
	if !packs().exists() {
		return;
	}
	let top = [GAREN, PORO, JINX, MERCHANT, VEX, LUCIAN, FIORA];
	let mut app = table_of(
		CLAIRVOYANCE,
		TestOverrides {
			hand: of(me(), &[CLAIRVOYANCE]),
			deck_top: of(me(), &top),
			..Default::default()
		},
	);
	play(&mut app, CLAIRVOYANCE);
	let mut before = Vec::new();
	for kept in 0..3 {
		until(&mut app, |app| {
			matches!(asked(app), Some(Decision::Predict { .. }))
		});
		let Some(Decision::Predict { card }) = asked(&app).cloned() else {
			unreachable!()
		};
		let looked_at = board::subject::looked_at(app.session.as_ref().unwrap());
		assert_eq!(looked_at.len(), 5);
		none_covered(&mut app, &looked_at);
		assert_eq!(subjects(&app).len(), kept + 1);
		assert_eq!(subjects(&app)[kept], (Key::Object(card), None));
		assert!(before.is_empty() || before == looked_at, "none moves");
		before = looked_at;
		if kept == 0 || kept == 2 {
			both_shots(&mut app, &format!("predict-{kept}"));
		}
		pick(&mut app, |choice| *choice == Choice::KeepOnTop);
	}
}

/// "Replace that battlefield": the battlefield held is ringed.
#[test]
fn the_battlefield_an_ability_is_about_is_marked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		IVERN,
		TestOverrides {
			battlefield_controllers: BTreeMap::from([(1, me())]),
			battlefield_units: BTreeMap::from([(1, of(me(), &[PORO]))]),
			..Default::default()
		},
	);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::UseAbility { .. })) && !subjects(app).is_empty()
	});
	let field = Key::Place(Location::Battlefield(1));
	assert_eq!(subjects(&app), [(field, None)]);
	both_shots(&mut app, "that-battlefield");
}

/// Several units die and one may be saved: the others are named by their mark.
#[test]
fn the_other_dying_units_are_marked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		AVALANCHE,
		TestOverrides {
			hand: of(me(), &[AVALANCHE]),
			base: of(me(), &[HOURGLASS, MERCHANT, PORO]),
			..Default::default()
		},
	);
	play(&mut app, AVALANCHE);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::UseReplacement { .. }))
	});
	let about = subjects(&app);
	assert!(
		matches!(about[..], [(Key::Object(_), Some("Dying"))]),
		"{about:?}"
	);
	both_shots(&mut app, "dying");
}

/// "Each player chooses 2 units": the one kept already says so.
#[test]
fn the_units_kept_are_marked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		JUDGMENT,
		TestOverrides {
			hand: of(me(), &[JUDGMENT]),
			base: of(me(), &[MERCHANT, PORO, GAREN]),
			..Default::default()
		},
	);
	play(&mut app, JUDGMENT);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::ChooseTarget { .. })) && !subjects(app).is_empty()
	});
	assert!(matches!(
		subjects(&app)[..],
		[(Key::Object(_), Some("Kept"))]
	));
	both_shots(&mut app, "kept");
}

/// Each unit a spell moves has an arrow to its place, and a place that was the only one is
/// marked as one chosen.
#[test]
fn moved_units_point_at_their_places() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		MOONFALL,
		TestOverrides {
			hand: of(me(), &[MOONFALL]),
			battlefield_controllers: BTreeMap::from([(1, me())]),
			battlefield_units: BTreeMap::from([(1, of(me(), &[PORO]))]),
			base: of(them(), &[JINX]),
			..Default::default()
		},
	);
	let jinx = object(&app, JINX);
	play(&mut app, MOONFALL);
	until(&mut app, |app| {
		!app.board.as_ref().unwrap().moved.is_empty()
	});
	let to = Location::Battlefield(1);
	let board = app.board.as_ref().unwrap();
	assert!(
		board.picked.iter().any(|(key, _)| *key == Key::Place(to)),
		"{:?}",
		board.picked
	);
	assert_eq!(board.moved, [board::Moved { unit: jinx, to }]);
	both_shots(&mut app, "moved");
	let mut app = table_of(
		VOID_ASSAULT,
		TestOverrides {
			hand: of(me(), &[VOID_ASSAULT]),
			base: of(me(), &[MERCHANT])
				.into_iter()
				.chain(of(them(), &[JINX]))
				.collect(),
			..Default::default()
		},
	);
	play(&mut app, VOID_ASSAULT);
	until(&mut app, |app| app.board.as_ref().unwrap().moved.len() == 2);
	both_shots(&mut app, "moved-two");
}

/// A card shown off or given as a cost says so, and the target is the only one "picked".
#[test]
fn a_card_shown_off_is_no_target() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		PRIMORDIAL_ROAR,
		TestOverrides {
			hand: of(me(), &[PRIMORDIAL_ROAR]),
			base: of(me(), &[GAREN])
				.into_iter()
				.chain(of(them(), &[JINX]))
				.collect(),
			..Default::default()
		},
	);
	let (garen, jinx) = (object(&app, GAREN), object(&app, JINX));
	play(&mut app, PRIMORDIAL_ROAR);
	pick(&mut app, |choice| *choice == Choice::Target { unit: jinx });
	pick(&mut app, |choice| *choice == Choice::Target { unit: garen });
	until(&mut app, |app| {
		!app.board.as_ref().unwrap().roles.is_empty()
	});
	let roles = &app.board.as_ref().unwrap().roles;
	assert_eq!(*roles, [(Key::Object(garen), "Shown off")]);
	both_shots(&mut app, "shown-off");
}

/// The window stands where it covers no unit that answers, beside them when it must.
#[test]
fn the_window_leaves_every_answer_in_sight() {
	if !packs().exists() {
		return;
	}
	let mut laid = Vec::new();
	laid.push((
		ACCELERATION_GATE,
		"gate",
		TestOverrides {
			hand: of(me(), &[ACCELERATION_GATE]),
			base: of(me(), &[MERCHANT])
				.into_iter()
				.chain(of(them(), &[JINX, GAREN]))
				.collect(),
			battlefield_controllers: BTreeMap::from([(0, them()), (1, me())]),
			battlefield_units: BTreeMap::from([
				(0, of(them(), &[LUCIAN, VEX])),
				(1, of(me(), &[PORO])),
			]),
			..Default::default()
		},
	));
	laid.push((
		ICATHIAN_RAIN,
		"rain",
		TestOverrides {
			hand: of(me(), &[ICATHIAN_RAIN]),
			runes: BTreeMap::from([(me(), 12)]),
			base: of(me(), &[MERCHANT])
				.into_iter()
				.chain(of(them(), &[JINX, GAREN, FIORA]))
				.collect(),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[LUCIAN, VEX]))]),
			..Default::default()
		},
	));
	for (card, name, overrides) in laid {
		let mut app = table_of(card, overrides);
		play(&mut app, card);
		until(&mut app, |app| {
			let session = app.session.as_ref().unwrap();
			session.human_turn()
				&& session
					.legal()
					.iter()
					.any(|choice| matches!(choice, Choice::Target { .. }))
		});
		both_shots(&mut app, name);
		let board = app.board.as_ref().unwrap();
		let mut window = board.ask.unwrap().rect;
		for element in &board.elements {
			if matches!(element.key, Key::Object(_))
				&& matches!(element.action, board::Action::Choices(_))
			{
				assert!(
					!window.intersect(element.rect),
					"{name}: {:?}",
					element.rect
				);
				window = board.ask.unwrap().rect;
			}
		}
	}
}

/// Cards that are all theirs say so in the grid; a rune's word leaves its symbol in sight.
#[test]
fn a_grid_says_whose_cards_are_theirs() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		SHADOWS,
		TestOverrides {
			hand: of(me(), &[SHADOWS]),
			trash: of(them(), &[FIORA, VEX]),
			..Default::default()
		},
	);
	play(&mut app, SHADOWS);
	until(&mut app, |app| {
		!app.board.as_ref().unwrap().sides.is_empty()
	});
	assert!(
		app.board
			.as_ref()
			.unwrap()
			.sides
			.iter()
			.all(|(_, yours)| !yours)
	);
	both_shots(&mut app, "theirs");
	let mut app = table_of(
		ACCELERATION_GATE,
		TestOverrides {
			hand: of(me(), &[ACCELERATION_GATE]),
			runes: BTreeMap::from([(me(), 10), (them(), 3)]),
			..Default::default()
		},
	);
	play(&mut app, ACCELERATION_GATE);
	until(&mut app, |app| {
		!app.board.as_ref().unwrap().sides.is_empty()
	});
	both_shots(&mut app, "runes");
}

/// A player chosen for their legend: the legend answers as the plate does.
#[test]
fn a_legend_answers_for_its_player() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		ENTOURAGE,
		TestOverrides {
			hand: of(me(), &[ENTOURAGE]),
			..Default::default()
		},
	);
	play(&mut app, ENTOURAGE);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::ChoosePlayer { .. }))
	});
	let board = app.board.as_ref().unwrap();
	for player in [me(), them()] {
		let legend = board.view.players[&player.to_string()].legend.cards[0].id;
		assert_eq!(
			board.element(Key::Object(legend)).unwrap().action,
			board.element(Key::Hero(player)).unwrap().action
		);
	}
	both_shots(&mut app, "legends");
}

/// A card's state pill lies over the ring of its mark, whole.
#[test]
fn a_state_pill_is_over_the_ring() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		BLOOD_RUSH,
		TestOverrides {
			hand: of(me(), &[BLOOD_RUSH, BLOOD_RUSH]),
			base: of(me(), &[RAGING_SOUL, JINX]),
			..Default::default()
		},
	);
	let unit = object(&app, RAGING_SOUL);
	play(&mut app, BLOOD_RUSH);
	pick(&mut app, |choice| *choice == Choice::Target { unit });
	let given = |app: &App| {
		let view = app.session.as_ref().unwrap().view();
		!view.find(unit).unwrap().turn_keywords.is_empty()
	};
	until(&mut app, |app| {
		given(app) && matches!(asked(app), Some(Decision::MainAction))
	});
	play(&mut app, BLOOD_RUSH);
	pick(&mut app, |choice| *choice == Choice::Target { unit });
	both_shots(&mut app, "pill");
}

/// The names a spell may be are searched: the field keeps the rows that hold what is typed.
#[test]
fn a_long_list_of_names_is_searched() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		FALLEN_FELINE,
		TestOverrides {
			hand: of(me(), &[FALLEN_FELINE]),
			..Default::default()
		},
	);
	play(&mut app, FALLEN_FELINE);
	until(&mut app, |app| app.ask_search.is_some());
	draw_at(&mut app, 1600, 900);
	let rows = |app: &App| {
		let board = app.board.as_ref().unwrap();
		board
			.elements
			.iter()
			.filter(|element| element.listed())
			.count()
	};
	let all = rows(&app);
	assert!(all > 100, "{all}");
	assert!(app.wants_text());
	let window = app.board.as_ref().unwrap().ask.unwrap().rect;
	app.text("rain");
	both_shots(&mut app, "search");
	assert!((1..10).contains(&rows(&app)), "{}", rows(&app));
	assert_eq!(app.board.as_ref().unwrap().ask.unwrap().rect, window);
	app.text(" of");
	app.edit_key(arbiter_x_kit::edit::EditKey::Backspace, false);
	app.edit_key(arbiter_x_kit::edit::EditKey::Backspace, false);
	app.edit_key(arbiter_x_kit::edit::EditKey::Backspace, false);
	app.text("");
	app.edit_key(arbiter_x_kit::edit::EditKey::Home, false);
	app.text("icathian ");
	assert_eq!(rows(&app), 1);
	app.enter_text();
	until(&mut app, |app| {
		let view = app.session.as_ref().unwrap().view();
		view.find(object(app, FALLEN_FELINE))
			.is_some_and(|card| card.named.is_some())
			&& app.session.as_ref().unwrap().human_turn()
			&& app.ask_search.is_none()
	});
	assert!(!app.wants_text());
	both_shots(&mut app, "named");
}

/// A symbol on an answer's button is drawn: the label never shows its brackets.
#[test]
fn a_label_knows_its_symbols() {
	assert!(paint::has_symbols("Pay [Chaos] to draw a card"));
	assert!(paint::has_symbols("Pay {1} to add [Rainbow]"));
	assert!(paint::has_symbols("Give me [Assault 2] this turn"));
	assert!(!paint::has_symbols(
		"Target → Ossian, Merciless [yours] at your base"
	));
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		INNOVATOR,
		TestOverrides {
			hand: of(me(), &[PORO]),
			battlefield_controllers: BTreeMap::from([(0, me())]),
			base: of(me(), &[INNOVATOR]),
			..Default::default()
		},
	);
	let to = Location::Battlefield(0);
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::MainAction))
	});
	pick(&mut app, |choice| *choice == Choice::StartMove { to });
	until(&mut app, |app| {
		matches!(asked(app), Some(Decision::ChooseMode { .. }))
	});
	both_shots(&mut app, "symbols");
}
