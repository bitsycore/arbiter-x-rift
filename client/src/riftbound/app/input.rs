//! Pointer input on the table: hover, press, release, long press, drag and drop, the wheel.

use super::pause::Panel;
use super::*;
use arbiter_x_kit_card::history;

/// What is open over a dimmed table: it alone takes the pointer, the wheel and the keys, and
/// nothing behind it is lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Modal {
	/// The card sheet.
	Sheet,
	/// A pile's cards.
	Pile,
	Pause,
	/// The undo timeline, or the other player's question about an undo.
	Undo,
	/// The game's end.
	Finish,
}

impl App {
	/// The panel open over a dimmed table, the one drawn on top.
	pub(crate) fn modal(&self) -> Option<Modal> {
		if self.inspect.is_some() {
			return Some(Modal::Sheet);
		}
		if !matches!(self.screen, Screen::Game) {
			return None;
		}
		if self.pile.is_some() {
			Some(Modal::Pile)
		} else if self.pause {
			Some(Modal::Pause)
		} else if self.undo_shown() {
			Some(Modal::Undo)
		} else if self.finish_shown() {
			Some(Modal::Finish)
		} else {
			None
		}
	}

	/// A panel drawn with the kit's widgets is on screen (`app.panels`): it takes the
	/// pointer and Tab.
	pub(crate) fn panel_shown(&self) -> bool {
		match self.modal() {
			Some(Modal::Pause | Modal::Undo | Modal::Finish) => true,
			Some(_) => false,
			None => {
				matches!(self.screen, Screen::Game)
					&& (self.damage_shown() || self.payment_shown() || self.kickoff.is_some())
			}
		}
	}

	/// Something drawn with the kit's widgets is on screen: a table (its log, its chain,
	/// the react popup, a replay's timeline, the panels over it), or a phone's card sheet.
	pub(crate) fn kit_shown(&self) -> bool {
		self.inspect.is_some() || matches!(self.screen, Screen::Game)
	}

	pub(crate) fn pointer_under(&self) -> Option<Point> {
		match self.modal() {
			None => self.hover_point,
			Some(_) => None,
		}
	}

	/// Nothing behind a dim stays lit, zoomed, pressed or held; true when something was.
	pub(crate) fn quiet_behind(&mut self) -> bool {
		let lit = self.hover.is_some()
			|| self.detail.is_some()
			|| self.log_hover.is_some()
			|| self.drag.is_some()
			|| self.front.input.hover().is_some();
		self.hover = None;
		self.hover_since = None;
		self.detail = None;
		self.log_hover = None;
		self.front.input.gone();
		self.drag = None;
		self.pressed = None;
		self.tip_pressed = None;
		self.end_hold = None;
		self.hand_press = None;
		self.hand_drag = None;
		self.list.release();
		lit
	}

	/// A finger lifted: touch has no hover, so nothing stays lit or zoomed under it.
	pub fn pointer_gone(&mut self) {
		self.hover = None;
		self.hover_point = None;
		self.hover_since = None;
		self.detail = None;
		self.log_hover = None;
		self.front.input.gone();
	}

	/// A real mouse moved: cards grow under the pointer again on the front pages.
	pub fn mouse_moved(&mut self) {
		self.front.input.touch = false;
	}

