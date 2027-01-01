//! Events in words.

use super::*;
use crate::event::Until;

impl<'a> Narrator<'a> {
	pub(super) fn event_line(&self, event: &Event) -> Option<Line> {
		let line = |tone: Tone, actor: Option<PlayerId>, text: String| {
			Some(Line {
				tone,
				actor,
				text,
				cards: Vec::new(),
			})
		};
		let you = |player: &PlayerId| {
			if self.viewer == Viewer::Player(*player) {
				"You".to_string()
			} else {
				player.to_string()
			}
		};
		let named = |card: &CardId| {
			self.pool
				.get(card)
				.map_or_else(|| card.0.to_string(), |def| def.name.clone())
		};
		match event {
			Event::GameStarted { first_player } => {
				let who = you(first_player);
				let verb = if who == "You" { "go" } else { "goes" };
				line(
					Tone::Normal,
					Some(*first_player),
					format!("{who} {verb} first."),
				)
			}
			Event::BattlefieldSelected { player, card, .. } => {
				let name = self
					.pool
					.get(card)
					.map(|def| def.name.clone())
					.unwrap_or_else(|| card.0.to_string());
				line(
					Tone::Detail,
					Some(*player),
					format!("{player} brings {name}."),
				)
			}
			Event::BattlefieldAdded { player, card, .. } => {
				let name = self
					.pool
					.get(card)
					.map(|def| def.name.clone())
					.unwrap_or_else(|| card.0.to_string());
				line(
					Tone::Detail,
					Some(*player),
					format!("{player} adds {name} to the board."),
				)
			}
			Event::BattlefieldReplaced { card, replaced, .. } => {
				let name = |card: &CardId| {
					self.pool
						.get(card)
						.map(|def| def.name.clone())
						.unwrap_or_else(|| card.0.to_string())
				};
				line(
					Tone::Detail,
					None,
					format!("{} is replaced by {}.", name(replaced), name(card)),
				)
			}
			Event::Mulliganed { player, count: 0 } => line(
				Tone::Detail,
				Some(*player),
				format!("{player} keeps their hand."),
			),
			Event::Mulliganed { player, count } => line(
				Tone::Detail,
				Some(*player),
				format!("{player} mulligans {count} card(s)."),
			),
			Event::TurnStarted { player, number } => line(
				Tone::Header,
				Some(*player),
				format!("Turn {number} · {player}"),
			),
			Event::Channeled {
				player, exhausted, ..
			} => line(
				Tone::Detail,
				Some(*player),
				format!(
					"{player} channels a rune{}.",
					if *exhausted { " exhausted" } else { "" }
				),
			),
			Event::Drew {
				player,
				card: Some(card),
				..
			} => {
				let name = self
					.pool
					.get(card)
					.map(|def| def.name.clone())
					.unwrap_or_else(|| card.0.to_string());
				line(
					Tone::Detail,
					Some(*player),
					format!("{player} draws {name}."),
				)
			}
			Event::Drew {
				player, card: None, ..
			} => line(
				Tone::Detail,
				Some(*player),
				format!("{player} draws a card."),
			),
			Event::Burned { player, card, .. } => {
				let name = self
					.pool
					.get(card)
					.map(|def| def.name.clone())
					.unwrap_or_else(|| card.0.to_string());
				line(
					Tone::Detail,
					Some(*player),
					format!("{player} burns {name}."),
				)
			}
			Event::BurnedOut { player, point_to } => line(
				Tone::Highlight,
				Some(*player),
				format!("{player} burns out! {point_to} gains a point."),
			),
			Event::PointsGained {
				player,
				amount,
				reason,
				total,
			} => {
				let why = match reason {
					PointReason::Hold => "holding",
					PointReason::Conquer => "conquering",
					PointReason::BurnOut => "a burn out",
					PointReason::Effect => "an effect",
				};
				line(
					Tone::Highlight,
					Some(*player),
					format!("⭐ {player} +{amount} for {why} → {total}"),
				)
			}
			Event::Played {
				player,
				object,
				to: Some(location),
				target: None,
				accelerated,
				hidden,
				additional,
				from_trash,
				named,
				..
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} {} {}{} → {}{}{}{}.",
					match self.card_type(*object) {
						Some(CardType::Spell) => "casts",
						_ => "plays",
					},
					self.card(*object),
					match (hidden, from_trash) {
						(true, _) => " from facedown",
						(_, true) => " from the trash",
						_ => "",
					},
					self.location(*location),
					if *accelerated {
						", accelerated (enters ready)"
					} else {
						""
					},
					if *additional {
						", paying the additional cost"
					} else {
						""
					},
					match named {
						Some(named) => format!(", naming {named}"),
						None => String::new(),
					}
				),
			),
			Event::Played {
				player,
				object,
				to,
				target: Some(target),
				repeated,
				repeat_targets,
				later_targets,
				flow,
				from_trash,
				hidden,
				additional,
				..
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} casts {}{} on {}{}{}{}{}.",
					self.card(*object),
					if *hidden { " from facedown" } else { "" },
					std::iter::once(self.chosen(*target))
						.chain(
							later_targets
								.iter()
								.flatten()
								.map(|later| self.chosen(*later))
						)
						.collect::<Vec<_>>()
						.join(" and "),
					match to {
						Some(location) if !self.moves_target(*object) => {
							format!(" at {}", self.location(*location))
						}
						Some(location) => {
							let (who, whose) = self.sent(*object, *target, later_targets);
							match location {
								// Its controller's: "your base" would name the caster's.
								Location::Base(_) => format!(", moving {who} to {whose} base"),
								to => format!(", moving {who} to {}", self.location(*to)),
							}
						}
						None => String::new(),
					},
					self.repeated(*repeated, repeat_targets),
					trash_text(*flow && self.flows(*object), *from_trash),
					if *additional {
						", paying the additional cost"
					} else {
						""
					}
				),
			),
			Event::Played {
				player,
				object,
				repeated,
				repeat_targets,
				flow,
				from_trash,
				additional,
				hidden,
				..
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} casts {}{}{}{}{}.",
					self.card(*object),
					if *hidden { " from facedown" } else { "" },
					self.repeated(*repeated, repeat_targets),
					trash_text(*flow && self.flows(*object), *from_trash),
					if *additional {
						", paying the additional cost"
					} else {
						""
					}
				),
			),
			Event::Paid { .. } => None,
			Event::PriorityPassed { player } => {
				line(Tone::Detail, Some(*player), format!("{player} passes."))
			}
			Event::Resolved {
				object,
				ignored: true,
				target_gone,
				..
			} => line(
				Tone::Normal,
				None,
				if *target_gone {
					format!("{} fizzles (target gone).", self.card(*object))
				} else {
					format!("{} has no effect.", self.card(*object))
				},
			),
			Event::Resolved { object, .. } => line(
				Tone::Detail,
				None,
				format!("{} resolves.", self.card(*object)),
			),
			Event::DamageDealt { unit, amount, .. } => line(
				Tone::Normal,
				None,
				format!("{} takes {amount} damage.", self.unit(*unit)),
			),
			Event::UnitKilled { unit, .. } => line(
				Tone::Highlight,
				None,
				format!("✝ {} dies.", self.unit(*unit)),
			),
			Event::DeathReplaced { unit, source, .. } => line(
				Tone::Highlight,
				None,
				if unit == source {
					format!(
						"{} would die; its own ability replaces it.",
						self.unit(*unit)
					)
				} else {
					format!(
						"{} would die; {} replaces it.",
						self.unit(*unit),
						self.unit(*source)
					)
				},
			),
			Event::Healed { unit } => line(
				Tone::Normal,
				None,
				format!("{} is healed.", self.unit(*unit)),
			),
			Event::Shielded { unit } => line(
				Tone::Normal,
				None,
				format!(
					"{}'s next death this turn will be replaced.",
					self.unit(*unit)
				),
			),
			Event::DestinationChosen { source, unit, to } => line(
				Tone::Detail,
				None,
				format!(
					"{} ability will move {} to {}.",
					possessive(&self.card(*source)),
					self.unit(*unit),
					self.location(*to)
				),
			),
			Event::SpellTaken { spell, player } => line(
				Tone::Highlight,
				Some(*player),
				format!("⇄ {player} takes control of {}.", self.card(*spell)),
			),
			Event::Rechosen {
				spell,
				player,
				units,
			} => {
				let names: Vec<String> = units.iter().map(|unit| self.chosen(*unit)).collect();
				line(
					Tone::Normal,
					Some(*player),
					format!(
						"{player} chooses {} for {}.",
						names.join(" and "),
						self.card(*spell)
					),
				)
			}
			Event::Countered {
				object, ability, ..
			} => line(
				Tone::Highlight,
				None,
				if *ability {
					format!(
						"⊘ {} ability is countered.",
						possessive(&self.card(*object))
					)
				} else {
					format!("⊘ {} is countered.", self.card(*object))
				},
			),
			Event::Moved { player, units, to } => {
				let names: Vec<String> = units.iter().map(|unit| self.card(*unit)).collect();
				line(
					Tone::Normal,
					Some(*player),
					format!(
						"{player} moves {} → {}.",
						names.join(", "),
						match to {
							Location::Base(owner) if owner != player => "its base".to_string(),
							to => self.location(*to),
						}
					),
				)
			}
			Event::Recalled { unit } => line(
				Tone::Normal,
				None,
				format!("{} is recalled.", self.unit(*unit)),
			),
			Event::ReturnedToHand { unit, player } => line(
				Tone::Normal,
				Some(*player),
				format!("{} returns to {player}'s hand.", self.unit(*unit)),
			),
			Event::Put {
				object, player, to, ..
			} => line(
				Tone::Normal,
				Some(*player),
				put_text(&self.card(*object), &player.to_string(), *to),
			),
			Event::PutFromHand { player, to } => line(
				Tone::Normal,
				Some(*player),
				match to {
					PutTo::DeckTop => {
						format!("{player} puts a card from their hand on top of their Main Deck.")
					}
					// The top or the bottom is asked next.
					PutTo::DeckTopOrBottom => {
						format!("{player} puts a card from their hand into their Main Deck.")
					}
					_ => format!("{player} recycles a card from their hand."),
				},
			),
			Event::Contested { .. } => None,
			Event::ShowdownStarted { battlefield, .. } => line(
				Tone::Header,
				None,
				format!("Showdown at {}", self.battlefield(*battlefield)),
			),
			Event::CombatStarted {
				attacker, defender, ..
			} => line(
				Tone::Header,
				Some(*attacker),
				format!("Combat: {attacker} attacks {defender}"),
			),
			// Passed, or gone to the next player after a card was played.
			Event::FocusPassed { to, .. } => {
				line(Tone::Detail, Some(*to), format!("Focus goes to {to}."))
			}
			Event::DamageAssigned { .. } => None,
			Event::ShowdownEnded { battlefield } => line(
				Tone::Detail,
				None,
				format!("Fight at BF{} is over.", battlefield + 1),
			),
			Event::ControlChanged {
				battlefield,
				controller: Some(player),
			} => line(
				Tone::Normal,
				Some(*player),
				format!("{player} takes {}.", self.battlefield(*battlefield)),
			),
			Event::ControlChanged {
				battlefield,
				controller: None,
			} => line(
				Tone::Normal,
				None,
				format!("{} is uncontrolled.", self.battlefield(*battlefield)),
			),
			Event::Conquered { .. } => None,
			Event::FinalPointDenied { player } => line(
				Tone::Highlight,
				Some(*player),
				format!("{player} must score every battlefield for the last point: draws instead."),
			),
			Event::ScoreReplaced { player } => line(
				Tone::Highlight,
				Some(*player),
				format!("{player} would score this early: draws instead."),
			),
			Event::TurnEnded { player } => line(
				Tone::Detail,
				Some(*player),
				format!("{player} ends the turn."),
			),
			Event::Conceded { player } => line(
				Tone::Highlight,
				Some(*player),
				format!("{player} concedes."),
			),
			Event::GameWon { player } => line(
				Tone::Highlight,
				Some(*player),
				format!("♛ {player} wins the game!"),
			),
			Event::ManualMove { by, .. } | Event::ManualEdit { by, .. } => line(
				Tone::Detail,
				Some(*by),
				format!("{by} edits the table by hand."),
			),
			// A revealed card is public: named from the event (its object may be hidden again).
			Event::Revealed { by, card, .. } => line(
				Tone::Normal,
				Some(*by),
				format!(
					"{by} reveals {}.",
					self.pool
						.get(card)
						.map_or_else(|| card.0.to_string(), |def| def.name.clone())
				),
			),
			Event::Triggered {
				source,
				controller,
				target,
				later_targets,
				gear,
				..
			} => {
				let names: Vec<String> = target
					.iter()
					.chain(later_targets.iter().flatten())
					.map(|target| self.chosen(*target))
					.collect();
				// An ability its unit has from an Equipment is that card's text.
				let whose = match gear {
					Some(gear) => format!(
						"{} (on {})",
						possessive(&self.card(*gear)),
						self.card(*source)
					),
					None => possessive(&self.card(*source)),
				};
				let on = if names.is_empty() {
					String::new()
				} else {
					format!(" → {}", names.join(", "))
				};
				line(
					Tone::Normal,
					Some(*controller),
					format!("{whose} ability triggers{on}."),
				)
			}
			Event::Activated {
				player,
				source,
				target,
				later_targets,
				..
			} => {
				let names: Vec<String> = target
					.iter()
					.chain(later_targets.iter().flatten())
					.map(|target| self.chosen(*target))
					.collect();
				line(
					Tone::Normal,
					Some(*player),
					if names.is_empty() {
						format!("{player} uses {}.", self.card(*source))
					} else {
						format!(
							"{player} uses {} → {}.",
							self.card(*source),
							names.join(", ")
						)
					},
				)
			}
			Event::Readied { unit } => line(
				Tone::Normal,
				None,
				format!("{} is readied.", self.unit(*unit)),
			),
			Event::Exhausted { unit } => line(
				Tone::Normal,
				None,
				format!("{} is exhausted.", self.unit(*unit)),
			),
			Event::MoveStopped { unit, act } => line(
				Tone::Normal,
				None,
				format!("{} can't {}.", self.unit(*unit), act_text(*act)),
			),
			Event::BecameUnit { object, unit, .. } => line(
				Tone::Normal,
				None,
				if *unit {
					format!("{} becomes a unit gear.", self.unit(*object))
				} else {
					format!("{} is no longer a unit.", self.unit(*object))
				},
			),
			Event::BaseMightSet { unit, might } => line(
				Tone::Normal,
				None,
				format!(
					"{}'s base Might changes this turn: {might} Might.",
					self.unit(*unit)
				),
			),
			Event::DamagePrevented { unit, amount } => line(
				Tone::Normal,
				None,
				format!("{amount} damage to {} is prevented.", self.unit(*unit)),
			),
			Event::Stunned { unit } => line(
				Tone::Normal,
				None,
				format!(
					"{} is stunned (no combat damage this turn).",
					self.unit(*unit)
				),
			),
			// Its cards were just named to everyone.
			Event::Dug { revealed: true, .. } => None,
			Event::Dug {
				player,
				count,
				deck,
				..
			} => line(
				Tone::Detail,
				Some(*player),
				format!(
					"{player} looks at {} of {} Main Deck.",
					top_cards(*count),
					match deck {
						Some(owner) => self.whose(*owner),
						None => "their".into(),
					}
				),
			),
			Event::Predicted { player, count, of } => line(
				Tone::Detail,
				Some(*player),
				format!(
					"{player} looks at {} of {} Main Deck.",
					top_cards(*count),
					of.map_or_else(|| "their".to_string(), |of| format!("{of}'s"))
				),
			),
			Event::Empowered { object } => line(
				Tone::Normal,
				None,
				format!("{} is Empowered.", self.card(*object)),
			),
			Event::ControlTaken { object, player } => line(
				Tone::Normal,
				Some(*player),
				format!("{player} takes control of {}.", self.card(*object)),
			),
			Event::BecameCopy { object, copy } => line(
				Tone::Normal,
				None,
				format!(
					"{} becomes a copy of {}.",
					self.card(*object),
					self.pool
						.get(copy)
						.map_or(copy.0.to_string(), |def| def.name.clone())
				),
			),
			Event::Disempowered { object } => line(
				Tone::Normal,
				None,
				format!("{} is no longer Empowered.", self.card(*object)),
			),
			Event::Equipped { gear, unit } => line(
				Tone::Normal,
				None,
				format!("{} is attached to {}.", self.card(*gear), self.unit(*unit)),
			),
			Event::Detached { gear } => line(
				Tone::Detail,
				None,
				format!("{} detaches.", self.card(*gear)),
			),
			Event::Hid {
				player,
				battlefield,
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} hides a card facedown at {}.",
					self.battlefield(*battlefield)
				),
			),
			Event::FacedownTrashed { battlefield, card } => line(
				Tone::Normal,
				None,
				format!(
					"The facedown card at {} ({}) is trashed: its owner lost the battlefield.",
					self.battlefield(*battlefield),
					self.pool
						.get(card)
						.map_or(card.0.to_string(), |def| def.name.clone())
				),
			),
			Event::RuneRecycled { player, domain } => line(
				Tone::Detail,
				Some(*player),
				format!("{player} recycles {} for power.", rune_text(*domain)),
			),
			Event::RuneReturned { player, domain } => line(
				Tone::Normal,
				Some(*player),
				format!("{player} recycles {}.", rune_text(*domain)),
			),
			Event::PaidUnless { player, energy, .. } => line(
				Tone::Normal,
				Some(*player),
				format!("{player} pays {{{energy}}} to keep their spell."),
			),
			Event::PaidPower { .. } => None,
			Event::LegendAdded { player, object, .. } => line(
				Tone::Normal,
				Some(*player),
				format!("{player} adds the legend {}.", self.card(*object)),
			),
			Event::LegendLeft { player, object, .. } => line(
				Tone::Normal,
				Some(*player),
				format!("{player}'s legend {} leaves.", self.card(*object)),
			),
			Event::TokenPlayed {
				player, object, to, ..
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} plays a {} token → {}.",
					self.card(*object),
					self.location(*to)
				),
			),
			Event::Added {
				player,
				energy,
				power,
				only,
			} => {
				let text = effect_text(&Effect::Add {
					energy: *energy,
					power: power.clone(),
					only: *only,
				});
				line(
					Tone::Detail,
					Some(*player),
					format!("{player} adds {}.", text.trim_start_matches("add ")),
				)
			}
			Event::Discarded { player, object, .. } => line(
				Tone::Normal,
				Some(*player),
				format!("{player} discards {}.", self.card(*object)),
			),
			Event::Recycled {
				player,
				count,
				cards,
				..
			} => line(
				Tone::Detail,
				Some(*player),
				format!(
					"{player} recycles {}.",
					match (cards.as_slice(), count) {
						([], 1) => "a card".to_string(),
						([], count) => format!("{count} cards"),
						([one], _) => named(one),
						([before @ .., last], _) => format!(
							"{} and {}",
							before.iter().map(named).collect::<Vec<_>>().join(", "),
							named(last)
						),
					}
				),
			),
			Event::XpGained {
				player,
				amount,
				total,
			} => line(
				Tone::Normal,
				Some(*player),
				format!("{player} gains {amount} XP → {total}."),
			),
			Event::XpSpent {
				player,
				amount,
				total,
			} => line(
				Tone::Normal,
				Some(*player),
				format!("{player} spends {amount} XP → {total}."),
			),
			Event::Buffed {
				unit,
				amount,
				until,
			} => line(
				Tone::Normal,
				None,
				format!(
					"{} gets +{amount} Might{}.",
					self.unit(*unit),
					until_text(*until)
				),
			),
			Event::BuffGiven { unit } => line(
				Tone::Normal,
				None,
				format!("{} is buffed (+1 Might).", self.unit(*unit)),
			),
			Event::BuffSpent { unit } => line(
				Tone::Normal,
				None,
				format!("{}'s buff is spent.", self.unit(*unit)),
			),
			Event::KeywordsGiven {
				unit,
				keywords,
				prohibitions,
				until,
			} => {
				let unit = self.unit(*unit);
				let until = until_text(*until);
				let cant = prohibitions
					.iter()
					.map(|act| act_text(*act))
					.collect::<Vec<_>>()
					.join(", ");
				line(
					Tone::Normal,
					None,
					match (keywords.is_empty(), prohibitions.is_empty()) {
						(false, true) => format!("{unit} gets {}{until}.", keyword_list(keywords)),
						(false, false) => format!(
							"{unit} gets {}{until}: it can't {cant}.",
							keyword_list(keywords)
						),
						(true, false) => format!("{unit} can't {cant}{until}."),
						(true, true) => format!("{unit} gets an ability{until}."),
					},
				)
			}
			Event::Promised {
				player,
				unit,
				effect,
			} => {
				let about = About {
					it: unit.map(|unit| self.unit(unit)),
					..About::default()
				};
				let text = effect_text_about(effect, &about);
				let text = match text.strip_prefix("your ") {
					Some(rest) => format!("{player}'s {rest}"),
					None => super::names::capitalized(text),
				};
				line(Tone::Normal, None, format!("{text}."))
			}
			Event::NotScored {
				player,
				battlefield,
			} => line(
				Tone::Normal,
				Some(*player),
				format!(
					"{player} can't score at {}.",
					self.battlefield(*battlefield)
				),
			),
			Event::MightsSwapped {
				first,
				second,
				first_might,
				second_might,
			} => line(
				Tone::Normal,
				None,
				format!(
					"{} and {} swap Mights this turn ({first_might} and {second_might}).",
					self.unit(*first),
					self.unit(*second)
				),
			),
			Event::Weakened {
				unit, amount: 0, ..
			} => line(
				Tone::Normal,
				None,
				format!("{} has no Might to lose.", self.unit(*unit)),
			),
			Event::Weakened {
				unit,
				amount,
				until,
			} => line(
				Tone::Normal,
				None,
				format!(
					"{} gets -{amount} Might{}.",
					self.unit(*unit),
					until_text(*until)
				),
			),
			Event::ModeChosen {
				source, effect, by, ..
			} => {
				let controller = self.state.object(*source).controller;
				let player = by.unwrap_or(controller);
				line(
					Tone::Detail,
					Some(player),
					format!(
						"{}: {player} picks \"{}\".",
						self.card(*source),
						if player == controller {
							effect_text_about(
								effect,
								&About {
									names: self.names_in(effect),
									..About::default()
								},
							)
						} else {
							self.picked(effect, player, controller)
						}
					),
				)
			}
			Event::AbilityDeclined { source, .. } => line(
				Tone::Detail,
				Some(self.state.object(*source).controller),
				format!("{} ability is not used.", possessive(&self.card(*source))),
			),
			Event::TriggerSkipped { source, .. } => line(
				Tone::Detail,
				None,
				format!("{} ability has no target.", possessive(&self.card(*source))),
			),
			Event::Shuffled { .. }
			| Event::PhaseEntered { .. }
			| Event::ReadiedAll { .. }
			| Event::RunePoolsEmptied
			| Event::UnitsHealed => None,
		}
	}

	/// Whether a spell sends its target to the place chosen for it.
	fn moves_target(&self, spell: ObjectId) -> bool {
		self.pool
			.get(&self.state.object(spell).card)
			.and_then(|def| def.effect.as_ref())
			.is_none_or(Effect::chooses_destination)
	}

	/// Whether a card played from the trash for its cost there was played for its [Flow]
	/// (one that was given it has none printed).
	fn flows(&self, card: ObjectId) -> bool {
		self.pool
			.get(&self.state.object(card).card)
			.is_none_or(|def| {
				def.flow_if.is_none() && (def.flow.is_some() || def.trash_triggers.is_empty())
			})
	}

	/// What the repeats of a spell chose: ", repeated on Tilly [P1] and Mira [P2]".
	fn repeated(&self, repeated: bool, targets: &[Vec<ObjectId>]) -> String {
		if !repeated {
			return String::new();
		}
		let each: Vec<String> = targets
			.iter()
			.filter(|chosen| !chosen.is_empty())
			.map(|chosen| {
				let names: Vec<String> = chosen.iter().map(|id| self.chosen(*id)).collect();
				format!("on {}", names.join(" and "))
			})
			.collect();
		match each.is_empty() {
			true => ", repeated".into(),
			false => format!(", repeated {}", each.join(", then ")),
		}
	}

	/// Which of its targets a spell sends to the place chosen for it, and whose base that is:
	/// "it" for its only one, "them" for several of one instruction, else that one's name.
	fn sent(
		&self,
		spell: ObjectId,
		target: ObjectId,
		later: &[Option<ObjectId>],
	) -> (String, &'static str) {
		if later.iter().all(Option::is_none) {
			return ("it".into(), "its");
		}
		let effect = self
			.pool
			.get(&self.state.object(spell).card)
			.and_then(|def| def.effect.as_ref());
		let slots = effect.map(Effect::slots).unwrap_or_default();
		let at = effect
			.and_then(|effect| effect.destination_slots().first().copied())
			.unwrap_or(0);
		if slots.get(at).is_some_and(|slot| slot.group) {
			return ("them".into(), "their");
		}
		let moved = match at {
			0 => target,
			at => later.get(at - 1).copied().flatten().unwrap_or(target),
		};
		(self.card(moved), "its")
	}

	/// Something an ability or a spell chose: a battlefield by its number, else a card with its
	/// controller.
	fn chosen(&self, id: ObjectId) -> String {
		self.state
			.battlefields
			.iter()
			.position(|battlefield| battlefield.object == id)
			.map_or_else(|| self.unit(id), |index| self.battlefield(index as u8))
	}

	/// "your", "the opponent's", or "P2's" to a viewer who is no player.
	fn whose(&self, player: PlayerId) -> String {
		match self.viewer {
			Viewer::Player(viewer) if viewer == player => "your".into(),
			Viewer::Player(_) => "the opponent's".into(),
			_ => format!("{player}'s"),
		}
	}
}

