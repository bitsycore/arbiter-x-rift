//! Plain-English text for frontends: events, choices, cards and places, as seen by one viewer.
//!
//! Everything here respects hidden information: a card in a zone the viewer can't see is named
//! "a card". Feed it events already redacted with `Game::events_for`.

use arbiter_x_kernel::{CardId, ObjectId, PlayerId, Viewer};

use crate::cards::{
	Amount, Aura, CardDef, CardPool, CardType, Check, Chooses, Condition, Count, Domain, Effect,
	MoveTo, On, PlayCost, PlayFilter, Power, PutTo, Query, Side, Speed, Subject, TargetKind,
	TargetPlace, When,
};
use crate::decision::{Choice, PlayStep};
use crate::event::{Event, PointReason};
use crate::state::{ChainItem, GameState, Location, PendingTrigger, Prompt, Zone};
use crate::timing::OpenPlace;
use crate::view::can_see;

/// How a line should be emphasized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
	/// Main actions (plays, moves).
	Normal,
	/// Bookkeeping (passes, payments).
	Detail,
	/// Important outcomes (points, deaths, wins).
	Highlight,
	/// Section headers (turns, showdowns, combats).
	Header,
}

/// One narrated line. `actor` is the player who did it, if any (for coloring); `cards` are the
/// cards it names that the viewer could see (for a log browser's details).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
	pub tone: Tone,
	pub actor: Option<PlayerId>,
	pub text: String,
	pub cards: Vec<CardId>,
}

/// Names things for one viewer.
pub struct Narrator<'a> {
	pub pool: &'a CardPool,
	pub state: &'a GameState,
	pub viewer: Viewer,
}

mod cards;
mod conditions;
mod effects;
mod events;
mod names;
mod phrases;

pub use cards::*;
pub use conditions::*;
pub use effects::*;
use events::*;
pub use phrases::{group_text, slot_text, target_text};

#[cfg(test)]
mod cost_tests {
	use super::*;

	#[test]
	fn costs_read_as_icons() {
		assert_eq!(
			cost_icons(2, &[Power::Domain(Domain::Order)], &[]),
			"2⚪ 1🟨"
		);
		assert_eq!(
			cost_icons(3, &[Power::Card, Power::Card], &[Domain::Fury]),
			"3⚪ 2🟥"
		);
		assert_eq!(cost_icons(0, &[Power::Any], &[Domain::Calm]), "1🌈");
		assert_eq!(cost_icons(0, &[], &[]), "0⚪");
	}

	#[test]
	fn an_ability_reads_its_whole_cost_then_its_effect() {
		use crate::cards::{Activated, Effect};
		let mut ability = Activated::new(Effect::Draw { count: 1 });
		assert_eq!(ability_text(&ability, &[]), "Draw a card");
		ability.energy = 1;
		ability.power = vec![Power::Card];
		ability.exhaust = true;
		assert_eq!(
			ability_text(&ability, &[Domain::Fury]),
			"{1}[Fury], Exhaust: Draw a card"
		);
		ability.kill_self = true;
		assert_eq!(
			ability_text(&ability, &[]),
			"{1}[Rainbow], Kill this, Exhaust: Draw a card"
		);
		assert_eq!(cost_marks(0, &[], &[]), "{0}");
		assert_eq!(
			cost_marks(0, &[Power::Card], &[Domain::Fury, Domain::Calm]),
			"[Fury]/[Calm]"
		);
	}

	/// The cards a cost takes are named by what happens to them and by their kind.
	#[test]
	fn an_ability_says_which_cards_its_cost_takes() {
		use crate::cards::{Activated, Effect, TargetFilter};
		let ability = || Activated::new(Effect::Draw { count: 1 });
		let said = |ability: &Activated| (cost_cards_verb(ability), cost_cards_text(ability));
		assert_eq!(said(&ability()), (None, None));
		let cases = [
			(
				Activated {
					kill_units: 1,
					..ability()
				},
				"Kill",
				"Kill a friendly unit",
			),
			(
				Activated {
					kill_units: 1,
					kill_what: Some(Chooses::UnitOrGear),
					..ability()
				},
				"Kill",
				"Kill a friendly unit or gear",
			),
			(
				Activated {
					discard: 1,
					..ability()
				},
				"Discard",
				"Discard 1",
			),
			(
				Activated {
					discard: 1,
					discard_what: Some(Chooses::Spell),
					..ability()
				},
				"Discard",
				"Discard a spell",
			),
			(
				Activated {
					recycle: 3,
					..ability()
				},
				"Recycle",
				"Recycle 3 from your trash",
			),
			(
				Activated {
					recycle: 1,
					recycle_what: Some(Chooses::Unit),
					..ability()
				},
				"Recycle",
				"Recycle a unit from your trash",
			),
			(
				Activated {
					recycle: 1,
					recycle_what: Some(Chooses::UnitOrGear),
					banish: true,
					..ability()
				},
				"Banish",
				"Banish a unit or gear from your trash",
			),
			(
				Activated {
					exhaust_units: 1,
					exhaust_what: Some(TargetFilter {
						min_might: Some(5),
						..TargetFilter::default()
					}),
					..ability()
				},
				"Exhaust",
				"Exhaust a friendly [Mighty] unit",
			),
		];
		for (ability, verb, text) in cases {
			assert_eq!(said(&ability), (Some(verb), Some(text.to_string())));
			assert_eq!(ability_text(&ability, &[]), format!("{text}: Draw a card"));
		}
	}

