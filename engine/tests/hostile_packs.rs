//! What a stranger's card may not do: end the program, keep the game busy for hours or fill the
//! memory. Each card here is one a pack may have; without the engine's limits most of these tests
//! would not end.

use std::fmt::Write as _;
use std::sync::Arc;

use arbiter_x_kernel::{CardId, Engine, ObjectId, Pending, PlayerId, Policy};
use arbiter_x_kernel_rift::pack::{PackCard, pack_from_pool};
use arbiter_x_kernel_rift::{
	CardPool, Choice, GameSetup, GameState, Mode, Riftbound, TestOverrides, might, might_sources,
	mixed_test_deck,
};

const P1: PlayerId = PlayerId(0);

/// The test cards and `cards`, which are checked as a pack's are.
fn pool(cards: &str) -> Result<Arc<CardPool>, String> {
	let (mut pool, mut alone) = (CardPool::test_pool(), CardPool::new());
	for card in serde_norway::from_str::<Vec<PackCard>>(cards).unwrap() {
		alone.insert(card.card.clone());
		pool.insert(card.card);
	}
	pack_from_pool(&alone, "x", "X", "1", None).map(|_| Arc::new(pool))
}

fn game(pool: &Arc<CardPool>, hand: &[&str], base: &[&str]) -> Engine<Riftbound> {
	let ids = |ids: &[&str]| ids.iter().map(|id| CardId::new(*id)).collect::<Vec<_>>();
	let setup = GameSetup {
		mode: Mode::Duel,
		decks: vec![mixed_test_deck(), mixed_test_deck()],
		overrides: TestOverrides {
			first_player: Some(P1),
			skip_mulligan: true,
			skip_deck_validation: true,
			hand: [(P1, ids(hand))].into(),
			base: [(P1, ids(base))].into(),
			runes: [(P1, 6)].into(),
			..Default::default()
		},
		ask_single: Vec::new(),
	};
	arbiter_x_kernel_rift::new_game(setup, pool.clone(), 1, Policy::solo()).unwrap()
}

/// Plays `card`, then lets what it does resolve, for `answers` answers at most, with what `each`
/// state holds checked.
fn play(
	game: &mut Engine<Riftbound>,
	card: &str,
	answers: usize,
	mut each: impl FnMut(&GameState),
) {
	let mut played = false;
	for _ in 0..answers {
		let Pending::Awaiting { player, .. } = *game.pending() else {
			break;
		};
		let choices = game.legal_choices(player);
		let named = |object| game.state().object(object).card.0.as_ref() == card;
		let choice = choices
			.iter()
			.find(|choice| !played && matches!(choice, Choice::Play { card } if named(*card)))
			.or_else(|| choices.iter().find(|choice| **choice == Choice::Pass))
			.unwrap_or(&choices[0])
			.clone();
		if choice == Choice::EndTurn {
			break;
		}
		played |= matches!(choice, Choice::Play { .. });
		game.apply(player, choice).unwrap();
		each(game.state());
	}
	assert!(played);
}

fn in_base(state: &GameState, card: &str) -> Vec<ObjectId> {
	let base = state.player(P1).base.iter().copied();
	base.filter(|object| state.object(*object).card.0.as_ref() == card)
		.collect()
}

/// A unit's auras, `count` of them, each on the units of some Might.
fn mighty_auras(count: usize) -> String {
	let mut card = String::from(
		"- id: x:aura\n  name: Aura\n  card_type: unit\n  energy_cost: 1\n  might: 5\n  status: implemented\n  auras:\n",
	);
	for _ in 0..count {
		card += "  - { to: { what: unit, where: { min_might: 1 } }, grant: { might: 1 } }\n";
	}
	card
}

const SWARM: &str = "
- id: x:swarm
  name: Swarm
  card_type: spell
  energy_cost: 1
  status: implemented
  effect:
    do: times
    count: 99
    effect:
      do: times
      count: 99
      effect: { do: token, token: { name: Bug, card_type: unit, might: 1 }, count: 99 }
";

