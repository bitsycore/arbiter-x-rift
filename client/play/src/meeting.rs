//! Riftbound's side of finding the other player of a game (`arbiter_x_play::meeting`), up to
//! the choices before it (`kickoff.rs`): what this side brings, what a room shows and sets, how
//! the host makes the game and the guest checks it, and the seat of a saved game taken.

use std::sync::Arc;

use arbiter_x_kernel::{CardId, PlayerId, Policy};
use arbiter_x_kernel_rift::pack::PackKind;
use arbiter_x_kernel_rift::{CardPool, DeckList, GameSetup, Mode, TestOverrides, new_game};
use arbiter_x_play::host::entropy;
use arbiter_x_play::meeting::{self, Met, Party, Said, deck_name};
pub use arbiter_x_play::meeting::{At, Stage};

use crate::deckbuild::Catalog;
use crate::history::{GameRecord, regular};
use crate::lan::{Link, Message};
use crate::session::Session;

/// This game, for a meeting.
pub struct Rift;

pub type Meeting = meeting::Meeting<Rift>;
pub type Step = meeting::Step<Rift>;
pub type Lobby = meeting::Lobby<Terms, CardId>;
/// The other player of a room: their deck is shown by its legend.
pub type Other = meeting::Other<CardId>;

/// What this side brings, as it is now.
#[derive(Clone, Copy)]
pub struct Side<'a> {
	pub catalog: &'a Catalog,
	pub nickname: &'a str,
	/// A host's.
	pub terms: Terms,
	/// The deck now chosen, by its place in the catalog: in a room it can still change.
	pub chosen: Option<usize>,
}

/// What the host sets: how many games the match is the best of, and whether decks with banned
/// cards are turned away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
	pub best_of: u8,
	pub ban_list: bool,
}

impl Default for Terms {
	fn default() -> Terms {
		Terms {
			best_of: 1,
			ban_list: false,
		}
	}
}

/// The deck a player brings, and the rules and cards they play with (`made`).
#[derive(Clone)]
pub struct Brought {
	list: DeckList,
	made: String,
}

/// The game as the host sends it (`Message::Welcome`).
#[derive(Clone)]
pub struct Deal {
	setup: GameSetup,
	/// Deck names, P1 first.
	names: [String; 2],
	seed: u64,
	best_of: u8,
	/// The seat the guest takes in a game under way.
	seat: Option<u8>,
	made: String,
}

impl Side<'_> {
	/// The rules and every card list of this side.
	pub(crate) fn made(&self) -> String {
		let parts = self.catalog.pack.parts.iter();
		let cards = parts.filter(|part| part.kind == PackKind::Cards);
		let cards = cards.map(|part| (part.id.as_str(), part.version.as_str()));
		// Read in the order of their files' names, which each player chooses.
		let cards: std::collections::BTreeSet<_> = cards.collect();
		let rules = ("rules", arbiter_x_kernel_rift::VERSION);
		meeting::made(&std::iter::once(rules).chain(cards).collect::<Vec<_>>())
	}

	/// Whether the other player's games are played as here. An older client does not say.
	fn plays_as(&self, theirs: &str) -> Result<(), String> {
		let apart = meeting::apart(&self.made(), theirs).filter(|_| !theirs.is_empty());
		apart.map_or(Ok(()), |why| Err(why.into()))
	}

	fn pool(&self) -> Arc<CardPool> {
		Arc::new(self.catalog.pool().clone())
	}

	/// Whether a game starts from `setup`.
	fn starts(&self, setup: &GameSetup) -> Result<(), String> {
		new_game(setup.clone(), self.pool(), 0, Policy::solo())
			.map(|_| ())
			.map_err(|error| error.to_string())
	}
}

/// A game both sides agreed on.
pub struct Agreed {
	pub setup: GameSetup,
	/// The decks' names, yours first.
	pub names: [String; 2],
	pub seed: u64,
	/// Your seat.
	pub seat: PlayerId,
	pub link: Link,
	pub opponent: String,
	/// How many games the match is the best of (`Series::of`).
	pub best_of: u8,
	/// The deck you play, when it is not the one last chosen: the host started before it
	/// heard of the change.
	pub deck: Option<usize>,
}

