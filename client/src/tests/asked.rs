//! What each question of a card says: the words, the lines and the answers a player reads.

use super::questions::table_of;
use super::*;
use crate::riftbound::app::question_of;
use crate::riftbound::session::{Session, me, target_labels, them};
use arbiter_x_kernel_rift::cards::Effect;
use arbiter_x_kernel_rift::narrate::effect_text;

/// One question asked on the way: its words, the card shown with it, its lines, its answers.
#[derive(Debug)]
struct Asked {
	prompt: String,
	card: Option<String>,
	lines: Vec<String>,
	answers: Vec<String>,
	/// How many of the answers the question window lists.
	listed: usize,
	skip: String,
}

fn card_named(session: &Session, choice: &Choice, card: &str) -> bool {
	let source = match choice {
		Choice::Play { card } => card,
		Choice::Activate { source, .. } => source,
		_ => return false,
	};
	&*session.game.state().objects[source.0 as usize].card.0 == card
}

/// Plays `cards` in order, each as soon as it can be (or uses its ability), and answers every
/// question on the way: the first answer starting with one of `wanted`, else the first. Both
/// players pass so that all of it resolves.
fn questions_of(app: &mut App, cards: &[&str], wanted: &[&str]) -> Vec<Asked> {
	app.session.as_mut().unwrap().bot_delay = Duration::ZERO;
	let mut asked = Vec::new();
	let mut cards = cards.iter();
	let mut next = cards.next();
	for _ in 0..90 {
		app.refresh();
		let listed = app.board.as_ref().map_or(0, |board| {
			let rows = board.elements.iter().filter(|element| {
				matches!(element.key, Key::Action(_))
					&& matches!(&element.action, Action::Choices(choices) if !choices.is_empty())
			});
			rows.count()
		});
		let session = app.session.as_mut().unwrap();
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
			continue;
		}
		if !session.human_turn() {
			app.tick();
			continue;
		}
		let decision = session.decision().unwrap().clone();
		let legal = session.legal();
		if !session::is_question(&decision) {
			if let Some(card) = next
				&& let Some(start) = legal
					.iter()
					.find(|choice| card_named(session, choice, card))
					.cloned()
			{
				session.pick(start, false);
				next = cards.next();
				continue;
			}
			let Some(pass) = legal
				.iter()
				.find(|choice| matches!(choice, Choice::Pass))
				.cloned()
			else {
				break;
			};
			session.pick(pass, false);
			continue;
		}
		let labels: Vec<String> = legal.iter().map(|choice| session.label(choice)).collect();
		let question = question_of(session);
		asked.push(Asked {
			prompt: session.prompt(),
			card: question
				.as_ref()
				.and_then(|question| question.card.as_ref())
				.map(|card| card.0.to_string()),
			lines: question.map_or_else(Vec::new, |question| {
				question.lines.into_iter().map(|line| line.label).collect()
			}),
			answers: labels.clone(),
			listed,
			skip: session.skip_label().into_owned(),
		});
		let at = wanted
			.iter()
			.find_map(|start| labels.iter().position(|label| label.starts_with(start)))
			.unwrap_or(0);
		session.pick(legal[at].clone(), false);
	}
	assert_eq!(next, None, "cannot be played");
	asked
}

const LUCIAN: &str = "rb:sfd-113-221";
const FIORA: &str = "rb:sfd-110-221";
const GUST: &str = "rb:ogn-169-298";

/// A table with these cards of yours: at the first battlefield, which you control, in hand
/// and in the base.
fn table(card: &str, there: &[&str], hand: &[&str], base: &[&str]) -> App {
	let ids = |ids: &[&str]| -> Vec<arbiter_x_kernel::CardId> {
		ids.iter()
			.map(|id| arbiter_x_kernel::CardId::new(*id))
			.collect()
	};
	let laid = arbiter_x_kernel_rift::TestOverrides {
		battlefield_controllers: [(0, me())].into(),
		battlefield_units: [(0, [(me(), ids(there))].into())].into(),
		base: [(me(), ids(base))].into(),
		hand: [(me(), ids(hand))].into(),
		..Default::default()
	};
	table_of(card, laid)
}

