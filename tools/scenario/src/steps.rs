//! Applying a script's steps: a player's choices (`play`, `move`, `activate`, …), `until`, and
//! the engine's own steps (`switch`, `table`, `undo`, `propose`, `approve`, `reject`).

use arbiter_x_kernel::{
	Enforcement, EngineError, ObjectId, Pending, PlayerId, ProposalKind, TableOp,
};
use arbiter_x_kernel_rift::state::Prompt;
use arbiter_x_kernel_rift::{
	Choice, Decision, Game, Location, PlayAnswer, PlayDraft, PlayStep, Zone,
};
use serde::Deserialize;
use serde_json::Value;

/// `play:` fields; a plain string is the card.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayFields {
	card: String,
	to: Option<String>,
	/// A later move's destination ("then move an enemy unit"): `to2: "battlefield:0"`.
	to2: Option<String>,
	target: Option<String>,
	/// A spell that chooses two: `target2: "test:unit-1@P2"`.
	target2: Option<String>,
	/// Every target in order, for three or more (`targets: [a, b, c]`; replaces `target` and
	/// `target2`).
	#[serde(default)]
	targets: Vec<String>,
	repeat_target: Option<String>,
	/// The repeats' targets in order, for two or more (`repeat_targets: [a, b]`): the first
	/// repeat's, then the next one's.
	#[serde(default)]
	repeat_targets: Vec<String>,
	/// The places the repeats' moves send their targets to, in order (`repeat_to: ["base:P2"]`).
	#[serde(default)]
	repeat_to: Vec<String>,
	#[serde(default)]
	accelerate: bool,
	/// Pay every Repeat cost.
	#[serde(default)]
	repeat: bool,
	/// Pay or not each Repeat cost, in order (`repeats: [true, false, true]`; replaces
	/// `repeat`).
	#[serde(default)]
	repeats: Vec<bool>,
	/// The modes of the paid repeats, in order (`repeat_modes: [1, 3]`).
	#[serde(default)]
	repeat_modes: Vec<u8>,
	#[serde(default)]
	additional: bool,
	/// The Power its "pay any amount of Power" cost takes (`amount: 2`).
	#[serde(default)]
	amount: u8,
	/// Play it for its alternative cost ("you may play me for [Mind]").
	#[serde(default)]
	alternative: bool,
	/// The player it chooses ("Choose an opponent"): `player: P2`.
	player: Option<String>,
	/// The mode of "Choose one —", from 0: `mode: 1`; `modes: [0, 2]` for "Choose two —".
	mode: Option<u8>,
	#[serde(default)]
	modes: Vec<u8>,
	/// The units the legend's exhaust cost takes (paid when given): `exhaust: [test:unit-1@P1, …]`.
	#[serde(default)]
	exhaust: Vec<String>,
	/// The card it shows off ([Show Off]): `show_off: test:unit-3@P1` (hand or board).
	show_off: Option<String>,
	/// The tag it names ("As you play this, name a tag"): `tag: Poro`.
	tag: Option<String>,
	/// The object its additional cost acts on ("kill a friendly unit"): `cost: test:unit-1@P1`
	/// (none: not paid).
	cost: Option<String>,
	/// "any number of friendly units": every object its additional cost acts on, in order.
	#[serde(default)]
	costs: Vec<String>,
}

/// `hide:` fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HideStep {
	card: String,
	battlefield: u8,
}

/// `activate:` fields; a plain string is the card.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivateStep {
	card: String,
	target: Option<String>,
	/// Every target in order, for two or more (`targets: [a, b]`; replaces `target`). One left
	/// out at the end is answered `no_target`.
	#[serde(default)]
	targets: Vec<String>,
	/// The player it chooses ("Choose an opponent"): `player: P2`.
	player: Option<String>,
	#[serde(default)]
	ability: u8,
}

/// `move:` fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveStep {
	to: String,
	#[serde(default)]
	units: Vec<String>,
}

/// Reads a step body into its fields: unknown fields and wrong types are errors. A plain string
/// goes through `shorthand` (`play: test:unit-3`).
fn step_body<T: serde::de::DeserializeOwned>(
	key: &str,
	body: &serde_norway::Value,
	shorthand: Option<fn(String) -> T>,
) -> Result<T, StepError> {
	if let (Some(text), Some(shorthand)) = (body.as_str(), shorthand) {
		return Ok(shorthand(text.to_string()));
	}
	serde_norway::from_value(body.clone())
		.map_err(|error| StepError::Bad(format!("{key}: {error}")))
}

