//! The card walk: any card of the packs put in a deck and played through the table by clicks,
//! with a picture and the words of each question it asks, for a reviewer to read. Run for the
//! cards `AX_CARDS` names (ids, `;` between them; `list` writes every card's id, one printing
//! per name): `AX_CARDS="rb:unl-054-219" cargo test card_walk -- --ignored`. Each card gets a
//! folder of `target/runs/cards/`: `report.txt` and its pictures.

use super::*;
use arbiter_x_kernel::{CardId, ObjectId};
use arbiter_x_kernel_rift::cards::{CardDef, CardType};
use arbiter_x_kernel_rift::{Decision, Location, PlayStep};
use std::cell::RefCell;
use std::fmt::Write as _;

/// How many of the human's decisions a game is followed for, at most.
const DECISIONS: usize = 900;
/// How many pictures a card gets, at most.
const SHOTS: usize = 6;
/// How many copies of the card stand in its deck (a deck holds three of a card at most).
const COPIES: usize = 3;
/// How many games a card is looked for in.
const GAMES: u64 = 8;
/// How many games are followed once it came to the table: a rare trigger needs more than one.
const FOLLOWED: usize = 4;

fn out_dir() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/runs/cards")
}

fn folder_of(id: &str) -> String {
	id.chars()
		.map(|letter| {
			if letter.is_ascii_alphanumeric() {
				letter
			} else {
				'-'
			}
		})
		.collect()
}

#[test]
#[ignore = "every card played and its pictures written: run by hand"]
fn card_walk() {
	if !packs().exists() {
		return;
	}
	let wanted = std::env::var("AX_CARDS").unwrap_or_default();
	std::fs::create_dir_all(out_dir()).unwrap();
	if wanted.is_empty() || wanted == "list" {
		let cards = real_cards();
		let Cards::Pack(catalog) = &cards else {
			return;
		};
		let mut all: Vec<&CardDef> = catalog.pack.pool.iter().collect();
		all.sort_by(|a, b| (a.name.as_str(), &*a.id.0).cmp(&(b.name.as_str(), &*b.id.0)));
		all.dedup_by(|a, b| a.name == b.name);
		let list: String = all
			.iter()
			.map(|card| format!("{}\t{:?}\t{}\n", card.id.0, card.card_type, card.name))
			.collect();
		std::fs::write(out_dir().join("ALL.txt"), list).unwrap();
		std::fs::write(out_dir().join("TEXTS.txt"), texts(&all)).unwrap();
		return;
	}
	for id in wanted.split(';').map(str::trim).filter(|id| !id.is_empty()) {
		let folder = out_dir().join(folder_of(id));
		std::fs::create_dir_all(&folder).unwrap();
		let log = RefCell::new(String::new());
		let walked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
			walk(id, &folder, &log);
		}));
		if let Err(panic) = walked {
			let said = panic
				.downcast_ref::<String>()
				.cloned()
				.or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string))
				.unwrap_or_default();
			writeln!(
				log.borrow_mut(),
				"\nPANIC (a click the table did not take, or a check that failed): {said}"
			)
			.unwrap();
		}
		std::fs::write(folder.join("report.txt"), log.into_inner()).unwrap();
	}
}

/// Each card's printed text, then what the table says of its effect, of its abilities and of
/// each of their targets: read side by side after a change to the narrator.
fn texts(cards: &[&CardDef]) -> String {
	use crate::riftbound::session::target_labels;
	use arbiter_x_kernel_rift::narrate::{ability_text, effect_text};
	let mut out = String::new();
	for card in cards {
		writeln!(
			out,
			"# {} ({}): {}",
			card.name,
			card.id.0,
			card.text.as_deref().unwrap_or("").replace('\n', " / ")
		)
		.unwrap();
		let mut say = |kind: &str, effect: &arbiter_x_kernel_rift::cards::Effect| {
			writeln!(out, "  {kind}: {}", effect_text(effect)).unwrap();
			let (heading, labels) = target_labels(effect);
			if labels.len() > 1 || labels.first().is_some_and(|label| !label.is_empty()) {
				writeln!(out, "    targets: {heading} | {}", labels.join(" | ")).unwrap();
			}
		};
		if let Some(effect) = &card.effect {
			say("effect", effect);
		}
		if let Some(cost) = &card.cost_action {
			say("cost", &cost.action);
		}
		for trigger in &card.triggers {
			say("trigger", &trigger.effect);
		}
		for ability in &card.activated {
			say("ability", &ability.effect);
		}
		for ability in &card.activated {
			writeln!(out, "  row: {}", ability_text(ability, &card.domains)).unwrap();
		}
	}
	out
}