impl Agreed {
	/// The choices before the game; `series` is the match (`Series::of(best_of)`).
	pub fn kickoff(self, series: Option<&mut crate::Series>) -> crate::kickoff::Kickoff {
		crate::kickoff::Kickoff::with_person(
			self.setup,
			self.names,
			self.seed,
			self.seat,
			self.link,
			self.opponent,
			series,
		)
	}
}

/// The seats a rule asks even for a single answer: both players', in a game with someone.
fn both() -> Vec<PlayerId> {
	vec![PlayerId(0), PlayerId(1)]
}

impl Party for Rift {
	type Message = Message;
	type Side<'a> = Side<'a>;
	type Deck = Brought;
	type Face = CardId;
	type Terms = Terms;
	type Saved = GameRecord;
	type Deal = Deal;
	type Agreed = Agreed;
	type Game = Session;

	fn say(said: Said<Rift>) -> Message {
		match said {
			Said::Hello {
				version,
				code,
				deck,
				deck_name,
				name,
			} => Message::Hello {
				version,
				code,
				deck: deck.list,
				deck_name,
				name,
				made: deck.made,
			},
			Said::Welcome { deal, host_name } => Message::Welcome {
				setup: deal.setup,
				names: deal.names,
				seed: deal.seed,
				host_name,
				best_of: deal.best_of,
				seat: deal.seat,
				made: deal.made,
			},
			Said::Lobby {
				room,
				host_name,
				deck_name,
				face,
				terms,
			} => Message::Lobby {
				room,
				host_name,
				deck_name,
				legend: face,
				best_of: terms.best_of,
				ban_list: terms.ban_list,
			},
			Said::Deck { deck, deck_name } => Message::Deck {
				deck: deck.list,
				deck_name,
				made: deck.made,
			},
			Said::Refused { reason } => Message::Refused { reason },
			Said::Chat { text } => Message::Chat { text },
		}
	}

	fn hear(message: Message) -> Option<Said<Rift>> {
		Some(match message {
			Message::Hello {
				version,
				code,
				deck: list,
				deck_name,
				name,
				made,
			} => Said::Hello {
				version,
				code,
				deck: Brought { list, made },
				deck_name,
				name,
			},
			Message::Welcome {
				setup,
				names,
				seed,
				host_name,
				best_of,
				seat,
				made,
			} => Said::Welcome {
				deal: Deal {
					setup,
					// The host's words for the two decks: shown and saved as labels.
					names: names.map(|name| deck_name(&name)),
					seed,
					best_of,
					seat,
					made,
				},
				host_name,
			},
			Message::Lobby {
				room,
				host_name,
				deck_name,
				legend,
				best_of,
				ban_list,
			} => Said::Lobby {
				room,
				host_name,
				deck_name,
				face: legend,
				terms: Terms {
					best_of: if best_of == 3 { 3 } else { 1 },
					ban_list,
				},
			},
			Message::Deck {
				deck: list,
				deck_name,
				made,
			} => Said::Deck {
				deck: Brought { list, made },
				deck_name,
			},
			Message::Refused { reason } => Said::Refused { reason },
			Message::Chat { text } => Said::Chat { text },
			_ => return None,
		})
	}

	fn nickname(side: Side) -> String {
		side.nickname.to_string()
	}

	fn chosen(side: Side) -> Option<usize> {
		side.chosen
	}

	fn terms(side: Side) -> Terms {
		side.terms
	}

	fn deck(side: Side, place: usize) -> Result<(Brought, String), String> {
		let deck = side.catalog.decks.get(place).ok_or("no such deck")?;
		match (&deck.list, &deck.problem) {
			(Some(list), None) => {
				let (list, made) = (list.clone(), side.made());
				Ok((Brought { list, made }, deck.label.clone()))
			}
			(_, problem) => Err(format!(
				"{}: {}",
				deck.label,
				problem.as_deref().unwrap_or("unreadable")
			)),
		}
	}

