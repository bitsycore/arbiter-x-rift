//! The react popup, help and the log.

use super::*;
use crate::riftbound::session::{LogKind, LogLine};
use crate::text::Look;
use arbiter_x_kernel::CardId;
use arbiter_x_kit_card::log;

/// How a line of the log is drawn: points, wins, deaths and fights carry a mark in the gutter,
/// your lines a filled dot, theirs an outlined one; bookkeeping is smaller and dimmer.
fn log_line(line: &LogLine) -> log::Line<'_> {
	let mine = line.mine == Some(true);
	let (kind, mark, ink) = match line.kind {
		LogKind::Turn => {
			let color = if mine {
				theme::ink()
			} else {
				theme::ink_muted()
			};
			let filled = mine;
			(log::Kind::Turn { color, filled }, log::Mark::None, None)
		}
		LogKind::Detail => (log::Kind::Detail, log::Mark::None, None),
		LogKind::Win => (log::Kind::Win, log::Mark::Diamond(theme::accent()), None),
		LogKind::Score => {
			let gold = theme::accent();
			(log::Kind::Strong, log::Mark::Diamond(gold), Some(gold))
		}
		LogKind::Fight => (log::Kind::Strong, log::Mark::Blades(theme::ink()), None),
		LogKind::Kill => {
			let mark = log::Mark::Cross(theme::damage());
			(log::Kind::Plain, mark, Some(theme::ink()))
		}
		LogKind::Undo => {
			let ink = theme::ink();
			(log::Kind::Plain, log::Mark::Back(ink), Some(ink))
		}
		LogKind::Normal => {
			let mark = match line.mine {
				Some(true) => log::Mark::Dot(theme::ink()),
				Some(false) => log::Mark::Ring(theme::ink_muted()),
				None => log::Mark::None,
			};
			(log::Kind::Plain, mark, None)
		}
	};
	log::Line {
		text: &line.text,
		links: &line.links,
		kind,
		mark,
		ink,
	}
}

impl App {
	/// The react popup and its two buttons: in the middle of the table, whatever is under it,
	/// or where the player moved it, never off the screen.
	pub fn react_rects(&self) -> (Rect, Rect, Rect) {
		const EDGE: f32 = 8.0;
		let (moved, extra) = self
			.react
			.as_ref()
			.map_or((Point::default(), 0.0), |react| (react.moved, react.extra));
		let width = self.react_width();
		let height = 200.0 + extra;
		let place = self.react_home() + moved;
		let above = EDGE + EMBLEM_ROOM + EMBLEM_RADIUS;
		let left = place.x.min(self.width - EDGE - width).max(EDGE);
		let top = place.y.min(self.height - EDGE - height).max(above);
		let panel = Rect::from_xywh(left, top, width, height);
		let button = ((width - 170.0 - 30.0) / 2.0).min(160.0);
		let react = Rect::from_xywh(panel.left + 170.0, panel.bottom - 64.0, button, 44.0);
		let pass = Rect::from_xywh(react.right + 10.0, panel.bottom - 64.0, button, 44.0);
		(panel, react, pass)
	}

	fn react_width(&self) -> f32 {
		520.0f32.min(self.layout().play.width() - 16.0)
	}

	/// The react popup's top left corner in the middle of the table.
	pub(in crate::riftbound::app) fn react_home(&self) -> Point {
		let layout = self.layout();
		let top = if layout.compact {
			layout.middle - 100.0
		} else {
			300.0
		};
		Point::new(layout.play.center_x() - self.react_width() / 2.0, top)
	}

