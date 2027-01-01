//! # arbiter-x-kernel-rift-scenario
//!
//! Loads `*.rrs.yaml` scenario files, runs them against `arbiter-x-kernel`, checks expectations,
//! and produces normalized snapshots so rules changes show up as diffs.
//!
//! The format is `games/riftbound/docs/SCENARIO_FORMAT.md`: `setup`, player choices, `until`,
//! `expect_error`, inline `expect`, and final `expect` on omniscient state, per-viewer views,
//! winner and pending decision; plus engine steps: `switch`, `table`, `undo`, `propose`,
//! `approve`, `reject`. Every view used in expectations also has an `engine` object
//! (enforcement mode, policy, proposals, journal length).

mod format;
mod steps;

use std::collections::BTreeMap;
use std::sync::Arc;

use arbiter_x_kernel::{CardId, EngineError, PlayerId};
use arbiter_x_kernel_rift::{CardPool, DeckList, Game, GameSetup, TestOverrides};
use serde_json::Value;

pub use arbiter_x_scenario::{Expect, unmet};
use format::policy_from;
pub use format::{LoadError, PlayerSpec, Scenario, SetupSpec, Status, discover, load};
use steps::{StepError, apply_step, engine_step, run_until, yaml_to_json};

/// Outcome of running one scenario.
#[derive(Debug, Clone)]
pub struct ScenarioResult {
	pub id: String,
	pub status: Status,
	pub failures: Vec<String>,
	pub snapshot: String,
}

impl ScenarioResult {
	pub fn passed(&self) -> bool {
		self.failures.is_empty()
	}
}

fn synthetic_deck(spec: &PlayerSpec) -> DeckList {
	DeckList {
		sideboard: Vec::new(),
		extra_legends: spec.extra_legends.clone(),
		legend: spec
			.legend
			.clone()
			.unwrap_or_else(|| CardId::new("test:legend")),
		champion: CardId::new("test:champion"),
		main_deck: if spec.main_deck.is_empty() {
			vec![CardId::new("test:filler-unit"); spec.deck]
		} else {
			spec.main_deck
				.iter()
				.flat_map(|(card, copies)| std::iter::repeat_n(card.clone(), *copies))
				.collect()
		},
		rune_deck: (0..spec.rune_deck)
			.map(|index| {
				CardId::new(if index % 2 == 0 {
					"test:rune-fury"
				} else {
					"test:rune-calm"
				})
			})
			.collect(),
		battlefields: match &spec.battlefield {
			Some(card) => vec![card.clone(); 3],
			None => (1..=3)
				.map(|index| CardId::new(format!("test:battlefield-{index}")))
				.collect(),
		},
	}
}

/// Runs a scenario.
pub fn run(scenario: &Scenario) -> ScenarioResult {
	run_with(scenario, &mut |_, _| {
		Err("a `bot` step needs a bot: run it with `arbiter-x-kernel-rift-cli puzzles`".into())
	})
}

/// What plays a `bot:` step: it is given the game and the step's value, and plays on.
pub type BotStep<'a> = &'a mut dyn FnMut(&mut Game, &serde_norway::Value) -> Result<(), String>;

