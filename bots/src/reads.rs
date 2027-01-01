//! What the bots read in an effect (whether it helps, harms, kills, buffs) and in a view
//! (who controls an object, the card of an object in hand).

use arbiter_x_kernel::{ObjectId, PlayerId};
use arbiter_x_kernel_rift::{Choice, GameView};

/// Controller of every visible object on the board, and of the spells on the chain.
pub(crate) fn controller_of(view: &GameView, id: ObjectId) -> Option<PlayerId> {
	let bases = view.players.values().flat_map(|player| &player.base.cards);
	let fields = view
		.battlefields
		.iter()
		.flat_map(|battlefield| &battlefield.units.cards);
	bases
		.chain(fields)
		.find(|card| card.id == id)
		.map(|card| card.controller)
		.or_else(|| {
			view.chain
				.iter()
				.find(|item| item.id == id && !item.ability)
				.map(|item| item.controller)
		})
}

/// Whether the first target of `effect` may be an object of `controller` (the side the card
/// names; the engine checks the rest).
pub(crate) fn first_side_fits(
	effect: &arbiter_x_kernel_rift::Effect,
	controller: PlayerId,
	me: PlayerId,
) -> bool {
	effect
		.slots()
		.first()
		.is_some_and(|slot| slot.kind.whose.fits(controller, me))
}

/// A target that may be on either side ("a unit", "another unit").
pub(crate) fn side_open(kind: arbiter_x_kernel_rift::TargetKind) -> bool {
	use arbiter_x_kernel_rift::cards::{Chooses, Side};
	kind.what == Chooses::Unit && kind.whose == Side::Any
}

/// Effects that help the unit they choose ("+2 Might this turn, draw 1").
pub(crate) fn helps(effect: &arbiter_x_kernel_rift::Effect) -> bool {
	// Every instruction it holds, wrappers and sequences included.
	effect.parts().into_iter().any(|part| {
		matches!(
			part,
			arbiter_x_kernel_rift::Effect::Might { amount: 0.., .. }
				| arbiter_x_kernel_rift::Effect::DoubleMight { .. }
				| arbiter_x_kernel_rift::Effect::GiveBuff { .. }
				| arbiter_x_kernel_rift::Effect::GiveKeywords { lasting: false, .. }
				| arbiter_x_kernel_rift::Effect::Ready { .. }
				| arbiter_x_kernel_rift::Effect::UnitGear { .. }
				| arbiter_x_kernel_rift::Effect::DoubleKeyword { .. }
				| arbiter_x_kernel_rift::Effect::Equip { .. }
		)
	})
}

/// The damage a spell or ability deals to the unit it chooses (`u32::MAX` for a kill), read
/// through "you may", filters and, with `sequences`, the first step of a sequence.
pub(crate) fn kill_amount(effect: &arbiter_x_kernel_rift::Effect, sequences: bool) -> Option<u32> {
	match plain(effect) {
		arbiter_x_kernel_rift::Effect::Deal { amount, .. } => amount.fixed(),
		arbiter_x_kernel_rift::Effect::Kill { .. } if sequences => Some(u32::MAX),
		arbiter_x_kernel_rift::Effect::Then { steps } if sequences => {
			kill_amount(steps.first()?, sequences)
		}
		_ => None,
	}
}

/// Spells the bot keeps for fights and reactions: damage, stuns, Might, counters.
pub(crate) fn fights_with(effect: &arbiter_x_kernel_rift::Effect) -> bool {
	use arbiter_x_kernel_rift::Effect;
	effect.parts().into_iter().any(|part| {
		matches!(
			part,
			Effect::Deal { .. }
				| Effect::Stun { .. }
				| Effect::Counter { .. }
				| Effect::Might { .. }
				| Effect::DoubleMight { .. }
		)
	})
}

