//! A finished game in numbers, those of every game together, and the review.

use std::sync::Arc;
use std::time::Duration;

use arbiter_x_kernel::{CardId, Pending, PlayerId};
use arbiter_x_kernel_rift::{CardPool, GameSetup, Mode, TestOverrides, mixed_test_deck};
use arbiter_x_play::tally::Score;
use arbiter_x_play_rift::history::GameRecord;
use arbiter_x_play_rift::review;
use arbiter_x_play_rift::session::{BotKind, Session};
use arbiter_x_play_rift::stats::{self, Against, Counted, Scope, Summary};

/// A game of the test cards against the tests' bot, just started.
fn session(seed: u64) -> Session {
	let setup = GameSetup {
		ask_single: vec![PlayerId(0)],
		mode: Mode::Duel,
		decks: vec![mixed_test_deck(), mixed_test_deck()],
		overrides: TestOverrides {
			skip_deck_validation: true,
			..Default::default()
		},
	};
	let names = ["test deck", "test deck"].map(String::from);
	Session::new(
		Arc::new(CardPool::test_pool()),
		setup,
		seed,
		BotKind::Tactical,
		names,
	)
	.unwrap()
}

/// A game of the test cards: you answer at random, the other as the tactical bot does.
fn random_game(seed: u64) -> (Arc<CardPool>, GameRecord) {
	use arbiter_x_kernel::{Decider, Viewer, bot::RandomBot};
	let pool = Arc::new(CardPool::test_pool());
	let mut record = GameRecord::snapshot(&session(seed));
	record.journal.clear();
	let mut game = arbiter_x_kernel_rift::new_game(
		record.setup.clone(),
		pool.clone(),
		record.seed,
		arbiter_x_kernel::Policy::solo(),
	)
	.unwrap();
	let mut mine = RandomBot::new(seed);
	let mut theirs = arbiter_x_kernel_rift_bots::TacticalBot::new(pool.clone());
	while let Pending::Awaiting { player, .. } = *game.pending() {
		let legal = game.legal_choices(player);
		let view = game.view(Viewer::Player(player));
		let index = if player == PlayerId(0) {
			Decider::<arbiter_x_kernel_rift::Riftbound>::decide(&mut mine, &view, &legal)
		} else {
			theirs.decide(&view, &legal)
		};
		game.apply(player, legal[index].clone()).unwrap();
	}
	let Pending::GameOver { winner } = game.pending() else {
		unreachable!()
	};
	record.won = winner.map(|player| player == PlayerId(0));
	record.journal = game.journal().to_vec();
	record.turns = game.state().turn.number;
	record.points = [0, 1].map(|seat| game.state().player(PlayerId(seat)).points);
	record.state_hash = Some(game.state_hash());
	(pool, record)
}

fn summary(finished: u64, bot: &str, won: bool) -> Summary {
	Summary {
		v: 1,
		finished,
		seed: finished,
		bot: bot.into(),
		person: BotKind::named(bot).is_none(),
		decks: ["Mine".into(), "Theirs".into()],
		legends: ["a", "b"].map(CardId::new),
		won: Some(won),
		turns: 10,
		points: [8, 5],
		counted: None,
	}
}

/// What is counted is what the finished game says itself.
#[test]
fn a_game_is_counted_as_it_was_played() {
	for seed in [1, 4] {
		let (pool, record) = random_game(seed);
		let read = stats::Reader::read(pool, &record).unwrap();
		assert!(read.exact);
		for (side, points) in read.sides.iter().zip(record.points) {
			assert_eq!(side.conquer + side.hold + side.other, points, "seed {seed}");
			let each: u32 = side.cards.iter().map(|card| card.played).sum();
			assert_eq!(each, side.played(), "seed {seed}");
		}
		let last = read.turns.last().unwrap();
		let scored = |side: usize| -> u32 { read.turns.iter().map(|turn| turn.points[side]).sum() };
		assert_eq!([0, 1].map(scored), record.points);
		assert_eq!(last.number, record.turns);
		assert!(read.turns.windows(2).all(|pair| pair[0].at < pair[1].at));
		assert!(read.turning_points(3).len() <= 3);
		for turn in &read.turns {
			assert!(turn.at <= record.journal.len());
		}
	}
}

/// A game that no longer plays again is told apart from one counted.
#[test]
fn a_game_of_other_rules_is_not_counted() {
	let (pool, mut record) = random_game(1);
	record.state_hash = Some(1);
	if let Ok(read) = stats::Reader::read(pool, &record) {
		assert!(!read.exact);
		let kept = Summary::of(&record, Some(&read)).unwrap();
		assert!(
			kept.counted.is_none(),
			"its result counts, its numbers do not"
		);
	}
}

