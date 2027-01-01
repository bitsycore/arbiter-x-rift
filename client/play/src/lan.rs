//! Games with another player: what this game says over the link, and the link itself
//! (`arbiter-x-relay-client`: a code on the local network, or the common server from anywhere, with
//! a connection that outlives a cut and the app closing).
//!
//! Both clients run the same engine with the same setup and seed (lockstep): only choices go
//! over the wire, each with the journal length before it and the state hash after it, so a
//! client that drifts is told at once. An undo is asked of the other player first; both games
//! go back together once they agree.
//!
//! The server's address is a setting (`Settings::server`), `DEFAULT_SERVER` unless the
//! player chose another. A game taken up from its save asks the server for its seat, and the
//! two clients compare their games and send what one lacks (`Message::Sync`, `History`;
//! `session/remote.rs`).

use arbiter_x_kernel_rift::{Choice, DeckList, GameSetup};
use serde::{Deserialize, Serialize};

pub use arbiter_x_play::chat::LINE_MAX as CHAT_MAX;
pub use arbiter_x_play::meeting::{NAME_MAX, player_id, shown_name};
#[cfg(any(test, feature = "testing"))]
pub use arbiter_x_relay_client::{Greeting, ONLINE_CODE_LEN, greeting};
pub use arbiter_x_relay_client::{
	Kept, Net, PROTOCOL, ReportFile, Room, RoomRow, Rooms, SERVER_MAX, Standing, WRONG_PASS,
	clean_code, plain_name, player_tag, room_name, room_pass, server_address,
};
#[cfg(all(any(test, feature = "testing"), not(target_arch = "wasm32")))]
pub use arbiter_x_relay_client::{Limits, test_server, test_server_with};

/// The link, and a game hosted or joined, with this game's messages.
pub type Link = arbiter_x_relay_client::Link<Message>;
pub type Host = arbiter_x_relay_client::Host<Message>;
pub type Join = arbiter_x_relay_client::Join<Message>;

/// The common server every client meets on unless its player set another (empty: none).
/// One path per game on the project's host; the server behind it is the same for all.
pub const DEFAULT_SERVER: &str = "wss://ax.bitsycore.com/endpoints/riftbound/";

/// Two clients talk only when they speak the same version.
pub const VERSION: u32 = 15;

impl arbiter_x_relay_client::Talk for Message {
	const VERSION: u32 = VERSION;
	const PORTS: [u16; 4] = [47842, 47843, 47844, 47845];
}

/// What the two clients say to each other.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
pub enum Message {
	/// The guest, once connected: its deck.
	Hello {
		version: u32,
		code: String,
		deck: DeckList,
		deck_name: String,
		/// The guest's nickname (may be empty).
		#[serde(default)]
		name: String,
		/// The rules and the card list the sender plays with (`meeting::made`): none from an
		/// older client.
		#[serde(default, skip_serializing_if = "String::is_empty")]
		made: String,
	},
	/// The host's answer: the game (the host is P1) and its seed; the dice come from the seed.
	Welcome {
		setup: GameSetup,
		/// Deck names, P1 first.
		names: [String; 2],
		seed: u64,
		/// The host's nickname (may be empty).
		#[serde(default)]
		host_name: String,
		/// How many games the match is the best of (1, or 3: battlefields are chosen).
		#[serde(default = "one_game")]
		best_of: u8,
		/// A game under way, from the host's save: the seat the guest takes in it (the
		/// guest then asks for its choices so far: `Sync`, `History`). None: a new game.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		seat: Option<u8>,
		/// The rules and the card list the sender plays with (`meeting::made`): none from an
		/// older client.
		#[serde(default, skip_serializing_if = "String::is_empty")]
		made: String,
	},
	/// A match of several games: the battlefield the sender brings to the next game.
	Battlefield { card: arbiter_x_kernel::CardId },
	/// A match of several games: the sender's deck for the next game, sideboarded (its
	/// registered deck with cards swapped; rules: deck.sideboard).
	Sideboard { deck: DeckList },
	/// The host, after the guest's `Hello`: the two wait in the host's room (they may talk)
	/// until the host starts the game, which `Welcome` then says. Said again when the host
	/// changes its deck or the match.
	Lobby {
		/// The room's name (may be empty) and the host's nickname (may be empty).
		#[serde(default)]
		room: String,
		#[serde(default)]
		host_name: String,
		/// The host's deck, as the room shows it: its name and its legend.
		#[serde(default)]
		deck_name: String,
		#[serde(default)]
		legend: Option<arbiter_x_kernel::CardId>,
		/// How many games the match is the best of.
		#[serde(default = "one_game")]
		best_of: u8,
		/// The host's ban list is on: a deck with a banned card starts no game.
		#[serde(default)]
		ban_list: bool,
	},
	/// The guest, in the host's room: the deck it changed to.
	Deck {
		deck: DeckList,
		deck_name: String,
		/// The rules and the card list the sender plays with (`meeting::made`): none from an
		/// older client.
		#[serde(default, skip_serializing_if = "String::is_empty")]
		made: String,
	},
	/// The host turns the guest away.
	Refused { reason: String },
	/// The dice winner's choice: the seat that goes first.
	Pick { first: u8 },
	/// A choice made, `at` journal entries in; `hash` is the state after it.
	Choice {
		at: usize,
		choice: Choice,
		hash: u64,
	},
	/// The sender gives up.
	Concede,
	/// The sender asks to go back to journal entry `to`, asked `at` entries in.
	UndoAsk { to: usize, at: usize },
	/// The answer: yes, both games went back to `to` (`hash` is the state after it).
	UndoAnswer { yes: bool, to: usize, hash: u64 },
	/// A chat line.
	Chat { text: String },
	/// After one of the two came back from a saved game: which game of the match the
	/// sender is at (its seed), how far it is (journal entries), and its state there. A
	/// sender choosing before a game says that game, at 0.
	Sync { game: u64, len: usize, hash: u64 },
	/// The answer to a `Sync` that is behind: the entries it lacks, from entry `from`, in
	/// parts; the last part carries the state after them.
	History {
		from: usize,
		entries: Vec<arbiter_x_kernel::JournalEntry<Choice>>,
		#[serde(default)]
		hash: Option<u64>,
	},
}

