//! `EagerBot`: a bot that acts often, so games against it show every mechanic.

use arbiter_x_kernel::{Decider, Pending, PlayerId, Viewer};
use arbiter_x_kernel_rift::{Choice, Decision, GameView, Location, PlayStep, Riftbound};

use crate::reads::{controller_of, hand_card, helps, side_open};

/// A bot that likes to act: it plays cards, moves into battlefields and fights, and aims spells
/// at enemies (helpful ones at its own units, when it knows the cards). Not smart, but games
/// against it show every mechanic. Sees only its own view.
pub struct EagerBot {
	state: u64,
	/// Card definitions, to tell a helpful spell from a harmful one.
	pool: Option<std::sync::Arc<arbiter_x_kernel_rift::CardPool>>,
}

impl EagerBot {
	pub fn new(seed: u64) -> Self {
		EagerBot {
			state: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
			pool: None,
		}
	}

	/// Reads the cards, so helpful spells (buffs, Ready, keywords) go on its own units.
	#[must_use]
	pub fn with_pool(mut self, pool: std::sync::Arc<arbiter_x_kernel_rift::CardPool>) -> Self {
		self.pool = Some(pool);
		self
	}

	fn roll(&mut self, below: usize) -> usize {
		self.state ^= self.state >> 12;
		self.state ^= self.state << 25;
		self.state ^= self.state >> 27;
		(self.state.wrapping_mul(0x2545_F491_4F6C_DD1D) % below.max(1) as u64) as usize
	}

	fn pick(&mut self, indexes: &[usize]) -> Option<usize> {
		(!indexes.is_empty()).then(|| indexes[self.roll(indexes.len())])
	}
}

impl Decider<Riftbound> for EagerBot {
	fn decide(&mut self, view: &GameView, legal: &[Choice]) -> usize {
		let me = match view.viewer {
			Viewer::Player(player) => player,
			_ => PlayerId(0),
		};
		let Pending::Awaiting { decision, .. } = &view.pending else {
			return 0;
		};
		let indexes = |keep: &dyn Fn(&Choice) -> bool| {
			legal
				.iter()
				.enumerate()
				.filter(|(_, choice)| keep(choice))
				.map(|(index, _)| index)
				.collect::<Vec<_>>()
		};
		let plays = indexes(&|choice| matches!(choice, Choice::Play { .. }));
		let fallback = indexes(&|choice| matches!(choice, Choice::EndTurn | Choice::Pass));
		let picked = match decision {
			Decision::MainAction => {
				let moves = indexes(&|choice| {
					matches!(
						choice,
						Choice::StartMove {
							to: Location::Battlefield(_)
						}
					)
				});
				if !plays.is_empty() && self.roll(10) < 7 {
					self.pick(&plays)
				} else if !moves.is_empty() && self.roll(10) < 7 {
					self.pick(&moves)
				} else {
					None
				}
			}
			Decision::Priority | Decision::Focus { .. } if self.roll(10) < 4 => self.pick(&plays),
			Decision::SelectMovers { selected, .. } => {
				let more = indexes(&|choice| matches!(choice, Choice::SelectMover { .. }));
				if selected.is_empty() || (!more.is_empty() && self.roll(10) < 6) {
					self.pick(&more)
				} else {
					self.pick(&indexes(&|choice| matches!(choice, Choice::ConfirmMove)))
				}
			}
			Decision::Priority | Decision::Focus { .. } => None,
			// Harmful spells on enemies, helpful ones on its own units; never takes a play back.
			Decision::Play { card, step, .. } => {
				let effect = self.pool.as_ref().and_then(|pool| {
					hand_card(view, me, *card)
						.and_then(|id| pool.get(id))
						.and_then(|def| def.effect.as_ref())
				});
				let slot = match step {
					PlayStep::Target { slot } => Some(*slot as usize),
					PlayStep::RepeatTarget => Some(0),
					_ => None,
				};
				let open = effect
					.zip(slot)
					.and_then(|(effect, slot)| effect.slots().get(slot).copied())
					.is_none_or(|slot| side_open(slot.kind));
				let helpful = effect.is_some_and(helps);
				let suited = indexes(&|choice| match choice {
					Choice::Target { unit } => {
						!open || (controller_of(view, *unit) == Some(me)) == helpful
					}
					_ => false,
				});
				let answers = indexes(&|choice| *choice != Choice::CancelPlay);
				if suited.is_empty() || effect.is_none() {
					self.pick(&answers)
				} else {
					self.pick(&suited)
				}
			}
			_ => Some(self.roll(legal.len())),
		};
		picked.or_else(|| fallback.first().copied()).unwrap_or(0)
	}
}