/// The words of each question that has `part` in it.
fn prompts<'a>(asked: &'a [Asked], part: &str) -> Vec<&'a str> {
	asked
		.iter()
		.map(|asked| asked.prompt.as_str())
		.filter(|prompt| prompt.contains(part))
		.collect()
}

/// The one question that has `part` in it.
fn the<'a>(asked: &'a [Asked], part: &str) -> &'a Asked {
	asked
		.iter()
		.find(|asked| asked.prompt.contains(part))
		.unwrap_or_else(|| panic!("nothing asks {part}: {asked:#?}"))
}

/// Tokens placed one at a time: the token is named, with which of how many it is, and it is
/// played there, not moved.
#[test]
fn a_token_is_named_and_counted_as_it_is_placed() {
	if !packs().exists() {
		return;
	}
	const ARMORY: &str = "rb:sfd-168-221";
	const FLURRY: &str = "rb:unl-044-219";
	for (card, token, count) in [(ARMORY, "Recruit", 3), (FLURRY, "Bird", 4)] {
		let mut app = table(card, &[FIORA], &[FLURRY], &[ARMORY]);
		let asked = questions_of(&mut app, &[card], &["Recycle"]);
		let placed = prompts(&asked, "Play a ");
		assert_eq!(placed.len(), count, "{asked:#?}");
		for (at, prompt) in placed.iter().enumerate() {
			assert!(
				prompt.ends_with(&format!(
					"Play a {token} token, {}/{count}: choose where",
					at + 1
				)),
				"{prompt}"
			);
		}
		let answers = &the(&asked, "Play a ").answers;
		assert!(
			answers
				.iter()
				.all(|answer| answer.starts_with("Play it → ")),
			"{answers:?}"
		);
	}
}

/// "Move a friendly unit, then play a Bomb token to a battlefield": the unit moves, the token
/// is played, and each place says which.
#[test]
fn a_place_says_what_goes_there() {
	if !packs().exists() {
		return;
	}
	const SATCHEL: &str = "rb:rad-096-167";
	let mut app = table(SATCHEL, &[FIORA], &[SATCHEL], &[LUCIAN]);
	let asked = questions_of(&mut app, &[SATCHEL], &[&said("Target → {sfd-113-221}")]);
	let moved = the(&asked, &said("Choose where {sfd-113-221} moves"));
	assert!(moved.answers[0].starts_with("Move it → "), "{moved:?}");
	let played = the(&asked, "Play a Bomb token to a battlefield");
	assert!(played.answers[0].starts_with("Play it → "), "{played:?}");
}

/// Several units moved together are all named.
#[test]
fn units_moved_together_are_all_named() {
	if !packs().exists() {
		return;
	}
	const TENTACLES: &str = "rb:unl-054-219";
	let ids = |cards: &[&str]| -> Vec<arbiter_x_kernel::CardId> {
		cards
			.iter()
			.map(|card| arbiter_x_kernel::CardId::new(*card))
			.collect()
	};
	let laid = arbiter_x_kernel_rift::TestOverrides {
		battlefield_controllers: [(0, them())].into(),
		battlefield_units: [(0, [(them(), ids(&[LUCIAN, FIORA]))].into())].into(),
		hand: [(me(), ids(&[TENTACLES]))].into(),
		..Default::default()
	};
	let mut app = table_of(TENTACLES, laid);
	let asked = questions_of(&mut app, &[TENTACLES], &["Target"]);
	let place = the(&asked, "Choose where");
	assert!(
		place
			.prompt
			.contains(&said("{sfd-113-221} and {sfd-110-221} move"))
			|| place
				.prompt
				.contains(&said("{sfd-110-221} and {sfd-113-221} move")),
		"{place:?}"
	);
	assert!(place.answers[0].starts_with("Move them → "), "{place:?}");
}

