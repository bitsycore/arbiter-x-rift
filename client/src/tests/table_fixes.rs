//! What acting on the table does with real cards: one Cancel for a payment, panels that fit
//! the window, an ability let go beside its place, an Equipment with two costs.

use super::questions::table_of;
use super::*;
use crate::riftbound::app::damage::Hit;
use crate::riftbound::app::pause::Panel;
use crate::riftbound::app::question_of;
use crate::riftbound::session::{me, them};
use arbiter_x_kernel::{CardId, ObjectId, PlayerId};
use arbiter_x_kernel_rift::{Decision, Location, TestOverrides, Zone};
use std::collections::BTreeMap;

const LUCIAN: &str = "rb:sfd-113-221";
const FIORA: &str = "rb:sfd-110-221";
/// Its Power is of either of its two domains.
const MOONFALL: &str = "rb:unl-198-219";
/// "Exhaust: [Add] [Mind]".
const SEAL_OF_INSIGHT: &str = "rb:ogn-120-298";
/// "Move any number of enemy units with total Might 8 or less".
const TRICKSY_TENTACLES: &str = "rb:unl-054-219";
/// "[Equip] — [Rainbow] or exhaust a friendly unit".
const BLADE_OF_THE_EXILE: &str = "rb:rad-150-167";
/// "{2}: Empower me", a unit that moves.
const APPRENTICE_MAGE: &str = "rb:ven-047-166";
/// "Exhaust a friendly Mighty unit, Exhaust: Draw 1", a gear.
const INVIGORATING_BLOOM: &str = "rb:rad-035-167";
/// "Use only while I'm at a battlefield".
const RENATA: &str = "rb:sfd-088-221";
/// "Exhaust: Give a unit +3 Might this turn."
const ARENA_KINGPIN: &str = "rb:unl-001-219";
/// A unit deals its Might, split among enemy units at battlefields.
const ALPHA_STRIKE: &str = "rb:unl-192-219";
/// "When you play me, choose an opponent."
const SUAVE_NEGOTIATOR: &str = "rb:rad-099-167";
/// "Exhaust, Kill this: Draw 1."
const PORO_SNAX: &str = "rb:sfd-046-221";
/// "Your spells that choose me cost {1} or [Rainbow] less."
const IRELIA: &str = "rb:sfd-141-221";
/// {1} and one Power: "Deal 1 to up to three units at the same location."
const BELLOWS_BREATH: &str = "rb:sfd-080-221";
/// "Opponents must pay {1}[Rainbow] to move one or more units to this battlefield."
const GRAVITY_FIELD: &str = "rb:rad-062-167";
/// "Prevent the next 7 damage that would be dealt to it this turn."
const KI_BARRIER: &str = "rb:ven-126-166";
/// 10 Might.
const MOUNTAIN_DRAKE: &str = "rb:ogn-142-298";

fn of(player: PlayerId, ids: &[&str]) -> BTreeMap<PlayerId, Vec<CardId>> {
	let cards = ids.iter().map(|id| CardId::new(*id)).collect();
	BTreeMap::from([(player, cards)])
}

/// The first object of this card in a zone that `wanted` takes.
fn object(app: &App, card: &str, wanted: fn(Zone) -> bool) -> ObjectId {
	let state = app.session.as_ref().unwrap().game.state();
	let at = state
		.objects
		.iter()
		.position(|object| &*object.card.0 == card && wanted(object.zone))
		.unwrap_or_else(|| panic!("no {card}"));
	ObjectId(at as u32)
}

fn in_hand(zone: Zone) -> bool {
	zone == Zone::Hand(me())
}

