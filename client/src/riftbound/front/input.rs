//! The menus' input: the pointer, the wheel, typed text, Back.

use super::*;
use arbiter_x_kit::widgets::Ui;

impl Front {
	pub fn wants_text(&self) -> bool {
		// A notice or the help over the page: the field behind it is not typed in.
		self.focus().is_some() && self.notice.is_none() && self.help.is_none()
	}

	/// A dialog is open over the dimmed page: the page behind it takes no wheel, no drag and
	/// no key.
	pub fn dialog_open(&self) -> bool {
		self.import_text.is_some()
			|| self.server_edit.is_some()
			|| self.help.is_some()
			|| self.notice.is_some()
			|| self.desk.dialog.is_some()
			|| self.ask.is_some()
	}

	// ==================
	// MARK: Input
	// ==================

	pub fn pointer_moved(&mut self, point: Point) -> bool {
		let changed = self.input.moved(point);
		self.slide();
		changed
	}

	/// The held size slider follows the pointer.
	fn slide(&mut self) {
		use crate::riftbound::settings::{ZOOM_MAX, ZOOM_MIN};
		match self.input.sliding() {
			Some((Hit::Zoom(zoom), t)) => {
				let value = ((ZOOM_MIN + t * (ZOOM_MAX - ZOOM_MIN)) * 100.0).round() / 100.0;
				match zoom {
					Zoom::Cards => self.settings.card_zoom = value,
					Zoom::Decks => self.settings.deck_zoom = value,
				}
			}
			// The volume in steps of five.
			Some((Hit::Volume, t)) => {
				self.settings.volume = ((t.clamp(0.0, 1.0) * 20.0).round() * 5.0) as u8;
			}
			_ => {}
		}
	}

	pub fn pressed(&mut self, point: Point) {
		self.input.press(point);
		self.slide();
	}

	pub fn released(&mut self, point: Point, catalog: &mut Catalog) -> FrontAction {
		if let Some((held, _)) = self.input.sliding() {
			// The new size is kept with the settings.
			self.input.release(point);
			// A volume let go is heard at once.
			if held == Hit::Volume {
				arbiter_x_kit::sound::set_level(self.settings.volume);
				arbiter_x_kit::sound::play(crate::sound::TRIED);
			}
			return FrontAction::Settings;
		}
		match self.input.release(point) {
			Some(hit) => self.click(hit, catalog),
			None => FrontAction::None,
		}
	}

	/// A right click: in the builder it takes a card out of the deck; on any other card it
	/// returns the card, to show it whole; elsewhere it goes back.
	/// The card under a point, to show whole (a held finger); never acts.
	pub fn card_at(&mut self, point: Point) -> Option<CardId> {
		self.pointer_moved(point);
		match self.input.hover().cloned() {
			Some(Hit::Card(id) | Hit::Look(id) | Hit::Remove(_, id)) => Some(id),
			_ => None,
		}
	}

	/// Forgets a press that will get no release (a held finger opened a card instead).
	pub fn cancel_press(&mut self) {
		self.input.cancel_press();
	}

	pub fn right_click(&mut self, point: Point, catalog: &mut Catalog) -> Option<CardId> {
		self.pointer_moved(point);
		match (self.page, self.input.hover().cloned()) {
			(Page::Builder, Some(Hit::Card(id))) => {
				if let Some(draft) = &mut self.draft
					&& let Some(card) = catalog.pool().get(&id)
				{
					let section = draft
						.section_for(catalog.pool(), self.section, card)
						.unwrap_or(self.section);
					if !draft.remove_from(catalog.pool(), section, &id) {
						for section in Section::ALL {
							if draft.remove_from(catalog.pool(), section, &id) {
								break;
							}
						}
					}
				}
			}
			(Page::Builder, Some(Hit::Remove(section, id))) => {
				if let Some(draft) = &mut self.draft {
					draft.remove_from(catalog.pool(), section, &id);
				}
			}
			(_, Some(Hit::Card(id) | Hit::Look(id))) => return Some(id),
			// A right click removes a card there: one that misses does not leave the builder.
			(Page::Builder, _) if !self.dialog_open() => {}
			_ => {
				self.back();
			}
		}
		None
	}

	/// Esc: leave the field, else go back a page. False on the hub (nothing to go back to).
	/// Back from Settings or the bug report opened in a game: true when it should return to the game.
	pub fn leave_to_game(&mut self) -> bool {
		let leave = self.from_game
			&& matches!(self.page, Page::Settings | Page::Report | Page::Game)
			&& self.focus().is_none();
		if leave {
			self.from_game = false;
		}
		leave
	}

	pub fn back(&mut self) -> bool {
		if self.help.take().is_some() | self.notice.take().is_some() | self.ask.take().is_some() {
			return true;
		}
		if self.import_text.take().is_some()
			|| self.server_edit.take().is_some()
			|| self.desk.dialog.take().is_some()
		{
			self.input.blur();
			return true;
		}
		if self.focus().is_some() {
			self.input.blur();
			return true;
		}
		if self.picking_theirs || self.picking_yours {
			self.picking_theirs = false;
			self.picking_yours = false;
			self.input.scroll_reset(&Hit::Grid);
			return true;
		}
		match self.page {
			Page::Hub => return false,
			Page::Deck(_) => self.go(Page::Decks),
			Page::Game => self.go(Page::History),
			Page::Builder if self.unsaved() => self.ask = Some(Ask::DropDeck),
			Page::Builder => {
				self.draft = None;
				self.go(Page::Decks);
			}
			_ => self.go(Page::Hub),
		}
		true
	}

	/// A zoom slider in `rect`; held, it follows the pointer (`slide`).
	pub(super) fn zoom_slider(&self, ui: &Ui<Hit>, rect: Rect, zoom: Zoom) {
		use crate::riftbound::settings::{ZOOM_MAX, ZOOM_MIN};
		let value = match zoom {
			Zoom::Cards => self.settings.card_zoom,
			Zoom::Decks => self.settings.deck_zoom,
		};
		ui.slider(
			rect,
			(value - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN),
			Hit::Zoom(zoom),
		);
	}

	/// A Page, Home or End key: the page's scroll area takes it. True when one moved.
	pub fn page_key(&mut self, key: arbiter_x_kit::input::Key) -> bool {
		self.input.key(key) != arbiter_x_kit::input::Act::None
	}

	pub fn wheel(&mut self, point: Point, delta: f32) {
		// A grid of cards goes further a notch than a list's rows.
		self.input.wheel_by(
			point,
			delta,
			|area| {
				if *area == Hit::Grid { 120.0 } else { 74.0 }
			},
		);
	}

	/// Text typed or pasted: it goes in at the caret, in place of what is selected.
	pub fn text(&mut self, typed: &str) {
		self.edit_field(|input, text| input.typed(text, typed));
	}
}
