//! The log and what the table says: lines in the player's words, cards revealed, the
//! prompt above the board.

use super::*;
use arbiter_x_kernel_rift::narrate::{About, effect_text_about};
use arbiter_x_play::words::{Linked, link};

/// Cards a player just revealed, shown over the table for a moment, and again when asked until
/// the next turn: each card and what then happened to it ("recycled", "to hand"…), if anything
/// did in the same step.
#[derive(Debug, Clone)]
pub struct Reveal {
	pub by: PlayerId,
	pub cards: Vec<(arbiter_x_kernel::CardId, Option<&'static str>)>,
	/// The revealed objects, in `cards` order: a later step that moves one adds its caption.
	pub objects: Vec<arbiter_x_kernel::ObjectId>,
	/// Cards looked at, not revealed (a dig that had nothing to take): only you see them.
	pub look: bool,
	pub at: Instant,
}

/// A narrated line and the card it is about (shown when the line is hovered).
#[derive(Debug, Clone)]
pub struct LogLine {
	pub text: String,
	pub card: Option<arbiter_x_kernel::CardId>,
	/// The parts of the text that name a card, each with the card's id.
	pub links: Vec<(std::ops::Range<usize>, String)>,
	/// How the line is drawn (a turn divider, a point, a death…).
	pub kind: LogKind,
	/// Yours (`Some(true)`), the other player's, or nobody's.
	pub mine: Option<bool>,
}

/// The kinds of log lines the timeline draws apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
	/// A turn starts: a divider with whose turn it is.
	Turn,
	/// A showdown or a combat starts.
	Fight,
	/// Points scored.
	Score,
	/// The game is won.
	Win,
	/// A unit died.
	Kill,
	/// A play, a move, an effect.
	Normal,
	/// Bookkeeping: passes, payments, draws.
	Detail,
	/// The game was taken back to here (undo).
	Undo,
}

/// One line of a card being played (`Session::play_lines`): what is asked for, in rules
/// text, the card chosen for it once there is one, whether it is the one asked now, and the
/// pick to take back to choose it again (`Session::marks`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayLine {
	pub label: String,
	pub chosen: Option<String>,
	pub now: bool,
	pub mark: Option<usize>,
}

/// A log line's text with where it names each of `cards`.
pub fn linked_line(text: &str, mut cards: Vec<(String, arbiter_x_kernel::CardId)>) -> Linked {
	cards.sort_by_key(|card| std::cmp::Reverse(card.0.len()));
	let names: Vec<&str> = cards.iter().map(|(name, _)| name.as_str()).collect();
	let mut marked = arbiter_x_play::words::link_names(text, &names);
	for (name, card) in &cards {
		marked = marked.replace(&format!("[[{name}]]"), &link(&card.0, name));
	}
	Linked::read(&marked)
}

/// Log text without emoji: the UI font has none, and icons are drawn, not typed.
/// Names the players from the human's side: "P1 passes." becomes "You pass.", "P2 attacks P1"
/// "Opponent attacks you", "P2's base" "their base", "Mira [P1]" "Mira [yours]". The narrator is shared with the terminal
/// client, which keeps P1 and P2.
pub fn personal(text: &str) -> String {
	// What a sentence about you calls "their" is yours: "P1 keeps their hand." is "You keep
	// your hand."
	let me = format!("{} ", me());
	text.split_inclusive(". ")
		.map(|sentence| {
			// Before the names: "P2's base" becomes "their base", and stays so.
			if sentence.starts_with(&me) {
				personal_names(&sentence.replace(" their ", " your "))
			} else {
				personal_names(sentence)
			}
		})
		.collect()
}

/// `personal`, for the players' names alone.
fn personal_names(text: &str) -> String {
	let me = me().to_string();
	let them = opponent();
	let named = them != "Opponent";
	let mut out = String::with_capacity(text.len() + 8);
	let mut rest = text;
	while let Some(at) = rest.find('P') {
		let (before, from) = rest.split_at(at);
		out.push_str(before);
		let digits = from[1..].chars().take_while(char::is_ascii_digit).count();
		let word_before = out.chars().last().is_some_and(char::is_alphanumeric);
		if digits == 0 || word_before {
			out.push('P');
			rest = &from[1..];
			continue;
		}
		let name = &from[..1 + digits];
		let mut after = &from[1 + digits..];
		let possessive = after.starts_with("'s");
		if possessive {
			after = &after[2..];
		}
		let lead = out.trim_end();
		let start = lead.is_empty() || lead.ends_with(['.', ':', '·', '!', '⇄']);
		let mine = name == me;
		let tag = out.ends_with('[') && after.starts_with(']');
		let word = match (mine, possessive, start) {
			_ if tag => {
				if mine {
					"yours"
				} else {
					"theirs"
				}
			}
			(true, true, true) => "Your",
			(true, true, false) => "your",
			(true, false, true) => "You",
			(true, false, false) => "you",
			(false, true, true) => "Their",
			(false, true, false) => "their",
			(false, false, true) if named => them.as_str(),
			(false, false, false) if named => them.as_str(),
			(false, false, true) => "Opponent",
			(false, false, false) => "the opponent",
		};
		out.push_str(word);
		if mine
			&& !possessive
			&& start
			&& let Some(verb) = after.strip_prefix(' ')
		{
			let end = verb
				.find(|c: char| !c.is_ascii_alphabetic())
				.unwrap_or(verb.len());
			out.push(' ');
			out.push_str(&plural(&verb[..end]));
			after = &verb[end..];
		}
		rest = after;
	}
	out.push_str(rest);
	out
}