	#[test]
	fn a_log_line_says_where_a_card_went() {
		use crate::cards::PutTo;
		assert_eq!(events::rune_text(Domain::Order), "an Order rune");
		assert_eq!(events::rune_text(Domain::Fury), "a Fury rune");
		assert_eq!(
			events::put_text("Mira", "P1", PutTo::Hand),
			"Mira returns to P1's hand."
		);
		assert_eq!(
			events::put_text("Mira", "P1", PutTo::DeckBottom),
			"Mira is recycled."
		);
		assert_eq!(
			events::put_text("Mira", "P1", PutTo::Base),
			"Mira returns to P1's base."
		);
	}
}

/// The words of effects, each written as in a pack and read as on its card.
#[cfg(test)]
mod wording_tests {
	use super::*;

	fn said(effect: &str) -> String {
		effect_text(&serde_json::from_str(effect).expect("an effect"))
	}

	/// Each pair is an effect and its words.
	fn check(cases: &[(&str, &str)]) {
		for (effect, words) in cases {
			assert_eq!(said(effect), *words, "{effect}");
		}
	}

	#[test]
	fn a_target_keeps_its_limits() {
		check(&[
			(
				r#"{"do":"where","filter":{"max_might":3},"effect":{"do":"kill","target":"enemy_unit"}}"#,
				"kill an enemy unit with 3 Might or less",
			),
			(
				r#"{"do":"where","filter":{"attacking":true},"effect":{"do":"stun","target":"any_unit"}}"#,
				"stun an attacking unit",
			),
			(
				r#"{"do":"where","filter":{"exhausted":true},"effect":{"do":"give_buff","target":"friendly_unit"}}"#,
				"buff an exhausted friendly unit (+1 Might)",
			),
			(
				r#"{"do":"where","filter":{"moved":true},"effect":{"do":"move","target":"enemy_unit"}}"#,
				"move an enemy unit that moved this turn",
			),
			(
				r#"{"do":"where","filter":{"max_might":3},"effect":{"do":"put","target":"any_unit_or_gear","to":"banishment"}}"#,
				"banish a unit with 3 Might or less or a gear",
			),
			(
				r#"{"do":"where","filter":{"lacks":"temporary"},"effect":{"do":"give_keywords","keywords":["temporary"],"target":"friendly_unit","lasting":true}}"#,
				"choose a friendly unit without [Temporary]: give it [Temporary]",
			),
		]);
	}

	#[test]
	fn a_group_keeps_its_limits() {
		check(&[
			(
				r#"{"do":"each","group":"any_unit","effect":{"do":"where","filter":{"max_might":2},"effect":{"do":"put","target":"any_unit","to":"hand"}}}"#,
				"return all units with 2 Might or less to their owners' hands",
			),
			(
				r#"{"do":"at_battlefield","effect":{"do":"each","group":"enemy_unit_here","effect":{"do":"might","amount":-1,"target":"it"}}}"#,
				"choose a battlefield: give all enemy units there -1 Might this turn",
			),
		]);
	}

