//! Games kept on disk. A record is a game's two deck lists as they were played, its seed and
//! every choice made (the engine replays them exactly), the match it is part of, plus a
//! summary for the History page. Finished games are kept to watch again (`games/` beside the
//! player's decks; the browser's local storage on the web); the running game is kept after
//! every change (`current-game.json`); and a running game can be saved at will and taken up
//! later (`saves/`).

use std::path::{Path, PathBuf};

use arbiter_x_kernel::{JournalEntry, Pending, PlayerId};
use arbiter_x_kernel_rift::pack::Manifest;
use arbiter_x_kernel_rift::{Choice, GameSetup};
use serde::{Deserialize, Serialize};

pub use arbiter_x_play::store::{
	current_path, dir, remove as remove_save, save, save_as, save_imported, saves_dir,
};
use arbiter_x_play::{exported, store};

use crate::Series;
use crate::session::{Session, me};

/// The record format; a file of another version is not listed (fields added with a default
/// keep it: older files still read).
const VERSION: u32 = 1;

/// A game, finished or not: enough to replay it, and what the History page shows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRecord {
	pub version: u32,
	/// When it ended, in seconds since 1970 (UTC).
	pub finished: u64,
	pub seed: u64,
	/// Who played the other seat ("easy bot", "tactical bot", "LAN player").
	pub bot: String,
	/// Your seat (1 when you joined a game on the local network).
	#[serde(default)]
	pub seat: u8,
	/// Deck names, yours first.
	pub deck_names: [String; 2],
	pub setup: GameSetup,
	pub journal: Vec<JournalEntry<Choice>>,
	/// You won (`Some(true)`), lost, or it was a draw (`None`).
	pub won: Option<bool>,
	pub turns: u32,
	/// Points: yours, then theirs.
	pub points: [u32; 2],
	/// The engine that played it (`arbiter_x_kernel_rift::VERSION`; empty in older files).
	#[serde(default)]
	pub engine: String,
	/// The card pack it was played with: its id and version (empty in older files and
	/// without a pack).
	#[serde(default)]
	pub pack_id: String,
	#[serde(default)]
	pub pack_version: String,
	/// The game's state hash when it was kept (its end, for a finished game): played again,
	/// the same decisions must reach it.
	#[serde(default)]
	pub state_hash: Option<u64>,
	/// The match it is a game of (a best of three), as it stood when the record was made.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub series: Option<Series>,
	/// A running game on the common server: what brings its player back to it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub online: Option<crate::lan::Kept>,
	/// When it came here from a file, in seconds since 1970: an imported game is kept as
	/// long as one that ended then, however long ago it was played.
	#[serde(default, skip_serializing_if = "is_zero")]
	pub kept: u64,
	/// Bots played both seats: a game the player watched.
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub watched: bool,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
fn is_zero(number: &u64) -> bool {
	*number == 0
}

pub use arbiter_x_play::exported::{EXTENSION as EXPORT_EXT, file_name as export_name};

/// A game as text, to send or keep: the record without what would bring its player back to
/// a server (the server's address and the game's code there stay with the player).
pub fn exported(record: &GameRecord, finished: bool) -> Result<String, String> {
	// Against a person, neither their name nor the one they gave their deck.
	let [mine, theirs] = record.deck_names.clone();
	let (bot, theirs) = match record.against_person() {
		true => (
			crate::session::LAN_OPPONENT.into(),
			"Opponent's deck".into(),
		),
		false => (record.bot.clone(), theirs),
	};
	let record = GameRecord {
		online: None,
		kept: 0,
		bot,
		deck_names: [mine, theirs],
		..record.clone()
	};
	exported::write(&record, finished)
}

/// Whether a game someone else wrote (a host's, a file's) is one to sit at: two decks, a seat
/// of the two, a regular game set as the dice and the players set it (who goes first, the
/// battlefields brought) and nothing else, and no player named but those two. The rules
/// take a setup at its word, and a seat that is not there would end the program.
pub fn regular(setup: &arbiter_x_kernel_rift::GameSetup, seat: u8) -> bool {
	use arbiter_x_kernel_rift::setup::TestOverrides;
	use arbiter_x_kernel_rift::state::Mode;
	let plain = TestOverrides {
		first_player: None,
		battlefields: Default::default(),
		..setup.overrides.clone()
	};
	setup.decks.len() == 2
		&& seat <= 1
		&& setup.mode == Mode::Duel
		&& plain == TestOverrides::default()
		&& setup
			.overrides
			.first_player
			.is_none_or(|first| first.0 <= 1)
		&& setup
			.overrides
			.battlefields
			.keys()
			.all(|player| player.0 <= 1)
		&& setup.ask_single.iter().all(|player| player.0 <= 1)
}

