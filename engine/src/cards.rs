//! Card definitions and the card pool.
//!
//! Printed characteristics and the card behavior blocks (effects, triggers, auras, costs) read
//! from packs (`games/riftbound/docs/CARD_FORMAT.md`).
//! Card text and art are Riot Games IP and are loaded at runtime, never compiled in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use arbiter_x_kernel::CardId;
pub use arbiter_x_kernel::vocab::Side;
use arbiter_x_kernel::vocab::{Bounds, Logic};

mod basics;
mod card;
mod checks;
mod costs;
mod counts;
mod effect_parts;
mod effect_reads;
mod effects;
mod keywords;
mod query;
mod targets;
#[cfg(test)]
mod tests;
mod triggers;

pub use self::basics::*;
pub use self::card::*;
pub use self::checks::*;
pub use self::costs::*;
pub use self::counts::*;
pub use self::effect_parts::*;
pub use self::effects::*;
pub use self::keywords::*;
pub use self::query::*;
pub use self::targets::*;
pub use self::triggers::*;

fn friendly_side() -> Side {
	Side::Friendly
}

fn is_friendly_side(side: &Side) -> bool {
	*side == Side::Friendly
}

fn is_zero_i32(value: &i32) -> bool {
	*value == 0
}

pub(crate) fn is_zero_u8(value: &u8) -> bool {
	*value == 0
}

fn is_false(value: &bool) -> bool {
	!*value
}

pub(crate) fn is_zero(value: &u32) -> bool {
	*value == 0
}

fn any_side() -> Side {
	Side::Any
}

fn is_any_side(side: &Side) -> bool {
	*side == Side::Any
}

fn enemy_side() -> Side {
	Side::Enemy
}

fn is_enemy_side(side: &Side) -> bool {
	*side == Side::Enemy
}

fn one() -> u32 {
	1
}

fn is_one_u32(value: &u32) -> bool {
	*value == 1
}