	pub(super) fn draw_react(&self, canvas: &Canvas, session: &Session) {
		let (Some(react), Some(limit)) = (&self.react, self.react_time) else {
			return;
		};
		if react.hidden {
			return;
		}
		let painter = &self.painter;
		let (panel, react_button, pass_button) = self.react_rects();
		// The panel grows upward to seat the emblem on its top edge; the content stays put.
		let frame = Rect::from_ltrb(
			panel.left,
			panel.top - EMBLEM_ROOM,
			panel.right,
			panel.bottom,
		);
		ui::panel(canvas, frame, true);
		let card = Rect::from_xywh(panel.left + 18.0, panel.top + 18.0, 118.0, 164.0);
		if let Some((yours, theirs)) = react.sides {
			// A showdown is no card's effect: crossed swords and each side's Might, not the
			// battlefield's card.
			let tile = Rect::from_xywh(panel.left + 18.0, panel.top + 18.0, 134.0, 164.0);
			let shape = paint::rounded(tile, crate::cardkit::sizes::RADIUS_MAT);
			canvas.draw_rrect(shape, &paint::fill(theme::line_hair()));
			canvas.draw_rrect(shape, &paint::stroke(theme::line_soft(), 1.0));
			crate::cardkit::marks::crossed_swords(
				canvas,
				Point::new(tile.center_x(), tile.top + 62.0),
				84.0,
				theme::ink(),
				theme::panel(),
			);
			let half = tile.width() / 2.0;
			for (index, (might, who)) in [(yours, "YOU"), (theirs, "THEM")].iter().enumerate() {
				let column = Rect::from_xywh(
					tile.left + half * index as f32,
					tile.top + 108.0,
					half,
					28.0,
				);
				painter.draw(
					canvas,
					&might.to_string(),
					column,
					Look::new(theme::TYPE_TITLE, theme::ink())
						.display()
						.center(),
				);
				painter.draw(
					canvas,
					who,
					Rect::from_xywh(column.left, column.bottom, half, 16.0),
					Look::new(theme::TEXT_S, theme::ink_muted()).bold().center(),
				);
			}
		} else if let Some(def) = session.pool.get(&react.card) {
			paint::card_face(painter, canvas, card, def, None, CardSize::Small);
		}
		let name = session
			.pool
			.get(&react.card)
			.map_or("something", |def| def.name.as_str());
		let (what, ask) = if react.focus.is_some() {
			(format!("Showdown · {name}"), "Your Focus")
		} else if react.yours {
			(format!("You → {name}"), "Add to it?")
		} else if react.ability {
			(format!("{name} triggers"), "React?")
		} else {
			(
				format!("{} → {name}", crate::riftbound::session::opponent()),
				"React?",
			)
		};
		let text_left = panel.left + 170.0;
		// What kind of ask it is: an emblem on the panel's top edge, half in and half out.
		let icon = if react.focus.is_some() {
			crate::cardkit::marks::AskIcon::Swords
		} else if react.ability {
			crate::cardkit::marks::AskIcon::Bolt
		} else {
			crate::cardkit::marks::AskIcon::Play
		};
		let emblem = Point::new(frame.center_x(), frame.top);
		let around = Rect::from_xywh(
			emblem.x - EMBLEM_RADIUS,
			emblem.y - EMBLEM_RADIUS,
			EMBLEM_RADIUS * 2.0,
			EMBLEM_RADIUS * 2.0,
		);
		self.react_ring(canvas, paint::rounded(around, EMBLEM_RADIUS));
		crate::cardkit::marks::ask_badge(canvas, icon, emblem, EMBLEM_RADIUS);
		// Whose item it is: an ivory pill for yours, an outlined one for the opponent's.
		let mut owner_w = 0.0;
		if react.focus.is_none() {
			let owner = if react.yours {
				"YOURS".to_string()
			} else {
				crate::riftbound::session::opponent().to_uppercase()
			};
			owner_w =
				(painter.width(&owner, theme::TEXT_S, crate::text::Face::Bold) + 22.0).min(150.0);
			let pill = Rect::from_xywh(
				panel.right - 18.0 - owner_w,
				panel.top + 22.0,
				owner_w,
				24.0,
			);
			ui::chip(painter, canvas, pill, &owner, react.yours, false, None);
		}
		let what_left = text_left;
		painter.draw(
			canvas,
			&what,
			Rect::from_xywh(
				what_left,
				panel.top + 22.0,
				panel.right - what_left - 28.0 - owner_w,
				26.0,
			),
			Look::new(theme::TEXT_STRONG, theme::ink_muted()),
		);
		painter.draw(
			canvas,
			ask,
			Rect::from_xywh(
				text_left,
				panel.top + 52.0,
				panel.right - text_left - 16.0,
				34.0,
			),
			Look::new(theme::TYPE_DISPLAY * 0.8, theme::ink()).display(),
		);
		// What the item does, in a few lines.
		if let Some(effect) = &react.effect {
			let room = Rect::from_xywh(
				text_left,
				panel.top + 90.0,
				panel.right - text_left - 20.0,
				react.extra,
			);
			canvas.save();
			canvas.clip_rect(room, None, None);
			// As rules text: "3 Might" is the number and the icon.
			let laid = painter.card_rules(
				&painter.link(effect),
				room.width(),
				theme::TEXT_NOTE,
				theme::ink_muted(),
			);
			painter.paint_rules(canvas, &laid, Point::new(room.left, room.top));
			canvas.restore();
		}
		// Waiting: no countdown, a line says what you can do; else the time left runs out.
		let bar = Rect::from_xywh(
			text_left,
			panel.top + 98.0 + react.extra,
			panel.right - text_left - 20.0,
			8.0,
		);
		let left = limit.saturating_sub(react.since.elapsed());
		if react.waiting {
			painter.draw(
				canvas,
				"Drag a card, or pass",
				Rect::from_xywh(bar.left, bar.top - 8.0, bar.width(), 24.0),
				Look::new(theme::TEXT_NOTE, theme::ink_muted()),
			);
		} else {
			let share = left.as_secs_f32() / limit.as_secs_f32();
			canvas.draw_rrect(paint::rounded(bar, 2.0), &paint::fill(theme::line_hair()));
			canvas.draw_rrect(
				paint::rounded(
					Rect::from_xywh(bar.left, bar.top, bar.width() * share, bar.height()),
					2.0,
				),
				&paint::fill(theme::ink_muted()),
			);
		}
		let pass = if react.waiting {
			"Pass".to_string()
		} else {
			format!("Pass ({:.0})", left.as_secs_f32().ceil())
		};
		// A card held over the popup lights nothing on it.
		let unlit = Unlit(&self.panels);
		let host: &dyn arbiter_x_kit::input::Host<pause::Panel> = if self.drag.is_some() {
			&unlit
		} else {
			&self.panels
		};
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, host, self.frame);
		let hit = pause::Panel::React;
		kit.pointed(frame, hit(ReactHit::Popup));
		kit.button(
			react_button,
			if react.waiting { "Minimize" } else { "Wait" },
			Style::Normal,
			hit(ReactHit::Wait),
		);
		kit.button(pass_button, &pass, Style::Primary, hit(ReactHit::Pass));
	}

	/// The reaction popup just minimized: its panel shrinks into its icon, so the eye follows
	/// where it went.
	pub(super) fn draw_react_fly(&self, canvas: &Canvas, board: &Board) {
		let Some((from, since)) = self.react_fly else {
			return;
		};
		let elapsed = since.elapsed();
		let Some(icon) = board.element(Key::BarIcon(board::BarIcon::React)) else {
			return;
		};
		if elapsed >= crate::riftbound::app::REACT_FLY {
			return;
		}
		let t = elapsed.as_secs_f32() / crate::riftbound::app::REACT_FLY.as_secs_f32();
		let eased = 1.0 - (1.0 - t).powi(3);
		let to = board.shown_rect(icon, self.list.offset());
		let mix = |a: f32, b: f32| a + (b - a) * eased;
		let rect = Rect::from_ltrb(
			mix(from.left, to.left),
			mix(from.top, to.top),
			mix(from.right, to.right),
			mix(from.bottom, to.bottom),
		);
		let shape = paint::rounded(rect, theme::RADIUS_PANEL.min(rect.height() / 2.0));
		let alpha = 1.0 - eased * 0.5;
		canvas.draw_rrect(
			shape,
			&paint::fill(paint::with_alpha(theme::panel(), alpha)),
		);
		canvas.draw_rrect(
			shape,
			&paint::stroke(paint::with_alpha(theme::ink_muted(), alpha), 1.5),
		);
	}

	/// The rows of the open popup (tests press them).
	#[cfg(test)]
	pub fn popup_rows(&self, popup: &Popup) -> Vec<Rect> {
		popup.rows(self.width, self.height).collect()
	}

	pub(super) fn draw_log(&self, canvas: &Canvas, session: &Session, board: &Board, area: Rect) {
		let painter = &self.painter;
		let mut top = area.top;
		if board.layout.compact && !board.view.chain.is_empty() {
			painter.draw_at(
				canvas,
				"Chain (top resolves first)",
				area.left,
				top + 14.0,
				Look::new(theme::TEXT_NOTE, theme::ink_muted()).bold(),
			);
			top += 20.0;
			for item in board.view.chain.iter().rev() {
				let name = session
					.pool
					.get(&item.card)
					.map_or("?", |def| def.name.as_str());
				let color = if item.controller == me() {
					theme::ink()
				} else {
					theme::ink_muted()
				};
				let text = format!(
					"{}{name}{}",
					if item.ability { "ability: " } else { "" },
					chain_aims(session, item, true)
						.map_or_else(String::new, |aims| format!(" {aims}"))
				);
				painter.draw(
					canvas,
					&text,
					Rect::from_xywh(area.left, top, area.width(), 18.0),
					Look::new(theme::TEXT_NOTE, color),
				);
				top += 18.0;
			}
			top += 8.0;
		}
		let header = if self.log.moved() {
			"Log (scrolled back)"
		} else {
			"Log"
		};
		painter.label(
			canvas,
			header,
			area.left,
			top + 12.0,
			theme::TYPE_LABEL,
			theme::ink_label(),
		);
		top += 20.0;
		let lines = &session.log;
		let rows: Vec<log::Line> = lines.iter().map(log_line).collect();
		let width = area.width() - 10.0;
		let heights = self.log_heights.of(painter, &rows, width);
		let content = heights.iter().sum::<f32>();
		// Kept at the newest line; a drag or the wheel goes back.
		let view = Rect::from_ltrb(area.left, top, area.right, area.bottom.max(top));
		self.log.set_extent(view, content);
		let offset = self.log.offset();
		let kit = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		self.log.begin(canvas);
		let mut y = top;
		let small = |rect: Rect, card: &str| {
			if let Some(def) = session.pool.get(&CardId::new(card)) {
				painter.link_card(canvas, rect, def);
			}
		};
		let thumb = log::Thumb {
			ratio: crate::riftbound::board::CARD_RATIO,
			draw: &small,
		};
		for (index, (row, tall)) in rows.iter().zip(heights).enumerate() {
			let rect = Rect::from_xywh(area.left, y, width, tall);
			y += tall;
			if rect.bottom < top + offset || rect.top > view.bottom + offset {
				continue;
			}
			let lit = if self.log_hover == Some(index) && lines[index].card.is_some() {
				log::Lit::Pointed
			} else if index + 1 == lines.len() {
				log::Lit::New
			} else {
				log::Lit::No
			};
			log::draw(painter, canvas, row, rect, lit, &thumb, |name, card| {
				if let Some(seen) = self.log.visible(name) {
					let mut shown = self.shown_cards.borrow_mut();
					shown.push((seen, CardId::new(card)));
				}
			});
			if !matches!(row.kind, log::Kind::Turn { .. })
				&& let Some(seen) = self.log.visible(rect)
			{
				kit.pointed(seen, pause::Panel::Log(index));
			}
		}
		self.log
			.end(canvas, area.right - 4.0, &crate::theme::scroll());
	}
}
