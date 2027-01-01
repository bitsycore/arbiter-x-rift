//! One board element: cards, buttons, glyphs, history labels and marks.

use super::*;
use crate::text::Look;

impl App {
	pub(super) fn draw_element(
		&self,
		canvas: &Canvas,
		session: &Session,
		element: &Element,
		rect: Rect,
		hovered: bool,
	) {
		let board_compact = self
			.board
			.as_ref()
			.is_some_and(|board| board.layout.compact);
		match &element.kind {
			Kind::Place { .. } => self.draw_place(canvas, element, rect, hovered, board_compact),
			Kind::Hero(info) if !board_compact => {
				self.draw_plate(canvas, self.shown_info(info), rect)
			}
			Kind::Card { view, .. } => match board::face_of(&session.pool, view) {
				Some(def) => self.draw_board_card(canvas, element, view, def, rect),
				None => paint::card_back(canvas, rect),
			},
			Kind::Back => spent::draw(canvas, rect, board::CARD_RATIO, |upright| {
				paint::card_back(canvas, upright)
			}),
			Kind::Hero(info) => self.draw_bar(canvas, self.shown_info(info), rect),
			Kind::Piles(info) => self.draw_piles(canvas, self.shown_info(info), rect, hovered),
			Kind::Button { label, primary } => {
				self.draw_board_button(canvas, element.key, label, *primary, rect, hovered)
			}
			Kind::Panel { title } => {
				ui::panel(canvas, rect, true);
				if !title.is_empty() {
					self.painter.draw(
						canvas,
						title,
						Rect::from_xywh(
							rect.left + 14.0,
							rect.top + 8.0,
							rect.width() - 28.0,
							28.0,
						),
						Look::new(theme::TEXT_SUBHEAD, theme::ink()).bold().center(),
					);
				}
			}
		}
		// Marks turn with a card partway through turning (`spent::marks`).
		canvas.save();
		let rect = if is_card(element) {
			spent::marks(canvas, rect, board::CARD_RATIO)
		} else {
			rect
		};
		self.draw_element_mark(canvas, element, rect, hovered, board_compact);
		canvas.restore();
	}

	/// A card on the board, turned when exhausted; a unit planned to move is a ghost where it
	/// goes.
	pub(super) fn draw_board_card(
		&self,
		canvas: &Canvas,
		element: &Element,
		view: &arbiter_x_kernel_rift::view::CardView,
		def: &arbiter_x_kernel_rift::cards::CardDef,
		rect: Rect,
	) {
		let painter = &self.painter;
		let ghost = self.board.as_ref().is_some_and(|board| {
			board
				.plan
				.iter()
				.any(|(unit, _)| Key::Object(*unit) == element.key)
		});
		if ghost {
			canvas.save_layer_alpha_f(rect.with_outset((4.0, 4.0)), 0.55);
		}
		// The stage card is large enough to read in full.
		let size = if element.key == Key::Stage {
			CardSize::Full
		} else {
			CardSize::Small
		};
		// Laid out once per look (its state is in the key), then copied. Every field is
		// named, so a new one must join the key.
		let arbiter_x_kernel_rift::view::CardView {
			id,
			card,
			controller,
			exhausted,
			damage,
			might,
			stunned,
			might_bonus,
			empowered,
			buffed,
			turn_keywords,
			keywords,
			turn_prohibitions,
			attached_to,
			copy_of,
			named,
			cost,
		} = view;
		let key = arbiter_x_kit::cache::key_of((
			(
				"board",
				matches!(size, CardSize::Full),
				id,
				card,
				controller,
			),
			(exhausted, damage, might, stunned, might_bonus, empowered),
			(
				buffed,
				turn_keywords,
				keywords,
				turn_prohibitions,
				attached_to,
				copy_of,
				named,
			),
			cost,
		));
		// The wheel scrolled this card's text: from that line, as long as the pointer stays
		// on it. The face answers with the line it could start from.
		let from = if self.hover == Some(element.key) {
			self.text_scroll.line(*id)
		} else {
			0
		};
		if from == 0 {
			spent::draw(canvas, rect, board::CARD_RATIO, |upright| {
				painter.keyed(canvas, upright, 16.0, key, |canvas, upright| {
					paint::card_face(painter, canvas, upright, def, Some(view), size)
				});
			});
		} else {
			// Kept as a picture too, one a line, so it lands on the same pixels as the card
			// at rest. A picture drawn now says which line it could start from (none without
			// text); one kept already was drawn from this line.
			painter.text_from.set(from);
			painter.text_laid.set(false);
			let drawn = std::cell::Cell::new(false);
			let scrolled = arbiter_x_kit::cache::key_of((key, from));
			spent::draw(canvas, rect, board::CARD_RATIO, |upright| {
				painter.keyed(canvas, upright, 16.0, scrolled, |canvas, upright| {
					drawn.set(true);
					paint::card_face(painter, canvas, upright, def, Some(view), size)
				});
			});
			if drawn.get() {
				let line = if painter.text_laid.get() {
					painter.text_from.get()
				} else {
					0
				};
				self.text_scroll.reached(*id, line);
			}
			painter.text_from.set(0);
		}
		if ghost {
			canvas.restore();
		}
	}

