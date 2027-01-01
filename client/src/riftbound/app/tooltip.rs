//! Tooltips of the table's buttons: what one does, shown once the pointer rests on it.

use skia_safe::{Canvas, Rect};

use super::App;
use crate::riftbound::board::{BarIcon, Board, Key};
use crate::ui;

/// What a button of the table does (`None`: not a button, or its label says it all).
fn tip_of(key: Key, app: &App) -> Option<&'static str> {
	Some(match key {
		Key::Undo => "Take back your last decision",
		Key::Redo => "Play again what Undo took back",
		Key::History => "Every decision of the game: go back to one",
		Key::Menu => "Pause: settings, save, leave the game",
		Key::Tips => "List everything you can do now",
		Key::Style => "How cards are drawn on the table",
		Key::AskToggle if app.ask_hidden => "Show the question again",
		Key::AskToggle => "Hide the question to see the table",
		Key::MoveGo => "Send the planned moves",
		Key::MoveClear => "Drop the planned moves",
		Key::BatchGo => "Send the cards picked",
		Key::BatchCancel => "Drop the cards picked",
		Key::Piles(_) => "Trash and banished cards",
		Key::BarIcon(BarIcon::Question) => "Show the question again",
		Key::BarIcon(BarIcon::Chain) => "Show the chain",
		Key::BarIcon(BarIcon::React) => "Show the reaction again",
		Key::BarIcon(BarIcon::Reveal) => "Show the cards revealed again",
		Key::BarIcon(BarIcon::Elsewhere) => "Cards you may play from outside your hand",
		_ => return None,
	})
}

impl App {
	/// The tooltip of the button the pointer rests on (a mouse only: a finger has no hover).
	pub(super) fn draw_tooltip(&self, canvas: &Canvas, board: &Board, bounds: Rect) {
		if self.touch || self.drag.is_some() || self.popup.is_some() {
			return;
		}
		let Some((key, since)) = self.hover_since else {
			return;
		};
		if self.hover != Some(key)
			|| self.tip_pressed == Some(key)
			|| since.elapsed() < ui::TIP_REST
		{
			return;
		}
		if let Some(text) = tip_of(key, self)
			&& let Some(element) = board.element(key)
		{
			ui::tip(&self.painter, canvas, element.rect, text, bounds);
		}
	}
}