/// The verb for "you": "passes" -> "pass", "draws" -> "draw", "has" -> "have".
pub(super) fn plural(verb: &str) -> String {
	match verb {
		"has" => return "have".into(),
		"is" => return "are".into(),
		"does" => return "do".into(),
		"goes" => return "go".into(),
		_ => {}
	}
	if let Some(stem) = verb.strip_suffix("ies")
		&& !stem.is_empty()
	{
		return format!("{stem}y");
	}
	for ending in ["sses", "shes", "ches", "xes", "zes"] {
		if verb.ends_with(ending) {
			return verb[..verb.len() - 2].into();
		}
	}
	match verb.strip_suffix('s') {
		Some(stem) if !stem.is_empty() && !stem.ends_with('s') => stem.into(),
		_ => verb.into(),
	}
}

pub(super) fn plain(text: &str) -> String {
	let kept: String = text
		.chars()
		.filter(|c| {
			let code = *c as u32;
			!(code >= 0x1F000
				|| (0x2600..0x27C0).contains(&code)
				|| (0x2B00..0x2C00).contains(&code)
				|| code == 0xFE0F
				|| code == 0x200D)
		})
		.collect();
	spoken(kept.trim())
}

/// The symbols of a cost in words, as a log line draws none: "{1}[Mind][Mind]" is "1 Energy and
/// 2 Mind Power". Any other bracket stays.
fn spoken(text: &str) -> String {
	let mut said = String::with_capacity(text.len());
	let mut rest = text;
	while let Some(start) = rest.find(['{', '[']) {
		said.push_str(&rest[..start]);
		rest = &rest[start..];
		let mut parts: Vec<(String, u32)> = Vec::new();
		while let Some((name, count, after)) = symbol(rest) {
			match parts.iter_mut().find(|(seen, _)| *seen == name) {
				Some((_, all)) => *all += count,
				None => parts.push((name, count)),
			}
			rest = after;
		}
		if parts.is_empty() {
			said.push_str(&rest[..1]);
			rest = &rest[1..];
		} else {
			let words: Vec<String> = parts
				.iter()
				.map(|(name, count)| format!("{count} {name}"))
				.collect();
			said.push_str(&words.join(" and "));
		}
	}
	said.push_str(rest);
	said
}

/// The cost symbol `text` starts with: its name, how many, and the text after it.
fn symbol(text: &str) -> Option<(String, u32, &str)> {
	if let Some(inside) = text.strip_prefix('{') {
		let (count, after) = inside.split_once('}')?;
		return Some(("Energy".into(), count.parse().ok()?, after));
	}
	let (name, after) = text.strip_prefix('[')?.split_once(']')?;
	match name {
		"Rainbow" => Some(("Power of any domain".into(), 1, after)),
		"Fury" | "Calm" | "Mind" | "Body" | "Chaos" | "Order" => {
			Some((format!("{name} Power"), 1, after))
		}
		_ => None,
	}
}

impl Session {
	/// Keeps the cards revealed among `events` (and what became of each in the same step) to
	/// show them over the table.
	pub fn note_reveals(&mut self, events: &[arbiter_x_kernel_rift::Event]) {
		use arbiter_x_kernel_rift::Event;
		use arbiter_x_kernel_rift::cards::PutTo;
		// A reveal still on screen takes what happens to its cards next (`ogn-156-298`: the card
		// chosen from the hand is recycled a step later).
		let begins = |event: &Event| matches!(event, Event::TurnStarted { .. });
		let mut old = self.reveal.take();
		// One that nothing happens to is there to be seen again until the next turn.
		let passed = |reveal: &mut Reveal| reveal.at.elapsed() >= std::time::Duration::from_secs(8);
		let seen = old.take_if(passed).filter(|_| !events.iter().any(begins));
		let (mut by, mut objects, mut cards, mut look, kept_at) = match old {
			Some(reveal) => (
				Some(reveal.by),
				reveal.objects,
				reveal.cards,
				reveal.look,
				Some(reveal.at),
			),
			_ => (None, Vec::new(), Vec::new(), false, None),
		};
		let mut changed = false;
		let mut started = false;
		for event in events {
			match event {
				Event::Revealed {
					by: who,
					object,
					card,
				} => {
					// A new reveal replaces the one on screen.
					if !started {
						started = true;
						objects.clear();
						cards.clear();
					}
					by = Some(*who);
					look = false;
					objects.push(*object);
					cards.push((card.clone(), None));
					changed = true;
				}
				Event::Put { object, to, .. } => {
					if let Some(position) = objects.iter().position(|seen| seen == object) {
						cards[position].1 = Some(match to {
							PutTo::Hand => "to hand",
							PutTo::Base => "to base",
							PutTo::Trash => "trashed",
							PutTo::Banishment | PutTo::BanishmentKept => "banished",
							PutTo::DeckTop | PutTo::DeckTopOrBottom => "on the deck",
							PutTo::DeckBottom => "recycled",
							PutTo::ChampionZone => "to the Champion Zone",
						});
						changed = true;
					}
				}
				// Cards looked at (a dig): shown like a reveal, to their player only (the view
				// gives no cards to anyone else).
				Event::Dug { player, looked, .. } if !looked.is_empty() => {
					started = true;
					by = Some(*player);
					look = true;
					objects = looked.iter().map(|(object, _)| *object).collect();
					cards = looked
						.iter()
						.map(|(_, card)| (card.clone(), None))
						.collect();
					changed = true;
				}
				// The cards looked at and not taken went under the deck.
				Event::Recycled { player, .. } if look && by == Some(*player) => {
					for card in &mut cards {
						if card.1.is_none() {
							card.1 = Some("recycled");
						}
					}
					changed = true;
				}
				Event::Drew { object, .. } => {
					if let Some(position) = objects.iter().position(|seen| seen == object) {
						cards[position].1 = Some("to hand");
						changed = true;
					}
				}
				Event::Discarded { object, .. } => {
					if let Some(position) = objects.iter().position(|seen| seen == object) {
						cards[position].1 = Some("discarded");
						changed = true;
					}
				}
				_ => {}
			}
		}
		if let Some(by) = by
			&& self.replay.is_none()
		{
			let at = match kept_at {
				Some(at) if !changed => at,
				_ => Instant::now(),
			};
			self.reveal = Some(Reveal {
				by,
				cards,
				objects,
				look,
				at,
			});
		} else {
			self.reveal = seen;
		}
	}