fn on_board(zone: Zone) -> bool {
	matches!(zone, Zone::Base(_) | Zone::Battlefield(_))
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

fn shot(app: &mut App, name: &str, width: i32, height: i32) {
	let png = render_png(app, width, height);
	std::fs::write(shots_dir().join(name), png).unwrap();
}

/// `unl-198-219` being paid for, with these cards in your base.
fn paying(base: &[&str]) -> App {
	let mut app = table_of(
		MOONFALL,
		TestOverrides {
			hand: of(me(), &[MOONFALL]),
			base: of(me(), base),
			battlefield_controllers: BTreeMap::from([(0, me()), (1, them())]),
			battlefield_units: BTreeMap::from([
				(0, of(me(), &[LUCIAN])),
				(1, of(them(), &[FIORA])),
			]),
			..Default::default()
		},
	);
	let card = object(&app, MOONFALL, in_hand);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..6 {
		if app.payment_shown() {
			break;
		}
		let first = app.session.as_ref().unwrap().legal()[0].clone();
		pick(&mut app, |choice| *choice == first);
	}
	assert!(app.payment_shown());
	app
}

/// What the board offers to give the action up.
fn board_cancels(app: &App) -> usize {
	board_buttons(app, "Cancel")
}

fn board_buttons(app: &App, wanted: &str) -> usize {
	let board = app.board.as_ref().unwrap();
	let labels = board.elements.iter().filter(
		|element| matches!(&element.kind, board::Kind::Button { label, .. } if label == wanted),
	);
	labels.count()
}

/// A question nobody may refuse has no Cancel: what goes to before it says "Back".
#[test]
fn a_question_that_must_be_answered_goes_back() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		SUAVE_NEGOTIATOR,
		TestOverrides {
			hand: of(me(), &[SUAVE_NEGOTIATOR]),
			..Default::default()
		},
	);
	let card = object(&app, SUAVE_NEGOTIATOR, in_hand);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..4 {
		if board_buttons(&app, "Back") > 0 {
			break;
		}
		let first = app.session.as_ref().unwrap().legal()[0].clone();
		pick(&mut app, |choice| *choice == first);
	}
	assert_eq!((board_cancels(&app), board_buttons(&app, "Back")), (0, 1));
	app.session.as_mut().unwrap().cancel_open();
	app.refresh();
	object(&app, SUAVE_NEGOTIATOR, in_hand);
}

/// A gear that is part of its own cost: the payment says so.
#[test]
fn the_payment_says_the_card_is_killed() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		PORO_SNAX,
		TestOverrides {
			base: of(me(), &[PORO_SNAX]),
			..Default::default()
		},
	);
	pick(&mut app, |choice| matches!(choice, Choice::Activate { .. }));
	assert!(app.payment_shown());
	assert_eq!(app.payment_takes().as_deref(), Some("Also: kill this"));
}

/// Plays `card` on the unit `target`, to its payment.
fn cast_on(app: &mut App, card: &str, target: &str) {
	let card = object(app, card, in_hand);
	let target = object(app, target, on_board);
	pick(app, |choice| *choice == Choice::Play { card });
	pick(app, |choice| *choice == Choice::Target { unit: target });
}

/// "{1} or [Rainbow] less": both prices are rows of the payment.
#[test]
fn a_payment_shows_both_prices() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		BELLOWS_BREATH,
		TestOverrides {
			hand: of(me(), &[BELLOWS_BREATH]),
			base: of(me(), &[IRELIA]),
			..Default::default()
		},
	);
	cast_on(&mut app, BELLOWS_BREATH, IRELIA);
	// Its [Repeat].
	pick(&mut app, |choice| {
		*choice == Choice::OptionalCost { pay: false }
	});
	assert!(app.payment_shown());
	assert_eq!(app.payment_energies(), [Some(0), Some(1)]);
	shot(&mut app, "fix-two-prices.png", 1280, 720);
}

