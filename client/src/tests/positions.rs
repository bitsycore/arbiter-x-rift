//! Real cards in positions set up for them (the card data's `positions/*.json`): each is laid
//! out, played by clicks as its steps say, and must have asked and done what it expects. A card
//! whose effect seldom comes up in a game is seen here.
//!
//! A file names a card by its printing key: alone where a card is expected, in braces in the
//! words (`Play {ogn-003-298}`), which stand for its name (`ax.py rift positions`).
//!
//! `AX_POSITIONS="ogn-003-298;rad-041-167"` (ids, titles, or `all`) also writes each one's `report.txt`
//! and pictures into `target/runs/positions/`; `AX_POSITIONS_FILE` names a file to play in the
//! place of the folder's.

use super::*;
use crate::riftbound::session::{me, them};
use arbiter_x_kernel::{CardId, PlayerId, Viewer};
use arbiter_x_kernel_rift::cards::{CardPool, CardType};
use arbiter_x_kernel_rift::narrate::Narrator;
use arbiter_x_kernel_rift::view::CardView;
use arbiter_x_kernel_rift::{Decision, GameSetup, Mode, TestOverrides};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A battlefield that changes nothing but the points to win.
const QUIET: &str = "ogn-276-298";
/// The last turn a position is played to: a step not offered by then never is.
const LAST_TURN: u32 = 10;

/// What a player has at the start; cards by id.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Seat {
	/// Their legend: with none, one of the card's domains.
	legend: Option<String>,
	champion: Option<String>,
	/// The legends in addition to it, for a deck that asks for them.
	extra_legends: Vec<String>,
	/// The battlefield they bring: yours is the first, theirs the second.
	battlefield: Option<String>,
	hand: Vec<String>,
	base: Vec<String>,
	trash: Vec<String>,
	/// The top of their Main Deck, the first card on top.
	deck: Vec<String>,
	/// Their units at the first battlefield, and at the second.
	at_first: Vec<String>,
	at_second: Vec<String>,
	/// Runes channeled before the first turn (10 for you, 8 for them).
	runes: Option<u32>,
	points: u32,
	xp: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Position {
	/// The card it is for: its domains choose the decks.
	card: String,
	/// Its title, set when a card has several positions.
	#[serde(default)]
	name: Option<String>,
	#[serde(default)]
	me: Seat,
	#[serde(default)]
	them: Seat,
	/// Who controls the first and the second battlefield at the start: "me" or "them". Those
	/// with your units, or theirs, need it said too.
	#[serde(default)]
	held: [Option<String>; 2],
	/// They play the first turn.
	#[serde(default)]
	they_start: bool,
	/// The answers, in order: each is part of an answer's words (`a & b`: both parts), and is
	/// waited for. Until it is offered, you and they pass and end turns. `them: ` starts one of
	/// theirs; `Play Ada @ BF2` drops the card on a place or a card; `menu: NAME` opens a card's menu, for its picture; `look` takes a picture.
	steps: Vec<String>,
	/// Parts of the log, each found after the one before.
	#[serde(default)]
	log: Vec<String>,
	/// Parts of what was asked of you: the questions' words and their answers.
	#[serde(default)]
	asks: Vec<String>,
	/// Parts of answers never offered to you while the steps were played.
	#[serde(default)]
	never: Vec<String>,
	/// What was seen on the table while the steps were played: "Ada: Buffed" (a pill under a
	/// card), "`ogn-135-298`: An effect keeps you from playing it" (why a card of yours can't be
	/// played), "`sfd-173-221`: takes damage last" (in the damage panel), "Focus: 5 to 3" (the
	/// Might of both sides in the Focus window).
	#[serde(default)]
	shows: Vec<String>,
	/// Might at the end, by card id, or a token's name (the first of it on the table).
	#[serde(default)]
	might: BTreeMap<String, u32>,
	/// Your points and theirs at the end.
	#[serde(default)]
	points: Option<[u32; 2]>,
}

impl Position {
	fn title(&self) -> &str {
		self.name.as_deref().unwrap_or(&self.card)
	}

