//! What an answer would do, shown on the table before it is given: the damage on each unit,
//! a mark on the ones that would die or leave, the Might after a buff. The answer is tried on
//! two games the player cannot tell from this one (`Engine::imagine`: the hidden cards dealt
//! again, another seed for what is random), each let run until the item it put on the chain
//! has resolved. Only what both games agree on is shown, and only of the cards on the board:
//! nothing a hidden card or a random draw decides can show.

use arbiter_x_kernel::{Pending, Ruleset};
use arbiter_x_kernel_rift::Zone;
use arbiter_x_kernel_rift::view::{CardView, GameView};

use super::*;
use crate::text::Look;
use crate::theme;

/// What an answer would do to one card on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
	/// Damage it takes.
	pub damage: u32,
	/// Its Might, changed (after the answer).
	pub might: Option<(u32, u32)>,
	/// It leaves the board, and where to.
	pub leaves: Option<Leaves>,
	pub stunned: bool,
	/// Exhausted (true) or readied (false).
	pub turned: Option<bool>,
}

/// Where a card that leaves the board goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaves {
	Dies,
	Hand,
	Deck,
	Banished,
	/// Gone, and the two games do not say where the same way a player may read.
	Away,
}

/// The outcomes of one list of answers, kept while the game does not change.
#[derive(Debug, Default)]
pub struct Foreseen {
	revision: u64,
	choices: Vec<Choice>,
	outcomes: Vec<(ObjectId, Outcome)>,
}

/// The passes a foreseen answer is given to resolve (each player's, a trigger's item too).
const PASSES: usize = 6;
/// The seeds of the two games an answer is tried on.
const SEEDS: [u64; 2] = [0x5eed, 0xa11ce];

/// The cards on the board as the player sees them, by id.
fn on_board(view: &GameView) -> Vec<&CardView> {
	let bases = view.players.values().flat_map(|player| &player.base.cards);
	let fields = view
		.battlefields
		.iter()
		.flat_map(|field| &field.units.cards);
	bases.chain(fields).collect()
}

/// What `choices`, given in order, would do to the cards on the board in one imagined game.
/// `None` when they cannot be given, put nothing on the chain, or something else than a pass
/// is asked before their item has resolved.
fn tried(
	session: &Session,
	choices: &[Choice],
	mut sim: arbiter_x_kernel::Sim<arbiter_x_kernel_rift::Riftbound>,
) -> Option<Vec<(ObjectId, Outcome)>> {
	let made = sim.state().objects.len();
	for choice in choices {
		if !sim.legal().contains(choice) {
			return None;
		}
		sim.apply(choice.clone());
	}
	// What they put on the chain, and what it triggers, resolves: back to the chain as it was.
	let waiting = session.game.state().chain.len();
	if sim.state().chain.len() <= waiting {
		return None;
	}
	for _ in 0..PASSES {
		if sim.state().chain.len() <= waiting {
			break;
		}
		match sim.pending() {
			Pending::Awaiting {
				decision: Decision::Priority,
				..
			} => sim.apply(Choice::Pass),
			_ => return None,
		}
	}
	if sim.state().chain.len() > waiting {
		return None;
	}
	let before = session.view();
	let after = sim
		.rules()
		.view(sim.state(), sim.pending(), session.viewer());
	let after_cards = on_board(&after);
	let mut outcomes = Vec::new();
	for card in on_board(&before) {
		let outcome = match after_cards.iter().find(|now| now.id == card.id) {
			Some(now) => Outcome {
				damage: now.damage.saturating_sub(card.damage),
				might: card.might.zip(now.might).filter(|(was, is)| was != is),
				leaves: None,
				stunned: now.stunned && !card.stunned,
				turned: (now.exhausted != card.exhausted).then_some(now.exhausted),
			},
			None => Outcome {
				leaves: Some(
					sim.state().objects[made.min(sim.state().objects.len())..]
						.iter()
						.rev()
						.find(|object| object.card == card.card)
						.map_or(Leaves::Away, |object| match object.zone {
							Zone::Trash(_) => Leaves::Dies,
							Zone::Hand(_) => Leaves::Hand,
							Zone::MainDeck(_) => Leaves::Deck,
							Zone::Banishment(_) => Leaves::Banished,
							_ => Leaves::Away,
						}),
				),
				..Outcome::default()
			},
		};
		if outcome != Outcome::default() {
			outcomes.push((card.id, outcome));
		}
	}
	Some(outcomes)
}

/// What `choices` would do, where two imagined games agree.
pub(crate) fn foresee(session: &Session, choices: &[Choice]) -> Vec<(ObjectId, Outcome)> {
	let imagined = |seed| {
		let sim = session.game.imagine(me(), seed)?;
		tried(session, choices, sim)
	};
	let (Some(first), Some(second)) = (imagined(SEEDS[0]), imagined(SEEDS[1])) else {
		return Vec::new();
	};
	first
		.into_iter()
		.filter(|outcome| second.contains(outcome))
		.collect()
}

/// What `choices` do in the game itself, every hidden card where it is: what a test holds a
/// preview against.
#[cfg(test)]
pub(crate) fn happens(session: &Session, choices: &[Choice]) -> Option<Vec<(ObjectId, Outcome)>> {
	tried(session, choices, session.game.sim())
}

