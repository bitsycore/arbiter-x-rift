//! Riftbound in the client: its pages (hub, decks, deck builder, settings), its table and the
//! session that plays a game on the engine. Everything here may name the Riftbound engine; the
//! window hosts and the shared drawing tools outside this module never do.
//!
//! Packs are loaded at runtime (default `games/riftbound/data/packs`, else `riftbound.axpak`, in the
//! current directory then next to the program). Card art comes from art packs (`kind: arts`, as
//! `riftbound-arts.axpak` or inside any `*.axpak`), read from the same places as the packs and
//! from `target/art`. Without any, cards are drawn. The window may have any shape: the design
//! height is 900 units and the width follows the window between 1280 and 2400.
//! Mouse: drag a card onto a highlighted place or target to play it or use it (clicks never
//! play), drag ready units where they go and Confirm, click a highlighted card or button to
//! answer; right click on a card shows it whole (the card sheet), elsewhere it cancels. Keys: Space ends the turn
//! or passes, T tips (every choice listed), A card style, U undo, N next game, M deck menu,
//! Esc cancel or quit.

pub mod app;
pub mod art;
pub mod board;
mod client;
pub mod domains;
pub mod front;
pub mod inspect;
pub mod launch;
pub mod paint;
pub mod settings;
pub mod sizes;
pub mod theme;

// The game below its screen, under the names the table calls it by.
pub use arbiter_x_play_rift::{
	Series, deckbuild, history, keywords, lan, question, review, session, stats,
};
