//! The room of an online game, a screen of its own: the two players' seats face to face
//! (yours opens the deck picker, theirs shows the deck they bring), and on a panel the
//! room's code, the match (the host's to set), what was said, a line to say, and Start for
//! the host. Back leaves the room (the host's closes).

use super::decks::{DeckFace, deck_box, deck_face};
use super::setup::SLOT_RATIO;
use super::*;
use crate::text::Look;
use arbiter_x_kit::layout::{Anchor, Area, Cut};
use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::rooms;
use arbiter_x_play::rooms::Act;

impl Front {
	pub(super) fn draw_lobby(
		&self,
		canvas: &Canvas,
		painter: &Painter,
		catalog: &Catalog,
		lobby: &Lobby,
	) {
		let ui = self.ui(canvas, painter);
		let (w, h) = (self.width, self.height());
		let compact = self.upright();
		let named = !lobby.room.is_empty();
		// A phone's bar is short: the room's name goes on the panel there.
		self.top_bar(
			canvas,
			painter,
			if named && !compact {
				&lobby.room
			} else {
				"Room"
			},
		);
		// The panel under the seats on a phone, beside them elsewhere.
		let (seats, side) = if compact {
			let mut column = Cut::column(Rect::from_wh(w, h).pad(8.0), 8.0);
			let side = column.take_end((h * 0.52).max(350.0).min(h - 250.0));
			(
				Rect::from_ltrb(12.0, 84.0, w - 12.0, column.rest().bottom),
				side,
			)
		} else {
			let mut row = Cut::row(Rect::from_ltrb(30.0, 96.0, w - 24.0, h - 30.0), 30.0);
			let side = row.take_end(420.0);
			(row.rest(), side)
		};
		self.lobby_seats(&ui, painter, catalog, lobby, (seats, compact));
		ui::panel(canvas, side, true);
		let margin = if compact { 14.0 } else { theme::PAD_PANEL };
		let mut column = Cut::column(side.pad_xy(margin, 14.0), theme::GAP_M);
		if named && compact {
			ui.text(
				column.take(26.0),
				&lobby.room,
				Look::new(theme::TEXT_HEADING, theme::ink()).display(),
			);
		}
		self.lobby_settings(&ui, lobby, &mut column);
		let talk = rooms::Talk {
			host: lobby.host,
			them: lobby.other.as_ref().map(|other| other.name.as_str()),
			chat: &lobby.chat,
			line: &self.desk.line,
		};
		let start_h = if compact { 52.0 } else { 64.0 };
		rooms::talk(&ui, column.rest(), &talk, start_h, Hit::of);
	}