/// A move that costs something says who moves, and where.
#[test]
fn the_payment_of_a_move_names_it() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		GRAVITY_FIELD,
		TestOverrides {
			base: of(me(), &[LUCIAN]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[GRAVITY_FIELD, FIORA]))]),
			..Default::default()
		},
	);
	let unit = object(&app, LUCIAN, on_board);
	pick(&mut app, |choice| {
		matches!(
			choice,
			Choice::StartMove {
				to: Location::Battlefield(0)
			}
		)
	});
	pick(&mut app, |choice| *choice == Choice::SelectMover { unit });
	pick(&mut app, |choice| *choice == Choice::ConfirmMove);
	assert!(app.payment_shown());
	let title = app.payment_title();
	assert!(
		title.starts_with(&said("Pay to move {sfd-113-221}")),
		"{title}"
	);
	assert!(title.contains("→ BF1"), "{title}");
}

/// The damage that kills a unit counts what is prevented.
#[test]
fn what_kills_counts_what_is_prevented() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		KI_BARRIER,
		TestOverrides {
			hand: of(me(), &[KI_BARRIER]),
			base: of(me(), &[MOUNTAIN_DRAKE]),
			..Default::default()
		},
	);
	let drake = object(&app, MOUNTAIN_DRAKE, on_board);
	assert_eq!(app.lethal_points(drake), 10);
	cast_on(&mut app, KI_BARRIER, MOUNTAIN_DRAKE);
	for _ in 0..60 {
		if app.lethal_points(drake) != 10 {
			break;
		}
		let session = app.session.as_mut().unwrap();
		session.bot_delay = Duration::ZERO;
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
			app.refresh();
		} else if session.human_turn() {
			let first = session.legal()[0].clone();
			pick(&mut app, |choice| *choice == first);
		} else {
			app.tick();
		}
	}
	assert_eq!(app.lethal_points(drake), 17);
}

/// A payment has one Cancel, its panel's, and Esc is the same: both go back to before the
/// play, with what was used to pay it.
#[test]
fn a_payment_has_one_cancel() {
	if !packs().exists() {
		return;
	}
	for (escape, tips) in [(false, false), (true, false), (false, true)] {
		let mut app = paying(&[SEAL_OF_INSIGHT]);
		if tips {
			app.tips = true;
			app.board = None;
			app.refresh();
		}
		assert_eq!(board_cancels(&app), 0, "the board has no Cancel of its own");
		let (rows, cancel) = app.payment_rects_for_test();
		assert!(cancel.is_some());
		let (_, seal) = rows.into_iter().find(|(pays, _)| !pays).expect("the seal");
		click(&mut app, seal.center_x(), seal.center_y());
		let used = object(&app, SEAL_OF_INSIGHT, on_board);
		let exhausted = |app: &App| {
			app.session.as_ref().unwrap().game.state().objects[used.0 as usize].exhausted
		};
		assert!(exhausted(&app), "the seal is used");
		assert!(app.payment_shown());
		assert_eq!(board_cancels(&app), 0);
		if !escape && !tips {
			shot(&mut app, "fix-one-cancel.png", 1600, 900);
			shot(&mut app, "fix-one-cancel-phone.png", 390, 844);
			draw_at(&mut app, 1600, 900);
		}
		if escape {
			app.escape();
		} else {
			let (_, cancel) = app.payment_rects_for_test();
			let cancel = cancel.expect("still canceled after the seal");
			click(&mut app, cancel.center_x(), cancel.center_y());
		}
		assert!(!app.payment_shown());
		assert!(!exhausted(&app), "the seal is ready again");
		object(&app, MOONFALL, in_hand);
		let session = app.session.as_ref().unwrap();
		assert!(matches!(session.decision(), Some(Decision::MainAction)));
		assert!(session.batch.is_none(), "no pick is left");
	}
}