	/// A board button. One accent: the main action; cancels are ghosts, the rest secondary.
	/// Some draw more than their label: a phone's End, the bar icons, a held End turn's fill,
	/// the window's Hide, rune payments, Undo and Redo.
	pub(super) fn draw_board_button(
		&self,
		canvas: &Canvas,
		key: Key,
		label: &str,
		primary: bool,
		rect: Rect,
		hovered: bool,
	) {
		let board = self.board.as_ref();
		let legal = |index: usize| board.and_then(|board| board.legal.get(index));
		let cancel = key == Key::BatchCancel
			|| matches!(key, Key::End(index) if matches!(legal(index), Some(Choice::CancelMove | Choice::CancelPlay)));
		let end_turn =
			matches!(key, Key::End(index) if matches!(legal(index), Some(Choice::EndTurn)));
		// A phone's End: the word and a turn's circle (it sweeps while held).
		let end_glyph = end_turn && label == "End";
		let style = match (key, primary) {
			_ if end_turn => Style::Stop,
			// Something waiting for you is the accent; the chain is a ghost.
			(Key::BarIcon(BarIcon::Question | BarIcon::React), _) => Style::Primary,
			(Key::BarIcon(_), _) => Style::Ghost,
			(_, true) => Style::Primary,
			_ if cancel => Style::Ghost,
			(Key::MoveClear | Key::Menu | Key::Tips | Key::Style | Key::Log, _) => Style::Ghost,
			(Key::Undo | Key::Redo | Key::History | Key::AskToggle, _) => Style::Ghost,
			_ => Style::Normal,
		};
		let ink = if style == Style::Primary {
			theme::on_accent()
		} else {
			theme::ink()
		};
		let pressed = self.pressed == Some(key) && hovered;
		let history = matches!(key, Key::Undo | Key::Redo);
		let disabled = match key {
			Key::Undo => !board.is_some_and(|board| board.can_undo),
			Key::Redo => !board.is_some_and(|board| board.can_redo),
			Key::History => !board.is_some_and(|board| board.can_undo || board.can_redo),
			_ => false,
		};
		// Recycling runes for Power: how many of each, with the domain's rune icon.
		let runes = match key {
			Key::Action(index) | Key::End(index) => {
				board.and_then(|board| match board.legal.get(index) {
					Some(Choice::PayPower { recycle, .. }) => {
						Some((rune_label(recycle), rune_counts(board, recycle)))
					}
					_ => None,
				})
			}
			_ => None,
		};
		ui::button(
			&self.painter,
			canvas,
			rect,
			if history || runes.is_some() || end_glyph || paint::has_symbols(label) {
				""
			} else {
				label
			},
			style,
			State {
				hover: hovered,
				pressed,
				disabled,
			},
		);
		// One answer among those of a question or of the tips.
		if matches!(key, Key::Action(_)) && style == Style::Normal && runes.is_none() {
			ui::answer_mark(canvas, rect, hovered);
		}
		if end_glyph {
			self.draw_end_glyph(canvas, label, rect);
		} else if paint::has_symbols(label) {
			let row = rect.with_inset((12.0, 0.0));
			self.painter
				.draw_symbols(canvas, label, row, theme::TYPE_BUTTON, ink, true);
		}
		if let Key::BarIcon(icon) = key {
			self.draw_bar_glyph(canvas, icon, rect, ink);
		}
		// A held End turn fills; full, the turn ends.
		if let Some(progress) = self.end_hold_progress(key) {
			canvas.save();
			canvas.clip_rrect(paint::rounded(rect, theme::RADIUS_BUTTON), None, true);
			canvas.draw_rect(
				Rect::from_xywh(rect.left, rect.top, rect.width() * progress, rect.height()),
				&paint::fill(paint::with_alpha(theme::ink(), 0.35)),
			);
			canvas.restore();
		}
		// The question window's Hide: an eye crossed out.
		if key == Key::AskToggle && label.is_empty() {
			ui::eye_icon(canvas, rect.center(), 20.0, theme::ink(), true);
		}
		if let Some((text, counts)) = &runes {
			self.draw_rune_payment(canvas, text, counts, rect, ink);
		}
		if history {
			self.draw_history_label(canvas, key == Key::Redo, label, rect, disabled);
		}
		if key == Key::Log {
			ui::list_icon(canvas, rect.center(), 18.0, ink);
		}
		if key == Key::History {
			let ink = if disabled {
				theme::ink_disabled()
			} else {
				theme::ink()
			};
			ui::clock_icon(canvas, rect.center(), 16.0, ink);
		}
	}

