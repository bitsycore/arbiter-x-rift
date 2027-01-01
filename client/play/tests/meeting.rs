//! Two players meet, agree on a match, choose what comes before its game and play, with no
//! client above: what another interface would do.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arbiter_x_kernel::PlayerId;
use arbiter_x_play_rift::Series;
use arbiter_x_play_rift::deckbuild::Catalog;
use arbiter_x_play_rift::kickoff::{self, Kickoff};
use arbiter_x_play_rift::lan::{Room, test_server};
use arbiter_x_play_rift::meeting::{At, Meeting, Side, Stage, Step, Terms};
use arbiter_x_play_rift::session::{Session, me, them};

const PATIENCE: Duration = Duration::from_secs(60);

fn catalog() -> Option<Catalog> {
	let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/packs");
	let own = std::env::temp_dir().join("axplay-meeting-none");
	packs
		.exists()
		.then(|| Catalog::read(&[packs], own, &[]).unwrap())
}

fn side<'a>(catalog: &'a Catalog, nickname: &'a str, chosen: usize) -> Side<'a> {
	Side {
		catalog,
		nickname,
		terms: Terms {
			best_of: 3,
			ban_list: false,
		},
		chosen: Some(chosen),
	}
}

/// Answers whatever is asked before the game, first choice each time.
fn choose(mut kickoff: Kickoff, catalog: &Catalog, series: &Series) -> Session {
	let pool = Arc::new(catalog.pool().clone());
	let started = Instant::now();
	loop {
		assert!(started.elapsed() < PATIENCE, "no game");
		if kickoff.choosing() && kickoff.picked(me()).is_none() {
			let fields = kickoff.fields_of(me());
			let (card, _) = fields.iter().find(|(_, free)| *free).unwrap();
			kickoff.bring(card);
		} else if !kickoff.choosing() && kickoff.settled() && kickoff.you_won() {
			kickoff.choose_first(them());
			return kickoff.start(pool, them()).unwrap();
		}
		match kickoff.tick(|| pool.clone(), Some(series)) {
			kickoff::Step::Waits => std::thread::sleep(Duration::from_millis(2)),
			kickoff::Step::Starts(first) => return kickoff.start(pool, first).unwrap(),
			kickoff::Step::Left(why) => panic!("{why}"),
		}
	}
}

/// Plays until exactly `steps` answers are in, and says where the game stands. The count is
/// read after every answer: a tick may give one by itself (a window passed).
fn play(session: &mut Session, steps: usize) -> u64 {
	let started = Instant::now();
	loop {
		assert!(started.elapsed() < PATIENCE, "{:?}", session.status);
		if session.game.journal().len() == steps {
			return session.game.state_hash();
		}
		if session.tick(false) {
			continue;
		}
		if session.human_turn() {
			let choice = session.legal()[0].clone();
			session.apply(choice);
		} else {
			std::thread::sleep(Duration::from_millis(1));
		}
	}
}

