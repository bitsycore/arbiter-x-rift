//! Whole games played by clicks and drags only.

use super::*;

/// Plays whole games with clicks only: the tactical bot picks for the human, and the test
/// clicks the element that offers that choice (a board anchor first, else its list button).
#[test]
fn games_play_to_the_end_with_clicks() {
	for seed in 0..6 {
		play_by_clicks(test_app(seed), seed);
	}
}

/// The same with real decks, when the packs are in the checkout.
#[test]
fn real_games_play_to_the_end_with_clicks() {
	let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/packs");
	if !packs.exists() {
		return;
	}
	for (seed, (yours, theirs)) in [
		("ogn-251-298", "ogn-265-298"),
		("ogs-017-024", "ogs-023-024"),
		("ogs-021-024", "ogs-019-024"),
	]
	.into_iter()
	.enumerate()
	{
		let mut app = App::new(real_cards(), seed as u64);
		app.react_time = None;
		let decks = (
			find_deck(&app, yours).unwrap(),
			find_deck(&app, theirs).unwrap(),
		);
		app.start(Some(decks), BotKind::Tactical).unwrap();
		play_by_clicks(app, seed as u64);
	}
}

/// Every playable deck of the packs plays a whole game against the next one, by clicks and
/// drags only (ignored: about a minute; `cargo test --release every_deck -- --ignored`).
#[test]
#[ignore = "about a minute"]
fn every_deck_plays_by_clicks() {
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 0);
	let decks = playable_decks(&app);
	let names: Vec<String> = match &app.cards {
		Cards::Pack(catalog) => decks
			.iter()
			.map(|index| catalog.decks[*index].label.clone())
			.collect(),
		#[cfg(feature = "test-cards")]
		Cards::Test => Vec::new(),
	};
	for (position, yours) in decks.iter().enumerate() {
		let theirs = decks[(position + 1) % decks.len()];
		let seed = 100 + position as u64;
		eprintln!(
			"{seed}: {} against {}",
			names[position],
			names[(position + 1) % decks.len()]
		);
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		app.start(Some((*yours, theirs)), BotKind::Tactical)
			.unwrap();
		play_by_clicks(app, seed);
	}
}

/// The compact layout of a phone plays whole games by clicks too (four deck pairs).
#[test]
fn phone_games_play_by_clicks() {
	if !packs().exists() {
		return;
	}
	let app = App::new(real_cards(), 0);
	let decks = playable_decks(&app);
	for position in 0..4.min(decks.len()) {
		let seed = 300 + position as u64;
		let mut app = App::new(real_cards(), seed);
		app.react_time = None;
		app.set_size(crate::fit(390.0, 844.0).0, crate::design::HEIGHT);
		assert!(board::is_compact(app.width));
		app.start(
			Some((decks[position], decks[(position + 5) % decks.len()])),
			BotKind::Tactical,
		)
		.unwrap();
		play_by_clicks(app, seed);
	}
}

