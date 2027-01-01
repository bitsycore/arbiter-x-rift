//! A click on a card of the board opens its menu: one row per activated ability, its cost then
//! its effect, a row that cannot be used dimmed with why. A row is the act: an ability that
//! chooses nothing on the board is sent, another holds the card with only its targets lit.

use super::*;
use crate::theme;
use arbiter_x_kernel_rift::WhyNotUse;

/// A row's least height: a finger's on a phone.
const ROW: f32 = 40.0;
const ROW_COMPACT: f32 = 48.0;

/// Where a row's text starts, and what it leaves at the right.
pub(super) const MENU_TEXT_LEFT: f32 = 18.0;
const MENU_TEXT_RIGHT: f32 = 26.0;
/// The line of a long note, under the text.
pub(super) const MENU_NOTE_H: f32 = 18.0;

/// Why a row is dimmed, in a few words (the engine's reason, not advice): a condition that
/// does not hold is said in its own words.
fn reason(why: WhyNotUse, unmet: Option<&str>) -> String {
	let said = match why {
		WhyNotUse::Speed => "Not now",
		WhyNotUse::Exhausted => "Exhausted",
		WhyNotUse::Used => "Used this turn",
		WhyNotUse::Empowered => "Already Empowered",
		WhyNotUse::NotEmpowered => "Not Empowered",
		WhyNotUse::NotBuffed => "Not buffed",
		WhyNotUse::Xp => "Not enough XP",
		WhyNotUse::Condition => match unmet {
			Some(unmet) => return format!("Only if {unmet}"),
			None => "Not allowed now",
		},
		WhyNotUse::NoCostCard => "No card for its cost",
		WhyNotUse::NoTarget => "No target",
		WhyNotUse::Cost => "Can't pay",
	};
	said.to_string()
}

impl App {
	/// The menu of the card (or battlefield) `key`, when it is yours to act, no question is
	/// open on it and it has abilities.
	pub(crate) fn card_menu(&self, key: Key) -> Option<Popup> {
		let (session, board) = (self.session.as_ref()?, self.board.as_ref()?);
		if session.replay.is_some() || session.over() || !session.human_turn() {
			return None;
		}
		let element = board.element(key)?;
		// A card that answers a question is clicked for that.
		if !matches!(element.action, Action::Drag | Action::None) {
			return None;
		}
		let state = session.game.state();
		let source = match key {
			Key::Object(id) => id,
			Key::Place(Location::Battlefield(index)) => {
				state.battlefields.get(index as usize)?.object
			}
			_ => return None,
		};
		let arbiter_x_kernel::Pending::Awaiting { player, decision } = session.game.pending()
		else {
			return None;
		};
		if *player != me()
			|| !matches!(
				decision,
				Decision::MainAction | Decision::Focus { .. } | Decision::Priority
			) {
			return None;
		}
		let lines = arbiter_x_kernel_rift::ability_lines(
			&session.pool,
			state,
			me(),
			source,
			decision,
			&board.legal,
		);
		if lines.is_empty() {
			return None;
		}
		let mut items: Vec<PopupItem> = lines
			.into_iter()
			.map(|line| PopupItem {
				label: line.text,
				note: line.why.map(|why| reason(why, line.unmet.as_deref())),
				ability: Some((source, line.index)),
				..PopupItem::default()
			})
			.collect();
		// Tap to target picks a card up by a click: with a menu, that is its last row.
		if self.front.settings.tap_to_target
			&& element.action == Action::Drag
			&& let Key::Object(id) = key
			&& board
				.reach
				.get(&id)
				.is_some_and(|places| !places.is_empty())
		{
			items.push(PopupItem {
				label: "Move".to_string(),
				pickup: Some(key),
				..PopupItem::default()
			});
		}
		Some(self.menu_beside(element.rect, items))
	}

