//! The pause menu: Esc (with nothing to cancel) or the Menu button opens a small panel over the
//! table instead of leaving the game: resume, undo, settings, concede, main menu, quit. The bot
//! waits while it is open.

use arbiter_x_kernel::Pending;
use arbiter_x_kit_card::sheet::{self, Sheet};

use super::*;
use crate::theme;

/// The buttons of the pause menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PauseButton {
	Resume,
	/// A phone's log and tips (its bar has no room for them).
	Log,
	Tips,
	Undo,
	/// Saves the running game to take up later.
	Save,
	Settings,
	/// A bug report with this game in it.
	Report,
	Concede,
	MainMenu,
	LeaveReplay,
	Quit,
}

/// What a panel over the table takes a click or a key as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
	Pause(PauseButton),
	Finish(super::finish::FinishButton),
	Undo(super::undo::Hit),
	/// A way to pay (its place in the legal answers), or giving the payment up.
	Pay(usize),
	PayCancel,
	Damage(super::damage::Hit),
	/// The scrolled rows of the payment or the damage panel (its question's journal entry: a
	/// new question starts at its top).
	Rows(usize),
	/// Who goes first, and the sideboarding's buttons.
	Kickoff(super::kickoff::KickoffButton),
	Chat(super::chat::ChatHit),
	/// Play, the speed, Leave and the track on a replay's timeline.
	Replay(super::replay::ReplayButton),
	/// The react popup, and its Wait and Pass.
	React(super::react::ReactHit),
	/// A phone's chain box, its Hide button, and a row of the chain (the item's place in
	/// it), in the box or on a wide table's rail.
	ChainBox,
	ChainHide,
	ChainRow(usize),
	/// A line of the log.
	Log(usize),
	/// A filled line of the card being played, in the question window: the pick to go back
	/// to (`Session::unpick_from`).
	AskLine(usize),
	/// The search over a question's long list of names.
	AskSearch,
	/// The close button of an open pile, one of its cards (its place among those laid
	/// out), and of a phone's card sheet.
	PileClose,
	PileCard(usize),
	SheetClose,
	/// A click away from the panel that dims the table.
	Away,
}

impl PauseButton {
	fn label(self) -> &'static str {
		match self {
			PauseButton::Resume => "Resume",
			PauseButton::Log => "Game log",
			PauseButton::Tips => "Tips: every choice",
			PauseButton::Undo => "History…",
			PauseButton::Save => "Save game",
			PauseButton::Settings => "Settings",
			PauseButton::Report => "Report a bug",
			PauseButton::Concede => "Concede",
			PauseButton::MainMenu => "Main menu",
			PauseButton::LeaveReplay => "Leave replay",
			PauseButton::Quit => "Quit",
		}
	}

	fn style(self) -> Style {
		match self {
			PauseButton::Resume => Style::Primary,
			PauseButton::Concede => Style::Danger,
			PauseButton::MainMenu | PauseButton::LeaveReplay | PauseButton::Quit => Style::Ghost,
			PauseButton::Undo
			| PauseButton::Save
			| PauseButton::Settings
			| PauseButton::Report
			| PauseButton::Log
			| PauseButton::Tips => Style::Normal,
		}
	}
}

impl App {
	fn game_over(&self) -> bool {
		self.session
			.as_ref()
			.is_some_and(|session| matches!(session.game.pending(), Pending::GameOver { .. }))
	}

	/// The panel and its buttons, top to bottom (settings, the bug report and main menu only with a card pack,
	/// Quit only on a computer (`platform::CAN_QUIT`), Concede only while the game runs).
	pub fn pause_rects(&self) -> (Sheet, Vec<(PauseButton, Rect)>) {
		let pack = matches!(self.cards, Cards::Pack(_));
		let replay = self.replaying();
		let mut buttons = vec![PauseButton::Resume];
		if self.layout().compact {
			buttons.push(PauseButton::Log);
			buttons.push(PauseButton::Tips);
		}
		if !replay {
			buttons.push(PauseButton::Undo);
		}
		if self.can_save_game() {
			buttons.push(PauseButton::Save);
		}
		if pack {
			buttons.push(PauseButton::Settings);
			buttons.push(PauseButton::Report);
		}
		if !self.game_over() && !replay {
			buttons.push(PauseButton::Concede);
		}
		if pack && replay {
			buttons.push(PauseButton::LeaveReplay);
		} else if pack {
			buttons.push(PauseButton::MainMenu);
		}
		if crate::platform::CAN_QUIT {
			buttons.push(PauseButton::Quit);
		}
		let play = self.layout().play;
		let area = Rect::from_ltrb(play.left, 0.0, play.right, self.height);
		let sheet = sheet::pause(area, buttons.len());
		let rects = buttons.into_iter().zip(sheet.buttons.iter().copied());
		let rects = rects.collect();
		(sheet, rects)
	}

	pub fn open_pause(&mut self) {
		self.pause = true;
		self.concede_asked = false;
		self.panels.blur();
		self.panels.gone();
		self.panels.cancel_press();
		self.drag = None;
		self.popup = None;
		self.react = None;
	}

	/// A key while a panel of the kit's widgets shows (the pause menu, the game's end, the
	/// undo panels, a payment, a damage split, the panels before a game): Tab goes through its buttons, Return presses
	/// the one that has the keyboard (in the pause menu, Resume when none has). True when
	/// the panel used it.
	pub fn panel_key(&mut self, key: arbiter_x_kit::input::Key) -> bool {
		match self.panels.key(key) {
			arbiter_x_kit::input::Act::Click(hit) => {
				self.panel_press(hit);
				true
			}
			arbiter_x_kit::input::Act::None => false,
			_ => true,
		}
	}