	pub fn pointer_moved(&mut self, x: f32, y: f32) -> bool {
		let before = self.hover;
		let point = Point::new(x, y);
		if self.inspect.is_some() && self.sheet_full() {
			self.sheet.drag_to(point);
			// Its close button lights.
			self.panels.moved(point);
			return true;
		}
		if self.inspect.is_some() {
			self.hover_point = Some(point);
			self.panels.gone();
			return self.quiet_behind();
		}
		if self.modal().is_some() {
			self.hover_point = Some(point);
			self.quiet_behind();
			if self.panel_shown() || self.modal() == Some(Modal::Pile) {
				self.panels.moved(point);
			} else {
				self.panels.gone();
			}
			return true;
		}
		// A payment, a damage split or the chat, over a table that still plays: its buttons
		// light.
		let lit = self.kit_shown() && self.panels.moved(point);
		if let Some((start, _)) = self.touch_hold
			&& (point.x - start.x).hypot(point.y - start.y) > LONG_REACH
		{
			self.touch_hold = None;
		}
		// The react popup, held: it follows, and nothing under it is pointed at.
		if self.react_drag_to(point) {
			self.hover_point = Some(point);
			self.hover = None;
			self.hover_since = None;
			self.detail = None;
			self.log_hover = None;
			return true;
		}
		// A press held from such a panel (a selection in the chat's field) lights nothing
		// behind it.
		if self.panel_held {
			self.hover_point = Some(point);
			self.hover = None;
			self.hover_since = None;
			self.detail = None;
			self.log_hover = None;
			return true;
		}
		// A drag on the listed answers, or of their bar, scrolls them: no click, no card held.
		if self.list.drag_to(point) {
			self.pressed = None;
			self.drag = None;
			self.touch_hold = None;
			self.hover = None;
			return true;
		}
		// A sideways drag on a phone's hand that is wider than the screen scrolls it.
		if self.hand_drag.is_none()
			&& let Some(start) = self.hand_press
			&& (point.x - start.x).abs() > DRAG_START
			&& (point.x - start.x).abs() > (point.y - start.y).abs()
			&& self.drag.as_ref().is_none_or(|drag| !drag.active)
		{
			self.hand_drag = Some((start.x, self.hand_scroll));
			self.drag = None;
			self.pressed = None;
			self.touch_hold = None;
		}
		if let Some((start, from)) = self.hand_drag {
			let max = self
				.board
				.as_ref()
				.map_or(0.0, |board| board.hand_scroll_max);
			self.hand_scroll = (from + start - point.x).clamp(0.0, max);
			self.rebuild();
			return true;
		}
		if let Screen::Front = self.screen {
			let moved = self.front.pointer_moved(self.front_point(x, y));
			// A zoomed card follows the pointer.
			return moved || self.front.input.hover().is_some();
		}
		if self.log.drag_to(point) {
			self.log_hover = None;
			self.detail = None;
			return true;
		}
		let react_hover = self.react_at(point);
		// The row lit in an open menu changed.
		let row = |point: Option<Point>| {
			let popup = self.popup.as_ref()?;
			popup.row_at(point?, self.width, self.height)
		};
		let row_changed = row(self.hover_point) != row(Some(point));
		self.hover_point = Some(point);
		if self.timeline_dragged() {
			return true;
		}
		if self
			.timeline()
			.is_some_and(|timeline| timeline.panel.contains(point))
		{
			self.hover = None;
			self.detail = None;
			return true;
		}
		let mut dragging = false;
		let mut started = false;
		if let Some(drag) = &mut self.drag {
			started = drag.move_to(point);
			if started {
				self.touch_hold = None;
			}
			dragging = drag.active;
		}
		if started && self.touch {
			self.reveal_away();
			self.react_wait();
		}
		self.hover = match (&self.screen, &self.board) {
			// The chat lies over the table: nothing under it is pointed at.
			// So does the strip of cards revealed, unless a held card goes over it.
			(Screen::Game, Some(board))
				if self.popup.is_none()
					&& !self.chat_covers(point)
					&& (dragging || !self.reveal_covers(point)) =>
			{
				board
					.hit(x, y, self.list.offset())
					.map(|index| board.elements[index].key)
			}
			_ => None,
		};
		if self.finger_down && !dragging && self.hover != self.pressed {
			self.hover = None;
		}
		let log_before = self.log_hover;
		self.log_hover = if dragging || self.popup.is_some() {
			None
		} else {
			match self.panels.at(point) {
				Some(Panel::Log(line)) => Some(line),
				_ => None,
			}
		};
		if self
			.hover
			.map(|key| Some(key) != self.hover_since.map(|(old, _)| old))
			.unwrap_or(true)
		{
			self.hover_since = self.hover.map(|key| (key, Instant::now()));
			self.tip_pressed = None;
		}
		let detail_before = self.detail.as_ref().map(|(card, _)| card.clone());
		let log_card = self.log_hover.and_then(|line| {
			self.session
				.as_ref()
				.and_then(|session| session.log.get(line))
				.and_then(|line| line.card.clone())
		});
		let shown_card = self.shown_card(point);
		// A name in a line is its own card; the rest of the line, the line's first.
		if let Some(card) = shown_card.clone().filter(|_| log_card.is_some()) {
			self.hover = None;
			self.detail = Some((card, None));
		} else if let Some(card) = log_card {
			self.hover = None;
			self.detail = Some((card, None));
		} else if let Some(card) = shown_card.filter(|_| !dragging) {
			self.detail = Some((card, None));
		} else if dragging {
			self.detail = None;
		} else if let (Some(key), Some(board)) = (self.hover, &self.board) {
			self.detail = board
				.element(key)
				// A click here goes to the place or the plate: the card lying on it is
				// still the one read.
				.map(|element| match element.kind {
					Kind::Place { .. } | Kind::Hero(_) => board
						.card_under(x, y, self.list.offset())
						.unwrap_or(element),
					_ => element,
				})
				.and_then(|element| match (&element.kind, element.key) {
					(Kind::Card { view, .. }, _) => Some((view.card.clone(), Some(view.clone()))),
					// A battlefield's card shows only while its name is pointed at.
					(Kind::Place { .. }, Key::Place(Location::Battlefield(index)))
						if point.y < element.rect.top + 24.0 =>
					{
						board
							.view
							.battlefields
							.get(index as usize)
							.map(|field| (field.card.clone(), None))
					}
					(Kind::Button { .. }, Key::Action(index)) => board
						.anchors
						.get(&index)
						.and_then(|anchor| board.element(*anchor))
						.and_then(|element| element.card_view())
						.map(|view| (view.card.clone(), Some(view.clone()))),
					_ => None,
				});
		} else {
			self.detail = None;
		}
		dragging
			|| lit
			|| react_hover
			|| row_changed
			|| before != self.hover
			|| log_before != self.log_hover
			// The zoom follows the pointer, and closes the moment it leaves the card.
			|| self.detail.is_some()
			|| detail_before.is_some()
	}

	/// A mouse button down at design coordinates.
	pub fn pressed(&mut self, x: f32, y: f32) {
		self.press(x, y, false);
	}

	/// A finger down: a press, and held still for `LONG_PRESS` it opens the card under it.
	pub fn touched(&mut self, x: f32, y: f32) {
		// A page under a finger is on a phone or a tablet: it keeps as little as their app.
		if cfg!(target_arch = "wasm32")
			&& let Some(art) = &self.painter.art
		{
			art.tighten();
		}
		self.press(x, y, true);
	}

