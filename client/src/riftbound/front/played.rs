//! The history page: the unfinished games (saved, or left for another one) to take up, then
//! the finished games to watch again.

use super::*;
use crate::cardkit::records::{self, Act, Row};
use crate::riftbound::history::GameRecord;
use arbiter_x_kit::layout::Area;

impl Front {
	/// The History page: the saved games first (Resume, Remove), then every finished game,
	/// newest first, as a row with its result, decks, length and date (Statistics, Watch,
	/// Export, Remove).
	pub(super) fn draw_history(&self, canvas: &Canvas, painter: &Painter) {
		let ui = self.ui(canvas, painter);
		let bar = ui.top_bar(self.screen(), "History", Hit::Back);
		let compact = self.upright();
		// A game exported elsewhere comes in from the clipboard (or a file dropped here).
		let import = if compact {
			bar.trim(0.0, 2.0, -12.0, 4.0).right_strip(86.0)
		} else {
			bar.right_strip(130.0)
		};
		ui.button(import, "Import", Style::Normal, Hit::ImportGame);
		let width = 960.0_f32.min(self.width - if compact { 20.0 } else { 80.0 });
		let panel = self.screen().trim(0.0, 96.0, 0.0, 34.0).middle_strip(width);
		ui::panel(canvas, panel, false);
		let saves = (0..self.saves.len()).map(|index| self.save_row(index));
		let games = (0..self.history.len()).map(|index| self.game_row(index));
		let rows: Vec<Row<Hit>> = saves.chain(games).collect();
		if rows.is_empty() {
			// Nothing kept yet: say so in the middle, with the way to a first game.
			ui.empty(
				panel,
				"No game yet",
				"A game you finish, save or leave is kept here.",
				Some(("Play a game", Hit::Go(Page::Play))),
			);
			return;
		}
		records::draw(&ui, Hit::List, panel, self.phone(), &rows);
	}

	/// "Mira against Anton".
	pub(super) fn decks_line(record: &GameRecord) -> String {
		format!("{} against {}", record.deck_names[0], record.deck_names[1])
	}

	/// A finished game: its result, Watch (the whole row), Statistics, Export and Remove.
	pub(crate) fn game_row(&self, index: usize) -> Row<Hit> {
		let record = &self.history[index].record;
		let color = match record.won {
			Some(true) => theme::good(),
			Some(false) => theme::damage(),
			None => theme::ink_muted(),
		};
		let mut detail = format!(
			"{} · {} · {}",
			plural(record.turns, "turn"),
			record.bot,
			record.when(crate::platform::utc_offset(record.finished))
		);
		if let Some(line) = record.match_line() {
			detail = format!("{line} · {detail}");
		}
		let export = Hit::ExportGame {
			saved: false,
			index,
		};
		Row {
			title: Self::decks_line(record),
			detail,
			mark: (
				record.result().to_string(),
				format!("{} · {}", record.points[0], record.points[1]),
			),
			color,
			// A phone's row opens its numbers, where Watch is too.
			hit: if self.phone() {
				Hit::Game(index)
			} else {
				Hit::Watch(index)
			},
			main: "Watch",
			acts: vec![
				Act::new("Statistics", None, Hit::Game(index)).wide(100.0),
				Act::new("Export", Some("↑"), export),
				Act::new("Remove", Some("✕"), Hit::DeleteGame(index)),
			],
		}
	}

	/// A saved game: where it stands, Resume (the whole row), Export, Invite (a person takes
	/// its other seat) and Remove.
	fn save_row(&self, index: usize) -> Row<Hit> {
		let record = &self.saves[index].record;
		let mut detail = format!(
			"{} · saved {}",
			record.bot,
			record.when(crate::platform::utc_offset(record.finished))
		);
		if record.against_person() {
			detail.push_str(" · a bot takes their seat");
		}
		if let Some(line) = record.match_line() {
			detail = format!("{line} · {detail}");
		}
		Row {
			title: Self::decks_line(record),
			detail,
			mark: (
				"Unfinished".to_string(),
				format!(
					"Turn {} · {} · {}",
					record.turns, record.points[0], record.points[1]
				),
			),
			color: theme::accent(),
			hit: Hit::LoadSave(index),
			main: "Resume",
			acts: vec![
				Act::new("Export", Some("↑"), Hit::ExportGame { saved: true, index }),
				Act::new("Invite", Some("+"), Hit::InviteSave(index)),
				Act::new("Remove", Some("✕"), Hit::DeleteSave(index)),
			],
		}
	}
}