/// Effects with an instruction that may hurt whoever it falls on (with no chosen target, it
/// may fall on its controller's things).
pub(crate) fn harms_some(effect: &arbiter_x_kernel_rift::Effect) -> bool {
	use arbiter_x_kernel_rift::Effect;
	effect.parts().into_iter().any(|part| {
		matches!(
			part,
			Effect::Deal { .. }
				| Effect::Kill { .. }
				| Effect::Stun { .. }
				| Effect::Put { .. }
				| Effect::Move { .. }
				| Effect::Discard { .. }
				| Effect::Burn { .. }
				| Effect::Exhaust { .. }
				| Effect::Each { .. }
				| Effect::Might { amount: ..0, .. }
		)
	})
}

/// An opponent of `me` (the next player in turn order).
pub(crate) fn other(view: &GameView, me: PlayerId) -> PlayerId {
	view.turn_order
		.iter()
		.copied()
		.find(|player| *player != me)
		.unwrap_or(me)
}

/// Effects that give Might this turn, alone or as a step.
pub(crate) fn buffs(effect: &arbiter_x_kernel_rift::Effect) -> bool {
	effect.parts().into_iter().any(|part| {
		matches!(
			part,
			arbiter_x_kernel_rift::Effect::Might { amount: 0.., .. }
				| arbiter_x_kernel_rift::Effect::DoubleMight { .. }
		)
	})
}

/// The card of an object in my hand or Champion Zone.
pub(crate) fn hand_card(
	view: &GameView,
	me: PlayerId,
	object: ObjectId,
) -> Option<&arbiter_x_kernel::CardId> {
	let player = view.players.get(&me.to_string())?;
	player
		.hand
		.cards
		.iter()
		.chain(&player.champion_zone.cards)
		.find(|card| card.id == object)
		.map(|card| &card.card)
}

/// The instruction under a target filter, a "you may" or an "if" ("Kill a unit with 3 Might or less" is a
/// kill).
pub(crate) fn plain(effect: &arbiter_x_kernel_rift::Effect) -> &arbiter_x_kernel_rift::Effect {
	match effect {
		arbiter_x_kernel_rift::Effect::Where { effect, .. }
		| arbiter_x_kernel_rift::Effect::May { effect }
		| arbiter_x_kernel_rift::Effect::Pay { effect, .. }
		| arbiter_x_kernel_rift::Effect::IfYouDo { action: effect, .. }
		| arbiter_x_kernel_rift::Effect::If { effect, .. } => plain(effect),
		other => other,
	}
}

/// The player to choose for "choose a player. They …": an opponent when what they do hurts
/// them (discard, Burn, lose Might), else itself.
pub(crate) fn chosen_player(
	legal: &[Choice],
	me: PlayerId,
	effect: Option<&arbiter_x_kernel_rift::Effect>,
) -> Option<usize> {
	use arbiter_x_kernel_rift::Effect;
	let harms = effect.is_some_and(|effect| {
		effect.parts().iter().any(|part| {
			matches!(
				part,
				Effect::Discard { .. } | Effect::Burn { .. } | Effect::Kill { .. }
			)
		})
	});
	legal
		.iter()
		.position(|choice| match choice {
			Choice::Player { player } => (*player == me) != harms,
			_ => false,
		})
		.or_else(|| {
			legal
				.iter()
				.position(|choice| matches!(choice, Choice::Player { .. }))
		})
}

#[cfg(test)]
mod tests {
	use super::*;
	use arbiter_x_kernel_rift::{Amount, Effect, TargetKind};

	#[test]
	fn a_buff_then_draw_helps_its_target() {
		let discipline = Effect::Then {
			steps: vec![
				Effect::Might {
					amount: 2,
					target: TargetKind::ANY_UNIT,
					minimum: 0,
				},
				Effect::Draw { count: 1 },
			],
		};
		assert!(helps(&discipline));
		assert!(buffs(&discipline));
		let bolt = Effect::Deal {
			amount: Amount::Fixed(3),
			target: TargetKind::ANY_UNIT,
		};
		assert!(!helps(&bolt));
		assert!(!buffs(&bolt));
	}
}