	pub(super) fn press(&mut self, x: f32, y: f32, touch: bool) {
		self.touch = touch;
		self.panel_held = false;
		self.reveal_held = false;
		// Set once the press has found what it pressed (below and in `Front::pressed`).
		self.finger_down = false;
		self.front.input.touch = touch;
		self.touch_hold = None;
		self.list.release();
		self.hand_drag = None;
		self.hand_press = self
			.board
			.as_ref()
			.filter(|board| {
				board.hand_scroll_max > 0.0 && board.layout.hand.contains(Point::new(x, y))
			})
			.map(|_| Point::new(x, y));
		// A phone's card sheet fills the screen: a drag scrolls it, its X closes it (a
		// button: on the release). Elsewhere a click anywhere closes it, and does nothing
		// else.
		if self.inspect.is_some() {
			let point = Point::new(x, y);
			if self.sheet_full() {
				self.panels.touch = touch;
				self.panels.press(point);
				if !crate::riftbound::inspect::close_rect(self.screen_rect()).contains(point) {
					self.sheet.press(point);
				}
			} else {
				self.inspect = None;
				self.swallow_release = true;
			}
			return;
		}
		if touch {
			self.touch_hold = Some((Point::new(x, y), Instant::now()));
		}
		if let Screen::Front = self.screen {
			self.front.pressed(self.front_point(x, y));
			return;
		}
		// A panel over a dimmed table takes the press: nothing behind it is pressed, held
		// or picked up. (The chat stays open to both players over the game's end.)
		if let Some(modal) = self.modal() {
			self.quiet_behind();
			self.hover_point = Some(Point::new(x, y));
			if self.panel_shown() || modal == Modal::Pile {
				self.panels.touch = touch;
				self.panels.press(Point::new(x, y));
			}
			return;
		}
		if self.kickoff.is_some() {
			self.panels.touch = touch;
			self.panels.press(Point::new(x, y));
			return;
		}
		if self.chat_covers(Point::new(x, y))
			|| self.damage_covers(Point::new(x, y))
			|| self.payment_covers(Point::new(x, y))
		{
			self.pressed = None;
			// The hand under the panel does not scroll with the finger on a button.
			self.hand_press = None;
			self.panels.touch = touch;
			self.panels.press(Point::new(x, y));
			self.panel_held = true;
			return;
		}
		// The cards revealed: the click puts them away (on the release: held, a card opens).
		if self.popup.is_none() && self.reveal_covers(Point::new(x, y)) {
			self.pressed = None;
			self.hand_press = None;
			self.panel_held = true;
			self.reveal_held = true;
			return;
		}
		if self.timeline_pressed(Point::new(x, y), touch) {
			return;
		}
		// A phone's open log closes with a tap anywhere else (the tap does nothing more).
		if self.log_open
			&& self.layout().compact
			&& self.popup.is_none()
			&& !self.log.viewport().contains(Point::new(x, y))
		{
			self.pressed = None;
			self.toggle_log();
			return;
		}
		// The react popup, wherever it was moved: over the log and the hand too.
		let point = Point::new(x, y);
		let held = self.drag.as_ref().is_some_and(|drag| drag.tapped);
		if self.popup.is_none() && !held && self.react_at(point) {
			self.pressed = None;
			self.hand_press = None;
			self.panels.touch = touch;
			if self.panels.at(point) == Some(Panel::React(ReactHit::Popup)) {
				self.react_grab(point);
			}
			self.panels.press(point);
			return;
		}
		// A press on the log may drag it (its lines only show cards on hover).
		if self.popup.is_none() && self.log.press(Point::new(x, y)) {
			self.pressed = None;
			return;
		}
		// A card picked up by a tap: the tap that follows drops it or puts it back (on release).
		if self.drag.as_ref().is_some_and(|drag| drag.tapped) {
			self.pressed = None;
			self.touch_hold = None;
			return;
		}
		self.pointer_moved(x, y);
		self.pressed = self.hover;
		self.tip_pressed = self.hover;
		self.finger_down = touch;
		// A press on the listed answers may drag them; on their bar it holds it, and presses
		// nothing under it.
		if self.list.press(Point::new(x, y)) && self.list.dragging() {
			self.pressed = None;
			self.end_hold = None;
			return;
		}
		self.end_hold = self
			.hover
			.filter(|key| self.holds_to_end(*key))
			.map(|key| (key, Instant::now()));
		// Touching the table means you are acting: the popup is minimized and waits (a
		// finger once it drags or lifts: held still, it reads a card).
		if !touch {
			self.reveal_away();
		}
		if self.react_shown() && !touch {
			self.react_wait();
		}
		// A filled line of the card being played: a button of the question window; the search of
		// its names.
		let on_ask = self.panels.at(point).filter(|hit| {
			self.popup.is_none() && matches!(hit, Panel::AskLine(_) | Panel::AskSearch)
		});
		// A finger elsewhere puts the screen's keyboard away.
		if touch && on_ask != Some(Panel::AskSearch) && self.search_typing() {
			self.search_focus(false);
		}
		if on_ask.is_some() {
			self.pressed = None;
			self.panels.touch = touch;
			self.panels.press(point);
			return;
		}
		if self.chain_box_at(point) {
			self.pressed = None;
			self.panels.touch = touch;
			self.panels.press(point);
			return;
		}
		if self.popup.is_none()
			&& let Some(key) = self.hover
		{
			self.drag = self.start_drag(key, point);
		}
	}

