//! Riftbound in a terminal, on this crate alone: the smallest client. Shows what one needs
//! and in what order.
//!
//! `cargo run -p arbiter-x-play-rift --example terminal [auto]` from `games/riftbound`
//! (`auto`: the first answer each time, with no one at the keyboard).

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use arbiter_x_kernel::{Pending, PlayerId};
use arbiter_x_kernel_rift::{GameSetup, Mode, TestOverrides};
use arbiter_x_play_rift::deckbuild::Catalog;
use arbiter_x_play_rift::history::GameRecord;
use arbiter_x_play_rift::question::question_of;
use arbiter_x_play_rift::session::{BotKind, Session};
use arbiter_x_play_rift::stats::Reader;

fn main() -> Result<(), String> {
	let auto = std::env::args().any(|arg| arg == "auto");
	// The cards and decks: the packs, and a folder for the player's own files.
	let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/packs");
	let own = std::env::temp_dir().join("axplay-terminal");
	let catalog = Catalog::read(&[packs], own, &[])?;
	let decks: Vec<_> = catalog
		.decks
		.iter()
		.filter(|deck| deck.problem.is_none())
		.filter_map(|deck| Some((deck.label.clone(), deck.list.clone()?)))
		.take(2)
		.collect();
	let [mine, theirs] = &decks[..] else {
		return Err("two decks are needed".into());
	};

	let setup = GameSetup {
		ask_single: vec![PlayerId(0)],
		mode: Mode::Duel,
		decks: vec![mine.1.clone(), theirs.1.clone()],
		overrides: TestOverrides::default(),
	};
	let names = [mine.0.clone(), theirs.0.clone()];
	let mut session = Session::new(
		Arc::new(catalog.pool().clone()),
		setup,
		7,
		BotKind::Novice,
		names,
	)?;
	session.bot_delay = Duration::ZERO;

	while !matches!(session.game.pending(), Pending::GameOver { .. }) {
		// The bot thinks beside this loop.
		if !session.human_turn() {
			session.tick(false);
			std::thread::sleep(Duration::from_millis(1));
			continue;
		}
		tell(&mut session);
		if let Some(question) = question_of(&session) {
			println!("? {}", question.text);
		}
		let legal = session.legal();
		let picked = if auto {
			0
		} else {
			for (number, choice) in legal.iter().enumerate() {
				println!("  {number}: {}", session.label(choice));
			}
			ask(legal.len())
		};
		session.apply(legal[picked].clone());
	}
	tell(&mut session);

	// The finished game in numbers.
	let record = GameRecord::of(&session).ok_or("not finished")?;
	let read = Reader::read(session.pool.clone(), &record)?;
	for (side, name) in read.sides.iter().zip(&session.deck_names) {
		println!("{name}: {} cards played", side.played());
	}
	Ok(())
}

/// Prints what the log says since the last time.
fn tell(session: &mut Session) {
	for line in session.log.drain(..) {
		// The room a window keeps for a small card before its name.
		println!("{}", line.text);
	}
}

/// A number below `count` from the keyboard; the first answer once it is closed.
fn ask(count: usize) -> usize {
	loop {
		print!("> ");
		let _ = std::io::stdout().flush();
		let mut line = String::new();
		if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
			return 0;
		}
		match line.trim().parse() {
			Ok(number) if number < count => return number,
			_ => println!("0 to {}", count - 1),
		}
	}
}
