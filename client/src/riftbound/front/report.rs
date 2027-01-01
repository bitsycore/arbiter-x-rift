//! The bug report's page: what happened, in the player's words, and the game it is about (the
//! one on the table is chosen already), sent to the server of online games.

use super::*;
use crate::riftbound::history::GameRecord;
use arbiter_x_kit::layout::Area;
use arbiter_x_kit_card::report::{self, Hits, Row};

impl Front {
	pub(super) fn draw_report(&self, canvas: &Canvas, painter: &Painter) {
		let ui = self.ui(canvas, painter);
		ui.top_bar(self.screen(), "Report a bug", Hit::Back);
		let width = 860.0_f32.min(self.width - if self.upright() { 20.0 } else { 80.0 });
		let panel = self.screen().trim(0.0, 96.0, 0.0, 34.0).middle_strip(width);
		let hits = Hits {
			words: Hit::Field(Field::Report),
			send: Hit::ReportSend,
			list: Hit::List,
		};
		let row = |record: &GameRecord| {
			let when = record.when(crate::platform::utc_offset(record.finished));
			Row {
				title: Self::decks_line(record),
				detail: format!("Turn {} · {} · {when}", record.turns, record.bot),
				result: record.result().into(),
			}
		};
		let narrow = self.phone();
		report::draw(
			&ui,
			panel,
			narrow,
			&self.report,
			hits,
			row,
			Hit::ReportAbout,
		);
	}
}