	/// A left click (button released) at design coordinates.
	pub fn released(&mut self, x: f32, y: f32) {
		self.finger_down = false;
		self.sheet.release();
		self.touch_hold = None;
		self.hand_press = None;
		let grabbed = self.react_grab.take().is_some();
		if self.hand_drag.take().is_some() {
			// The press scrolled the hand: not a click.
			return;
		}
		if self.list.release() {
			// The press scrolled the list: not a click.
			self.pressed = None;
			self.drag = None;
			return;
		}
		if std::mem::take(&mut self.swallow_release) {
			return;
		}
		let point = Point::new(x, y);
		// A phone's card sheet, on any screen: only its X is clicked.
		if self.inspect.is_some() {
			if self.panels.release(point) == Some(Panel::SheetClose) {
				self.inspect = None;
			}
			return;
		}
		if let Screen::Front = self.screen {
			let action = match &mut self.cards {
				Cards::Pack(catalog) => {
					let point = Point::new(x, y - self.front.pad.0);
					self.front.released(point, catalog)
				}
				#[cfg(feature = "test-cards")]
				Cards::Test => FrontAction::None,
			};
			self.front_action(action);
			return;
		}
		// The react popup let go: it waits where it is.
		if grabbed {
			self.panels.release(point);
			return;
		}
		// What the kit's widgets drew is clicked through their input: the button the press
		// began on and ends on.
		self.panel_held = false;
		let reveal_held = std::mem::take(&mut self.reveal_held);
		let scrubbed = std::mem::take(&mut self.scrub);
		let clicked = self
			.panels
			.release(point)
			.filter(|hit| self.panel_live(*hit));
		// A panel over a dimmed table takes the click, before anything behind it.
		if let Some(Modal::Pile | Modal::Pause | Modal::Undo) = self.modal() {
			self.quiet_behind();
			self.log.release();
			if let Some(hit) = clicked {
				self.panel_press(hit);
			}
			return;
		}
		// The tap after a card was picked up by a tap: on a drop, the same as dropping it there
		// by a drag; anywhere else, it goes back.
		if let Some(drag) = self.drag.take_if(|drag| drag.tapped) {
			self.pressed = None;
			if drag.target_at(point).is_some() {
				self.drop(drag, point);
			}
			self.rebuild();
			return;
		}
		// A card let go after a drag: dropped where it is, as a tap would drop it (the panels
		// over the table don't take the release).
		if self.drag.as_ref().is_some_and(|drag| drag.active)
			&& let Some(drag) = self.drag.take()
		{
			self.pressed = None;
			self.drop(drag, point);
			return;
		}
		if reveal_held {
			if self.reveal_covers(point) {
				self.reveal_away();
			}
			return;
		}
		if self.touch && self.modal().is_none() {
			self.reveal_away();
		}
		if self.kickoff.is_some() {
			if let Some(hit @ Panel::Kickoff(_)) = clicked {
				self.panel_press(hit);
			}
			return;
		}
		if self.log.release() {
			return;
		}
		// A button of a panel, the chat or the game's end, or a click away from that one.
		if let Some(hit) = clicked {
			self.panel_press(hit);
			return;
		}
		// A release elsewhere on a panel is the panel's, and does nothing.
		if self.damage_covers(point) || self.payment_covers(point) || self.chat_covers(point) {
			return;
		}
		if scrubbed || self.timeline_click(point) {
			return;
		}
		if self.finish_shown() {
			return;
		}
		if self.react_shown() {
			// A click on the popup itself (its buttons were clicked above).
			if self.react_at(point) {
				self.react_hold();
				return;
			}
			// A touch on the table: the countdown stops and the popup drops into the action
			// bar (its icon brings it back); Pass waits there too.
			self.react_wait();
		}
		// A release elsewhere on a phone's chain box is the box's.
		if self.chain_box_at(point) {
			return;
		}
		if let Some(popup) = self.popup.take() {
			match popup.pick(point, self.width, self.height).cloned() {
				// A row that cannot be used: nothing happens, the menu stays.
				Some(item) if item.note.is_some() => self.popup = Some(popup),
				Some(item) => self.pick_row(item, point),
				None => self.dropped = None,
			}
			return;
		}
		// A press that did not move: picked up when Tap to target is on (below).
		let resting = self.drag.take();
		self.pointer_moved(x, y);
		let (Some(key), Some(pressed)) = (self.hover, self.pressed.take()) else {
			return;
		};
		if key != pressed {
			return;
		}
		// Let go before it filled: no turn ends.
		if self.end_hold.take().is_some() || self.holds_to_end(key) {
			self.set_status("Hold to end turn");
			return;
		}
		// A card of the board with abilities: its menu (no question is open on it).
		if let Some(menu) = self.card_menu(key) {
			self.popup = Some(menu);
			return;
		}
		let Some(board) = &self.board else {
			return;
		};
		let Some(element) = board.element(key) else {
			return;
		};
		match element.action.clone() {
			Action::None => {
				if let Some(why) = self.why_not(key) {
					self.set_status(why);
				}
			}
			Action::Choices(choices) if choices.len() == 1 => {
				self.choose(choices[0], matches!(key, Key::Action(_) | Key::End(_)))
			}
			Action::ConfirmBatch => {
				if let Some(session) = &mut self.session {
					session.confirm();
				}
				self.refresh();
			}
			Action::CancelBatch => {
				if let Some(session) = &mut self.session {
					session.cancel_open();
				}
				self.refresh();
			}
			Action::OpenPile(player) => self.open_pile(player),
			Action::Unpick(order) => {
				if let Some(session) = &mut self.session {
					session.unpick(order);
				}
				self.refresh();
			}
			Action::Choices(choices) => {
				let items = choices
					.iter()
					.map(|index| PopupItem {
						label: board.labels[*index].clone(),
						choices: vec![board.legal[*index].clone()],
						..PopupItem::default()
					})
					.collect();
				self.popup = Some(self.menu_at(point, items));
			}
			Action::Toggle(id) => self.toggle(id),
			Action::ConfirmMulligan
				if self
					.session
					.as_ref()
					.and_then(Session::mulligan_early)
					.is_some() =>
			{
				self.early_mulligan = Some(self.checked.clone());
				self.board = None;
				self.refresh();
			}
			Action::ConfirmMulligan => {
				let choice = board.mulligan_choice(&self.checked);
				match choice {
					Some(choice) => self.send(choice),
					None => self.set_status("That mulligan is not allowed."),
				}
			}
			Action::ToggleTips => self.toggle_tips(),
			Action::ToggleStyle => self.toggle_style(),
			Action::OpenMenu => self.open_pause(),
			Action::Undo => self.step_back(),
			Action::History => self.open_undo(),
			Action::Redo => self.step_forward(),
			Action::Drag => {
				match resting.filter(|drag| self.front.settings.tap_to_target && drag.from == key) {
					// Tap to target: the card is picked up, its drops lit as in a drag.
					Some(mut drag) => {
						drag.tap();
						self.drag = Some(drag);
						self.rebuild();
					}
					None => self.set_status("Drag to play or use it"),
				}
			}
			Action::ConfirmMoves => self.send_plan(),
			Action::ClearMoves => {
				self.plan.clear();
				self.rebuild();
			}
			Action::ToggleAsk => {
				self.ask_hidden = !self.ask_hidden;
				self.list.reset();
				self.rebuild();
			}
			Action::ToggleLog => self.toggle_log(),
			Action::ShowChain => {
				self.chain_hidden = false;
				self.rebuild();
			}
			Action::ShowReact => {
				if let Some(react) = &mut self.react {
					react.hidden = false;
				}
				self.rebuild();
			}
			Action::ShowReveal => self.reveal_back(),
			Action::ToggleElsewhere => {
				self.elsewhere_open = !self.elsewhere_open;
				self.ask_hidden = false;
				self.rebuild();
			}
		}
	}

	/// Plans a move: `unit` goes to `to` on Confirm (its own place takes it back).
	pub(crate) fn plan_move(&mut self, unit: ObjectId, to: Location) {
		self.plan.retain(|(planned, _)| *planned != unit);
		let home = self
			.board
			.as_ref()
			.and_then(|board| board.located.get(&unit).copied());
		if home != Some(to) {
			let before = self.plan.clone();
			self.plan.push((unit, to));
			// Refused at once, with the plan as it was, when the moves could not all be made
			// (the first one into enemies starts a showdown, which stops the rest).
			if !self.plan_fits() {
				self.plan = before;
				self.set_status("It can't move there with the other moves planned.");
			}
		}
		self.rebuild();
	}

