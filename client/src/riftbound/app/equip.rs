//! A gear dropped on a unit is played and attached in one go. The rules make it two actions
//! (the gear is played, and once it stands in the base its ability attaches it), with a
//! window for the other player between them: the drop plays the gear and keeps what it was
//! dropped on, and the ability is used as soon as the game offers it.

use arbiter_x_kernel::Pending;
use arbiter_x_kernel_rift::Zone;

use super::*;

/// A gear on its way to a unit: the card played, and the unit it was dropped on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipAfter {
	pub card: CardId,
	pub unit: ObjectId,
}

/// The answers a gear is given to be paid and to resolve.
const PASSES: usize = 6;

/// The abilities of the gear `card` just played, standing free in your base, that attach it to
/// `unit`: the gear, and each ability's place on it with its choice (one for each Equip cost).
fn attach_choices(
	session: &Session,
	legal: &[Choice],
	card: &CardId,
	unit: ObjectId,
) -> Option<(ObjectId, Vec<(u8, Choice)>)> {
	let state = session.game.state();
	let ways: Vec<(ObjectId, u8, Choice)> = legal
		.iter()
		.filter_map(|choice| match choice {
			Choice::Activate {
				source,
				index,
				target: Some(target),
			} => {
				let gear = state.object(*source);
				(*target == unit
					&& gear.card == *card
					&& gear.zone == Zone::Base(me())
					&& gear.attached_to.is_none())
				.then(|| (*source, *index, choice.clone()))
			}
			_ => None,
		})
		.collect();
	// Of two copies, the one just played.
	let gear = ways.iter().map(|(gear, ..)| *gear).max()?;
	let ways = ways
		.into_iter()
		.filter(|(source, ..)| *source == gear)
		.map(|(_, index, choice)| (index, choice))
		.collect();
	Some((gear, ways))
}

/// The units the gear `gear` (in hand) could be attached to right after it is played: the
/// play is tried on a game the player cannot tell from this one, and let resolve.
pub(super) fn equip_units(session: &Session, gear: ObjectId) -> Vec<ObjectId> {
	let Some(mut sim) = session.game.imagine(me(), 0xea51) else {
		return Vec::new();
	};
	let card = session.game.state().object(gear).card.clone();
	let (made, waiting) = (sim.state().objects.len(), sim.state().chain.len());
	let play = Choice::Play { card: gear };
	if !sim.legal().contains(&play) {
		return Vec::new();
	}
	sim.apply(play);
	for _ in 0..PASSES {
		match sim.pending() {
			// Any way to pay will do.
			Pending::Awaiting {
				decision: Decision::PayPower { .. },
				..
			} => {
				let way = sim
					.legal()
					.into_iter()
					.find(|choice| matches!(choice, Choice::PayPower { .. }));
				match way {
					Some(way) => sim.apply(way),
					None => return Vec::new(),
				}
			}
			_ if sim.state().chain.len() <= waiting => break,
			Pending::Awaiting {
				decision: Decision::Priority,
				..
			} => sim.apply(Choice::Pass),
			_ => return Vec::new(),
		}
	}
	if sim.player() != Some(me())
		|| !matches!(
			sim.pending(),
			Pending::Awaiting {
				decision: Decision::MainAction,
				..
			}
		) {
		return Vec::new();
	}
	let state = sim.state();
	let mut units: Vec<ObjectId> = sim
		.legal()
		.into_iter()
		.filter_map(|choice| match choice {
			Choice::Activate {
				source,
				target: Some(target),
				..
			} if source.0 as usize >= made && state.object(source).card == card => Some(target),
			_ => None,
		})
		.collect();
	// A gear with two Equip costs offers each unit twice.
	units.sort();
	units.dedup();
	units
}

impl App {
	/// A gear dropped on a unit and played: its ability is used once the game offers it (of two
	/// Equip costs, a menu beside it asks which);
	/// forgotten when your turn goes on without it (the gear was countered, the unit left,
	/// the cost can no longer be paid).
	pub(super) fn equip_waiting(&mut self) {
		let Some(wait) = self.equip_after.take() else {
			return;
		};
		let Some(session) = &self.session else {
			return;
		};
		if !session.human_turn() {
			self.equip_after = Some(wait);
			return;
		}
		match attach_choices(session, &session.legal(), &wait.card, wait.unit) {
			Some((_, ways)) if ways.len() == 1 => {
				self.run(ways.into_iter().map(|(_, choice)| choice).collect());
			}
			Some((gear, ways)) => self.ask_equip(gear, ways),
			None if !matches!(session.decision(), Some(Decision::MainAction)) => {
				self.equip_after = Some(wait);
			}
			None => {}
		}
	}

	/// Which Equip cost attaches `gear`: a menu beside it, a row for each.
	fn ask_equip(&mut self, gear: ObjectId, ways: Vec<(u8, Choice)>) {
		let (Some(session), Some(board)) = (&self.session, &self.board) else {
			return;
		};
		let (Some(decision), Some(element)) =
			(session.decision(), board.element(Key::Object(gear)))
		else {
			return;
		};
		let lines = arbiter_x_kernel_rift::ability_lines(
			&session.pool,
			session.game.state(),
			me(),
			gear,
			decision,
			&board.legal,
		);
		let items = ways
			.into_iter()
			.map(|(index, choice)| PopupItem {
				label: lines
					.iter()
					.find(|line| line.index == index)
					.map_or_else(|| session.label(&choice), |line| line.text.clone()),
				choices: vec![choice],
				..PopupItem::default()
			})
			.collect();
		self.popup = Some(self.menu_beside(element.rect, items));
	}
}
