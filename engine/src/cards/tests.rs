//! Tests of the card model.

use super::*;
// Every named count is in `Count::NAMED` (a new variant fails to compile here until it is
// listed), and each name reads back as itself.
#[test]
fn every_count_has_a_name() {
	for (name, count) in Count::NAMED {
		match count {
			Count::Objects(_) => unreachable!("not a named count"),
			Count::CardsInTrash
			| Count::ExhaustedUnits
			| Count::Gear
			| Count::MightyUnits
			| Count::CardsPlayed
			| Count::ChoseEnemies
			| Count::ChoseEnemyUnits
			| Count::SpellSpent
			| Count::PetTags
			| Count::Runes
			| Count::Units
			| Count::Battlefields
			| Count::OtherBattlefields
			| Count::Points
			| Count::OtherExhaustedUnits
			| Count::TokenUnits
			| Count::OtherGear
			| Count::CardsInHand
			| Count::OtherUnitsInBase
			| Count::OtherUnitsHere
			| Count::RunesInDeck
			| Count::ExcessDamage
			| Count::OpenBattlefields
			| Count::TimesEmpowered
			| Count::NamedInTrash
			| Count::HighestMight
			| Count::MightyUnitsHere
			| Count::Conquered
			| Count::HoldPoints
			| Count::PowerSpent
			| Count::XpGained
			| Count::MyEquipment
			| Count::SameNameHere
			| Count::Paid
			| Count::Revealed
			| Count::BurnedMight
			| Count::CostEnergy
			| Count::CostPower
			| Count::CostCount
			| Count::ReturnedMight
			| Count::Killed
			| Count::SpellHits => {}
		}
		let text = serde_norway::to_string(&count).unwrap();
		assert_eq!(text.trim(), name);
		assert_eq!(serde_norway::from_str::<Count>(&text).unwrap(), count);
	}
	// One name for each unit variant of the match above.
	assert_eq!(Count::NAMED.len(), 42);
}

// "{ objects: … }" counts are written and read back in a pack, in a condition and in an
// amount (both inside internally tagged enums).
#[test]
fn objects_counts_survive_a_pack() {
	let query = Query::from(TargetKind::FRIENDLY_UNIT);
	let condition = Condition::at_least(Count::Objects(query.clone()), 1);
	let text = serde_norway::to_string(&condition).unwrap();
	assert_eq!(
		serde_norway::from_str::<Condition>(&text).unwrap(),
		condition,
		"{text}"
	);
	let effect = Effect::Times {
		count: Amount::Count(Count::Objects(query)),
		effect: Box::new(Effect::Draw { count: 1 }),
	};
	let text = serde_norway::to_string(&effect).unwrap();
	assert_eq!(
		serde_norway::from_str::<Effect>(&text).unwrap(),
		effect,
		"{text}"
	);
	// Named counts stay plain names.
	let named = Condition::at_least(Count::MightyUnitsHere, 1);
	let text = serde_norway::to_string(&named).unwrap();
	assert!(text.contains("count: mighty_units_here"), "{text}");
	assert_eq!(serde_norway::from_str::<Condition>(&text).unwrap(), named);
}

#[test]
fn deathknell_is_dies() {
	use serde::de::IntoDeserializer;
	let parse = |text: &str| {
		let input: serde::de::value::StrDeserializer<serde::de::value::Error> =
			text.into_deserializer();
		When::deserialize(input).unwrap()
	};
	assert_eq!(parse("deathknell"), When::DIES);
	assert_eq!(parse("showdown_start"), When::SHOWDOWN_START);
}

/// What an effect chooses, through every wrapper: one table, so a new wrapper or a change
/// in one metadata function shows up here.
/// Keywords: one list. Names read back through serde, printed names are the names in
/// title case, and every keyword string on a test card is a known keyword.
#[test]
fn keywords_are_one_list() {
	for keyword in Keyword::ALL {
		let written = serde_norway::to_string(&keyword).expect("written");
		assert_eq!(written.trim(), keyword.name());
		assert_eq!(Keyword::parse(keyword.name()), Some(keyword));
		if let Some(printed) = keyword.printed() {
			assert_eq!(printed.to_ascii_lowercase(), keyword.name());
		}
	}
	assert_eq!(Keyword::parse("assault:2"), Some(Keyword::Assault));
	assert_eq!(
		Keyword::parse("champion-tag:test"),
		Some(Keyword::ChampionTag)
	);
	assert_eq!(Keyword::parse("tank-ish"), None);
	let pool = CardPool::test_pool();
	for card in pool.iter() {
		let grants = [&card.empowered, &card.equipment];
		let keywords = card
			.keywords
			.iter()
			.chain(
				grants
					.into_iter()
					.flatten()
					.flat_map(|grant| &grant.keywords),
			)
			.chain(card.auras.iter().flat_map(|aura| &aura.grant.keywords));
		for keyword in keywords {
			assert!(
				Keyword::parse(keyword).is_some(),
				"{}: unknown keyword `{keyword}`",
				card.id.0
			);
		}
	}
}

/// Conditions combine and count as written in a pack.
#[test]
fn conditions_combine() {
	let expected = Condition::Any {
		any: vec![
			!Check::Alone { who: Subject::Me },
			Condition::All {
				all: vec![
					Condition::at_most(Count::Runes, 4),
					Condition::exactly(Count::OtherUnitsHere, 1),
				],
			},
		],
	};
	let written = "any:\n- not:\n    is: alone\n    who: me\n- all:\n  - is: count\n    count: runes\n    max: 4\n  - is: count\n    count: other_units_here\n    min: 1\n    max: 1\n";
	assert_eq!(
		serde_norway::to_string(&expected).expect("written"),
		written
	);
	let again: Condition = serde_norway::from_str(written).expect("read again");
	assert_eq!(again, expected);
	assert_eq!(expected.subject(), None);
	assert_eq!(
		(!Check::Alone { who: Subject::Me }).subject(),
		Some(Subject::Me)
	);
}