/// Where a spell in a trash was cast from, and whether by [Flow].
fn trash_text(flow: bool, from_trash: bool) -> &'static str {
	match (flow, from_trash) {
		(true, _) => " (Flow, from the trash)",
		(_, true) => " (from the trash)",
		_ => "",
	}
}

/// "Mira's", "`sfd-166-221`'".
fn possessive(name: &str) -> String {
	// A plural ("`sfd-166-221`'"), not a name that only ends so ("Chem-Baroness's").
	let single = ["ss", "us", "is"].iter().any(|end| name.ends_with(end));
	match name.ends_with('s') && !single {
		true => format!("{name}'"),
		false => format!("{name}'s"),
	}
}

/// "the top card", "the top 3 cards".
fn top_cards(count: u32) -> String {
	match count {
		1 => "the top card".into(),
		count => format!("the top {count} cards"),
	}
}

/// " this turn", " this combat", or nothing for what has no end.
fn until_text(until: Until) -> &'static str {
	match until {
		Until::Turn => " this turn",
		Until::Combat => " this combat",
		Until::Lasting => "",
	}
}

/// What a prohibition forbids, after "it can't" (rules: prohibition).
pub(super) fn act_text(act: crate::cards::Act) -> &'static str {
	use crate::cards::Act;
	match act {
		Act::BeChosen => "be chosen by enemy spells and abilities",
		Act::BeCountered => "be countered",
		Act::BeDealtDamage => "be dealt damage",
		Act::DealCombatDamage => "deal combat damage",
		Act::Move => "move",
		Act::MoveToBase => "move to base",
		Act::PlayUnits => "be played",
		Act::PlayNamed => "be played by that name",
		Act::BePlayed => "be played",
		Act::ChannelMore => "channel more than 1 rune",
		Act::ReadyInAwaken => "ready during the Awaken Phase",
		Act::BeReadied => "be readied",
		Act::BeReadiedByEffect => "be readied by spells and abilities",
		Act::PlayToBattlefield => "be played to a battlefield",
		Act::BeMovedByEnemy => "be moved by enemy spells and abilities",
		Act::Score => "score",
		Act::RevealHidden => "be revealed",
		Act::TriggerTemporary => "trigger",
	}
}