	/// The planned moves as they are sent, one Standard Move per place: your base first, then
	/// battlefields with no enemy unit, then the others (a move into enemies starts a
	/// showdown, which stops the rest).
	fn plan_groups(&self, plan: &[(ObjectId, Location)]) -> Vec<(Location, Vec<ObjectId>)> {
		let enemies = |to: Location| match (to, &self.board) {
			(Location::Battlefield(index), Some(board)) => board
				.view
				.battlefields
				.get(index as usize)
				.is_some_and(|field| field.units.cards.iter().any(|unit| unit.controller != me())),
			_ => false,
		};
		let mut groups: Vec<(Location, Vec<ObjectId>)> = Vec::new();
		for (unit, to) in plan {
			match groups.iter_mut().find(|(place, _)| place == to) {
				Some((_, units)) => units.push(*unit),
				None => groups.push((*to, vec![*unit])),
			}
		}
		groups.sort_by_key(|(to, _)| match to {
			Location::Base(_) => 0,
			_ if !enemies(*to) => 1,
			_ => 2,
		});
		groups
	}

	/// Every planned move can be made, in the order they are sent: tried on a copy of the
	/// game, so a move is refused when it is planned and not on Confirm.
	fn plan_fits(&self) -> bool {
		let Some(session) = &self.session else {
			return false;
		};
		let mut game = session.game.sim();
		for (to, units) in self.plan_groups(&self.plan) {
			let mut choices = vec![Choice::StartMove { to }];
			choices.extend(units.iter().map(|unit| Choice::SelectMover { unit: *unit }));
			choices.push(Choice::ConfirmMove);
			for choice in choices {
				if game.player() != Some(me()) || !game.legal().contains(&choice) {
					return false;
				}
				game.apply(choice);
			}
		}
		true
	}

	/// Sends the planned moves (`plan_groups`).
	pub(crate) fn send_plan(&mut self) {
		let Some(board) = &self.board else {
			return;
		};
		let groups = self.plan_groups(&board.plan);
		self.plan.clear();
		let mut left = 0;
		for (to, units) in groups {
			let start = Choice::StartMove { to };
			let ready = self.session.as_ref().is_some_and(|session| {
				matches!(session.decision(), Some(Decision::MainAction))
					&& session.legal().contains(&start)
			});
			if !ready {
				left += units.len();
				continue;
			}
			let mut choices = vec![start];
			choices.extend(units.iter().map(|unit| Choice::SelectMover { unit: *unit }));
			choices.push(Choice::ConfirmMove);
			self.run(choices);
		}
		if left > 0 {
			self.set_status(&format!(
				"{left} planned {} could not be made now.",
				if left == 1 { "move" } else { "moves" }
			));
		}
		self.rebuild();
	}

	/// Right click: on a front screen, remove a card in the builder or go back; in a game,
	/// cancel.
	/// A right click: shows the card under the pointer whole (any card, in a game or on the
	/// front pages; the builder keeps it for taking a card out), else cancels or goes back.
	/// A touch held still (a phone has no right button): the card under it opens in the sheet
	/// and the press is dropped, so lifting the finger does nothing (reading never acts).
	/// Where there is no card nothing happens: a held End turn keeps filling.
	pub fn long_press(&mut self, x: f32, y: f32) {
		let point = Point::new(x, y);
		let inspect = match self.screen {
			Screen::Front => self
				.front
				.card_at(self.front_point(x, y))
				.map(|card| crate::riftbound::inspect::Inspect { card, live: None }),
			_ => self.card_at(point),
		};
		let Some(inspect) = inspect else {
			return;
		};
		self.inspect = Some(inspect);
		self.sheet.reset();
		self.front.cancel_press();
		self.log.release();
		self.pressed = None;
		self.drag = None;
		self.end_hold = None;
		self.list.release();
		self.swallow_release = true;
	}

	/// The card under a point in a game, to show whole: the react offer's card, the card a
	/// question is about (the question window's header), else a board card, a log line's card
	/// or a battlefield.
	/// The small card drawn under `point` outside the board's elements (`shown_cards`), the
	/// last drawn first.
	fn shown_card(&self, point: Point) -> Option<CardId> {
		if self.pile.is_some() || self.finish_shown() {
			return None;
		}
		self.shown_cards
			.borrow()
			.iter()
			.rev()
			.find(|(rect, _)| rect.contains(point))
			.map(|(_, card)| card.clone())
	}

	pub(super) fn card_at(&mut self, point: Point) -> Option<crate::riftbound::inspect::Inspect> {
		if self.drag.as_ref().is_some_and(|drag| drag.active)
			|| self.popup.is_some()
			|| self.pause
			|| self.undo_shown()
			|| self.chat_open
			|| self.kickoff.is_some()
			|| (self.finish_shown() && self.pile.is_none())
		{
			return None;
		}
		// What lies over the table comes first, the last drawn first: a card under a panel is
		// not the one pressed.
		if let Some(layout) = self.pile_layout() {
			let Some(Panel::PileCard(index)) = self.panels.at(point) else {
				return None;
			};
			return layout.cards.into_iter().nth(index).map(|(_, view)| {
				crate::riftbound::inspect::Inspect {
					card: view.card.clone(),
					live: Some(view),
				}
			});
		}
		let shown = |card: Option<CardId>| {
			card.map(|card| crate::riftbound::inspect::Inspect { card, live: None })
		};
		if self.damage_covers(point) || self.payment_covers(point) {
			return shown(self.shown_card(point));
		}
		if self
			.timeline()
			.is_some_and(|timeline| timeline.panel.contains(point))
		{
			return None;
		}
		if self.react_at(point) {
			return shown(self.react.as_ref().map(|react| react.card.clone()));
		}
		if self.chain_box_at(point) {
			return shown(self.shown_card(point));
		}
		if let (Some(board), Some(session)) = (&self.board, &self.session)
			&& let Some(ask) = board.ask
			&& ask.header.contains(point)
			&& let Some(question) = question_of(session)
			&& let Some(card) = question.card.clone()
		{
			return Some(crate::riftbound::inspect::Inspect { card, live: None });
		}
		// A phone's strip shows the top of the chain.
		if let Some(board) = &self.board
			&& board.layout.compact
			&& board.ask.is_none()
			&& board.layout.prompt.contains(point)
			&& let Some(top) = board.view.chain.last()
		{
			return Some(crate::riftbound::inspect::Inspect {
				card: top.card.clone(),
				live: None,
			});
		}
		if let Some(card) = self.shown_card(point) {
			return Some(crate::riftbound::inspect::Inspect { card, live: None });
		}
		// The card drawn on top there, whatever a click would do: a unit on a battlefield that
		// answers a question is read, not the battlefield under it.
		if let Some(board) = &self.board
			&& !(board.layout.compact && self.log_open)
			&& let Some(view) = board
				.card_under(point.x, point.y, self.list.offset())
				.and_then(|element| element.card_view())
		{
			return Some(crate::riftbound::inspect::Inspect {
				card: view.card.clone(),
				live: Some(view.clone()),
			});
		}
		self.pointer_moved(point.x, point.y);
		let battlefield = match (self.hover, &self.board) {
			(Some(Key::Place(Location::Battlefield(index))), Some(board)) => board
				.view
				.battlefields
				.get(index as usize)
				.map(|field| (field.card.clone(), None)),
			_ => None,
		};
		self.detail
			.clone()
			.or(battlefield)
			.map(|(card, live)| crate::riftbound::inspect::Inspect { card, live })
	}

