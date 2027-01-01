//! Online rooms over the Play page: what a click on them does. What is behind them is
//! `arbiter_x_play::rooms`, their drawing the card layer's (`arbiter_x_kit_card::rooms`). The
//! room itself, where the two wait, is a screen: `waiting.rs`.

use super::*;
use arbiter_x_play::rooms::{Act, Does, Focus};

impl Hit {
	/// A click on what the rooms draw: their fields are this page's.
	pub(super) fn of(act: Act) -> Hit {
		match Field::of(&act) {
			Some(field) => Hit::Field(field),
			None => Hit::Room(act),
		}
	}
}

impl Field {
	fn of(act: &Act) -> Option<Field> {
		Some(match act {
			Act::Code => Field::Code,
			Act::Name => Field::RoomName,
			Act::Pass => Field::RoomPass,
			Act::Line => Field::RoomChat,
			Act::Nickname => Field::Nickname,
			_ => return None,
		})
	}

	pub(super) fn act(self) -> Option<Act> {
		[Act::Code, Act::Name, Act::Pass, Act::Line, Act::Nickname]
			.into_iter()
			.find(|act| Field::of(act) == Some(self))
	}
}

impl Front {
	/// Enter in a room's field: what its dialog's main button does.
	pub fn room_enter(&mut self) -> FrontAction {
		let field = self.focus().and_then(Field::act);
		match field.and_then(|field| self.desk.enter(&field)) {
			Some(act) => self.room_click(&act),
			None => FrontAction::None,
		}
	}

	/// A click on where the other player is found, a room dialog or the waiting room.
	pub(super) fn room_click(&mut self, act: &Act) -> FrontAction {
		let other = (self.lobby.as_ref()).is_some_and(|lobby| lobby.other.is_some());
		let nickname = &self.settings.nickname;
		let (does, focus) = self.desk.act(act, self.yours.is_some(), other, nickname);
		match focus {
			Focus::As => {}
			Focus::None => self.set_focus(None),
			Focus::On(act) => self.set_focus(Field::of(&act)),
		}
		let net = self.desk.net;
		match (does, self.yours) {
			(Does::NeedsDeck, _) => self.say("Choose your deck first."),
			(Does::NeedsCode, _) => self.say("Type the letters the host sees."),
			(Does::Host, Some(yours)) => return FrontAction::Host { yours, net },
			(Does::HostRoom(room), Some(yours)) => return FrontAction::HostRoom { yours, room },
			(Does::Join { code, pass }, Some(yours)) => {
				return if net == Net::Online {
					FrontAction::JoinRoom { yours, code, pass }
				} else {
					FrontAction::Join { yours, code, net }
				};
			}
			(Does::Say(line), _) => return FrontAction::LobbySay(line),
			(Does::Start, _) => return FrontAction::LobbyStart,
			_ => {}
		}
		FrontAction::None
	}

	/// Asks for the password of the room `code`.
	pub fn ask_room_pass(&mut self, code: String) {
		self.desk.ask_pass(code);
		self.set_focus(Some(Field::RoomPass));
	}
}