/// The dice for who goes first: they roll, the winner chooses, and the game starts with
/// that player first; the mulligan says who.
/// Two clients on this machine meet by code, roll the same dice, and play a whole game in
/// lockstep: both end with the same journal and state. Each client runs in its own thread
/// (the seat at the screen is per thread).
#[test]
fn lan_game_plays_between_two_clients() {
	if !packs().exists() {
		return;
	}
	use std::sync::mpsc::channel;
	let (code_tx, code_rx) = channel::<String>();
	// The second game of the match: each player goes on by themself, chooses a battlefield
	// they have not brought yet, and gets the other's.
	let both = std::sync::Arc::new(std::sync::Barrier::new(2));
	let next_game = |app: &mut App, name: &'static str, both: &std::sync::Barrier| {
		app.refresh();
		let series = app.series.as_ref().expect("a match");
		assert_eq!(series.wins[0] + series.wins[1], 1, "{name}");
		assert_eq!(
			app.session
				.as_ref()
				.unwrap()
				.setup
				.overrides
				.battlefields
				.len(),
			2
		);
		app.next_game();
		let started = std::time::Instant::now();
		loop {
			app.tick();
			let kickoff = app.kickoff.as_ref().expect("the next game's battlefields");
			if !kickoff.choosing() {
				break;
			}
			if kickoff.picked(crate::riftbound::session::me()).is_none() {
				let fields = app.kickoff_fields();
				assert_eq!(fields.iter().filter(|field| !field.free).count(), 1);
				let rect = fields.iter().find(|field| field.free).unwrap().rect;
				click(app, rect.center_x(), rect.center_y());
			}
			assert!(
				started.elapsed() < Duration::from_secs(20),
				"{name}: no battlefield from the other player"
			);
			std::thread::sleep(Duration::from_millis(5));
		}
		// The sideboard (rules: deck.sideboard): the host swaps a card and is done; the guest,
		// whose deck has none, waits for the host's deck.
		let started = std::time::Instant::now();
		let mut swapped = false;
		loop {
			app.tick();
			let kickoff = app.kickoff.as_ref().unwrap();
			if !kickoff.siding() {
				break;
			}
			if !kickoff.sided(crate::riftbound::session::me()) {
				assert_eq!(name, "host");
				let rects = app.siding_rects().unwrap();
				if swapped {
					click(app, rects.done.center_x(), rects.done.center_y());
				} else {
					let row = |side: bool| {
						rects
							.rows
							.iter()
							.find(|row| row.side == side && !row.champion && row.card.is_some())
							.unwrap()
							.rect
					};
					for rect in [row(false), row(true)] {
						click(app, rect.left + 20.0, rect.center_y());
					}
					swapped = true;
				}
			} else if name == "guest" {
				assert!(app.siding_rects().is_some(), "the guest sees that it waits");
			}
			assert!(
				started.elapsed() < Duration::from_secs(20),
				"{name}: no deck from the other player"
			);
			std::thread::sleep(Duration::from_millis(5));
		}
		// The loser of the first game chooses who goes first: no dice.
		let kickoff = app.kickoff.as_ref().unwrap();
		assert!(kickoff.settled());
		let decks = [0, 1].map(|seat| kickoff.deck_of(arbiter_x_kernel::PlayerId(seat)).clone());
		both.wait();
		decks
	};
	let play = |app: &mut App, name: &'static str| {
		use arbiter_x_kernel::Decider;
		use arbiter_x_kernel_rift_bots::TacticalBot;
		let started = std::time::Instant::now();
		let mut shot_dice = false;
		while app.session.is_none() {
			assert!(
				started.elapsed() < Duration::from_secs(20),
				"{name}: no game"
			);
			app.tick();
			// A match: the battlefield first (the host asked for a best of three).
			if matches!(&app.kickoff, Some(kickoff) if kickoff.choosing()) {
				let kickoff = app.kickoff.as_ref().unwrap();
				if kickoff.picked(crate::riftbound::session::me()).is_none() {
					let fields = app.kickoff_fields();
					assert!(fields.iter().all(|field| field.free));
					let rect = fields[0].rect;
					click(app, rect.center_x(), rect.center_y());
				}
				std::thread::sleep(Duration::from_millis(5));
				continue;
			}
			if let Some(kickoff) = app.kickoff.as_mut() {
				if !kickoff.settled() {
					kickoff.age(Duration::from_millis(1400));
				}
				if !shot_dice {
					shot_dice = true;
					picture(
						app,
						shots_dir().join(format!("lan-dice-{name}.png")),
						(1600, 900),
					);
				}
				if app.kickoff.as_ref().unwrap().you_won() {
					let rects = app.kickoff_rects();
					click(app, rects.first.center_x(), rects.first.center_y());
				}
			}
			std::thread::sleep(Duration::from_millis(5));
		}
		let session = app.session.as_mut().unwrap();
		session.stops = crate::riftbound::session::Stops::Always;
		let mut advisor = TacticalBot::new(session.pool.clone());
		let started = std::time::Instant::now();
		// The host asks for an undo every 10 decisions until one is allowed; the guest
		// allows it (an ask that crossed a choice is refused, and asked again later).
		let (mut decisions, mut undone) = (0usize, 0usize);
		while session.deciding().is_some() {
			assert!(
				started.elapsed() < Duration::from_secs(240),
				"{name}: the game did not end"
			);
			assert!(
				session.link.as_ref().unwrap().lost.is_none(),
				"{name}: {:?}",
				session.status
			);
			if session.undo_asked().is_some() {
				session.answer_undo(true);
				undone += 1;
			} else if session.human_turn() && !session.waiting_undo() {
				if name == "host"
					&& undone == 0
					&& decisions > 0
					&& decisions % 10 == 0
					&& session.can_undo()
				{
					decisions += 1;
					let before = session.game.journal().len();
					session.undo();
					assert!(session.waiting_undo(), "{:?}", session.status);
					// Nothing is applied while the answer is awaited.
					session.apply(session.legal()[0].clone());
					assert_eq!(session.game.journal().len(), before);
					continue;
				}
				if name == "host" && session.status.as_deref() == Some("Undone.") {
					undone += 1;
					session.status = None;
				}
				let legal = session.legal();
				let index = advisor.decide(&session.view(), &legal).min(legal.len() - 1);
				session.apply(legal[index].clone());
				decisions += 1;
			} else if !session.tick(false) {
				std::thread::sleep(Duration::from_millis(1));
			}
		}
		if name == "host" && session.status.as_deref() == Some("Undone.") {
			undone += 1;
		}
		assert!(
			undone > 0,
			"{name}: no undo went through ({decisions} decisions, {:?})",
			session.status
		);
		let record = history::GameRecord::of(session).unwrap();
		(
			session.game.journal().len(),
			session.game.state_hash(),
			record,
		)
	};
	let host_both = both.clone();
	let host = std::thread::spawn(move || {
		let mut app = App::new(real_cards(), 1);
		app.react_time = None;
		// The host's deck has a sideboard, the guest's (a starter) has none.
		let sided = playable_decks(&app)
			.into_iter()
			.find(|index| match &app.cards {
				Cards::Pack(catalog) => catalog.decks[*index]
					.list
					.as_ref()
					.is_some_and(|list| list.sideboard.len() >= 2),
				Cards::Test => false,
			})
			.expect("a deck with a sideboard");
		app.front.go(Page::Play);
		app.front.yours = Some(sided);
		app.front.lan = true;
		app.front.settings.nickname = "Ana".into();
		app.front.best_of = 3;
		app.host_lan(sided, crate::riftbound::lan::Net::Lan);
		let front::LanShown::Hosting(code) = app.front.lan_shown.clone() else {
			panic!("not hosting: {:?}", app.front.lan_shown);
		};
		picture(&mut app, shots_dir().join("lan-hosting.png"), (1600, 900));
		code_tx.send(code).unwrap();
		let result = play(&mut app, "host");
		// The guest's name and chat line come through; the chat opens on the table.
		let session = app.session.as_mut().unwrap();
		assert_eq!(session.opponent_name, "Bo");
		assert_eq!(result.2.bot, "Bo");
		let started = std::time::Instant::now();
		while session.chat.lines.is_empty() {
			assert!(started.elapsed() < Duration::from_secs(10), "no chat line");
			session.tick(false);
			std::thread::sleep(Duration::from_millis(5));
		}
		assert_eq!(session.chat.lines[0].text, "gg, well played");
		assert_eq!(session.chat.unread, 1);
		app.refresh();
		// The line shows in a bubble beside the closed chat.
		assert!(app.chat_bubble().is_some());
		picture(
			&mut app,
			shots_dir().join("lan-chat-bubble.png"),
			(1600, 900),
		);
		app.toggle_chat();
		assert!(app.chat_bubble().is_none());
		assert_eq!(app.session.as_ref().unwrap().chat.unread, 0);
		app.text("thanks!");
		assert!(app.wants_text());
		picture(&mut app, shots_dir().join("lan-chat.png"), (1600, 900));
		app.enter_text();
		assert_eq!(app.session.as_ref().unwrap().chat.lines.len(), 2);
		assert!(app.chat_draft.is_empty());
		let decks = next_game(&mut app, "host", &host_both);
		// The match keeps the deck as it was registered.
		let registered = app.series.as_ref().unwrap().registered.clone().unwrap();
		assert_ne!(decks[0], registered[0]);
		assert!(decks[0].same_cards(&registered[0]));
		(result, decks)
	});
	let guest = std::thread::spawn(move || {
		let mut app = App::new(real_cards(), 2);
		app.react_time = None;
		let decks = playable_decks(&app);
		app.front.go(Page::Play);
		app.front.yours = Some(decks[1]);
		app.front.lan = true;
		app.front.set_focus(Some(front::Field::Code));
		picture(&mut app, shots_dir().join("lan-join.png"), (1600, 900));
		let code = code_rx.recv().unwrap();
		app.front.text(&code[..3]);
		picture(&mut app, shots_dir().join("lan-typing.png"), (1600, 900));
		picture(
			&mut app,
			shots_dir().join("lan-typing-phone.png"),
			(390, 844),
		);
		app.front.settings.nickname = "Bo".into();
		app.join_lan(decks[1], code, crate::riftbound::lan::Net::Lan);
		let result = play(&mut app, "guest");
		let session = app.session.as_mut().unwrap();
		assert_eq!(session.opponent_name, "Ana");
		session.say("gg, well played");
		assert_eq!(
			app.session.as_ref().unwrap().seat,
			arbiter_x_kernel::PlayerId(1)
		);
		app.refresh();
		picture(&mut app, shots_dir().join("lan-guest-end.png"), (1600, 900));
		let decks = next_game(&mut app, "guest", &both);
		(result, decks)
	});
	let ((host, host_decks), (guest, guest_decks)) = (host.join().unwrap(), guest.join().unwrap());
	assert_eq!(
		host_decks, guest_decks,
		"the same decks for the second game"
	);
	assert_eq!(host.0, guest.0, "same journal length");
	assert_eq!(host.1, guest.1, "same state");
	assert_eq!(host.2.seat, 0);
	assert_eq!(guest.2.seat, 1);
	assert_eq!(host.2.deck_names[0], guest.2.deck_names[1]);
	assert!(host.2.won.is_some() && host.2.won != guest.2.won);
	// The guest's record replays from its own seat.
	let pool = std::sync::Arc::new(match real_cards() {
		Cards::Pack(catalog) => catalog.pool().clone(),
		#[cfg(feature = "test-cards")]
		Cards::Test => unreachable!(),
	});
	let replay = session::Session::replay(pool, &guest.2).unwrap();
	assert_eq!(replay.seat, arbiter_x_kernel::PlayerId(1));
}