	pub fn right_click(&mut self, x: f32, y: f32) {
		if self.inspect.take().is_some() {
			return;
		}
		// Over a dimmed table a right click closes the panel, as Escape does; it cancels
		// nothing behind it. (The game's end stays: a click beside it shows the table.)
		match self.modal() {
			Some(Modal::Pause | Modal::Undo) => return self.escape(),
			Some(Modal::Finish) => return,
			_ => {}
		}
		match (&self.screen, &mut self.cards) {
			(Screen::Front, Cards::Pack(catalog)) => {
				if let Some(card) = self
					.front
					.right_click(Point::new(x, y - self.front.pad.0), catalog)
				{
					self.inspect = Some(crate::riftbound::inspect::Inspect { card, live: None });
					self.sheet.reset();
				}
			}
			_ => match self.card_at(Point::new(x, y)) {
				Some(inspect) if self.drag.is_none() => {
					self.inspect = Some(inspect);
					self.sheet.reset();
				}
				_ => {
					self.back();
				}
			},
		}
	}

	/// A drag from this element, if it can go somewhere: a hand card to play or hide, a ready
	/// unit to move.
	/// The drag a press on this element would start (tests).
	#[cfg(all(test, feature = "test-cards"))]
	pub fn drag_from(&self, key: Key, point: Point) -> Option<Drag> {
		self.start_drag(key, point)
	}