	/// A phone's End: the word, then a turn's circle, centered.
	pub(super) fn draw_end_glyph(&self, canvas: &Canvas, label: &str, rect: Rect) {
		let ink = theme::on_damage();
		let text_w = self
			.painter
			.width(label, theme::TYPE_BUTTON, crate::text::Face::Bold);
		let icon = 20.0;
		let total = text_w + 8.0 + icon;
		let left = rect.center_x() - total / 2.0;
		self.painter.draw(
			canvas,
			label,
			Rect::from_xywh(left, rect.top, text_w + 2.0, rect.height()),
			Look::new(theme::TYPE_BUTTON, ink).bold(),
		);
		paint::bar_icon(
			canvas,
			paint::BarGlyph::Turn(None),
			Point::new(left + text_w + 8.0 + icon / 2.0, rect.center_y()),
			icon,
			ink,
		);
	}

	/// An action bar icon's glyph: the eye of a hidden question or reveal, the chain with its count, the
	/// kind of reaction waiting.
	pub(super) fn draw_bar_glyph(&self, canvas: &Canvas, icon: BarIcon, rect: Rect, ink: Color) {
		let center = rect.center();
		match icon {
			BarIcon::Question | BarIcon::Reveal => {
				ui::eye_icon(canvas, center, 20.0, ink, false);
			}
			BarIcon::Chain => {
				paint::bar_icon(canvas, paint::BarGlyph::Chain, center, 20.0, ink);
				let count = self
					.board
					.as_ref()
					.map_or(0, |board| board.view.chain.len());
				let badge = Point::new(rect.right - 6.0, rect.top + 6.0);
				canvas.draw_circle(badge, 8.0, &paint::fill(theme::ink()));
				self.painter.draw(
					canvas,
					&count.to_string(),
					Rect::from_xywh(badge.x - 8.0, badge.y - 8.0, 16.0, 16.0),
					Look::new(theme::TEXT_XS, theme::ink_on_ivory())
						.bold()
						.center(),
				);
			}
			BarIcon::React => {
				self.react_ring(canvas, paint::rounded(rect, theme::RADIUS_BUTTON));
				let glyph = match &self.react {
					Some(react) if react.focus.is_some() => crate::cardkit::marks::AskIcon::Swords,
					Some(react) if react.ability => crate::cardkit::marks::AskIcon::Bolt,
					_ => crate::cardkit::marks::AskIcon::Play,
				};
				crate::cardkit::marks::ask_icon(canvas, glyph, center, 20.0, ink, theme::accent());
			}
			// A card with a play arrow, and how many: playable from outside your hand.
			BarIcon::Elsewhere => {
				crate::cardkit::marks::ask_icon(
					canvas,
					crate::cardkit::marks::AskIcon::Play,
					center,
					20.0,
					ink,
					theme::accent(),
				);
				let count = self.board.as_ref().map_or(0, |board| board.elsewhere);
				let badge = Point::new(rect.right - 6.0, rect.top + 6.0);
				canvas.draw_circle(badge, 8.0, &paint::fill(theme::accent()));
				self.painter.draw(
					canvas,
					&count.to_string(),
					Rect::from_xywh(badge.x - 8.0, badge.y - 8.0, 16.0, 16.0),
					Look::new(theme::TEXT_XS, theme::on_accent())
						.bold()
						.center(),
				);
			}
		}
	}

	/// A rune payment's button text: what is recycled on the left; on the right, how many
	/// runes of each of those domains you have and how many stay.
	pub(super) fn draw_rune_payment(
		&self,
		canvas: &Canvas,
		text: &str,
		counts: &str,
		rect: Rect,
		ink: Color,
	) {
		let painter = &self.painter;
		let size = theme::TYPE_BUTTON + 5.0;
		let right = painter.rules(counts, rect.width() * 0.5, size - 1.0, theme::ink_muted());
		let right_w = right.0.longest_line();
		painter.paint_rules(
			canvas,
			&right,
			Point::new(
				rect.right - 16.0 - right_w,
				rect.center_y() - right.0.height() / 2.0,
			),
		);
		let laid = painter.rules(text, rect.width() - right_w - 48.0, size, ink);
		painter.paint_rules(
			canvas,
			&laid,
			Point::new(rect.left + 16.0, rect.center_y() - laid.0.height() / 2.0),
		);
	}

