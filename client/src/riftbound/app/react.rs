//! The window to react: when it shows, how long it waits, what it shows of the chain.

use super::pause::Panel;
use super::*;
use arbiter_x_kit::input::{Host, Input, Kind as HitKind};

/// What the pointer finds on the react popup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReactHit {
	/// The popup itself: a click on it is a player reading it.
	Popup,
	Wait,
	Pass,
}

/// The panels' input while a card is held: what the card passes over is not lit.
pub(super) struct Unlit<'a>(pub &'a Input<Panel>);

impl Host<Panel> for Unlit<'_> {
	fn inner(&self) -> Option<&dyn Host<Panel>> {
		Some(self.0)
	}

	fn add(&self, rect: Rect, hit: Option<Panel>, kind: HitKind, enabled: bool) {
		self.0.add(rect, hit, kind, enabled);
	}

	fn state(&self, _: &Panel) -> ui::State {
		ui::State::default()
	}
}

/// The popup held by the pointer.
pub(super) struct Grab {
	/// Where the press began.
	start: Point,
	/// How far from the middle the popup was then.
	from: Point,
	/// Past a click: it follows.
	moving: bool,
}

impl App {
	/// The reaction popup is on screen (not minimized).
	pub fn react_shown(&self) -> bool {
		self.react.as_ref().is_some_and(|react| !react.hidden)
	}

	/// Whether `point` is on the reaction popup, as it was last drawn.
	pub(super) fn react_at(&self, point: Point) -> bool {
		self.react_shown() && matches!(self.panels.at(point), Some(Panel::React(_)))
	}

	/// Wait (Minimize, once it waits) drops the popup into the action bar; Pass passes.
	pub(super) fn react_press(&mut self, hit: ReactHit) {
		match hit {
			ReactHit::Popup => self.react_hold(),
			ReactHit::Wait => self.react_wait(),
			ReactHit::Pass => {
				self.react = None;
				self.send(Choice::Pass);
			}
		}
	}

	/// A click on the popup, but for its buttons: you are reading it. Its countdown stops,
	/// and it stays where it is.
	pub(super) fn react_hold(&mut self) {
		if let Some(react) = &mut self.react
			&& !react.waiting
		{
			react.waiting = true;
			react.waits_since = Instant::now();
		}
	}

	/// The popup waits for the player: a ring spreads from `shape`, its emblem or its icon
	/// once minimized (a still one without animations).
	pub(super) fn react_ring(&self, canvas: &Canvas, shape: skia_safe::RRect) {
		if let Some(react) = self.react.as_ref().filter(|react| react.waiting) {
			let seconds = self
				.animate
				.then(|| react.waits_since.elapsed().as_secs_f32());
			crate::cardkit::marks::calling_ring(canvas, shape, seconds);
		}
	}

	/// A press on the popup, but for its buttons: it waits, and follows the pointer.
	pub(super) fn react_grab(&mut self, point: Point) {
		self.react_hold();
		let panel = self.react_rects().0;
		self.react_grab = Some(Grab {
			start: point,
			from: Point::new(panel.left, panel.top) - self.react_home(),
			moving: false,
		});
	}

	/// The pointer moved with the popup held: whether it is.
	pub(super) fn react_drag_to(&mut self, point: Point) -> bool {
		let (Some(grab), Some(react)) = (&mut self.react_grab, &mut self.react) else {
			return false;
		};
		let by = point - grab.start;
		grab.moving |= by.length() > DRAG_START;
		if grab.moving {
			react.moved = grab.from + by;
		}
		grab.moving
	}

	/// The reaction popup stops its countdown and stays until you act or pass.
	/// It is minimized to its icon at once, with a motion that shows where it went.
	pub(super) fn react_wait(&mut self) {
		self.react_hold();
		let shown = self.react_shown().then(|| self.react_rects().0);
		let Some(react) = &mut self.react else {
			return;
		};
		if let Some(panel) = shown {
			react.hidden = true;
			self.react_fly = self.animate.then(|| (panel, Instant::now()));
			self.rebuild();
		}
	}

	/// A phone's End turn ends the turn only once held for `END_HOLD` (no misclicks).
	pub fn holds_to_end(&self, key: Key) -> bool {
		let Key::End(index) = key else {
			return false;
		};
		self.board.as_ref().is_some_and(|board| {
			board.layout.compact && board.legal.get(index) == Some(&Choice::EndTurn)
		})
	}

	/// How full the held End turn is (0 to 1), when `key` is the one held.
	pub fn end_hold_progress(&self, key: Key) -> Option<f32> {
		self.end_hold
			.filter(|(held, _)| *held == key)
			.map(|(_, since)| (since.elapsed().as_secs_f32() / END_HOLD.as_secs_f32()).min(1.0))
	}
}

/// The react popup for this board: the opponent's item on top of the chain, and something the
/// human could answer with.
pub(super) fn react_for(session: &Session, board: &Board) -> Option<React> {
	if !session.human_turn() {
		return None;
	}
	// Focus in a showdown is asked the same way: it is easy to miss otherwise.
	if let Some(Decision::Focus { battlefield }) = session.decision() {
		let field = board.view.battlefields.get(*battlefield as usize)?;
		if !board.legal.iter().any(|choice| *choice != Choice::Pass) {
			return None;
		}
		let might = |yours: bool| {
			field
				.units
				.cards
				.iter()
				.filter(|unit| (unit.controller == me()) == yours)
				// A stunned unit deals no damage.
				.filter(|unit| !unit.stunned)
				.filter_map(|unit| unit.might)
				.sum::<u32>()
		};
		return Some(React {
			since: Instant::now(),
			card: field.card.clone(),
			ability: false,
			focus: Some(*battlefield),
			yours: false,
			waiting: false,
			waits_since: Instant::now(),
			hidden: false,
			moved: Point::default(),
			effect: None,
			extra: 0.0,
			sides: Some((might(true), might(false))),
		});
	}
	if !matches!(session.decision(), Some(Decision::Priority)) {
		return None;
	}
	let top = board.view.chain.last()?;
	if !board.legal.iter().any(|choice| *choice != Choice::Pass) {
		return None;
	}
	Some(React {
		since: Instant::now(),
		card: top.card.clone(),
		ability: top.ability,
		focus: None,
		yours: top.controller == me(),
		waiting: false,
		waits_since: Instant::now(),
		hidden: false,
		moved: Point::default(),
		effect: chain_effect(session),
		extra: 0.0,
		sides: None,
	})
}

/// What the chain's top item does, as a sentence.
pub(super) fn chain_effect(session: &Session) -> Option<String> {
	let state = session.game.state();
	let item = state.chain.last()?;
	let text = match &item.ability {
		Some(effect) => arbiter_x_kernel_rift::narrate::effect_text(effect),
		None => {
			let def = session.pool.get(&state.object(item.card).card)?;
			arbiter_x_kernel_rift::narrate::effect_text(def.effect.as_ref()?)
		}
	};
	let text = match session.pool.get(&state.object(item.card).card) {
		Some(def) => arbiter_x_kernel_rift::narrate::said_by(def.card_type, &text),
		None => text,
	};
	let mut letters = text.chars();
	let first = letters.next()?;
	let mut sentence: String = first.to_uppercase().chain(letters).collect();
	if !sentence.ends_with('.') {
		sentence.push('.');
	}
	// What it aims at, with where each is.
	let view = session.view();
	if let Some(aims) = view
		.chain
		.last()
		.and_then(|top| chain_aims(session, top, true))
	{
		sentence = format!("{sentence} {aims}");
	}
	Some(sentence)
}
