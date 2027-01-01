//! Questions and their answers: picks, payments, splits, reactions, the mulligan.

use super::*;
use skia_safe::Contains;

/// The mulligan with two cards picked: only those have a chip ("Recycle"), with a white ring.
#[test]
fn mulligan_picks_show_one_chip() {
	let mut app = test_app(10);
	app.animate = false;
	app.session.as_mut().unwrap().bot_delay = Duration::ZERO;
	while !app.session.as_ref().unwrap().human_turn() {
		app.tick();
	}
	draw_at(&mut app, 1600, 900);
	let board = app.board.as_ref().unwrap();
	let picks: Vec<Key> = board.hand.iter().take(2).copied().collect();
	for key in picks {
		let center = app
			.board
			.as_ref()
			.unwrap()
			.element(key)
			.unwrap()
			.rect
			.center();
		app.pressed(center.x, center.y);
		app.released(center.x, center.y);
	}
	assert_eq!(app.checked.len(), 2);
	picture(
		&mut app,
		shots_dir().join("mulligan-picked.png"),
		(1600, 900),
	);
}

/// A mulligan card dragged out of the hand is set aside, and dragged out again it is kept;
/// let go over the hand, it goes back and nothing changes.
#[test]
fn a_mulligan_card_is_set_aside_by_a_drag() {
	let mut app = test_app(10);
	app.animate = false;
	app.session.as_mut().unwrap().bot_delay = Duration::ZERO;
	while !app.session.as_ref().unwrap().human_turn() {
		app.tick();
	}
	draw_at(&mut app, 1600, 900);
	let key = app.board.as_ref().unwrap().hand[0];
	let Key::Object(card) = key else {
		panic!("a hand card");
	};
	let home = |app: &App| {
		app.board
			.as_ref()
			.unwrap()
			.element(key)
			.unwrap()
			.rect
			.center()
	};
	let table = skia_safe::Point::new(800.0, 420.0);
	let from = home(&app);
	drag(&mut app, from, skia_safe::Point::new(from.x + 30.0, from.y));
	assert!(app.checked.is_empty(), "let go over the hand: kept");
	let from = home(&app);
	drag(&mut app, from, table);
	assert_eq!(app.checked, vec![card], "dragged out: set aside");
	let from = home(&app);
	drag(&mut app, from, table);
	assert!(app.checked.is_empty(), "dragged out again: kept");
}

/// A Power payment with several ways to recycle runes: each answer counts its runes by
/// domain with their icons (shot `pay-power.png` when one turns up).
#[test]
fn power_payments_show_their_runes() {
	if !packs().exists() {
		return;
	}
	for seed in 0..80u64 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let count = match &app.cards {
			Cards::Pack(catalog) => catalog.decks.len(),
			#[allow(unreachable_patterns)]
			_ => return,
		};
		let yours = (seed as usize * 7) % count;
		let theirs = (seed as usize * 13 + 5) % count;
		if app.start(Some((yours, theirs)), BotKind::Tactical).is_err() {
			continue;
		}
		app.animate = false;
		for _ in 0..600 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if session.human_turn()
				&& matches!(
					session.decision(),
					Some(arbiter_x_kernel_rift::Decision::PayPower { .. })
				) {
				draw_at(&mut app, 1600, 900);
				assert!(app.payment_shown());
				let (rows, cancel) = app.payment_rects_for_test();
				assert!(
					rows.iter().any(|(pays, _)| *pays),
					"seed {seed}: a way to pay is offered"
				);
				assert_eq!(
					rows.len(),
					app.session
						.as_ref()
						.unwrap()
						.legal()
						.iter()
						.filter(|choice| **choice != arbiter_x_kernel_rift::Choice::CancelPlay)
						.count(),
					"one row for each way to pay; giving up is the Cancel button"
				);
				picture(&mut app, shots_dir().join("pay-power.png"), (1600, 900));
				// Cancel gives the play up: no more payment asked, the card back in hand.
				let cancel = cancel.expect("a payment can be canceled").center();
				let hand = app.board.as_ref().unwrap().view.players["P1"].hand.count;
				click(&mut app, cancel.x, cancel.y);
				let session = app.session.as_ref().unwrap();
				assert!(
					!matches!(
						session.decision(),
						Some(arbiter_x_kernel_rift::Decision::PayPower { .. })
					),
					"seed {seed}: Cancel ends the payment"
				);
				let board = app.board.as_ref().unwrap();
				assert!(board.view.players["P1"].hand.count >= hand);
				return;
			}
			play_for_human(&mut app, 1);
		}
	}
}

/// Every legal choice can be clicked: a list button at least, and a board anchor that hit
/// testing finds.
#[test]
fn every_legal_choice_is_reachable() {
	for seed in 0..20 {
		let mut app = test_app(seed);
		for _ in 0..60 {
			play_for_human(&mut app, 1);
			let board = app.board.as_ref().unwrap();
			for index in 0..board.legal.len() {
				// A payment's answers are on its panel.
				if app.payment_button_for_test(index).is_some() {
					continue;
				}
				if dragged(board, index) {
					assert!(
						drag_for(&app, &board.legal[index]).is_some() || only_in_menu(&app, index),
						"seed {seed}: no drag sends {}",
						board.labels[index]
					);
					continue;
				}
				let listed = board.elements.iter().any(|element| match &element.action {
					Action::Choices(choices) => choices.contains(&index),
					Action::ConfirmMulligan | Action::Toggle(_) => true,
					Action::None
					| Action::ToggleTips
					| Action::ToggleStyle
					| Action::OpenMenu
					| Action::Undo
					| Action::Redo
					| Action::History
					| Action::Drag
					| Action::ConfirmMoves
					| Action::ClearMoves
					| Action::ToggleAsk
					| Action::ConfirmBatch
					| Action::CancelBatch
					| Action::Unpick(_)
					| Action::OpenPile(_)
					| Action::ToggleLog
					| Action::ShowChain
					| Action::ShowReact
					| Action::ShowReveal => false,
					// A play from outside the hand waits behind its bar icon.
					Action::ToggleElsewhere => {
						matches!(board.legal[index], Choice::Play { .. })
					}
				});
				assert!(
					listed,
					"seed {seed}: choice {} has no anchor",
					board.labels[index]
				);
			}
			let covered = covered_anchors(board);
			if covered.is_empty() {
				continue;
			}
			// The question window stands where it covers the fewest answers; one it still
			// covers is reached by hiding the window (its eye button).
			for (index, hit) in &covered {
				// Under the window: one of its elements, or a blank spot of it.
				let under_window = board.anchors.get(index).is_some_and(|key| {
					board.element(*key).is_some_and(|element| {
						board.ask.is_some_and(|ask| {
							skia_safe::Contains::contains(&ask.rect, element.rect.center())
						})
					})
				});
				assert!(
					under_window
						|| hit.is_some_and(|hit| board
							.elements
							.iter()
							.any(|element| element.key == hit && element.in_ask())),
					"seed {seed}: the anchor of {} is covered",
					board.labels[*index]
				);
			}
			let hide = board
				.elements
				.iter()
				.find(|element| element.key == Key::AskToggle)
				.map(|element| element.rect.center())
				.unwrap_or_else(|| panic!("seed {seed}: no question window to hide"));
			click(&mut app, hide.x, hide.y);
			let board = app.board.as_ref().unwrap();
			let still = covered_anchors(board);
			assert!(
				still.is_empty(),
				"seed {seed}: the anchor of {} is covered with the question hidden",
				board.labels[still[0].0]
			);
			app.ask_hidden = false;
		}
	}
}

/// The board anchors of cards whose center hit testing does not find (the choice's index and
/// what is hit there instead).
fn covered_anchors(board: &board::Board) -> Vec<(usize, Option<Key>)> {
	board
		.anchors
		.iter()
		.filter_map(|(index, key)| {
			let element = board.elements.iter().find(|element| element.key == *key)?;
			if !matches!(element.kind, board::Kind::Card { .. }) {
				return None;
			}
			let center = element.rect.center();
			let hit = board
				.hit(center.x, center.y, 0.0)
				.map(|found| board.elements[found].key);
			(hit != Some(*key) && !hit.is_some_and(|hit| matches!(hit, Key::Object(_))))
				.then_some((*index, hit))
		})
		.collect()
}