/// A few games are told as a count, never as a share.
#[test]
fn few_games_give_no_percentage() {
	assert_eq!(Score { won: 2, games: 4 }.text(), "2 of 4");
	assert_eq!(Score { won: 3, games: 5 }.text(), "60%");
}

#[test]
fn the_games_asked_for() {
	let now = 100 * 86_400;
	let games = [
		summary(1, "skilled bot", true),
		summary(now, "expert bot", false),
		summary(now - 5, "Robin", true),
	];
	let of = |scope: Scope| -> Vec<u64> {
		let held = games.iter().filter(|game| scope.holds(game, now));
		held.map(|game| game.finished).collect()
	};
	let all = Scope::default();
	assert_eq!(of(all).len(), 3);
	assert_eq!(
		of(Scope {
			recent: true,
			..all
		}),
		[now, now - 5]
	);
	let players = Against::Players;
	assert_eq!(
		of(Scope {
			against: players,
			..all
		}),
		[now - 5]
	);
	let bots = Scope {
		against: Against::Bots,
		..all
	};
	assert_eq!(of(bots), [1, now]);
	let level = Some(BotKind::Skilled);
	assert_eq!(of(Scope { level, ..bots }), [1]);
}

/// Victories in a row, and averages over the games counted alone.
#[test]
fn the_games_together() {
	let mut games: Vec<Summary> = [true, true, true, false, true]
		.into_iter()
		.zip(1..)
		.map(|(won, at)| summary(at, "skilled bot", won))
		.collect();
	games[0].counted = Some(Counted {
		first: true,
		units: 3,
		spells: 1,
		cost: 10,
		..Counted::default()
	});
	let totals = stats::totals(&games);
	assert_eq!((totals.streak.now, totals.streak.best), (1, 3));
	assert_eq!(totals.score, Score { won: 4, games: 5 });
	assert_eq!((totals.counted, totals.first.games), (1, 1));
	assert!((totals.sums.average_cost() - 2.5).abs() < 0.01);
}

/// The file outlives the history: a game stays once, a line that does not read costs only
/// itself, and what the player did not play is left out.
#[test]
fn the_kept_summaries() {
	let dir = std::env::temp_dir().join("axplay-kept-summaries");
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	stats::add(&dir, vec![summary(2, "skilled bot", true)]).unwrap();
	stats::add(
		&dir,
		vec![summary(1, "Robin", false), summary(2, "skilled bot", false)],
	)
	.unwrap();
	let file = stats::path(&dir);
	let text = std::fs::read_to_string(&file).unwrap();
	std::fs::write(&file, format!("{{broken\n{text}")).unwrap();
	let kept = stats::load(&dir);
	assert_eq!(kept.len(), 2);
	assert_eq!((kept[0].finished, kept[1].won), (1, Some(true)));

	let mut record = GameRecord::snapshot(&session(3));
	assert!(!stats::counts(&record), "the bot of the tests");
	record.bot = "skilled bot".into();
	record.finished = 9;
	assert!(stats::counts(&record));
	assert_eq!(stats::missing(&[record.clone()], &kept).len(), 1);
	assert!(!stats::counts(&GameRecord {
		watched: true,
		..record.clone()
	}));
	assert!(!stats::counts(&GameRecord {
		kept: 5,
		..record.clone()
	}));
}

/// A win that was there is found, and its line wins the game as it was.
#[test]
fn the_review_finds_a_missed_win() {
	let (pool, record) = random_game(4);
	let moment = review::judged(&pool, &record, 192).expect("a missed win");
	assert_eq!((moment.kind, moment.turn), (review::Kind::Win, 15));
	assert!(moment.text.contains("BF1"), "{}", moment.text);
}

/// A review runs to its end, and stops when its page is left.
#[test]
fn a_review_ends() {
	let (pool, mut record) = random_game(1);
	record.journal.truncate(40);
	let read = stats::Reader::read(pool.clone(), &record).unwrap();
	let mut review = review::Review::start(&pool, &record, &read);
	let started = std::time::Instant::now();
	while review.progress().is_some() {
		review.poll();
		assert!(started.elapsed() < Duration::from_secs(120));
		std::thread::sleep(Duration::from_millis(5));
	}
	let moments = review.moments();
	assert!(moments.windows(2).all(|pair| pair[0].at <= pair[1].at));
	let (left, others) = moments
		.iter()
		.partition::<Vec<_>, _>(|moment| moment.kind == review::Kind::Unused);
	assert!(left.len() <= 3 && others.len() <= 3);
}