/// A player step. One step can expand to several choices (a move = start, select..., confirm).
///
/// - `end_turn`, `keep`, `pass`, `confirm_move`, `cancel_move`, `cancel_play`
/// - `{ start_play: test:rain }` (only starts it: its steps come one by one)
/// - `{ mulligan: [0, 2] }` (hand positions)
/// - `{ play: "test:unit-3" }` / `{ play: { card: test:unit-3, to: "battlefield:0" } }`
///   / `{ play: { card: test:strike, target: "test:unit-3@P2" } }`
/// - `{ move: { units: [test:unit-3, test:unit-1], to: "battlefield:0" } }` or `to: base`
/// - `{ assign: "test:unit-1@P2" }` (combat damage), `{ fight: 1 }` (pick a staged fight)
///
/// A unit reference is `card[@controller][#n]` (n = 0-based among matches, board order).
pub(crate) fn apply_step(
	game: &mut Game,
	player: PlayerId,
	value: &serde_norway::Value,
) -> Result<(), StepError> {
	let bad = |message: String| StepError::Bad(message);
	if let Some(name) = value.as_str() {
		if name == "concede" {
			game.concede(player)?;
			return Ok(());
		}
		let choice = match name {
			"end_turn" => Choice::EndTurn,
			"keep" => Choice::Mulligan {
				set_aside: Vec::new(),
			},
			"pass" => Choice::Pass,
			"confirm_move" => Choice::ConfirmMove,
			"cancel_move" => Choice::CancelMove,
			"cancel_play" => Choice::CancelPlay,
			"no_target" => Choice::NoTarget,
			"take_none" => Choice::TakeNone,
			"use" => Choice::Use,
			"decline" => Choice::Decline,
			"recycle" => Choice::Recycle,
			"keep_on_top" => Choice::KeepOnTop,
			other => return Err(bad(format!("unknown choice `{other}`"))),
		};
		game.apply(player, choice)?;
		return Ok(());
	}
	let map = value
		.as_mapping()
		.ok_or_else(|| bad(format!("unsupported choice {value:?}")))?;
	if map.len() != 1 {
		return Err(bad("a choice must have exactly one key".into()));
	}
	let (key, body) = map.iter().next().expect("one key");
	let key = key.as_str().unwrap_or_default();
	let unit = |text: &Option<String>| -> Result<Option<ObjectId>, StepError> {
		text.as_deref()
			.map(|text| find_unit(game, text, |_| true))
			.transpose()
	};
	match key {
		"mulligan" => {
			let positions: Vec<usize> =
				serde_norway::from_value(body.clone()).map_err(|error| bad(error.to_string()))?;
			let hand = &game.state().player(player).hand;
			let set_aside = positions
				.iter()
				.map(|position| {
					hand.get(*position)
						.copied()
						.ok_or(bad(format!("no card at hand position {position}")))
				})
				.collect::<Result<_, _>>()?;
			game.apply(player, Choice::Mulligan { set_aside })?;
		}
		"play" => play_step(game, player, key, body)?,
		"start_play" => {
			// Only starts the play: its steps are then answered (or `cancel_play`) one by one.
			let card: String =
				serde_norway::from_value(body.clone()).map_err(|error| bad(error.to_string()))?;
			let object = card_to_play(game, player, &card)?;
			game.apply(player, Choice::Play { card: object })?;
		}
		"hide" => {
			// `hide: { card: test:prowler, battlefield: 0 }`
			let HideStep { card, battlefield } = step_body(key, body, None)?;
			let state = game.state();
			let object = state
				.player(player)
				.hand
				.iter()
				.chain(&state.player(player).champion_zone)
				.copied()
				.find(|id| state.object(*id).card.is(&card))
				.ok_or_else(|| bad(format!("{player} has no `{card}` in hand or champion zone")))?;
			game.apply(
				player,
				Choice::Hide {
					card: object,
					battlefield,
				},
			)?;
		}
		// Power payment: the domains of the runes to recycle, `pay: [fury, calm]`; with
		// "{1} or [Rainbow] less" taken off the Power, `pay_less_power: []`.
		"pay" | "pay_less_power" => {
			let recycle: Vec<arbiter_x_kernel_rift::Domain> =
				serde_norway::from_value(body.clone()).map_err(|error| bad(error.to_string()))?;
			game.apply(
				player,
				Choice::PayPower {
					recycle,
					less_power: key == "pay_less_power",
				}
				.normalized(),
			)?;
		}
		"activate" => {
			let step: ActivateStep = step_body(
				key,
				body,
				Some(|card| ActivateStep {
					card,
					..ActivateStep::default()
				}),
			)?;
			// "test:tools#1": the second one on the board.
			let (card, nth) = match step.card.rsplit_once('#') {
				Some((card, n)) => (
					card.to_string(),
					n.parse::<usize>()
						.map_err(|_| bad(format!("bad index in `{}`", step.card)))?,
				),
				None => (step.card.clone(), 0),
			};
			let state = game.state();
			// Its own first, then another player's ("Each player may use this ability": a
			// battlefield anyone may use).
			let source = state
				.objects
				.iter()
				.filter(|object| object.zone.is_board() && object.card.is(&card))
				.filter(|object| object.controller == player)
				.chain(
					state
						.objects
						.iter()
						.filter(|object| object.zone.is_board() && object.card.is(&card))
						.filter(|object| object.controller != player),
				)
				.nth(nth)
				.map(|object| object.id)
				.ok_or_else(|| bad(format!("no `{card}` on the board")))?;
			let targets: Vec<Option<ObjectId>> = if step.targets.is_empty() {
				vec![unit(&step.target)?]
			} else {
				step.targets
					.iter()
					.map(|text| find_unit(game, text, |_| true).map(Some))
					.collect::<Result<_, _>>()?
			};
			let chosen = step
				.player
				.as_deref()
				.map(|text| {
					PlayerId::parse(text).ok_or_else(|| bad(format!("bad player `{text}`")))
				})
				.transpose()?;
			game.apply(
				player,
				Choice::Activate {
					source,
					index: step.ability,
					target: targets.first().copied().flatten(),
				},
			)?;
			// Its player and later targets are asked one at a time (rules: ability.activated);
			// what the step doesn't give is left to the next steps (`player`, `target`,
			// `no_target`).
			while let Some(Prompt::Activate(activation)) = &game.state().prompt {
				let answer = match game.pending() {
					Pending::Awaiting {
						decision: Decision::ChoosePlayer { .. },
						..
					} => chosen.map(|player| Choice::Player { player }),
					_ => targets
						.get(activation.targets.len())
						.copied()
						.flatten()
						.map(|unit| Choice::Target { unit }),
				};
				let Some(answer) = answer else {
					break;
				};
				game.apply(player, answer)?;
			}
		}
		"move" => {
			let MoveStep { to, units } = step_body(key, body, None)?;
			let to = parse_location(game, player, &to)?;
			game.apply(player, Choice::StartMove { to })?;
			for unit in &units {
				let reference = if unit.contains('@') {
					unit.clone()
				} else {
					format!("{unit}@{player}")
				};
				let legal = game.legal_choices(player);
				// Prefer a unit that may legally move; otherwise let the engine reject the first match.
				let id = find_unit(game, &reference, |id| {
					legal.contains(&Choice::SelectMover { unit: id })
				})
				.or_else(|_| find_unit(game, &reference, |_| true))?;
				game.apply(player, Choice::SelectMover { unit: id })?;
			}
			game.apply(player, Choice::ConfirmMove)?;
		}
		"assign" => {
			let reference = body
				.as_str()
				.ok_or_else(|| bad("assign needs a unit reference".into()))?;
			let unit = find_unit(game, reference, |_| true)?;
			game.apply(player, Choice::AssignTo { unit })?;
		}
		"fight" => {
			let battlefield = body
				.as_u64()
				.ok_or_else(|| bad("fight needs a battlefield index".into()))?
				as u8;
			game.apply(player, Choice::ChooseFight { battlefield })?;
		}
		"order" => {
			// `{ order: test:sage }`: put the pending trigger of that card on the chain next;
			// `{ order: { card: test:sage, nth: 1 } }`: its second one waiting.
			let card = body
				.as_str()
				.or_else(|| body.get("card").and_then(serde_norway::Value::as_str))
				.ok_or_else(|| bad("order needs a card id".into()))?;
			let nth = body
				.get("nth")
				.and_then(serde_norway::Value::as_u64)
				.unwrap_or(0) as u8;
			let state = game.state();
			let source = state
				.pending_triggers
				.iter()
				.map(|trigger| trigger.source)
				.find(|source| state.object(*source).card.is(card))
				.ok_or_else(|| bad(format!("no pending trigger from `{card}`")))?;
			game.apply(player, Choice::PutTrigger { source, nth })?;
		}
		"first" => {
			// `{ first: test:ward }`: the replacement of that card applies first
			// (`order_replacements`).
			let card = body
				.as_str()
				.ok_or_else(|| bad("first needs a card id".into()))?;
			let source = match game.pending() {
				Pending::Awaiting {
					decision: Decision::OrderReplacements { sources, .. },
					..
				} => sources
					.iter()
					.copied()
					.find(|source| game.state().object(*source).card.is(card)),
				_ => None,
			}
			.ok_or_else(|| bad(format!("no replacement from `{card}` to order")))?;
			game.apply(player, Choice::Replacement { source })?;
		}
		"target" => {
			let reference = body
				.as_str()
				.ok_or_else(|| bad("target needs a unit reference".into()))?;
			let unit = find_unit(game, reference, |_| true)?;
			game.apply(player, Choice::Target { unit })?;
		}
		"destination" => {
			// `{ destination: "base:P2" }`: where an ability moves its unit.
			let text = body
				.as_str()
				.ok_or_else(|| bad("destination needs a location".into()))?;
			let to = parse_location(game, player, text)?;
			game.apply(player, Choice::Destination { to })?;
		}
		"take" => {
			// `{ take: test:unit-3 }`: that card among those a dig looked at.
			let card = body
				.as_str()
				.ok_or_else(|| bad("take needs a card".into()))?;
			let Some(Prompt::Dig(digging)) = &game.state().prompt else {
				return Err(bad("no dig is waiting for a card".into()));
			};
			let object = digging
				.cards
				.iter()
				.copied()
				.find(|object| game.state().object(*object).card.is(card))
				.ok_or_else(|| bad(format!("`{card}` is not among the cards looked at")))?;
			game.apply(player, Choice::Take { card: object })?;
		}
		"player" => {
			// `{ player: P2 }`: the player a triggered ability chooses ("choose an opponent").
			let text = body
				.as_str()
				.ok_or_else(|| bad("player needs a name".into()))?;
			let chosen =
				PlayerId::parse(text).ok_or_else(|| bad(format!("bad player `{text}`")))?;
			game.apply(player, Choice::Player { player: chosen })?;
		}
		"mode" => {
			// `{ mode: 1 }`: the mode of an ability with modes, from 0.
			let index = body
				.as_u64()
				.and_then(|index| u8::try_from(index).ok())
				.ok_or_else(|| bad("mode needs a number".into()))?;
			game.apply(player, Choice::Mode { index })?;
		}
		"discard" => {
			// `{ discard: test:unit-3 }`: that card from the player's hand.
			let card = body
				.as_str()
				.ok_or_else(|| bad("discard needs a card id".into()))?;
			let state = game.state();
			let object = state
				.player(player)
				.hand
				.iter()
				.copied()
				.find(|id| state.object(*id).card.is(card))
				.ok_or_else(|| bad(format!("no `{card}` in {player}'s hand")))?;
			game.apply(player, Choice::Discard { card: object })?;
		}
		other => return Err(bad(format!("unknown choice `{other}`"))),
	}
	Ok(())
}

