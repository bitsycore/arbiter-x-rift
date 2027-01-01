//! The end of a game: a panel over the board with the result and the score, and what to do next
//! (play again with the same decks, change decks, main menu). A click outside it hides it, so the
//! final board can be looked at; N still starts a new game.

use crate::text::Look;
use arbiter_x_kernel::{Pending, PlayerId};
use arbiter_x_kit_card::sheet::{self, Sheet};

use super::*;
use crate::theme;

/// The room of the end panel's lines: the score and the decks, the match, the numbers.
const LINES_H: f32 = 70.0;
const MATCH_H: f32 = 30.0;
/// The line of numbers and the way to the rest.
const NUMBERS_H: f32 = 84.0;

/// The buttons of the end panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FinishButton {
	/// The game in numbers.
	Stats,
	Again,
	Decks,
	Menu,
}

impl App {
	/// Whether the game is over and its panel shows.
	pub fn finish_shown(&self) -> bool {
		!self.finish_hidden
			&& !self.replaying()
			&& self
				.session
				.as_ref()
				.is_some_and(|session| matches!(session.game.pending(), Pending::GameOver { .. }))
	}

	/// The panel and its buttons (the deck and menu buttons only with a card pack).
	pub fn finish_rects(&self) -> (Sheet, Vec<(FinishButton, Rect)>) {
		let play = self.layout().play;
		let numbers = self.finish_numbers();
		let body = match (self.series.is_some(), numbers) {
			(true, true) => LINES_H + MATCH_H + NUMBERS_H + 30.0,
			(true, false) => LINES_H + MATCH_H + 30.0,
			(false, true) => LINES_H + NUMBERS_H,
			(false, false) => LINES_H + 30.0,
		};
		let mut buttons = vec![FinishButton::Again];
		if matches!(self.cards, Cards::Pack(_)) {
			buttons.extend([FinishButton::Decks, FinishButton::Menu]);
		}
		let area = Rect::from_ltrb(play.left, 0.0, play.right, self.height);
		let sheet = sheet::end(area, body, buttons.len());
		let row = sheet.buttons.iter().copied();
		let mut rects: Vec<(FinishButton, Rect)> = buttons.into_iter().zip(row).collect();
		if numbers {
			let body = sheet.body;
			let rect = Rect::from_xywh(body.center_x() - 70.0, body.bottom - 56.0, 140.0, 36.0);
			rects.push((FinishButton::Stats, rect));
		}
		(sheet, rects)
	}

	/// The game that ended was counted: its page can open.
	fn finish_numbers(&self) -> bool {
		let ended = self.session.as_ref().map(|session| session.seed);
		self.front
			.game
			.as_ref()
			.is_some_and(|game| game.stats.is_ok() && Some(game.record.seed) == ended)
	}

	/// What a button of the panel does; none: a click away from the panel, which hides it.
	pub(super) fn finish_press(&mut self, button: Option<FinishButton>) {
		match button {
			Some(FinishButton::Again) => self.new_game(),
			Some(FinishButton::Stats) => self.open_finished(),
			Some(FinishButton::Decks) => {
				self.open_menu();
				self.front.go(crate::riftbound::front::Page::Play);
			}
			Some(FinishButton::Menu) => self.open_menu(),
			None => self.finish_hidden = true,
		}
	}

	pub(super) fn draw_finish(&self, canvas: &Canvas, session: &Session) {
		let Pending::GameOver { winner } = session.game.pending() else {
			return;
		};
		let painter = &self.painter;
		let (sheet, buttons) = self.finish_rects();
		let ui = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		let title = match winner {
			Some(player) if *player == me() => "Victory",
			Some(_) => "Defeat",
			None => "Game over",
		};
		sheet.draw(&ui, title, theme::ink(), Some(super::pause::Panel::Away));
		let view = session.view();
		let points = |player: &PlayerId| {
			view.players
				.get(&player.to_string())
				.map_or(0, |player| player.points)
		};
		let opponent = view
			.turn_order
			.iter()
			.find(|player| **player != me())
			.copied();
		let score = format!(
			"You {} · {} {}  ·  first to {}",
			points(&me()),
			crate::riftbound::session::opponent(),
			opponent.map_or(0, |player| points(&player)),
			view.victory_score
		);
		sheet.line(&ui, 0, &score, Look::new(theme::TEXT_HEADING, theme::ink()));
		let names = &session.deck_names;
		let decks = format!(
			"{} against {}  ·  {}",
			names[0],
			names[1],
			arbiter_x_play::words::plural(view.turn, "turn")
		);
		let look = Look::new(theme::TEXT_STRONG, theme::ink_muted());
		sheet.line(&ui, 1, &decks, look);
		// The match this game was part of: its score, and whether it is decided.
		let next = self
			.series
			.as_ref()
			.is_some_and(|series| series.winner().is_none())
			// Against a person, only while they are still linked.
			&& !(session.on_lan && session.link.is_none());
		if let Some(series) = &self.series {
			let (yours, theirs) = (
				series.wins[usize::from(me().0)],
				series.wins[usize::from(1 - me().0)],
			);
			let state = match series.winner() {
				Some(player) if player == me() => "Match won",
				Some(_) => "Match lost",
				None => "Match",
			};
			let line = format!(
				"{state}  ·  You {yours} – {theirs} {}  ·  best of {}",
				crate::riftbound::session::opponent(),
				series.best_of
			);
			let look = Look::new(theme::TEXT_LEAD, theme::accent()).bold();
			sheet.line(&ui, 2, &line, look);
		}
		// What stood out, over the way to the rest.
		if self.finish_numbers()
			&& let Some(game) = &self.front.game
			&& let Ok(stats) = &game.stats
		{
			let line = stats.highlights(&session.pool).join("  ·  ");
			painter.draw(
				canvas,
				&line,
				Rect::from_xywh(
					sheet.body.left,
					sheet.body.bottom - NUMBERS_H - 4.0,
					sheet.body.width(),
					22.0,
				),
				Look::new(theme::TEXT_NOTE, theme::ink()).center(),
			);
		}
		for (button, rect) in buttons {
			let (label, style) = match button {
				FinishButton::Again if next => ("Next game", Style::Primary),
				FinishButton::Again
					if session.on_lan
						&& self.front.desk.net == crate::riftbound::lan::Net::Online =>
				{
					("New online game", Style::Primary)
				}
				FinishButton::Again if session.on_lan => ("New LAN game", Style::Primary),
				FinishButton::Again => ("Play again", Style::Primary),
				FinishButton::Stats => ("Statistics", Style::Normal),
				FinishButton::Decks => ("Change decks", Style::Normal),
				FinishButton::Menu => ("Main menu", Style::Ghost),
			};
			ui.button(rect, label, style, super::pause::Panel::Finish(button));
		}
		sheet.note(
			&ui,
			if self.touch {
				"Tap outside to look at the board"
			} else {
				"Click outside to look at the board · N plays again"
			},
		);
	}
}