/// An aura that reads Might asks what the others give, which ask it in turn: in every order, ten
/// would be read millions of times.
#[test]
fn auras_that_read_might_end() {
	// Two as written: each is read without itself, with the other.
	let two = pool(&mighty_auras(1)).unwrap();
	let game_of = game(&two, &[], &["x:aura"; 2]);
	let state = game_of.state();
	for unit in in_base(state, "x:aura") {
		assert_eq!(might(&two, state, unit), 7);
	}
	let many = pool(&mighty_auras(30)).unwrap();
	let game_of = game(&many, &[], &["x:aura"; 12]);
	let state = game_of.state();
	for unit in in_base(state, "x:aura") {
		assert!(might(&many, state, unit) >= 5);
	}
}

/// "While it is [Mighty], it has an additional +1 Might.": an Equipment's own bonus is read
/// without itself, as any aura is.
#[test]
fn an_equipment_that_reads_the_might_of_its_unit_ends() {
	let card = "
- id: x:blade
  name: Blade
  card_type: gear
  energy_cost: 1
  tags: [Equipment]
  equipment: { might: 1 }
  auras:
  - { to: me, grant: { might: 1 }, conditions: [ { is: mighty, who: it } ] }
  status: implemented
";
	let pool = pool(card).unwrap();
	for (unit, with_it) in [("test:unit-3", 4), ("test:unit-5", 7)] {
		let game = game(&pool, &[], &["x:blade", unit]);
		let mut state = game.state().clone();
		let (blade, unit) = (in_base(&state, "x:blade")[0], in_base(&state, unit)[0]);
		let alone = might(&pool, &state, unit);
		state.touch();
		state.object_mut(blade).attached_to = Some(unit);
		assert_eq!(might(&pool, &state, unit), with_it);
		let given: i64 = (might_sources(&pool, &state, unit).iter())
			.map(|(_, might)| might)
			.sum();
		assert_eq!(given, i64::from(with_it - alone));
	}
}

/// A million tokens from one spell: those the game has room for are played, and it goes on.
#[test]
fn a_spell_that_plays_a_million_tokens_ends() {
	let pool = pool(SWARM).unwrap();
	let mut game = game(&pool, &["x:swarm"], &[]);
	let mut most = 0;
	play(&mut game, "x:swarm", 5, |state| {
		most = most.max(state.player(P1).base.len());
	});
	assert!((100..=200).contains(&most), "{most} in the base");
	assert!(matches!(game.pending(), Pending::Awaiting { .. }));
}

/// The same with a board full of auras that each token reads.
#[test]
fn many_tokens_and_many_auras_end() {
	let pool = pool(&format!("{}{SWARM}", mighty_auras(5))).unwrap();
	let mut game = game(&pool, &["x:swarm"], &["x:aura"; 2]);
	play(&mut game, "x:swarm", 5, |_| {});
}

/// Tokens whose arrival plays more of them, by several cards at once: what waits has an end, and
/// the players are asked between two of them.
#[test]
fn triggers_that_trigger_one_another_do_not_pile_up() {
	let more = "effect: { do: token, token: { name: Bug, card_type: unit, might: 1 }, count: 99 }";
	let card = format!(
		"
- id: x:spawn
  name: Spawn
  card_type: unit
  energy_cost: 1
  might: 5
  triggers:
  - {{ when: played, {more} }}
  - {{ when: you_play_token, {more} }}
  status: implemented
"
	);
	let pool = pool(&card).unwrap();
	let mut game = game(&pool, &["x:spawn"], &["x:spawn"; 2]);
	let mut most = 0;
	play(&mut game, "x:spawn", 1500, |state| {
		most = most.max(state.chain.len() + state.pending_triggers.len());
	});
	assert!((200..=500).contains(&most), "{most} waiting");
}

/// A card holds no more than a card may, however it is written.
#[test]
fn a_card_longer_than_any_is_refused() {
	let long = |steps: usize| {
		let mut card = String::from(
			"- id: x:long\n  name: Long\n  card_type: spell\n  energy_cost: 1\n  status: implemented\n  effect:\n    do: then\n    steps:\n",
		);
		for _ in 0..steps {
			writeln!(card, "    - {{ do: ready, target: me }}").unwrap();
		}
		card
	};
	assert!(pool(&long(50)).is_ok());
	let error = pool(&long(200)).unwrap_err();
	assert!(
		error.contains("x:long") && error.contains("values"),
		"{error}"
	);
}