/// Select, then confirm: a pick that finishes the action waits (ringed, a Confirm button),
/// is dropped when tapped again or by Esc, and goes on Confirm.
#[test]
fn picks_wait_for_confirm() {
	let mut checked = 0;
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..150 {
			play_for_human(&mut app, 1);
			let session = app.session.as_ref().unwrap();
			if !session.human_turn() || !session.decision().is_some_and(session::is_question) {
				continue;
			}
			let board = app.board.as_ref().unwrap();
			let Some(key) = board
				.anchors
				.iter()
				.filter(|(index, _)| !board::is_closing(&board.legal[**index]))
				.map(|(_, key)| *key)
				.find(|key| {
					board.element(*key).is_some_and(|element| {
						matches!(element.kind, board::Kind::Card { .. })
							&& matches!(&element.action, Action::Choices(choices) if choices.len() == 1)
					})
				})
			else {
				continue;
			};
			let before = session.game.journal().len();
			click_answer(&mut app, key);
			let session = app.session.as_ref().unwrap();
			if !session
				.batch
				.as_ref()
				.is_some_and(|batch| batch.held.is_some())
			{
				continue;
			}
			assert_eq!(
				session.game.journal().len(),
				before,
				"seed {seed}: sent at once"
			);
			let board = app.board.as_ref().unwrap();
			assert!(
				board.element(Key::BatchGo).is_some(),
				"seed {seed}: no Confirm"
			);
			assert!(board.picked.iter().any(|(picked, _)| *picked == key));
			if checked == 0 {
				let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
				std::fs::create_dir_all(&dir).unwrap();
				picture(&mut app, dir.join("held-desktop.png"), (1600, 900));
				picture(&mut app, dir.join("held-phone.png"), (390, 844));
				draw_at(&mut app, 1600, 900);
			}
			// Tapped again: dropped.
			click_answer(&mut app, key);
			let session = app.session.as_ref().unwrap();
			assert!(
				session
					.batch
					.as_ref()
					.is_none_or(|batch| batch.held.is_none())
			);
			// Picked again, then Esc: nothing held, nothing sent.
			click_answer(&mut app, key);
			app.back();
			let session = app.session.as_ref().unwrap();
			assert!(session.batch.is_none(), "seed {seed}: Esc kept the picks");
			assert_eq!(session.game.journal().len(), before);
			// Picked and confirmed: sent.
			click_answer(&mut app, key);
			click_key(&mut app, Key::BatchGo);
			let session = app.session.as_ref().unwrap();
			assert!(session.batch.is_none());
			assert!(
				session.game.journal().len() > before,
				"seed {seed}: not sent"
			);
			checked += 1;
			break;
		}
	}
	assert!(checked >= 3, "only {checked} held picks seen");
}

/// Answers that are cards off the table (a card in a trash, a card looked at in a deck) show
/// as card faces the question window scrolls, and point at one zooms it. Shots: desktop and
/// phone.
#[test]
fn off_table_answers_show_card_faces() {
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..400 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, false);
			let board = app.board.as_ref().unwrap();
			let Some(element) = board.elements.iter().find(|element| {
				matches!(
					(element.key, &element.kind),
					(board::Key::Action(_), board::Kind::Card { .. })
				)
			}) else {
				continue;
			};
			let center = element.rect.center();
			picture(&mut app, shots_dir().join("answer-cards.png"), (1600, 900));
			app.pointer_moved(center.x, center.y);
			assert!(app.detail.is_some(), "pointing at a card answer zooms it");
			picture(
				&mut app,
				shots_dir().join("answer-cards-zoom.png"),
				(1600, 900),
			);
			app.pointer_gone();
			app.set_size(crate::fit(390.0, 844.0).0, crate::design::HEIGHT);
			app.refresh();
			picture(
				&mut app,
				shots_dir().join("answer-cards-phone.png"),
				(390, 844),
			);
			return;
		}
	}
	panic!("no question with cards off the table in 40 games");
}

/// Combat damage between several enemy units is split in a popup: + adds a point, Lethal
/// gives a unit just what kills it, All puts every point on one unit (it reads "lethal" once
/// it dies), Confirm sends the points in
/// an order the rules accept. Shots: the popup planned.
#[test]
fn damage_split_popup_plans_and_sends() {
	for seed in 0..60 {
		let mut app = test_app(seed);
		for _ in 0..400 {
			let session = app.session.as_mut().unwrap();
			if session.deciding().is_none() {
				break;
			}
			// Step until the human is asked to split damage, the table built for it.
			if !(session.human_turn()
				&& matches!(
					session.decision(),
					Some(arbiter_x_kernel_rift::Decision::AssignDamage { .. })
				)) {
				drive_human(&mut app, 1, false);
				continue;
			}
			app.refresh();
			if !app.damage_shown() {
				drive_human(&mut app, 1, false);
				continue;
			}
			let (_, rows, hits) = app.damage_rects_for_test();
			assert!(rows.len() > 1);
			// All on the first unit (the rules may refuse it while others are not lethal).
			let all = hits[0];
			click(&mut app, all.center_x(), all.center_y());
			picture(
				&mut app,
				shots_dir().join("damage-split-all.png"),
				(1600, 900),
			);
			// A shot lays the table out for its size: the panel's buttons are read again.
			let (_, _, hits) = app.damage_rects_for_test();
			// Then one point at a time on each unit in turn: a split the rules may take.
			let reset = hits[hits.len() - 1];
			click(&mut app, reset.center_x(), reset.center_y());
			let remaining = match app.session.as_ref().unwrap().decision() {
				Some(arbiter_x_kernel_rift::Decision::AssignDamage { remaining, .. }) => *remaining,
				_ => unreachable!(),
			};
			// Lethal gives the first unit just what kills it, when the points allow.
			let lethal = hits[3];
			click(&mut app, lethal.center_x(), lethal.center_y());
			let (plan, kills) = app.damage_plan_for_test();
			let (first, needed) = kills[0];
			if (1..=remaining).contains(&needed) {
				assert_eq!(plan, vec![(first, needed)], "Lethal plans just enough");
			} else {
				assert!(
					plan.is_empty(),
					"it dies already, or too few points are left"
				);
			}
			click(&mut app, reset.center_x(), reset.center_y());
			for point in 0..remaining as usize {
				let more = hits[(point % rows.len()) * 4 + 1];
				click(&mut app, more.center_x(), more.center_y());
			}
			picture(&mut app, shots_dir().join("damage-split.png"), (1600, 900));
			picture(
				&mut app,
				shots_dir().join("damage-split-phone.png"),
				(390, 844),
			);
			let before = app.session.as_ref().unwrap().game.journal().len();
			let (_, _, hits) = app.damage_rects_for_test();
			let confirm = hits[hits.len() - 2];
			click(&mut app, confirm.center_x(), confirm.center_y());
			let session = app.session.as_ref().unwrap();
			if session.game.journal().len() > before {
				return;
			}
			// The rules wanted another order: start over by hand.
			drive_human(&mut app, 1, false);
		}
	}
	panic!("no damage split with two enemy units in 60 games");
}

/// A combat split is sent when the rules can deal it, and deals what the panel shows: any
/// split that kills every unit fits, wherever its excess is, and two units cannot both take
/// less than kills them.
#[test]
fn a_combat_split_deals_what_it_shows() {
	use crate::riftbound::session::me;
	use arbiter_x_kernel_rift::{Decision, Event};
	let (mut dealt_as_planned, mut killed_all, mut refused) = (0, 0, 0);
	for seed in 0..200 {
		let mut app = test_app(seed);
		for _ in 0..400 {
			let session = app.session.as_mut().unwrap();
			if session.deciding().is_none() {
				break;
			}
			let total = match session.decision() {
				Some(Decision::AssignDamage { remaining, .. }) if session.human_turn() => {
					*remaining
				}
				_ => {
					drive_human(&mut app, 1, false);
					continue;
				}
			};
			app.refresh();
			let (_, kills) = app.damage_plan_for_test();
			let &[(first, need_first), (second, need_second)] = kills.as_slice() else {
				drive_human(&mut app, 1, false);
				continue;
			};
			// Less than lethal on both: the rules cannot deal it.
			if need_first > 1 && total > 1 && total - 1 < need_second {
				let short = [(first, 1), (second, total - 1)];
				assert!(app.damage_order_for_test(&short).is_err(), "seed {seed}");
				refused += 1;
			}
			let all = total >= need_first + need_second;
			let mut plan = None;
			for (one, need, other) in [
				(first, need_first.min(total), second),
				(second, need_second.min(total), first),
			] {
				let split = vec![(one, need), (other, total - need)];
				match app.damage_order_for_test(&split) {
					Ok(order) => plan = Some((split, order)),
					Err(why) => assert!(!all, "seed {seed}: {split:?} kills both: {why}"),
				}
			}
			let Some((plan, order)) = plan else {
				drive_human(&mut app, 1, false);
				continue;
			};
			let game = &mut app.session.as_mut().unwrap().game;
			let mut dealt = vec![(first, 0), (second, 0)];
			for unit in order {
				for event in game.apply(me(), Choice::AssignTo { unit }).unwrap() {
					if let Event::DamageAssigned { by, unit, amount } = event
						&& by == me()
					{
						dealt.iter_mut().find(|(seen, _)| *seen == unit).unwrap().1 += amount;
					}
				}
			}
			// The excess belongs to no unit: each is compared up to what kills it.
			let shown = |of: &[(arbiter_x_kernel::ObjectId, u32)]| {
				kills
					.iter()
					.map(|(unit, need)| {
						let took = of.iter().find(|(seen, _)| seen == unit).unwrap().1;
						took.min(*need)
					})
					.collect::<Vec<u32>>()
			};
			assert_eq!(shown(&dealt), shown(&plan), "seed {seed}");
			assert_eq!(dealt.iter().map(|(_, took)| took).sum::<u32>(), total);
			dealt_as_planned += 1;
			killed_all += usize::from(all);
			// The game was played without its session: the next one.
			break;
		}
		if dealt_as_planned >= 6 && killed_all >= 2 && refused >= 1 {
			return;
		}
	}
	panic!("{dealt_as_planned} dealt as planned, {killed_all} killed all, {refused} refused");
}

