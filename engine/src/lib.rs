//! # arbiter-x-kernel-rift
//!
//! Riftbound rules for the generic `arbiter-x-kernel` engine kernel. Reference implementation of
//! [`arbiter_x_kernel::Ruleset`].
//!
//! Core Rules 2026-10-09: the full turn, the chain, combat and scoring, costs, effects and
//! triggers; card behavior is loaded from packs. What is left: `docs/TODO.md`.

#![forbid(unsafe_code)]

/// This engine's version (its crate's; tagged `rift-vX.Y.Z`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod cards;
pub mod decision;
pub mod event;
mod game;
pub mod library;
pub mod narrate;
pub mod pack;
pub mod rules;
pub mod setup;
pub mod state;
mod table;
#[cfg(feature = "test-cards")]
mod test_cards;
mod timing;
mod validate;
pub mod view;

use std::sync::Arc;

pub use cards::{
	Amount, CardDef, CardPool, CardType, Check, Condition, ConditionExt, Domain, Effect, MoveTo,
	Power, Speed, Subject, TargetKind,
};
pub use decision::{Choice, Decision, PlayStep};
pub use event::Event;
pub use game::Riftbound;
#[cfg(feature = "test-cards")]
pub use setup::mixed_test_deck;
pub use setup::{DeckList, GameSetup, SetupError, TestOverrides};
pub use state::{GameState, Location, Mode, Phase, PlayDraft, Repeat, Zone};
pub use timing::{
	AbilityLine, CostCards, CostSource, OpenActivation, OpenPlace, OpenTokenInstead, PlayAnswer,
	REPEAT_OWN_COST, TableMarks, WhyNot, WhyNotUse, ability_lines, cost_now, cost_of_itself,
	cost_verb, damage_answers, damage_turn, deflect_added, eligible_movers, is_unit, lethal_needed,
	might, might_sources, open_activation, open_bonus_damage, open_place, open_replacement,
	open_token_instead, opened_power, payment_price, standard_movers, table_marks,
	units_forbidden_at, why_not_play,
};
pub use view::GameView;

/// A Riftbound game running on the generic engine.
pub type Game = arbiter_x_kernel::Engine<Riftbound>;

/// Creates a Riftbound game.
pub fn new_game(
	setup: GameSetup,
	pool: Arc<CardPool>,
	seed: u64,
	policy: arbiter_x_kernel::Policy,
) -> Result<Game, SetupError> {
	Game::new(Riftbound::new(pool), setup, seed, policy)
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