/// A host keeps hosting after a guest it turns away: an unreadable Hello (or one too long)
/// sends it back to waiting with the same code, and a proper guest still gets the game.
#[test]
fn hosting_survives_a_malformed_hello() {
	use crate::riftbound::lan::Message;
	if !packs().exists() {
		return;
	}
	let mut host = App::new(real_cards(), 5);
	host.front.go(Page::Play);
	host.front.lan = true;
	host.host_lan(0, crate::riftbound::lan::Net::Lan);
	let front::LanShown::Hosting(code) = host.front.lan_shown.clone() else {
		panic!("not hosting: {:?}", host.front.lan_shown);
	};
	// Polls both sides until `done`.
	let wait = |host: &mut App, join: &mut crate::riftbound::lan::Join| {
		let started = std::time::Instant::now();
		loop {
			host.tick();
			if let Some(link) = join.poll() {
				return link.unwrap();
			}
			assert!(started.elapsed() < Duration::from_secs(10), "no host found");
			std::thread::sleep(Duration::from_millis(5));
		}
	};
	let mut join = crate::riftbound::lan::Join::start(&code).unwrap();
	let mut bad = wait(&mut host, &mut join);
	// Not a message, then gone.
	let started = std::time::Instant::now();
	while host.front.lan_shown != front::LanShown::Meeting {
		host.tick();
		assert!(started.elapsed() < Duration::from_secs(10), "never met");
		std::thread::sleep(Duration::from_millis(5));
	}
	bad.send_raw("{\"say\": \"hello\", \"version\": \"x\"}\n");
	let started = std::time::Instant::now();
	while host.front.lan_shown != front::LanShown::Hosting(code.clone()) {
		host.tick();
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"hosting ended: {:?}",
			host.front.lan_shown
		);
		std::thread::sleep(Duration::from_millis(5));
	}
	drop(bad);
	// One who plays with other rules is told so, before a game starts.
	let mut join = crate::riftbound::lan::Join::start(&code).unwrap();
	let mut other = wait(&mut host, &mut join);
	let Cards::Pack(catalog) = &host.cards else {
		unreachable!()
	};
	other.send(&Message::Hello {
		version: crate::riftbound::lan::VERSION,
		code: code.clone(),
		deck: catalog.decks[1].list.clone().unwrap(),
		deck_name: "Two".into(),
		name: String::new(),
		made: "rules 0.0.1".into(),
	});
	let started = std::time::Instant::now();
	let why = loop {
		host.tick();
		if let Some(Message::Refused { reason }) = other.poll() {
			break reason;
		}
		assert!(started.elapsed() < Duration::from_secs(10), "not refused");
		std::thread::sleep(Duration::from_millis(5));
	};
	assert!(why.contains("other rules or cards"), "{why}");
	assert!(host.session.is_none() && host.kickoff.is_none());
	drop(other);
	// A proper guest is welcomed.
	let mut guest = App::new(real_cards(), 6);
	guest.front.go(Page::Play);
	guest.front.lan = true;
	guest.join_lan(1, code.clone(), crate::riftbound::lan::Net::Lan);
	let started = std::time::Instant::now();
	while host.session.is_none() && host.kickoff.is_none() {
		host.tick();
		guest.tick();
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"no game after it"
		);
		std::thread::sleep(Duration::from_millis(5));
	}
}

