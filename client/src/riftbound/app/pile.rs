//! A player's trash and banished cards, opened from their plate (a click or tap on it when it
//! answers nothing else). The cards are sized so the whole pile fits; a card opens in the card
//! sheet, anywhere else closes the panel.

use arbiter_x_kernel::PlayerId;
use arbiter_x_kernel_rift::view::CardView;
use skia_safe::{Canvas, Rect};

use super::App;
use crate::riftbound::board::CARD_RATIO;
use crate::riftbound::paint::{self, CardSize};
use crate::riftbound::session::me;
use crate::ui;

/// Where each part of the open pile is drawn.
pub(crate) struct PileLayout {
	/// The panel, its title and the sections' titles (the card layer's).
	opened: crate::cardkit::shown::Opened,
	/// The close button, at the panel's top right.
	pub close: Rect,
	title: String,
	pub cards: Vec<(Rect, CardView)>,
}

impl App {
	/// The open pile's layout, if one is open and the game is on.
	pub(crate) fn pile_layout(&self) -> Option<PileLayout> {
		let player = self.pile?;
		let board = self.board.as_ref()?;
		let state = board.view.players.get(&player.to_string())?;
		let compact = board.layout.compact;
		let width = if compact {
			self.width - 20.0
		} else {
			760.0f32.min(self.width - 40.0)
		};
		let (top, bottom) = if compact {
			(self.safe.0 + 40.0, self.height - self.safe.1 - 40.0)
		} else {
			(90.0, self.height - 90.0)
		};
		let panel = Rect::from_xywh(self.width / 2.0 - width / 2.0, top, width, bottom - top);
		let whose = if player == me() { "Your" } else { "Their" };
		let piles = [
			("Trash", &state.trash.cards),
			("Banished", &state.banishment.cards),
		];
		let counts = piles.map(|(name, cards)| (name, cards.len()));
		let opened = crate::cardkit::shown::opened(panel, &counts, CARD_RATIO);
		let mut cards = Vec::new();
		for ((_, _, places), (_, pile)) in opened.sections.iter().zip(piles) {
			// The newest card first (the top of the pile).
			cards.extend(places.iter().copied().zip(pile.iter().rev().cloned()));
		}
		Some(PileLayout {
			close: opened.close,
			opened,
			title: format!("{whose} trash and banished cards"),
			cards,
		})
	}

	pub(super) fn draw_pile(&self, canvas: &Canvas) {
		let (Some(layout), Some(session)) = (self.pile_layout(), self.session.as_ref()) else {
			return;
		};
		let painter = &self.painter;
		// The table dims behind the panel, and nothing drawn under it is lit or clicked.
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		kit.spot(self.frame, super::pause::Panel::Away);
		layout.opened.draw(painter, canvas, &layout.title);
		kit.close(layout.close, super::pause::Panel::PileClose);
		for (index, (rect, view)) in layout.cards.iter().enumerate() {
			kit.spot(*rect, super::pause::Panel::PileCard(index));
			match session.pool.get(&view.card) {
				Some(card) => {
					ui::shadow(canvas, paint::rounded(*rect, 6.0), 6.0, 3.0, 0.4);
					paint::card_face(painter, canvas, *rect, card, Some(view), CardSize::Small);
				}
				None => paint::card_back(canvas, *rect),
			}
		}
	}

	/// A card of the open pile opens in the sheet (a click anywhere else closes the pile:
	/// `Panel::Away`).
	pub(super) fn pile_card_press(&mut self, index: usize) {
		let found = self
			.pile_layout()
			.and_then(|layout| layout.cards.into_iter().nth(index));
		if let Some((_, view)) = found {
			self.inspect = Some(crate::riftbound::inspect::Inspect {
				card: view.card.clone(),
				live: Some(view),
			});
			self.sheet.reset();
		}
	}

	/// Opens `player`'s trash and banished cards.
	pub(super) fn open_pile(&mut self, player: PlayerId) {
		self.pile = Some(player);
		self.popup = None;
	}
}