/// A battlefield that is chosen, with no unit moving there by the choice.
#[test]
fn a_battlefield_is_chosen_not_moved_to() {
	if !packs().exists() {
		return;
	}
	for card in ["rb:unl-107-219", "rb:unl-139-219"] {
		let mut app = table(card, &[FIORA], &[card], &[]);
		let asked = questions_of(&mut app, &[card], &[]);
		let place = the(&asked, "Choose a battlefield");
		assert!(place.answers[0].starts_with("Choose BF1 "), "{place:?}");
		assert!(!place.prompt.contains("moves"), "{place:?}");
	}
}

/// A card to discard or to take, and a card looked at: the card that asks is named and shown,
/// with what may be taken, what becomes of the rest, and which of how many is looked at.
#[test]
fn a_pick_names_the_card_that_asks() {
	if !packs().exists() {
		return;
	}
	let ask = |card: &str, wanted: &[&str]| {
		let mut app = table(card, &[FIORA], &[card, GUST, GUST], &[]);
		questions_of(&mut app, &[card], wanted)
	};
	for (card, prompt) in [
		("rb:ogn-003-298", "{ogn-003-298}: discard 1"),
		(
			"rb:unl-125-219",
			"{unl-125-219}: discard 1, then draw 2 cards",
		),
	] {
		let asked = ask(card, &[]);
		let discard = the(&asked, "discard");
		assert_eq!(discard.prompt, said(prompt));
		assert_eq!(discard.card.as_deref(), Some(card));
	}
	const ENCORE: &str = "rb:rad-152-167";
	let asked = ask(ENCORE, &["Look", "Deal"]);
	let take = the(&asked, "Take a card into your hand");
	assert!(
		take.prompt.starts_with(&said("{rad-152-167}: ")),
		"{take:?}"
	);
	assert!(take.prompt.contains("The rest are recycled"), "{take:?}");
	assert_eq!(take.card.as_deref(), Some(ENCORE));

	let asked = ask("rb:rad-050-167", &[]);
	let seen = prompts(&asked, "top of your Main Deck");
	assert_eq!(seen.len(), 2, "{seen:?}");
	for (at, prompt) in seen.iter().enumerate() {
		assert!(
			prompt.contains(&format!("{}/2, for {}", at + 1, said("{rad-050-167}"))),
			"{prompt}"
		);
	}
	let asked = ask("rb:ogn-086-298", &[]);
	let seen = the(&asked, "top of your Main Deck");
	assert!(seen.prompt.contains(&said("Main Deck, for {ogn-086-298}")));
}

/// A player to choose is an opponent when only opponents may be, with what it is for.
#[test]
fn an_opponent_is_chosen_for_something() {
	if !packs().exists() {
		return;
	}
	const SABOTAGE: &str = "rb:ogn-156-298";
	let mut app = table(SABOTAGE, &[FIORA], &[SABOTAGE], &[]);
	let asked = questions_of(&mut app, &[SABOTAGE], &[]);
	let player = &the(&asked, "Choose an opponent").prompt;
	assert!(player.contains("reveal their hand"), "{player}");
	assert!(prompts(&asked, "Choose a player").is_empty());
}

