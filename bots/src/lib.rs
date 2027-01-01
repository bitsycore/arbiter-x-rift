//! # arbiter-x-kernel-rift-bots
//!
//! Riftbound's bots: `EagerBot` (acts often, shows every mechanic) and `TacticalBot` (plays with a
//! target or place in mind; habits in `Tuning`). The game-agnostic `Decider`, `RandomBot` and
//! `play` are in `arbiter-x-kernel`.

mod eager;
mod reads;
pub mod search;
mod tactical;
mod tuning;

pub use eager::EagerBot;
pub use tactical::TacticalBot;
pub use tuning::Tuning;

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