/// 6 damage on a 2 and a 3 Might unit, 2 and 4: both die, so Confirm takes it, as it does with
/// the excess on the other. Shot: the split, ready.
#[test]
fn a_split_that_kills_both_units_is_confirmed() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::session::{me, them};
	use arbiter_x_kernel_rift::{Decision, Location};
	use std::collections::BTreeMap;
	let (two, three) = (id_of("rad-107-167"), id_of("unl-079-219"));
	const LUCIAN: &str = "rb:sfd-113-221";
	for excess_on in [0, 1] {
		let mut app = table_of(
			LUCIAN,
			arbiter_x_kernel_rift::TestOverrides {
				base: BTreeMap::from([(me(), vec![arbiter_x_kernel::CardId::new(LUCIAN); 2])]),
				battlefield_units: BTreeMap::from([(
					0,
					BTreeMap::from([(them(), vec![two.clone(), three.clone()])]),
				)]),
				battlefield_controllers: BTreeMap::from([(0, them())]),
				..Default::default()
			},
		);
		let mut moved = false;
		for _ in 0..60 {
			let session = app.session.as_mut().unwrap();
			if matches!(session.decision(), Some(Decision::AssignDamage { .. }))
				&& session.human_turn()
			{
				break;
			}
			let legal = session.game.sim().legal();
			// Both units attack, then everyone passes.
			let to = Location::Battlefield(0);
			let wanted = legal.iter().find(|choice| match choice {
				Choice::StartMove { to: place } => !moved && *place == to,
				Choice::SelectMover { .. } => true,
				_ => false,
			});
			moved |= matches!(wanted, Some(Choice::StartMove { .. }));
			let choice = wanted
				.or_else(|| legal.iter().find(|choice| **choice == Choice::Pass))
				.unwrap_or(&legal[0])
				.clone();
			let player = session.game.sim().player().unwrap();
			session.game.apply(player, choice).unwrap();
			session.revision += 1;
		}
		app.refresh();
		assert!(app.damage_shown(), "no split was asked");
		let (_, kills) = app.damage_plan_for_test();
		assert_eq!(kills.iter().map(|(_, need)| *need).sum::<u32>(), 5);
		draw_at(&mut app, 1600, 900);
		let (_, _, hits) = app.damage_rects_for_test();
		for (row, (_, need)) in kills.iter().enumerate() {
			for _ in 0..need + u32::from(row == excess_on) {
				let more = hits[row * 4 + 1];
				click(&mut app, more.center_x(), more.center_y());
			}
		}
		picture(
			&mut app,
			shots_dir().join("damage-split-both.png"),
			(1600, 900),
		);
		let confirm = hits[hits.len() - 2];
		click(&mut app, confirm.center_x(), confirm.center_y());
		assert!(!app.damage_shown(), "Confirm did nothing");
		// The other side assigns its own damage, then the fight is dealt.
		let game = &mut app.session.as_mut().unwrap().game;
		while matches!(game.sim().pending(), arbiter_x_kernel::Pending::Awaiting { decision, .. }
			if matches!(decision, Decision::AssignDamage { .. }))
		{
			let sim = game.sim();
			game.apply(sim.player().unwrap(), sim.legal()[0].clone())
				.unwrap();
		}
		let state = game.state();
		for (unit, _) in kills {
			assert!(!state.object(unit).zone.is_board(), "{unit:?} lives");
		}
	}
}

/// A spell's or an ability's damage split between several units is planned in the same popup
/// and sent in one go: one point on each unit in turn, then Confirm deals them all.
#[test]
fn a_spells_split_is_planned_in_the_popup() {
	use arbiter_x_kernel_rift::Decision;
	use arbiter_x_kernel_rift::cards::Effect;
	for seed in 0..200 {
		let mut app = test_app(seed);
		for _ in 0..300 {
			let session = app.session.as_mut().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if !(session.human_turn()
				&& matches!(
					session.decision(),
					Some(Decision::ChooseTarget {
						effect: Effect::Split { .. },
						..
					})
				)) {
				drive_human(&mut app, 1, false);
				continue;
			}
			app.refresh();
			if !app.damage_shown() {
				drive_human(&mut app, 1, false);
				continue;
			}
			let (_, rows, hits) = app.damage_rects_for_test();
			assert!(rows.len() > 1);
			let left = match &app.session.as_ref().unwrap().game.state().prompt {
				Some(arbiter_x_kernel_rift::state::Prompt::Resolve(resolving)) => resolving.left,
				other => panic!("no split waits: {other:?}"),
			};
			for point in 0..left as usize {
				let more = hits[(point % rows.len()) * 4 + 1];
				click(&mut app, more.center_x(), more.center_y());
			}
			picture(
				&mut app,
				shots_dir().join("damage-split-spell.png"),
				(1600, 900),
			);
			let before = app.session.as_ref().unwrap().game.journal().len();
			let (_, _, hits) = app.damage_rects_for_test();
			let confirm = hits[hits.len() - 2];
			click(&mut app, confirm.center_x(), confirm.center_y());
			let session = app.session.as_ref().unwrap();
			// The last point of a unit not served yet is the engine's own answer.
			let sent = session.game.journal().len() - before;
			assert!(
				sent == left as usize || sent + 1 == left as usize,
				"every point is sent"
			);
			assert!(!app.damage_shown(), "the split is dealt");
			return;
		}
	}
	panic!("no spell split between two units in 200 games");
}

/// Cards you may play from outside your hand wait behind an action bar icon with their
/// count; a tap shows them as cards in the question window. Shots: the icon, then open.
#[test]
fn playable_elsewhere_waits_in_the_bar() {
	for seed in 0..240 {
		let mut app = test_app(seed);
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 1, false);
			let board = app.board.as_ref().unwrap();
			if board.elsewhere == 0 {
				continue;
			}
			assert!(
				board
					.element(Key::BarIcon(board::BarIcon::Elsewhere))
					.is_some()
			);
			picture(
				&mut app,
				shots_dir().join("elsewhere-icon.png"),
				(1600, 900),
			);
			click_key(&mut app, Key::BarIcon(board::BarIcon::Elsewhere));
			let board = app.board.as_ref().unwrap();
			assert!(board.elements.iter().any(|element| matches!(
				(element.key, &element.kind),
				(Key::Action(_), board::Kind::Card { .. })
			)));
			picture(
				&mut app,
				shots_dir().join("elsewhere-open.png"),
				(1600, 900),
			);
			picture(
				&mut app,
				shots_dir().join("elsewhere-open-phone.png"),
				(390, 844),
			);
			return;
		}
	}
	panic!("no card playable from outside the hand in 240 games");
}