	/// The two seats face to face: yours with your deck (a click opens the picker), theirs
	/// with the deck they bring, or a place that waits.
	fn lobby_seats(
		&self,
		ui: &Ui<Hit>,
		painter: &Painter,
		catalog: &Catalog,
		lobby: &Lobby,
		(area, compact): (Rect, bool),
	) {
		let canvas = ui.canvas;
		let under = if compact { 0.0 } else { 52.0 };
		let inner = Rect::from_ltrb(area.left, area.top + 40.0, area.right, area.bottom - under);
		let gap = (inner.width() * 0.16).min(150.0);
		let width = ((inner.width() - gap) / 2.0)
			.min(if compact { 170.0 } else { 280.0 })
			.min(inner.height() / SLOT_RATIO);
		let height = width * SLOT_RATIO;
		let left = inner.center_x() - (width * 2.0 + gap) / 2.0;
		let top = inner.center_y() - height / 2.0;
		let yours = Rect::from_xywh(left, top, width, height);
		let theirs = Rect::from_xywh(left + width + gap, top, width, height);
		let me = self.settings.nickname.trim();
		let me = if me.is_empty() { "You" } else { me };
		let them = lobby.other.as_ref().map_or("", |other| other.name.as_str());
		// Who hosts is said by its seat.
		let titles = if lobby.host {
			(format!("{me} · host"), them.to_string())
		} else {
			(me.to_string(), format!("{them} · host"))
		};
		for (rect, title, lit) in [(yours, &titles.0, true), (theirs, &titles.1, false)] {
			painter.draw(
				canvas,
				title,
				Rect::from_xywh(rect.left - 30.0, rect.top - 32.0, rect.width() + 60.0, 22.0),
				Look::new(
					theme::TEXT_SUBHEAD,
					if lit {
						theme::ink()
					} else {
						theme::ink_muted()
					},
				)
				.bold()
				.center(),
			);
		}
		let pick = Hit::PickYours(true);
		let hover = ui.over(&pick);
		match self.yours {
			Some(index) => deck_box(canvas, painter, catalog, yours, index, false, hover),
			None => self.lobby_empty(canvas, painter, yours, "Choose your deck"),
		}
		ui.spot(yours, pick.clone());
		if !compact {
			let below = Rect::from_xywh(yours.left, yours.bottom + 14.0, yours.width(), 32.0);
			ui.chip(
				below.place((112.0, 32.0), Anchor::Middle, Anchor::Start),
				"Change…",
				false,
				Some(theme::line_soft()),
				pick,
			);
		}
		self.versus(canvas, painter, yours, theirs);
		match &lobby.other {
			Some(other) => {
				let face = DeckFace {
					label: if other.deck.is_empty() {
						"Deck"
					} else {
						&other.deck
					},
					legend: other.face.as_ref(),
					origin: None,
					playable: true,
					unfinished: 0,
					banned: false,
				};
				deck_face(canvas, painter, catalog, theirs, &face, (false, false));
			}
			None => self.lobby_empty(
				canvas,
				painter,
				theirs,
				if lobby.code.is_empty() {
					"Reaching the server…"
				} else {
					"Waiting for a player…"
				},
			),
		}
	}

	/// A seat with no deck in it yet.
	fn lobby_empty(&self, canvas: &Canvas, painter: &Painter, rect: Rect, text: &str) {
		ui::well(canvas, rect);
		painter.draw(
			canvas,
			"?",
			rect.with_offset((0.0, -rect.height() * 0.07)),
			Look::new(theme::TEXT_PLACEHOLDER, theme::line_soft())
				.bold()
				.center(),
		);
		painter.draw(
			canvas,
			text,
			rect.with_offset((0.0, rect.height() * 0.25)),
			Look::new(
				if rect.width() < 200.0 {
					theme::TYPE_BODY
				} else {
					theme::TEXT_SUBHEAD
				},
				theme::ink_muted(),
			)
			.bold()
			.center(),
		);
	}

	/// The room's settings down the panel: the code to give (the host's), the match and the ban
	/// list (the host sets them, the guest reads them). A new setting of a room is a group here.
	fn lobby_settings(&self, ui: &Ui<Hit>, lobby: &Lobby, column: &mut Cut) {
		if lobby.host {
			rooms::code_row(ui, column.take(36.0), &lobby.code, Hit::Room(Act::Copy));
		}
		ui.caption(column.gap(theme::GAP_XS).take(18.0), "Match");
		let row = column.gap(theme::GAP_M).take(34.0);
		if lobby.host {
			ui.segments(row, self.formats());
		} else {
			ui.text(
				row,
				if lobby.terms.best_of == 3 {
					"Best of 3"
				} else {
					"Best of 1"
				},
				Look::new(theme::TEXT_STRONG, theme::ink()).bold(),
			);
		}
		ui.caption(column.gap(theme::GAP_XS).take(18.0), "Ban list");
		let row = column.gap(theme::GAP_M).take(34.0);
		if lobby.host {
			ui.segments(row, self.ban_lists());
		} else {
			ui.text(
				row,
				if lobby.terms.ban_list { "On" } else { "Off" },
				Look::new(theme::TEXT_STRONG, theme::ink()).bold(),
			);
		}
	}
}