/// Two players meet online: the host is given its code by the common server, the guest
/// types it, and the game starts for both. Without a server set, nothing is hosted.
#[test]
fn two_players_meet_online_by_the_servers_code() {
	use crate::riftbound::lan::{DEFAULT_SERVER, Net, ONLINE_CODE_LEN};
	if !packs().exists() {
		return;
	}
	let mut host = App::new(real_cards(), 5);
	host.front.go(Page::Play);
	host.front.lan = true;
	host.front.desk.net = Net::Online;
	if DEFAULT_SERVER.is_empty() {
		host.host_lan(0, Net::Online);
		assert_eq!(host.front.lan_shown, front::LanShown::Idle);
		let said = &host.front.said.as_ref().expect("said why");
		assert!(said.contains("no online server is set"), "{said}");
	}
	host.front.settings.server = crate::riftbound::lan::test_server();
	host.host_lan(0, Net::Online);
	// The code comes from the server a moment later.
	assert_eq!(
		host.front.lan_shown,
		front::LanShown::Hosting(String::new())
	);
	let started = std::time::Instant::now();
	let code = loop {
		host.tick();
		match &host.front.lan_shown {
			front::LanShown::Hosting(code) if !code.is_empty() => break code.clone(),
			front::LanShown::Hosting(_) => {}
			other => panic!("hosting ended: {other:?} {:?}", host.front.said),
		}
		assert!(started.elapsed() < Duration::from_secs(10), "no code");
		std::thread::sleep(Duration::from_millis(5));
	};
	assert_eq!(code.len(), ONLINE_CODE_LEN);
	let mut guest = App::new(real_cards(), 6);
	guest.front.go(Page::Play);
	guest.front.lan = true;
	guest.front.desk.net = Net::Online;
	guest.front.settings.server = host.front.settings.server.clone();
	// A code nobody hosts is said and the page is back to its start.
	guest.join_lan(1, "ZZZZZZ".into(), Net::Online);
	let started = std::time::Instant::now();
	while guest.front.lan_shown != front::LanShown::Idle {
		guest.tick();
		assert!(started.elapsed() < Duration::from_secs(10), "no answer");
		std::thread::sleep(Duration::from_millis(5));
	}
	assert_eq!(guest.front.said.as_deref(), Some("no game with this code"));
	guest.join_lan(1, code, Net::Online);
	// Nothing calls the host while it waits; the guest's coming does, with the chime.
	assert_eq!(host.take_alert(), None);
	assert!(host.alerts_wanted());
	let started = std::time::Instant::now();
	let begun = |app: &App| app.session.is_some() || app.kickoff.is_some();
	while !(begun(&host) && begun(&guest)) {
		host.tick();
		guest.tick();
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"no game: {:?} {:?}",
			host.front.said,
			guest.front.said
		);
		std::thread::sleep(Duration::from_millis(5));
	}
	host.tick();
	assert_eq!(
		host.take_alert(),
		Some(crate::client::Alert { sound: true }),
		"the guest came"
	);
	assert_eq!(host.take_alert(), None, "once");
	// Turned off, nothing calls; and not in a game against the bot.
	let mut alone = App::new(real_cards(), 7);
	assert!(!alone.alerts_wanted());
	alone
		.start(Some((0, 1)), crate::riftbound::session::BotKind::Tactical)
		.unwrap();
	for _ in 0..20 {
		alone.tick();
	}
	assert_eq!(alone.take_alert(), None);
}

/// A guest plays only the game it asked for: a host that answers with another deck in the
/// guest's seat, a head start or a match of no known length is left, and no game starts.
/// A game under way (a seat in the host's save) is refused too when it is rigged or names
/// no seat of the two, and any game played with other rules or cards.
#[test]
fn a_guest_refuses_a_game_it_did_not_ask_for() {
	use crate::riftbound::lan::{Host, Message, Net};
	use arbiter_x_kernel::PlayerId;
	if !packs().exists() {
		return;
	}
	const OTHER_VERSION: &str = "other rules or cards";
	type Rig = fn(&mut arbiter_x_kernel_rift::GameSetup, &mut u8, &mut Option<u8>);
	let rigs: [(Rig, &str); 10] = [
		(
			|setup, _, _| setup.decks[1] = setup.decks[0].clone(),
			"changed your deck",
		),
		(
			|setup, _, _| {
				setup.overrides.points.insert(PlayerId(0), 7);
			},
			"not a regular game",
		),
		(
			|setup, _, _| setup.overrides.skip_deck_validation = true,
			"not a regular game",
		),
		(|_, best_of, _| *best_of = 9, "not a regular game"),
		// A game under way.
		(
			|setup, _, seat| {
				*seat = Some(1);
				setup.overrides.first_player = Some(PlayerId(1));
				setup.overrides.points.insert(PlayerId(0), 7);
			},
			"not a regular game",
		),
		(
			|setup, _, seat| {
				*seat = Some(0);
				setup.overrides.hand.insert(PlayerId(1), Vec::new());
			},
			"not a regular game",
		),
		(|_, _, seat| *seat = Some(2), "not a regular game"),
		(
			|setup, _, seat| {
				*seat = Some(1);
				setup.decks.pop();
			},
			"not a regular game",
		),
		// A regular game, but of another version.
		(|_, _, _| {}, OTHER_VERSION),
		(|_, _, seat| *seat = Some(1), OTHER_VERSION),
	];
	for (rig, why) in rigs {
		let mut host = Host::open(crate::platform::entropy()).unwrap();
		let mut guest = App::new(real_cards(), 6);
		guest.front.go(Page::Play);
		guest.front.lan = true;
		guest.join_lan(1, host.code.clone(), Net::Lan);
		let started = std::time::Instant::now();
		let mut link = loop {
			guest.tick();
			if let Some(link) = host.poll() {
				break link.unwrap();
			}
			assert!(started.elapsed() < Duration::from_secs(10), "never joined");
			std::thread::sleep(Duration::from_millis(5));
		};
		let theirs = loop {
			guest.tick();
			if let Some(Message::Hello { deck, .. }) = link.poll() {
				break deck;
			}
			assert!(started.elapsed() < Duration::from_secs(10), "no hello");
			std::thread::sleep(Duration::from_millis(5));
		};
		let Cards::Pack(catalog) = &guest.cards else {
			unreachable!()
		};
		let mut setup = arbiter_x_kernel_rift::GameSetup {
			ask_single: vec![PlayerId(0), PlayerId(1)],
			mode: arbiter_x_kernel_rift::Mode::Duel,
			decks: vec![catalog.decks[0].list.clone().unwrap(), theirs],
			overrides: Default::default(),
		};
		let (mut best_of, mut seat) = (1, None);
		rig(&mut setup, &mut best_of, &mut seat);
		link.send(&Message::Welcome {
			seat,
			setup,
			names: ["One".into(), "Two".into()],
			seed: 3,
			host_name: String::new(),
			best_of,
			made: match why {
				OTHER_VERSION => "rules 0.0.1".into(),
				_ => String::new(),
			},
		});
		while guest.front.lan_shown != front::LanShown::Idle {
			guest.tick();
			assert!(started.elapsed() < Duration::from_secs(10), "still waiting");
			std::thread::sleep(Duration::from_millis(5));
		}
		assert!(guest.session.is_none() && guest.kickoff.is_none());
		// A long reason is a popup, a short one a toast.
		let popup = guest.front.notice.as_ref().map(|(_, why)| why);
		let said = popup
			.or(guest.front.said.as_ref())
			.unwrap_or_else(|| panic!("nothing said for {why}"));
		assert!(said.contains(why), "{said}");
	}
}