	/// A menu beside a card, each row as high as its text: 4 between rows, and a little air
	/// around the lines.
	pub(crate) fn menu_beside(&self, card: Rect, items: Vec<PopupItem>) -> Popup {
		let least = if self.layout().compact {
			ROW_COMPACT
		} else {
			ROW
		};
		let width = Popup::row_width(self.width);
		let heights = items
			.iter()
			.map(|item| {
				let (laid, noted) = self.menu_row(item, width, theme::ink());
				let under = if item.note.is_some() && noted == 0.0 {
					MENU_NOTE_H
				} else {
					0.0
				};
				(laid.0.height() + under + 14.0).max(least)
			})
			.collect();
		let mut menu = Popup::beside(card, items, heights);
		if !self.animate {
			menu.opened = None;
		}
		menu
	}

	/// The ways of an answer or of a drop, at `at`: each row as high as its text, its symbols
	/// drawn.
	pub(crate) fn menu_at(&self, at: Point, items: Vec<PopupItem>) -> Popup {
		let spot = Rect::from_xywh(at.x, at.y, 0.0, 0.0);
		let Popup {
			heights, opened, ..
		} = self.menu_beside(spot, items.clone());
		Popup {
			heights,
			opened,
			..Popup::at(at, items)
		}
	}

	/// The text of a menu's row `width` wide, laid out, and the room its note takes at the
	/// right (0 without one, and for a long one: it goes on a line under the text).
	pub(crate) fn menu_row(
		&self,
		item: &PopupItem,
		width: f32,
		ink: skia_safe::Color,
	) -> (std::rc::Rc<paint::Laid>, f32) {
		let noted = item
			.note
			.as_ref()
			.map(|note| self.painter.label_width(note, theme::TEXT_XS) + 10.0)
			.filter(|noted| *noted <= width / 3.0)
			.unwrap_or(0.0);
		let laid = self.painter.card_rules(
			&self.painter.link(&item.label),
			width - MENU_TEXT_LEFT - MENU_TEXT_RIGHT - noted,
			theme::TEXT_S,
			ink,
		);
		(laid, noted)
	}

	/// A row of a popup was picked.
	pub(super) fn pick_row(&mut self, item: PopupItem, point: Point) {
		if let Some((source, index)) = item.ability {
			self.use_ability(source, index, point);
		} else if let Some(key) = item.pickup {
			if let Some(mut drag) = self.start_drag(key, point) {
				drag.tap();
				self.drag = Some(drag);
				self.rebuild();
			}
		} else {
			self.run(item.choices);
		}
	}

	/// The ability `index` of `source`, picked in its menu: sent when it chooses nothing on
	/// the board, else the card is held and a click on a lit target sends it.
	fn use_ability(&mut self, source: ObjectId, index: u8, point: Point) {
		let Some(board) = &self.board else {
			return;
		};
		let ways: Vec<Choice> = board
			.legal
			.iter()
			.filter(|choice| {
				matches!(choice, Choice::Activate { source: from, index: nth, .. }
					if *from == source && *nth == index)
			})
			.cloned()
			.collect();
		// Aimed on the board when every target is there; else all of them are listed.
		let aimed = ways.len() > 1
			&& ways.iter().all(|choice| {
				matches!(choice, Choice::Activate { target: Some(target), .. }
					if board.element(Key::Object(*target)).is_some())
			})
			|| matches!(ways.as_slice(), [Choice::Activate { target: Some(target), .. }]
				if *target != source && board.element(Key::Object(*target)).is_some());
		if aimed && let Some(mut drag) = self.hold_card(Key::Object(source), point, Some(index)) {
			drag.tap();
			self.drag = Some(drag);
			self.rebuild();
			self.set_status("Choose its target");
			return;
		}
		match ways.len() {
			0 => {}
			1 => self.run(ways),
			// Targets that are not on the board (a card of a trash), or a battlefield's
			// ability with targets: they are listed.
			_ => {
				let Some(session) = &self.session else {
					return;
				};
				let items = ways
					.into_iter()
					.map(|choice| PopupItem {
						label: session.label(&choice),
						choices: vec![choice],
						..PopupItem::default()
					})
					.collect();
				self.popup = Some(self.menu_at(point, items));
			}
		}
	}
}
