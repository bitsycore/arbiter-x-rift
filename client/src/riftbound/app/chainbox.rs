//! A phone's chain: a dialog under the opponent's bar listing what is on the chain (the top
//! first, as on a wide window's right rail). Its minimize button turns it into an icon in the
//! action bar; a new item on the chain opens it again. It shows nothing to answer: Pass and
//! the rest stay in the action bar, reactions are dragged.

use skia_safe::{Canvas, Point, Rect};

use super::App;
use super::pause::Panel;
use crate::riftbound::session::Session;
use crate::theme;
use crate::ui::{self, Style};

/// "→ Ada, Mira": what a chain item aims at, `places` with where each is ("Ada at your base").
pub(crate) fn chain_aims(
	session: &Session,
	item: &arbiter_x_kernel_rift::view::ChainItemView,
	places: bool,
) -> Option<String> {
	let targets = item.targets();
	if targets.is_empty() {
		return None;
	}
	let narrator = session.narrator();
	let names: Vec<String> = targets
		.into_iter()
		.map(|id| {
			if places {
				narrator.target(id)
			} else {
				narrator.card(id)
			}
		})
		.collect();
	Some(format!("→ {}", names.join(", ")))
}

/// The rows shown at most (the rest of a long chain is cut, the top items first).
const ROWS: usize = 4;

impl App {
	/// The dialog's panel, while it shows.
	pub(crate) fn chain_box(&self) -> Option<Rect> {
		let board = self.board.as_ref()?;
		let geometry = board.layout;
		let shown = geometry.compact
			&& !board.view.chain.is_empty()
			&& !self.chain_hidden
			&& !self.react_shown()
			&& board.ask.is_none()
			&& self.pile.is_none()
			&& !self.drag.as_ref().is_some_and(|drag| drag.active);
		if !shown {
			return None;
		}
		let rows = board.view.chain.len().min(ROWS) as f32;
		let height = 12.0 + 18.0 + rows * 46.0 + 10.0;
		let play = geometry.play;
		Some(Rect::from_xywh(
			play.left + 8.0,
			geometry.their_base.0 + 4.0,
			play.width() - 16.0,
			height,
		))
	}

	pub(super) fn draw_chain_box(&self, canvas: &Canvas, session: &Session) {
		let (Some(panel), Some(board)) = (self.chain_box(), self.board.as_ref()) else {
			return;
		};
		ui::panel(canvas, panel, true);
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, &self.painter, &self.panels, self.frame);
		kit.pointed(panel, Panel::ChainBox);
		self.draw_chain(canvas, session, board, panel);
		let hide = Rect::from_xywh(panel.right - 10.0 - 40.0, panel.top + 6.0, 40.0, 30.0);
		kit.button(hide, "", Style::Ghost, Panel::ChainHide);
		ui::minimize_icon(canvas, hide.center(), 18.0, theme::ink());
	}

	/// The chain row under the pointer, with where each of its targets is on the table.
	pub(crate) fn chain_row_aimed(
		&self,
		board: &crate::riftbound::board::Board,
	) -> Option<(Rect, Vec<Rect>)> {
		if self.touch || self.drag.is_some() || self.popup.is_some() {
			return None;
		}
		self.pointer_under()?;
		let Some(hit @ Panel::ChainRow(index)) = self.panels.hover().copied() else {
			return None;
		};
		let row = self.panels.rect_of(&hit)?;
		let targets = board
			.view
			.chain
			.get(index)?
			.targets()
			.into_iter()
			.filter_map(|id| board.element(crate::riftbound::board::Key::Object(id)))
			.map(|element| element.rect)
			.collect();
		Some((row, targets))
	}

	/// The chain row under the pointer aims at its targets again: an arrow from the row to
	/// each one on the table (a mouse only: a finger has no rest).
	pub(super) fn draw_chain_aims(&self, canvas: &Canvas, board: &crate::riftbound::board::Board) {
		let Some((row, targets)) = self.chain_row_aimed(board) else {
			return;
		};
		let from = Point::new(row.left + 15.0, row.center_y());
		for target in targets {
			crate::cardkit::fx::aim_held(canvas, from, target);
		}
	}

	/// Where the pointer is taken to be for the card opened from the chain row under it, so
	/// that the card stays off the row's targets (under them, else above; `front::zoom_live`
	/// places a card of `size` beside this point).
	pub(super) fn chain_zoom_at(
		&self,
		board: &crate::riftbound::board::Board,
		at: Point,
		size: (f32, f32),
		bounds: Rect,
	) -> Point {
		let Some((_, targets)) = self.chain_row_aimed(board) else {
			return at;
		};
		let h = size.1;
		let zoom = crate::riftbound::front::zoom_place(at, size, bounds);
		let beside: Vec<Rect> = targets
			.into_iter()
			.filter(|target| target.right > zoom.left && target.left < zoom.right)
			.collect();
		let (floor, ceiling) = (bounds.top + 8.0, bounds.bottom - h - 8.0);
		if !beside
			.iter()
			.any(|target| target.bottom > zoom.top && target.top < zoom.bottom)
		{
			return at;
		}
		let under = beside
			.iter()
			.fold(f32::MIN, |low, target| low.max(target.bottom))
			+ 16.0;
		let over = beside
			.iter()
			.fold(f32::MAX, |high, target| high.min(target.top))
			- 16.0
			- h;
		if under <= ceiling {
			Point::new(at.x, under + h / 2.0)
		} else if over >= floor {
			Point::new(at.x, over + h / 2.0)
		} else {
			at
		}
	}

	/// Whether `point` is on the dialog, as it was last drawn: a press there stays in it.
	pub(super) fn chain_box_at(&self, point: Point) -> bool {
		self.chain_box().is_some()
			&& matches!(
				self.panels.at(point),
				Some(Panel::ChainBox | Panel::ChainHide | Panel::ChainRow(_))
			)
	}

	/// A row of the dialog opens its card.
	pub(super) fn chain_row_press(&mut self, index: usize) {
		if let Some(board) = &self.board
			&& let Some(item) = board.view.chain.get(index)
		{
			self.inspect = Some(crate::riftbound::inspect::Inspect {
				card: item.card.clone(),
				live: None,
			});
			self.sheet.reset();
		}
	}
}