	/// What the target asked now is chosen for: the instructions being chosen for (a modal
	/// card's chosen mode alone), the targets chosen so far, and whether it is a repeat's.
	/// `None` when no target of a card or of an ability is asked.
	fn aiming(&self) -> Option<Aiming> {
		use arbiter_x_kernel_rift::PlayStep;
		use arbiter_x_kernel_rift::cards::Effect;
		use arbiter_x_kernel_rift::state::Prompt;
		let state = self.game.state();
		let aiming = match self.decision()? {
			Decision::Play {
				card,
				step: step @ (PlayStep::Target { .. } | PlayStep::RepeatTarget),
				targets,
				..
			} => {
				let object = state.objects.get(card.0 as usize)?;
				let effect = self.pool.get(&object.card)?.effect.as_ref()?;
				let Some(Prompt::Play(draft)) = &state.prompt else {
					return None;
				};
				let repeat = draft
					.repeats
					.last()
					.filter(|_| *step == PlayStep::RepeatTarget);
				let modes = match (repeat, effect) {
					(Some(repeat), Effect::Choose { .. }) => &repeat.modes,
					_ => &draft.modes,
				};
				Aiming {
					effect: effect.mode(modes)?.into_owned(),
					targets: repeat.map_or(targets, |repeat| &repeat.targets).clone(),
					repeat: repeat.is_some(),
				}
			}
			Decision::ChooseTarget { .. } => {
				let open = arbiter_x_kernel_rift::open_activation(&self.pool, state)?;
				Aiming {
					effect: open.effect,
					targets: open.targets,
					repeat: false,
				}
			}
			_ => return None,
		};
		(aiming.targets.len() < aiming.effect.slots().len()).then_some(aiming)
	}

