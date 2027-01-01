//! Tabletop-mode manual edits for Riftbound.
//!
//! Edits keep the state structurally sound (every object in exactly one zone, no dangling ids)
//! but may break game rules; `validate` reports those before returning to strict mode.

use arbiter_x_kernel::{ObjectId, PlayerId, RuleError, TableOp, TablePosition};

use crate::event::Event;
use crate::game::{Ctx, Position};
use crate::state::{Phase, Zone};

fn reject(reason: impl Into<String>) -> RuleError {
	RuleError::Illegal {
		rule: arbiter_x_kernel::TABLETOP_RULE,
		reason: reason.into(),
	}
}

fn live_object(ctx: &Ctx<'_>, object: ObjectId) -> Result<(), RuleError> {
	match ctx.state.objects.get(object.0 as usize) {
		Some(found) if found.zone != Zone::Gone => {
			if ctx
				.state
				.battlefields
				.iter()
				.any(|battlefield| battlefield.object == object)
			{
				return Err(reject(
					"battlefield cards cannot be edited this way (use custom battlefield_controller)",
				));
			}
			Ok(())
		}
		_ => Err(reject(format!(
			"object {} does not exist (it may have changed zones)",
			object.0
		))),
	}
}

fn zone(ctx: &Ctx<'_>, text: &str) -> Result<Zone, RuleError> {
	Zone::parse(text, ctx.state.battlefields.len()).ok_or_else(|| {
		reject(format!(
			"unknown zone `{text}` (e.g. hand:P1, base:P2, battlefield:0)"
		))
	})
}

fn player(ctx: &Ctx<'_>, id: PlayerId) -> Result<(), RuleError> {
	if id.index() < ctx.state.players.len() {
		Ok(())
	} else {
		Err(reject(format!("no player {id}")))
	}
}

/// Applies one manual edit.
pub(crate) fn apply(ctx: &mut Ctx<'_>, by: PlayerId, op: &TableOp) -> Result<(), RuleError> {
	match op {
		TableOp::MoveObject {
			object,
			to,
			position,
		} => {
			live_object(ctx, *object)?;
			let to = zone(ctx, to)?;
			if let Zone::MainDeck(owner)
			| Zone::RuneDeck(owner)
			| Zone::Hand(owner)
			| Zone::Trash(owner)
			| Zone::Banishment(owner)
			| Zone::ChampionZone(owner)
			| Zone::LegendZone(owner) = to
			{
				player(ctx, owner)?;
			}
			let from = ctx.state.object(*object).zone;
			let position = match position {
				TablePosition::Top => Position::Top,
				TablePosition::Bottom => Position::Bottom,
			};
			let moved = ctx.move_object(*object, to, position);
			let card = Some(ctx.state.object(moved).card.clone());
			ctx.events.push(Event::ManualMove {
				by,
				object: moved,
				from,
				to,
				card,
			});
		}
		TableOp::SetPoints {
			player: target,
			value,
		} => {
			player(ctx, *target)?;
			ctx.state.player_mut(*target).points = *value;
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("set {target} points to {value}"),
			});
		}
		TableOp::SetCounter {
			object,
			counter,
			value,
		} => {
			live_object(ctx, *object)?;
			match counter.as_str() {
				"damage" => {
					ctx.state.object_mut(*object).damage =
						u32::try_from(*value).map_err(|_| reject("damage must be >= 0"))?
				}
				other => {
					return Err(reject(format!(
						"unknown counter `{other}` (supported: damage)"
					)));
				}
			}
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("set {counter} of object {} to {value}", object.0),
			});
		}
		TableOp::SetFlag {
			object,
			flag,
			value,
		} => {
			live_object(ctx, *object)?;
			match flag.as_str() {
				"exhausted" => ctx.state.object_mut(*object).exhausted = *value,
				other => {
					return Err(reject(format!(
						"unknown flag `{other}` (supported: exhausted)"
					)));
				}
			}
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("set {flag} of object {} to {value}", object.0),
			});
		}
		TableOp::SetController {
			object,
			player: target,
		} => {
			live_object(ctx, *object)?;
			player(ctx, *target)?;
			if !ctx.state.object(*object).zone.is_board() {
				return Err(reject("only board objects have a controller"));
			}
			ctx.state.object_mut(*object).controller = *target;
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("gave control of object {} to {target}", object.0),
			});
		}
		TableOp::Shuffle { zone: text } => {
			let target = zone(ctx, text)?;
			let mut ids = ctx.state.zone_list(target).cloned().unwrap_or_default();
			ctx.rng.shuffle(&mut ids);
			if let Some(list) = ctx.state.zone_list_mut(target) {
				*list = ids;
			}
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("shuffled {text}"),
			});
		}
		TableOp::Draw {
			player: target,
			count,
		} => {
			player(ctx, *target)?;
			for _ in 0..*count {
				ctx.draw_one(*target);
			}
		}
		TableOp::SetTurn {
			player: target,
			phase,
		} => {
			player(ctx, *target)?;
			let phase = Phase::parse(phase)
				.filter(|phase| !matches!(phase, Phase::Setup | Phase::GameOver))
				.ok_or_else(|| reject(format!("unknown or forbidden phase `{phase}`")))?;
			if ctx.state.player(*target).conceded {
				return Err(reject(format!("{target} has conceded")));
			}
			ctx.state.turn.player = *target;
			ctx.enter_phase(phase);
			ctx.events.push(Event::ManualEdit {
				by,
				description: format!("set turn to {target}, phase {phase:?}"),
			});
		}
		TableOp::Reveal { object } => {
			live_object(ctx, *object)?;
			let found = ctx.state.object_mut(*object);
			found.known_to = u8::MAX;
			let card = found.card.clone();
			ctx.events.push(Event::Revealed {
				by,
				object: *object,
				card,
			});
		}
		TableOp::Custom { name, args } => match name.as_str() {
			"battlefield_controller" => {
				let index: usize = args
					.get("index")
					.and_then(|text| text.parse().ok())
					.ok_or_else(|| reject("args.index required"))?;
				if index >= ctx.state.battlefields.len() {
					return Err(reject(format!("no battlefield {index}")));
				}
				let controller = match args.get("player").map(String::as_str) {
					None | Some("none") => None,
					Some(text) => Some(
						PlayerId::parse(text)
							.ok_or_else(|| reject(format!("bad player `{text}`")))?,
					),
				};
				ctx.state.battlefields[index].controller = controller;
				ctx.events.push(Event::ManualEdit {
					by,
					description: format!("battlefield {index} controller set to {controller:?}"),
				});
			}
			other => {
				return Err(reject(format!(
					"unknown custom op `{other}` (supported: battlefield_controller)"
				)));
			}
		},
		TableOp::Note { text } => ctx.events.push(Event::ManualEdit {
			by,
			description: format!("note: {text}"),
		}),
	}
	Ok(())
}
