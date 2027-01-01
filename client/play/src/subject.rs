//! What the open question is about, beside its answers: the unit an ability is used for ("ready
//! it"), the battlefield it speaks of ("here"), the units already kept or dying, where the units
//! a card moves go, and what each card picked is for.

use arbiter_x_kernel::ObjectId;
use arbiter_x_kernel_rift::cards::{Effect, TargetKind};
use arbiter_x_kernel_rift::state::{ChainItem, PaidAction, PlayDraft, Prompt};
use arbiter_x_kernel_rift::{Decision, Location, Zone};
use serde_json::Value;

use crate::session::Session;

/// A card or a place on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spot {
	Object(ObjectId),
	Place(Location),
}

/// A card or a place the question is about: shown as such, no answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
	pub spot: Spot,
	/// What it is ("Dying", "Kept"); none where the card alone says enough.
	pub word: Option<&'static str>,
}

/// Units a card moves, and where they go.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
	pub unit: ObjectId,
	pub to: Location,
}

/// Whether an instruction holds one of `words` as a value ("target: it", "to: here").
fn says(effect: &Effect, words: &[&str]) -> bool {
	fn holds(value: &Value, words: &[&str]) -> bool {
		match value {
			Value::String(text) => words.contains(&text.as_str()),
			Value::Array(values) => values.iter().any(|value| holds(value, words)),
			Value::Object(fields) => fields.iter().any(|(name, value)| {
				holds(value, words) || (*value == Value::Bool(true) && words.contains(&&**name))
			}),
			_ => false,
		}
	}
	serde_json::to_value(effect).is_ok_and(|value| holds(&value, words))
}

/// Whether an instruction is about the object named before it ("it", "its controller").
fn says_it(effect: &Effect) -> bool {
	effect.parts().iter().any(|part| {
		matches!(part, Effect::ItsController { .. }) || part.target_kind() == Some(TargetKind::IT)
	}) || says(effect, &["it", "first", "there", "with_it"])
}

/// The last target chosen for an item: "it" for what follows.
fn last_target(item: &ChainItem) -> Option<ObjectId> {
	item.later_targets
		.iter()
		.rev()
		.copied()
		.chain([item.target])
		.flatten()
		.next()
}

/// Where a card or a battlefield is: the place itself for a battlefield's own object.
fn place_of(session: &Session, id: ObjectId) -> Option<Location> {
	let state = session.game.state();
	if let Some(index) = state
		.battlefields
		.iter()
		.position(|field| field.object == id)
	{
		return Some(Location::Battlefield(index as u8));
	}
	match state.objects.get(id.0 as usize)?.zone {
		Zone::Battlefield(index) => Some(Location::Battlefield(index)),
		Zone::Base(player) => Some(Location::Base(player)),
		_ => None,
	}
}

/// A card by itself, a battlefield by its place.
fn spot_of(session: &Session, id: ObjectId) -> Spot {
	let state = session.game.state();
	state
		.battlefields
		.iter()
		.position(|field| field.object == id)
		.map_or(Spot::Object(id), |index| {
			Spot::Place(Location::Battlefield(index as u8))
		})
}

/// The cards a Predict of several looks at, from the top: those kept, the one asked about, those
/// still to come.
pub fn looked_at(session: &Session) -> Vec<ObjectId> {
	match &session.game.state().prompt {
		Some(Prompt::Predict {
			card, next, kept, ..
		}) if session.human_turn() && !(next.is_empty() && kept.is_empty()) => {
			kept.iter().chain([card]).chain(next).copied().collect()
		}
		_ => Vec::new(),
	}
}