/// The cards with `target` in a deck of yours: the catalog, your deck and the other one.
/// `skip` passes over that many decks that could hold it (one whose champion the card is not
/// a Signature of does not start).
fn decks_with(
	target: &CardId,
	def: &CardDef,
	skip: usize,
	seed: u64,
	log: &RefCell<String>,
) -> Option<(Cards, usize, usize)> {
	let mut cards = real_cards();
	let Cards::Pack(catalog) = &mut cards else {
		return None;
	};
	let playable: Vec<usize> = (0..catalog.decks.len())
		.filter(|index| catalog.decks[*index].playable())
		.collect();
	let pool = catalog.pack.pool.clone();
	let fits = |index: &&usize| {
		catalog.decks[**index]
			.legend()
			.and_then(|legend| pool.get(legend))
			.is_some_and(|legend| {
				def.domains
					.iter()
					.all(|domain| legend.domains.contains(domain))
			})
	};
	let yours = match def.card_type {
		CardType::Rune => {
			writeln!(
				log.borrow_mut(),
				"A rune: it is channeled, never played. Not walked."
			)
			.unwrap();
			return None;
		}
		CardType::Legend => {
			let Some(found) = playable
				.iter()
				.find(|index| catalog.decks[**index].legend() == Some(target))
			else {
				writeln!(
					log.borrow_mut(),
					"No deck list of the packs has this legend. Not walked."
				)
				.unwrap();
				return None;
			};
			*found
		}
		CardType::Battlefield => playable[0],
		_ => match playable.iter().filter(fits).nth(skip) {
			Some(found) => *found,
			None => {
				writeln!(
					log.borrow_mut(),
					"No deck list of the packs can hold it (its domains, or the champion it is a Signature of). Not walked."
				)
				.unwrap();
				return None;
			}
		},
	};
	// Another opponent each game: one of them has the gear, the spell or the unit it needs.
	let others: Vec<usize> = playable
		.iter()
		.copied()
		.filter(|index| *index != yours)
		.collect();
	let theirs = *others.get((seed as usize * 17 + 3) % others.len().max(1))?;
	let deck = &mut catalog.decks[yours];
	writeln!(
		log.borrow_mut(),
		"Deck: {} (with the card put in it)",
		deck.name
	)
	.unwrap();
	let list = deck.list.as_mut()?;
	match def.card_type {
		CardType::Battlefield => {
			list.battlefields.retain(|card| card != target);
			list.battlefields.insert(0, target.clone());
			list.battlefields.truncate(3);
		}
		CardType::Legend => {}
		_ => {
			// Three copies in all, in the place of its champion's other Signature cards when
			// it is one (a deck holds three of those).
			let held = list.main_deck.iter().filter(|card| *card == target).count();
			let mut slots: Vec<usize> = (0..list.main_deck.len())
				.filter(|at| list.main_deck[*at] != *target)
				.collect();
			slots.sort_by_key(|at| {
				pool.get(&list.main_deck[*at])
					.is_none_or(|card| card.signature != def.signature)
			});
			for at in slots.into_iter().take(COPIES.saturating_sub(held)) {
				list.main_deck[at] = target.clone();
			}
		}
	}
	Some((cards, yours, theirs))
}

