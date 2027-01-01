//! `AX_TRACE=1`: how a self-play game failed or hit the cap, and each answer of a puzzle's bot.

use arbiter_x_kernel_rift::Game;

/// Whether the environment asks for it.
pub(crate) fn on() -> bool {
	std::env::var_os("AX_TRACE").is_some()
}

/// The last events and answers of a game, and what it waits for, on stderr.
pub(crate) fn last(game: &Game) {
	let (log, journal) = (game.log(), game.journal());
	for event in &log[log.len().saturating_sub(60)..] {
		eprintln!("EVENT {event:?}");
	}
	for entry in &journal[journal.len().saturating_sub(40)..] {
		eprintln!("CHOICE {entry:?}");
	}
	eprintln!(
		"PENDING {:?} (turn {}, {} decisions)",
		game.pending(),
		game.state().turn.number,
		journal.len()
	);
}