/// The accent marks one main answer: with several ways to pay, none of them has it.
#[test]
fn several_ways_to_pay_have_no_accent() {
	if !packs().exists() {
		return;
	}
	let mut app = paying(&[]);
	let (rows, _) = app.payment_rects_for_test();
	let ways: Vec<_> = rows.into_iter().filter(|(pays, _)| *pays).collect();
	assert!(ways.len() > 1);
	let png = render_png(&mut app, 1600, 900);
	std::fs::write(shots_dir().join("fix-ways-to-pay.png"), &png).unwrap();
	let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
	let mut surface = surfaces::raster_n32_premul((1600, 900)).unwrap();
	surface.canvas().draw_image(&image, (0, 0), None);
	let pixels = surface.peek_pixels().unwrap();
	let accent = theme::accent();
	for (_, button) in ways {
		let color = pixels.get_color((button.left as i32 + 12, button.center_y() as i32));
		let far = i32::from(color.r()).abs_diff(i32::from(accent.r()))
			+ i32::from(color.b()).abs_diff(i32::from(accent.b()));
		assert!(far > 80, "{color:?} is the accent");
	}
}

/// A payment with more rows than the window holds stays in it: its rows scroll, and the last
/// one is used where it shows.
#[test]
fn a_long_payment_scrolls() {
	if !packs().exists() {
		return;
	}
	let mut app = paying(&[SEAL_OF_INSIGHT; 16]);
	for (name, width, height) in [
		("fix-long-payment.png", 1600, 900),
		("fix-long-payment-phone.png", 390, 844),
	] {
		shot(&mut app, name, width, height);
		let (rows, cancel) = app.payment_rects_for_test();
		assert!(rows.len() > 16);
		let (first, cancel) = (rows[0].1, cancel.unwrap());
		assert!(first.top > 0.0 && cancel.bottom < app.height, "{name}");
	}
	shot(&mut app, "fix-long-payment.png", 1600, 900);
	let session = app.session.as_ref().unwrap();
	let last = session
		.legal()
		.iter()
		.rposition(|choice| matches!(choice, Choice::Activate { .. }))
		.unwrap();
	let shown = |app: &App| {
		let rect = app.panels.rect_of(&Panel::Pay(last));
		rect.filter(|rect| !rect.is_empty())
	};
	assert_eq!(shown(&app), None, "out of view");
	let journal = session.game.journal().len();
	let (_, cancel) = app.payment_rects_for_test();
	let over = cancel.unwrap().center();
	for _ in 0..20 {
		app.wheel(over.x, over.y - 120.0, -1.0);
	}
	for _ in 0..40 {
		frame(&app);
		std::thread::sleep(Duration::from_millis(20));
	}
	shot(&mut app, "fix-long-payment-end.png", 1600, 900);
	let button = shown(&app).expect("scrolled to");
	assert!(button.bottom <= cancel.unwrap().top);
	click(&mut app, button.center_x(), button.center_y());
	assert_eq!(
		app.session.as_ref().unwrap().game.journal().len(),
		journal + 1,
		"the last seal is used"
	);
}

/// A split among many units stays in the window.
#[test]
fn a_long_split_scrolls() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		ALPHA_STRIKE,
		TestOverrides {
			hand: of(me(), &[ALPHA_STRIKE]),
			base: of(me(), &[MOUNTAIN_DRAKE]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[LUCIAN; 10]))]),
			..Default::default()
		},
	);
	let card = object(&app, ALPHA_STRIKE, in_hand);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	for _ in 0..60 {
		if app.damage_shown() {
			break;
		}
		let session = app.session.as_mut().unwrap();
		session.bot_delay = Duration::ZERO;
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
			app.refresh();
		} else if session.human_turn() {
			let first = session.legal()[0].clone();
			let legal = session.legal();
			let wanted = legal
				.iter()
				.find(|choice| matches!(choice, Choice::Target { .. } | Choice::PayPower { .. }))
				.cloned()
				.unwrap_or(first);
			pick(&mut app, |choice| *choice == wanted);
		} else {
			app.tick();
		}
	}
	assert!(
		app.damage_shown(),
		"{:?}",
		app.session.as_ref().unwrap().decision()
	);
	for (name, width, height) in [
		("fix-long-split.png", 1600, 900),
		("fix-long-split-phone.png", 390, 844),
		("fix-long-split-low.png", 1100, 500),
	] {
		shot(&mut app, name, width, height);
		let (panel, rows, _) = app.damage_rects_for_test();
		assert_eq!(rows.len(), 8);
		assert!(panel.top >= 0.0 && panel.bottom <= app.height, "{name}");
	}
	// Lower than any window of today: the rows scroll, Confirm stays.
	app.height = 480.0;
	frame(&app);
	let (panel, ..) = app.damage_rects_for_test();
	assert!(panel.top >= 0.0 && panel.bottom <= app.height);
	let shown = |hit| {
		let rect = app.panels.rect_of(&Panel::Damage(hit));
		rect.is_some_and(|rect| !rect.is_empty())
	};
	assert!(shown(Hit::More(0)) && !shown(Hit::More(7)));
	assert!(shown(Hit::Confirm));
}

