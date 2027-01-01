//! The bars and their buttons: a planned move, the phone's action row, the action bar, the
//! menu and history buttons, the picks that can be taken back.

use super::*;

impl<'a> Builder<'a> {
	/// Confirm and Undo for the moves planned by dragging, in the first free slots.
	pub(super) fn move_buttons(&mut self, plan: &MovePlan) {
		if plan.is_empty() {
			return;
		}
		let geometry = self.geometry;
		let taken = |rect: Rect| self.elements.iter().any(|element| element.rect == rect);
		let go = if taken(geometry.end) {
			geometry.cancel.with_offset((0.0, 92.0))
		} else {
			geometry.end
		};
		let clear = if taken(geometry.cancel) {
			geometry.cancel.with_offset((0.0, 46.0))
		} else {
			geometry.cancel
		};
		let label = if plan.len() == 1 {
			"Confirm move".to_string()
		} else {
			format!("Confirm {} moves", plan.len())
		};
		self.button(Key::MoveGo, go, label, true, Action::ConfirmMoves);
		self.button(
			Key::MoveClear,
			clear,
			"Undo moves".to_string(),
			false,
			Action::ClearMoves,
		);
	}

	/// A phone's action row: Cancel on the left, the main answer in the middle, End turn, Pass
	/// or Skip on the right; every closing button of every state has its slot.
	pub(super) fn phone_action_row(&mut self, open: bool) {
		if !self.geometry.compact {
			return;
		}
		let legal = self.legal;
		let geometry = self.geometry;
		let slots = [geometry.cancel, geometry.end, geometry.pass];
		let mut used = [false; 3];
		for element in &mut self.elements {
			// The popup's own buttons stay in it while it shows.
			if open && element.in_ask() {
				continue;
			}
			let want = match element.key {
				Key::End(index) => match &legal[index] {
					Choice::CancelPlay | Choice::CancelMove => 0,
					Choice::ConfirmMove => 1,
					Choice::Pass if matches!(element.kind, Kind::Button { primary: true, .. }) => 1,
					_ => 2,
				},
				Key::Confirm | Key::BatchGo | Key::MoveGo => 1,
				Key::BatchCancel | Key::MoveClear => 0,
				_ => continue,
			};
			match [want, 2, 0, 1].into_iter().find(|slot| !used[*slot]) {
				Some(slot) => {
					used[slot] = true;
					element.rect = slots[slot];
				}
				None => {
					element.rect = slots[want].with_offset((0.0, -(slots[want].height() + 6.0)));
				}
			}
		}
	}

	/// The action bar's icons (what is minimized, brought back by a tap, right to left), and
	/// a phone's prompt and End fitted around them.
	pub(super) fn action_bar(&mut self, mut bar_icons: Vec<BarIcon>) {
		let legal = self.legal;
		if self.geometry.compact && !self.view.chain.is_empty() && self.options.chain_hidden {
			bar_icons.push(BarIcon::Chain);
		}
		if self.options.react_hidden {
			bar_icons.push(BarIcon::React);
		}
		if self.options.reveal_hidden {
			bar_icons.push(BarIcon::Reveal);
		}
		// A phone's End alone in the action row: snug around its word and circle, at the bar's
		// right end in the middle of its height, and the prompt takes the rest.
		let (cancel_top, bar_bottom) = (self.geometry.cancel.top, self.geometry.bar.bottom);
		let in_row = |element: &Element| {
			matches!(element.kind, Kind::Button { .. })
				&& element.rect.top >= cancel_top - 1.0
				&& element.rect.bottom <= bar_bottom + 1.0
		};
		let is_end_turn = |element: &Element| matches!(element.key, Key::End(index) if legal[index] == Choice::EndTurn);
		let end_only = self.geometry.compact && {
			let mut row = self.elements.iter().filter(|element| in_row(element));
			matches!((row.next(), row.next()), (Some(end), None) if is_end_turn(end))
		};
		if end_only {
			let bar = self.geometry.bar;
			let end = Rect::from_xywh(bar.right - 8.0 - 88.0, bar.center_y() - 19.0, 88.0, 38.0);
			for element in &mut self.elements {
				if is_end_turn(element) {
					element.rect = end;
				}
			}
			self.geometry.icons.right = end.left - 6.0;
			self.geometry.prompt.right = end.left - 10.0;
		}
		let icon_w = 40.0;
		let icons = self.geometry.icons;
		for (position, icon) in bar_icons.iter().enumerate() {
			let right = icons.right - (icon_w + 6.0) * position as f32;
			let action = match icon {
				BarIcon::Question => Action::ToggleAsk,
				BarIcon::Chain => Action::ShowChain,
				BarIcon::React => Action::ShowReact,
				BarIcon::Reveal => Action::ShowReveal,
				BarIcon::Elsewhere => Action::ToggleElsewhere,
			};
			self.button(
				Key::BarIcon(*icon),
				Rect::from_ltrb(right - icon_w, icons.top, right, icons.bottom),
				String::new(),
				false,
				action,
			);
		}
		if !self.geometry.compact {
			// The rail's chain panel ends above the icons while there are any.
			if !bar_icons.is_empty() {
				self.geometry.chain.bottom = self.geometry.chain.bottom.min(icons.top - 10.0);
			}
			return;
		}
		// The prompt leaves the icons their room; with the action row empty, the prompt and the
		// icons stand in the middle of the whole bar.
		let row_used = !end_only && self.elements.iter().any(in_row);
		let icons_w = if bar_icons.is_empty() {
			0.0
		} else {
			(icon_w + 6.0) * bar_icons.len() as f32
		};
		let geometry = &mut self.geometry;
		if !row_used {
			let bar = geometry.bar;
			let dy = (bar.center_y() - geometry.icons.center_y()).round();
			geometry.icons.offset((0.0, dy));
			for element in &mut self.elements {
				if matches!(element.key, Key::BarIcon(_)) {
					element.rect.offset((0.0, dy));
				}
			}
			geometry.prompt = Rect::from_ltrb(
				geometry.prompt.left,
				bar.top + 4.0,
				geometry.prompt.right,
				bar.bottom - 4.0,
			);
		}
		geometry.prompt.right -= icons_w;
	}

