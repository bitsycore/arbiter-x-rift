//! Property test: over random games, no player's view or redacted event stream ever
//! contains the identity of a card that player may not see: opponents' hands, every deck.
//! Every event, whatever its kind, may only name a card the viewer has seen in a view.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use serde_json::Value;

use arbiter_x_kernel::bot::run_jobs;
use arbiter_x_kernel::{Engine, ObjectId, Pending, PlayerId, Policy, Viewer, check_imagined};
use arbiter_x_kernel_rift::library::parse_deck;
use arbiter_x_kernel_rift::pack::CardPack;
use arbiter_x_kernel_rift::setup::validate_deck;
use arbiter_x_kernel_rift::state::{PaidAction, Prompt, Zone};
use arbiter_x_kernel_rift::view::HIDDEN_OBJECT;
use arbiter_x_kernel_rift::{
	CardPool, Choice, Decision, DeckList, Event, GameSetup, GameState, Mode, Riftbound,
	TestOverrides, mixed_test_deck,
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

/// Every `(object, card)` pair a JSON value names: objects with an `id` (or `object`) and a
/// `card` field.
fn named_cards(value: &Value, out: &mut Vec<(u64, String)>) {
	match value {
		Value::Object(fields) => {
			let object = fields
				.get("id")
				.or_else(|| fields.get("object"))
				.and_then(Value::as_u64);
			if let (Some(object), Some(card)) = (object, fields.get("card").and_then(Value::as_str))
			{
				out.push((object, card.to_string()));
			}
			for field in fields.values() {
				named_cards(field, out);
			}
		}
		Value::Array(items) => items.iter().for_each(|item| named_cards(item, out)),
		_ => {}
	}
}

/// The object ids a decision names (its card, source, unit, spell, targets…).
fn decision_objects(value: &Value, out: &mut Vec<u64>) {
	match value {
		Value::Object(fields) => {
			for (key, field) in fields {
				let object = matches!(
					key.as_str(),
					"card"
						| "source"
						| "unit"
						| "spell"
						| "cards"
						| "targets"
						| "victims"
						| "sources"
				);
				match field {
					Value::Number(number) if object => out.extend(number.as_u64()),
					Value::Array(items) if object => {
						out.extend(items.iter().filter_map(Value::as_u64));
					}
					_ => decision_objects(field, out),
				}
			}
		}
		Value::Array(items) => items.iter().for_each(|item| decision_objects(item, out)),
		_ => {}
	}
}

/// The card being played or paid for right now, if any: a card played from the top of a deck
/// ("look at the top 3, play one") stays there, known to its player, while it is played.
fn being_played(state: &GameState) -> Option<ObjectId> {
	match &state.prompt {
		Some(Prompt::Play(draft)) => Some(draft.card),
		Some(Prompt::Pay(payment)) => match &payment.action {
			PaidAction::Play(draft) => Some(draft.card),
			_ => None,
		},
		_ => None,
	}
}

/// The deck cards `player` may see right now because it is digging or predicting: the cards of
/// an open dig (rules: effect.dig) or Predict (rules: keyword.vision) of theirs.
fn looking_at(state: &GameState, player: PlayerId) -> Vec<ObjectId> {
	match &state.prompt {
		Some(Prompt::Dig(digging)) if digging.player == player => digging.cards.clone(),
		Some(Prompt::Predict {
			player: predicting,
			card,
			next,
			..
		}) if *predicting == player => std::iter::once(*card).chain(next.iter().copied()).collect(),
		_ => Vec::new(),
	}
}

fn test_setup() -> GameSetup {
	GameSetup {
		ask_single: Vec::new(),
		mode: Mode::Duel,
		decks: vec![mixed_test_deck(), mixed_test_deck()],
		overrides: TestOverrides {
			skip_deck_validation: true,
			..Default::default()
		},
	}
}

#[test]
fn views_never_leak_hidden_cards() {
	let pool = Arc::new(CardPool::test_pool());
	let games = (1000..1040u64).map(|seed| (seed, test_setup()));
	let (hidden_draws, named_in_events, _) = check_games(pool, games, 3000);
	assert!(hidden_draws > 500);
	assert!(named_in_events > 1000);
}

/// A card played from the top of a deck ("Reveal the top 2 cards. You may play one."): while
/// its player answers the play's steps, the other player's view of the question names no
/// object of the deck.
#[test]
fn deck_plays_never_leak() {
	let pool = Arc::new(CardPool::test_pool());
	let card = |id: &str| arbiter_x_kernel::CardId::new(id);
	let games = (3000..3040u64).map(|seed| {
		let mut setup = test_setup();
		let overrides = &mut setup.overrides;
		overrides.first_player = Some(PlayerId(0));
		overrides.skip_mulligan = true;
		overrides.battlefield_controllers.insert(0, PlayerId(0));
		overrides
			.battlefield_units
			.entry(0)
			.or_default()
			.insert(PlayerId(0), vec![card("test:unit-1")]);
		overrides
			.hand
			.insert(PlayerId(0), vec![card("test:showcase"); 4]);
		overrides.runes.insert(PlayerId(0), 6);
		overrides
			.deck_top
			.insert(PlayerId(0), vec![card("test:unit-3"); 8]);
		(seed, setup)
	});
	let (_, _, deck_plays) = check_games(pool, games, 200);
	assert!(deck_plays > 0, "no play from a deck was checked");
}

/// The same over the real card pack's official starter decks (level 1), each against the next,
/// when the pack is there.
#[test]
fn starter_decks_never_leak_hidden_cards() {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/riftbound/data/packs");
	if !dir.exists() {
		println!("no card pack at {}: skipped", dir.display());
		return;
	}
	let pack = CardPack::load(&dir).expect("card pack");
	let library = pack.library();
	let pool = pack.pool.clone();
	let decks: Vec<DeckList> = pack
		.decks
		.iter()
		.filter(|entry| entry.level == 1)
		.map(|entry| {
			let deck = parse_deck(&entry.text, &library).expect("starter deck");
			validate_deck(&pool, PlayerId(0), &deck).expect("valid starter deck");
			deck
		})
		.collect();
	assert!(decks.len() >= 15, "{} starter decks", decks.len());
	let games = (0..decks.len() * 2).map(|index| {
		let deck = index % decks.len();
		let other = (deck + 1 + index / decks.len()) % decks.len();
		let setup = GameSetup {
			ask_single: Vec::new(),
			mode: Mode::Duel,
			decks: vec![decks[deck].clone(), decks[other].clone()],
			overrides: Default::default(),
		};
		(2000 + index as u64, setup)
	});
	let (hidden_draws, named_in_events, _) = check_games(pool, games, 3000);
	assert!(hidden_draws > 500);
	assert!(named_in_events > 1000);
}

/// Plays each `(seed, setup)` with random choices for up to `steps` inputs, checking every
/// player's view and event stream after each; returns the hidden draws redacted, the cards
/// named in events and the plays from a deck. The games are played on every thread.
fn check_games(
	pool: Arc<CardPool>,
	games: impl Iterator<Item = (u64, GameSetup)>,
	steps: usize,
) -> (u32, u32, u32) {
	let games: Vec<(u64, GameSetup)> = games.collect();
	let threads = std::thread::available_parallelism().map_or(1, usize::from);
	let check = |index: u64| {
		let (seed, setup) = games[index as usize].clone();
		check_game(&pool, seed, setup, steps)
	};
	let mut counts = [0; 5];
	for (_, checked) in run_jobs(games.len() as u64, threads, u64::MAX, check, |_| false) {
		for (count, more) in counts.iter_mut().zip(checked) {
			*count += more;
		}
	}
	let [
		checked_views,
		hidden_draws,
		named_in_events,
		deck_decisions,
		deck_plays,
	] = counts;
	println!(
		"{checked_views} views checked, {hidden_draws} hidden draws redacted, {named_in_events} cards named in events, {deck_decisions} other players' decisions checked ({deck_plays} plays from a deck)"
	);
	(hidden_draws, named_in_events, deck_plays)
}

/// One game of `check_games`: the views checked, the hidden draws redacted, the cards named in
/// events, the other players' decisions checked and the plays from a deck.
fn check_game(pool: &Arc<CardPool>, seed: u64, setup: GameSetup, steps: usize) -> [u32; 5] {
	let mut checked_views = 0;
	let mut hidden_draws = 0;
	let mut named_in_events = 0;
	let mut deck_decisions = 0;
	let mut deck_plays = 0;
	let mut game = Engine::with_shared_rules(
		Arc::new(Riftbound::new(pool.clone())),
		setup,
		seed,
		Policy::solo(),
	)
	.expect("setup");
	let mut picker = Picker(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
	let players = [PlayerId(0), PlayerId(1)];
	let mut seen = 0;
	// Per viewer: the objects whose card it has seen in a view so far.
	let mut known: [BTreeSet<(u64, String)>; 2] = Default::default();
	// Per viewer: the objects revealed to it ("They reveal their hand").
	let mut revealed: [BTreeSet<u32>; 2] = Default::default();
	// Per viewer: its own deck cards it predicted and kept on top (still known to it).
	let mut predicted: [BTreeSet<ObjectId>; 2] = Default::default();
	for step in 0..steps {
		// An imagined game shows each player what the real one shows, and breaks no rule.
		if step % 16 == 0 {
			for viewer in players {
				for world in 0..2 {
					let sim = check_imagined(&game, viewer, seed * 31 + world)
						.unwrap_or_else(|error| panic!("seed {seed}: {error}"));
					let Some(sim) = sim else {
						continue;
					};
					// And it is made without reading what the viewer may not see: with
					// every such card of the other players replaced, the same game.
					let state = game.state();
					let named = arbiter_x_kernel_rift::view::named_by_prompt(state);
					let mut blank = state.clone();
					blank.touch();
					for object in &state.objects {
						let hidden = matches!(
							object.zone,
							Zone::Hand(_)
								| Zone::MainDeck(_)
								| Zone::RuneDeck(_)
								| Zone::Facedown(_)
						);
						if hidden
							&& object.owner != viewer
							&& !named.contains(&object.id)
							&& !arbiter_x_kernel_rift::view::can_see(Viewer::Player(viewer), object)
						{
							let legend = state.player(object.owner).legend_zone[0];
							blank.object_mut(object.id).card = state.object(legend).card.clone();
						}
					}
					let again = arbiter_x_kernel_rift::view::imagine(
						&blank,
						sim.rules().pool(),
						viewer,
						seed * 31 + world,
					);
					for object in &sim.state().objects {
						assert!(
							again.object(object.id).card == object.card,
							"seed {seed}: the game {viewer} imagines reads a hidden card"
						);
					}
				}
			}
		}
		let log = game.log();
		for viewer in players {
			let view = game.view(Viewer::Player(viewer));
			for event in game.events_for(&log[seen..], Viewer::Player(viewer)) {
				if let Event::Revealed { object, .. } = event {
					revealed[viewer.0 as usize].insert(object.0);
				}
			}
			// What this viewer may see of its own deck: the cards of its open dig or Predict
			// (a kept predicted card stays known on top), and the card it is playing from the
			// top of its deck. Opponents see only what was revealed to them.
			let state = game.state();
			let looking = looking_at(state, viewer);
			predicted[viewer.0 as usize].extend(
				looking
					.iter()
					.filter(|_| matches!(state.prompt, Some(Prompt::Predict { .. }))),
			);
			let playing = being_played(state);
			// Another player's dig or Predict names no deck card (rules: effect.dig).
			if let Pending::Awaiting { player, decision } = &view.pending
				&& *player != viewer
			{
				match decision {
					Decision::Dig { cards, .. } => {
						assert!(cards.is_empty(), "seed {seed}: {viewer} sees a dig's cards")
					}
					Decision::Predict { card } => assert_eq!(
						*card, HIDDEN_OBJECT,
						"seed {seed}: {viewer} sees the predicted card"
					),
					_ => {}
				}
			}
			// Nor any card on top of a deck it names (a card played from the top of a deck:
			// `Decision::Play { card }`).
			if let Pending::Awaiting { player, decision } = &view.pending
				&& *player != viewer
			{
				let mut named = Vec::new();
				decision_objects(
					&serde_json::to_value(decision).expect("decision"),
					&mut named,
				);
				for object in named {
					let Some(object) = state.objects.get(object as usize) else {
						continue;
					};
					// Even a revealed one: like a dig's cards, the question stays its player's.
					assert!(
						!matches!(object.zone, Zone::MainDeck(_) | Zone::RuneDeck(_)),
						"seed {seed}: {viewer} sees {:?} in a deck through {decision:?}",
						object.id
					);
				}
				deck_decisions += 1;
				// A card dug from a deck is banished, then played from there (errata).
				if playing.is_some_and(|card| {
					matches!(
						state.object(card).zone,
						Zone::MainDeck(_) | Zone::Banishment(_)
					)
				}) {
					deck_plays += 1;
				}
			}
			for (name, player) in &view.players {
				let mine = *name == viewer.to_string();
				let revealed = &revealed[viewer.0 as usize];
				// Only cards revealed from it (rules: effect.reveal-hand).
				assert!(
					mine || player
						.hand
						.cards
						.iter()
						.all(|card| revealed.contains(&card.id.0)),
					"seed {seed}: {viewer} sees {name}'s hand"
				);
				// Decks are secret.
				for card in &player.main_deck.cards {
					let allowed = revealed.contains(&card.id.0)
						|| (mine
							&& (looking.contains(&card.id)
								|| predicted[viewer.0 as usize].contains(&card.id)
								// A card its dig kept on top ("chooses one": they looked
								// at it; rules: effect.dig-keep).
								|| state.object(card.id).chosen_by.is_some()
								|| playing == Some(card.id)));
					assert!(
						allowed,
						"seed {seed}: {viewer} sees {:?} ({}) in {name}'s deck",
						card.id, card.card
					);
				}
				assert!(
					player.rune_deck.cards.is_empty(),
					"seed {seed}: {viewer} sees into {name}'s rune deck"
				);
			}
			checked_views += 1;
			let mut shown = Vec::new();
			named_cards(&serde_json::to_value(&view).expect("view"), &mut shown);
			let known = &mut known[viewer.0 as usize];
			known.extend(shown);
			let mut died = Vec::new();
			for event in game.events_for(&log[seen..], Viewer::Player(viewer)) {
				// A unit that died is in the trash face up, public even when the cost of its own
				// Deathknell ("recycle me to …") takes it from there before any view shows it.
				if let Event::UnitKilled { card, .. } = &event {
					died.push(card.clone());
				}
				if let Event::Put { object, card, .. } = &event
					&& died.contains(card)
				{
					known.insert((u64::from(object.0), card.to_string()));
					continue;
				}
				// A reveal shows the card to every player, a draw to the player who draws it: it
				// is how they learn it ("Draw 1, then discard 1" with an empty hand discards the
				// card drawn before any view shows it).
				if let Event::Revealed { object, card, .. } = &event {
					known.insert((u64::from(object.0), card.to_string()));
					continue;
				}
				// A burned card goes to the trash face up, public even when a second burn out
				// in the same step shuffles it back into the deck before any view shows it.
				if let Event::Burned { object, card, .. } = &event {
					known.insert((u64::from(object.0), card.to_string()));
					continue;
				}
				if matches!(event, Event::Drew { player, .. } if player == viewer) {
					continue;
				}
				let mut named = Vec::new();
				named_cards(&serde_json::to_value(&event).expect("event"), &mut named);
				for pair in named {
					named_in_events += 1;
					assert!(
						known.contains(&pair),
						"seed {seed}: {viewer} learns {pair:?} from {event:?}"
					);
				}
				if let Event::Drew { player, card, .. } = event
					&& player != viewer
				{
					assert!(card.is_none(), "seed {seed}: {viewer} sees {player}'s draw");
					hidden_draws += 1;
				}
			}
		}
		let spectator = game.view(Viewer::Spectator);
		assert!(
			spectator
				.players
				.values()
				.all(|player| player.hand.cards.is_empty())
		);
		seen = log.len();
		let Pending::Awaiting { player, .. } = game.pending().clone() else {
			break;
		};
		let choices = game.legal_choices(player);
		let choice = picker.pick(&choices);
		game.apply(player, choice).expect("legal choice");
	}
	[
		checked_views,
		hidden_draws,
		named_in_events,
		deck_decisions,
		deck_plays,
	]
}