/// In the second seat you choose your mulligan while the other player still chooses: it
/// waits ("Ready") and goes as soon as you are asked.
#[test]
fn the_mulligan_can_be_chosen_early() {
	if !packs().exists() {
		return;
	}
	crate::riftbound::session::set_seat(arbiter_x_kernel::PlayerId(1));
	let mut app = App::new(real_cards(), 6);
	app.react_time = None;
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	app.refresh();
	let session = app.session.as_ref().unwrap();
	assert_eq!(
		session.mulligan_early(),
		Some(2),
		"{:?}",
		session.game.pending()
	);
	let card = session.view().players[&crate::riftbound::session::me().to_string()]
		.hand
		.cards[0]
		.id;
	draw_at(&mut app, 1600, 900);
	let rect = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Object(card))
		.unwrap()
		.rect;
	click(&mut app, rect.center_x(), rect.center_y());
	assert_eq!(app.checked, vec![card]);
	let confirm = app
		.board
		.as_ref()
		.unwrap()
		.element(Key::Confirm)
		.unwrap()
		.rect;
	click(&mut app, confirm.center_x(), confirm.center_y());
	assert_eq!(app.early_mulligan, Some(vec![card]));
	picture(
		&mut app,
		shots_dir().join("mulligan-ready.png"),
		(1600, 900),
	);
	// The other player decides; yours goes at once.
	let started = std::time::Instant::now();
	while !app
		.session
		.as_ref()
		.unwrap()
		.game
		.state()
		.player(crate::riftbound::session::me())
		.mulligan_done
	{
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"the mulligan never went"
		);
		app.session.as_mut().unwrap().tick(false);
		app.tick();
		std::thread::sleep(Duration::from_millis(5));
	}
	assert!(app.early_mulligan.is_none());
	crate::riftbound::session::set_seat(arbiter_x_kernel::PlayerId(0));
}

/// A revealed hand shows over the table; the card taken from it a step later (`ogn-156-298`
/// recycling it) gets its caption, and each card opens whole. Any press on the table puts it
/// away, and its icon brings it back.
#[test]
fn revealed_cards_show_over_the_table() {
	use arbiter_x_kernel_rift::Event;
	use arbiter_x_kernel_rift::cards::PutTo;
	let mut app = test_app(4);
	play_for_human(&mut app, 4);
	let them = crate::riftbound::session::them();
	let session = app.session.as_mut().unwrap();
	let cards: Vec<arbiter_x_kernel::CardId> = session
		.pool
		.iter()
		.take(3)
		.map(|card| card.id.clone())
		.collect();
	let revealed: Vec<Event> = cards
		.iter()
		.enumerate()
		.map(|(index, card)| Event::Revealed {
			by: them,
			object: arbiter_x_kernel::ObjectId(9000 + index as u32),
			card: card.clone(),
		})
		.collect();
	session.note_reveals(&revealed);
	session.note_reveals(&[Event::Put {
		object: arbiter_x_kernel::ObjectId(9001),
		card: cards[1].clone(),
		player: them,
		to: PutTo::DeckBottom,
	}]);
	let reveal = session.reveal.as_ref().unwrap();
	assert_eq!(reveal.cards.len(), 3);
	assert_eq!(reveal.cards[1].1, Some("recycled"));
	assert!(app.animating());
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/gui-shots");
	std::fs::create_dir_all(&dir).unwrap();
	picture(&mut app, dir.join("reveal-phone.png"), (390, 844));
	picture(&mut app, dir.join("reveal.png"), (1600, 900));
	let strip = app.reveal_strip().expect("on the table");
	// Each card shown opens whole.
	let card = strip.cards[1].center();
	app.long_press(card.x, card.y);
	assert_eq!(
		app.inspect.as_ref().map(|inspect| &inspect.card),
		Some(&cards[1]),
		"a revealed card opens on a long press"
	);
	app.inspect = None;
	let icon = Key::BarIcon(board::BarIcon::Reveal);
	let there = |app: &App| app.board.as_ref().unwrap().element(icon).is_some();
	assert!(!there(&app));
	// Not by `click`, which forgets the reveal first.
	let press = |app: &mut App, at: skia_safe::Point| {
		app.pressed(at.x, at.y);
		app.released(at.x, at.y);
	};
	press(&mut app, skia_safe::Point::new(300.0, 400.0));
	assert!(app.reveal_strip().is_none(), "put away");
	assert!(there(&app), "its icon");
	picture(&mut app, dir.join("reveal-away.png"), (1600, 900));
	let at = app.board.as_ref().unwrap().element(icon).unwrap().rect;
	press(&mut app, at.center());
	assert!(app.reveal_strip().is_some() && !there(&app), "back");
	app.reveal_away();
	// It is there to be seen again until the next turn.
	let session = app.session.as_mut().unwrap();
	session.reveal.as_mut().unwrap().at -= Duration::from_secs(20);
	session.note_reveals(&[]);
	assert!(session.reveal.is_some());
	session.note_reveals(&[Event::TurnStarted {
		player: them,
		number: 9,
	}]);
	assert!(session.reveal.is_none());
	app.follow_reveal();
	assert!(!there(&app));
}

/// The react popup opens when the opponent's spell waits on the chain and the human can
/// answer, and passes by itself when the time runs out.
#[test]
fn react_popup_passes_after_its_time() {
	let mut seen = 0;
	for seed in 0..40 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::ZERO);
		for _ in 0..600 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			if session.deciding().is_none() {
				break;
			}
			if app.react.is_some() {
				let before = app.session.as_ref().unwrap().revision;
				assert!(app.tick());
				assert!(app.react.is_none());
				assert_ne!(app.session.as_ref().unwrap().revision, before);
				seen += 1;
				break;
			}
			// The human ends each turn at once, so its runes stay up for a reaction.
			let human_turn = app.session.as_ref().unwrap().human_turn();
			if human_turn && app.legal_has_public(&Choice::EndTurn) {
				app.session.as_mut().unwrap().apply(Choice::EndTurn);
				app.refresh();
				continue;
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
	assert!(seen > 0, "no react popup in 40 games");
}

/// The one sound: asked only while the game waits for the human, and in the bot's turn
/// too (a window to react).
#[test]
fn a_wait_in_their_turn_is_heard() {
	let mut heard = 0;
	for seed in 0..40 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::ZERO);
		arbiter_x_kit::sound::take();
		for _ in 0..600 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			if session.deciding().is_none() {
				break;
			}
			let human_turn = session.human_turn();
			if human_turn && app.legal_has_public(&Choice::EndTurn) {
				app.session.as_mut().unwrap().apply(Choice::EndTurn);
				app.refresh();
			} else if human_turn {
				play_for_human(&mut app, 1);
				app.refresh();
			} else {
				app.tick();
			}
			let asked = arbiter_x_kit::sound::take();
			if asked.is_empty() {
				continue;
			}
			assert_eq!(asked, [crate::sound::ASKED]);
			let session = app.session.as_ref().unwrap();
			let turn = app.board.as_ref().unwrap().view.turn_player;
			assert!(session.human_turn(), "seed {seed}: nothing waits for you");
			if turn != crate::riftbound::session::me() {
				heard += 1;
			}
		}
	}
	assert!(heard > 0, "no wait in the bot's turn in 40 games");
}

/// Cards looked at (a dig) all show on their panel while the question waits: the ones that
/// can't be taken too (they were under the panel, which is drawn again over the dim). Shot:
/// the panel.
#[test]
fn looked_at_cards_all_show() {
	for seed in 0..200 {
		let mut app = test_app(seed);
		for _ in 0..400 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			play_for_human(&mut app, 1);
			let session = app.session.as_ref().unwrap();
			if !matches!(
				session.decision(),
				Some(arbiter_x_kernel_rift::Decision::Dig { .. })
			) || !session.human_turn()
			{
				continue;
			}
			let board = app.board.as_ref().unwrap();
			let Some(at) = board
				.elements
				.iter()
				.position(|element| element.key == Key::Panel)
			else {
				continue;
			};
			let panel = board.elements[at].rect;
			let Some(card) = board.elements[at + 1..]
				.iter()
				.take_while(|element| matches!(element.kind, board::Kind::Card { .. }))
				.find(|element| !element.actionable())
				.map(|element| element.rect)
			else {
				continue;
			};
			let png = render_png(&mut app, 1600, 900);
			std::fs::write(shots_dir().join("dig-all-cards.png"), &png).unwrap();
			let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&png)).unwrap();
			let mut surface = skia_safe::surfaces::raster_n32_premul((1600, 900)).unwrap();
			surface.canvas().draw_image(&image, (0, 0), None);
			let bitmap = surface.peek_pixels().unwrap();
			let placed = place(1600.0, 900.0, (0.0, 0.0, 0.0, 0.0));
			let color = |x: f32, y: f32| {
				bitmap.get_color((
					(placed.x + x * placed.scale) as i32,
					(placed.y + y * placed.scale) as i32,
				))
			};
			// The panel's own color, beside its title, against a column down the card.
			let plain = color(panel.left + 6.0, panel.top + 6.0);
			let differs = (1..10)
				.filter(|step| {
					color(
						card.center_x(),
						card.top + card.height() * *step as f32 / 10.0,
					) != plain
				})
				.count();
			assert!(
				differs >= 5,
				"seed {seed}: the card that can't be taken is not drawn"
			);
			return;
		}
	}
	panic!("no dig with a card that can't be taken");
}