/// "You may": the price and what it does, and the answers say the price; the same when a card
/// is kept from dying, and for a counter that its player may pay off.
#[test]
fn a_choice_to_use_says_its_price() {
	if !packs().exists() {
		return;
	}
	const BLADE: &str = "rb:sfd-178-221";
	let mut app = table(BLADE, &[], &[GUST], &[BLADE, "rb:sfd-169-221", FIORA]);
	let asked = questions_of(&mut app, &[BLADE], &[]);
	let altar = the(&asked, &said("{sfd-169-221}: Exhaust this to draw a card"));
	assert_eq!(altar.answers, ["Exhaust this", "Don't use it"]);

	let mut app = table(BLADE, &[FIORA], &[], &[BLADE, "rb:rad-020-167"]);
	let asked = questions_of(&mut app, &[BLADE], &[&said("Kill {rad-020-167}")]);
	let saved = the(
		&asked,
		&said("to save {rad-020-167}: heal it, then exhaust it, then recall it?"),
	);
	assert!(
		saved.answers[0].starts_with(&said("Kill {sfd-110-221}")),
		"{saved:?}"
	);
	assert_eq!(saved.answers[1], "Let it die");

	let cards = ["rb:unl-125-219", "rb:sfd-136-221"];
	let mut app = table(cards[0], &[], &[GUST, cards[0], cards[1]], &[]);
	let asked = questions_of(&mut app, &cards, &["Don't repeat"]);
	let unless = the(&asked, "is countered");
	assert_eq!(unless.answers, ["Pay 2 Energy", "Let it be countered"]);
}

/// A card that chooses among effects: how many, which one is asked, and then only the effect
/// chosen is spoken of, for a repeat too.
#[test]
fn a_modal_card_speaks_of_the_mode_chosen() {
	if !packs().exists() {
		return;
	}
	const ENCORE: &str = "rb:rad-152-167";
	let mut app = table(ENCORE, &[FIORA], &[ENCORE], &[LUCIAN]);
	let asked = questions_of(&mut app, &[ENCORE], &["Give", "Look", "Target"]);
	assert_eq!(prompts(&asked, "choose two, 1/2").len(), 1, "{asked:#?}");
	assert_eq!(prompts(&asked, "choose two, 2/2").len(), 1);
	let target = the(&asked, &said("{rad-152-167}: Give"));
	assert!(!target.prompt.contains("Recruit"), "{target:?}");
	assert_eq!(target.skip, "Skip");
	// One picked: a line for it and one for the next, and the button ends the choice.
	let next = the(&asked, "1: ");
	assert_eq!(next.lines.len(), 2, "{next:?}");
	assert_eq!(next.skip, "Done");

	const BARRAGE: &str = "rb:sfd-077-221";
	let mut app = table(BARRAGE, &[], &[BARRAGE], &[LUCIAN]);
	let asked = questions_of(&mut app, &[BARRAGE], &["Repeat"]);
	for prompt in prompts(&asked, "to a unit in a base") {
		assert!(!prompt.contains("gear"), "{prompt}");
	}
	the(&asked, &said("{sfd-077-221}: Repeat: "));
}

/// An additional cost that takes no Energy says what it takes, or asks yes or no; Show Off
/// names what is shown; a spell to name is no tag.
#[test]
fn an_optional_cost_says_what_it_takes() {
	if !packs().exists() {
		return;
	}
	let ask = |card: &str| {
		let mut app = table(card, &[FIORA], &[card, GUST, GUST], &[LUCIAN]);
		questions_of(&mut app, &[card], &["Play it → your base"])
	};
	let boar = ask("rb:rad-026-167");
	let boar = the(&boar, "You may have me enter ready");
	assert_eq!(boar.answers[..2], ["Yes", "No"]);
	let square = ask("rb:unl-017-219");
	assert!(
		square
			.iter()
			.any(|asked| asked.answers[0] == "Repeat it (discard 1)"),
		"{square:#?}"
	);
	assert!(!format!("{boar:?} {square:?}").contains("0 energy"));
	the(&ask("rb:rad-082-167"), "show off a unit");
	the(&ask("rb:ven-132-166"), "name a spell");
}

/// An ability that triggers with several targets has a line for each, as a card played has.
#[test]
fn a_triggers_targets_are_lines() {
	if !packs().exists() {
		return;
	}
	for (card, lines) in [("rb:rad-003-167", 2), ("rb:unl-104-219", 2)] {
		let mut app = table(card, &[FIORA], &[card], &[LUCIAN]);
		let asked = questions_of(&mut app, &[card], &["Play it", "Target"]);
		let next = the(&asked, "1: ");
		assert_eq!(next.lines.len(), lines, "{next:?}");
		assert_eq!(next.skip, "Done");
	}
}