fn one_game() -> u8 {
	1
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The default server is an address a client may use, as it is written.
	#[test]
	fn the_default_server_is_a_safe_address() {
		assert!(
			DEFAULT_SERVER.is_empty()
				|| server_address(DEFAULT_SERVER).as_deref() == Ok(DEFAULT_SERVER)
		);
	}

	/// What goes over the wire, message by message: a client of another build reads it, so
	/// another shape is another `VERSION`.
	#[test]
	fn the_messages_are_written_as_the_version_says() {
		use arbiter_x_kernel::{JournalEntry, PlayerId};
		assert_eq!(VERSION, 15);
		let said = |message: Message| serde_json::to_string(&message).unwrap();
		let said_of = [
			(Message::Pick { first: 1 }, r#"{"say":"pick","first":1}"#),
			(Message::Concede, r#"{"say":"concede"}"#),
			(
				Message::Refused {
					reason: "no".into(),
				},
				r#"{"say":"refused","reason":"no"}"#,
			),
			(
				Message::Chat { text: "hi".into() },
				r#"{"say":"chat","text":"hi"}"#,
			),
			(
				Message::Choice {
					at: 3,
					choice: Choice::Pass,
					hash: 7,
				},
				r#"{"say":"choice","at":3,"choice":{"choice":"pass"},"hash":7}"#,
			),
			(
				Message::UndoAsk { to: 1, at: 2 },
				r#"{"say":"undo_ask","to":1,"at":2}"#,
			),
			(
				Message::UndoAnswer {
					yes: true,
					to: 1,
					hash: 5,
				},
				r#"{"say":"undo_answer","yes":true,"to":1,"hash":5}"#,
			),
			(
				Message::Sync {
					game: 9,
					len: 2,
					hash: 5,
				},
				r#"{"say":"sync","game":9,"len":2,"hash":5}"#,
			),
			(
				Message::History {
					from: 0,
					entries: vec![JournalEntry::Concede {
						player: PlayerId(1),
					}],
					hash: None,
				},
				r#"{"say":"history","from":0,"entries":[{"input":"concede","player":"P2"}],"hash":null}"#,
			),
			(
				Message::Lobby {
					room: "R".into(),
					host_name: "Ann".into(),
					deck_name: "D".into(),
					legend: None,
					best_of: 3,
					ban_list: true,
				},
				r#"{"say":"lobby","room":"R","host_name":"Ann","deck_name":"D","legend":null,"best_of":3,"ban_list":true}"#,
			),
		];
		for (message, text) in said_of {
			assert_eq!(said(message), text);
		}
	}

	/// Every message as it is written: read from its text and written again, it is the same.
	#[test]
	fn every_message_is_written_as_it_is_read() {
		let texts = [
			r#"{"say":"hello","version":15,"code":"AB","deck":{"legend":"a","champion":"b","main_deck":["c"],"rune_deck":["d"],"battlefields":["e"]},"deck_name":"D","name":"Bo","made":"rules 1"}"#,
			r#"{"say":"welcome","setup":{"mode":"duel","decks":[{"legend":"a","champion":"b","main_deck":["c"],"rune_deck":["d"],"battlefields":["e"]},{"legend":"a","champion":"b","main_deck":["c"],"rune_deck":["d"],"battlefields":["e"]}],"overrides":{"first_player":null,"skip_mulligan":false,"points":{},"battlefield_controllers":{},"skip_deck_validation":false},"ask_single":["P1","P2"]},"names":["D","E"],"seed":9,"host_name":"Ann","best_of":3,"seat":1,"made":"rules 1"}"#,
			r#"{"say":"battlefield","card":"e"}"#,
			r#"{"say":"sideboard","deck":{"legend":"a","champion":"b","main_deck":["c"],"rune_deck":["d"],"battlefields":["e"]}}"#,
			r#"{"say":"deck","deck":{"legend":"a","champion":"b","main_deck":["c"],"rune_deck":["d"],"battlefields":["e"]},"deck_name":"D"}"#,
			r#"{"say":"refused","reason":"no"}"#,
			r#"{"say":"choice","at":3,"choice":{"choice":"pass"},"hash":7}"#,
			r#"{"say":"concede"}"#,
			r#"{"say":"undo_ask","to":1,"at":2}"#,
			r#"{"say":"undo_answer","yes":true,"to":1,"hash":5}"#,
			r#"{"say":"chat","text":"hi"}"#,
			r#"{"say":"sync","game":9,"len":2,"hash":5}"#,
			r#"{"say":"history","from":0,"entries":[{"input":"choice","player":"P1","choice":{"choice":"pass"}},{"input":"concede","player":"P2"}],"hash":null}"#,
			r#"{"say":"history","from":2,"entries":[],"hash":5}"#,
		];
		for text in texts {
			let message: Message = serde_json::from_str(text).expect(text);
			assert_eq!(serde_json::to_string(&message).expect("text"), text);
		}
	}
}