/// `{ play: … }`: a whole play, its steps answered as the engine asks them.
fn play_step(
	game: &mut Game,
	player: PlayerId,
	key: &str,
	body: &serde_norway::Value,
) -> Result<(), StepError> {
	let bad = |message: String| StepError::Bad(message);
	let unit = |text: &Option<String>| -> Result<Option<ObjectId>, StepError> {
		text.as_deref()
			.map(|text| find_unit(game, text, |_| true))
			.transpose()
	};
	let step: PlayFields = step_body(
		key,
		body,
		Some(|card| PlayFields {
			card,
			..PlayFields::default()
		}),
	)?;
	let card = step.card.clone();
	let object = card_to_play(game, player, &card)?;
	let state = game.state();
	let is_spell = game
		.rules()
		.pool()
		.get(&state.object(object).card)
		.is_some_and(|def| def.card_type == arbiter_x_kernel_rift::CardType::Spell);
	let to = match &step.to {
		Some(text) => Some(parse_location(game, player, text)?),
		None if is_spell => None,
		None => Some(Location::Base(player)),
	};
	let to2 = step
		.to2
		.as_deref()
		.map(|text| parse_location(game, player, text))
		.transpose()?;
	let repeat_to = step
		.repeat_to
		.iter()
		.map(|text| parse_location(game, player, text))
		.collect::<Result<Vec<_>, _>>()?;
	let targets: Vec<Option<ObjectId>> = if step.targets.is_empty() {
		vec![unit(&step.target)?, unit(&step.target2)?]
	} else {
		step.targets
			.iter()
			.map(|text| find_unit(game, text, |_| true).map(Some))
			.collect::<Result<_, _>>()?
	};
	let repeat_targets: Vec<Option<ObjectId>> = if step.repeat_targets.is_empty() {
		vec![unit(&step.repeat_target)?]
	} else {
		step.repeat_targets
			.iter()
			.map(|text| find_unit(game, text, |_| true).map(Some))
			.collect::<Result<_, _>>()?
	};
	let shown = unit(&step.show_off)?;
	let cost_object = unit(&step.cost)?;
	let cost_objects: Vec<ObjectId> = step
		.costs
		.iter()
		.map(|text| find_unit(game, text, |_| true))
		.collect::<Result<_, _>>()?;
	let chosen = step
		.player
		.as_deref()
		.map(|text| PlayerId::parse(text).ok_or_else(|| bad(format!("bad player `{text}`"))))
		.transpose()?;
	// The engine asks one step at a time (a step with one possible answer is not asked);
	// each is answered from the step's fields.
	let modes: Vec<u8> = if step.modes.is_empty() {
		step.mode.into_iter().collect()
	} else {
		step.modes.clone()
	};
	let exhausted: Vec<ObjectId> = step
		.exhaust
		.iter()
		.map(|text| find_unit(game, text, |_| true))
		.collect::<Result<_, _>>()?;
	let wanted = |next: PlayStep, draft: &PlayDraft| -> Result<PlayAnswer, StepError> {
		Ok(match next {
			PlayStep::Destination if !draft.repeats.is_empty() => {
				let given: usize = draft.repeats.iter().map(|repeat| repeat.to.len()).sum();
				PlayAnswer::To(
					*repeat_to
						.get(given)
						.ok_or_else(|| bad(format!("`{card}` needs `repeat_to`")))?,
				)
			}
			PlayStep::Destination if draft.to.is_some() => {
				PlayAnswer::To(to2.ok_or_else(|| bad(format!("`{card}` needs `to2`")))?)
			}
			PlayStep::Location | PlayStep::Destination => {
				PlayAnswer::To(to.ok_or_else(|| bad(format!("`{card}` needs `to`")))?)
			}
			PlayStep::Target { slot } => {
				PlayAnswer::Target(targets.get(slot as usize).copied().flatten())
			}
			PlayStep::RepeatTarget => {
				let index = draft
					.repeats
					.iter()
					.map(|repeat| repeat.targets.len())
					.sum::<usize>();
				PlayAnswer::Target(repeat_targets.get(index).copied().flatten())
			}
			PlayStep::Accelerate => PlayAnswer::Pay(step.accelerate),
			PlayStep::Repeat => PlayAnswer::Pay(if step.repeats.is_empty() {
				step.repeat
			} else {
				step.repeats
					.get(draft.repeat.len())
					.copied()
					.unwrap_or(false)
			}),
			PlayStep::Additional => PlayAnswer::Pay(step.additional),
			PlayStep::Alternative => PlayAnswer::Pay(step.alternative),
			PlayStep::Amount => PlayAnswer::Mode(step.amount),
			PlayStep::ShowOff => PlayAnswer::Target(shown),
			// One object after another, then no more.
			PlayStep::CostAction if !cost_objects.is_empty() => {
				PlayAnswer::Target(cost_objects.get(draft.cost_objects().count()).copied())
			}
			PlayStep::CostAction if draft.cost_object.is_some() => PlayAnswer::Target(None),
			PlayStep::CostAction => PlayAnswer::Target(cost_object),
			PlayStep::Player => {
				PlayAnswer::Player(chosen.ok_or_else(|| bad(format!("`{card}` needs `player`")))?)
			}
			// A paid repeat's mode: `repeat_modes`, in order.
			PlayStep::Mode if !draft.repeats.is_empty() => PlayAnswer::Mode(
				*step
					.repeat_modes
					.get(
						draft
							.repeats
							.iter()
							.map(|repeat| repeat.modes.len())
							.sum::<usize>(),
					)
					.ok_or_else(|| bad(format!("`{card}` needs `repeat_modes`")))?,
			),
			PlayStep::Mode => PlayAnswer::Mode(
				*modes
					.get(draft.modes.len())
					.ok_or_else(|| bad(format!("`{card}` needs `mode` or `modes`")))?,
			),
			PlayStep::Exhaust => PlayAnswer::Pay(!exhausted.is_empty()),
			PlayStep::NameTag => PlayAnswer::Tag(
				step.tag
					.clone()
					.ok_or_else(|| bad(format!("`{card}` needs `tag`")))?,
			),
			PlayStep::ExhaustUnit => {
				PlayAnswer::Target(exhausted.get(draft.exhausted.len()).copied())
			}
		})
	};
	// The whole play is checked first, the steps not asked included: an illegal one
	// changes nothing.
	if game
		.legal_choices(player)
		.contains(&Choice::Play { card: object })
	{
		let pool = game.rules().pool();
		let mut draft = PlayDraft::new(player, object);
		while let Some((next, answers)) = draft.answers(pool, game.state()) {
			// A player with only one choice need not be named (it is not asked).
			let answer = match answers.as_slice() {
				[only] if next == PlayStep::Player && chosen.is_none() => only.clone(),
				_ => wanted(next, &draft)?,
			};
			if !answers.contains(&answer) {
				return Err(StepError::Engine(EngineError::Illegal {
					rule: arbiter_x_kernel_rift::rules::PLAY_STEPS,
					reason: format!("{answer:?} is not a legal answer to {next:?} of `{card}`"),
				}));
			}
			draft = draft.answered(pool, game.state(), answer);
		}
	}
	game.apply(player, Choice::Play { card: object })?;
	while let Pending::Awaiting {
		player: asked,
		decision: Decision::Play { step: next, .. },
	} = game.pending().clone()
	{
		if asked != player {
			break;
		}
		let draft = match &game.state().prompt {
			Some(arbiter_x_kernel_rift::state::Prompt::Play(draft)) => (**draft).clone(),
			_ => PlayDraft::new(player, object),
		};
		game.apply(player, wanted(next, &draft)?.choice())?;
	}
	Ok(())
}

