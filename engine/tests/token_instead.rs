//! What a "you may play … instead" says of itself (rules: token.instead): the token replaced,
//! the one played instead and where, for the table to show.

use std::sync::Arc;

use arbiter_x_kernel::{CardId, Engine, Pending, PlayerId, Policy};
use arbiter_x_kernel_rift::{
	CardPool, Choice, GameSetup, Location, Mode, Riftbound, TestOverrides, mixed_test_deck,
	open_token_instead,
};

const P1: PlayerId = PlayerId(0);

/// A game where P1 has the unit with the replacement at the first battlefield and plays `card`
/// to its base, up to the question.
fn asked(card: &str) -> Engine<Riftbound> {
	let pool = Arc::new(CardPool::test_pool());
	let setup = GameSetup {
		mode: Mode::Duel,
		decks: vec![mixed_test_deck(), mixed_test_deck()],
		overrides: TestOverrides {
			first_player: Some(P1),
			skip_mulligan: true,
			skip_deck_validation: true,
			hand: [(P1, vec![CardId::new(card)])].into(),
			runes: [(P1, 6)].into(),
			battlefield_controllers: [(0, P1)].into(),
			battlefield_units: [(0, [(P1, vec![CardId::new("test:gadgeteer")])].into())].into(),
			..Default::default()
		},
		ask_single: Vec::new(),
	};
	let mut game = arbiter_x_kernel_rift::new_game(setup, pool.clone(), 1, Policy::solo()).unwrap();
	let mut played = false;
	for _ in 0..40 {
		if open_token_instead(&pool, game.state()).is_some() {
			return game;
		}
		let Pending::Awaiting { player, .. } = *game.pending() else {
			break;
		};
		let choices = game.legal_choices(player);
		let named = |object| game.state().object(object).card.0.as_ref() == card;
		let base = Choice::Destination {
			to: Location::Base(P1),
		};
		let choice = choices
			.iter()
			.find(|choice| !played && matches!(choice, Choice::Play { card } if named(*card)))
			.or_else(|| choices.iter().find(|choice| **choice == base))
			.or_else(|| choices.iter().find(|choice| **choice == Choice::Pass))
			.unwrap_or(&choices[0])
			.clone();
		played |= matches!(choice, Choice::Play { .. });
		game.apply(player, choice).unwrap();
	}
	panic!("never asked")
}

#[test]
fn the_place_is_the_replaced_tokens() {
	// "When you play me, play a … token here.", the unit played to the base.
	let game = asked("test:recruiter");
	let open = open_token_instead(&CardPool::test_pool(), game.state()).unwrap();
	let source = game.state().object(open.source);
	assert_eq!(source.card, CardId::new("test:gadgeteer"));
	assert_eq!(
		game.state().object(open.of).card,
		CardId::new("test:recruiter")
	);
	assert_eq!(open.instead, CardId::new("token:mech:3"));
	assert_eq!(open.place, Some(Location::Base(P1)));
	assert_ne!(source.zone, Location::Base(P1).zone());
}

#[test]
fn no_place_yet_when_the_player_chooses_it() {
	// "Play a … token.", with a battlefield controlled.
	let game = asked("test:kraken-priest");
	let open = open_token_instead(&CardPool::test_pool(), game.state()).unwrap();
	assert_eq!(open.place, None);
	assert_eq!(open.count, 1);
}