/// The react popup is in the middle of the table, for a showdown as for a card, even over
/// a card that can be used: Wait puts it away.
#[test]
fn the_react_popup_is_always_in_the_middle() {
	let (mut showdowns, mut cards, mut over_a_card) = (0, 0, 0);
	for seed in 0..60 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::from_secs(60));
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			app.refresh();
			if app.react_shown() {
				let panel = app.react_rects().0;
				let off = panel.center_x() - app.layout().play.center_x();
				assert!(off.abs() < 0.5, "seed {seed}: {off} from the middle");
				if app.react.as_ref().unwrap().focus.is_some() {
					showdowns += 1;
				} else {
					cards += 1;
				}
				let under = |element: &board::Element| {
					element.actionable()
						&& matches!(element.key, Key::Object(_))
						&& element.rect.intersects(panel)
				};
				let board = app.board.as_ref().unwrap();
				over_a_card += usize::from(board.elements.iter().any(under));
			}
			if showdowns >= 5 && cards >= 5 && over_a_card >= 2 {
				return;
			}
			drive_human(&mut app, 1, false);
		}
	}
	panic!("{showdowns} showdowns, {cards} cards, {over_a_card} over a card seen");
}

/// A click on the react popup stops its countdown and leaves it open; dragged, it moves, over
/// the log too and never off the screen, and keeps its place through Minimize; a click on the
/// table minimizes it; the next offer opens in the middle.
#[test]
fn the_react_popup_waits_moves_and_minimizes() {
	let mut moved = false;
	for seed in 0..60 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::from_secs(60));
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			app.refresh();
			if !app.react_shown() {
				drive_human(&mut app, 1, false);
				continue;
			}
			let home = app.react_rects().0;
			let middle = app.layout().play.center_x();
			assert!((home.center_x() - middle).abs() < 0.5, "seed {seed}");
			if moved {
				return;
			}
			let before = app.session.as_ref().unwrap().game.journal().len();
			let waiting = |app: &App| app.react.as_ref().unwrap().waiting;
			assert!(!waiting(&app));
			// A click on it, beside its buttons.
			let (x, y) = (home.left + 8.0, home.bottom - 6.0);
			click(&mut app, x, y);
			assert!(waiting(&app) && app.react_shown(), "it waits, open");
			assert_eq!(app.react_rects().0, home, "a click moves nothing");
			// Dragged over the log, then let go: only it moved.
			let drag = |app: &mut App, from: (f32, f32), to: (f32, f32)| {
				frame(app);
				app.pressed(from.0, from.1);
				app.pointer_moved((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
				app.pointer_moved(to.0, to.1);
				app.released(to.0, to.1);
				frame(app);
			};
			drag(&mut app, (x, y), (x - 300.0, y + 120.0));
			let there = app.react_rects().0;
			assert!((there.left - (home.left - 300.0)).abs() < 0.5, "{there:?}");
			assert!((there.top - (home.top + 120.0)).abs() < 0.5, "{there:?}");
			assert!(app.react_shown() && app.drag.is_none());
			picture(&mut app, shots_dir().join("react-moved.png"), (1600, 900));
			// From where it is now, past the corner: it stops at the edge.
			drag(
				&mut app,
				(there.left + 8.0, there.bottom - 6.0),
				(-900.0, 3000.0),
			);
			let edge = app.react_rects().0;
			assert!(edge.left >= 0.0 && edge.bottom <= app.height, "{edge:?}");
			// Minimize, then its icon: the same place.
			let (_, minimize, _) = app.react_rects();
			click(&mut app, minimize.center_x(), minimize.center_y());
			assert!(!app.react_shown(), "Minimize");
			click_key(&mut app, Key::BarIcon(board::BarIcon::React));
			assert!(app.react_shown() && waiting(&app));
			assert_eq!(app.react_rects().0, edge);
			// The table, beside it.
			let top = app.layout().play.top + 2.0;
			click(&mut app, middle, top);
			assert!(
				!app.react_shown() && waiting(&app),
				"the table minimizes it"
			);
			let after = app.session.as_ref().unwrap().game.journal().len();
			assert_eq!(before, after, "nothing was answered");
			moved = true;
			let pass = Choice::Pass;
			app.session.as_mut().unwrap().apply(pass);
			app.refresh();
		}
	}
	panic!("popup moved: {moved}, and no other after it");
}

/// A popup that waits calls its player: a ring moves around its emblem, then around its icon
/// once minimized, drawn at the lower frame rate; still without animations, where nothing is
/// drawn again.
#[test]
fn the_react_popup_calls_while_it_waits() {
	for seed in 0..60 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::from_secs(60));
		for _ in 0..300 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			app.refresh();
			if !app.react_shown() {
				drive_human(&mut app, 1, false);
				continue;
			}
			let panel = app.react_rects().0;
			click(&mut app, panel.left + 8.0, panel.bottom - 6.0);
			let mut shots = Vec::new();
			for (name, hidden) in [("open", false), ("icon", true)] {
				if hidden {
					let (_, minimize, _) = app.react_rects();
					click(&mut app, minimize.center_x(), minimize.center_y());
				}
				assert_eq!(app.react_shown(), !hidden);
				app.animate = false;
				app.react_fly = None;
				assert!(!app.ambient_only(), "still: nothing to draw again");
				let still = render_png(&mut app, 1600, 900);
				app.animate = true;
				assert!(app.animating(), "{name}: the ring moves");
				let mut at = |millis: u64| {
					app.react.as_mut().unwrap().waits_since =
						crate::platform::Instant::now() - Duration::from_millis(millis);
					render_png(&mut app, 1600, 900)
				};
				let (out, rest) = (at(500), at(1900));
				assert!(out != rest && still != rest, "{name}: a ring shows");
				std::fs::write(shots_dir().join(format!("react-ring-{name}.png")), &out).unwrap();
				shots.push(out);
			}
			assert_ne!(shots[0], shots[1]);
			return;
		}
	}
	panic!("no react popup");
}

/// The reaction popup says what the chain's top item does; a showdown's shows crossed swords
/// and each side's Might, not the battlefield's card; Wait minimizes it at once, and its
/// panel flies to its icon. Shots: the effect, the showdown, the flight.
#[test]
fn the_react_popup_says_what_and_flies_away() {
	let (mut said, mut fought) = (false, false);
	for seed in 0..60 {
		let mut app = test_app(seed);
		app.react_time = Some(Duration::from_secs(60));
		for _ in 0..600 {
			let session = app.session.as_mut().unwrap();
			session.bot_delay = Duration::ZERO;
			if session.deciding().is_none() {
				break;
			}
			if let Some(react) = app.react.as_ref().filter(|react| !react.hidden) {
				let focus = react.focus.is_some();
				assert_eq!(react.sides.is_some(), focus);
				if !focus {
					assert!(
						react.effect.is_some(),
						"seed {seed}: the item's effect in words"
					);
				}
				if (focus && !fought) || (!focus && !said) {
					app.animate = false;
					picture(
						&mut app,
						shots_dir().join(if focus {
							"react-showdown.png"
						} else {
							"react-effect.png"
						}),
						(1600, 900),
					);
					app.animate = true;
					let (_, wait, _) = app.react_rects();
					click(&mut app, wait.center_x(), wait.center_y());
					let react = app.react.as_ref().unwrap();
					assert!(react.waiting && react.hidden, "Wait minimizes it");
					assert!(app.react_fly.is_some());
					assert!(
						app.board
							.as_ref()
							.unwrap()
							.element(Key::BarIcon(board::BarIcon::React))
							.is_some()
					);
					std::thread::sleep(Duration::from_millis(90));
					picture(&mut app, shots_dir().join("react-fly.png"), (1600, 900));
					if focus {
						fought = true;
					} else {
						said = true;
					}
				}
				if said && fought {
					return;
				}
			}
			let human_turn = app.session.as_ref().unwrap().human_turn();
			if human_turn && app.react.is_some() {
				app.session.as_mut().unwrap().apply(Choice::Pass);
				app.refresh();
			} else if human_turn {
				play_for_human(&mut app, 1);
				app.refresh();
			} else {
				app.tick();
			}
		}
	}
	panic!("no reaction popup of both kinds in 60 games ({said}, {fought})");
}