/// "Any number … with total Might 8 or less" counts the Might chosen.
#[test]
fn a_total_might_is_counted() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		TRICKSY_TENTACLES,
		TestOverrides {
			hand: of(me(), &[TRICKSY_TENTACLES]),
			battlefield_controllers: BTreeMap::from([(0, them())]),
			battlefield_units: BTreeMap::from([(0, of(them(), &[LUCIAN, FIORA]))]),
			base: of(them(), &[APPRENTICE_MAGE]),
			..Default::default()
		},
	);
	let card = object(&app, TRICKSY_TENTACLES, in_hand);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	let said = |app: &App| question_of(app.session.as_ref().unwrap()).unwrap().text;
	assert!(said(&app).contains("0/8 Might"), "{}", said(&app));
	assert_eq!(app.session.as_ref().unwrap().skip_label(), "Skip");
	let first = object(&app, LUCIAN, on_board);
	let view = app.session.as_ref().unwrap().view();
	let might = view.find(first).unwrap().might.unwrap();
	pick(&mut app, |choice| *choice == Choice::Target { unit: first });
	assert!(
		said(&app).contains(&format!("{might}/8 Might")),
		"{}",
		said(&app)
	);
	assert_eq!(app.session.as_ref().unwrap().skip_label(), "Done");
	shot(&mut app, "fix-total-might.png", 1600, 900);
	shot(&mut app, "fix-total-might-phone.png", 390, 844);
}

/// The strip of cards revealed takes the pointer: nothing under it is lit, and a click closes
/// it and does nothing else.
#[test]
fn a_click_closes_the_reveal() {
	let mut app = test_app(4);
	play_for_human(&mut app, 4);
	let session = app.session.as_mut().unwrap();
	let card = session.pool.iter().next().unwrap().id.clone();
	session.note_reveals(&[arbiter_x_kernel_rift::Event::Revealed {
		by: them(),
		object: ObjectId(9000),
		card,
	}]);
	let before = session.revision;
	app.refresh();
	// A point of the strip with something of the table under it.
	let board = app.board.as_ref().unwrap();
	let middle = (app.width / 2.0, app.height / 2.0);
	let (x, y) = (0..60)
		.flat_map(|row| (0..40).map(move |column| (column, row)))
		.map(|(column, row)| {
			let (x, y) = (3.0 * column as f32, 3.0 * row as f32);
			(middle.0 - 60.0 + x, middle.1 - 90.0 + y)
		})
		.find(|(x, y)| board.hit(*x, *y, 0.0).is_some())
		.expect("the table under the strip");
	app.pointer_moved(x, y);
	assert_eq!(app.hover, None, "nothing is lit through it");
	app.pressed(x, y);
	assert!(app.drag.is_none());
	app.released(x, y);
	let session = app.session.as_ref().unwrap();
	assert!(app.reveal_strip().is_none(), "put away");
	assert_eq!(session.revision, before, "nothing was sent");
	assert!(app.popup.is_none());
	app.pointer_moved(x, y);
	assert!(app.hover.is_some(), "the table answers again");
}