/// `base` (own base), `base:P2`, `battlefield:0`.
/// The object of `card` that `player` may play: from hand, the Champion Zone, facedown, then
/// the trash, then banishment.
fn card_to_play(game: &Game, player: PlayerId, card: &str) -> Result<ObjectId, StepError> {
	let state = game.state();
	state
		.player(player)
		.hand
		.iter()
		.chain(&state.player(player).champion_zone)
		// Facedown before the trash: a hidden copy is played rather than a Flow one.
		.chain(
			state
				.battlefields
				.iter()
				.flat_map(|battlefield| &battlefield.facedown)
				.filter(|id| state.object(**id).owner == player),
		)
		.chain(&state.player(player).trash)
		.chain(&state.player(player).banishment)
		.copied()
		.find(|id| state.object(*id).card.is(card))
		.ok_or_else(|| {
			StepError::Bad(format!(
				"{player} has no `{card}` in hand, champion zone, facedown, trash or banishment"
			))
		})
}

fn parse_location(game: &Game, player: PlayerId, text: &str) -> Result<Location, StepError> {
	if text == "base" {
		return Ok(Location::Base(player));
	}
	Zone::parse(text, game.state().battlefields.len())
		.and_then(Zone::location)
		.ok_or_else(|| StepError::Bad(format!("unknown location `{text}`")))
}