	#[test]
	fn up_to_several_reads_as_a_number_of_targets() {
		let up_to = |count: u32| {
			said(&format!(
				r#"{{"do":"up_to","count":{count},"effect":{{"do":"kill","target":"friendly_gear"}}}}"#
			))
		};
		assert_eq!(up_to(1), "kill up to one friendly gear");
		assert_eq!(up_to(3), "kill up to 3 friendly gear");
		assert_eq!(up_to(40), "kill any number of friendly gear");
		check(&[
			(
				r#"{"do":"up_to","count":3,"same_location":true,"effect":{"do":"deal","amount":1,"target":"any_unit"}}"#,
				"deal 1 to up to 3 units at the same location",
			),
			// Not limited to one battlefield, unlike the next one.
			(
				r#"{"do":"up_to","count":40,"total_might":8,"effect":{"do":"move","target":"enemy_unit"}}"#,
				"move any number of enemy units with total Might 8 or less to a single location",
			),
			(
				r#"{"do":"up_to","count":40,"total_might":4,"effect":{"do":"kill","target":"any_unit_at_battlefield"}}"#,
				"kill any number of units at one battlefield with total Might 4 or less",
			),
		]);
	}

	#[test]
	fn a_target_is_named_before_it_is_it() {
		check(&[
			(
				r#"{"do":"if","condition":{"is":"stunned","who":"it"},"effect":{"do":"kill","target":"enemy_unit"},"otherwise":{"do":"stun","target":"enemy_unit"}}"#,
				"choose an enemy unit: if it's stunned, kill it; otherwise stun it",
			),
			(
				r#"{"do":"then","steps":[{"do":"might","amount":2,"target":"any_unit"},{"do":"might","amount":-2,"target":"any_unit"}]}"#,
				"give a unit +2 Might this turn, then give another unit -2 Might this turn",
			),
		]);
	}

	#[test]
	fn another_player_does_it_with_what_is_theirs() {
		let each = |opponents: bool| {
			said(&format!(
				r#"{{"do":"each_player","opponents":{opponents},"effect":{{"do":"kill","target":"friendly_unit"}}}}"#
			))
		};
		assert_eq!(each(false), "each player kills one of their units");
		assert_eq!(each(true), "each opponent kills one of their units");
	}

	/// Might that is more while [Empowered] is one amount and the other, as printed.
	#[test]
	fn might_says_what_empowered_makes_of_it() {
		let more = said(
			r#"{"do":"then","steps":[{"do":"might","amount":2,"target":"any_unit"},{"do":"if","condition":{"is":"empowered","who":"me"},"effect":{"do":"might","amount":2,"target":"it"}}]}"#,
		);
		assert!(more.contains("+2 Might this turn (+4 instead if"), "{more}");
	}

	/// A gear says "this" of itself.
	#[test]
	fn a_gear_is_this() {
		let of = |card_type| said_by(card_type, "if I'm Empowered, ready me");
		assert_eq!(of(CardType::Gear), "if this is Empowered, ready this");
		assert_eq!(of(CardType::Unit), "if I'm Empowered, ready me");
	}

