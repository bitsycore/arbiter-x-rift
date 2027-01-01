//! The chat of a game with another player: a speech-bubble icon at the table's top right opens
//! a small panel with the lines so far and a field (Enter or Send sends, Esc or the icon
//! closes). Lines that come while it is closed show as a count on the icon. Its drawing is
//! the card layer's (`arbiter_x_kit_card::chat`).

use super::pause::Panel;
use super::*;
use arbiter_x_kit_card::chat::{self, BUTTON, Hits, Parts, Talk};

/// What a click on the chat hits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChatHit {
	/// The icon, or the bubble beside it: opens or closes the panel.
	Open,
	Field,
	Send,
}

/// What the chat's field takes.
pub(super) const LINE: arbiter_x_kit::input::Rule =
	arbiter_x_kit::input::Rule::up_to(crate::riftbound::lan::CHAT_MAX);

impl App {
	fn chat_talk(&self) -> Option<Talk<'_>> {
		let session = self.session.as_ref()?;
		Some(Talk {
			chat: &session.chat,
			them: &session.opponent_name,
			line: &self.chat_draft,
			open: self.chat_open,
		})
	}

	/// The bubble with the other player's newest line, while it is fresh and the chat is
	/// closed.
	pub(crate) fn chat_bubble(&self) -> Option<Rect> {
		let button = self.chat_button()?;
		let bubble = chat::bubble(&self.painter, button, &self.chat_talk()?);
		bubble.map(|(rect, _, _)| rect)
	}

	/// The chat icon, in a game on the local network (not in a replay).
	pub fn chat_button(&self) -> Option<Rect> {
		let session = self.session.as_ref()?;
		if !matches!(self.screen, Screen::Game) || !session.on_lan || session.replay.is_some() {
			return None;
		}
		let play = self.layout().play;
		let corner = (play.right - BUTTON - 12.0, play.top + 12.0);
		Some(Rect::from_xywh(corner.0, corner.1, BUTTON, BUTTON))
	}

	pub fn chat_rects(&self) -> Option<Parts> {
		(self.chat_button()).map(|button| chat::parts(button, self.frame))
	}

	/// The chat has the keyboard: not under the pause menu or an undo panel, which take
	/// the keys (it stays usable over the game's end).
	pub(super) fn chat_typing(&self) -> bool {
		self.chat_open
			&& self.chat_button().is_some()
			&& !matches!(self.modal(), Some(Modal::Pause | Modal::Undo))
	}

	/// Opens or closes the chat (its lines are read once it opens).
	pub fn toggle_chat(&mut self) {
		self.chat_open = !self.chat_open && self.chat_button().is_some();
		if self.chat_open
			&& let Some(session) = &mut self.session
		{
			session.chat.read();
		}
		self.table_focus();
	}

	/// Sends the line typed.
	pub fn send_chat(&mut self) {
		let text = std::mem::take(&mut self.chat_draft);
		if let Some(session) = &mut self.session {
			session.say(&text);
		}
	}

	/// The icon, the bubble or the open panel is at `point`: a press there is the chat's.
	pub(super) fn chat_covers(&self, point: Point) -> bool {
		let panel = (self.chat_open.then(|| self.chat_rects()).flatten()).map(|at| at.panel);
		[self.chat_button(), self.chat_bubble(), panel]
			.into_iter()
			.flatten()
			.any(|rect| rect.contains(point))
	}

	/// A click on the icon or the bubble (opens or closes), or on Send.
	pub(super) fn chat_press(&mut self, hit: ChatHit) {
		match hit {
			ChatHit::Open => self.toggle_chat(),
			ChatHit::Send => self.send_chat(),
			ChatHit::Field => {}
		}
	}

	pub(super) fn draw_chat(&self, canvas: &Canvas) {
		let (Some(button), Some(talk)) = (self.chat_button(), self.chat_talk()) else {
			return;
		};
		// Over the game's end the chat is still the players'; a panel drawn after it covers it.
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, &self.painter, &self.panels, self.frame);
		let hits = Hits {
			open: Panel::Chat(ChatHit::Open),
			field: Panel::Chat(ChatHit::Field),
			send: Panel::Chat(ChatHit::Send),
		};
		chat::draw(&kit, (button, self.frame), &talk, hits);
	}
}