/// Each target kind has its own meaning, every kind is listed in `ALL` once, and its
/// written name reads back.
#[test]
fn target_kinds_have_distinct_selectors() {
	let mut seen = std::collections::HashSet::new();
	for kind in TargetKind::ALL {
		assert!(
			seen.insert(kind.selector()),
			"{kind:?} means the same as another kind"
		);
		let name = serde_norway::to_string(&kind).expect("written");
		let back: TargetKind = serde_norway::from_str(&name).expect("read");
		assert_eq!(back, kind);
	}
	// A kind without a name is written by its parts and reads back.
	let parts: TargetKind =
		serde_norway::from_str("{ what: gear, whose: enemy, at: here }").expect("parts");
	assert_eq!(
		parts,
		TargetKind::new(Chooses::Gear, Side::Enemy, TargetPlace::Here, false)
	);
	let written = serde_norway::to_string(&parts).expect("written");
	assert_eq!(
		serde_norway::from_str::<TargetKind>(&written).unwrap(),
		parts
	);
	// A name's parts read as the name.
	let named: TargetKind =
		serde_norway::from_str("{ what: unit, whose: enemy, at: battlefield }").expect("parts");
	assert_eq!(named, TargetKind::ENEMY_UNIT_AT_BATTLEFIELD);
	assert_eq!(
		serde_norway::to_string(&named).unwrap().trim(),
		"enemy_unit_at_battlefield"
	);
	assert!(serde_norway::from_str::<TargetKind>("enemy_thing").is_err());
}

#[test]
fn effect_targets_through_wrappers() {
	let kill = || Effect::Kill {
		target: TargetKind::ENEMY_UNIT,
	};
	let draw = || Effect::Draw { count: 1 };
	let small = TargetFilter {
		max_might: Some(3),
		..TargetFilter::default()
	};
	let boxed = |effect: Effect| Box::new(effect);
	// (effect, first target, its filter, optional, number of targets)
	type Row = (
		Effect,
		Option<TargetKind>,
		Option<TargetFilter>,
		bool,
		usize,
	);
	let table: Vec<Row> = vec![
		(kill(), Some(TargetKind::ENEMY_UNIT), None, false, 1),
		(draw(), None, None, false, 0),
		(
			Effect::Kill {
				target: TargetKind::ME,
			},
			None,
			None,
			false,
			0,
		),
		(
			Effect::Where {
				filter: small,
				effect: boxed(kill()),
			},
			Some(TargetKind::ENEMY_UNIT),
			Some(small),
			false,
			1,
		),
		(
			Effect::May {
				effect: boxed(kill()),
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			true,
			1,
		),
		(
			Effect::Then {
				steps: vec![draw(), kill()],
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			false,
			1,
		),
		(
			Effect::Then {
				steps: vec![
					kill(),
					Effect::May {
						effect: boxed(Effect::Stun {
							target: TargetKind::FRIENDLY_UNIT,
						}),
					},
				],
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			true,
			2,
		),
		// "If …, draw 1. Otherwise, kill a unit with 3 Might or less.": the target and its
		// filter come from `otherwise` alike.
		(
			Effect::If {
				condition: Check::PlayedFromHand.into(),
				effect: boxed(draw()),
				otherwise: Some(boxed(Effect::Where {
					filter: small,
					effect: boxed(kill()),
				})),
			},
			Some(TargetKind::ENEMY_UNIT),
			Some(small),
			false,
			1,
		),
		(
			Effect::Pay {
				xp: 0,
				energy: 1,
				power: Vec::new(),
				exhaust: false,
				effect: boxed(kill()),
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			false,
			1,
		),
		(
			Effect::IfYouDo {
				action: boxed(kill()),
				effect: boxed(draw()),
				cost: false,
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			false,
			1,
		),
		// Groups, repeats and "its controller" choose nothing themselves.
		(
			Effect::Each {
				group: Query::units(Side::Enemy, TargetPlace::Board, false),
				effect: boxed(Effect::Kill {
					target: TargetKind::ANY_UNIT,
				}),
				weaker_than: None,
			},
			None,
			None,
			false,
			0,
		),
		(
			Effect::Times {
				count: Amount::Count(Count::OtherBattlefields),
				effect: boxed(draw()),
			},
			None,
			None,
			false,
			0,
		),
		(
			Effect::ItsController {
				effect: boxed(draw()),
				owner: false,
			},
			None,
			None,
			false,
			0,
		),
		(
			Effect::Trade {
				target: TargetKind::FRIENDLY_UNIT,
				other: TargetKind::ENEMY_UNIT,
			},
			Some(TargetKind::FRIENDLY_UNIT),
			None,
			false,
			2,
		),
		(
			Effect::Deal {
				amount: Amount::MightOf {
					might_of: TargetKind::ME,
				},
				target: TargetKind::ENEMY_UNIT,
			},
			Some(TargetKind::ENEMY_UNIT),
			None,
			false,
			1,
		),
	];
	for (effect, target, filter, optional, count) in table {
		assert_eq!(effect.target(), target, "target of {effect:?}");
		assert_eq!(effect.filter(), filter, "filter of {effect:?}");
		assert_eq!(effect.optional_target(), optional, "optional of {effect:?}");
		assert_eq!(effect.slots().len(), count, "slots of {effect:?}");
		// Every effect survives a round trip through the pack format.
		let yaml = serde_norway::to_string(&effect).expect("serialize");
		let back: Effect = serde_norway::from_str(&yaml).expect("deserialize");
		assert_eq!(back, effect, "round trip of {yaml}");
	}
}