	/// What the button that leaves a target out is called: "Done" once one of the same "up to
	/// N" is picked, else "Skip".
	pub fn skip_label(&self) -> std::borrow::Cow<'static, str> {
		// "You may play a Mech instead": the token named is played.
		if let Some(words) = self.narrator().skip_words() {
			return words.into();
		}
		let more = self.aiming().is_some_and(|aiming| {
			aiming.effect.slots()[aiming.targets.len()].group
				&& matches!(aiming.targets.last(), Some(Some(_)))
		});
		if more { "Done" } else { "Skip" }.into()
	}

	/// What a target is asked for, in the words of its own instruction ("deal 4 to a unit"):
	/// never the whole effect, and never "target 1 of 2". An effect that chooses several
	/// targets is a line each, numbered: the targets chosen with their names, an arrow before
	/// the one asked now. `None` for any other question.
	pub fn target_text(&self, decision: &Decision) -> Option<String> {
		if let Decision::ChooseTarget { effect, .. } = decision {
			let open = arbiter_x_kernel_rift::open_activation(&self.pool, self.game.state());
			if let Some(cost) = open.and_then(|open| open.cost).filter(|cost| cost.asked) {
				return Some(cost_label(&cost, cost.cards.len()));
			}
			// "You may make new choices for it": which target it has now.
			if let Some(arbiter_x_kernel_rift::state::Prompt::Rechoose(rechoose)) =
				&self.game.state().prompt
			{
				let narrator = self.narrator();
				let now = rechoose.old.get(rechoose.chosen.len()).copied().flatten();
				let now = now.map_or_else(String::new, |unit| {
					format!(" (now {})", narrator.card(unit))
				});
				let text = narrator.resolving_question(effect);
				return Some(format!("new choice{now}: {text}"));
			}
			// What it does to its own card after is part of what is asked.
			let after = self.narrator().aftermath();
			if !after.is_empty()
				&& let Some(aiming) = self.aiming()
			{
				return Some(self.aimed_text(&aiming)? + &after);
			}
			// An instruction resolving: its target is chosen now.
			if self.aiming().is_none() {
				let text = self.narrator().resolving_question(effect);
				return (!text.is_empty()).then_some(text);
			}
		}
		let aiming = self.aiming()?;
		let mut text = self.aimed_text(&aiming)?;
		if let Decision::Play { card, .. } = decision
			&& let Some(less) = self.narrator().choice_discount(*card)
		{
			text = format!("{text} ({less})");
		}
		Some(if aiming.repeat {
			format!("Repeat: {text}")
		} else {
			text
		})
	}

	/// The Might of the targets chosen out of the most they may total: " · 4/8 Might".
	/// Nothing for a target asked without such a limit.
	fn might_count(
		&self,
		slots: &[arbiter_x_kernel_rift::cards::TargetSlot],
		targets: &[Option<arbiter_x_kernel::ObjectId>],
	) -> String {
		use arbiter_x_kernel_rift::cards::Pairing;
		let most = slots.iter().find_map(|slot| match slot.pairing {
			Pairing::TotalMight(most) => Some(most),
			_ => None,
		});
		let Some(most) = most else {
			return String::new();
		};
		let held = match self.batch.as_ref().and_then(|batch| batch.held.as_ref()) {
			Some(Choice::Target { unit }) => Some(*unit),
			_ => None,
		};
		let view = self.view();
		let total: u32 = targets
			.iter()
			.copied()
			.flatten()
			.chain(held)
			.filter_map(|id| view.find(id)?.might)
			.sum();
		format!(" · {total}/{most} Might")
	}

	/// What the words of an effect being aimed stand for: "here", "your trash", and "it" until a
	/// target of its own is chosen.
	fn aimed_about(&self, targets: &[Option<arbiter_x_kernel::ObjectId>]) -> About {
		let mut about = self.narrator().about();
		about.chosen = false;
		if !targets.is_empty() {
			about.it = None;
		}
		about
	}

	/// The Bonus Damage the damage of `effect` gets now: " (+1 Bonus Damage)".
	fn bonus_text(&self, effect: &arbiter_x_kernel_rift::cards::Effect) -> String {
		use arbiter_x_kernel_rift::cards::Effect;
		// A split is dealt a point at a time, with none.
		let deals = effect.parts().iter().any(|part| {
			matches!(part, Effect::Deal { .. })
				|| matches!(part, Effect::Each { effect, .. } if matches!(**effect, Effect::Deal { .. }))
		});
		match arbiter_x_kernel_rift::open_bonus_damage(&self.pool, self.game.state()) {
			bonus if deals && bonus > 0 => format!(" (+{bonus} Bonus Damage)"),
			_ => String::new(),
		}
	}

	/// `target_text` of a card being played or of an ability.
	fn aimed_text(&self, aiming: &Aiming) -> Option<String> {
		let slots = aiming.effect.slots();
		let about = self.aimed_about(&aiming.targets);
		let (now, total) = (aiming.targets.len(), slots.len());
		let text = instruction_text(&aiming.effect, now, &about);
		if text.is_empty() {
			return None;
		}
		let bonus = self.bonus_text(&aiming.effect);
		if total < 2 {
			return Some(text + &bonus);
		}
		let name = |at: usize| {
			let id = aiming.targets.get(at).copied().flatten()?;
			let object = self.game.state().objects.get(id.0 as usize)?;
			Some(self.pool.get(&object.card)?.name.as_str())
		};
		let steps: Vec<String> = (0..total)
			.map(|at| capital(&instruction_text(&aiming.effect, at, &about)))
			.collect();
		// The same instruction for every target: said once, then the targets chosen.
		if steps.iter().all(|step| *step == steps[0]) {
			// "Up to N" has no count to reach.
			let said = shared_text(&aiming.effect, &steps[0], &about) + &bonus;
			let mut lines = vec![if slots.iter().any(|slot| slot.group) {
				format!("{said}{}", self.might_count(&slots, &aiming.targets))
			} else {
				format!("{said} · {}/{total}", now + 1)
			}];
			lines.extend((0..now).filter_map(|at| Some(format!("{}: {}", at + 1, name(at)?))));
			return Some(lines.join("\n"));
		}
		let lines: Vec<String> = steps
			.iter()
			.enumerate()
			.filter(|(at, _)| *at <= now || !one_more(&slots, *at))
			.map(|(at, step)| match name(at) {
				_ if at == now => format!("→ {} · {step}", at + 1),
				Some(name) => format!("{} · {step}: {name}", at + 1),
				None => format!("{} · {step}", at + 1),
			})
			.chain((!bonus.is_empty()).then(|| bonus.trim().to_string()))
			.collect();
		Some(lines.join("\n"))
	}

	/// The card whose effect asks the open question, when the question itself does not say it
	/// (a discard, a card looked at, a card to take): the one that is resolving.
	pub fn asker(&self) -> Option<arbiter_x_kernel::ObjectId> {
		use arbiter_x_kernel_rift::Event;
		use arbiter_x_kernel_rift::state::Prompt;
		let state = self.game.state();
		match &state.prompt {
			Some(Prompt::Dig(digging)) if digging.source.is_some() => return digging.source,
			Some(Prompt::Dig(_) | Prompt::Discard(_) | Prompt::Predict { .. }) => {}
			_ => return None,
		}
		if let Some(resume) = &state.resume {
			return Some(resume.item.card);
		}
		// What resolves says so before its question is answered: nothing began since.
		self.game
			.log()
			.iter()
			.rev()
			.take_while(|event| {
				!matches!(
					event,
					Event::Triggered { .. }
						| Event::Activated { .. }
						| Event::TurnStarted { .. }
						| Event::PhaseEntered { .. }
						| Event::PriorityPassed { .. }
				)
			})
			.find_map(|event| match event {
				Event::Resolved { object, .. } => Some(*object),
				_ => None,
			})
	}

	/// Which of the cards a Predict looks at is shown, and how many there are: "2/3". `None`
	/// for one alone.
	fn predict_count(&self) -> Option<String> {
		use arbiter_x_kernel_rift::Event;
		use arbiter_x_kernel_rift::state::Prompt;
		let Some(Prompt::Predict { next, kept, .. }) = &self.game.state().prompt else {
			return None;
		};
		let mut recycled = 0;
		for event in self.game.log().iter().rev() {
			match event {
				Event::Recycled { .. } => recycled += 1,
				Event::Predicted { .. } => break,
				// A card put on top of the deck: looked at alone.
				Event::Put { .. } | Event::PutFromHand { .. } => return None,
				_ => {}
			}
		}
		let at = kept.len() + recycled + 1;
		let total = at + next.len();
		(total > 1).then(|| format!("{at}/{total}"))
	}

	/// Whether the top or the bottom of the Main Deck is asked for a card put there, not for one
	/// looked at.
	pub(super) fn puts_back(&self) -> bool {
		use arbiter_x_kernel_rift::Event;
		use arbiter_x_kernel_rift::state::Prompt;
		matches!(&self.game.state().prompt, Some(Prompt::Predict { next, kept, .. })
			if next.is_empty() && kept.is_empty())
			&& self
				.game
				.log()
				.iter()
				.rev()
				.find_map(|event| match event {
					Event::Predicted { .. } | Event::Recycled { .. } => Some(false),
					Event::Put { .. } | Event::PutFromHand { .. } => Some(true),
					_ => None,
				})
				.unwrap_or(false)
	}

	/// Which of the tokens being played is placed now, and how many there are: "2/3". `None`
	/// for one alone.
	fn token_count(&self) -> Option<String> {
		use arbiter_x_kernel_rift::cards::Effect;
		use arbiter_x_kernel_rift::{Event, OpenPlace};
		let Some(OpenPlace::Token { token, left, .. }) =
			arbiter_x_kernel_rift::open_place(&self.pool, self.game.state())
		else {
			return None;
		};
		let placed = self
			.game
			.log()
			.iter()
			.rev()
			.take_while(|event| !matches!(event, Event::Resolved { .. }))
			.filter(|event| matches!(event, Event::TokenPlayed { card, .. } if *card == token))
			.count();
		// Those of the instructions after this one (a repeat).
		let waiting: u32 = self
			.game
			.state()
			.resume
			.iter()
			.map(|resume| {
				let steps = resume.steps.iter().flat_map(Effect::parts);
				steps
					.map(|step| match step {
						Effect::Token {
							token: next,
							count,
							per: None,
							..
						} if next.card_id() == token => *count,
						_ => 0,
					})
					.sum::<u32>()
			})
			.sum();
		let total = placed + left + waiting as usize;
		(total > 1).then(|| format!("{}/{total}", placed + 1))
	}

	/// An ability of yours was just put on the chain and nobody acted since: the one ordered
	/// now goes over it.
	fn trigger_placed(&self) -> bool {
		use arbiter_x_kernel_rift::Event;
		self.game
			.log()
			.iter()
			.rev()
			.take_while(|event| {
				!matches!(
					event,
					Event::Resolved { .. }
						| Event::Played { .. }
						| Event::Activated { .. }
						| Event::PriorityPassed { .. }
						| Event::PhaseEntered { .. }
				)
			})
			.any(
				|event| matches!(event, Event::Triggered { controller, .. } if *controller == me()),
			)
	}

	/// The lines of the card being played, while its cost's object or one of its targets is
	/// asked: one for what its cost acts on, one for each target, each filled with the card
	/// chosen for it. Empty for anything else, and for a card with one target and no such
	/// cost (its question says it all). Targets that answer the same instruction are named by
	/// what each is, under it: the instruction comes first, as the heading (`target_labels`).
	pub fn play_lines(&self) -> (String, Vec<PlayLine>) {
		use arbiter_x_kernel_rift::PlayStep;
		use arbiter_x_kernel_rift::narrate::effect_text;
		use arbiter_x_kernel_rift::state::Prompt;
		let Some(Decision::Play {
			card,
			step,
			targets,
			..
		}) = self.decision()
		else {
			return self.activation_lines();
		};
		if !matches!(step, PlayStep::CostAction | PlayStep::Target { .. }) {
			return Default::default();
		}
		let state = self.game.state();
		let Some(def) = state
			.objects
			.get(card.0 as usize)
			.and_then(|object| self.pool.get(&object.card))
		else {
			return Default::default();
		};
		let draft = match &state.prompt {
			Some(Prompt::Play(draft)) if draft.card == *card => Some(draft),
			_ => None,
		};
		let marks = self.marks();
		let name = |id| self.linked_name(id);
		let pick = |id: arbiter_x_kernel::ObjectId| Choice::Target { unit: id };
		let asked = |label: String| self.asked_line(label);
		let mut lines = Vec::new();
		let cost = def.cost_action.as_ref().or_else(|| {
			draft
				.filter(|draft| draft.repeated())
				.and(def.repeat_action.as_ref())
		});
		if let (Some(cost), Some(draft)) = (cost, draft) {
			let label = format!(
				"{} {}",
				if cost.optional {
					"[Optional cost]"
				} else {
					"[Cost]"
				},
				capital(&effect_text(&cost.action))
			);
			for object in draft.cost_objects() {
				lines.push(PlayLine {
					label: label.clone(),
					chosen: Some(name(object)),
					now: false,
					mark: marks.iter().position(|mark| *mark == pick(object)),
				});
			}
			if draft.cost_object == Some(None) {
				lines.push(PlayLine {
					label: label.clone(),
					chosen: Some("not paid".to_string()),
					now: false,
					mark: None,
				});
			}
			if *step == PlayStep::CostAction {
				let gain = self
					.narrator()
					.cost_gain(*card)
					.map_or_else(String::new, |gain| format!(". {gain}"));
				lines.push(asked(label + &gain));
			}
		}
		let mut heading = String::new();
		// A modal card shows the mode chosen alone.
		let modes = draft.map_or(&[][..], |draft| &draft.modes);
		if let Some(effect) = def.effect.as_ref().and_then(|effect| effect.mode(modes)) {
			let (said, labels) = labels_about(&effect, &self.aimed_about(targets));
			let slots = effect.slots();
			heading = said + &self.might_count(&slots, targets) + &self.bonus_text(&effect);
			for (at, label) in labels.into_iter().enumerate() {
				if matches!(step, PlayStep::Target { slot } if usize::from(*slot) == at) {
					lines.push(asked(label));
					continue;
				}
				// One more of an "up to N" group has no line until it is asked or filled:
				// "any number" would list forty.
				if one_more(&slots, at) && !matches!(targets.get(at), Some(Some(_))) {
					continue;
				}
				let (chosen, mark) = match targets.get(at) {
					Some(Some(id)) => (
						Some(name(*id)),
						marks.iter().rposition(|mark| *mark == pick(*id)),
					),
					Some(None) => (Some("none".to_string()), None),
					None => (None, None),
				};
				lines.push(PlayLine {
					label,
					chosen,
					now: false,
					mark,
				});
			}
		}
		if lines.len() < 2 && *step != PlayStep::CostAction {
			return Default::default();
		}
		(heading, lines)
	}

	/// The name of an object's card, as a link.
	fn linked_name(&self, id: arbiter_x_kernel::ObjectId) -> String {
		self.game
			.state()
			.objects
			.get(id.0 as usize)
			.and_then(|object| self.pool.get(&object.card))
			.map_or_else(|| "a card".to_string(), |def| format!("[[{}]]", def.name))
	}

	/// The line asked now: the pick that waits for Confirm answers it.
	fn asked_line(&self, label: String) -> PlayLine {
		let held = match self.batch.as_ref().and_then(|batch| batch.held.as_ref()) {
			Some(Choice::Target { unit }) => Some(*unit),
			_ => None,
		};
		PlayLine {
			label,
			chosen: held.map(|id| self.linked_name(id)),
			now: true,
			mark: held.and(self.marks().len().checked_sub(1)),
		}
	}

	/// The lines of an ability being chosen for (used, or triggered): one for each target, then
	/// one for each card killed, exhausted, discarded, recycled or banished to pay. An ability
	/// without a target has what it does as the heading. Empty for one target and no such cost.
	fn activation_lines(&self) -> (String, Vec<PlayLine>) {
		if !matches!(self.decision(), Some(Decision::ChooseTarget { .. })) {
			return Default::default();
		}
		let Some(open) = arbiter_x_kernel_rift::open_activation(&self.pool, self.game.state())
		else {
			return Default::default();
		};
		let slots = open.effect.slots();
		let paying = open.cost.as_ref().is_some_and(|cost| cost.asked);
		let marks = self.marks();
		let filled = |label: String, id: arbiter_x_kernel::ObjectId| PlayLine {
			label,
			chosen: Some(self.linked_name(id)),
			now: false,
			// The first target came with the ability itself: it is no pick to take back.
			mark: marks
				.iter()
				.position(|mark| *mark == Choice::Target { unit: id }),
		};
		let empty = |label: String, chosen: Option<String>| PlayLine {
			label,
			chosen,
			now: false,
			mark: None,
		};
		let about = self.aimed_about(&open.targets);
		let (mut heading, labels) = labels_about(&open.effect, &about);
		if labels.is_empty() {
			heading = capital(&effect_text_about(&open.effect, &about));
		}
		heading += &self.might_count(&slots, &open.targets);
		heading += &self.bonus_text(&open.effect);
		let mut lines: Vec<PlayLine> = labels
			.into_iter()
			.enumerate()
			// One more of an "up to N" group has no line until it is asked or filled.
			.filter(|(at, _)| {
				!one_more(&slots, *at)
					|| matches!(open.targets.get(*at), Some(Some(_)))
					|| (*at == open.targets.len() && !paying)
			})
			.map(|(at, label)| match open.targets.get(at) {
				Some(Some(id)) => filled(label, *id),
				Some(None) => empty(label, Some("none".to_string())),
				None if at == open.targets.len() && !paying => self.asked_line(label),
				None => empty(label, None),
			})
			.collect();
		if let Some(cost) = &open.cost {
			lines.extend((0..cost.needed as usize).map(|at| {
				let label = cost_label(cost, at);
				match cost.cards.get(at) {
					Some(id) => filled(label, *id),
					None if at == cost.cards.len() && cost.asked => self.asked_line(label),
					None => empty(label, None),
				}
			}));
		} else if lines.len() < 2 {
			return Default::default();
		}
		(heading, lines)
	}

	/// What the human is asked now, in words.
	pub fn prompt(&self) -> String {
		personal(&self.prompt_text())
	}

	pub(super) fn prompt_text(&self) -> String {
		if let Some(replay) = &self.replay {
			return format!(
				"Watching a finished game: {} against {}. Space plays or pauses, the arrows jump \
				 a turn, drag the timeline to travel.{}",
				self.deck_names[0],
				self.deck_names[1],
				if replay.at == replay.journal.len() {
					" This is its end."
				} else {
					""
				}
			);
		}
		let narrator = self.narrator();
		match self.game.pending() {
			Pending::GameOver {
				winner: Some(winner),
			} if *winner == me() => "You win! N for a new game.".into(),
			Pending::GameOver {
				winner: Some(winner),
			} => format!("{winner} wins. N for a new game."),
			Pending::GameOver { winner: None } => "Game over. N for a new game.".into(),
			Pending::Awaiting { player, .. } if *player != me() => {
				format!("{} is thinking…", self.opponent_name)
			}
			Pending::Awaiting { .. } if self.stand_in.is_some() => "Your bot is thinking…".into(),
			Pending::Awaiting { decision, .. } => match decision {
				Decision::Mulligan { max } => {
					let first = match self.first_player {
						Some(player) if player == me() => "You go first. ".to_string(),
						Some(_) => format!("{} goes first. ", opponent()),
						None => String::new(),
					};
					format!("{first}Mulligan: click up to {max} cards to set aside, then confirm.")
				}
				Decision::MainAction => {
					"Your turn: drag a card onto the board to play it, drag ready units where they \
					 go and Confirm, or end the turn."
						.into()
				}
				Decision::Priority => {
					let view = self.view();
					match view.chain.last() {
						Some(top) => format!(
							"React to {} or pass",
							self.pool
								.get(&top.card)
								.map_or("it", |card| card.name.as_str())
						),
						None => "React or pass".into(),
					}
				}
				Decision::Focus { battlefield } => format!(
					"Your Focus · {}: play an Action or pass",
					narrator.battlefield(*battlefield)
				),
				Decision::SelectMovers { to, selected } => format!(
					"Move → {} · {} chosen",
					narrator.location(*to),
					selected.len()
				),
				Decision::ChooseFight { .. } => "Which fight first?".into(),
				Decision::AssignDamage { remaining, .. } => {
					format!("Assign {remaining} damage")
				}
				// The one picked goes on the chain first: it resolves after the others.
				Decision::OrderTriggers { .. } if self.trigger_placed() => {
					"Which ability goes on the chain next? It resolves before those already there."
						.into()
				}
				Decision::OrderTriggers { .. } => {
					"Which ability goes on the chain first? It resolves last.".into()
				}
				Decision::Play {
					card,
					step,
					to,
					targets,
				} => match self.target_text(decision) {
					Some(what) => format!("{}: {what}", narrator.card(*card)),
					None => narrator.play_question(*card, *step, *to, targets),
				},
				Decision::PayPower { energy, power } => match (*energy, power.len()) {
					(energy, 0) => format!("Pay {energy} Energy"),
					(0, power) => format!("Pay {power} Power"),
					(energy, power) => format!("Pay {energy} Energy and {power} Power"),
				},
				Decision::Discard { count } => {
					let text = narrator.discard_question(*count);
					match self.asker() {
						Some(asker) => format!("{}: {text}", narrator.card(asker)),
						None => capital(&text),
					}
				}
				Decision::Predict { card } if self.puts_back() => format!(
					"{}: put it on the top or the bottom of your Main Deck",
					narrator.card(*card)
				),
				Decision::Predict { card } => {
					let count = self
						.predict_count()
						.map_or_else(String::new, |count| format!(", {count}"));
					let asker = self.asker().map_or_else(String::new, |asker| {
						format!(", for {}", narrator.card(asker))
					});
					let whose = match self.game.state().object(*card).owner {
						owner if owner == me() => "your",
						_ => "their",
					};
					format!(
						"{}: top of {whose} Main Deck{count}{asker}. Keep it on top, or recycle it?",
						narrator.card(*card)
					)
				}
				Decision::ChooseTarget { source, .. } => format!(
					"{}: {}",
					narrator.card(*source),
					self.target_text(decision)
						.unwrap_or_else(|| "choose a target".to_string())
				),
				Decision::ChooseDestination { source, unit } => {
					let token = matches!(
						arbiter_x_kernel_rift::open_place(&self.pool, self.game.state()),
						Some(arbiter_x_kernel_rift::OpenPlace::Token { .. })
					);
					format!(
						"{}: {}{}{}",
						narrator.card(*source),
						narrator.place_question().unwrap_or_else(|| {
							format!("Choose where {} moves", narrator.card(*unit))
						}),
						self.token_count()
							.map_or_else(String::new, |count| format!(", {count}")),
						if token { ": choose where" } else { "" }
					)
				}
				Decision::ChoosePlayer { source, effect } => format!(
					"{}: {}",
					narrator.card(*source),
					narrator.player_question(effect)
				),
				Decision::UseAbility { source, effect } => format!(
					"{}: {}",
					narrator.card(*source),
					narrator.use_question(*source, effect)
				),
				Decision::ChooseMode { source, .. } => {
					format!("{}: {}", narrator.card(*source), narrator.pick_question())
				}
				Decision::OrderReplacements { unit, .. } => {
					format!("{} would die: which applies first?", narrator.card(*unit))
				}
				Decision::UseReplacement {
					unit,
					source,
					victims,
					..
				} => format!(
					"{}: {}",
					narrator.card(*source),
					narrator.save_question(*unit, *source, !victims.is_empty())
				),
				Decision::PayUnless { spell, energy, .. } => format!(
					"Pay {energy} Energy or {} is countered",
					narrator.card(*spell)
				),
				Decision::Dig { .. } => {
					let text = match &self.game.state().prompt {
						Some(arbiter_x_kernel_rift::state::Prompt::Dig(digging)) => {
							narrator.dig_question(digging)
						}
						_ => "Take one".into(),
					};
					match self.asker() {
						Some(asker) => format!("{}: {text}", narrator.card(asker)),
						None => text,
					}
				}
			},
		}
	}
}

