//! The question asked of the player, short, with its source card: what a question window shows.

use arbiter_x_kernel::{CardId, ObjectId};
use arbiter_x_kernel_rift::{Decision, PlayStep};

use crate::session::{Session, me};

/// A question the human must answer before the game goes on (anything but a normal action,
/// a reaction window, the mulligan or a move being planned): what it is about and the verb
/// its answers take on the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
	/// The card the question comes from, when there is one.
	pub source: Option<ObjectId>,
	/// The question in full (the session's prompt).
	pub text: String,
	/// What clicking an answer does, short: "Target", "Here", "Discard".
	pub verb: &'static str,
	/// The source's card (a battlefield's too), when the human may see it.
	pub card: Option<CardId>,
	/// Show the source card's rules text with the question (its ability is what is asked
	/// about; a card being played shows on the stage already).
	pub rules: bool,
	/// The lines of a card being played, or of an ability whose cost takes cards: the cost's object and each target, filled as they
	/// are chosen (`Session::play_lines`). They stand in the place of `text`.
	pub lines: Vec<crate::session::PlayLine>,
}

/// The card of a question's source: from the human's view, else a battlefield or an object
/// the human controls (battlefields are not cards of a zone in the view).
pub fn source_card(session: &Session, source: ObjectId) -> Option<CardId> {
	let view = session.view();
	if let Some(card) = view.find(source) {
		return Some(card.card.clone());
	}
	let state = session.game.state();
	let object = state.objects.iter().find(|object| object.id == source)?;
	let public = state
		.battlefields
		.iter()
		.any(|field| field.object == source)
		|| matches!(object.zone, arbiter_x_kernel_rift::Zone::Battlefield(_));
	(public || object.controller == me()).then(|| object.card.clone())
}

pub fn question_of(session: &Session) -> Option<Question> {
	// Asked several times a frame: worked out once per change of the game.
	if let Some((revision, question)) = &*session.question.borrow()
		&& *revision == session.revision
	{
		return question.clone();
	}
	let question = ask(session);
	*session.question.borrow_mut() = Some((session.revision, question.clone()));
	question
}

/// `question_of`, worked out.
pub fn ask(session: &Session) -> Option<Question> {
	if !session.human_turn() {
		return None;
	}
	let decision = session.decision()?;
	if let Decision::Mulligan { max } = decision {
		return Some(Question {
			source: None,
			text: format!("Pick up to {max} cards to redraw (they are recycled)."),
			verb: "Recycle",
			card: None,
			rules: false,
			lines: Vec::new(),
		});
	}
	let (source, verb) = match decision {
		Decision::Mulligan { .. }
		| Decision::MainAction
		| Decision::Priority
		| Decision::Focus { .. }
		| Decision::SelectMovers { .. } => return None,
		Decision::ChooseFight { .. } => (None, "Fight"),
		Decision::AssignDamage { .. } => (None, "Damage"),
		Decision::OrderTriggers { .. } => (None, "Order"),
		Decision::OrderReplacements { .. } => (None, "First"),
		Decision::ChooseTarget { source, .. } => (
			Some(*source),
			// A card its cost takes is no target: what happens to it is said.
			arbiter_x_kernel_rift::open_activation(&session.pool, session.game.state())
				.and_then(|open| open.cost)
				.filter(|cost| cost.asked)
				.map_or("Target", |cost| cost.verb),
		),
		Decision::ChooseDestination { source, .. } => (Some(*source), "Here"),
		Decision::ChoosePlayer { source, .. } => (Some(*source), "Choose"),
		Decision::Dig {
			take: arbiter_x_kernel_rift::cards::DigTake::Top,
			..
		} => (session.asker(), "On top"),
		Decision::Dig { .. } => (session.asker(), "Take"),
		Decision::UseAbility { source, .. }
		| Decision::ChooseMode { source, .. }
		| Decision::PayUnless { source, .. }
		| Decision::UseReplacement { source, .. } => (Some(*source), "Choose"),
		Decision::Predict { card } => (Some(*card), "Choose"),
		Decision::PayPower { .. } => (None, "Pay"),
		Decision::Discard { .. } => (session.asker(), "Discard"),
		Decision::Play { card, step, .. } => (
			Some(session.narrator().step_source(*card, *step)),
			match step {
				PlayStep::Location | PlayStep::Destination => "Here",
				PlayStep::Target { .. } | PlayStep::RepeatTarget => "Target",
				_ => "Choose",
			},
		),
	};
	// The card's name is the window's title: the question says only what to do, in a few
	// words (the ? help and the prompt keep the longer wording).
	let card = source.and_then(|source| {
		source_card(session, source).or_else(|| {
			// A card that is resolving was seen by both players.
			let asker = session.asker().filter(|asker| *asker == source)?;
			let objects = &session.game.state().objects;
			objects
				.get(asker.0 as usize)
				.map(|object| object.card.clone())
		})
	});
	let mut text = session.prompt();
	if let Some(name) = card
		.as_ref()
		.and_then(|card| session.pool.get(card))
		.map(|card| card.name.clone())
		&& let Some(rest) = ["", "Cast ", "Play "]
			.iter()
			.find_map(|verb| text.strip_prefix(&format!("{verb}{name}: ")))
	{
		let mut letters = rest.chars();
		text = letters.next().map_or(String::new(), |first| {
			first.to_uppercase().chain(letters).collect()
		});
	}
	// A card being played, or an ability that costs cards, says what it asks line by line.
	let (heading, lines) = session.play_lines();
	if !lines.is_empty() {
		text = heading;
	}
	Some(Question {
		source,
		text,
		verb,
		card,
		rules: false,
		lines,
	})
}