/// Cancel on the cost of a trigger ("you may pay … to …") takes back the yes given to it and
/// nothing before: the turn and what was played in it stay.
#[test]
fn cancel_on_a_triggers_cost_keeps_the_turn() {
	use arbiter_x_kernel_rift::state::{PaidAction, Prompt};
	if !packs().exists() {
		return;
	}
	let mut seen = 0;
	for seed in 0..80u64 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let decks = playable_decks(&app);
		let yours = decks[(seed as usize * 7) % decks.len()];
		let theirs = decks[(seed as usize * 13 + 5) % decks.len()];
		if app.start(Some((yours, theirs)), BotKind::Tactical).is_err() {
			continue;
		}
		app.animate = false;
		for _ in 0..900 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			let state = session.game.state();
			let asked = session.human_turn()
				&& matches!(
					&state.prompt,
					Some(Prompt::Pay(payment)) if matches!(
						payment.action,
						PaidAction::Trigger { .. } | PaidAction::Resolving { .. }
					)
				);
			if !asked {
				drive_human(&mut app, 1, false);
				continue;
			}
			let (turn, journal) = (state.turn.number, session.game.journal().len());
			if session.can_cancel_payment() {
				let session = app.session.as_mut().unwrap();
				session.cancel_payment();
				let state = session.game.state();
				assert_eq!(state.turn.number, turn, "seed {seed}: Cancel left the turn");
				// The yes, and what was added to pay since: a few answers at most.
				assert!(
					session.game.journal().len() + 8 >= journal,
					"seed {seed}: Cancel took back {} answers",
					journal - session.game.journal().len()
				);
				assert!(
					matches!(
						session.decision(),
						Some(arbiter_x_kernel_rift::Decision::UseAbility { .. })
					),
					"seed {seed}: the cost's question is asked again, not {:?}",
					session.decision()
				);
				seen += 1;
			}
			drive_human(&mut app, 1, false);
			break;
		}
		if seen >= 2 {
			return;
		}
	}
	assert!(seen > 0, "no trigger's cost was paid by hand in 80 games");
}

/// While a cost is paid, an ability that adds Energy or Power has its row on the payment
/// panel: Use adds at once and the payment is asked again, then Pay finishes it.
#[test]
fn a_payment_uses_what_adds_resources() {
	if !packs().exists() {
		return;
	}
	let mut seen = false;
	'games: for seed in 0..60u64 {
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let decks = playable_decks(&app);
		let yours = decks[(seed as usize * 7) % decks.len()];
		let theirs = decks[(seed as usize * 13 + 5) % decks.len()];
		if app.start(Some((yours, theirs)), BotKind::Tactical).is_err() {
			continue;
		}
		app.animate = false;
		for _ in 0..900 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			let sources = session
				.legal()
				.iter()
				.filter(|choice| matches!(choice, Choice::Activate { .. }))
				.count();
			if session.human_turn()
				&& matches!(
					session.decision(),
					Some(arbiter_x_kernel_rift::Decision::PayPower { .. })
				)
				&& sources > 0
			{
				draw_at(&mut app, 1600, 900);
				picture(
					&mut app,
					shots_dir().join("pay-with-a-source.png"),
					(1600, 900),
				);
				let (rows, _) = app.payment_rects_for_test();
				let (_, button) = rows.iter().find(|(pays, _)| !*pays).expect("a Use row");
				let journal = app.session.as_ref().unwrap().game.journal().len();
				click(&mut app, button.center_x(), button.center_y());
				let session = app.session.as_ref().unwrap();
				assert!(
					session.game.journal().len() > journal,
					"seed {seed}: Use is sent"
				);
				// Still paying (with one source less), or paid by itself once nothing is left
				// to choose.
				let left = session
					.legal()
					.iter()
					.filter(|choice| matches!(choice, Choice::Activate { .. }))
					.count();
				assert!(
					left < sources
						|| !matches!(
							session.decision(),
							Some(arbiter_x_kernel_rift::Decision::PayPower { .. })
						)
				);
				seen = true;
				break 'games;
			}
			play_for_human(&mut app, 1);
		}
	}
	assert!(seen, "no game paid with an ability that adds");
}

/// Several of your abilities triggered at once: the question says that the one picked goes
/// on the chain first, and so resolves last.
#[test]
fn the_trigger_order_question_says_what_resolves_last() {
	for seed in 0..120 {
		let mut app = test_app(seed);
		app.animate = false;
		for _ in 0..400 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if session.human_turn()
				&& matches!(
					session.decision(),
					Some(arbiter_x_kernel_rift::Decision::OrderTriggers { .. })
				) {
				let asked = session.prompt();
				assert!(
					asked.contains("on the chain first") && asked.contains("resolves last"),
					"{asked}"
				);
				return;
			}
			drive_human(&mut app, 1, false);
		}
	}
	panic!("no game ordered two triggers");
}

/// A card with several targets, once dropped: a line for each target in the question window,
/// the one asked now marked, each filled with the card chosen; a click on a filled line asks
/// it again.
#[test]
fn a_played_card_has_a_line_for_each_target() {
	use crate::riftbound::app::pause::Panel;
	use arbiter_x_kernel_rift::{Decision, PlayStep};
	if !packs().exists() {
		return;
	}
	let mut seen = 0;
	for seed in 0..120u64 {
		if seen >= 3 {
			break;
		}
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		let decks = playable_decks(&app);
		let yours = decks[(seed as usize * 7) % decks.len()];
		let theirs = decks[(seed as usize * 13 + 5) % decks.len()];
		if app.start(Some((yours, theirs)), BotKind::Tactical).is_err() {
			continue;
		}
		app.animate = false;
		for _ in 0..900 {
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
			let several = board.hand.iter().copied().find_map(|key| {
				let Key::Object(id) = key else {
					return None;
				};
				let view = board.element(key)?.card_view()?;
				let def = session.pool.get(&view.card)?;
				(def.effect
					.as_ref()
					.is_some_and(|effect| effect.slots().len() >= 2)
					&& def.cost_action.is_none()
					&& board.legal.contains(&Choice::Play { card: id }))
				.then_some(id)
			});
			let Some(card) = several else {
				drive_human(&mut app, 1, false);
				continue;
			};
			let Some((from, to)) = drag_for(&app, &Choice::Play { card }) else {
				drive_human(&mut app, 1, false);
				continue;
			};
			drag(&mut app, from, to);
			app.refresh();
			let first_asked = |app: &App| {
				let session = app.session.as_ref().unwrap();
				matches!(
					session.decision(),
					Some(Decision::Play {
						step: PlayStep::Target { slot: 0 },
						..
					})
				)
			};
			if !first_asked(&app) {
				continue;
			}
			let session = app.session.as_ref().unwrap();
			let (_, lines) = session.play_lines();
			assert!(lines.len() >= 2, "seed {seed}: {lines:?}");
			assert!(lines[0].now && lines[0].chosen.is_none(), "{lines:?}");
			assert!(
				lines[1..]
					.iter()
					.all(|line| !line.now && line.mark.is_none())
			);
			let Some(unit) = session.legal().iter().find_map(|choice| match choice {
				Choice::Target { unit } => Some(*unit),
				_ => None,
			}) else {
				continue;
			};
			if app
				.board
				.as_ref()
				.unwrap()
				.element(Key::Object(unit))
				.is_none()
			{
				continue;
			}
			click_key(&mut app, Key::Object(unit));
			app.refresh();
			let session = app.session.as_ref().unwrap();
			let (_, lines) = session.play_lines();
			// The second target is asked (or the first waits for Confirm): the first line holds
			// the card picked.
			if lines.is_empty() {
				continue;
			}
			let name = session
				.pool
				.get(&session.game.state().objects[unit.0 as usize].card)
				.unwrap()
				.name
				.clone();
			assert_eq!(
				lines[0].chosen.as_deref(),
				Some(format!("[[{name}]]").as_str()),
				"seed {seed}: {lines:?}"
			);
			let mark = lines[0].mark.expect("a filled line goes back to its pick");
			let shot = render_png(&mut app, 1600, 900);
			if seen == 0 {
				std::fs::write(shots_dir().join("target-lines.png"), shot).unwrap();
			}
			let row = app
				.panels
				.rect_of(&Panel::AskLine(mark))
				.expect("the filled line is drawn and takes a click");
			// The name in the line is a link: the pointer on it finds the card.
			let linked = app
				.shown_cards
				.borrow()
				.iter()
				.rev()
				.find(|(rect, _)| row.contains(rect.center()))
				.cloned();
			let (name_at, named) = linked.expect("the chosen card is a link in its line");
			assert_eq!(
				named,
				app.session.as_ref().unwrap().game.state().objects[unit.0 as usize].card
			);
			app.pointer_moved(name_at.center_x(), name_at.center_y());
			assert_eq!(
				app.detail.as_ref().map(|(card, _)| card.clone()),
				Some(named),
				"seed {seed}: the pointer on a name shows its card"
			);
			click(&mut app, row.left + 6.0, row.center_y());
			app.refresh();
			assert!(
				first_asked(&app),
				"seed {seed}: the first target is asked again"
			);
			let (_, lines) = app.session.as_ref().unwrap().play_lines();
			assert!(lines[0].now && lines[0].chosen.is_none(), "{lines:?}");
			seen += 1;
			break;
		}
	}
	assert!(seen > 0, "no card with several targets was played");
}