/// Reads an exported game, as a stranger's file: of a size, a form and a version this game
/// knows, a game of two decks and two seats, names cut to plain letters, and nothing that
/// names a server or a match. Whether the game was finished comes with it.
pub fn imported(text: &str) -> Result<(GameRecord, bool), String> {
	let (mut record, finished) = exported::read::<GameRecord>(text)?;
	if !regular(&record.setup, record.seat) || record.journal.len() > exported::ENTRIES {
		return Err("it is not a game of two players".into());
	}
	record.online = None;
	record.series = None;
	record.kept = 0;
	record.bot = exported::name(&record.bot);
	record.engine = exported::name(&record.engine);
	record.pack_id = exported::name(&record.pack_id);
	record.pack_version = exported::name(&record.pack_version);
	for name in &mut record.deck_names {
		*name = exported::name(name);
	}
	Ok((record, finished))
}

/// Keeps an imported game where the History page lists it: with the finished games, or
/// with the saves to take up.
pub fn keep_import(
	user_dir: &Path,
	record: &GameRecord,
	finished: bool,
) -> Result<PathBuf, String> {
	if finished {
		let record = GameRecord {
			kept: arbiter_x_play::host::unix_seconds(),
			..record.clone()
		};
		save_imported(user_dir, &record)
	} else {
		save_as(user_dir, record)
	}
}

/// A record on disk.
pub type Saved = store::Saved<GameRecord>;

/// The finished games kept, the newest first.
pub fn list(user_dir: &Path) -> Vec<Saved> {
	store::list(user_dir)
}

/// The games saved at will, the newest first.
pub fn saves(user_dir: &Path) -> Vec<Saved> {
	store::saves(user_dir)
}

/// The game left running, when there is one.
pub fn load_current(user_dir: &Path) -> Option<GameRecord> {
	store::load_current(user_dir)
}

impl store::Kept for GameRecord {
	const VERSION: u32 = VERSION;

	fn version(&self) -> u32 {
		self.version
	}

	fn finished(&self) -> u64 {
		self.finished
	}

	fn seed(&self) -> u64 {
		self.seed
	}
}

impl GameRecord {
	/// The record of a game that just ended (`None` while it runs).
	pub fn of(session: &Session) -> Option<GameRecord> {
		let Pending::GameOver { .. } = session.game.pending() else {
			return None;
		};
		let mut record = GameRecord::snapshot(session);
		record.online = None;
		Some(record)
	}

	/// The other seat was a person's (on the local network or online), not a bot's: taken up
	/// again without them, a bot sits there.
	pub fn against_person(&self) -> bool {
		self.bot == crate::session::LAN_OPPONENT
			|| crate::session::BotKind::named(&self.bot).is_none()
	}

	/// The game as it stands, ended or not: its setup and every decision so far replay it
	/// exactly (the running game is kept this way: `current_path`).
	pub fn snapshot(session: &Session) -> GameRecord {
		let winner = match session.game.pending() {
			Pending::GameOver { winner } => *winner,
			_ => None,
		};
		let view = session.view();
		let points = |player: PlayerId| {
			view.players
				.get(&player.to_string())
				.map_or(0, |player| player.points)
		};
		let opponent = view
			.turn_order
			.iter()
			.find(|player| **player != me())
			.copied()
			.unwrap_or(crate::session::them());
		GameRecord {
			version: VERSION,
			finished: arbiter_x_play::host::unix_seconds(),
			seed: session.seed,
			bot: session.opponent_label(),
			seat: session.seat.0,
			deck_names: session.deck_names.clone(),
			setup: session.setup.clone(),
			journal: session.game.journal().to_vec(),
			won: winner.map(|player| player == me()),
			turns: view.turn,
			points: [points(me()), points(opponent)],
			engine: arbiter_x_kernel_rift::VERSION.to_string(),
			pack_id: String::new(),
			pack_version: String::new(),
			state_hash: Some(session.game.state_hash()),
			series: None,
			online: session.link.as_ref().and_then(crate::lan::Link::kept),
			kept: 0,
			watched: session.watched(),
		}
	}

	/// The record with the match the game is part of.
	pub fn with_series(mut self, series: Option<&Series>) -> GameRecord {
		self.series = series.cloned();
		self
	}

