//! The ask window: a question's header, its answers and the held card.

use super::*;
use crate::text::Look;

impl App {
	/// The question window's header layout for a window `width` wide.
	pub(super) fn ask_parts(
		&self,
		session: &Session,
		question: &crate::riftbound::app::Question,
		width: f32,
	) -> AskParts {
		let painter = &self.painter;
		let card = question
			.card
			.as_ref()
			.and_then(|card| session.pool.get(card))
			.cloned();
		let small = width < 500.0;
		let thumb_h = if small { 52.0 } else { 64.0 };
		let thumb_size = (thumb_h * board::CARD_RATIO, thumb_h);
		let badge_w = if small { 50.0 } else { 62.0 };
		let text_left = badge_w + card.as_ref().map_or(0.0, |_| thumb_size.0 + 12.0);
		// The Hide button stands at the top right: the text keeps clear of it.
		let text_w = width - text_left - 16.0 - 56.0;
		let size = theme::TYPE_BODY + if small { 0.0 } else { 1.0 };
		let asked = painter.link(&question.text);
		// A card being played: a line for its cost's object and for each target.
		let lines: Vec<_> = question
			.lines
			.iter()
			.map(|line| {
				let text = match &line.chosen {
					Some(chosen) => format!("{}: {chosen}", line.label),
					None => line.label.clone(),
				};
				let color = if line.now {
					theme::ink()
				} else if line.chosen.is_some() {
					theme::ink_muted()
				} else {
					paint::with_alpha(theme::ink_muted(), 0.6)
				};
				painter.card_rules(&text, text_w - LINE_GUTTER - LINE_PAD.0 * 2.0, size, color)
			})
			.collect();
		// The lines stand under the question, or in its place when they say it all.
		let text_h = if asked.is_empty() {
			0.0
		} else {
			painter
				.card_rules(&asked, text_w, size, theme::ink())
				.0
				.height()
				+ if lines.is_empty() { 0.0 } else { LINE_GAP }
		} + lines
			.iter()
			.map(|laid| laid.0.height().max(LINE_MIN) + LINE_PAD.1 * 2.0 + LINE_GAP)
			.sum::<f32>();
		// The source's own text: what the ability asked about says.
		let rules = card
			.as_ref()
			.filter(|_| question.rules)
			.and_then(|def| def.text.as_deref())
			.map(|text| painter.rules(text, text_w, size - 1.0, theme::ink_muted()));
		AskParts {
			card,
			thumb_size,
			text_left,
			text_w,
			text_h,
			rules,
			asked,
			lines,
		}
	}

	/// The height of the question window's header for a window `width` wide.
	pub(crate) fn ask_header_height(
		&self,
		session: &Session,
		question: &crate::riftbound::app::Question,
		width: f32,
	) -> f32 {
		let AskParts {
			card,
			thumb_size: thumb,
			text_h,
			rules,
			..
		} = self.ask_parts(session, question, width);
		let rules_h = rules.as_ref().map_or(0.0, |laid| laid.0.height() + 6.0);
		(text_h + rules_h + 44.0).max(if card.is_some() { thumb.1 + 16.0 } else { 70.0 })
	}