	/// Puts the cards' names in the words, as the table says them.
	fn spell(&mut self, pool: &CardPool) {
		let title = self
			.name
			.get_or_insert_with(|| format!("{{{}}}", self.card));
		let words = [
			&mut self.steps,
			&mut self.log,
			&mut self.asks,
			&mut self.never,
			&mut self.shows,
		];
		for text in words.into_iter().flatten().chain([title]) {
			*text = spelled(pool, text);
		}
		self.might = std::mem::take(&mut self.might)
			.into_iter()
			.map(|(card, might)| (name_of(pool, &card).map_or(card, str::to_string), might))
			.collect();
	}
}

/// The card of a printing key, which must be one.
fn card(pool: &CardPool, key: &str) -> CardId {
	assert!(name_of(pool, key).is_some(), "no card has the id {key:?}");
	id_of(key)
}

/// An id in braces is its card's name, other words stay, and an id no card has is refused.
#[test]
fn a_position_spells_its_cards() {
	if !packs().exists() {
		return;
	}
	let Cards::Pack(catalog) = &real_cards() else {
		panic!("no pack");
	};
	let pool = &catalog.pack.pool;
	let name = name_of(pool, QUIET).unwrap();
	let said = spelled(pool, &format!("Play {{{QUIET}}} @ {{{QUIET}}}"));
	assert_eq!(said, format!("Play {name} @ {name}"));
	assert_eq!(spelled(pool, "Pay {1}, End turn"), "Pay {1}, End turn");
	assert!(std::panic::catch_unwind(|| spelled(pool, "Play {ogn-000-298}")).is_err());
}

thread_local! {
	/// The painter of the last position a thread played, for its next one: the card faces it
	/// drew are most of what a table's first frame takes.
	static PAINTER: std::cell::Cell<Option<paint::Painter>> = const { std::cell::Cell::new(None) };
}