impl App {
	/// The answers under the pointer that the table would send as they are: the one drop of a
	/// held card, or the one answer of the question's candidate.
	fn aimed_choices(&self, board: &Board) -> Option<Vec<Choice>> {
		if let Some(drag) = self.drag.as_ref().filter(|drag| drag.active) {
			let drop = drag.over()?;
			return match drop.what.items.as_slice() {
				[only] if drop.what.plan.is_none() => Some(only.choices.clone()),
				_ => None,
			};
		}
		if self.popup.is_some() || self.touch {
			return None;
		}
		let element = board.element(self.hover?)?;
		if !matches!(element.key, Key::Object(_) | Key::Place(_) | Key::Hero(_)) {
			return None;
		}
		match &element.action {
			Action::Choices(choices) => match choices.as_slice() {
				[only] => Some(vec![board.legal[*only].clone()]),
				_ => None,
			},
			_ => None,
		}
	}

	/// What the answer under the pointer would do to the cards on the board.
	pub(crate) fn foreseen(&self, session: &Session, board: &Board) -> Vec<(ObjectId, Outcome)> {
		let Some(choices) = self.aimed_choices(board) else {
			return Vec::new();
		};
		// Only answers that aim: a card played, a target, an ability used.
		if !choices.iter().any(|choice| {
			matches!(
				choice,
				Choice::Target { .. } | Choice::Play { .. } | Choice::Activate { .. }
			)
		}) {
			return Vec::new();
		}
		let mut kept = self.foreseen.borrow_mut();
		if kept.revision != session.revision || kept.choices != choices {
			*kept = Foreseen {
				revision: session.revision,
				outcomes: foresee(session, &choices),
				choices,
			};
		}
		kept.outcomes.clone()
	}

	/// The outcomes of the answer under the pointer, on their cards.
	pub(super) fn draw_foreseen(&self, canvas: &Canvas, session: &Session, board: &Board) {
		for (id, outcome) in self.foreseen(session, board) {
			let Some(element) = board.element(Key::Object(id)) else {
				continue;
			};
			let rect = self.drawn_rect(element);
			if !rect.is_empty() {
				draw_outcome(&self.painter, canvas, rect, &outcome);
			}
		}
	}
}

/// An outcome's words, short: what leaves first, then the damage, the Might and the states.
pub(crate) fn outcome_words(outcome: &Outcome) -> Vec<(String, Tone)> {
	let mut words = Vec::new();
	match outcome.leaves {
		Some(Leaves::Dies) => words.push(("Dies".to_string(), Tone::Bad)),
		Some(Leaves::Hand) => words.push(("→ Hand".to_string(), Tone::Plain)),
		Some(Leaves::Deck) => words.push(("→ Deck".to_string(), Tone::Plain)),
		Some(Leaves::Banished) => words.push(("Banished".to_string(), Tone::Bad)),
		Some(Leaves::Away) => words.push(("Leaves".to_string(), Tone::Plain)),
		None => {}
	}
	if outcome.damage > 0 {
		words.push((format!("−{}", outcome.damage), Tone::Bad));
	}
	if let Some((was, is)) = outcome.might {
		words.push((
			format!("{was} → {is}"),
			if is > was { Tone::Good } else { Tone::Bad },
		));
	}
	if outcome.stunned {
		words.push(("Stunned".to_string(), Tone::Plain));
	}
	match outcome.turned {
		Some(true) => words.push(("Exhausted".to_string(), Tone::Plain)),
		Some(false) => words.push(("Ready".to_string(), Tone::Good)),
		None => {}
	}
	words
}

/// How an outcome's word reads: against the card, for it, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
	Bad,
	Good,
	Plain,
}

/// One card's outcome over its face: a red wash and a cross when it dies, and its words as
/// chips in a column hung from its bottom edge.
fn draw_outcome(painter: &Painter, canvas: &Canvas, rect: Rect, outcome: &Outcome) {
	let radius = crate::cardkit::sizes::RADIUS_CARD_SMALL;
	if outcome.leaves.is_some() {
		let dies = matches!(outcome.leaves, Some(Leaves::Dies | Leaves::Banished));
		canvas.draw_rrect(
			paint::rounded(rect, radius),
			&paint::fill(paint::with_alpha(
				if dies {
					theme::damage()
				} else {
					theme::scrim()
				},
				if dies { 0.42 } else { 0.5 },
			)),
		);
		if dies {
			let reach = rect.width().min(rect.height()) * 0.24;
			let center = rect.center();
			let mut line = paint::stroke(theme::ink(), 3.5);
			line.set_stroke_cap(skia_safe::PaintCap::Round);
			for side in [-1.0, 1.0] {
				canvas.draw_line(
					(center.x - reach, center.y - reach * side),
					(center.x + reach, center.y + reach * side),
					&line,
				);
			}
		}
	}
	let words = outcome_words(outcome);
	let s = (rect.width().min(rect.height()) / crate::cardkit::sizes::CARD_SMALL_W).clamp(0.9, 1.5);
	let size = 12.0 * s;
	let height = size * 1.7;
	let gap = 3.0 * s;
	// Hung from the card's bottom edge: its middle is where a held card's aim lands.
	let mut y = rect.bottom - height * 0.5;
	for (word, tone) in words {
		let width = painter.width(&word, size, crate::text::Face::Bold) + size * 1.2;
		let chip = Rect::from_xywh(rect.center_x() - width / 2.0, y, width, height);
		let (fill, ink) = match tone {
			Tone::Bad => (theme::damage(), theme::on_damage()),
			Tone::Good => (theme::good(), theme::ink_on_ivory()),
			Tone::Plain => (theme::ink(), theme::ink_on_ivory()),
		};
		ui::shadow(canvas, paint::rounded(chip, height / 2.0), 6.0, 2.0, 0.5);
		canvas.draw_rrect(paint::rounded(chip, height / 2.0), &paint::fill(fill));
		painter.draw(canvas, &word, chip, Look::new(size, ink).bold().center());
		y += height + gap;
	}
}