/// "a Fury rune", "an Order rune".
pub(super) fn rune_text(domain: Domain) -> String {
	let article = if domain == Domain::Order { "an" } else { "a" };
	format!("{article} {domain:?} rune")
}

/// Where a card was put, as a log line: only the bottom of a Main Deck is "recycled".
pub(super) fn put_text(card: &str, player: &str, to: PutTo) -> String {
	match to {
		PutTo::Hand => format!("{card} returns to {player}'s hand."),
		PutTo::Base => format!("{card} returns to {player}'s base."),
		PutTo::Trash => format!("{card} goes to {player}'s trash."),
		PutTo::Banishment | PutTo::BanishmentKept => format!("{card} is banished."),
		PutTo::DeckTop => format!("{card} goes on top of {player}'s Main Deck."),
		// The top or the bottom is asked next.
		PutTo::DeckTopOrBottom => format!("{card} goes to {player}'s Main Deck."),
		PutTo::DeckBottom => format!("{card} is recycled."),
		PutTo::ChampionZone => format!("{card} returns to {player}'s Champion Zone."),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::decision::Decision;
	use crate::setup::{DeckList, GameSetup, TestOverrides};
	use crate::state::Mode;
	use crate::view::redact_event;
	use arbiter_x_kernel::Policy;
	use std::sync::Arc;

	const P1: PlayerId = PlayerId(0);
	const P2: PlayerId = PlayerId(1);

	/// A game with P1's `base`, whose own turn it is, and a unit of P2's.
	fn game(base: &[&str]) -> crate::Game {
		let deck = DeckList {
			sideboard: Vec::new(),
			extra_legends: Vec::new(),
			legend: CardId::new("test:legend"),
			champion: CardId::new("test:champion"),
			main_deck: vec![CardId::new("test:filler-unit"); 39],
			rune_deck: vec![CardId::new("test:rune-fury"); 12],
			battlefields: (1..=3)
				.map(|index| CardId::new(format!("test:battlefield-{index}")))
				.collect(),
		};
		let overrides = TestOverrides {
			first_player: Some(P1),
			skip_mulligan: true,
			skip_deck_validation: true,
			base: [
				(P1, base.iter().map(|card| CardId::new(*card)).collect()),
				(P2, vec![CardId::new("test:unit-3")]),
			]
			.into(),
			..Default::default()
		};
		let setup = GameSetup {
			ask_single: Vec::new(),
			mode: Mode::Duel,
			decks: vec![deck.clone(), deck],
			overrides,
		};
		crate::new_game(setup, Arc::new(CardPool::test_pool()), 1, Policy::solo())
			.expect("a valid setup")
	}

	fn unit_of(game: &crate::Game, player: PlayerId, card: &str) -> ObjectId {
		*game
			.state()
			.player(player)
			.base
			.iter()
			.find(|id| game.state().object(**id).card.0.as_ref() == card)
			.expect("in the base")
	}

	/// What P1 reads of an event.
	fn said(game: &crate::Game, event: &Event) -> String {
		let pool = CardPool::test_pool();
		let viewer = Viewer::Player(P1);
		Narrator::new(&pool, game.state(), viewer)
			.event(&redact_event(event, viewer))
			.expect("a line")
			.text
	}

	/// Only a card with a Flow cost is said to be played for one.
	#[test]
	fn a_card_in_the_trash_says_how_it_is_played() {
		let game = game(&[]);
		let mut state = game.state().clone();
		let card = state.player(P1).hand[0];
		let source = |state: &GameState| {
			Narrator::new(&CardPool::test_pool(), state, Viewer::Player(P1)).play_source(card)
		};
		assert_eq!(source(&state), "");
		state.object_mut(card).zone = Zone::Trash(P1);
		assert_eq!(source(&state), " (from your trash)");
		state.object_mut(card).card = CardId::new("test:echo");
		assert_eq!(source(&state), " (Flow, from your trash)");
	}

	#[test]
	fn what_is_given_says_how_long_it_lasts() {
		let game = game(&["test:unit-1"]);
		let unit = unit_of(&game, P1, "test:unit-1");
		let given = |keywords: &[&str], prohibitions: Vec<crate::cards::Act>, until: Until| {
			said(
				&game,
				&Event::KeywordsGiven {
					unit,
					keywords: keywords.iter().map(|word| (*word).to_string()).collect(),
					prohibitions,
					until,
				},
			)
		};
		let temporary = given(&["temporary"], Vec::new(), Until::Lasting);
		assert!(temporary.ends_with("gets [Temporary]."), "{temporary}");
		let shield = given(&["shield:2"], Vec::new(), Until::Combat);
		assert!(shield.ends_with("gets [Shield 2] this combat."), "{shield}");
		let shroud = given(&[], vec![crate::cards::Act::BeChosen], Until::Turn);
		assert!(
			shroud.ends_with(" can't be chosen by enemy spells and abilities this turn."),
			"{shroud}"
		);
	}

	#[test]
	fn a_plural_name_takes_an_apostrophe_alone() {
		assert_eq!(possessive("Call the Guards"), "Call the Guards'");
		assert_eq!(possessive("Chem-Baroness"), "Chem-Baroness's");
		assert_eq!(possessive("Corvin"), "Corvin's");
		assert_eq!(possessive("Selka"), "Selka's");
	}

	#[test]
	fn what_an_effect_did_to_a_unit_is_said() {
		let game = game(&["test:unit-1"]);
		let unit = unit_of(&game, P1, "test:unit-1");
		let ends = |event: Event, end: &str| {
			let text = said(&game, &event);
			assert!(text.ends_with(end), "{text}");
		};
		ends(Event::Exhausted { unit }, " is exhausted.");
		ends(
			Event::MoveStopped {
				unit,
				act: crate::cards::Act::BeMovedByEnemy,
			},
			" can't be moved by enemy spells and abilities.",
		);
		ends(
			Event::Weakened {
				unit,
				amount: 0,
				until: Until::Turn,
			},
			" has no Might to lose.",
		);
	}

	/// What a repeat chose is named after what the spell chose first.
	#[test]
	fn a_repeat_says_what_it_chose() {
		let game = game(&["test:unit-1", "test:unit-3"]);
		let [first, second] = ["test:unit-1", "test:unit-3"].map(|card| unit_of(&game, P1, card));
		let name = |id: ObjectId| {
			let card = &game.state().object(id).card;
			CardPool::test_pool().get(card).unwrap().name.clone()
		};
		let repeated = Narrator::new(&CardPool::test_pool(), game.state(), Viewer::Player(P1))
			.repeated(true, &[vec![second]]);
		assert!(repeated.contains("repeated on"), "{repeated}");
		assert!(repeated.contains(&name(second)), "{repeated}");
		assert!(!repeated.contains(&name(first)), "{repeated}");
	}

	/// A legend added is named in the log, not by its card's id.
	#[test]
	fn a_legend_picked_has_its_name() {
		let game = game(&["test:unit-1"]);
		let source = unit_of(&game, P1, "test:unit-1");
		let legend = CardId::new("test:legend");
		let picked = said(
			&game,
			&Event::ModeChosen {
				source,
				card: game.state().object(source).card.clone(),
				mode: 0,
				effect: Box::new(Effect::AddLegend {
					card: legend.clone(),
				}),
				by: None,
			},
		);
		let name = CardPool::test_pool().get(&legend).unwrap().name.clone();
		assert!(
			picked.contains(&format!("add the legend {name} to")),
			"{picked}"
		);
	}

	#[test]
	fn a_move_names_who_made_it_and_whose_base_it_is() {
		let game = game(&["test:unit-1"]);
		let theirs = unit_of(&game, P2, "test:unit-3");
		let moved = said(
			&game,
			&Event::Moved {
				player: P1,
				units: vec![theirs],
				to: Location::Base(P2),
			},
		);
		assert!(moved.starts_with("P1 moves "), "{moved}");
		assert!(moved.ends_with(" → its base."), "{moved}");
	}

	#[test]
	fn a_battlefield_chosen_is_not_named_by_its_controller() {
		let game = game(&["test:unit-1"]);
		let place = game.state().battlefields[1].object;
		let source = unit_of(&game, P1, "test:unit-1");
		let text = said(
			&game,
			&Event::Triggered {
				source,
				card: game.state().object(source).card.clone(),
				controller: P1,
				target: Some(place),
				later_targets: Vec::new(),
				gear: None,
			},
		);
		assert!(text.contains("→ BF2 "), "{text}");
		assert!(!text.contains("[P"), "{text}");
	}

	#[test]
	fn cards_looked_at_are_counted_and_named_to_who_saw_them() {
		let game = game(&[]);
		let looked = |count, of| {
			let player = P1;
			said(&game, &Event::Predicted { player, count, of })
		};
		let predicted = |count| looked(count, None);
		let theirs = looked(1, Some(P2));
		assert_eq!(theirs, "P1 looks at the top card of P2's Main Deck.");
		assert_eq!(predicted(1), "P1 looks at the top card of their Main Deck.");
		assert_eq!(
			predicted(3),
			"P1 looks at the top 3 cards of their Main Deck."
		);
		let dug = Event::Dug {
			player: P1,
			count: 1,
			looked: Vec::new(),
			deck: Some(P2),
			revealed: false,
		};
		assert_eq!(
			said(&game, &dug),
			"P1 looks at the top card of the opponent's Main Deck."
		);
		let recycled = |player, public| {
			let cards = vec![CardId::new("test:unit-1"), CardId::new("test:unit-3")];
			said(
				&game,
				&Event::Recycled {
					player,
					count: 2,
					cards,
					public,
				},
			)
		};
		let name = |card: &str| {
			CardPool::test_pool()
				.get(&CardId::new(card))
				.expect("a test card")
				.name
				.clone()
		};
		let both = format!("{} and {}", name("test:unit-1"), name("test:unit-3"));
		assert_eq!(recycled(P1, false), format!("P1 recycles {both}."));
		assert_eq!(recycled(P2, false), "P2 recycles 2 cards.");
		assert_eq!(recycled(P2, true), format!("P2 recycles {both}."));
	}

	#[test]
	fn what_was_added_and_picked_is_said() {
		let game = game(&["test:unit-1"]);
		let added = said(
			&game,
			&Event::Added {
				player: P1,
				energy: 2,
				power: Vec::new(),
				only: Some(crate::cards::AddOnly::Spells),
			},
		);
		assert_eq!(added, "P1 adds {2} (only to play spells).");
		let source = unit_of(&game, P1, "test:unit-1");
		let card = game.state().object(source).card.clone();
		let picked = said(
			&game,
			&Event::ModeChosen {
				source,
				card,
				mode: 1,
				effect: Box::new(Effect::Draw { count: 1 }),
				by: Some(P2),
			},
		);
		assert!(picked.contains(": P2 picks \"you draw "), "{picked}");
	}

	#[test]
	fn doing_nothing_is_not_a_target_gone() {
		let game = game(&["test:unit-1"]);
		let object = unit_of(&game, P1, "test:unit-1");
		let resolved = |target_gone| {
			said(
				&game,
				&Event::Resolved {
					object,
					card: game.state().object(object).card.clone(),
					ignored: true,
					target_gone,
				},
			)
		};
		assert!(resolved(true).ends_with("fizzles (target gone)."));
		assert!(resolved(false).ends_with("has no effect."));
	}

	#[test]
	fn deflect_given_by_an_aura_is_counted() {
		let game = game(&["test:curator", "test:relic", "test:warden", "test:unit-1"]);
		let added = |player, card: &str, target| {
			crate::deflect_added(
				&CardPool::test_pool(),
				game.state(),
				player,
				&CardId::new(card),
				unit_of(&game, P1, target),
			)
		};
		assert_eq!(added(P2, "test:strike", "test:warden"), 1);
		// "Your gear have [Deflect]."
		assert_eq!(added(P2, "test:strike", "test:relic"), 1);
		assert_eq!(added(P2, "test:strike", "test:unit-1"), 0);
		assert_eq!(added(P1, "test:strike", "test:relic"), 0);
		// "Ignore [Deflect] while paying this spell's cost."
		assert_eq!(added(P2, "test:pierce", "test:warden"), 0);
	}

	/// The rows of a card's menu, for P1 in their Main Phase.
	fn rows(card: &str) -> Vec<crate::AbilityLine> {
		let game = game(&[card]);
		crate::ability_lines(
			&CardPool::test_pool(),
			game.state(),
			P1,
			unit_of(&game, P1, card),
			&Decision::MainAction,
			&game.legal_choices(P1),
		)
	}

	#[test]
	fn an_ability_row_has_its_cost_now() {
		// Two runes channeled: "{6}. This ability costs {1} less for each rune you control."
		let rows = rows("test:rune-sage");
		assert!(rows[0].text.starts_with("{4}"), "{}", rows[0].text);
	}

	#[test]
	fn an_ability_row_says_the_condition_that_does_not_hold() {
		let rows = rows("test:lookout");
		let row = rows
			.iter()
			.find(|row| row.unmet.is_some())
			.expect("a condition");
		assert_eq!(row.why, Some(crate::WhyNotUse::Condition));
	}
}