/// [`run`], with a bot for the `bot:` steps (a puzzle: a position, a bot plays, the outcome is
/// checked).
pub fn run_with(scenario: &Scenario, bot: BotStep<'_>) -> ScenarioResult {
	let mut failures = Vec::new();
	let player_count = scenario.mode.player_count();
	let decks = (0..player_count)
		.map(|seat| {
			synthetic_deck(
				&scenario
					.setup
					.players
					.get(&PlayerId(seat as u8))
					.cloned()
					.unwrap_or_default(),
			)
		})
		.collect();
	let overrides = TestOverrides {
		first_player: scenario.setup.first_player,
		battlefields: BTreeMap::new(),
		skip_mulligan: scenario.setup.skip_mulligan,
		points: scenario
			.setup
			.players
			.iter()
			.map(|(id, spec)| (*id, spec.points))
			.collect(),
		xp: scenario
			.setup
			.players
			.iter()
			.filter(|(_, spec)| spec.xp > 0)
			.map(|(id, spec)| (*id, spec.xp))
			.collect(),
		battlefield_controllers: scenario.setup.battlefield_controllers.clone(),
		skip_deck_validation: !scenario.setup.validate_decks,
		hand: scenario
			.setup
			.players
			.iter()
			.filter_map(|(id, spec)| spec.hand.clone().map(|hand| (*id, hand)))
			.collect(),
		base: scenario
			.setup
			.players
			.iter()
			.filter(|(_, spec)| !spec.base.is_empty())
			.map(|(id, spec)| (*id, spec.base.clone()))
			.collect(),
		runes: scenario
			.setup
			.players
			.iter()
			.filter(|(_, spec)| spec.runes > 0)
			.map(|(id, spec)| (*id, spec.runes))
			.collect(),
		battlefield_units: scenario.setup.battlefield_units.clone(),
		trash: scenario
			.setup
			.players
			.iter()
			.filter(|(_, spec)| !spec.trash.is_empty())
			.map(|(id, spec)| (*id, spec.trash.clone()))
			.collect(),
		deck_top: scenario
			.setup
			.players
			.iter()
			.filter(|(_, spec)| !spec.deck_top.is_empty())
			.map(|(id, spec)| (*id, spec.deck_top.clone()))
			.collect(),
	};
	let setup = GameSetup {
		ask_single: scenario.setup.ask_single.clone(),
		mode: scenario.mode,
		decks,
		overrides,
	};
	let Some(policy) = policy_from(&scenario.policy) else {
		return ScenarioResult {
			id: scenario.id.clone(),
			status: scenario.status,
			failures: vec![format!("unknown policy `{}`", scenario.policy)],
			snapshot: String::new(),
		};
	};
	let mut game = match arbiter_x_kernel_rift::new_game(
		setup,
		Arc::new(CardPool::test_pool()),
		scenario.seed,
		policy,
	) {
		Ok(game) => game,
		Err(error) => {
			let text = error.to_string();
			let failures = match &scenario.setup.expect_setup_error {
				Some(expected) if text.contains(expected.as_str()) => Vec::new(),
				_ => vec![format!("setup failed: {text}")],
			};
			return ScenarioResult {
				id: scenario.id.clone(),
				status: scenario.status,
				failures,
				snapshot: format!("scenario: {}\nsetup error: {text}\n", scenario.id),
			};
		}
	};
	if let Some(expected) = &scenario.setup.expect_setup_error {
		failures.push(format!(
			"setup succeeded, expected an error containing `{expected}`"
		));
	}

	let mut last_error: Option<EngineError> = None;
	for (index, step) in scenario.script.iter().enumerate() {
		let label = format!("step {}", index + 1);
		let Some((key, value)) = step.iter().next() else {
			continue;
		};
		if step.len() != 1 {
			failures.push(format!("{label}: a step must have exactly one key"));
			continue;
		}
		match key.as_str() {
			"until" => {
				if let Err(message) = run_until(&mut game, value) {
					failures.push(format!("{label}: {message}"));
				}
			}
			"bot" => {
				if let Err(message) = bot(&mut game, value) {
					failures.push(format!("{label}: {message}"));
				}
			}
			"expect" => match serde_norway::from_value::<Expect>(value.clone()) {
				Ok(expect) => failures.extend(unmet(&game, &expect, &label)),
				Err(error) => failures.push(format!("{label}: bad expect: {error}")),
			},
			"expect_error" => {
				let wanted = yaml_to_json(value);
				match &last_error {
					None => failures.push(format!(
						"{label}: expected an error but the previous choice succeeded"
					)),
					Some(error) => {
						let actual = serde_json::to_value(error).unwrap_or(Value::Null);
						if let Value::Object(fields) = &wanted {
							for (field, expected) in fields {
								if actual.get(field) != Some(expected) {
									failures.push(format!(
										"{label}: error {field} = {:?}, expected {expected}",
										actual.get(field)
									));
								}
							}
						}
					}
				}
				last_error = None;
				continue;
			}
			"switch" | "table" | "undo" | "propose" | "approve" | "reject" => {
				let next_is_expect_error = scenario
					.script
					.get(index + 1)
					.is_some_and(|next| next.contains_key("expect_error"));
				match engine_step(&mut game, key, value) {
					Ok(()) => last_error = None,
					Err(StepError::Engine(error)) if next_is_expect_error => {
						last_error = Some(error)
					}
					Err(StepError::Engine(error)) => {
						failures.push(format!("{label}: {key} rejected: {error}"))
					}
					Err(StepError::Bad(message)) => failures.push(format!("{label}: {message}")),
				}
			}
			player_name => {
				let Some(player) = PlayerId::parse(player_name) else {
					failures.push(format!("{label}: unknown step `{player_name}`"));
					continue;
				};
				let next_is_expect_error = scenario
					.script
					.get(index + 1)
					.is_some_and(|next| next.contains_key("expect_error"));
				match apply_step(&mut game, player, value) {
					Ok(()) => last_error = None,
					Err(StepError::Engine(error)) if next_is_expect_error => {
						last_error = Some(error)
					}
					Err(StepError::Engine(error)) => {
						failures.push(format!("{label}: choice rejected: {error}"))
					}
					Err(StepError::Bad(message)) => failures.push(format!("{label}: {message}")),
				}
			}
		}
	}
	failures.extend(unmet(&game, &scenario.expect, "final"));
	let snapshot = arbiter_x_scenario::snapshot(&scenario.id, &scenario.ruleset, &game);
	ScenarioResult {
		id: scenario.id.clone(),
		status: scenario.status,
		failures,
		snapshot,
	}
}

/// This library's name and version, for a page or a report that lists what a program is
/// built from.
pub const fn version_info() -> (&'static str, &'static str) {
	(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}
