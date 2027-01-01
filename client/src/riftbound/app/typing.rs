//! Text typed into a field: the nickname, a join code, the chat, a search.

use super::*;
use arbiter_x_kit::edit::EditKey;

impl App {
	/// A text field of a front screen has the keyboard.
	pub fn wants_text(&self) -> bool {
		(matches!(self.screen, Screen::Front) && self.front.wants_text())
			|| self.table_field().is_some()
	}

	/// Where the field being typed in is drawn (design units), for keeping it above a screen
	/// keyboard.
	pub fn text_focus_rect(&self) -> Option<Rect> {
		if self.chat_typing() {
			return self.chat_rects().map(|rects| rects.field);
		}
		if self.search_typing() {
			return self.board.as_ref()?.ask?.search;
		}
		if !matches!(self.screen, Screen::Front) {
			return None;
		}
		let field = self.front.focus()?;
		self.front
			.input
			.rect_of(&front::Hit::Field(field))
			.map(|rect| rect.with_offset((0.0, self.front.pad.0)))
	}

	pub fn text(&mut self, text: &str) {
		if self.chat_typing() {
			self.table_focus();
			self.panels
				.typed_within(&mut self.chat_draft, text, chat::LINE);
		} else if self.search_typing() {
			self.table_focus();
			if let Some(search) = &mut self.ask_search {
				self.panels
					.typed_within(&mut search.text, text, search::NAME);
			}
			self.searched();
		} else if self.wants_text() {
			self.front.text(text);
			self.keep_nickname();
		}
	}

	/// A key that moves in the focused field or edits it.
	pub fn edit_key(&mut self, key: EditKey, shift: bool) {
		if self.chat_typing() {
			self.table_focus();
			self.panels.edit_key(&mut self.chat_draft, key, shift);
		} else if self.search_typing() {
			self.table_focus();
			if let Some(search) = &mut self.ask_search {
				self.panels.edit_key(&mut search.text, key, shift);
			}
			self.searched();
		} else if self.wants_text() {
			self.front.edit_key(key, shift);
			self.keep_nickname();
		}
	}

	/// Tab: the keyboard goes to the next field of a menu's screen.
	pub fn tab(&mut self, back: bool) {
		// A field of the table keeps the keyboard while it is typed in.
		if self.table_field().is_some() {
			return;
		}
		if self.panel_shown() {
			self.panel_key(arbiter_x_kit::input::Key::Tab { back });
			return;
		}
		if matches!(self.screen, Screen::Front) && self.inspect.is_none() {
			self.front.tab(back);
		}
	}

	/// What the pointer looks like where it is: on the table an arrow, but over a
	/// field.
	pub fn cursor(&self) -> arbiter_x_kit::hits::Cursor {
		use arbiter_x_kit::hits::Cursor;
		if self.inspect.is_some() {
			Cursor::Arrow
		} else if matches!(self.screen, Screen::Front) {
			self.front.cursor()
		} else if self.table_field().is_some() && self.panels.cursor() == Cursor::Text {
			Cursor::Text
		} else {
			Cursor::Arrow
		}
	}

	/// Up or Down in a text of several lines.
	pub fn edit_step(&mut self, down: bool, shift: bool) {
		if self.table_field().is_none() && self.wants_text() {
			self.front.edit_step(down, shift);
		}
	}

	/// What is selected in the focused field goes to the clipboard; with `cut` it leaves
	/// the field.
	pub fn copy(&mut self, cut: bool) {
		let taken = if self.chat_typing() {
			self.table_focus();
			self.panels.copy(&mut self.chat_draft, cut)
		} else if self.search_typing() {
			self.table_focus();
			let taken = self
				.ask_search
				.as_mut()
				.and_then(|search| self.panels.copy(&mut search.text, cut));
			self.searched();
			taken
		} else if self.wants_text() {
			let taken = self.front.copy(cut);
			self.keep_nickname();
			taken
		} else {
			None
		};
		if let Some(taken) = taken
			&& let Err(error) = crate::platform::clipboard::set(&taken)
		{
			self.front.say(format!("Can't copy: {error}"));
		}
	}

	/// Enter in a field: sends the chat line, picks the only name a search left; a new line in a text of several.
	pub fn enter_text(&mut self) {
		if self.chat_typing() {
			self.send_chat();
		} else if self.search_typing() {
			self.search_enter();
		} else if self.wants_text()
			&& matches!(
				self.front.focus(),
				Some(
					front::Field::Code
						| front::Field::RoomName
						| front::Field::RoomPass
						| front::Field::RoomChat
				)
			) {
			let action = self.front.room_enter();
			self.front_action(action);
		} else if self.wants_text()
			&& matches!(
				self.front.focus(),
				Some(front::Field::DeckText | front::Field::Report)
			) {
			self.front.text("\n");
		}
	}

	/// Ctrl+V (Cmd+V) in a field: the clipboard's text goes in (the desktop and Android; a
	/// browser pastes through the page).
	pub fn paste_into_field(&mut self) {
		if !self.wants_text() {
			return;
		}
		if self.front.focus() == Some(front::Field::DeckText) {
			// The dialog takes it through its own wait (`Front::poll_import`).
			self.front.import_wanted.ask();
		} else if crate::platform::clipboard::request()
			&& let Some(text) = crate::platform::clipboard::take()
		{
			self.text(&text);
		}
	}

	/// The nickname field saves as it is typed.
	pub(super) fn keep_nickname(&mut self) {
		if self.front.focus() == Some(front::Field::Nickname) {
			self.save_settings();
		}
	}
}