/// Resolves `card[@controller][#n]` among units on the board (then the chain, trashes,
/// facedown cards and hands).
fn find_unit(
	game: &Game,
	reference: &str,
	keep: impl Fn(ObjectId) -> bool,
) -> Result<ObjectId, StepError> {
	let (rest, nth) = match reference.rsplit_once('#') {
		Some((rest, n)) => (
			rest,
			n.parse::<usize>()
				.map_err(|_| StepError::Bad(format!("bad index in `{reference}`")))?,
		),
		None => (reference, 0),
	};
	let (card, controller) = match rest.split_once('@') {
		Some((card, who)) => (
			card,
			Some(
				PlayerId::parse(who)
					.ok_or_else(|| StepError::Bad(format!("bad player in `{reference}`")))?,
			),
		),
		None => (rest, None),
	};
	let state = game.state();
	let mut zones: Vec<Zone> = state
		.players
		.iter()
		.map(|player| Zone::Base(player.id))
		.collect();
	zones.extend((0..state.battlefields.len()).map(|index| Zone::Battlefield(index as u8)));
	// The board, then the spells on the chain ("Counter a spell"), then the trashes ("a unit
	// from your trash").
	let spells = state
		.chain
		.iter()
		.filter(|item| item.ability.is_none())
		.map(|item| item.card);
	let trashes = state.players.iter().flat_map(|player| player.trash.clone());
	// Facedown cards ("a [Hidden] card").
	let facedown = state
		.battlefields
		.iter()
		.flat_map(|battlefield| battlefield.facedown.clone());
	// Last, the hands ("show off" a card from hand).
	let hands = state.players.iter().flat_map(|player| player.hand.clone());
	// And the legends ("exhaust your legend" as a cost).
	let legends = state
		.players
		.iter()
		.flat_map(|player| player.legend_zone.clone());
	// And the banished cards ("Play a unit banished with this").
	let banished = state
		.players
		.iter()
		.flat_map(|player| player.banishment.clone());
	zones
		.into_iter()
		.flat_map(|zone| state.zone_list(zone).cloned().unwrap_or_default())
		.chain(spells)
		.chain(trashes)
		.chain(facedown)
		.chain(hands)
		.chain(legends)
		.chain(banished)
		.filter(|id| {
			let object = state.object(*id);
			object.card.is(card)
				&& controller.is_none_or(|who| object.controller == who)
				&& keep(*id)
		})
		.nth(nth)
		.ok_or_else(|| StepError::Bad(format!("no unit `{reference}` on the board")))
}