	/// The question window: a panel with the accent along its left edge; on top the kind of
	/// ask, the card it comes from, its name and the question; under it the answers and the
	/// buttons (board elements, drawn again here above everything).
	pub(super) fn draw_ask(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		question: Option<&crate::riftbound::app::Question>,
		ask: board::Ask,
	) {
		let painter = &self.painter;
		let window = ask.rect;
		ui::shadow(
			canvas,
			paint::rounded(window, theme::RADIUS_PANEL),
			16.0,
			8.0,
			0.6,
		);
		ui::panel(canvas, window, true);
		// A popup (nothing on the table answers): the reaction popup's look, its emblem on the
		// top edge; else the amber edge of a window over the table.
		if !ask.popup {
			canvas.save();
			canvas.clip_rrect(paint::rounded(window, theme::RADIUS_PANEL), None, true);
			canvas.draw_rect(
				Rect::from_xywh(window.left, window.top, 4.0, window.height()),
				&paint::fill(theme::accent()),
			);
			canvas.restore();
		}
		let banner = ask.header;
		let Some(question) = question else {
			painter.draw(
				canvas,
				if self.elsewhere_open {
					"Play from outside your hand"
				} else {
					"Also possible"
				},
				Rect::from_xywh(
					banner.left + 18.0,
					banner.top + 10.0,
					banner.width() - 110.0,
					26.0,
				),
				Look::new(theme::TYPE_TITLE, theme::ink()).display(),
			);
			self.draw_ask_elements(canvas, session, board, window);
			return;
		};
		let AskParts {
			card,
			thumb_size,
			text_left,
			text_w,
			text_h,
			rules,
			asked,
			lines,
		} = self.ask_parts(session, question, banner.width());
		let small = banner.width() < 500.0;
		// A popup's icon is its emblem: the text starts where the inline icon was.
		let text_left = if ask.popup {
			text_left - if small { 30.0 } else { 42.0 }
		} else {
			text_left
		};
		// The kind of ask, as an icon on a disc (a popup's on its top edge), then the card it
		// comes from.
		if ask.popup {
			crate::cardkit::marks::ask_badge(
				canvas,
				icon_of(question.verb),
				Point::new(window.center_x(), window.top),
				if small {
					EMBLEM_RADIUS * 0.8
				} else {
					EMBLEM_RADIUS
				},
			);
		} else {
			crate::cardkit::marks::ask_badge(
				canvas,
				icon_of(question.verb),
				Point::new(
					banner.left + if small { 27.0 } else { 34.0 },
					banner.top + banner.height().min(80.0) / 2.0,
				),
				if small { 14.0 } else { 17.0 },
			);
		}
		if let Some(def) = &card {
			let thumb = Rect::from_xywh(
				banner.left + text_left - thumb_size.0 - 12.0,
				banner.top + 8.0,
				thumb_size.0,
				thumb_size.1,
			);
			paint::card_face(painter, canvas, thumb, def, None, CardSize::Small);
		}
		let left = banner.left + text_left;
		let title = match &card {
			Some(def) => def.name.clone(),
			None => match question.verb {
				"Discard" => "Discard".to_string(),
				"Recycle" => "Mulligan".to_string(),
				"Resolve" => "Your triggers".to_string(),
				"Damage" => "Assign combat damage".to_string(),
				"Fight" => "Choose a fight".to_string(),
				"Take" => "Pick a card".to_string(),
				"Pay" => "Pay the cost".to_string(),
				other => other.to_string(),
			},
		};
		// The label "WAITING FOR YOU" goes when the window is narrow: the title needs the room.
		let title_left = if small || ask.popup {
			left
		} else {
			painter.label(
				canvas,
				"WAITING FOR YOU",
				left,
				banner.top + 18.0,
				theme::TYPE_LABEL,
				theme::accent(),
			);
			left + painter.label_width("WAITING FOR YOU", theme::TYPE_LABEL) + 10.0
		};
		painter.draw(
			canvas,
			&title,
			Rect::from_xywh(
				title_left,
				banner.top + 6.0,
				banner.right - title_left - 66.0,
				22.0,
			),
			Look::new(theme::TYPE_TITLE, theme::ink()).display(),
		);
		let size = theme::TYPE_BODY + if small { 0.0 } else { 1.0 };
		// Laid as rules text: a keyword it names is its tag, a cost its icons.
		let mut top = banner.top + 32.0;
		if !asked.is_empty() {
			let asked = painter.card_rules(&asked, text_w, size, theme::ink());
			painter.paint_rules(canvas, &asked, Point::new(left, top));
			if !lines.is_empty() {
				top += asked.0.height() + LINE_GAP;
			}
		}
		// The lines of a card being played: the one asked now carries the accent, a filled
		// one its card; a click on a filled one asks it again.
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		for (line, laid) in question.lines.iter().zip(&lines) {
			let tall = laid.0.height().max(LINE_MIN) + LINE_PAD.1 * 2.0;
			// Its own small panel: the whole of a filled one takes the click.
			let row = Rect::from_xywh(left, top, text_w, tall);
			let shape = paint::rounded(row, theme::RADIUS_BUTTON_SMALL);
			let hover = line
				.mark
				.is_some_and(|mark| kit.spot(row, pause::Panel::AskLine(mark)).hover);
			if hover || line.now {
				canvas.draw_rrect(shape, &paint::fill(theme::hover_fill()));
			}
			canvas.draw_rrect(
				shape,
				&if line.now {
					paint::stroke(theme::accent(), 1.2)
				} else {
					paint::stroke(theme::line_soft(), theme::LINE_HAIR_W)
				},
			);
			let dot = Point::new(row.left + LINE_PAD.0 + 4.0, row.center_y());
			if line.now {
				canvas.draw_circle(dot, 3.5, &paint::fill(theme::accent()));
			} else if line.chosen.is_some() {
				canvas.draw_circle(dot, 2.6, &paint::fill(theme::ink_muted()));
			} else {
				canvas.draw_circle(dot, 2.4, &paint::stroke(theme::ink_muted(), 1.0));
			}
			painter.paint_rules(
				canvas,
				laid,
				Point::new(
					row.left + LINE_PAD.0 + LINE_GUTTER,
					row.center_y() - laid.0.height() / 2.0,
				),
			);
			top += tall + LINE_GAP;
		}
		if let Some(laid) = &rules {
			painter.paint_rules(canvas, laid, Point::new(left, banner.top + 38.0 + text_h));
		}
		if let (Some(field), Some(search)) = (ask.search, &self.ask_search) {
			kit.field(field, &search.text, "Search", pause::Panel::AskSearch);
		}
		self.draw_ask_elements(canvas, session, board, window);
	}

