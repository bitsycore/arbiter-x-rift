//! Rule checks on a (possibly hand-edited) state, run before returning to strict mode.

use arbiter_x_kernel::{Issue, ObjectId};

use crate::cards::{CardPool, CardType, Keyword};
use crate::rules;
use crate::state::{GameState, Phase, Prompt, Zone};

fn issue(rule: arbiter_x_kernel::RuleKey, message: String) -> Issue {
	Issue { rule, message }
}

/// Returns every broken invariant (empty = the engine can take over again).
pub(crate) fn check(pool: &CardPool, state: &GameState) -> Vec<Issue> {
	let mut issues = Vec::new();
	let battlefield_objects: Vec<ObjectId> = state
		.battlefields
		.iter()
		.map(|battlefield| battlefield.object)
		.collect();

	// Structural consistency: every live object is listed exactly once, in its own zone.
	for object in &state.objects {
		if object.zone == Zone::Gone || battlefield_objects.contains(&object.id) {
			continue;
		}
		let listed = state
			.zone_list(object.zone)
			.map(|list| list.iter().filter(|id| **id == object.id).count())
			.unwrap_or(0);
		if listed != 1 {
			issues.push(issue(
				rules::ZONES_CONSISTENCY,
				format!(
					"object {} is listed {listed} times in {:?}",
					object.id.0, object.zone
				),
			));
		}
	}

	// Card types must fit their zones.
	for object in &state.objects {
		if object.zone == Zone::Gone || battlefield_objects.contains(&object.id) {
			continue;
		}
		let Some(card) = pool.get(&object.card) else {
			issues.push(issue(
				rules::ZONES_CARD_TYPES,
				format!("object {} uses unknown card {}", object.id.0, object.card),
			));
			continue;
		};
		let allowed = match card.card_type {
			CardType::Rune => matches!(object.zone, Zone::RuneDeck(_) | Zone::Base(_)),
			CardType::Legend => matches!(object.zone, Zone::LegendZone(_) | Zone::Banishment(_)),
			// rules: battlefield.replace. A battlefield a token replaced is in banishment (for
			// good once that token is replaced in turn).
			CardType::Battlefield => matches!(object.zone, Zone::Banishment(_)),
			CardType::Unit | CardType::Gear | CardType::Spell => {
				!matches!(object.zone, Zone::RuneDeck(_) | Zone::LegendZone(_))
			}
		};
		if !allowed {
			issues.push(issue(
				rules::ZONES_CARD_TYPES,
				format!(
					"{} ({:?}) cannot be in {:?}",
					card.name, card.card_type, object.zone
				),
			));
		}
		if let Zone::ChampionZone(_) = object.zone
			&& !card.champion
		{
			issues.push(issue(
				rules::ZONES_CHAMPION,
				format!("{} is not a champion unit", card.name),
			));
		}
	}
	for player in &state.players {
		if player.champion_zone.len() > 1 {
			issues.push(issue(
				rules::ZONES_CHAMPION,
				format!(
					"{} has {} cards in the Champion Zone",
					player.id,
					player.champion_zone.len()
				),
			));
		}
	}

	// Turn and control.
	let active: Vec<_> = state.active_players().collect();
	if state.winner.is_none() && !active.contains(&state.turn.player) {
		issues.push(issue(
			rules::TURN_ORDER,
			format!("turn player {} is not in the game", state.turn.player),
		));
	}
	if state.turn.phase == Phase::Setup && state.turn.number > 0 {
		issues.push(issue(
			rules::TURN_ORDER,
			"setup phase after the game started".into(),
		));
	}
	for (index, battlefield) in state.battlefields.iter().enumerate() {
		if let Some(controller) = battlefield.controller
			&& !active.contains(&controller)
		{
			issues.push(issue(
				rules::CONTROL_BATTLEFIELD,
				format!(
					"battlefield {index} is controlled by {controller}, who is not in the game"
				),
			));
		}
	}
	// Board contents: only permanents on the board, only spells on the chain.
	for object in &state.objects {
		if object.zone == Zone::Gone || battlefield_objects.contains(&object.id) {
			continue;
		}
		let Some(card) = pool.get(&object.card) else {
			continue;
		};
		let ok = match object.zone {
			// Gear with Deploy stays at a battlefield (rule 830.1.b).
			// A gear made a unit may be there too (rules: effect.unit-gear); one that stopped
			// being a unit as a trigger went on the chain waits there for the cleanup after it
			// resolves (rules: cleanup.recall-gear).
			Zone::Battlefield(_) => {
				crate::timing::is_unit(pool, state, object.id)
					|| (card.card_type == CardType::Gear
						&& (card.has_keyword(Keyword::Deploy) || !state.chain.is_empty()))
			}
			Zone::Base(_) => matches!(
				card.card_type,
				CardType::Unit | CardType::Gear | CardType::Rune
			),
			Zone::Chain => card.card_type == CardType::Spell,
			_ => true,
		};
		if !ok {
			issues.push(issue(
				rules::ZONES_CARD_TYPES,
				format!(
					"{} ({:?}) cannot be in {:?}",
					card.name, card.card_type, object.zone
				),
			));
		}
		if object.damage > 0 && !object.zone.is_board() {
			issues.push(issue(
				rules::ZONES_CONSISTENCY,
				format!("{} has damage outside the board", card.name),
			));
		}
		// Lethal damage must have been cleaned up (rules: cleanup.lethal).
		// While deaths wait for a replacement question, cleanup waits too: the units dying then
		// and those a replacement left lethal (an aura gone) die after it.
		let waiting = matches!(state.prompt, Some(Prompt::Replace(_)));
		if card.card_type == CardType::Unit
			&& !waiting
			&& object.zone.is_board()
			&& object.damage > 0
			&& object.damage >= crate::timing::might(pool, state, object.id)
		{
			issues.push(issue(
				rules::CLEANUP_LETHAL,
				format!("{} has lethal damage but is still on the board", card.name),
			));
		}
	}

	// Chain: items and chain cards agree, priority only while Closed.
	let chain_ids: Vec<ObjectId> = state
		.chain
		.iter()
		.filter(|item| item.ability.is_none())
		.map(|item| item.card)
		.collect();
	let trigger_prompt = matches!(
		state.prompt,
		Some(Prompt::Target(_) | Prompt::UseAbility(_) | Prompt::Mode(_))
	);
	if (!state.pending_triggers.is_empty() || trigger_prompt)
		&& !chain_window(state)
		&& state.turn.phase != Phase::GameOver
	{
		issues.push(issue(
			rules::TRIGGER_ORDER,
			"triggered abilities pending outside a chain window".into(),
		));
	}
	if chain_ids != state.chain_cards {
		issues.push(issue(
			rules::CHAIN_PRIORITY,
			"chain items and chain cards differ".into(),
		));
	}
	if state.chain.is_empty() != state.priority.is_none() {
		issues.push(issue(
			rules::CHAIN_PRIORITY,
			"priority must be held exactly while the chain is non-empty".into(),
		));
	}
	if let Some(showdown) = &state.showdown {
		if showdown.battlefield as usize >= state.battlefields.len() {
			issues.push(issue(
				rules::SHOWDOWN_FOCUS,
				format!("showdown at missing battlefield {}", showdown.battlefield),
			));
		}
		// A game won during a showdown (an effect scores the last point) ends there.
		if state.turn.phase != Phase::Main && state.turn.phase != Phase::GameOver {
			issues.push(issue(
				rules::SHOWDOWN_FOCUS,
				"showdown outside the Main Phase".into(),
			));
		}
	}
	// A game won while items wait on the chain (a trigger scores the last point) ends there.
	if !state.chain.is_empty() && !chain_window(state) && state.turn.phase != Phase::GameOver {
		issues.push(issue(
			rules::CHAIN_PRIORITY,
			"chain outside a chain window".into(),
		));
	}
	issues
}

/// Phases where the chain may hold items (Main, and the trigger windows of Beginning, Scoring and
/// Ending).
fn chain_window(state: &GameState) -> bool {
	matches!(
		state.turn.phase,
		Phase::Beginning | Phase::Scoring | Phase::Main | Phase::Ending
	)
	// rule 317.2.f: what the Expiration Step put on the chain resolves before it is done again.
	|| (state.turn.phase == Phase::Expiration && state.expiring)
}