/// Each level of the searching bot plays the other seat (the tactical bot plays yours): the
/// game goes on.
#[test]
fn every_level_plays_the_other_seat() {
	for (seed, kind) in BotKind::LEVELS.into_iter().enumerate() {
		let mut app = App::new(Cards::Test, seed as u64);
		app.react_time = None;
		app.start(None, kind).unwrap();
		for _ in 0..8 {
			if app.session.as_ref().unwrap().deciding().is_none() {
				break;
			}
			drive_human(&mut app, 5, false);
		}
		let session = app.session.as_ref().unwrap();
		assert!(
			session.game.state().turn.number > 1 || session.deciding().is_none(),
			"{kind:?}: the game does not go on"
		);
	}
}

/// Bot v Bot: bots play both seats and nothing is asked of you, not the dice, not a
/// battlefield, not a card; the game is played out, and the next game of the match is
/// watched too.
#[test]
fn two_bots_play_a_game_you_watch() {
	use arbiter_x_kernel::JournalEntry;
	let mut app = App::new(Cards::Test, 5);
	app.react_time = None;
	app.dice_roll = true;
	app.front.best_of = 3;
	app.watch = true;
	app.start(None, BotKind::Tactical).unwrap();
	assert!(app.kickoff.is_none(), "the dice ask nothing");
	let session = app.session.as_mut().unwrap();
	assert!(session.watched());
	session.bot_delay = Duration::ZERO;
	for _ in 0..20_000 {
		if session.over() {
			break;
		}
		assert!(!session.human_turn());
		assert!(session.legal().is_empty());
		assert!(
			session.tick(false),
			"the bots stopped: {:?}",
			session.status
		);
	}
	assert!(session.over(), "the game was not played out");
	let seats: std::collections::BTreeSet<_> = session
		.game
		.journal()
		.iter()
		.filter_map(|entry| match entry {
			JournalEntry::Choice { player, .. } => Some(*player),
			_ => None,
		})
		.collect();
	assert_eq!(seats.len(), 2, "both seats were played");
	app.tick();
	app.new_game();
	assert!(app.kickoff.is_none());
	assert!(app.session.as_ref().unwrap().watched());
	assert!(!app.session.as_ref().unwrap().over());
}

/// With a delay the table does not wait for the bot: its answer comes from its thread a
/// little later.
#[test]
fn the_bot_thinks_off_the_table() {
	let mut app = App::new(Cards::Test, 3);
	app.react_time = None;
	app.start(None, BotKind::Expert).unwrap();
	let session = app.session.as_mut().unwrap();
	session.bot_delay = Duration::from_millis(1);
	session.stops = crate::riftbound::session::Stops::Always;
	// Your answers are the first offered, until the bot must answer.
	for _ in 0..50 {
		if !session.human_turn() {
			break;
		}
		let legal = session.legal();
		session.apply(legal[0].clone());
	}
	assert!(session.deciding().is_some() && !session.human_turn());
	let before = session.game.journal().len();
	let started = std::time::Instant::now();
	let mut waited = 0;
	while session.game.journal().len() == before {
		assert!(
			started.elapsed() < Duration::from_secs(60),
			"the bot never answered"
		);
		if !session.tick(false) {
			waited += 1;
		}
		std::thread::sleep(Duration::from_millis(1));
	}
	assert!(waited > 0, "the table waited for the bot");
}

/// "Stop to react: if it's mine": a window answering an opponent's spell or ability that
/// chose targets, none of them yours, is passed for you though you could react; one that
/// chose something of yours, or nothing, still stops. A pass made for you says so, with how
/// to take it back.
#[test]
fn stops_only_for_what_is_yours() {
	use crate::riftbound::session::Stops;
	let (mut passed, mut stopped) = (0, 0);
	for seed in 0..40 {
		let mut app = test_app(seed);
		for _ in 0..400 {
			drive_human(&mut app, 1, false);
			let session = app.session.as_mut().unwrap();
			if session.over() {
				break;
			}
			let window = matches!(
				session.decision(),
				Some(arbiter_x_kernel_rift::Decision::Priority)
			);
			if !window || !session.human_turn() || session.legal().len() < 2 {
				continue;
			}
			let spared = session.chain_spares_you();
			let steps = session.game.journal().len();
			session.stops = Stops::Mine;
			let moved = session.tick(false);
			if spared {
				assert!(moved, "seed {seed}: passed for you");
				assert!(session.game.journal().len() > steps);
				assert_eq!(
					session.status.as_deref(),
					Some(crate::riftbound::session::AUTO_PASS_TOAST),
					"a pass made for you says so"
				);
				passed += 1;
			} else {
				assert!(!moved, "seed {seed}: yours to answer");
				assert_eq!(session.game.journal().len(), steps);
				stopped += 1;
			}
		}
	}
	assert!(
		passed > 0 && stopped > 0,
		"{passed} passed, {stopped} stopped"
	);
}

