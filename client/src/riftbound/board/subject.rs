//! What the open question is about (`arbiter_x_play_rift::subject`), by the elements of the
//! board.

pub use arbiter_x_play_rift::subject::{Moved, Spot, asks_legend, looked_at, moves};

use super::Key;
use crate::riftbound::session::Session;

/// An element the question is about: lit and ringed, no answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
	pub key: Key,
	/// What it is, on a chip ("Dying", "Kept"); none where the ring says enough.
	pub word: Option<&'static str>,
}

impl From<Spot> for Key {
	fn from(spot: Spot) -> Key {
		match spot {
			Spot::Object(id) => Key::Object(id),
			Spot::Place(place) => Key::Place(place),
		}
	}
}

/// What the question asked of the player is about.
pub fn subjects(session: &Session) -> Vec<Subject> {
	arbiter_x_play_rift::subject::subjects(session)
		.into_iter()
		.map(|about| Subject {
			key: about.spot.into(),
			word: about.word,
		})
		.collect()
}

/// What the cards picked for the card being played are for.
pub fn roles(session: &Session) -> Vec<(Key, &'static str)> {
	arbiter_x_play_rift::subject::roles(session)
		.into_iter()
		.map(|(spot, role)| (spot.into(), role))
		.collect()
}