/// Autopilot until a condition: everyone keeps their mulligan and ends their turn.
pub(crate) fn run_until(game: &mut Game, condition: &serde_norway::Value) -> Result<(), String> {
	let target = yaml_to_json(condition);
	for _ in 0..10_000 {
		let pending = serde_json::to_value(game.pending()).unwrap_or(Value::Null);
		let reached = match &target {
			Value::String(name) if name == "game_over" => {
				matches!(game.pending(), Pending::GameOver { .. })
			}
			Value::Object(fields) => match fields.get("decision") {
				Some(Value::Object(wanted)) => {
					matches!(game.pending(), Pending::Awaiting { .. })
						&& wanted
							.iter()
							.all(|(field, value)| pending.get(field) == Some(value))
				}
				_ => match fields.get("turn") {
					Some(Value::Number(turn)) => {
						Some(game.state().turn.number as u64) >= turn.as_u64()
					}
					_ => return Err(format!("unsupported until condition {target}")),
				},
			},
			_ => return Err(format!("unsupported until condition {target}")),
		};
		if reached {
			return Ok(());
		}
		let Pending::Awaiting { player, .. } = game.pending().clone() else {
			return Err("game ended before the condition was reached".into());
		};
		let choice = game
			.legal_choices(player)
			.into_iter()
			.next()
			.ok_or("no legal choice")?;
		game.apply(player, choice)
			.map_err(|error| error.to_string())?;
	}
	Err("condition not reached after 10000 decisions".into())
}