/// Four abilities to put on the chain: "first" then "next", and the window lists each of
/// them, those of cards on the board too.
#[test]
fn abilities_in_order_are_first_then_next() {
	if !packs().exists() {
		return;
	}
	const COLOSSUS: &str = "rb:ogn-086-298";
	const CITHRIA: &str = "rb:ogn-139-298";
	let mut app = table(COLOSSUS, &[], &[COLOSSUS], &[CITHRIA, CITHRIA, CITHRIA]);
	let asked = questions_of(&mut app, &[COLOSSUS], &[]);
	let first = the(&asked, "on the chain first? It resolves last");
	assert_eq!(first.answers.len(), 4);
	assert_eq!(prompts(&asked, "on the chain first").len(), 1);
	assert_eq!(prompts(&asked, "on the chain next?").len(), 2);
	for asked in asked
		.iter()
		.filter(|asked| asked.prompt.contains("on the chain"))
	{
		assert_eq!(asked.listed, asked.answers.len(), "{asked:?}");
	}
}

/// A target's line has its own instruction and those after it about the same target, not
/// the ones that do something else.
#[test]
fn a_target_is_told_all_that_happens_to_it() {
	if !packs().exists() {
		return;
	}
	let app = table(LUCIAN, &[], &[], &[]);
	let pool = &app.session.as_ref().unwrap().pool;
	let effect = |card: &str| {
		pool.get(&arbiter_x_kernel::CardId::new(card))
			.and_then(|card| card.effect.clone())
			.unwrap()
	};
	let same = |a: &str, b: &str| assert_eq!(a.to_lowercase(), b.to_lowercase());
	// `sfd-200-221`: banished then played again, and apart from it the damage.
	let shift = effect("rb:sfd-200-221");
	let (_, lines) = target_labels(&shift);
	let Effect::Then { steps } = &shift else {
		panic!("{shift:?}");
	};
	assert_eq!(lines.len(), 2);
	same(
		&lines[0],
		&effect_text(&Effect::Then {
			steps: steps[..2].to_vec(),
		}),
	);
	same(&lines[1], &effect_text(&steps[2]));
	// `ogn-102-298`: all of it is about the unit.
	let rescue = effect("rb:ogn-102-298");
	same(&target_labels(&rescue).1[0], &effect_text(&rescue));
}

/// Each target's line says the whole of what is done to it, and which card "it" is.
#[test]
fn a_targets_line_reads_as_its_card() {
	if !packs().exists() {
		return;
	}
	let app = table(LUCIAN, &[], &[], &[]);
	let pool = &app.session.as_ref().unwrap().pool;
	for (card, wanted) in [
		// `rad-148-167`, `unl-072-219`, `sfd-163-221`, `unl-200-219`.
		(
			"rb:rad-148-167",
			"Deal damage equal to the friendly unit's [Shield] to an enemy unit",
		),
		(
			"rb:unl-072-219",
			"Deal 4 to an enemy unit at a battlefield, then deal 1 to all other enemy units there",
		),
		(
			"rb:sfd-163-221",
			"Give another friendly unit +Might equal to the killed unit's Might this turn",
		),
		(
			"rb:unl-200-219",
			"The Reflection becomes a copy of a unit, then give the Reflection [Temporary]",
		),
		// `sfd-196-221`, `ogn-258-298`, `ogn-033-298`, `sfd-206-221`, `sfd-184-221`.
		("rb:sfd-196-221", "Give another unit -2 Might this turn"),
		(
			"rb:ogn-258-298",
			"Move an enemy unit, then it and another enemy unit at its destination deal damage equal to their Mights to each other",
		),
		(
			"rb:ogn-033-298",
			"Deal 6 to an enemy unit unless its controller has you draw 2 cards",
		),
		(
			"rb:sfd-206-221",
			"Give a friendly unit +Might equal to the spell's Energy cost this turn",
		),
		(
			"rb:sfd-184-221",
			"You may attach a friendly Equipment to the friendly unit",
		),
	] {
		let card = pool.get(&arbiter_x_kernel::CardId::new(card)).unwrap();
		let (_, lines) = target_labels(card.effect.as_ref().unwrap());
		assert!(
			lines.iter().any(|line| line == wanted),
			"{}: {lines:?}",
			card.name
		);
	}
	// Several of one instruction: how many, in the heading.
	for (card, wanted) in [
		(
			"rb:ogn-206-298",
			"Give 2 friendly units each +2 Might this turn",
		),
		("rb:ogn-105-298", "Deal 6 to up to 2 units"),
	] {
		let card = pool.get(&arbiter_x_kernel::CardId::new(card)).unwrap();
		assert_eq!(target_labels(card.effect.as_ref().unwrap()).0, wanted);
	}
}

