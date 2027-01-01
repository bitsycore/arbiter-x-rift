//! The search of a question's long list of names ("Name a spell"): a field over the rows, which
//! keeps those that hold what is typed.

use super::pause::Panel;
use super::*;

/// More names than this are searched.
const MANY: usize = 8;

/// What the field takes.
pub(super) const NAME: arbiter_x_kit::input::Rule = arbiter_x_kit::input::Rule::up_to(40);

/// The search of the question asked now.
#[derive(Debug, Clone)]
pub struct AskSearch {
	/// The journal length when it was asked: another question starts empty.
	at: usize,
	pub text: String,
	/// The field has the keyboard: at once with a mouse, once tapped with a finger.
	typing: bool,
}

impl App {
	/// Opens or closes the search with its question.
	pub(super) fn sync_search(&mut self) {
		let at = self.session.as_ref().and_then(|session| {
			let names = session
				.legal()
				.iter()
				.filter(|choice| matches!(choice, Choice::NameTag { .. }))
				.count();
			(session.human_turn() && names > MANY).then(|| session.game.journal().len())
		});
		if self.ask_search.as_ref().map(|search| search.at) != at {
			let typing = !self.touch && !self.layout().compact;
			self.ask_search = at.map(|at| AskSearch {
				at,
				text: String::new(),
				typing,
			});
		}
	}

	/// The search has the keyboard.
	pub(super) fn search_typing(&self) -> bool {
		self.ask_search.as_ref().is_some_and(|search| search.typing)
			&& self.modal().is_none()
			&& matches!(self.screen, Screen::Game)
			&& self
				.board
				.as_ref()
				.is_some_and(|board| board.ask.is_some_and(|ask| ask.search.is_some()))
	}

	/// The keyboard comes to the search, or leaves it.
	pub(super) fn search_focus(&mut self, typing: bool) {
		if let Some(search) = &mut self.ask_search {
			search.typing = typing;
		}
		self.table_focus();
	}

	/// The text changed: the rows it keeps, from the first.
	pub(super) fn searched(&mut self) {
		self.list = arbiter_x_kit::scroll::Scroll::default();
		self.rebuild();
	}

	/// Enter: the pick held is sent, else the only row left is picked.
	pub(super) fn search_enter(&mut self) {
		let Some(session) = &mut self.session else {
			return;
		};
		if session
			.batch
			.as_ref()
			.is_some_and(|batch| batch.held.is_some())
		{
			session.confirm();
			self.refresh();
			return;
		}
		let rows: Vec<usize> = self
			.board
			.iter()
			.flat_map(|board| &board.elements)
			.filter_map(|element| match element.key {
				Key::Action(index) => Some(index),
				_ => None,
			})
			.collect();
		if let [only] = rows[..] {
			self.choose(only, true);
		}
	}

	/// The field of the table that has the keyboard: the chat's, else the search's.
	pub(super) fn table_field(&self) -> Option<Panel> {
		if self.chat_typing() {
			Some(Panel::Chat(chat::ChatHit::Field))
		} else {
			self.search_typing().then_some(Panel::AskSearch)
		}
	}

	/// A field of the table has the keyboard exactly while it is typed in: a click elsewhere on
	/// the table does not take it away.
	pub(super) fn table_focus(&mut self) {
		let wanted = self.table_field();
		let focused = self.panels.focus().copied();
		match wanted {
			Some(field) if focused != Some(field) => {
				self.panels
					.set_focus(field, arbiter_x_kit::input::Kind::Field);
			}
			None if matches!(
				focused,
				Some(Panel::Chat(chat::ChatHit::Field) | Panel::AskSearch)
			) =>
			{
				self.panels.blur();
			}
			_ => {}
		}
	}
}