	fn face(deck: &Brought) -> CardId {
		deck.list.legend.clone()
	}

	fn deal(side: Side, decks: [(Brought, String); 2]) -> Result<Deal, String> {
		let [(mine, my_name), (theirs, their_name)] = decks;
		side.plays_as(&theirs.made)?;
		let setup = GameSetup {
			ask_single: both(),
			mode: Mode::Duel,
			decks: vec![mine.list, theirs.list],
			overrides: TestOverrides::default(),
		};
		let banned = |deck| side.catalog.holds_banned(deck);
		if side.terms.ban_list && setup.decks.iter().any(banned) {
			return Err("a deck holds a banned card, and the ban list is on".into());
		}
		side.starts(&setup)?;
		Ok(Deal {
			setup,
			names: [my_name, their_name],
			seed: entropy(),
			best_of: side.terms.best_of,
			seat: None,
			made: side.made(),
		})
	}

	fn check(side: Side, deal: &Deal, place: usize) -> Result<(), String> {
		side.plays_as(&deal.made)?;
		let list = Rift::deck(side, place)?.0.list;
		let setup = &deal.setup;
		if setup.decks.len() != 2 || setup.decks[1] != list {
			return Err("it changed your deck".into());
		}
		if setup.mode != Mode::Duel
			|| setup.overrides != TestOverrides::default()
			|| setup.ask_single != both()
			|| !matches!(deal.best_of, 1 | 3)
		{
			return Err("it is not a regular game".into());
		}
		side.starts(setup)
			.map_err(|error| format!("it can't start: {error}"))
	}

	fn agreed(_: Side, deal: Deal, met: Met<Rift>) -> Agreed {
		let mut names = deal.names;
		if !met.host {
			names.reverse();
		}
		Agreed {
			setup: deal.setup,
			names,
			seed: deal.seed,
			seat: PlayerId(u8::from(!met.host)),
			link: met.link,
			opponent: met.opponent,
			best_of: deal.best_of,
			deck: met.deck,
		}
	}

	fn under_way(deal: &Deal) -> bool {
		deal.seat.is_some()
	}

	/// With the deck and the hand that seat has; the host is asked for every choice made so
	/// far.
	fn take_seat(
		side: Side,
		deal: Deal,
		link: Link,
		opponent: String,
	) -> Result<(Session, String), String> {
		let seat = deal.seat.unwrap_or(1);
		let checked = if regular(&deal.setup, seat) {
			side.plays_as(&deal.made).and_then(|()| {
				side.starts(&deal.setup)
					.map_err(|error| format!("it can't start: {error}"))
			})
		} else {
			Err("it is not a regular game".into())
		};
		checked.map_err(|why| format!("The host's game can't be played: {why}."))?;
		let mut names = deal.names;
		if seat == 1 {
			names.reverse();
		}
		let playing = names[0].clone();
		let (pool, seat) = (side.pool(), PlayerId(seat));
		let mut session = Session::lan(pool, deal.setup, deal.seed, seat, names, link, opponent)
			.map_err(|error| format!("The host's game can't start: {error}."))?;
		session.take_seat();
		Ok((session, playing))
	}

	/// The game goes back on the table, waiting for the guest to catch up.
	fn seat_guest(
		side: Side,
		record: &GameRecord,
		mut link: Link,
		opponent: String,
	) -> Result<Session, String> {
		let mut session = match Session::restore_facing(side.pool(), record, &opponent) {
			Ok(session) => session,
			Err(error) => {
				link.send(&Message::Refused {
					reason: format!("the saved game can't be played again: {error}"),
				});
				return Err(format!("This save can't be taken up: {error}"));
			}
		};
		let mut names = record.deck_names.clone();
		if record.seat != 0 {
			names.reverse();
		}
		link.send(&Message::Welcome {
			setup: record.setup.clone(),
			names,
			seed: record.seed,
			host_name: side.nickname.to_string(),
			best_of: 1,
			seat: Some(1 - record.seat.min(1)),
			made: side.made(),
		});
		session.host_saved(link, opponent);
		Ok(session)
	}
}