/// F turns full control on for the game: a window the game would pass for you stops; F again
/// and it passes as Settings say.
#[test]
fn full_control_stops_every_window() {
	use crate::client::{Client, Key};
	use crate::riftbound::session::Stops;
	let mut app = test_app(2);
	app.front.settings.stops = Stops::Mine;
	app.apply_settings();
	assert_eq!(app.session.as_ref().unwrap().stops, Stops::Mine);
	assert!(app.key(Key::Letter('f')));
	assert_eq!(app.session.as_ref().unwrap().stops, Stops::Always);
	assert!(!app.session.as_ref().unwrap().passed_for_you());
	assert!(app.key(Key::Letter('f')));
	assert_eq!(app.session.as_ref().unwrap().stops, Stops::Mine);
}

/// A bot that shares no memory with the table (a browser's worker) plays the game again from
/// its script and answers the question, going on from the game it has; a script that ends
/// elsewhere than it says gets no answer, and the next one is answered again.
#[test]
fn a_bot_elsewhere_replays_the_game_and_answers() {
	use arbiter_x_play_rift::thinker::brain;
	use arbiter_x_table::thinker::{question_text, verdict_index};
	let mut app = test_app(5);
	let mut brain = brain(std::sync::Arc::new(
		arbiter_x_kernel_rift::CardPool::test_pool(),
	));
	let ask = |app: &App| {
		let session = app.session.as_ref().unwrap();
		let player = session.deciding().expect("a decision");
		session.bot_ask(player, true)
	};
	for _ in 0..3 {
		play_for_human(&mut app, 4);
		let ask = ask(&app);
		let text = question_text(1, &BotKind::Novice.label(), 9, ask.at, ask.script.unwrap());
		let index = verdict_index(&brain.think(&text)).expect("an answer");
		assert!(index < ask.legal.len());
	}
	let mut apart = ask(&app).script.unwrap();
	apart.hash ^= 1;
	let text = question_text(1, &BotKind::Novice.label(), 9, 0, apart);
	assert_eq!(verdict_index(&brain.think(&text)), None, "another game");
	let again = ask(&app);
	let text = question_text(
		1,
		&BotKind::Novice.label(),
		9,
		again.at,
		again.script.unwrap(),
	);
	assert!(
		verdict_index(&brain.think(&text)).is_some(),
		"played again from the start"
	);
	assert_eq!(brain.think("not a question"), "");
}

/// A person takes the other seat of a saved game: "Invite" on the save opens a room, the
/// guest who joins is sent the game and its seat, plays the record again from the host's
/// choices, and both stand where the save stood; the next choice crosses the line.
#[test]
fn a_person_takes_the_other_seat_of_a_saved_game() {
	use crate::riftbound::lan::Net;
	use std::sync::mpsc;
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-invite-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let mut host = App::new(cards_for(dir.join("host")), 5);
	host.react_time = None;
	host.start(Some((0, 1)), BotKind::Tactical).unwrap();
	drive_human(&mut host, 14, false);
	assert!(host.save_game());
	let session = host.session.as_ref().unwrap();
	let (steps, hash) = (session.game.journal().len(), session.game.state_hash());
	assert!(steps > 0);
	host.open_menu();
	click_front(&mut host, front::Hit::Go(Page::History));
	let server = crate::riftbound::lan::test_server();
	host.front.settings.server = server.clone();
	click_front(&mut host, front::Hit::InviteSave(0));
	assert_eq!(host.front.page, Page::Play);
	assert!(host.front.inviting.is_some(), "{:?}", host.front.said);
	let started = std::time::Instant::now();
	let patient = move |what: &str| {
		assert!(started.elapsed() < Duration::from_secs(30), "{what}");
		std::thread::sleep(Duration::from_millis(5));
	};
	let code = loop {
		host.tick();
		match &host.front.lan_shown {
			front::LanShown::Hosting(code) if !code.is_empty() => break code.clone(),
			front::LanShown::Hosting(_) => {}
			other => panic!("hosting ended: {other:?} {:?}", host.front.said),
		}
		patient("no code");
	};
	picture(&mut host, shots_dir().join("invite-room.png"), (1600, 900));
	// The guest, on its own thread (a seat is its thread's).
	let (told, hears) = mpsc::channel::<(usize, u64, u8, String)>();
	let (ends, ended) = mpsc::channel::<()>();
	let guest_dir = dir.join("guest");
	let guest = std::thread::spawn(move || {
		let mut guest = App::new(cards_for(guest_dir), 6);
		guest.react_time = None;
		guest.front.go(Page::Play);
		guest.front.lan = true;
		guest.front.desk.net = Net::Online;
		guest.front.settings.server = server;
		guest.join_lan(2, code, Net::Online);
		let report = |guest: &App| {
			let session = guest.session.as_ref().unwrap();
			(
				session.game.journal().len(),
				session.game.state_hash(),
				session.seat.0,
				session.deck_names[0].clone(),
			)
		};
		let (mut said, mut acted) = (false, false);
		loop {
			guest.tick();
			let standing = guest
				.session
				.as_ref()
				.filter(|session| !session.syncing)
				.map(|session| (session.game.journal().len(), session.human_turn()));
			match standing {
				Some((len, mine)) if len == steps && !said => {
					told.send(report(&guest)).unwrap();
					said = true;
					let _ = mine;
				}
				Some((len, true)) if len == steps && !acted => {
					let session = guest.session.as_mut().unwrap();
					let choice = session.legal()[0].clone();
					session.apply(choice);
					acted = true;
				}
				Some((len, _)) if len > steps => {
					told.send(report(&guest)).unwrap();
					break;
				}
				_ => {}
			}
			assert!(
				started.elapsed() < Duration::from_secs(30),
				"the guest never got there: {:?} {:?}",
				guest.front.said,
				guest
					.session
					.as_ref()
					.and_then(|session| session.status.clone())
			);
			std::thread::sleep(Duration::from_millis(5));
		}
		// Kept until the host has looked: letting go tells the host its guest left.
		let _ = ended.recv_timeout(Duration::from_secs(30));
	});
	// The host: back on the table once the guest joined, in step once it caught up.
	let caught_up = loop {
		host.tick();
		if let Ok(report) = hears.try_recv() {
			break report;
		}
		patient("the guest never caught up");
	};
	assert_eq!((caught_up.0, caught_up.1), (steps, hash), "where it stood");
	assert_eq!(caught_up.2, 1, "the other seat");
	let session = host.session.as_ref().expect("the game is on the table");
	assert_eq!(caught_up.3, session.deck_names[1], "the seat's deck");
	assert!(session.on_lan && session.online);
	// One choice more, by whoever is asked.
	let mut acted = false;
	let after = loop {
		host.tick();
		let session = host.session.as_mut().unwrap();
		assert!(session.link.is_some(), "{:?}", session.status);
		if !session.syncing
			&& !acted
			&& session.human_turn()
			&& session.game.journal().len() == steps
		{
			let choice = session.legal()[0].clone();
			session.apply(choice);
			acted = true;
		}
		if let Ok(report) = hears.try_recv() {
			break report;
		}
		patient("no choice crossed");
	};
	let started = std::time::Instant::now();
	while host.session.as_ref().unwrap().game.journal().len() < after.0 {
		host.tick();
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"the host is behind"
		);
		std::thread::sleep(Duration::from_millis(5));
	}
	let session = host.session.as_ref().unwrap();
	assert!(after.0 > steps);
	assert_eq!(
		(session.game.journal().len(), session.game.state_hash()),
		(after.0, after.1),
		"{:?}",
		session.status
	);
	ends.send(()).unwrap();
	guest.join().unwrap();
	let _ = std::fs::remove_dir_all(&dir);
}