/// What a target is being chosen for (`Session::aiming`).
struct Aiming {
	effect: arbiter_x_kernel_rift::cards::Effect,
	targets: Vec<Option<arbiter_x_kernel::ObjectId>>,
	repeat: bool,
}

/// Whether target `at` is one more of an "up to N", asked only once the one before is picked.
fn one_more(slots: &[arbiter_x_kernel_rift::cards::TargetSlot], at: usize) -> bool {
	slots[at].group || (slots[at].optional && at > 0 && slots[at - 1].kind == slots[at].kind)
}

/// `text` with its first letter a capital.
fn capital(text: &str) -> String {
	let mut letters = text.chars();
	match letters.next() {
		Some(first) => first.to_uppercase().chain(letters).collect(),
		None => String::new(),
	}
}

/// `labels_about` of an effect alone.
#[cfg(any(test, feature = "testing"))]
pub fn target_labels(effect: &arbiter_x_kernel_rift::cards::Effect) -> (String, Vec<String>) {
	labels_about(effect, &About::default())
}

/// A line's label for each target `effect` chooses, in order, and the heading over them: the
/// instruction of each target when they differ; when several targets answer one instruction,
/// what each is ("A friendly unit", "An enemy unit"), numbered when that reads alike too,
/// under the instruction as the heading when it is the same for all.
fn labels_about(
	effect: &arbiter_x_kernel_rift::cards::Effect,
	about: &About,
) -> (String, Vec<String>) {
	use arbiter_x_kernel_rift::narrate::slot_text;
	let slots = effect.slots();
	let said: Vec<String> = (0..slots.len())
		.map(|at| capital(&instruction_text(effect, at, about)))
		.collect();
	let shared = |at: usize| {
		said[at].is_empty() || said.iter().filter(|other| **other == said[at]).count() > 1
	};
	let one = slots.len() > 1 && !said[0].is_empty() && said.iter().all(|text| *text == said[0]);
	let kinds: Vec<String> = slots.iter().map(|slot| capital(&slot_text(slot))).collect();
	let labels = (0..slots.len())
		.map(|at| {
			if !shared(at) {
				return said[at].clone();
			}
			// The targets of this instruction that read alike are numbered.
			let alike: Vec<usize> = (0..slots.len())
				.filter(|other| said[*other] == said[at] && kinds[*other] == kinds[at])
				.collect();
			let number = alike.iter().position(|other| *other == at).unwrap_or(0) + 1;
			let what = match (kinds[at].is_empty(), alike.len() > 1) {
				(true, _) => format!("Target {}", at + 1),
				(false, true) => format!("{} ({number})", kinds[at]),
				(false, false) => kinds[at].clone(),
			};
			if one || said[at].is_empty() {
				what
			} else {
				format!("{} · {what}", said[at])
			}
		})
		.collect();
	let heading = if one {
		shared_text(effect, &said[0], about)
	} else {
		String::new()
	};
	(heading, labels)
}