/// "Ready it", "its Energy cost": the card is named, the one that asks too.
#[test]
fn it_is_named_when_it_is_known() {
	if !packs().exists() {
		return;
	}
	const GUIDEBOT: &str = "rb:rad-057-167";
	const SCOPE: &str = "rb:rad-064-167";
	let mut app = table(GUIDEBOT, &[], &[GUIDEBOT, SCOPE], &[GUIDEBOT]);
	let asked = questions_of(&mut app, &[GUIDEBOT, SCOPE], &["Play it → your base"]);
	the(
		&asked,
		&said("My base Might becomes {rad-057-167}'s Energy cost this turn"),
	);
	the(
		&asked,
		&said("My base Might becomes {rad-064-167}'s Energy cost this turn"),
	);
}

/// A card taken from an opponent's hand: whose hand it is, and who discards it.
#[test]
fn a_card_of_their_hand_is_discarded_by_them() {
	if !packs().exists() {
		return;
	}
	const MINDSPLITTER: &str = "rb:ogn-192-298";
	let mut app = table(MINDSPLITTER, &[], &[MINDSPLITTER], &[]);
	let asked = questions_of(&mut app, &[MINDSPLITTER], &["Pay", "Recycle"]);
	assert_eq!(
		the(&asked, "Choose a card from").prompt,
		said("{ogn-192-298}: Choose a card from their hand: they discard it.")
	);
	// What may be paid for comes after what always happens.
	const INVESTIGATOR: &str = "rb:unl-135-219";
	let mut app = table(INVESTIGATOR, &[], &[INVESTIGATOR], &[]);
	let asked = questions_of(&mut app, &[INVESTIGATOR], &[]);
	let player = the(&asked, "Choose an opponent");
	assert!(
		player.prompt.ends_with(
			"they reveal their hand, then you may spend 2 XP to choose a card from their hand; they discard it, then draw a card"
		),
		"{player:?}"
	);
}

/// An additional cost says what it gives; a card or a tag named stays in the next question.
#[test]
fn an_additional_cost_says_what_it_gives() {
	if !packs().exists() {
		return;
	}
	for (card, words) in [
		(
			"rb:rad-125-167",
			"Kill a friendly unit. If you do, I cost {2} less.",
		),
		(
			"rb:ogn-044-298",
			"pay its additional cost? If you do, draw a card.",
		),
		("rb:ven-132-166", "choose where it goes (naming Abandon)"),
		("rb:unl-177-219", "choose where it goes (naming Bird)"),
	] {
		let mut app = table(card, &[FIORA], &[card], &[LUCIAN]);
		the(&questions_of(&mut app, &[card], &[]), words);
	}
}