/// The question window leaves the answers and the targets already chosen in view.
#[test]
fn the_question_window_leaves_what_it_asks_about() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		TRICKSY_TENTACLES,
		TestOverrides {
			hand: of(me(), &[TRICKSY_TENTACLES]),
			battlefield_controllers: BTreeMap::from([(0, them()), (1, them())]),
			battlefield_units: BTreeMap::from([
				(0, of(them(), &[APPRENTICE_MAGE])),
				(1, of(them(), &[LUCIAN])),
			]),
			..Default::default()
		},
	);
	let card = object(&app, TRICKSY_TENTACLES, in_hand);
	pick(&mut app, |choice| *choice == Choice::Play { card });
	let units = [
		object(&app, APPRENTICE_MAGE, on_board),
		object(&app, LUCIAN, on_board),
	];
	let clear = |app: &App, when: &str| {
		let board = app.board.as_ref().unwrap();
		let ask = board.ask.expect("a question window");
		for unit in units {
			let rect = board.element(Key::Object(unit)).unwrap().rect;
			let mut both = ask.rect;
			assert!(
				!both.intersect(rect),
				"{when}: {:?} covers {rect:?}",
				ask.rect
			);
		}
	};
	shot(&mut app, "fix-window-phone.png", 390, 844);
	clear(&app, "a phone");
	draw_at(&mut app, 1600, 900);
	clear(&app, "a wide table");
	pick(&mut app, |choice| {
		*choice == Choice::Target { unit: units[0] }
	});
	shot(&mut app, "fix-window-chosen-phone.png", 390, 844);
	clear(&app, "a phone, one chosen");
	shot(&mut app, "fix-window-chosen.png", 1600, 900);
	clear(&app, "a wide table, one chosen");
}

/// A unit let go over the board fires no ability of its own: its menu has it. A gear that
/// only acts by such an ability is still used by a drop.
#[test]
fn a_unit_let_go_fires_nothing() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		APPRENTICE_MAGE,
		TestOverrides {
			base: of(me(), &[APPRENTICE_MAGE, INVIGORATING_BLOOM, MOUNTAIN_DRAKE]),
			..Default::default()
		},
	);
	let anywhere = |app: &App, card: &str| {
		let key = Key::Object(object(app, card, on_board));
		let at = app
			.board
			.as_ref()
			.unwrap()
			.element(key)
			.unwrap()
			.rect
			.center();
		app.drag_from(key, at)
			.is_some_and(|drag| drag.targets.iter().any(|target| target.what.key.is_none()))
	};
	assert!(!anywhere(&app, APPRENTICE_MAGE));
	assert!(anywhere(&app, INVIGORATING_BLOOM));
	// Its menu uses it.
	let mage = object(&app, APPRENTICE_MAGE, on_board);
	let journal = app.session.as_ref().unwrap().game.journal().len();
	click_key(&mut app, Key::Object(mage));
	let popup = app.popup.as_ref().expect("its menu");
	assert!(popup.items[0].note.is_none(), "{:?}", popup.items[0].note);
	let row = app.popup_rows(popup)[0].center();
	click(&mut app, row.x, row.y);
	assert!(app.session.as_ref().unwrap().game.journal().len() > journal);
}

