//! The undo timeline and the undo question of a game on the local network.
//!
//! Undo (the button, or the pause menu) opens the timeline: the decisions still in reach,
//! newest first, both players' (your passes too: each was a chance to react; theirs left out),
//! under a "NOW" line that says where the game is (turn and phase). A decision of yours goes
//! back to before it;
//! the other player's are listed so you see what goes with it. Above "Now", the decisions undo
//! took back, dimmed: one of them plays them again up to it (Redo).
//! The list scrolls (the wheel, a drag, a bar), and a line names each earlier turn. On the local network a
//! decision of yours asks the other player first, and their answer closes the timeline; the
//! other player's question shows here too ("Allow" or "Refuse"), and a choice of yours instead
//! refuses it.

use arbiter_x_kit::widgets::Ui;
use arbiter_x_kit_card::history::{self, History};

use super::pause::Panel;
use super::*;
use crate::riftbound::session::{Step, UndoAsk, me};
use crate::theme;

/// How many rows the other player's question lists.
const ASKED_ROWS: usize = 6;

/// What a click on the undo panels hits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
	/// A row of the timeline (index into `Session::timeline`).
	Row(usize),
	/// The timeline's list, scrolled.
	List,
	Close,
	Allow,
	Refuse,
}

impl App {
	/// The other player asks for an undo (their question shows over the table).
	pub(super) fn undo_asked(&self) -> bool {
		self.session
			.as_ref()
			.is_some_and(|session| session.undo_asked().is_some())
	}

	/// The timeline or the other player's question is on screen: it takes every click.
	pub fn undo_shown(&self) -> bool {
		self.undo_open || self.undo_asked()
	}

	/// The Undo button: picks not confirmed yet are dropped first, else the timeline opens.
	pub fn open_undo(&mut self) {
		let Some(session) = &mut self.session else {
			return;
		};
		if session.batch.is_some() {
			session.undo();
			self.refresh();
			return;
		}
		self.undo_open = true;
		self.panels.scroll_reset(&Panel::Undo(Hit::List));
		self.drag = None;
		self.popup = None;
	}

	/// What the undo panel lists: the timeline, or what the other player's question takes back.
	fn undo_steps(&self, session: &Session) -> Vec<Step> {
		match session.undo_asked() {
			Some(to) => {
				let mut steps = session.taken_back(to);
				steps.truncate(ASKED_ROWS);
				steps
			}
			None => session.timeline(),
		}
	}

	/// What a row or a button of the undo panels does; none: a click away from the
	/// timeline, which closes it.
	pub(super) fn undo_press(&mut self, hit: Option<Hit>) {
		let Some(session) = &mut self.session else {
			return;
		};
		match hit {
			Some(Hit::List) => {}
			Some(Hit::Allow) => session.answer_undo(true),
			Some(Hit::Refuse) => session.answer_undo(false),
			Some(Hit::Close) | None => self.undo_open = false,
			Some(Hit::Row(index)) => {
				let steps = session.timeline();
				let Some(step) = steps.get(index) else {
					return;
				};
				if session.waiting_undo() || !step.mine {
					return;
				}
				if step.undone {
					session.go_forward(step.entry);
				} else {
					session.go_back(step.entry);
				}
				// Solo: the timeline stays to show where you are; on the network it waits for
				// the answer (it closes then).
			}
		}
		self.refresh();
	}

	/// Closes the timeline once the other player answered your undo.
	pub(super) fn undo_tick(&mut self) {
		let waiting = self.session.as_ref().is_some_and(Session::waiting_undo);
		if self.undo_waited && !waiting {
			self.undo_open = false;
		}
		self.undo_waited = waiting;
	}

	pub(super) fn draw_undo(&self, canvas: &Canvas) {
		if !self.undo_shown() {
			return;
		}
		let Some(session) = self.session.as_ref() else {
			return;
		};
		let kit = Ui::new(canvas, &self.painter, &self.panels, self.frame);
		let asked = session.undo_asked().is_some();
		let waiting = session.waiting_undo();
		let (title, sub) = if asked {
			(
				format!("{} asks to undo", session.opponent_name),
				"Allowing takes back what follows, in both games.".to_string(),
			)
		} else if waiting {
			(
				"Undo".to_string(),
				format!("Waiting for {} to agree…", session.opponent_name),
			)
		} else if session.link.is_some() {
			(
				"Undo".to_string(),
				format!(
					"Pick a decision of yours: {} is asked first.",
					session.opponent_name
				),
			)
		} else {
			(
				"Undo".to_string(),
				"Pick a decision of yours to go back to before it.".to_string(),
			)
		};
		let steps = self.undo_steps(session).into_iter().map(|step| {
			let marked = !step.undone && session.undo_ask == Some(UndoAsk::Mine { to: step.entry });
			// A question only lists them: no arrows, yours named.
			let label = if asked && step.mine {
				format!("You: {}", step.label)
			} else {
				step.label
			};
			history::Step {
				label,
				mine: step.mine && !asked,
				undone: step.undone,
				turn: step.turn,
				live: step.mine && !asked && !waiting,
				marked,
			}
		});
		let steps: Vec<history::Step> = steps.collect();
		let play = self.layout().play;
		let area = Rect::from_ltrb(play.left, 0.0, play.right, self.height);
		let turn = session.game.state().turn.number;
		let laid = if asked {
			history::question(area, &steps)
		} else {
			history::lay(area, &steps, turn)
		};
		let ink = if waiting {
			theme::accent()
		} else {
			theme::ink_muted()
		};
		// A click away closes the timeline; the question stays until it is answered.
		let away = (!asked).then_some(Panel::Away);
		laid.head(&kit, &title, (&sub, ink), away);
		// The buttons first: Tab comes to them before the list's rows.
		if asked {
			let buttons = [
				("Allow", Style::Primary, Hit::Allow),
				("Refuse", Style::Normal, Hit::Refuse),
			];
			let places = arbiter_x_kit::layout::split_row(laid.foot, 2, 12.0);
			for ((label, style, hit), rect) in buttons.into_iter().zip(places) {
				kit.button(rect, label, style, Panel::Undo(hit));
			}
		} else {
			kit.button(laid.foot, "Close", Style::Ghost, Panel::Undo(Hit::Close));
		}
		self.draw_steps(&kit, session, &laid, &steps, asked);
	}

	fn draw_steps(
		&self,
		kit: &Ui<Panel>,
		session: &Session,
		laid: &History,
		steps: &[history::Step],
		asked: bool,
	) {
		let view = session.view();
		let yours_now = view.turn_player == me();
		let whose = if yours_now { "your" } else { "their" };
		let now = format!("Now · Turn {} · {whose} {:?}", view.turn, view.phase);
		// Two players take turns: an even number of turns back, the same player's.
		let turn = |turn: u32| {
			let yours = view.turn.saturating_sub(turn).is_multiple_of(2) == yours_now;
			format!("Turn {turn} · {}", if yours { "yours" } else { "theirs" })
		};
		let words = history::Words {
			now: &now,
			turn: &turn,
			empty: if asked {
				"Only passes."
			} else {
				"Nothing to undo yet."
			},
		};
		let label = |words: &str, place: Rect, look: crate::text::Look| {
			let painter = &self.painter;
			if paint::has_symbols(words) {
				painter.draw_symbols(kit.canvas, words, place, look.size, look.color, false);
			} else {
				painter.draw(kit.canvas, words, place, look);
			}
		};
		let hit = |index| Panel::Undo(Hit::Row(index));
		laid.draw(kit, Panel::Undo(Hit::List), steps, &words, hit, label);
	}
}