	/// The question window's answers and buttons, over its panel.
	pub(super) fn draw_ask_elements(
		&self,
		canvas: &Canvas,
		session: &Session,
		board: &Board,
		window: Rect,
	) {
		for element in board.elements.iter().filter(|element| element.in_ask()) {
			let hovered = self.hover == Some(element.key);
			if element.listed() {
				self.draw_listed(canvas, session, board, element, hovered);
			} else if window.contains(element.rect.center()) {
				self.draw_element(canvas, session, element, element.rect, hovered);
			}
		}
		self.draw_list_edges(canvas, board);
	}

	/// The held card, where it can go, and what dropping it there does.
	pub(super) fn draw_drag(&self, canvas: &Canvas, session: &Session) {
		let Some(drag) = self.drag.as_ref().filter(|drag| drag.active) else {
			return;
		};
		let painter = &self.painter;
		let def = session.pool.get(&drag.card);
		drag.draw_drops(canvas);
		if let Some(def) = def {
			drag.draw_ghost(canvas, |canvas, ghost| {
				paint::card_face(painter, canvas, ghost, def, None, CardSize::Small);
			});
		}
		drag.draw_card(canvas, |canvas, rect| match def {
			Some(def) => paint::card_face(painter, canvas, rect, def, None, CardSize::Small),
			None => paint::card_back(canvas, rect),
		});
		// What the drop does, next to the pointer, once over a place (the highlights already
		// show where it can go).
		drag.draw_label(painter, canvas, self.width, |target| {
			match (target.what.toggle, target.what.items.len()) {
				(Some(card), _) if self.checked.contains(&card) => "Keep".to_string(),
				(Some(_), _) => "Recycle".to_string(),
				(None, 1) => target.what.items[0].label.clone(),
				(None, count) => format!("{count} ways"),
			}
		});
	}
}

/// A line of a card being played, in the question window: the room of its mark, its text's
/// least height, the gap under it and the padding of its panel.
const LINE_GUTTER: f32 = 14.0;
const LINE_MIN: f32 = 18.0;
const LINE_GAP: f32 = 5.0;
const LINE_PAD: (f32, f32) = (9.0, 5.0);

/// The icon of a question's verb (`Question::verb`).
fn icon_of(verb: &str) -> crate::cardkit::marks::AskIcon {
	use crate::cardkit::marks::AskIcon;
	match verb {
		"Target" => AskIcon::Target,
		"Here" => AskIcon::Place,
		"Discard" => AskIcon::Discard,
		"Take" => AskIcon::Take,
		"Resolve" => AskIcon::Bolt,
		"Damage" => AskIcon::Damage,
		"Fight" => AskIcon::Swords,
		"Pay" => AskIcon::Pay,
		_ => AskIcon::Choice,
	}
}