/// What the question asked of the human is about, beside its source and its answers.
pub fn subjects(session: &Session) -> Vec<Subject> {
	if !session.human_turn() {
		return Vec::new();
	}
	let state = session.game.state();
	let Some(prompt) = &state.prompt else {
		return Vec::new();
	};
	let plain = |spot: Spot| Subject { spot, word: None };
	// The effect asked about, its source, "it" for that effect, and the battlefield of "here".
	let (effect, source, it, here) = match prompt {
		Prompt::UseAbility(trigger) | Prompt::Target(trigger) | Prompt::Mode(trigger) => {
			let chosen = trigger.targets.iter().rev().flatten().next().copied();
			(
				&trigger.effect,
				trigger.source,
				chosen.or(trigger.it),
				trigger.here,
			)
		}
		Prompt::Pay(payment) => match &payment.action {
			PaidAction::Trigger { trigger, .. } => {
				(&trigger.effect, trigger.source, trigger.it, trigger.here)
			}
			PaidAction::Resolving { item, .. } => {
				let unit = last_target(item).filter(|unit| *unit != item.card);
				return unit
					.map(|unit| plain(spot_of(session, unit)))
					.into_iter()
					.collect();
			}
			_ => return Vec::new(),
		},
		// Among the cards looked at: the one asked about, and those kept.
		Prompt::Predict { card, kept, .. } if !looked_at(session).is_empty() => {
			return kept
				.iter()
				.map(|id| (*id, Some("Kept")))
				.chain([(*card, None)])
				.map(|(id, word)| Subject {
					spot: Spot::Object(id),
					word,
				})
				.collect();
		}
		Prompt::PayOr { item, effect } => (effect, item.card, last_target(item), item.here),
		Prompt::Resolve(resolving) => {
			let item = &resolving.item;
			// A token played instead of another one: where that one would be, and what plays it.
			if let Some(open) = arbiter_x_kernel_rift::open_token_instead(&session.pool, state) {
				let to = open.place.map(|place| plain(Spot::Place(place)));
				return [plain(Spot::Object(open.of))]
					.into_iter()
					.chain(to)
					.collect();
			}
			// "Each player keeps 2 units": those kept so far.
			if matches!(resolving.effect, Effect::Spare { .. }) {
				return state
					.objects
					.iter()
					.filter(|object| object.chosen_by == Some(item.card))
					.map(|object| Subject {
						spot: Spot::Object(object.id),
						word: Some("Kept"),
					})
					.collect();
			}
			(&resolving.effect, item.card, last_target(item), item.here)
		}
		Prompt::Replace(deaths) => {
			let Some(asking) = &deaths.asking else {
				return Vec::new();
			};
			return deaths
				.units
				.iter()
				.map(|(unit, _)| *unit)
				.filter(|unit| *unit != asking.unit && !deaths.replaced.contains(unit))
				.map(|unit| Subject {
					spot: Spot::Object(unit),
					word: Some("Dying"),
				})
				.collect();
		}
		_ => return Vec::new(),
	};
	let mut about = Vec::new();
	if let Some(it) = it.filter(|it| *it != source && says_it(effect)) {
		about.push(plain(spot_of(session, it)));
	}
	// "Here" is where the source is: said only when it is somewhere else.
	if let Some(here) = here.map(Location::Battlefield)
		&& place_of(session, source) != Some(here)
		&& says(effect, &["here"])
	{
		about.push(plain(Spot::Place(here)));
	}
	about
}

/// The card being played: its choices so far.
fn draft(session: &Session) -> Option<&PlayDraft> {
	match session.game.state().prompt.as_ref()? {
		Prompt::Play(draft) => Some(draft),
		Prompt::Pay(payment) => match &payment.action {
			PaidAction::Play(draft) => Some(draft),
			_ => None,
		},
		_ => None,
	}
}

/// Where the spell being played moves its units, the places filled in unasked too: each unit
/// and its place, and the places.
pub fn moves(session: &Session) -> (Vec<Moved>, Vec<Location>) {
	let none = || (Vec::new(), Vec::new());
	if !session.human_turn() {
		return none();
	}
	let Some(draft) = draft(session) else {
		return none();
	};
	let state = session.game.state();
	let effect = state
		.objects
		.get(draft.card.0 as usize)
		.and_then(|object| session.pool.get(&object.card))
		.filter(|def| def.card_type == arbiter_x_kernel_rift::cards::CardType::Spell)
		.and_then(|def| def.effect.as_ref()?.mode(&draft.modes));
	let Some(effect) = effect else {
		return none();
	};
	let slots = effect.slots();
	let mut moved = Vec::new();
	let mut places = Vec::new();
	// Each repeat moves its own units.
	let repeats = draft.repeats.iter().map(|repeat| draft.of_repeat(repeat));
	for part in std::iter::once(draft.clone()).chain(repeats) {
		let to: Vec<Location> = part.to.iter().chain(&part.later_to).copied().collect();
		for (first, to) in effect.destination_slots().into_iter().zip(&to) {
			// "Up to N units" go together.
			moved.extend(
				slots
					.iter()
					.zip(&part.targets)
					.enumerate()
					.skip(first)
					.take_while(|(at, (slot, _))| *at == first || slot.group)
					.filter_map(|(_, (_, target))| *target)
					.map(|unit| Moved { unit, to: *to }),
			);
		}
		places.extend(to);
	}
	(moved, places)
}

/// What the cards picked for the card being played are for, where it is not to be its target:
/// shown off, or a cost.
pub fn roles(session: &Session) -> Vec<(Spot, &'static str)> {
	let costs = |cards: &[ObjectId]| -> Vec<(Spot, &'static str)> {
		cards.iter().map(|id| (Spot::Object(*id), "Cost")).collect()
	};
	if let Some(Prompt::Pay(payment)) = &session.game.state().prompt
		&& let PaidAction::Activate { cost_cards, .. } = &payment.action
	{
		return costs(cost_cards);
	}
	let Some(draft) = draft(session) else {
		return Vec::new();
	};
	let mut roles: Vec<(Spot, &'static str)> = draft
		.shown
		.flatten()
		.map(|id| (Spot::Object(id), "Shown off"))
		.into_iter()
		.collect();
	roles.extend(costs(&draft.cost_more));
	roles.extend(
		draft
			.cost_object
			.flatten()
			.map(|id| (Spot::Object(id), "Cost")),
	);
	roles.extend(costs(&draft.exhausted));
	roles
}

/// Whether a question asks to choose a player for their legend: it answers too.
pub fn asks_legend(decision: Option<&Decision>) -> bool {
	matches!(
		decision,
		Some(Decision::ChoosePlayer { effect, .. })
			if says(effect, &["ready_legend", "exhaust_legend"])
	)
}