	/// What a click or a key on something the kit's widgets drew does.
	pub(super) fn panel_press(&mut self, hit: Panel) {
		match hit {
			Panel::Pause(button) => self.pause_press(button),
			Panel::Finish(button) => self.finish_press(Some(button)),
			Panel::Undo(hit) => self.undo_press(Some(hit)),
			Panel::Pay(index) => self.payment_pay(index),
			Panel::PayCancel => self.payment_cancel(),
			Panel::Damage(hit) => self.damage_press(hit),
			Panel::Kickoff(button) => self.kickoff_press(button),
			Panel::Chat(hit) => self.chat_press(hit),
			Panel::Replay(button) => self.replay_press(button),
			Panel::React(hit) => self.react_press(hit),
			Panel::AskLine(mark) => {
				if let Some(session) = &mut self.session {
					session.unpick_from(mark);
				}
				self.refresh();
			}
			Panel::AskSearch => self.search_focus(true),
			Panel::ChainHide => {
				self.chain_hidden = true;
				self.rebuild();
			}
			Panel::ChainRow(index) => self.chain_row_press(index),
			Panel::ChainBox | Panel::Log(_) | Panel::Rows(_) => {}
			Panel::PileClose => self.pile = None,
			Panel::PileCard(index) => self.pile_card_press(index),
			Panel::SheetClose => self.inspect = None,
			Panel::Away => match self.modal() {
				Some(Modal::Pause) => self.pause = false,
				Some(Modal::Pile) => self.pile = None,
				Some(Modal::Undo) => self.undo_press(None),
				Some(Modal::Finish) => self.finish_press(None),
				_ => {}
			},
		}
	}

	/// Whether `hit`, drawn in the last frame, is still of the panel on top: a click on
	/// it acts only then.
	pub(super) fn panel_live(&self, hit: Panel) -> bool {
		let modal = self.modal();
		match hit {
			Panel::Pause(_) => modal == Some(Modal::Pause),
			Panel::Undo(_) => modal == Some(Modal::Undo),
			Panel::Finish(_) => modal == Some(Modal::Finish),
			Panel::Away => matches!(
				modal,
				Some(Modal::Pile | Modal::Pause | Modal::Undo | Modal::Finish)
			),
			Panel::Pay(_) | Panel::PayCancel => modal.is_none() && self.payment_shown(),
			Panel::Damage(_) => modal.is_none() && self.damage_shown(),
			Panel::Kickoff(_) => modal.is_none() && self.kickoff.is_some(),
			// The chat stays open to both players over the game's end.
			Panel::Chat(_) => matches!(modal, None | Some(Modal::Finish)),
			Panel::Replay(_) => modal.is_none() && self.replaying(),
			Panel::React(_) => modal.is_none() && self.react_shown(),
			Panel::ChainBox | Panel::ChainHide | Panel::ChainRow(_) => {
				modal.is_none() && self.chain_box().is_some()
			}
			Panel::Log(_) | Panel::Rows(_) => false,
			Panel::AskLine(_) | Panel::AskSearch => {
				modal.is_none() && self.board.as_ref().is_some_and(|board| board.ask.is_some())
			}
			Panel::PileClose | Panel::PileCard(_) => modal == Some(Modal::Pile),
			Panel::SheetClose => modal == Some(Modal::Sheet),
		}
	}

	fn pause_press(&mut self, button: PauseButton) {
		if button == PauseButton::Undo && !self.can_undo() {
			return;
		}
		// Conceding ends the game for good: the first press asks, the second does it.
		if button == PauseButton::Concede && !self.concede_asked {
			self.concede_asked = true;
			return;
		}
		self.concede_asked = false;
		self.pause = false;
		match button {
			PauseButton::Resume => {}
			PauseButton::Log => self.toggle_log(),
			PauseButton::Tips => self.toggle_tips(),
			PauseButton::Undo => self.open_undo(),
			PauseButton::Save => {
				self.save_game();
			}
			PauseButton::Settings => {
				self.open_menu();
				self.front.go(crate::riftbound::front::Page::Settings);
				self.front.from_game = matches!(self.screen, Screen::Front);
			}
			PauseButton::Report => self.open_report(),
			PauseButton::Concede => {
				if let Some(session) = &mut self.session {
					session.concede();
				}
				self.finish_hidden = false;
				self.refresh();
			}
			PauseButton::MainMenu => self.open_menu(),
			PauseButton::LeaveReplay => self.leave_replay(),
			PauseButton::Quit => self.quit = true,
		}
	}

	fn can_undo(&self) -> bool {
		self.session.as_ref().is_some_and(Session::can_undo)
	}

	pub(super) fn draw_pause(&self, canvas: &Canvas) {
		let painter = &self.painter;
		let (sheet, buttons) = self.pause_rects();
		let ui = arbiter_x_kit::widgets::Ui::new(canvas, painter, &self.panels, self.frame);
		sheet.draw(&ui, "Paused", theme::ink(), Some(Panel::Away));
		ui.on_keys(Some(Panel::Pause(PauseButton::Resume)), None);
		for (button, rect) in buttons {
			ui.disable(button == PauseButton::Undo && !self.can_undo());
			let label = match button {
				PauseButton::Concede if self.concede_asked => "Concede: press again",
				_ => button.label(),
			};
			ui.button(rect, label, button.style(), Panel::Pause(button));
		}
		ui.disable(false);
		sheet.note(&ui, "Esc resumes");
	}
}