/// A room online: the host names it and gives it a password, it is in the server's list,
/// a guest without the password is asked for it (again when it is wrong), the two wait in
/// the room and talk, and the game starts when the host says so.
#[test]
fn two_players_wait_in_a_room_until_the_host_starts() {
	use crate::riftbound::front::{Field, Hit};
	use crate::riftbound::lan::Net;
	use std::sync::mpsc;
	if !packs().exists() {
		return;
	}
	let dir = std::env::temp_dir().join(format!("axtable-room-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&dir);
	let server = crate::riftbound::lan::test_server();
	let at_play = |name: &str, seed: u64, deck: usize| {
		let mut app = App::new(cards_for(dir.join(name)), seed);
		app.react_time = None;
		app.front.go(Page::Play);
		app.front.lan = true;
		app.front.desk.net = Net::Online;
		app.front.settings.server = server.clone();
		app.front.settings.nickname = name.to_string();
		app.front.yours = Some(deck);
		app
	};
	let started = std::time::Instant::now();
	let patient = move |what: &str| {
		assert!(started.elapsed() < Duration::from_secs(30), "{what}");
		std::thread::sleep(Duration::from_millis(5));
	};
	// The host opens a room: its name is offered, a password typed.
	let mut host = at_play("Ann", 5, 0);
	click_front(&mut host, Hit::Room(Act::Host));
	assert_eq!(host.front.desk.dialog, Some(RoomDialog::Create));
	assert_eq!(host.front.desk.name, "Ann's room");
	assert_eq!(host.front.focus(), Some(Field::RoomName));
	click_front(&mut host, Hit::Field(Field::RoomPass));
	host.text("sesame\u{7}");
	assert_eq!(host.front.desk.pass, "sesame", "no control character");
	picture(&mut host, shots_dir().join("room-create.png"), (1600, 900));
	picture(
		&mut host,
		shots_dir().join("room-create-phone.png"),
		(390, 844),
	);
	click_front(&mut host, Hit::Room(Act::Open));
	assert_eq!(host.front.desk.dialog, None);
	let code = loop {
		host.tick();
		let lobby = host.front.lobby.as_ref().expect("in its room");
		assert!(lobby.host && lobby.other.is_none());
		if !lobby.code.is_empty() {
			break lobby.code.clone();
		}
		patient("no code");
	};
	picture(&mut host, shots_dir().join("room-waiting.png"), (1600, 900));
	// Someone looks at the open rooms: this one, locked.
	let mut looker = at_play("Cy", 7, 1);
	click_front(&mut looker, Hit::Room(Act::List));
	let listed = loop {
		looker.tick();
		host.tick();
		match &looker.front.desk.list {
			Some(Ok(rooms)) => break rooms.clone(),
			Some(Err(why)) => panic!("no list: {why}"),
			None => patient("no list"),
		}
	};
	assert_eq!(listed.len(), 1);
	assert_eq!(
		(
			listed[0].name.as_str(),
			listed[0].code.as_str(),
			listed[0].locked
		),
		("Ann's room", code.as_str(), true)
	);
	picture(&mut looker, shots_dir().join("room-list.png"), (1600, 900));
	picture(
		&mut looker,
		shots_dir().join("room-list-phone.png"),
		(390, 844),
	);
	// Join on a locked room asks for its password before anything is sent.
	click_front(&mut looker, Hit::Room(Act::JoinRoom(code.clone())));
	assert_eq!(
		looker.front.desk.dialog,
		Some(RoomDialog::Password {
			code: code.clone(),
			name: "Ann's room".into()
		})
	);
	assert_eq!(
		looker.front.lan_shown,
		front::LanShown::Idle,
		"nothing sent yet"
	);
	picture(
		&mut looker,
		shots_dir().join("room-password.png"),
		(1600, 900),
	);
	looker.escape();
	assert_eq!(looker.front.desk.dialog, None);
	drop(looker);
	// The guest, on its own thread (a seat is its thread's): by the code alone, then with a
	// wrong password, then the right one.
	let (told, hears) = mpsc::channel::<String>();
	let (ends, ended) = mpsc::channel::<()>();
	let (guest_dir, guest_server, guest_code) = (dir.join("Bo"), server.clone(), code.clone());
	let guest = std::thread::spawn(move || {
		let mut guest = App::new(cards_for(guest_dir), 6);
		guest.react_time = None;
		guest.front.go(Page::Play);
		guest.front.lan = true;
		guest.front.desk.net = Net::Online;
		guest.front.settings.server = guest_server;
		guest.front.settings.nickname = "Bo".into();
		guest.front.yours = Some(2);
		let wait = |guest: &mut App, what: &str, done: &dyn Fn(&App) -> bool| {
			let started = std::time::Instant::now();
			while !done(guest) {
				guest.tick();
				assert!(
					started.elapsed() < Duration::from_secs(30),
					"{what}: {:?} {:?}",
					guest.front.said,
					guest.front.notice
				);
				std::thread::sleep(Duration::from_millis(5));
			}
		};
		for (pass, said) in [("", None), ("open", Some("Wrong password."))] {
			guest.join_room(2, guest_code.clone(), pass.to_string());
			wait(&mut guest, "no password asked", &|guest| {
				matches!(guest.front.desk.dialog, Some(RoomDialog::Password { .. }))
			});
			assert!(guest.front.lan_shown == front::LanShown::Idle && guest.front.lobby.is_none());
			assert_eq!(guest.front.focus(), Some(Field::RoomPass));
			let toast = guest.front.said.take();
			assert_eq!(toast.as_deref(), said, "after {pass:?}");
			guest.front.desk.dialog = None;
		}
		guest.join_room(2, guest_code.clone(), "sesame".into());
		wait(&mut guest, "not let in", &|guest| {
			guest.front.lobby.is_some()
		});
		let lobby = guest.front.lobby.clone().unwrap();
		assert!(!lobby.host);
		assert_eq!(lobby.room, "Ann's room");
		let ann = lobby.other.clone().expect("the host is there");
		assert_eq!(ann.name, "Ann");
		assert!(!ann.deck.is_empty() && ann.face.is_some(), "its deck shows");
		assert_eq!(lobby.terms.best_of, 1);
		assert!(guest.session.is_none(), "the game waits for the host");
		guest.lobby_say("hello Ann".into());
		wait(&mut guest, "nothing heard", &|guest| {
			guest.front.lobby.as_ref().is_some_and(|lobby| {
				lobby
					.chat
					.lines
					.iter()
					.any(|line| line.mine == Some(false) && line.text == "hi Bo")
			})
		});
		told.send("talked".into()).unwrap();
		// In the room, the guest changes its deck; then the host changes its own and the
		// match, and the guest's room follows.
		guest.front.yours = Some(3);
		wait(&mut guest, "the host's changes never came", &|guest| {
			guest.front.lobby.as_ref().is_some_and(|lobby| {
				lobby.terms.best_of == 3
					&& lobby
						.other
						.as_ref()
						.is_some_and(|other| other.deck != ann.deck && other.face != ann.face)
			})
		});
		picture(&mut guest, shots_dir().join("room-guest.png"), (1600, 900));
		told.send("followed".into()).unwrap();
		wait(&mut guest, "no game", &|guest| {
			guest.session.is_some() || guest.kickoff.is_some()
		});
		assert!(guest.front.lobby.is_none());
		told.send("begun".into()).unwrap();
		// Kept until the host has looked: letting go tells the host its guest left.
		let _ = ended.recv_timeout(Duration::from_secs(30));
	});
	// The host: the guest comes in, they talk, nothing starts by itself.
	loop {
		host.tick();
		let lobby = host.front.lobby.as_ref().expect("still in its room");
		if lobby
			.chat
			.lines
			.iter()
			.any(|line| line.mine == Some(false) && line.text == "hello Ann")
		{
			break;
		}
		patient("the guest never spoke");
	}
	let lobby = host.front.lobby.clone().unwrap();
	let bo = lobby.other.clone().expect("the guest is in");
	assert_eq!(bo.name, "Bo");
	assert!(!bo.deck.is_empty() && bo.face.is_some());
	assert!(host.session.is_none());
	// What the other player wrote is text: nothing in it is kept that is not a letter.
	let mut odd = lobby.clone();
	odd.chat.hear("a\u{7}b\n\u{1b}[31mc");
	assert_eq!(odd.chat.lines.last().unwrap().text, "ab[31mc");
	odd.chat.hear(&"x".repeat(5000));
	assert_eq!(
		odd.chat.lines.last().unwrap().text.len(),
		crate::riftbound::lan::CHAT_MAX
	);
	odd.chat.hear(" \n ");
	assert_eq!(
		odd.chat.lines.len(),
		lobby.chat.lines.len() + 2,
		"an empty line is no line"
	);
	// The host answers by its field and Enter.
	click_front(&mut host, Hit::Field(Field::RoomChat));
	host.text("hi Bo");
	host.enter_text();
	assert_eq!(host.front.desk.line, "");
	loop {
		host.tick();
		if hears.try_recv().is_ok() {
			break;
		}
		patient("the guest never heard");
	}
	// The guest's new deck shows in the host's room; the host then changes its own deck
	// and the match from the room's screen.
	loop {
		host.tick();
		let other = host.front.lobby.as_ref().unwrap().other.clone().unwrap();
		if other.deck != bo.deck && other.face != bo.face {
			break;
		}
		patient("the guest's deck never changed");
	}
	click_front(&mut host, Hit::PickYours(true));
	click_front(&mut host, Hit::YourDeck(1));
	assert_eq!(host.front.yours, Some(1));
	assert!(host.front.lobby.is_some(), "still in the room");
	click_front(&mut host, Hit::BestOf(3));
	loop {
		host.tick();
		if hears.try_recv().is_ok() {
			break;
		}
		patient("the guest never saw the host's changes");
	}
	picture(&mut host, shots_dir().join("room-lobby.png"), (1600, 900));
	picture(
		&mut host,
		shots_dir().join("room-lobby-phone.png"),
		(390, 844),
	);
	// Start: the game, for both.
	click_front(&mut host, Hit::Room(Act::Start));
	assert!(host.front.lobby.is_none());
	loop {
		host.tick();
		if hears.try_recv().is_ok() {
			break;
		}
		patient("the guest's game never started");
	}
	assert!(
		host.session.is_some() || host.kickoff.is_some(),
		"the game began"
	);
	ends.send(()).unwrap();
	guest.join().unwrap();
	let _ = std::fs::remove_dir_all(&dir);
}
