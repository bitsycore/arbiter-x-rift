//! Riftbound below its screen: everything a client of the game needs that draws nothing, on
//! the engine (`arbiter-x-kernel-rift`), its bots and what every game's client shares
//! (`arbiter-x-play`). AxTable's table is one client of it; another toolkit, a terminal or a
//! server's side builds on it the same way.
//!
//! - [`session`]: a game in progress: who plays, the legal choices, the narrated log, undo, a
//!   finished game watched again. A client shows `Session::view` and sends choices from
//!   `Session::legal`; `session::set_seat` says who sits at this screen.
//! - [`meeting`]: finding the other player: a room, a code, a seat in a saved game.
//! - [`kickoff`]: before a game: the dice, a match's battlefields, sideboarding.
//! - [`question`]: what the player is asked, in words, with its card.
//! - [`thinker`]: the bots, thinking beside the program.
//! - [`lan`]: games with another player, on the local network or through the relay.
//! - [`deckbuild`], [`packs`]: the cards, the decks, a deck being built, the packs read, shipped and
//!   installed.
//! - [`history`]: games kept, saved, exported and imported.
//! - [`stats`], [`review`]: a finished game in numbers, every game together, the key moments.
//! - [`subject`]: the cards and places a question is about, where a spell moves its units.
//! - [`keywords`]: what a keyword means.
//! - [`art`]: where card images are online, and which addresses may be asked.

pub mod art;
pub mod deckbuild;
pub mod history;
pub mod keywords;
pub mod kickoff;
pub mod lan;
pub mod meeting;
pub mod packs;
pub mod question;
pub mod review;
pub mod session;
pub mod stats;
pub mod subject;
pub mod thinker;

/// A match of several games, with this game's decks.
pub type Series = arbiter_x_play::series::Series<arbiter_x_kernel_rift::DeckList>;

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
