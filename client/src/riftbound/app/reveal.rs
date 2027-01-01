//! Cards just revealed (a revealed hand, `ogn-156-298`, a card shown): a popup over the table,
//! "Opponent reveals" or "You reveal" and the cards, each with what became of it ("recycled",
//! "to hand"), in rows where one would make them too small. A click on it, any press on the
//! table and any answer put it away, as its time does: it is then an icon in the action bar,
//! which brings it back, until the next turn. Each card is one of the small cards of the
//! screen: it zooms under the pointer and opens on a right click or a long press (decision
//! 11). The log keeps the names.

use std::time::Duration;

use skia_safe::{Canvas, Contains, Point};

use super::App;
use crate::cardkit::shown::{self, Peek};
use crate::riftbound::board::{BarIcon, CARD_RATIO, Key};
use crate::riftbound::paint::{self, CardSize};
use crate::riftbound::session::{me, opponent};
use crate::ui;

/// How long a reveal stays open by itself (it fades in its last half second).
pub const REVEAL_TIME: Duration = Duration::from_millis(4500);
/// Cards only looked at stay longer: they go back under the deck, unseen again.
pub const LOOK_TIME: Duration = Duration::from_millis(7000);

/// How long a reveal stays.
fn shown_for(reveal: &crate::riftbound::session::Reveal) -> Duration {
	if reveal.look { LOOK_TIME } else { REVEAL_TIME }
}

impl App {
	/// Whether the reveal there is now is open: what the player did with it, if it is the
	/// same one.
	fn peek(&self) -> Option<Peek> {
		let reveal = self.session.as_ref()?.reveal.as_ref()?;
		if self.reveal_asked() {
			return None;
		}
		let kept = self.reveal_peek.filter(|peek| peek.since == reveal.at);
		Some(kept.unwrap_or_else(|| Peek::new(reveal.at, shown_for(reveal))))
	}

	/// True while a reveal is to go away by itself.
	pub(super) fn revealing(&self) -> bool {
		self.peek().is_some_and(|peek| peek.passing())
	}

	/// There is a reveal, put away: its icon is in the action bar.
	pub(super) fn reveal_hidden(&self) -> bool {
		self.peek().is_some_and(|peek| !peek.open())
	}

	/// Puts the reveal away: the player acts, or has read it.
	pub(crate) fn reveal_away(&mut self) {
		if let Some(mut peek) = self.peek().filter(Peek::open) {
			peek.away();
			self.reveal_peek = Some(peek);
			self.rebuild();
		}
	}

	/// Opens it again.
	pub(super) fn reveal_back(&mut self) {
		if let Some(mut peek) = self.peek() {
			peek.back();
			self.reveal_peek = Some(peek);
			self.rebuild();
		}
	}

	/// The action bar's icon follows a reveal that went away by itself, or was forgotten.
	pub(crate) fn follow_reveal(&mut self) -> bool {
		let icon = Key::BarIcon(BarIcon::Reveal);
		let board = self.board.as_ref();
		let there = board.map(|board| board.element(icon).is_some());
		let changed = there.is_some_and(|there| there != self.reveal_hidden());
		if changed {
			self.rebuild();
		}
		changed
	}

	/// The question asks to choose among the cards revealed: it shows them already.
	fn reveal_asked(&self) -> bool {
		let Some(session) = self.session.as_ref().filter(|session| session.human_turn()) else {
			return false;
		};
		let (Some(reveal), Some(arbiter_x_kernel_rift::Decision::Dig { cards, .. })) =
			(&session.reveal, session.decision())
		else {
			return false;
		};
		let objects = &session.game.state().objects;
		reveal.cards.iter().all(|(card, _)| {
			cards
				.iter()
				.filter_map(|id| objects.get(id.0 as usize))
				.any(|object| object.card == *card)
		})
	}

	/// The strip as it shows now.
	pub(crate) fn reveal_strip(&self) -> Option<shown::Strip> {
		let reveal = self.session.as_ref()?.reveal.as_ref()?;
		shown::strip(
			Point::new(self.width / 2.0, self.height / 2.0),
			self.width,
			reveal.cards.len(),
			CARD_RATIO,
			&self.peek()?,
		)
	}

	/// Whether the strip covers `point`: a click there puts it away.
	pub(super) fn reveal_covers(&self, point: Point) -> bool {
		self.reveal_strip()
			.is_some_and(|strip| strip.panel.contains(point))
	}

	pub(super) fn draw_reveal(&self, canvas: &Canvas) {
		let Some(session) = self.session.as_ref() else {
			return;
		};
		let (Some(reveal), Some(strip)) = (session.reveal.as_ref(), self.reveal_strip()) else {
			return;
		};
		let painter = &self.painter;
		let taken = reveal
			.cards
			.iter()
			.any(|(_, caption)| caption.is_some_and(|caption| caption != "recycled"));
		let title = if reveal.look && !taken {
			"You look at: nothing to take".to_string()
		} else if reveal.look {
			"You look at".to_string()
		} else if reveal.by == me() {
			"You reveal".to_string()
		} else {
			format!("{} reveals", opponent())
		};
		strip.begin(painter, canvas, &title, self.hover_point);
		for ((card, caption), rect) in reveal.cards.iter().zip(&strip.cards) {
			let rect = *rect;
			match session.pool.get(card) {
				Some(def) => {
					ui::shadow(canvas, paint::rounded(rect, 6.0), 6.0, 3.0, 0.4);
					paint::card_face(painter, canvas, rect, def, None, CardSize::Small);
					self.shown_cards.borrow_mut().push((rect, card.clone()));
				}
				None => paint::card_back(canvas, rect),
			}
			// What became of it: the card that was taken stands out, in ivory (nothing can be
			// done here, so no gold: decision 7).
			if let Some(caption) = caption {
				// Looked at: only the card taken is ringed (the rest went back under the deck).
				if !(reveal.look && *caption == "recycled") {
					ui::pick_ring(canvas, paint::rounded(rect, 6.0));
				}
				shown::Strip::caption(painter, canvas, rect, caption);
			}
		}
		canvas.restore();
	}
}