	/// Undo and Redo: a curved arrow before the word, both centered (a narrow button shows the
	/// arrow alone).
	pub(super) fn draw_history_label(
		&self,
		canvas: &Canvas,
		redo: bool,
		label: &str,
		rect: Rect,
		disabled: bool,
	) {
		let ink = if disabled {
			theme::ink_disabled()
		} else {
			theme::ink()
		};
		let size = theme::TEXT_NOTE;
		let text_w = self
			.painter
			.width(label, theme::TYPE_BUTTON, crate::text::Face::Bold);
		let fits = size + 7.0 + text_w + 16.0 <= rect.width();
		let text_w = if fits { text_w } else { -7.0 };
		let left = rect.center_x() - (size + 7.0 + text_w) / 2.0;
		ui::history_arrow(
			canvas,
			Point::new(left + size / 2.0, rect.center_y()),
			size,
			ink,
			redo,
		);
		if fits {
			self.painter.draw(
				canvas,
				label,
				Rect::from_xywh(left + size + 7.0, rect.top, text_w + 4.0, rect.height()),
				Look::new(theme::TYPE_BUTTON, ink).bold(),
			);
		}
	}

	/// The corner radius of an element's mark: its own corners (a hand card's are rounder
	/// than a card's on the board, a place's are its mat's).
	pub(super) fn mark_radius(&self, element: &Element) -> f32 {
		let Some(board) = &self.board else {
			return crate::cardkit::sizes::RADIUS_CARD_SMALL;
		};
		if matches!(element.kind, Kind::Place { .. }) {
			crate::cardkit::sizes::RADIUS_MAT
		} else if !board.hand.contains(&element.key) {
			crate::cardkit::sizes::RADIUS_CARD_SMALL
		} else if board.layout.compact {
			crate::cardkit::sizes::RADIUS_CARD_SMALL + 2.0
		} else {
			crate::cardkit::sizes::RADIUS_CARD_HAND
		}
	}

	/// What marks an element: a mulligan pick's ring, a planned move's dashes and tag, the
	/// playable ring, or a glow under the pointer.
	pub(super) fn draw_element_mark(
		&self,
		canvas: &Canvas,
		element: &Element,
		rect: Rect,
		hovered: bool,
		board_compact: bool,
	) {
		let painter = &self.painter;
		let is_button = matches!(element.kind, Kind::Button { .. } | Kind::Panel { .. });
		if self
			.checked
			.iter()
			.any(|id| element.key == Key::Object(*id))
		{
			// Picked for the mulligan: an ivory ring (its chip above says "Recycle").
			ui::pick_ring(canvas, paint::rounded(rect, self.mark_radius(element)));
		} else if let Some(board) = &self.board
			&& let Key::Object(id) = element.key
			&& board.plan.iter().any(|(unit, _)| *unit == id)
		{
			// A planned move: the unit dashed in ivory with a "moving" tag; it moves on Confirm.
			canvas.draw_rrect(
				paint::rounded(
					rect.with_outset((3.0, 3.0)),
					crate::cardkit::sizes::RADIUS_CARD_SMALL + 3.0,
				),
				&ui::dashed(theme::ink(), 2.0),
			);
			let at = Point::new(rect.center_x(), rect.top - 9.0);
			ui::glass_chip_centered(painter, canvas, "moving", at, theme::ink(), 0.85);
		} else if element.actionable()
			&& !is_button
			&& !element.action.only_shows()
			// (A place already picked has its own mark: `mark_place`.)
			&& !matches!(element.kind, Kind::Place { .. }
				if !board_compact || self.place_picked(element.key))
		{
			// The playable ring: the accent, outside the card's edge.
			ui::act_ring(
				canvas,
				paint::rounded(rect, self.mark_radius(element)),
				hovered,
			);
		} else if hovered
			&& !is_button
			// (The piles light what a click opens themselves: `draw_piles`.)
			&& !matches!(element.kind, Kind::Piles(_))
			&& (element.action.only_shows()
				|| !matches!(element.kind, Kind::Place { .. } | Kind::Hero(_)))
		{
			// A plate or pile that only opens something glows only under the pointer: amber
			// means an answer.
			ui::hover_glow(
				canvas,
				paint::rounded(rect, crate::cardkit::sizes::RADIUS_CARD_SMALL),
			);
		}
	}
}