/// The table of a position, before its first answer.
fn laid(position: &Position) -> App {
	use crate::riftbound::session::Session;
	let cards = real_cards();
	let Cards::Pack(catalog) = &cards else {
		panic!("no pack");
	};
	let pool = catalog.pack.pool.clone();
	let def = pool.get(&card(&pool, &position.card)).unwrap();
	let ids =
		|keys: &[String]| -> Vec<CardId> { keys.iter().map(|key| card(&pool, key)).collect() };
	let deck = |seat: &Seat, own: bool| {
		let legend = seat.legend.as_ref().map(|key| card(&pool, key));
		let legend = legend.or((own && def.card_type == CardType::Legend).then(|| def.id.clone()));
		let domains = legend
			.as_ref()
			.map_or(&def.domains, |legend| &pool.get(legend).unwrap().domains);
		let mut deck = catalog
			.decks
			.iter()
			.filter(|deck| deck.playable())
			.find(|deck| {
				deck.legend()
					.and_then(|id| pool.get(id))
					.is_some_and(|of| domains.iter().all(|domain| of.domains.contains(domain)))
			})
			.and_then(|deck| deck.list.clone())
			.unwrap_or_else(|| panic!("no deck has the domains {domains:?}"));
		if let Some(legend) = legend {
			deck.legend = legend;
		}
		if let Some(champion) = &seat.champion {
			deck.champion = card(&pool, champion);
		}
		deck.extra_legends = ids(&seat.extra_legends);
		let field = seat.battlefield.as_deref().unwrap_or(QUIET);
		deck.battlefields = vec![card(&pool, field); 3];
		deck
	};
	let seats = [(me(), &position.me), (them(), &position.them)];
	let of = |cards: fn(&Seat) -> &[String]| -> BTreeMap<PlayerId, Vec<CardId>> {
		seats
			.map(|(player, seat)| (player, ids(cards(seat))))
			.into()
	};
	let number = |count: fn(&Seat) -> u32| -> BTreeMap<PlayerId, u32> {
		seats.map(|(player, seat)| (player, count(seat))).into()
	};
	let overrides = TestOverrides {
		first_player: Some(if position.they_start { them() } else { me() }),
		skip_mulligan: true,
		skip_deck_validation: true,
		points: number(|seat| seat.points),
		xp: number(|seat| seat.xp),
		battlefield_controllers: position
			.held
			.iter()
			.enumerate()
			.filter_map(|(index, by)| {
				let by = match by.as_deref()? {
					"me" => me(),
					"them" => them(),
					other => panic!("held by {other:?}: \"me\" or \"them\""),
				};
				Some((index as u8, by))
			})
			.collect(),
		hand: of(|seat| &seat.hand),
		base: of(|seat| &seat.base),
		trash: of(|seat| &seat.trash),
		deck_top: of(|seat| &seat.deck),
		runes: [
			(me(), position.me.runes.unwrap_or(10)),
			(them(), position.them.runes.unwrap_or(8)),
		]
		.into(),
		battlefield_units: [
			(0, of(|seat| &seat.at_first)),
			(1, of(|seat| &seat.at_second)),
		]
		.into(),
		..Default::default()
	};
	let setup = GameSetup {
		ask_single: vec![me()],
		mode: Mode::Duel,
		decks: vec![deck(&position.me, true), deck(&position.them, false)],
		overrides,
	};
	let session = Session::new(
		pool,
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
	if let Some(painter) = PAINTER.take() {
		app.painter = painter;
		app.session.as_mut().unwrap().revision += 1;
		app.refresh();
	}
	draw_at(&mut app, 1280, 720);
	app
}

/// Whether an answer's words hold every part of a step.
fn fits(label: &str, step: &str) -> bool {
	step.split(" & ").all(|part| label.contains(part))
}

/// Writes what is seen of a position, when asked to.
struct Report {
	folder: Option<PathBuf>,
	text: String,
	shots: usize,
}

impl Report {
	fn picture(&mut self, app: &mut App, why: &str) {
		let Some(folder) = &self.folder else {
			return;
		};
		self.shots += 1;
		let file = format!("{:02}.png", self.shots);
		writeln!(self.text, "\n## {file}: {why}").unwrap();
		if let Some(session) = &mut app.session {
			session.reveal = None;
		}
		app.pointer_moved(4.0, 4.0);
		std::fs::write(folder.join(file), render_png(app, 1280, 720)).unwrap();
	}

	fn menu(&mut self, app: &mut App, name: &str) {
		let pool = app.session.as_ref().unwrap().pool.clone();
		let board = app.board.as_ref().unwrap();
		let key = board
			.elements
			.iter()
			.find(|element| {
				!board.hand.contains(&element.key)
					&& element
						.card_view()
						.and_then(|view| pool.get(&view.card))
						.is_some_and(|card| card.name == name)
			})
			.map(|element| element.key)
			.or_else(|| {
				let fields = &board.view.battlefields;
				let at = fields.iter().position(|field| {
					pool.get(&field.card).is_some_and(|card| card.name == name)
				})?;
				Some(Key::Place(arbiter_x_kernel_rift::Location::Battlefield(
					at as u8,
				)))
			})
			.unwrap_or_else(|| panic!("menu: {name} is not on the table"));
		click_key(app, key);
		self.picture(app, &format!("a click on {name}"));
		match &app.popup {
			Some(popup) => {
				for item in &popup.items {
					let note = item.note.as_deref().unwrap_or_default();
					writeln!(self.text, "- row: {} {note}", item.label).unwrap();
				}
			}
			None => writeln!(self.text, "- no menu").unwrap(),
		}
		app.popup = None;
		app.drag = None;
		app.refresh();
	}
}

/// Every card on the table, by the place it is in.
fn table(app: &App) -> Vec<(String, String, CardView)> {
	let session = app.session.as_ref().unwrap();
	let view = session.view();
	let name = |id: &CardId| {
		session
			.pool
			.get(id)
			.map_or_else(|| id.0.to_string(), |card| card.name.clone())
	};
	let mut cards = Vec::new();
	for (index, field) in view.battlefields.iter().enumerate() {
		for card in &field.units.cards {
			cards.push((format!("BF{}", index + 1), name(&card.card), card.clone()));
		}
	}
	for (player, whose) in [(me(), "your"), (them(), "their")] {
		let state = &view.players[&player.to_string()];
		for (zone, held) in [
			("base", &state.base),
			("legend", &state.legend),
			("champion zone", &state.champion_zone),
			("hand", &state.hand),
			("trash", &state.trash),
			("banishment", &state.banishment),
		] {
			for card in &held.cards {
				cards.push((format!("{whose} {zone}"), name(&card.card), card.clone()));
			}
		}
	}
	cards
}

/// What `Position::shows` speaks of, as the table shows it now.
fn seen_on_table(app: &App) -> Vec<String> {
	let (Some(session), Some(board)) = (&app.session, &app.board) else {
		return Vec::new();
	};
	let mut seen = Vec::new();
	for element in &board.elements {
		let Some((view, def)) = element
			.card_view()
			.and_then(|view| Some((view, session.pool.get(&view.card)?)))
		else {
			continue;
		};
		if let Some(why) = app.why_not(element.key) {
			seen.push(format!("{}: {why}", def.name));
		}
		if !board.hand.contains(&element.key) {
			let words = paint::status_words(view, false, &paint::marks_of(session, view));
			seen.extend(words.iter().map(|word| format!("{}: {word}", def.name)));
		}
		if app.damage_shown()
			&& let Some(first) =
				arbiter_x_kernel_rift::damage_turn(&session.pool, session.game.state(), view.id)
		{
			let turn = if first { "first" } else { "last" };
			seen.push(format!("{}: takes damage {turn}", def.name));
		}
	}
	if let Some((mine, theirs)) = app.react.as_ref().and_then(|react| react.sides) {
		seen.push(format!("Focus: {mine} to {theirs}"));
	}
	seen
}

/// Plays a position; what it expected and did not see.
fn play(position: &Position, folder: Option<PathBuf>) -> (Vec<String>, String) {
	let mut report = Report {
		folder,
		text: format!("# {}\n", position.title()),
		shots: 0,
	};
	let app = laid(position);
	let steps = &position.steps;
	let next = std::cell::Cell::new(0usize);
	let mut asked = String::new();
	let mut offered: Vec<String> = Vec::new();
	let mut their_answers: Vec<String> = Vec::new();
	// Read at every question: only where it is asked for, or written down.
	let reads = report.folder.is_some() || !position.shows.is_empty();
	let mut shown: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
	let mut app = play_both(
		app,
		1,
		&mut |app, legal, wanted| {
			if reads {
				shown.extend(seen_on_table(app));
			}
			// What needs no answer of the game.
			while let Some(step) = steps.get(next.get()) {
				if step == "look" {
					report.picture(app, "a look");
				} else if let Some(name) = step.strip_prefix("menu: ") {
					let session = app.session.as_ref().unwrap();
					if !matches!(session.decision(), Some(Decision::MainAction)) {
						break;
					}
					report.menu(app, name);
				} else {
					break;
				}
				next.set(next.get() + 1);
			}
			let session = app.session.as_ref().unwrap();
			let decision = session.decision().cloned();
			let open = matches!(decision, Some(Decision::MainAction));
			let step = steps.get(next.get());
			if session.view().turn > LAST_TURN || (step.is_none() && open) {
				return None;
			}
			let labels: Vec<String> = legal.iter().map(|choice| session.label(choice)).collect();
			let mine = step.filter(|step| !step.starts_with("them: "));
			let (mine, on) = match mine.and_then(|step| step.split_once(" @ ")) {
				Some((step, on)) => (Some(step), Some(on.to_string())),
				None => (mine.map(String::as_str), None),
			};
			let found = mine.and_then(|step| labels.iter().position(|label| fits(label, step)));
			DROP_ON.set(on.filter(|_| found.is_some()));
			let window =
				open || matches!(decision, Some(Decision::Priority | Decision::Focus { .. }));
			let pass = |choice: &Choice| matches!(choice, Choice::Pass | Choice::EndTurn);
			let choice = found
				.or_else(|| window.then(|| legal.iter().position(pass)).flatten())
				.unwrap_or(wanted);
			let question = crate::riftbound::app::question_of(session);
			let prompt = session.prompt();
			let lines = session.play_lines();
			offered.extend(labels.iter().cloned());
			if !window {
				writeln!(asked, "{prompt}").unwrap();
				if let Some(question) = &question {
					writeln!(asked, "{}", question.text).unwrap();
				}
				for line in &lines.1 {
					writeln!(asked, "{}", line.label).unwrap();
				}
				for label in &labels {
					writeln!(asked, "{label}").unwrap();
				}
			}
			if !window || found.is_some() {
				report.picture(app, &prompt);
				if let Some(question) = &question {
					writeln!(
						report.text,
						"Window: {:?}, {:?}",
						question.verb, question.text
					)
					.unwrap();
				}
				for line in &lines.1 {
					writeln!(
						report.text,
						"  {} {} -> {}",
						if line.now { ">" } else { "-" },
						line.label,
						line.chosen.as_deref().unwrap_or("(empty)")
					)
					.unwrap();
				}
				for (index, label) in labels.iter().enumerate() {
					let mark = match (index == choice, found.is_some()) {
						(true, true) => "CLICKED",
						(true, false) => "CLICKED (no step says it)",
						_ => "-",
					};
					writeln!(report.text, "  {mark} {label}").unwrap();
				}
			}
			if found.is_some() {
				next.set(next.get() + 1);
			}
			Some(choice)
		},
		&mut |app| {
			let session = app.session.as_mut().unwrap();
			let legal = session.game.legal_choices(them());
			let step = steps
				.get(next.get())
				.and_then(|step| step.strip_prefix("them: "));
			// Their hand is hidden from you, not from the step that plays it.
			let theirs = Narrator::new(&session.pool, session.game.state(), Viewer::Omniscient);
			let label = |choice: &Choice| theirs.choice(choice);
			let found =
				step.and_then(|step| legal.iter().find(|choice| fits(&label(choice), step)));
			if step.is_some() {
				their_answers = legal.iter().map(label).collect();
			}
			if let Some(choice) = found.cloned() {
				next.set(next.get() + 1);
				session.apply_theirs(choice);
			} else {
				let pass = |choice: &&Choice| matches!(choice, Choice::Pass | Choice::EndTurn);
				let Some(choice) = legal.iter().find(pass).cloned() else {
					return false;
				};
				session.apply_theirs(choice);
			}
			app.refresh();
			true
		},
	);
	report.picture(&mut app, "the end");
	shown.extend(seen_on_table(&app));
	let end = table(&app);
	for (place, name, card) in &end {
		if name.ends_with(" Rune") {
			continue;
		}
		let might = card
			.might
			.map_or(String::new(), |might| format!(", {might} Might"));
		let marks = [
			(card.exhausted, "exhausted"),
			(card.buffed, "buffed"),
			(card.stunned, "stunned"),
			(card.empowered, "empowered"),
			(card.attached_to.is_some(), "attached"),
			(card.controller == them(), "theirs"),
		];
		let marks: String = marks
			.iter()
			.filter(|(is, _)| *is)
			.map(|(_, mark)| format!(", {mark}"))
			.collect();
		writeln!(
			report.text,
			"{place}: {name}{might}{marks}, {} damage",
			card.damage
		)
		.unwrap();
	}
	let session = app.session.as_ref().unwrap();
	let view = session.view();
	let points = [me(), them()].map(|player| view.players[&player.to_string()].points);
	let runes = |player: PlayerId| {
		let base = &view.players[&player.to_string()].base.cards;
		let runes = base.iter().filter(|card| {
			let def = session.pool.get(&card.card);
			def.is_some_and(|def| def.card_type == CardType::Rune)
		});
		let ready = runes.clone().filter(|card| !card.exhausted).count();
		format!("{ready} of {} runes ready", runes.count())
	};
	writeln!(
		report.text,
		"You: {}. They: {}.\nPoints: {points:?}\n\n## Log",
		runes(me()),
		runes(them())
	)
	.unwrap();
	let log: Vec<String> = session.log.iter().map(|line| line.text.clone()).collect();
	let start = log.iter().position(|line| line.starts_with("Turn 1"));
	for line in &log[start.unwrap_or(0)..] {
		writeln!(report.text, "{line}").unwrap();
	}
	let mut missing: Vec<String> = Vec::new();
	if let Some(step) = steps.get(next.get()) {
		missing.push(format!("never offered: {step:?}"));
		if step.starts_with("them: ") {
			missing.push(format!("their last answers: {their_answers:?}"));
		}
	}
	let mut from = 0;
	for part in &position.log {
		match log[from..].iter().position(|line| fits(line, part)) {
			Some(at) => from += at + 1,
			None => missing.push(format!("not in the log (in this order): {part:?}")),
		}
	}
	for part in &position.asks {
		if !asked.lines().any(|line| fits(line, part)) {
			missing.push(format!("never asked: {part:?}"));
		}
	}
	writeln!(report.text, "\n## Shown").unwrap();
	for line in &shown {
		writeln!(report.text, "{line}").unwrap();
	}
	for part in &position.shows {
		if !shown.iter().any(|line| fits(line, part)) {
			missing.push(format!("never shown: {part:?}"));
		}
	}
	for part in &position.never {
		if offered.iter().any(|label| fits(label, part)) {
			missing.push(format!("offered: {part:?}"));
		}
	}
	for (name, might) in &position.might {
		let found = end
			.iter()
			.find(|(_, card, view)| card == name && view.might.is_some())
			.and_then(|(_, _, view)| view.might);
		if found != Some(*might) {
			missing.push(format!("{name} has {found:?} Might, not {might}"));
		}
	}
	if let Some(wanted) = position.points
		&& wanted != points
	{
		missing.push(format!("points {points:?}, not {wanted:?}"));
	}
	for line in &missing {
		writeln!(report.text, "\nMISSING {line}").unwrap();
	}
	PAINTER.set(Some(std::mem::replace(
		&mut app.painter,
		paint::Painter::new(),
	)));
	(missing, report.text)
}

fn positions() -> Vec<Position> {
	let files = match std::env::var("AX_POSITIONS_FILE") {
		Ok(file) => vec![PathBuf::from(file)],
		Err(_) => {
			let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/positions");
			let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
				.unwrap()
				.map(|entry| entry.unwrap().path())
				.collect();
			files.sort();
			files
		}
	};
	files
		.iter()
		.flat_map(|file| {
			let text = std::fs::read_to_string(file).unwrap();
			serde_json::from_str::<Vec<Position>>(&text)
				.unwrap_or_else(|error| panic!("{}: {error}", file.display()))
		})
		.collect()
}

#[test]
fn real_cards_in_their_positions() {
	if !packs().exists() {
		return;
	}
	let wanted = std::env::var("AX_POSITIONS").unwrap_or_default();
	let cards = real_cards();
	let Cards::Pack(catalog) = &cards else {
		panic!("no pack");
	};
	let mut positions = positions();
	for position in &mut positions {
		position.spell(&catalog.pack.pool);
	}
	let next = AtomicUsize::new(0);
	// More would wait for each other in the drawing library and take longer.
	let threads = std::thread::available_parallelism().map_or(1, |count| count.get().div_ceil(4));
	let mut wrong: Vec<String> = std::thread::scope(|scope| {
		let players: Vec<_> = (0..threads)
			.map(|_| scope.spawn(|| play_the_rest(&positions, &next, &wanted)))
			.collect();
		players
			.into_iter()
			.flat_map(|player| player.join().unwrap())
			.collect()
	});
	wrong.sort();
	assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Plays the positions no other thread has taken; says what is missing.
fn play_the_rest(positions: &[Position], next: &AtomicUsize, wanted: &str) -> Vec<String> {
	let mut wrong = Vec::new();
	while let Some(position) = positions.get(next.fetch_add(1, Ordering::Relaxed)) {
		let title = position.title().to_string();
		let shown = wanted == "all"
			|| (wanted.split(';').map(str::trim)).any(|one| one == title || one == position.card);
		if !wanted.is_empty() && !shown {
			continue;
		}
		let folder = shown.then(|| {
			let name: String = title
				.chars()
				.map(|letter| {
					if letter.is_ascii_alphanumeric() {
						letter
					} else {
						'-'
					}
				})
				.collect();
			let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
				.join("../../../target/runs/positions")
				.join(name);
			let _ = std::fs::remove_dir_all(&folder);
			std::fs::create_dir_all(&folder).unwrap();
			folder
		});
		let played = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			play(position, folder.clone())
		}));
		let (missing, text) = played.unwrap_or_else(|panic| {
			let said = panic
				.downcast_ref::<String>()
				.cloned()
				.or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string))
				.unwrap_or_default();
			let said = format!("PANIC {said}");
			(vec![said.clone()], said)
		});
		if let Some(folder) = folder {
			std::fs::write(folder.join("report.txt"), text).unwrap();
		}
		wrong.extend((missing.iter()).map(|line| format!("{} ({title}): {line}", position.card)));
	}
	wrong
}