	/// "Game 2 of a best of 3 · 1–0" for a game of a match (games won: yours, then theirs).
	pub fn match_line(&self) -> Option<String> {
		let series = self.series.as_ref()?;
		let mine = usize::from(self.seat.min(1));
		let (yours, theirs) = (series.wins[mine], series.wins[1 - mine]);
		// A finished game is already counted in the wins.
		let game = yours + theirs + u8::from(self.won.is_none() || series.drawn);
		Some(format!(
			"Game {game} of a best of {} · {yours}–{theirs}",
			series.best_of
		))
	}

	/// The record with the card pack it is played with.
	pub fn with_pack(mut self, pack: &Manifest) -> GameRecord {
		self.pack_id = pack.id.clone();
		self.pack_version = pack.version.clone();
		self
	}

	/// What differs between the engine and card pack that played it and those of now, in a
	/// few words for a toast (`None`: the same; no card pack, as with the test cards: the
	/// engine only).
	pub fn made_apart(&self, pack: Option<&Manifest>) -> Option<String> {
		if self.engine.is_empty() {
			return Some("Saved by an older version: it may differ".into());
		}
		let engine = self.engine != arbiter_x_kernel_rift::VERSION;
		let cards =
			pack.is_some_and(|pack| self.pack_id != pack.id || self.pack_version != pack.version);
		match (engine, cards) {
			(false, false) => None,
			(true, false) => Some(format!("Saved with engine {}: it may differ", self.engine)),
			(false, true) => Some(format!(
				"Saved with cards {}: it may differ",
				self.pack_version
			)),
			(true, true) => Some(format!(
				"Saved with engine {}, cards {}: it may differ",
				self.engine, self.pack_version
			)),
		}
	}

	/// Whether `hash`, reached by playing its decisions again, is not the one kept (an older
	/// record has none: never).
	pub fn hash_differs(&self, hash: u64) -> bool {
		self.state_hash.is_some_and(|kept| kept != hash)
	}

	/// "Victory", "Defeat" or "Draw".
	pub fn result(&self) -> &'static str {
		match self.won {
			Some(true) => "Victory",
			Some(false) => "Defeat",
			None => "Draw",
		}
	}

	/// The end date and time on a clock `offset` seconds east of UTC: "2026-12-14 20:47".
	pub fn when(&self, offset: i64) -> String {
		store::dated(self.finished, offset)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A game played long ago and imported now is not the first one dropped: with the
	/// history full, it stays and the oldest game that ended here goes. A file cannot name
	/// its own time of arrival.
	#[cfg(feature = "test-cards")]
	#[test]
	fn an_imported_old_game_outlives_the_pruning() {
		let user_dir = std::env::temp_dir().join(format!("axtable-import-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&user_dir);
		let games = dir(&user_dir);
		std::fs::create_dir_all(&games).unwrap();
		let now = arbiter_x_play::host::unix_seconds();
		for index in 0..store::NEWEST as u64 {
			let finished = now - 1000 + index;
			std::fs::write(
				games.join(format!("{finished}-0.json")),
				format!(r#"{{"version":0,"finished":{finished}}}"#),
			)
			.unwrap();
		}
		let deck = arbiter_x_kernel_rift::mixed_test_deck();
		let setup = GameSetup {
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides: arbiter_x_kernel_rift::TestOverrides::default(),
			ask_single: vec![PlayerId(0), PlayerId(1)],
		};
		let session = Session::new(
			std::sync::Arc::new(arbiter_x_kernel_rift::CardPool::test_pool()),
			setup,
			17,
			crate::session::BotKind::Tactical,
			["Mine".into(), "Theirs".into()],
		)
		.unwrap();
		let old = GameRecord {
			finished: 5,
			kept: u64::MAX,
			..GameRecord::snapshot(&session)
		};
		let (record, finished) = imported(&exported(&old, true).unwrap()).unwrap();
		assert_eq!(record.kept, 0, "the file's word is not taken");
		assert_eq!(record.bot, old.bot, "a bot keeps its name");
		let met = GameRecord {
			bot: "Somebody".into(),
			deck_names: ["Mine".into(), "Somebody's deck".into()],
			..old.clone()
		};
		let text = exported(&met, true).unwrap();
		assert!(
			!text.contains("Somebody"),
			"another player's name stays here"
		);
		assert!(imported(&text).unwrap().0.against_person());
		let path = keep_import(&user_dir, &record, finished).unwrap();
		assert!(path.exists(), "the imported game is kept");
		assert!(path.exists(), "it counts as the newest");
		let all = std::fs::read_dir(&games).unwrap().count();
		assert_eq!(all, store::NEWEST + 1, "it takes no played game's room");
		let shown = list(&user_dir);
		assert_eq!(shown.len(), 1);
		assert_eq!(shown[0].record.finished, 5, "its date is its own");
		let _ = std::fs::remove_dir_all(&user_dir);
	}
}
