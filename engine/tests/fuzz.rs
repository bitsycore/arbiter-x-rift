//! Random games over the M1 test deck. After every decision the rules invariants must hold
//! (`Ruleset::validate` is empty), a pending decision must offer at least one choice, and a
//! replay of the journal must reach the same state hash.

use std::sync::Arc;

use arbiter_x_kernel::bot::run_jobs;
use arbiter_x_kernel::{Engine, Pending, Policy, Ruleset};
use arbiter_x_kernel_rift::{
	CardPool, Choice, GameSetup, Mode, Riftbound, TestOverrides, mixed_test_deck,
};

/// Tiny deterministic generator (xorshift64*), independent from the engine RNG.
struct Picker(u64);

impl Picker {
	fn next(&mut self) -> u64 {
		self.0 ^= self.0 >> 12;
		self.0 ^= self.0 << 25;
		self.0 ^= self.0 >> 27;
		self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
	}

	/// Picks a choice, rarely ending the turn or cancelling a move so games make progress.
	fn pick(&mut self, choices: &[Choice]) -> Choice {
		let busy: Vec<&Choice> = choices
			.iter()
			.filter(|choice| !matches!(choice, Choice::EndTurn | Choice::CancelMove))
			.collect();
		if !busy.is_empty() && self.next() % 10 < 8 {
			return busy[(self.next() % busy.len() as u64) as usize].clone();
		}
		choices[(self.next() % choices.len() as u64) as usize].clone()
	}
}

/// FUZZ_ASK_SINGLE=1: both players are asked even questions with one answer (a person's
/// setting, `GameSetup.ask_single`).
fn setup() -> GameSetup {
	let ask_single = if std::env::var("FUZZ_ASK_SINGLE").is_ok_and(|value| value == "1") {
		vec![arbiter_x_kernel::PlayerId(0), arbiter_x_kernel::PlayerId(1)]
	} else {
		Vec::new()
	};
	GameSetup {
		ask_single,
		mode: Mode::Duel,
		decks: vec![mixed_test_deck(), mixed_test_deck()],
		overrides: TestOverrides {
			skip_deck_validation: true,
			..Default::default()
		},
	}
}

/// What happened in the games.
#[derive(Default)]
struct Seen {
	finished: usize,
	plays: usize,
	moves: usize,
	triggers: usize,
	phase_windows: usize,
	optional: [usize; 2],
	activations: usize,
	stuns: usize,
	buffs: usize,
	predictions: usize,
}

impl Seen {
	fn add(mut self, other: Self) -> Self {
		self.finished += other.finished;
		self.plays += other.plays;
		self.moves += other.moves;
		self.triggers += other.triggers;
		self.phase_windows += other.phase_windows;
		self.activations += other.activations;
		self.stuns += other.stuns;
		self.buffs += other.buffs;
		self.predictions += other.predictions;
		self.optional[0] += other.optional[0];
		self.optional[1] += other.optional[1];
		self
	}
}

/// Plays a seed's game with random choices, its rules checked after each, then plays its
/// journal again.
fn play(pool: &Arc<CardPool>, seed: u64) -> Seen {
	let mut seen = Seen::default();
	let mut game = Engine::with_shared_rules(
		Arc::new(Riftbound::new(pool.clone())),
		setup(),
		seed,
		Policy::solo(),
	)
	.expect("setup");
	let mut picker = Picker(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
	for step in 0..4000 {
		let Pending::Awaiting { player, .. } = game.pending().clone() else {
			seen.finished += 1;
			break;
		};
		if game.state().turn.phase != arbiter_x_kernel_rift::Phase::Main
			&& !game.state().chain.is_empty()
		{
			seen.phase_windows += 1;
		}
		let choices = game.legal_choices(player);
		assert!(
			!choices.is_empty(),
			"seed {seed} step {step}: no legal choice for {:?}",
			game.pending()
		);
		let choice = picker.pick(&choices);
		seen.plays += matches!(choice, Choice::Play { .. }) as usize;
		seen.moves += matches!(choice, Choice::ConfirmMove) as usize;
		seen.optional[0] += matches!(choice, Choice::Use) as usize;
		seen.activations += matches!(choice, Choice::Activate { .. }) as usize;
		seen.optional[1] += matches!(choice, Choice::Decline) as usize;
		seen.predictions += matches!(choice, Choice::Recycle | Choice::KeepOnTop) as usize;
		game.apply(player, choice.clone()).unwrap_or_else(|error| {
			panic!("seed {seed} step {step}: legal choice {choice:?} rejected: {error}")
		});
		let issues = game.rules().validate(game.state());
		assert!(
			issues.is_empty(),
			"seed {seed} step {step} after {choice:?}: {issues:?}"
		);
	}
	seen.stuns += game
		.log()
		.iter()
		.filter(|event| matches!(event, arbiter_x_kernel_rift::Event::Stunned { .. }))
		.count();
	seen.buffs += game
		.log()
		.iter()
		.filter(|event| matches!(event, arbiter_x_kernel_rift::Event::Buffed { .. }))
		.count();
	seen.triggers += game
		.log()
		.iter()
		.filter(|event| matches!(event, arbiter_x_kernel_rift::Event::Triggered { .. }))
		.count();
	let replayed = Engine::replay(
		Riftbound::new(pool.clone()),
		setup(),
		seed,
		Policy::solo(),
		game.journal(),
	)
	.expect("replay");
	assert_eq!(
		replayed.state_hash(),
		game.state_hash(),
		"seed {seed}: replay diverged"
	);
	seen
}

/// The games are played on every thread: a game is its seed's alone.
#[test]
fn random_games_keep_invariants() {
	let pool = Arc::new(CardPool::test_pool());
	// In games/riftbound: FUZZ_GAMES=5000 cargo test --release -p arbiter-x-kernel-rift --test fuzz -- --nocapture
	let games: u64 = std::env::var("FUZZ_GAMES")
		.ok()
		.and_then(|text| text.parse().ok())
		.unwrap_or(150);
	let threads = std::thread::available_parallelism().map_or(1, usize::from);
	let played = run_jobs(
		games,
		threads,
		u64::MAX,
		|seed| play(&pool, seed),
		|_| false,
	);
	let Seen {
		finished,
		plays,
		moves,
		triggers,
		phase_windows,
		optional,
		activations,
		stuns,
		buffs,
		predictions,
	} = (played.into_iter().map(|(_, seen)| seen)).fold(Seen::default(), Seen::add);
	println!(
		"{finished}/{games} games finished, {plays} cards played, {moves} moves, {triggers} triggers, \
		 {phase_windows} decisions in a chain window outside the Main Phase, optional abilities \
		 used {} / declined {}",
		optional[0], optional[1]
	);
	println!(
		"{activations} activated abilities, {stuns} stuns, {buffs} buffs, {predictions} predictions"
	);
	assert!(stuns > 30, "too few stuns: {stuns}");
	assert!(buffs > 30, "too few buffs: {buffs}");
	assert!(predictions > 30, "too few predictions: {predictions}");
	assert!(activations > 50, "too few activations: {activations}");
	assert!(
		optional[0] > 10 && optional[1] > 10,
		"optional abilities: {optional:?}"
	);
	assert!(triggers > 300, "too few triggers: {triggers}");
	assert!(
		phase_windows > 50,
		"too few start/hold/end of turn chains: {phase_windows}"
	);
	assert!(
		finished as u64 * 3 > games * 2,
		"only {finished} of {games} games finished"
	);
	assert!(
		plays > 1000 && moves > 500,
		"too little action: {plays} plays, {moves} moves"
	);
}