	#[test]
	fn conditions_read_as_on_the_card() {
		let said = |condition: &str| {
			condition_text(&serde_json::from_str::<Condition>(condition).expect("a condition"))
		};
		for (condition, words) in [
			(
				r#"{"is":"played_this_turn","what":"spell","opponent":true,"min":2}"#,
				"an opponent has played another spell this turn",
			),
			(
				r#"{"is":"played_this_turn","what":"unit","non_token":true}"#,
				"you've played a non-token unit this turn",
			),
			(r#"{"not":{"is":"not_your_turn"}}"#, "it's your turn"),
			(r#"{"is":"dug"}"#, "you drew it this way"),
			(r#"{"not":{"is":"dug"}}"#, "you didn't draw it this way"),
			(
				r#"{"not":{"is":"defending","who":"me"}}"#,
				"I'm not defending",
			),
			(
				r#"{"is":"passes","who":"it","filter":{"max_might":3}}"#,
				"it has 3 Might or less",
			),
			(
				r#"{"is":"count","count":"runes","min":7}"#,
				"you control 7 or more runes",
			),
			(
				r#"{"is":"count","count":"runes","max":0}"#,
				"you control no runes",
			),
		] {
			assert_eq!(said(condition), words, "{condition}");
		}
	}

	/// The same instruction for several targets is said once, with their number.
	#[test]
	fn an_instruction_written_twice_is_said_once() {
		check(&[
			(
				r#"{"do":"then","steps":[{"do":"dig","count":1,"what":"unit","rest":"trash","reveal":true},{"do":"if","condition":{"not":{"is":"dug"}},"effect":{"do":"might","amount":2,"target":"me"}}]}"#,
				"reveal the top card of your Main Deck; if it's a unit, draw it; otherwise trash it and give me +2 Might this turn",
			),
			(
				r#"{"do":"then","steps":[{"do":"kill","target":"other_friendly_unit"},{"do":"kill","target":"other_friendly_unit"},{"do":"score","points":1}]}"#,
				"kill 2 other friendly units, then score 1 point",
			),
			(
				r#"{"do":"then","steps":[{"do":"may","effect":{"do":"deal","amount":6,"target":"any_unit"}},{"do":"may","effect":{"do":"deal","amount":6,"target":"any_unit"}}]}"#,
				"deal 6 to up to 2 units",
			),
			(
				r#"{"do":"times","count":2,"effect":{"do":"deal","amount":3,"target":"any_unit"}}"#,
				"do this 2 times: deal 3 to a unit (you can choose different units)",
			),
			// Done now, not each time.
			(
				r#"{"do":"then","steps":[{"do":"later","at":"you_play","play":{"card_type":"unit"},"times":99,"effect":{"do":"give_buff","target":"it"}},{"do":"draw","count":1}]}"#,
				"each time you play a unit this turn, buff it (+1 Might). Draw a card",
			),
		]);
	}

	/// "Another" only of what the card says another of.
	#[test]
	fn a_level_instruction_is_on_any_of_them() {
		check(&[
			(
				r#"{"do":"then","steps":[{"do":"move","target":"enemy_unit"},{"do":"if","condition":{"is":"level","xp":6},"effect":{"do":"stun","target":"enemy_unit"}}]}"#,
				"move an enemy unit, then if you have 6 or more XP, stun an enemy unit",
			),
			(
				r#"{"do":"then","steps":[{"do":"move","target":"enemy_unit"},{"do":"trade","target":"enemy_unit","other":"it"}]}"#,
				"move an enemy unit, then it and another enemy unit at its destination deal damage \
				 equal to their Mights to each other",
			),
			(
				r#"{"do":"trade","target":"any_unit","other":"any_unit"}"#,
				"two units deal damage equal to their Mights to each other",
			),
		]);
	}

	/// The token just played has its name, and what follows is about it.
	#[test]
	fn a_token_played_is_named_after() {
		check(&[(
			r#"{"do":"then","steps":[{"do":"token","token":{"name":"Reflection","card_type":"unit"},"count":1},{"do":"become_copy","of":"any_unit"},{"do":"give_keywords","keywords":["temporary"],"target":"it","lasting":true}]}"#,
			"play a 0 Might Reflection unit token to your base, then the Reflection becomes a copy \
			 of a unit, then give the Reflection [Temporary]",
		)]);
	}

	/// A cost whose Energy alone is ignored still has its Power, and "that much" is what was
	/// paid.
	#[test]
	fn what_is_still_paid_and_what_it_gives() {
		check(&[
			(
				r#"{"do":"play","target":"trash_unit","cost":"ignore_energy"}"#,
				"play a unit from your trash, ignoring its Energy cost (you must still pay its \
				 Power cost)",
			),
			(
				r#"{"do":"add","power":["any"],"only":"gear"}"#,
				"add [Rainbow] (only to play gear or use gear abilities)",
			),
			(
				r#"{"do":"times","count":"paid","effect":{"do":"add","power":["any"]}}"#,
				"add that much [Rainbow]",
			),
			(
				r#"{"do":"pay","energy":3,"effect":{"do":"times","count":"paid","effect":{"do":"add","power":["any"]}}}"#,
				"pay {3} to add [Rainbow][Rainbow][Rainbow]",
			),
		]);
	}

	fn said_about(effect: &str, about: &About) -> String {
		effect_text_about(&serde_json::from_str(effect).expect("an effect"), about)
	}

	/// What "it", "here" and the trash are, said when they are known.
	#[test]
	fn what_is_known_is_named() {
		let it = About {
			it: Some("Bram".into()),
			..About::default()
		};
		for (effect, words) in [
			(r#"{"do":"ready","target":"it"}"#, "ready Bram"),
			(
				r#"{"do":"then","steps":[{"do":"ready","target":"it"},{"do":"give_buff","target":"it"}]}"#,
				"ready Bram, then buff it (+1 Might)",
			),
			(
				r#"{"do":"base_might","amount":{"energy_cost":"it"},"target":"me"}"#,
				"my base Might becomes Bram's Energy cost this turn",
			),
			(
				r#"{"do":"trade","target":"enemy_unit","other":"it"}"#,
				"Bram and another enemy unit at its destination deal damage equal to their Mights \
				 to each other",
			),
			// Its own target is not "it".
			(
				r#"{"do":"ready","target":"friendly_unit"}"#,
				"ready a friendly unit",
			),
		] {
			assert_eq!(said_about(effect, &it), words, "{effect}");
		}
		let there = About {
			here: Some("BF1 Windy Pass".into()),
			..About::default()
		};
		assert_eq!(
			said_about(
				r#"{"do":"move","target":"friendly_unit","to":"here"}"#,
				&there
			),
			"move a friendly unit to BF1 Windy Pass"
		);
		assert_eq!(
			said_about(r#"{"do":"stun","target":"enemy_unit_here"}"#, &there),
			"stun an enemy unit at BF1 Windy Pass"
		);
		let trash = About {
			trash: Some("your trash"),
			..About::default()
		};
		assert_eq!(
			said_about(r#"{"do":"put","target":"me","to":"hand"}"#, &trash),
			"return me from your trash to your hand"
		);
	}

	/// An instruction on a line of its own says what the one before chose.
	#[test]
	fn an_instruction_after_another_says_which_unit() {
		let after = |before: &str, effect: &str| {
			let about = About {
				before: vec![serde_json::from_str(before).expect("an effect")],
				..About::default()
			};
			said_about(effect, &about)
		};
		assert_eq!(
			after(
				r#"{"do":"kill","target":"friendly_unit"}"#,
				r#"{"do":"might_by","amount":{"might_of":"it"},"target":"friendly_unit"}"#
			),
			"give another friendly unit +Might equal to the killed unit's Might this turn"
		);
		assert_eq!(
			after(
				r#"{"do":"ready","target":"friendly_unit"}"#,
				r#"{"do":"trade","target":"it","other":"enemy_unit"}"#
			),
			"the friendly unit and an enemy unit deal damage equal to their Mights to each other"
		);
	}

	/// An effect another player picked: who does each part of it.
	#[test]
	fn a_pick_says_who_does_it() {
		let draw = Effect::Draw { count: 2 };
		let about = About::default();
		assert_eq!(
			picked_text(&draw, &about, "you", "they"),
			"they draw 2 cards"
		);
		assert_eq!(
			picked_text(&draw, &about, "they", "you"),
			"you draw 2 cards"
		);
		check(&[(
			r#"{"do":"picks","by":"enemy","one":[{"do":"deal","amount":6,"target":"enemy_unit"},{"do":"draw","count":2}]}"#,
			"deal 6 to an enemy unit unless its controller has you draw 2 cards",
		)]);
	}

	/// What paying an additional cost gives, in the card's words.
	#[test]
	fn a_paid_cost_says_what_it_gives() {
		for (card, words) in [
			(
				r#""discounts":[{"energy":2,"condition":{"is":"paid_additional"}}]"#,
				Some("I cost {2} less"),
			),
			(
				r#""discounts":[{"energy":1,"per":"cost_energy"},{"power":["order"],"per":"cost_power"}]"#,
				Some(
					"I cost {1} less for each Energy it costs and [Order] less for each Power it costs",
				),
			),
			(
				r#""triggers":[{"when":"played","effect":{"do":"draw","count":1},"condition":{"is":"paid_additional"}}]"#,
				Some("draw a card"),
			),
			(
				r#""auras":[{"to":"me","grant":{"keywords":["enters-ready"]},"conditions":[{"is":"paid_additional"}]}]"#,
				Some("I enter ready"),
			),
			(
				r#""effect":{"do":"if","condition":{"is":"paid_additional"},"effect":{"do":"deal","amount":5,"target":"it"},"otherwise":{"do":"deal","amount":3,"target":"any_unit"}}"#,
				Some("deal 5 to a unit; otherwise deal 3 to it"),
			),
			(
				r#""effect":{"do":"then","steps":[{"do":"if","condition":{"is":"paid_additional"},"effect":{"do":"might","amount":2,"target":"it"}},{"do":"trade","target":"friendly_unit","other":"enemy_unit"}]}"#,
				Some("give the friendly unit +2 Might this turn"),
			),
			(r#""triggers":[]"#, None),
		] {
			let card: CardDef = serde_json::from_str(&format!(
				r#"{{"id":"test:paid","name":"Paid","card_type":"unit","energy_cost":5,{card}}}"#
			))
			.expect("a card");
			assert_eq!(names::paid_gain(&card).as_deref(), words);
		}
	}

	#[test]
	fn a_cost_is_written_in_marks() {
		check(&[
			(
				r#"{"do":"pay","energy":1,"power":["chaos"],"effect":{"do":"draw","count":1}}"#,
				"pay {1}[Chaos] to draw a card",
			),
			(
				r#"{"do":"pay","exhaust":true,"effect":{"do":"draw","count":1}}"#,
				"exhaust me to draw a card",
			),
		]);
	}
}