/// The instruction every target answers: the whole effect when the same one is written once for
/// each ("kill 3 other friendly units, then score 1 point"), else `said`.
fn shared_text(effect: &arbiter_x_kernel_rift::cards::Effect, said: &str, about: &About) -> String {
	use arbiter_x_kernel_rift::cards::Effect;
	match effect {
		Effect::Then { steps }
			if steps.iter().filter(|step| !step.slots().is_empty()).count() > 1 =>
		{
			capital(&effect_text_about(effect, about))
		}
		_ => said.to_string(),
	}
}

/// The line of card `at` of an ability's cost: "[Cost] Recycle 3 from your trash · 2/3".
fn cost_label(cost: &arbiter_x_kernel_rift::CostCards, at: usize) -> String {
	match cost.needed {
		1 => format!("[Cost] {}", cost.text),
		needed => format!("[Cost] {} · {}/{needed}", cost.text, at + 1),
	}
}

/// What target `slot` of `effect` is chosen for: its own instruction in a sequence, and those
/// after it about the same target ("banish a friendly unit, then its owner plays it"), not
/// the ones that do something else; the whole effect when it is no sequence. What it says of
/// the targets before it is told by what they are ("the killed unit").
fn instruction_text(
	effect: &arbiter_x_kernel_rift::cards::Effect,
	slot: usize,
	about: &About,
) -> String {
	use arbiter_x_kernel_rift::cards::Effect;
	let after = |before: &[Effect]| About {
		before: before.to_vec(),
		..about.clone()
	};
	match effect {
		Effect::Then { steps } => {
			let mut first = 0;
			for (at, step) in steps.iter().enumerate() {
				let count = step.slots().len();
				if slot >= first + count {
					first += count;
					continue;
				}
				let mut same = vec![step.clone()];
				same.extend(
					steps[at + 1..]
						.iter()
						.take_while(|step| step.slots().is_empty())
						.filter(|step| speaks_of_it(step))
						.cloned(),
				);
				// The same instruction for several targets is not "another" of them.
				let before: Vec<Effect> = steps[..at]
					.iter()
					.filter(|before| *before != step)
					.cloned()
					.collect();
				let about = after(&before);
				if same.len() == 1 || slot + 1 < first + count {
					return instruction_text(step, slot - first, &about);
				}
				return effect_text_about(&Effect::Then { steps: same }, &about);
			}
			effect_text_about(effect, about)
		}
		// "Discard 1 to kill a unit": two instructions, when each has a target of its own.
		Effect::IfYouDo {
			action,
			effect: then,
			..
		} if !action.slots().is_empty() && !then.slots().is_empty() => {
			let first = action.slots().len();
			if slot < first {
				instruction_text(action, slot, about)
			} else {
				instruction_text(then, slot - first, &after(&[(**action).clone()]))
			}
		}
		Effect::Pay { effect, .. } | Effect::May { effect } if effect.slots().len() > 1 => {
			instruction_text(effect, slot, about)
		}
		// The battlefield is asked on its own.
		Effect::AtBattlefield { .. } => {
			let text = effect_text_about(effect, about);
			match text.split_once(": ") {
				Some((place, rest)) if place.ends_with("choose a battlefield") => {
					rest.replacen(" there", " at the battlefield", 1)
				}
				_ => text,
			}
		}
		effect => effect_text_about(effect, about),
	}
}

/// Whether an instruction is about the target chosen before it ("it", "its controller", what
/// happens when it dies, the other units there).
fn speaks_of_it(step: &arbiter_x_kernel_rift::cards::Effect) -> bool {
	use arbiter_x_kernel_rift::cards::{Effect, TargetKind};
	fn names_it(value: &serde_json::Value) -> bool {
		use serde_json::Value;
		match value {
			Value::String(text) => text == "it" || text.starts_with("it_"),
			Value::Array(values) => values.iter().any(names_it),
			Value::Object(fields) => fields.values().any(names_it),
			_ => false,
		}
	}
	step.parts().iter().any(|part| {
		matches!(
			part,
			Effect::ItsController { .. } | Effect::BuffsGiveMore { .. }
		) || matches!(part, Effect::Each { group, .. } if group.other)
			|| part.target_kind() == Some(TargetKind::IT)
	}) || serde_json::to_value(step).is_ok_and(|value| names_it(&value))
}