	/// Why the card `key` in your hand, or yours facedown, can't be played now, in a few words (`None` for
	/// anything else, or when it can).
	pub fn why_not(&self, key: Key) -> Option<&'static str> {
		use arbiter_x_kernel_rift::WhyNot;
		use arbiter_x_kernel_rift::cards::Speed;
		let (Some(session), Some(board)) = (&self.session, &self.board) else {
			return None;
		};
		let Key::Object(id) = key else {
			return None;
		};
		if session.replay.is_some()
			|| session.over()
			|| !board.view.players[&me().to_string()]
				.hand
				.cards
				.iter()
				.chain(
					board
						.view
						.battlefields
						.iter()
						.flat_map(|field| &field.facedown.cards)
						.filter(|card| card.controller == me()),
				)
				.any(|card| card.id == id)
			|| board.legal.contains(&Choice::Play { card: id })
			// The card answers the open question (a card to discard, to play by an effect).
			|| board.legal.contains(&Choice::Target { unit: id })
		{
			return None;
		}
		let arbiter_x_kernel::Pending::Awaiting { player, decision } = session.game.pending()
		else {
			return None;
		};
		if *player != me() {
			return Some("Not now: your opponent is choosing");
		}
		let window = matches!(
			decision,
			Decision::MainAction | Decision::Focus { .. } | Decision::Priority
		);
		if !window {
			return Some("Not now: finish this choice first");
		}
		let why = arbiter_x_kernel_rift::why_not_play(
			&session.pool,
			session.game.state(),
			me(),
			id,
			decision,
		)?;
		Some(match (why, decision) {
			(WhyNot::NotPlayed, _) => return None,
			(WhyNot::Forbidden, _) => "An effect keeps you from playing it",
			(WhyNot::Cost, _) => "You can't pay its cost",
			(WhyNot::NoChoice, _) => "Nothing to choose for it now",
			(WhyNot::Speed(_), Decision::Priority) => "Only a Reaction can be played now",
			(WhyNot::Speed(Speed::Normal), Decision::Focus { .. }) => {
				"Only an Action or a Reaction can be played now"
			}
			(WhyNot::Speed(_), _) => "It can't be played at this moment",
		})
	}

	pub(super) fn start_drag(&self, key: Key, point: Point) -> Option<Drag> {
		self.hold_card(key, point, None)
	}

	/// The card `key` held at `point` with its drops; with `only`, the drops of that one
	/// ability of it (picked in its menu).
	pub(super) fn hold_card(&self, key: Key, point: Point, only: Option<u8>) -> Option<Drag> {
		let (Some(session), Some(board)) = (&self.session, &self.board) else {
			return None;
		};
		let Key::Object(id) = key else {
			return None;
		};
		let element = board.element(key)?;
		let view = element.card_view()?;
		let def = session.pool.get(&view.card)?;
		// A mulligan card is set aside by dragging it out of the hand, and taken back the
		// same way (a click does it too).
		if element.action == Action::Toggle(id) {
			let layout = self.layout();
			let hold = Hold::new(
				element.rect,
				point,
				vec![DropTarget::on(
					board.area,
					Drops {
						key: None,
						items: Vec::new(),
						plan: None,
						toggle: Some(id),
						equip: None,
					},
				)],
			)
			.above(if layout.compact {
				layout.hand.top
			} else {
				HAND_TOP
			});
			return Some(Drag {
				from: key,
				card: view.card.clone(),
				hold,
			});
		}
		let in_hand = board.view.players[&me().to_string()]
			.hand
			.cards
			.iter()
			.any(|card| card.id == id);
		let title = |location: Location| match board.element(Key::Place(location)) {
			Some(Element {
				kind: Kind::Place { title, .. },
				..
			}) => title.clone(),
			_ => session.narrator().location(location),
		};
		let place_rect =
			|location: Location| board.element(Key::Place(location)).map(|place| place.rect);
		let slot = |location: Location| board.lane(location, me()).map(board::Lane::next_slot);
		let mut targets: Vec<DropTarget> = Vec::new();
		let mut add =
			|key: Option<Key>, rect: Rect, ghost: Option<Rect>, item: PopupItem| match targets
				.iter_mut()
				.find(|target| target.what.key == key && target.what.plan.is_none())
			{
				Some(target) => target.what.items.push(item),
				None => targets.push(
					DropTarget::on(
						rect,
						Drops {
							key,
							items: vec![item],
							plan: None,
							toggle: None,
							equip: None,
						},
					)
					.ghost(ghost),
				),
			};
		let mut aim = false;
		let mut equips: Vec<ObjectId> = Vec::new();
		let play = Choice::Play { card: id };
		let stands = matches!(def.card_type, CardType::Unit | CardType::Gear);
		// A card that is not on the board (in hand, the champion zone, …) is played by a drop.
		if only.is_none() && !board.located.contains_key(&id) && board.legal.contains(&play) {
			let (first, draft) = preview(session, id);
			let mut placed = false;
			let mut may_skip = false;
			if let Some((step, answers)) = first {
				for answer in answers {
					match answer {
						// "You may kill a gear": dropped on the board, the card asks for it.
						PlayAnswer::Target(None) if matches!(step, PlayStep::Target { .. }) => {
							may_skip = true;
						}
						PlayAnswer::To(location) => {
							let Some(rect) = place_rect(location) else {
								continue;
							};
							let ghost = (step == PlayStep::Location && stands)
								.then(|| slot(location))
								.flatten();
							let label = if step == PlayStep::Location {
								format!("Play → {}", title(location))
							} else {
								format!("→ {}", title(location))
							};
							add(
								Some(Key::Place(location)),
								rect,
								ghost,
								PopupItem {
									label,
									choices: vec![
										play.clone(),
										Choice::Destination { to: location },
									],
									..PopupItem::default()
								},
							);
							placed = true;
						}
						// What a cost acts on (a unit to kill, to exhaust) and a card shown off,
						// which may be refused, are never chosen by the drop: the card is dropped
						// to be played, and they are asked.
						PlayAnswer::Target(Some(_))
							if matches!(step, PlayStep::CostAction | PlayStep::ShowOff) => {}
						PlayAnswer::Target(Some(unit)) => {
							let Some(target) = board.element(Key::Object(unit)) else {
								continue;
							};
							let aimed = target
								.card_view()
								.and_then(|view| session.pool.get(&view.card))
								.map_or_else(|| "it".to_string(), |def| def.name.clone());
							add(
								Some(Key::Object(unit)),
								target.rect,
								None,
								PopupItem {
									label: format!("→ {aimed}"),
									choices: vec![play.clone(), Choice::Target { unit }],
									..PopupItem::default()
								},
							);
							aim = true;
							placed = true;
						}
						_ => {}
					}
				}
			}
			// A gear that attaches by an ability once it stands: dropped on a unit, it is played
			// and then attached (two actions for the rules, one drop here).
			if def.equipment.is_some() && !aim {
				for unit in equip::equip_units(session, id) {
					let Some(target) = board.element(Key::Object(unit)) else {
						continue;
					};
					let name = target
						.card_view()
						.and_then(|view| session.pool.get(&view.card))
						.map_or_else(|| "it".to_string(), |def| def.name.clone());
					add(
						Some(Key::Object(unit)),
						target.rect,
						None,
						PopupItem {
							label: format!("Play, equip → {name}"),
							choices: vec![play.clone()],
							..PopupItem::default()
						},
					);
					equips.push(unit);
				}
			}
			if placed && may_skip {
				add(
					None,
					board.area,
					None,
					PopupItem {
						label: "Play".to_string(),
						choices: vec![play.clone()],
						..PopupItem::default()
					},
				);
			}
			if !placed {
				let location = draft.to.unwrap_or(Location::Base(me()));
				let item = PopupItem {
					label: "Play".to_string(),
					choices: vec![play.clone()],
					..PopupItem::default()
				};
				match (stands, place_rect(location)) {
					(true, Some(rect)) => {
						add(Some(Key::Place(location)), rect, slot(location), item)
					}
					_ => add(None, board.area, None, item),
				}
			}
		}
		for choice in &board.legal {
			if let Choice::Hide { card, battlefield } = choice
				&& *card == id
				&& only.is_none()
			{
				let location = Location::Battlefield(*battlefield);
				if let Some(rect) = place_rect(location) {
					add(
						Some(Key::Place(location)),
						rect,
						None,
						PopupItem {
							label: format!("Hide → {}", title(location)),
							choices: vec![choice.clone()],
							..PopupItem::default()
						},
					);
				}
			}
		}
		// A unit that could move is planned there (a ghost until Confirm); its own place takes it
		// back.
		let mut plans: Vec<DropTarget> = Vec::new();
		if !matches!(session.decision(), Some(Decision::SelectMovers { .. }))
			&& only.is_none()
			&& let Some(places) = board.reach.get(&id)
			&& let Some(home) = board.located.get(&id)
		{
			let planned = board.plan.iter().any(|(unit, _)| *unit == id);
			for to in places.iter().chain(planned.then_some(home)) {
				if let Some(rect) = place_rect(*to) {
					plans.push(
						DropTarget::on(
							rect,
							Drops {
								key: Some(Key::Place(*to)),
								items: Vec::new(),
								plan: Some(*to),
								toggle: None,
								equip: None,
							},
						)
						.ghost(slot(*to)),
					);
				}
			}
		}
		// A move the engine already started (from the list): more units join it.
		if let Some(Decision::SelectMovers { to, .. }) = session.decision()
			&& only.is_none()
			&& board.legal.contains(&Choice::SelectMover { unit: id })
			&& let Some(rect) = place_rect(*to)
		{
			add(
				Some(Key::Place(*to)),
				rect,
				slot(*to),
				PopupItem {
					label: format!("Move → {}", title(*to)),
					choices: vec![Choice::SelectMover { unit: id }],
					..PopupItem::default()
				},
			);
		}
		// Abilities that choose a card (Equip a unit, …): drop this card on it. Picked in the
		// menu, one may choose this card too: a click on it.
		if !in_hand {
			for choice in &board.legal {
				if let Choice::Activate {
					source,
					index,
					target: Some(target),
				} = choice
					&& *source == id
					&& only.is_none_or(|only| only == *index)
					&& (*target != id || only.is_some())
					&& let Some(element) = board.element(Key::Object(*target))
				{
					add(
						Some(Key::Object(*target)),
						element.rect,
						None,
						PopupItem {
							label: session.label(choice),
							choices: vec![choice.clone()],
							..PopupItem::default()
						},
					);
				}
			}
		}
		// A legend or a gear that only ever acts by abilities choosing nothing on the board:
		// dropped anywhere on it. A unit moves and an Equipment attaches: let go beside their
		// place they do nothing, and their menu has the ability.
		let anywhere = def.card_type != CardType::Unit
			&& def.equipment.is_none()
			&& def
				.activated
				.iter()
				.all(|ability| ability.effect.slots().is_empty());
		for choice in &board.legal {
			if let Choice::Activate { source, target, .. } = choice
				&& anywhere
				&& *source == id
				&& only.is_none()
				&& target.is_none_or(|target| {
					target == id || board.element(Key::Object(target)).is_none()
				}) {
				add(
					None,
					board.area,
					None,
					PopupItem {
						label: session.label(choice),
						choices: vec![choice.clone()],
						..PopupItem::default()
					},
				);
			}
		}
		for target in &mut targets {
			if let Some(Key::Object(unit)) = target.what.key
				&& equips.contains(&unit)
				&& target.what.items.len() == 1
			{
				target.what.equip = Some(unit);
			}
		}
		targets.extend(plans);
		if targets.is_empty() {
			return None;
		}
		// "Units can't be played here.": a unit held over such a battlefield says why it
		// cannot go there.
		let mut refused = Vec::new();
		if def.card_type == CardType::Unit && !board.located.contains_key(&id) {
			let state = session.game.state();
			for index in 0..state.battlefields.len() as u8 {
				let location = Location::Battlefield(index);
				if targets
					.iter()
					.all(|target| target.what.key != Some(Key::Place(location)))
					&& arbiter_x_kernel_rift::units_forbidden_at(&session.pool, state, me(), index)
					&& let Some(rect) = place_rect(location)
				{
					refused.push((rect, "No units here".to_string()));
				}
			}
		}
		let home = element.rect;
		let layout = self.layout();
		let hold = Hold::new(home, point, targets)
			.aimed(aim)
			.refusing(refused)
			.above(if layout.compact {
				layout.hand.top
			} else {
				HAND_TOP
			});
		Some(Drag {
			from: key,
			card: view.card.clone(),
			hold,
		})
	}

	pub(super) fn drop(&mut self, drag: Drag, point: Point) {
		let rect = drag.rect();
		match drag.target_at(point) {
			Some(DropTarget {
				what: Drops {
					toggle: Some(card), ..
				},
				..
			}) => {
				let card = *card;
				self.toggle(card);
			}
			Some(DropTarget {
				what: Drops { plan: Some(to), .. },
				..
			}) => {
				if let Key::Object(unit) = drag.from {
					let to = *to;
					self.plan_move(unit, to);
				}
			}
			Some(target) if target.what.items.len() == 1 => {
				self.equip_after = target.what.equip.map(|unit| equip::EquipAfter {
					card: drag.card.clone(),
					unit,
				});
				self.dropped = Some((drag.card.clone(), target.ghost.unwrap_or(rect)));
				self.run(target.what.items[0].choices.clone());
			}
			Some(target) => {
				self.dropped = Some((drag.card.clone(), target.ghost.unwrap_or(rect)));
				self.popup = Some(self.menu_at(point, target.what.items.clone()));
			}
			None => {
				// Back to the hand (or its place).
				self.stage.moves.glide(drag.from, rect);
			}
		}
	}

	pub fn wheel(&mut self, x: f32, y: f32, delta: f32) {
		if self.inspect.is_some() {
			if self.sheet_full() {
				self.sheet.wheel(delta, 60.0);
			}
			return;
		}
		// Over a dimmed table only the panel scrolls.
		if let Some(modal) = self.modal() {
			if modal == Modal::Undo {
				let step = |_: &pause::Panel| history::NOTCH;
				self.panels.wheel_by(Point::new(x, y), delta, step);
			}
			return;
		}
		let point = Point::new(x, y);
		if self.payment_covers(point) || self.damage_covers(point) {
			self.panels.wheel(point, delta);
			return;
		}
		match &mut self.screen {
			Screen::Front => self.front.wheel(self.front_point(x, y), delta),
			Screen::Game => {
				if self.log.viewport().contains(Point::new(x, y)) {
					self.log.wheel(delta, 48.0);
				} else if let Some(board) = &self.board
					&& board.hand_scroll_max > 0.0
					&& board.layout.hand.contains(Point::new(x, y))
				{
					self.hand_scroll =
						(self.hand_scroll - delta * 60.0).clamp(0.0, board.hand_scroll_max);
					self.rebuild();
				} else if let Some(board) = &self.board
					&& self.list.viewport().contains(Point::new(x, y))
				{
					// A row a notch.
					self.list.wheel(delta, board.list_row);
				} else if let Some(board) = &self.board
					&& let Some(Key::Object(card)) = self.hover
					&& !board.hand.contains(&Key::Object(card))
					&& delta != 0.0
				{
					// A board card's text, a line a notch (the face stops at its last lines).
					self.text_scroll.wheel(card, delta);
				}
			}
		}
	}
}