	/// The menu row: Menu, Tips and the card style on a wide table; on a phone Undo, Log
	/// and a menu that holds the tips and the rest.
	pub(super) fn menu_buttons(&mut self) {
		let menu = self.geometry.menu;
		let buttons: Vec<(Key, String, Action)> = if self.geometry.compact {
			let undo = (self.session.replay.is_none())
				.then(|| (Key::Undo, "Undo".to_string(), Action::Undo));
			undo.into_iter()
				.chain([
					(Key::Log, String::new(), Action::ToggleLog),
					(Key::Menu, "•••".to_string(), Action::OpenMenu),
				])
				.collect()
		} else {
			vec![
				(Key::Menu, "Menu".to_string(), Action::OpenMenu),
				(
					Key::Tips,
					if self.options.tips {
						"Tips ✓"
					} else {
						"Tips"
					}
					.to_string(),
					Action::ToggleTips,
				),
				(
					Key::Style,
					self.options.style_label.to_string(),
					Action::ToggleStyle,
				),
			]
		};
		let count = buttons.len() as f32;
		let third = (menu.width() - 4.0 * (count - 1.0)) / count;
		for (position, (key, label, action)) in buttons.into_iter().enumerate() {
			let rect = Rect::from_xywh(
				menu.left + (third + 4.0) * position as f32,
				menu.top,
				third,
				menu.height(),
			);
			self.button(key, rect, label, false, action);
		}
	}

	/// Undo and Redo under the turn panel (desktop; not in a replay).
	pub(super) fn history_buttons(&mut self) {
		let undo = self.geometry.undo;
		if undo.is_empty() || self.session.replay.is_some() {
			return;
		}
		// The timeline's button is a square at the row's end (a clock).
		let square = undo.height();
		let half = (undo.width() - square - 12.0) / 2.0;
		for (position, (key, label, action)) in [
			(Key::Undo, "Undo", Action::Undo),
			(Key::Redo, "Redo", Action::Redo),
		]
		.into_iter()
		.enumerate()
		{
			let rect = Rect::from_xywh(
				undo.left + (half + 6.0) * position as f32,
				undo.top,
				half,
				undo.height(),
			);
			self.button(key, rect, label.to_string(), false, action);
		}
		self.button(
			Key::History,
			Rect::from_xywh(undo.right - square, undo.top, square, square),
			String::new(),
			false,
			Action::History,
		);
	}

	// ============
	//  Picks and anchors

	/// The picks held, by element; a picked element no longer an answer takes its pick back
	/// when clicked.
	pub(super) fn unpicks(&mut self, marks: &[Choice]) -> Vec<(Key, usize)> {
		let held = self
			.session
			.batch
			.as_ref()
			.and_then(|batch| batch.held.as_ref());
		let picked: Vec<(Key, usize)> = marks
			.iter()
			.enumerate()
			.filter_map(|(order, choice)| mark_of(choice).map(|key| (key, order)))
			// A place that answers again (the next token) is open, not chosen.
			.filter(|(key, order)| {
				!(matches!(key, Key::Place(_)) && self.answers_now(*key))
					|| (held.is_some() && order + 1 == marks.len())
			})
			.collect();
		for element in &mut self.elements {
			if element.action == Action::None
				&& let Some((_, order)) = picked.iter().find(|(key, _)| *key == element.key)
			{
				element.action = Action::Unpick(*order);
			}
		}
		picked
	}

	/// Each choice's board element, when one is shown.
	pub(super) fn anchors(&self) -> BTreeMap<usize, Key> {
		self.legal
			.iter()
			.enumerate()
			.filter_map(|(index, choice)| {
				anchor_of(choice)
					.filter(|key| self.elements.iter().any(|element| element.key == *key))
					.map(|key| (index, key))
			})
			.collect()
	}
}