pub(crate) enum StepError {
	Engine(EngineError),
	Bad(String),
}

impl From<EngineError> for StepError {
	fn from(error: EngineError) -> Self {
		StepError::Engine(error)
	}
}

fn by_player(map: &serde_norway::Mapping, game: &Game) -> Result<PlayerId, StepError> {
	match map.get("by").and_then(|value| value.as_str()) {
		Some(text) => {
			PlayerId::parse(text).ok_or_else(|| StepError::Bad(format!("bad player `{text}`")))
		}
		None => Ok(game.pending().player().unwrap_or(PlayerId(0))),
	}
}

/// Engine-level steps:
/// - `switch: tabletop` or `switch: { by: P2, to: strict }`
/// - `table: { by: P1, op: move_object, from: "hand:P1", index: 0, to: "trash:P1" }`
///   (`from` + `index` resolve to `object`; other fields follow `TableOp`)
/// - `undo: 2` (undo the last 2 inputs) or `undo: { by: P1, to_entry: 3 }`
/// - `propose: { by: P1, switch: tabletop }` / `propose: { by: P1, undo: 1 }`
/// - `approve: { by: P2 }` / `reject: { by: P2 }` (latest proposal, or `id:`)
pub(crate) fn engine_step(
	game: &mut Game,
	key: &str,
	value: &serde_norway::Value,
) -> Result<(), StepError> {
	let empty = serde_norway::Mapping::new();
	let map = value.as_mapping().unwrap_or(&empty);
	// Unknown fields are errors (`table` ops are checked by their own type).
	let allowed: &[&str] = match key {
		"switch" => &["by", "to"],
		"undo" => &["by", "to_entry"],
		"propose" => &["by", "switch", "undo"],
		"approve" | "reject" => &["by", "id"],
		_ => &[],
	};
	if key != "table"
		&& let Some(unknown) = map
			.keys()
			.filter_map(serde_norway::Value::as_str)
			.find(|field| !allowed.contains(field))
	{
		return Err(StepError::Bad(format!("{key}: unknown field `{unknown}`")));
	}
	let by = by_player(map, game)?;
	let parse_mode = |text: &str| match text {
		"tabletop" => Ok(Enforcement::Tabletop),
		"strict" => Ok(Enforcement::Strict),
		other => Err(StepError::Bad(format!("unknown mode `{other}`"))),
	};
	let undo_kind = |game: &Game, value: &serde_norway::Value| -> Result<ProposalKind, StepError> {
		if let Some(steps) = value.as_u64() {
			let len = game.journal().len();
			let steps = steps as usize;
			if steps == 0 || steps > len {
				return Err(StepError::Bad(format!(
					"cannot undo {steps} of {len} inputs"
				)));
			}
			return Ok(ProposalKind::Undo {
				to_entry: len - steps,
			});
		}
		let to_entry = value
			.as_mapping()
			.and_then(|map| map.get("to_entry"))
			.and_then(serde_norway::Value::as_u64)
			.ok_or_else(|| StepError::Bad("undo needs a count or to_entry".into()))?;
		Ok(ProposalKind::Undo {
			to_entry: to_entry as usize,
		})
	};
	match key {
		"switch" => {
			let to = match value.as_str() {
				Some(text) => parse_mode(text)?,
				None => parse_mode(map.get("to").and_then(|value| value.as_str()).unwrap_or(""))?,
			};
			game.propose(by, ProposalKind::SwitchEnforcement { to })?;
		}
		"undo" => {
			let kind = undo_kind(game, value)?;
			game.propose(by, kind)?;
		}
		"propose" => {
			let kind = if let Some(mode) = map.get("switch").and_then(|value| value.as_str()) {
				ProposalKind::SwitchEnforcement {
					to: parse_mode(mode)?,
				}
			} else if let Some(undo) = map.get("undo") {
				undo_kind(game, undo)?
			} else {
				return Err(StepError::Bad("propose needs `switch` or `undo`".into()));
			};
			game.propose(by, kind)?;
		}
		"approve" | "reject" => {
			let id = match map.get("id").and_then(serde_norway::Value::as_u64) {
				Some(id) => id as u32,
				None => game
					.proposals()
					.last()
					.map(|proposal| proposal.id)
					.ok_or_else(|| StepError::Bad("no pending proposal".into()))?,
			};
			game.respond(by, id, key == "approve")?;
		}
		"table" => {
			let mut fields = map.clone();
			fields.remove("by");
			if let Some(from) = fields.remove("from") {
				let from = from
					.as_str()
					.ok_or_else(|| StepError::Bad("`from` must be a zone".into()))?;
				let index = fields
					.remove("index")
					.and_then(|value| value.as_u64())
					.unwrap_or(0) as usize;
				let state = game.state();
				let zone = arbiter_x_kernel_rift::Zone::parse(from, state.battlefields.len())
					.ok_or_else(|| StepError::Bad(format!("unknown zone `{from}`")))?;
				let object = state
					.zone_list(zone)
					.and_then(|list| list.get(index))
					.copied()
					.ok_or_else(|| StepError::Bad(format!("no card at {from}[{index}]")))?;
				fields.insert("object".into(), serde_norway::Value::from(object.0 as u64));
			}
			let op: TableOp = serde_norway::from_value(serde_norway::Value::Mapping(fields))
				.map_err(|error| StepError::Bad(format!("bad table op: {error}")))?;
			game.table(by, op)?;
		}
		_ => unreachable!(),
	}
	Ok(())
}

pub(crate) fn yaml_to_json(value: &serde_norway::Value) -> Value {
	serde_json::to_value(value).unwrap_or(Value::Null)
}