/// "Instead": the token replaced is named, and the refusal says it is played then.
#[test]
fn a_token_played_instead_names_the_one_replaced() {
	if !packs().exists() {
		return;
	}
	const HEIMERDINGER: &str = "rb:rad-132-167";
	const GUARD: &str = "rb:sfd-157-221";
	let mut app = table(HEIMERDINGER, &[HEIMERDINGER], &[GUARD], &[]);
	let asked = questions_of(&mut app, &[GUARD], &["Play it → your base"]);
	let instead = the(&asked, "instead");
	assert!(instead.prompt.contains("Sand Soldier"), "{instead:?}");
	assert!(instead.prompt.contains("Mech"), "{instead:?}");
	assert_eq!(instead.skip, "Play a 2 Might Sand Soldier unit token");
}

/// `ven-152-166` names the one spell, and its refusal counters it; the log says who took it.
#[test]
fn a_refusal_says_what_it_does() {
	if !packs().exists() {
		return;
	}
	let cards = ["rb:unl-125-219", "rb:ven-152-166"];
	let mut app = table(cards[1], &[], &[GUST, cards[0], cards[1]], &[]);
	let asked = questions_of(&mut app, &cards, &["Don't repeat"]);
	let pay = the(&asked, "Otherwise, counter it");
	assert!(
		pay.prompt.contains(&said("gain control of {unl-125-219}")),
		"{pay:?}"
	);
	assert_eq!(pay.answers[1], said("Don't pay: counter {unl-125-219}"));
	let log = &app.session.as_ref().unwrap().log;
	assert!(
		log.iter()
			.any(|line| line.text == said("⇄ You take control of {unl-125-219}.")),
		"{log:?}"
	);
}

/// A card put on top or on the bottom is not looked at, nor recycled, by its answers.
#[test]
fn top_or_bottom_is_asked_as_the_card_says() {
	if !packs().exists() {
		return;
	}
	const BLADE: &str = "rb:sfd-178-221";
	let mut app = table(BLADE, &[], &[GUST], &[BLADE, "rb:sfd-169-221", FIORA]);
	let asked = questions_of(&mut app, &[BLADE], &[]);
	let place = the(&asked, "on the top or the bottom of your Main Deck");
	assert!(
		place.prompt.starts_with(&said("{ogn-169-298}: put it")),
		"{place:?}"
	);
	assert_eq!(place.answers, ["Put it on the bottom", "Put it on the top"]);
}

/// The place a spell acts at is where it is cast, not where its targets move.
#[test]
fn the_log_says_a_spells_place() {
	if !packs().exists() {
		return;
	}
	const SCORCHED: &str = "rb:rad-006-167";
	let mut app = table(SCORCHED, &[FIORA], &[SCORCHED], &[]);
	questions_of(&mut app, &[SCORCHED], &[]);
	let log = &app.session.as_ref().unwrap().log;
	let cast = log
		.iter()
		.find(|line| line.text.starts_with("You cast"))
		.unwrap();
	assert!(!cast.text.contains("moving"), "{}", cast.text);
	assert!(cast.text.contains(" at BF1 "), "{}", cast.text);
}

/// A card with [Legion] is played from the trash, without the [Flow] it does not have.
#[test]
fn a_play_from_the_trash_is_flow_only_when_the_card_has_it() {
	if !packs().exists() {
		return;
	}
	const UNDYING: &str = "rb:unl-025-219";
	let ids = |id: &str| vec![arbiter_x_kernel::CardId::new(id)];
	let laid = arbiter_x_kernel_rift::TestOverrides {
		hand: [(me(), ids("rb:ogn-003-298"))].into(),
		trash: [(me(), ids(UNDYING))].into(),
		..Default::default()
	};
	let mut app = table_of(UNDYING, laid);
	questions_of(&mut app, &["rb:ogn-003-298", UNDYING], &[]);
	let log = &app.session.as_ref().unwrap().log;
	let played: Vec<&str> = log
		.iter()
		.map(|line| &*line.text)
		.filter(|text| text.contains(&said("{unl-025-219}")) && text.starts_with("You play"))
		.collect();
	assert_eq!(played.len(), 1, "{log:?}");
	assert!(played[0].contains("trash"), "{played:?}");
	assert!(!played[0].contains("Flow"), "{played:?}");
}