fn walk(id: &str, folder: &Path, log: &RefCell<String>) {
	let target = CardId::new(id);
	let Cards::Pack(catalog) = real_cards() else {
		return;
	};
	let Some(def) = catalog.pack.pool.get(&target).cloned() else {
		writeln!(log.borrow_mut(), "No card has the id {id}.").unwrap();
		return;
	};
	drop(catalog);
	writeln!(
		log.borrow_mut(),
		"# {} ({id})\n{:?}, Energy {}, Power {}, Might {:?}\nText: {}\n",
		def.name,
		def.card_type,
		def.energy_cost,
		def.power_cost,
		def.might,
		def.text.as_deref().unwrap_or("(none)")
	)
	.unwrap();
	let lasting = matches!(def.card_type, CardType::Legend | CardType::Battlefield);
	let shots = RefCell::new(0usize);
	// How many times each kind of question was pictured: the same one again shows nothing new.
	let kinds = RefCell::new(std::collections::HashMap::<String, usize>::new());
	let mut menu_done = false;
	let mut followed = 0;
	let mut skip = 0;
	let mut seed = 0u64;
	while seed < GAMES {
		if followed >= FOLLOWED || *shots.borrow() >= SHOTS {
			break;
		}
		let Some((cards, yours, theirs)) = decks_with(&target, &def, skip, seed, log) else {
			return;
		};
		let mut app = App::new(cards, seed);
		app.react_time = None;
		if let Err(error) = app.start(Some((yours, theirs)), BotKind::Tactical) {
			writeln!(log.borrow_mut(), "This deck cannot hold it: {error}").unwrap();
			skip += 1;
			continue;
		}
		app.animate = false;
		draw_at(&mut app, 1280, 720);
		writeln!(log.borrow_mut(), "\n== Game with seed {seed}").unwrap();
		let (mut decisions, mut last, mut plays, mut uses) = (0usize, 0usize, 0usize, 0usize);
		let mut seen = lasting;
		let mut follows = false;
		play_watched(app, seed, &mut |app, legal, wanted| {
			decisions += 1;
			let quiet = if lasting { 250 } else { 120 };
			if decisions > DECISIONS
				|| (plays > 0 && decisions - last > quiet)
				|| *shots.borrow() >= SHOTS
			{
				return None;
			}
			let session = app.session.as_ref().unwrap();
			let state = session.game.state();
			let is_target = |id: ObjectId| {
				state
					.objects
					.get(id.0 as usize)
					.is_some_and(|object| object.card == target)
			};
			let decision = session.decision().cloned();
			let mut choice = wanted;
			let mut why = "";
			if plays < 2
				&& let Some(index) = legal
					.iter()
					.position(|choice| matches!(choice, Choice::Play { card } if is_target(*card)))
			{
				choice = index;
				why = "the card is played";
				plays += 1;
			} else if uses < 3
				&& let Some(index) = legal.iter().position(
					|choice| matches!(choice, Choice::Activate { source, .. } if is_target(*source)),
				) {
				choice = index;
				why = "its ability is used";
				uses += 1;
			}
			let question = crate::riftbound::app::question_of(session);
			let playing =
				matches!(&decision, Some(Decision::Play { card, .. }) if is_target(*card));
			let said = format!("{decision:?}");
			let window = matches!(
				decision,
				Some(Decision::MainAction | Decision::Priority | Decision::Focus { .. })
			);
			let asks = state.objects.iter().enumerate().any(|(id, object)| {
				object.card == target
					&& (said.contains(&format!("source: ObjectId({id})"))
						|| said.contains(&format!("card: ObjectId({id})")))
			});
			let about = playing
				|| asks
				|| question
					.as_ref()
					.is_some_and(|question| question.card.as_ref() == Some(&target));
			// The question right after one of its own is most often the rest of its effect.
			let after = follows && !about && !window;
			// The players pass in between: the effect resolves after.
			if !matches!(decision, Some(Decision::Priority)) || !why.is_empty() {
				follows = about || !why.is_empty();
			}
			// While the card is played, a target is picked rather than none: its lines fill.
			if playing
				&& matches!(
					&decision,
					Some(Decision::Play {
						step: PlayStep::Target { .. } | PlayStep::CostAction,
						..
					})
				)
				&& !matches!(legal[choice], Choice::Target { .. })
				&& let Some(index) = legal
					.iter()
					.position(|choice| matches!(choice, Choice::Target { .. }))
			{
				choice = index;
			}
			let mine = session.human_turn() && matches!(decision, Some(Decision::MainAction));
			let labels: Vec<String> = legal.iter().map(|choice| session.label(choice)).collect();
			let prompt = session.prompt();
			let lines = session.play_lines();
			let picture = |app: &mut App, name: &str| {
				// The strip of a reveal lasts seconds for a player, but the walk does not wait.
				if let Some(session) = &mut app.session {
					session.reveal = None;
				}
				app.pointer_moved(4.0, 4.0);
				std::fs::write(folder.join(name), render_png(app, 1280, 720)).unwrap();
			};
			// Its menu, once it stands on your side of the board.
			if mine && !menu_done && why.is_empty() {
				app.refresh();
				let board = app.board.as_ref().unwrap();
				let key = board
					.elements
					.iter()
					.find(|element| {
						!board.hand.contains(&element.key)
							&& matches!(element.key, Key::Object(_))
							&& element.card_view().is_some_and(|view| {
								view.card == target
									&& view.controller == crate::riftbound::session::me()
							})
					})
					.map(|element| element.key)
					.or_else(|| {
						board
							.view
							.battlefields
							.iter()
							.position(|field| field.card == target)
							.map(|index| Key::Place(Location::Battlefield(index as u8)))
					})
					.filter(|key| board.element(*key).is_some());
				if let Some(key) = key {
					menu_done = true;
					seen = true;
					click_key(app, key);
					let mut log = log.borrow_mut();
					match &app.popup {
						Some(popup) => {
							let count = *shots.borrow() + 1;
							*shots.borrow_mut() = count;
							writeln!(
								log,
								"\n## Picture {count:02}.png: a click on the card opens its menu"
							)
							.unwrap();
							for item in &popup.items {
								writeln!(
									log,
									"- row: {} {}",
									item.label,
									item.note.as_deref().unwrap_or_default()
								)
								.unwrap();
							}
							drop(log);
							picture(app, &format!("{count:02}.png"));
						}
						None => {
							let count = *shots.borrow() + 1;
							*shots.borrow_mut() = count;
							writeln!(
								log,
								"\n## Picture {count:02}.png: the card on your side of the board; a click on it opens no menu"
							)
							.unwrap();
							drop(log);
							picture(app, &format!("{count:02}.png"));
						}
					}
					app.popup = None;
					app.drag = None;
					app.refresh();
				}
			}
			if about || after || !why.is_empty() {
				last = decisions;
				seen = true;
				// A play or a use is a line of text: the table shows nothing of it yet.
				if window {
					writeln!(log.borrow_mut(), "\n## {why}: {}", labels[choice]).unwrap();
					return Some(choice);
				}
				let kind: String = said
					.chars()
					.filter(|letter| !letter.is_ascii_digit())
					.take(60)
					.collect();
				let times = {
					let mut kinds = kinds.borrow_mut();
					let times = kinds.entry(kind).or_default();
					*times += 1;
					*times
				};
				if times > if playing { 3 } else { 2 } {
					return Some(choice);
				}
				let count = *shots.borrow() + 1;
				*shots.borrow_mut() = count;
				let mut log = log.borrow_mut();
				writeln!(
					log,
					"\n## Picture {count:02}.png{}",
					if after {
						" (the question right after one of the card's)"
					} else {
						""
					}
				)
				.unwrap();
				writeln!(
					log,
					"Decision: {}",
					said.chars().take(220).collect::<String>()
				)
				.unwrap();
				writeln!(log, "Prompt: {prompt}").unwrap();
				if let Some(question) = &question {
					writeln!(
						log,
						"Question window: verb {:?}, text {:?}",
						question.verb, question.text
					)
					.unwrap();
				}
				if !lines.1.is_empty() {
					writeln!(log, "Lines (heading {:?}):", lines.0).unwrap();
					for line in &lines.1 {
						writeln!(
							log,
							"  {} {} -> {}",
							if line.now { ">" } else { "-" },
							line.label,
							line.chosen.as_deref().unwrap_or("(empty)")
						)
						.unwrap();
					}
				}
				writeln!(log, "Answers ({}):", labels.len()).unwrap();
				for (index, label) in labels.iter().enumerate().take(16) {
					writeln!(
						log,
						"  {} {label}",
						if index == choice { "CLICKED" } else { "-" }
					)
					.unwrap();
				}
				drop(log);
				picture(app, &format!("{count:02}.png"));
			}
			Some(choice)
		});
		if plays > 0 || (lasting && *shots.borrow() > 0) {
			followed += 1;
		}
		let game = seed;
		seed += 1;
		writeln!(
			log.borrow_mut(),
			"\nSeed {game}: {decisions} decisions followed, played {plays} time(s), ability used {uses} time(s)."
		)
		.unwrap();
		if !seen {
			writeln!(
				log.borrow_mut(),
				"The card never came to be played in this game."
			)
			.unwrap();
		}
	}
	if followed == 0 {
		writeln!(
			log.borrow_mut(),
			"\nNEVER PLAYED in {GAMES} games: nothing of its table was seen."
		)
		.unwrap();
	}
}