/// A table where you, first to play, have these real cards: in the base, the hand and the
/// trash, with ten runes of the first card's domains.
fn table_with(base: &[&str], hand: &[&str], trash: &[&str]) -> App {
	table_for(base[0], base, hand, trash)
}

/// `table_with`, with runes of this card's domains.
pub(super) fn table_for(card: &str, base: &[&str], hand: &[&str], trash: &[&str]) -> App {
	let ids = |ids: &[&str]| {
		let ids: Vec<_> = ids
			.iter()
			.map(|id| arbiter_x_kernel::CardId::new(*id))
			.collect();
		std::collections::BTreeMap::from([(crate::riftbound::session::me(), ids)])
	};
	table_of(
		card,
		arbiter_x_kernel_rift::TestOverrides {
			base: ids(base),
			hand: ids(hand),
			trash: ids(trash),
			..Default::default()
		},
	)
}

/// A table with these cards laid out: you play first, with ten runes of this card's
/// domains where `laid` says none; a legend leads both decks.
pub(super) fn table_of(card: &str, laid: arbiter_x_kernel_rift::TestOverrides) -> App {
	use crate::riftbound::session::{Session, me};
	let cards = real_cards();
	let Cards::Pack(catalog) = &cards else {
		panic!("no pack");
	};
	let pool = &catalog.pack.pool;
	let def = pool.get(&arbiter_x_kernel::CardId::new(card)).unwrap();
	let domains = &def.domains;
	let mut deck = catalog
		.decks
		.iter()
		.filter(|deck| deck.playable())
		.find(|deck| {
			deck.legend()
				.and_then(|legend| pool.get(legend))
				.is_some_and(|legend| domains.iter().all(|domain| legend.domains.contains(domain)))
		})
		.and_then(|deck| deck.list.clone())
		.unwrap();
	let legend = def.card_type == arbiter_x_kernel_rift::cards::CardType::Legend;
	if legend {
		deck.legend = def.id.clone();
	}
	let decks = vec![deck.clone(), deck];
	let setup = arbiter_x_kernel_rift::GameSetup {
		ask_single: vec![me()],
		mode: arbiter_x_kernel_rift::Mode::Duel,
		decks,
		overrides: arbiter_x_kernel_rift::TestOverrides {
			first_player: Some(me()),
			skip_mulligan: true,
			skip_deck_validation: legend,
			runes: [(me(), 10)].into_iter().chain(laid.runes.clone()).collect(),
			..laid
		},
	};
	let session = Session::new(
		catalog.pack.pool.clone(),
		setup,
		1,
		BotKind::Tactical,
		["Mine".into(), "Theirs".into()],
	)
	.unwrap();
	let mut app = App::new(cards, 1);
	app.react_time = None;
	app.enter(session);
	app.animate = false;
	app
}

/// An ability whose cost takes chosen cards asks for them as a cost, never with the words of
/// its effect: the window, its verb and the answers say what happens to the card clicked, the
/// target and the cards chosen before are lines, and the payment names what else is taken.
#[test]
fn an_abilitys_cost_is_asked_as_a_cost() {
	if !packs().exists() {
		return;
	}
	use crate::riftbound::app::pause::Panel;
	use arbiter_x_kernel_rift::state::Prompt;
	const LUCIAN: &str = "rb:sfd-113-221";
	const FIORA: &str = "rb:sfd-110-221";
	const GUST: &str = "rb:ogn-169-298";
	const BURN: &str = "rb:ogn-005-298";
	let units = [LUCIAN, FIORA];
	let spells = [GUST, BURN, GUST, BURN];
	// The card, its cost as asked, and how many lines stand before it (its targets).
	let cases = [
		("rb:sfd-178-221", 0, "Kill a friendly unit", 1),
		("rb:rad-150-167", 1, "Exhaust a friendly unit", 1),
		("rb:sfd-150-221", 0, "Recycle 2 from your trash", 1),
		("rb:ogn-099-298", 0, "Recycle 3 from your trash", 0),
		("rb:ogn-113-298", 0, "Kill a friendly unit or gear", 0),
		("rb:ven-007-166", 0, "Discard 1", 0),
		("rb:ven-110-166", 0, "Discard a spell", 0),
	];
	for (card, ability, text, targets) in cases {
		let mut app = table_with(&[card, units[0], units[1]], &spells, &spells);
		let session = app.session.as_mut().unwrap();
		let using = session
			.legal()
			.into_iter()
			.find(|choice| {
				matches!(choice, Choice::Activate { source, index, .. }
					if *index == ability
						&& session.game.state().objects[source.0 as usize].card.0.as_ref() == card)
			})
			.unwrap_or_else(|| panic!("{card} cannot be used"));
		session.pick(using, false);
		let verb = text.split(' ').next().unwrap();
		let needed = arbiter_x_kernel_rift::open_activation(&session.pool, session.game.state())
			.and_then(|open| open.cost)
			.unwrap_or_else(|| panic!("{card} does not ask for its cost"))
			.needed as usize;
		for at in 0..needed {
			app.refresh();
			let session = app.session.as_mut().unwrap();
			let prompt = session.prompt();
			assert!(prompt.contains(&format!("[Cost] {text}")), "{prompt}");
			let question = crate::riftbound::app::question_of(session).unwrap();
			assert_eq!(question.verb, verb);
			let lines = &question.lines;
			assert_eq!(lines.len(), targets + needed, "{card}: {lines:?}");
			for (index, line) in lines.iter().enumerate() {
				assert_eq!(line.now, index == targets + at, "{card}: {lines:?}");
				assert_eq!(line.chosen.is_some(), index < targets + at, "{lines:?}");
				assert_eq!(line.label.starts_with("[Cost] "), index >= targets);
			}
			let answers = session.legal();
			let pick = answers
				.iter()
				.find(|choice| matches!(choice, Choice::Target { .. }))
				.cloned()
				.unwrap();
			let label = session.label(&pick);
			assert!(label.starts_with(&format!("{verb} ")), "{label}");
			let first = pick.clone();
			session.pick(pick, false);
			// The first card paid goes back with a click on its line, and is picked again.
			if at == 0 && needed > 1 {
				app.refresh();
				draw_at(&mut app, 1600, 900);
				let lines = app.session.as_ref().unwrap().play_lines().1;
				let mark = lines[targets].mark.expect("the first card paid is a pick");
				let row = app.panels.rect_of(&Panel::AskLine(mark)).unwrap();
				click(&mut app, row.left + 6.0, row.center_y());
				let session = app.session.as_mut().unwrap();
				let lines = session.play_lines().1;
				assert!(lines[targets].now, "{card}: not taken back: {lines:?}");
				assert_eq!(lines[targets].chosen, None);
				session.pick(first, false);
			}
		}
		let session = app.session.as_mut().unwrap();
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
		}
		app.refresh();
		if matches!(
			app.session.as_ref().unwrap().game.state().prompt,
			Some(Prompt::Pay(_))
		) {
			let also = app.payment_takes().expect("the payment names the card");
			assert!(
				also.starts_with(&format!("Also: {} ", verb.to_lowercase())),
				"{also}"
			);
		}
	}
}

/// Two costs of one ability read apart: "Equip: [Rainbow] or exhaust a friendly unit".
#[test]
fn two_costs_of_one_ability_read_apart() {
	if !packs().exists() {
		return;
	}
	let app = table_with(&["rb:rad-150-167", "rb:sfd-113-221"], &[], &[]);
	let session = app.session.as_ref().unwrap();
	let labels: Vec<String> = session
		.legal()
		.iter()
		.filter(|choice| matches!(choice, Choice::Activate { .. }))
		.map(|choice| session.label(choice))
		.collect();
	assert!(
		labels
			.iter()
			.any(|label| label.contains(": [Rainbow]: Attach this")),
		"{labels:?}"
	);
	assert!(
		labels
			.iter()
			.any(|label| label.contains(": Exhaust a friendly unit: Attach this")),
		"{labels:?}"
	);
}