/// An Equipment with two Equip costs, dropped on a unit: played, then asked which cost, in a
/// menu beside it.
#[test]
fn two_equip_costs_are_asked() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		BLADE_OF_THE_EXILE,
		TestOverrides {
			hand: of(me(), &[BLADE_OF_THE_EXILE]),
			base: of(me(), &[LUCIAN, FIORA]),
			..Default::default()
		},
	);
	app.session.as_mut().unwrap().bot_delay = Duration::ZERO;
	let blade = Key::Object(object(&app, BLADE_OF_THE_EXILE, in_hand));
	let unit = object(&app, LUCIAN, on_board);
	let board = app.board.as_ref().unwrap();
	let from = board.element(blade).unwrap().rect.center();
	let to = board.element(Key::Object(unit)).unwrap().rect.center();
	let held = app.drag_from(blade, from).unwrap();
	let drop = held.target_at(to).expect("the unit takes it");
	assert_eq!(drop.what.equip, Some(unit));
	assert_eq!(drop.what.items.len(), 1, "one drop, whatever its cost");
	drag(&mut app, from, to);
	for _ in 0..60 {
		if app.popup.is_some() {
			break;
		}
		let session = app.session.as_ref().unwrap();
		if !session.human_turn() {
			app.tick();
		} else if app.payment_shown() {
			let (rows, _) = app.payment_rects_for_test();
			click(&mut app, rows[0].1.center_x(), rows[0].1.center_y());
		} else if session.legal().contains(&Choice::Pass) {
			pick(&mut app, |choice| *choice == Choice::Pass);
		} else {
			break;
		}
	}
	let popup = app.popup.as_ref().expect("which cost");
	let labels: Vec<&str> = popup.items.iter().map(|item| item.label.as_str()).collect();
	assert_eq!(labels.len(), 2, "{labels:?}");
	assert_ne!(labels[0], labels[1]);
	shot(&mut app, "fix-equip-costs.png", 1600, 900);
	let popup = app.popup.as_ref().unwrap();
	let row = app.popup_rows(popup)[1].center();
	click(&mut app, row.x, row.y);
	let session = app.session.as_ref().unwrap();
	assert!(
		matches!(session.decision(), Some(Decision::ChooseTarget { .. })),
		"the unit exhausted for the second cost is asked, not {:?}",
		session.decision()
	);
}

/// A row whose condition does not hold says it.
#[test]
fn a_menu_row_says_the_condition() {
	if !packs().exists() {
		return;
	}
	let mut app = table_of(
		RENATA,
		TestOverrides {
			base: of(me(), &[RENATA]),
			..Default::default()
		},
	);
	let renata = object(&app, RENATA, on_board);
	for (name, width, height) in [
		("fix-condition-phone.png", 390, 844),
		("fix-condition.png", 1600, 900),
	] {
		draw_at(&mut app, width, height);
		click_key(&mut app, Key::Object(renata));
		let popup = app.popup.as_ref().expect("its menu");
		let note = popup.items[0].note.as_deref().unwrap();
		assert!(note.contains("at a battlefield"), "{note}");
		shot(&mut app, name, width, height);
	}
}

/// An ability used from the menu may choose the card it is on: a click on it, as on any other
/// target.
#[test]
fn an_ability_may_choose_its_own_card() {
	if !packs().exists() {
		return;
	}
	for others in [vec![LUCIAN], vec![]] {
		let mut base = vec![ARENA_KINGPIN];
		base.extend(&others);
		let mut app = table_of(
			ARENA_KINGPIN,
			TestOverrides {
				base: of(me(), &base),
				..Default::default()
			},
		);
		draw_at(&mut app, 1600, 900);
		let unit = object(&app, ARENA_KINGPIN, on_board);
		let key = Key::Object(unit);
		click_key(&mut app, key);
		let popup = app.popup.as_ref().expect("its menu");
		let row = app.popup_rows(popup)[0].center();
		click(&mut app, row.x, row.y);
		if !others.is_empty() {
			assert!(app.drag.is_some(), "the targets are lit");
			shot(&mut app, "fix-own-card.png", 1600, 900);
			click_key(&mut app, key);
		}
		let state = app.session.as_ref().unwrap().game.state();
		assert!(app.drag.is_none());
		assert!(
			state.object(unit).exhausted,
			"{others:?}: its ability is used"
		);
		assert_eq!(state.chain.last().and_then(|item| item.target), Some(unit));
	}
}