/// A room online: the guest changes its deck there, both talk, the host starts, and the two
/// games stand the same.
#[test]
fn a_room_up_to_the_game() {
	let Some(catalog) = catalog() else {
		return;
	};
	let server = test_server();
	let room = Room {
		name: "Ann's room".into(),
		..Room::default()
	};
	let at = At::Online {
		address: &server,
		id: &"a".repeat(32),
	};
	let mut host = Meeting::room(at, 0, room).unwrap();
	let started = Instant::now();
	let code = loop {
		assert!(started.elapsed() < PATIENCE);
		host.tick(side(&catalog, "Ann", 0));
		match host.stage() {
			Stage::Hosting(code) if !code.is_empty() => break code.clone(),
			_ => std::thread::sleep(Duration::from_millis(2)),
		}
	};
	// The guest, on its own thread (a seat is its thread's).
	let guest = std::thread::spawn(move || {
		let catalog = self::catalog().unwrap();
		let at = At::Online {
			address: &server,
			id: &"b".repeat(32),
		};
		let mut meeting = Meeting::join(at, 1, code, "").unwrap();
		let started = Instant::now();
		let mut spoke = false;
		let agreed = loop {
			assert!(started.elapsed() < PATIENCE);
			match meeting.tick(side(&catalog, "Bo", 2)) {
				Step::Agreed(agreed) => break agreed,
				Step::Failed(why) => panic!("{why}"),
				_ => std::thread::sleep(Duration::from_millis(2)),
			}
			if !spoke && let Some(lobby) = meeting.lobby() {
				assert_eq!(lobby.room, "Ann's room");
				assert_eq!((lobby.host, lobby.terms.best_of), (false, 3));
				meeting.say("ready");
				spoke = true;
			}
		};
		assert_eq!(agreed.opponent, "Ann");
		assert_eq!(agreed.seat, PlayerId(1));
		assert_eq!(agreed.names[0], catalog.decks[2].label);
		let mut series = Series::of(agreed.best_of).unwrap();
		let kickoff = agreed.kickoff(Some(&mut series));
		let mut session = choose(kickoff, &catalog, &series);
		play(&mut session, 12)
	});
	let heard = |meeting: &Meeting| {
		meeting.lobby().is_some_and(|lobby| {
			let theirs = |line: &arbiter_x_play::chat::Line| {
				line.mine == Some(false) && line.text == "ready"
			};
			let deck = lobby.other.as_ref().map(|other| other.deck.as_str());
			lobby.chat.lines.iter().any(theirs) && deck == Some(catalog.decks[2].label.as_str())
		})
	};
	while !heard(&host) {
		assert!(started.elapsed() < PATIENCE, "the guest never spoke");
		host.tick(side(&catalog, "Ann", 0));
		std::thread::sleep(Duration::from_millis(2));
	}
	let Step::Agreed(agreed) = host.start(side(&catalog, "Ann", 0)) else {
		panic!("no game agreed");
	};
	assert_eq!((agreed.opponent.as_str(), agreed.seat), ("Bo", PlayerId(0)));
	let mut series = Series::of(agreed.best_of).unwrap();
	let kickoff = agreed.kickoff(Some(&mut series));
	let mut session = choose(kickoff, &catalog, &series);
	let mine = play(&mut session, 12);
	// The last answer may still be on its way: the link is served until the guest is done.
	while !guest.is_finished() {
		session.tick(true);
		std::thread::sleep(Duration::from_millis(1));
	}
	assert_eq!(guest.join().unwrap(), mine);
}

/// A guest who comes to a room with a password, giving none, is asked for it.
#[test]
fn a_room_asks_for_its_password() {
	let Some(catalog) = catalog() else {
		return;
	};
	let server = test_server();
	let ids = ["a", "b"].map(|letter| letter.repeat(32));
	let at = |id| At::Online {
		address: &server,
		id,
	};
	let room = Room {
		pass: "secret".into(),
		..Room::default()
	};
	let mut host = Meeting::room(at(&ids[0]), 0, room).unwrap();
	let started = Instant::now();
	let mut guest: Option<Meeting> = None;
	loop {
		assert!(started.elapsed() < PATIENCE);
		host.tick(side(&catalog, "Ann", 0));
		if let Stage::Hosting(code) = host.stage()
			&& !code.is_empty()
			&& guest.is_none()
		{
			guest = Some(Meeting::join(at(&ids[1]), 1, code.clone(), "wrong").unwrap());
		}
		match guest
			.as_mut()
			.map(|guest| guest.tick(side(&catalog, "Bo", 1)))
		{
			Some(Step::AsksPass { wrong, .. }) => {
				assert!(wrong);
				return;
			}
			Some(Step::Failed(why)) => panic!("{why}"),
			Some(Step::Agreed(_)) => panic!("let in"),
			_ => std::thread::sleep(Duration::from_millis(2)),
		}
	}
}