/// A card named in a text is marked as a link, whole words only, the longest name first, and
/// never inside a keyword or a cost.
#[test]
fn a_text_links_the_cards_it_names() {
	use arbiter_x_play::words::link_names;
	let names = ["Gold Mine", "Gold", "Fury"];
	assert_eq!(
		link_names("Play Gold Mine, then a Gold token.", &names),
		"Play [[Gold Mine]], then a [[Gold]] token."
	);
	assert_eq!(
		link_names("{1}[Fury]: Golden [Gold]", &names),
		"{1}[Fury]: Golden [Gold]"
	);
	assert_eq!(link_names("[[Gold]] Fury's", &names), "[[Gold]] [[Fury]]'s");
	let said = crate::riftbound::session::linked_line(
		"You played Gold Mine.",
		vec![
			("Gold".to_string(), arbiter_x_kernel::CardId("a".into())),
			(
				"Gold Mine".to_string(),
				arbiter_x_kernel::CardId("b".into()),
			),
		],
	);
	assert_eq!(said.text, "You played Gold Mine.");
	assert_eq!(said.links, [(11..20, "b".to_string())]);
}

/// A log line that names a card draws its small card before the name, and the pointer on the
/// name shows that card.
#[test]
fn a_log_line_links_the_cards_it_names() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 3);
	app.react_time = None;
	let decks = playable_decks(&app);
	app.start(
		Some((decks[3 % decks.len()], decks[8 % decks.len()])),
		BotKind::Tactical,
	)
	.unwrap();
	app.animate = false;
	drive_human(&mut app, 60, false);
	app.refresh();
	let session = app.session.as_ref().unwrap();
	let named: Vec<_> = session
		.log
		.iter()
		.filter(|line| !line.links.is_empty())
		.collect();
	assert!(!named.is_empty(), "no line names a card");
	for line in &named {
		for (range, card) in &line.links {
			let card = arbiter_x_kernel::CardId::new(card.as_str());
			let named = &session.pool.get(&card).expect("a card").name;
			assert_eq!(&line.text[range.clone()], named);
		}
	}
	draw_at(&mut app, 1600, 900);
	let view = app.log.viewport();
	let links: Vec<_> = app
		.shown_cards
		.borrow()
		.iter()
		.filter(|(rect, _)| view.contains(rect.center()))
		.cloned()
		.collect();
	assert!(!links.is_empty(), "no name of the log is a link");
	let (rect, card) = links.last().unwrap().clone();
	app.pointer_moved(rect.right - 2.0, rect.center_y());
	assert_eq!(
		app.detail.as_ref().map(|(shown, _)| shown.clone()),
		Some(card)
	);
}

/// Every card of the packs that chooses several targets as it is played: a line for each,
/// none empty, no two alike (a friendly unit and an enemy one are told apart). The list is
/// written beside the screenshots, to be read.
#[test]
fn every_card_names_each_of_its_targets() {
	if !packs().exists() {
		return;
	}
	let mut app = App::new(real_cards(), 1);
	let decks = playable_decks(&app);
	app.start(Some((decks[0], decks[1])), BotKind::Tactical)
		.unwrap();
	let session = app.session.as_ref().unwrap();
	let mut cards: Vec<_> = session
		.pool
		.iter()
		.filter(|card| {
			card.effect
				.as_ref()
				.is_some_and(|effect| effect.slots().len() >= 2)
		})
		.collect();
	cards.sort_by(|a, b| a.name.cmp(&b.name));
	cards.dedup_by(|a, b| a.name == b.name);
	assert!(
		cards.len() > 20,
		"{} cards with several targets",
		cards.len()
	);
	let mut list = String::new();
	for card in cards {
		let effect = card.effect.as_ref().unwrap();
		let (heading, labels) = crate::riftbound::session::target_labels(effect);
		list.push_str(&format!("{}\n", card.name));
		if !heading.is_empty() {
			list.push_str(&format!("    {heading}\n"));
		}
		for label in &labels {
			list.push_str(&format!("    - {label}\n"));
		}
		assert_eq!(labels.len(), effect.slots().len(), "{}", card.name);
		assert!(
			labels.iter().all(|label| !label.is_empty()),
			"{}: {labels:?}",
			card.name
		);
		let mut apart = labels.clone();
		apart.sort();
		apart.dedup();
		assert_eq!(apart.len(), labels.len(), "{}: {labels:?}", card.name);
	}
	std::fs::write(shots_dir().join("target-lines.txt"), list).unwrap();
}

/// "Any number" of targets (`unl-054-219`): one line at first, and one more each time a
/// target is picked, never the forty the card could take.
#[test]
fn any_number_of_targets_adds_a_line_at_a_time() {
	use arbiter_x_kernel_rift::{Decision, PlayStep};
	if !packs().exists() {
		return;
	}
	// A deck of the packs with the card in it, as a player's own.
	let folder = std::env::temp_dir().join("axtable-tentacles");
	std::fs::create_dir_all(&folder).unwrap();
	let list = std::fs::read_to_string(
		packs().join("riftbound-meta.decks/decks/ahri-nine-tailed-fox/intermediate.txt"),
	)
	.unwrap();
	let charm = said("3 {ogn-043-298}");
	assert!(list.contains(&charm));
	std::fs::write(
		folder.join("Tentacles.txt"),
		list.replace(&charm, "3 unl-054-219"),
	)
	.unwrap();
	let mut seen = false;
	for seed in 0..200u64 {
		let cards = cards_for(folder.clone());
		let mut app = App::new(cards, seed);
		app.react_time = None;
		let yours = crate::riftbound::launch::find_deck(&app, "Tentacles").unwrap();
		let decks = playable_decks(&app);
		let theirs = decks[(seed as usize * 13 + 5) % decks.len()];
		if app.start(Some((yours, theirs)), BotKind::Tactical).is_err() {
			continue;
		}
		app.animate = false;
		for _ in 0..900 {
			let session = app.session.as_ref().unwrap();
			if session.deciding().is_none() {
				break;
			}
			if !(session.human_turn() && matches!(session.decision(), Some(Decision::MainAction))) {
				drive_human(&mut app, 1, false);
				continue;
			}
			app.refresh();
			let board = app.board.as_ref().unwrap();
			let card = board.hand.iter().copied().find_map(|key| {
				let Key::Object(id) = key else {
					return None;
				};
				let view = board.element(key)?.card_view()?;
				(view.card == id_of("unl-054-219")
					&& board.legal.contains(&Choice::Play { card: id }))
				.then_some(id)
			});
			let Some((from, to)) = card.and_then(|card| drag_for(&app, &Choice::Play { card }))
			else {
				drive_human(&mut app, 1, false);
				continue;
			};
			drag(&mut app, from, to);
			app.refresh();
			let targets = |app: &App| -> Vec<arbiter_x_kernel::ObjectId> {
				let session = app.session.as_ref().unwrap();
				if !matches!(
					session.decision(),
					Some(Decision::Play {
						step: PlayStep::Target { .. },
						..
					})
				) {
					return Vec::new();
				}
				session
					.legal()
					.iter()
					.filter_map(|choice| match choice {
						Choice::Target { unit } => Some(*unit),
						_ => None,
					})
					.filter(|unit| {
						app.board
							.as_ref()
							.unwrap()
							.element(Key::Object(*unit))
							.is_some()
					})
					.collect()
			};
			// Two enemy units to move, at least: else another turn.
			let first = targets(&app);
			if first.len() < 2 {
				break;
			}
			click_key(&mut app, Key::Object(first[0]));
			app.refresh();
			let second = targets(&app);
			if second.is_empty() {
				break;
			}
			let (heading, lines) = app.session.as_ref().unwrap().play_lines();
			assert!(heading.contains("any number of"), "{heading}");
			// The drop itself may have picked a first unit: a line for each pick, and the one
			// asked now.
			let shown = lines.len();
			assert_eq!(
				shown,
				app.session.as_ref().unwrap().marks().len() + 1,
				"{lines:?}"
			);
			assert!(lines[..shown - 1].iter().all(|line| line.chosen.is_some()));
			assert!(lines[shown - 1].now, "seed {seed}: {lines:?}");
			// The pointer away from the unit clicked: its card would cover the window.
			app.pointer_moved(4.0, 4.0);
			picture(&mut app, shots_dir().join("tentacles-1.png"), (1600, 900));
			click_key(&mut app, Key::Object(second[0]));
			app.refresh();
			let (_, lines) = app.session.as_ref().unwrap().play_lines();
			if !lines.is_empty() {
				assert_eq!(lines.len(), shown + 1, "seed {seed}: {lines:?}");
				assert!(lines[..shown].iter().all(|line| line.chosen.is_some()));
				picture(&mut app, shots_dir().join("tentacles-2.png"), (1600, 900));
			}
			seen = true;
			break;
		}
		if seen {
			break;
		}
	}
	assert!(seen, "the spell never had two enemy units to move");
}
