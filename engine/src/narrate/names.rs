//! The narrator: cards, places, choices and play questions as one viewer sees them.

use super::*;

impl<'a> Narrator<'a> {
	pub fn new(pool: &'a CardPool, state: &'a GameState, viewer: Viewer) -> Self {
		Narrator {
			pool,
			state,
			viewer,
		}
	}

	/// Card name of an object, or "a card" if the viewer can't see it.
	pub fn card(&self, id: ObjectId) -> String {
		let Some(object) = self.state.objects.get(id.0 as usize) else {
			return "?".into();
		};
		// Objects that left play were public when the event happened (hidden moves are redacted).
		if object.zone != Zone::Gone && !can_see(self.viewer, object) {
			return "a card".into();
		}
		self.pool
			.get(&object.card)
			.map(|card| card.name.clone())
			.unwrap_or_else(|| object.card.0.to_string())
	}

	/// What is known of the effect asked about now: what "it" and "here" are, the trash its
	/// card is in, the player it chose.
	pub fn about(&self) -> About {
		// The source, what "it" is, whether that is the effect's own first target, "here", and
		// whether a player was chosen.
		let of_item = |item: &ChainItem, chosen: bool| {
			let moved = item.later_targets.last().copied().flatten();
			(
				item.card,
				item.target.or(moved),
				chosen && item.target.is_some(),
				item.here,
				item.chosen_player.is_some(),
			)
		};
		let (source, it, chosen, here, player) = match &self.state.prompt {
			Some(Prompt::UseAbility(trigger) | Prompt::Target(trigger) | Prompt::Mode(trigger)) => {
				let first = trigger.targets.first().copied().flatten();
				(
					trigger.source,
					first.or(trigger.it),
					first.is_some(),
					trigger.here,
					trigger.chosen_player.is_some(),
				)
			}
			Some(Prompt::PayOr { item, .. }) => of_item(item, true),
			Some(Prompt::Pick(picking)) => of_item(&picking.item, true),
			Some(Prompt::Resolve(resolving)) => of_item(&resolving.item, false),
			Some(Prompt::Play(draft)) => {
				let first = draft.targets.first().copied().flatten();
				(
					draft.card,
					first,
					first.is_some(),
					None,
					draft.chosen_player.is_some(),
				)
			}
			_ => match &self.state.resume {
				Some(resume) => of_item(&resume.item, false),
				None => return About::default(),
			},
		};
		let resolving = !matches!(
			self.state.prompt,
			Some(Prompt::UseAbility(_) | Prompt::Target(_) | Prompt::Mode(_) | Prompt::Play(_))
		);
		let object = |id: ObjectId| self.state.objects.get(id.0 as usize);
		let field = |id: ObjectId| {
			self.state
				.battlefields
				.iter()
				.position(|battlefield| battlefield.object == id)
		};
		let name = |id: ObjectId| match field(id) {
			Some(index) => Some(self.battlefield(index as u8)),
			None => Some(self.card(id)).filter(|name| name != "a card"),
		};
		let there = match self.location_of(source) {
			Some(Location::Battlefield(index)) => Some(index),
			_ => field(source).map(|index| index as u8),
		};
		let banished = self
			.state
			.objects
			.iter()
			.filter(|object| {
				object.banished_with == Some(source) && matches!(object.zone, Zone::Banishment(_))
			})
			.count();
		// What it banished and may play later (`PutTo::BanishmentKept`).
		let kept: Vec<ObjectId> = self
			.state
			.objects
			.iter()
			.filter(|object| {
				object.chosen_by == Some(source) && matches!(object.zone, Zone::Banishment(_))
			})
			.map(|object| object.id)
			.collect();
		About {
			it: it.and_then(name),
			chosen,
			// A legend's "that battlefield" is where the card played is.
			here: here
				.or_else(
					|| match self.location_of(it.filter(|_| there.is_none())?)? {
						Location::Battlefield(index) => Some(index),
						Location::Base(_) => None,
					},
				)
				.filter(|here| there != Some(*here))
				.map(|here| self.battlefield(here)),
			trash: match object(source).map(|object| object.zone) {
				Some(Zone::Trash(player)) if self.viewer == Viewer::Player(player) => {
					Some("your trash")
				}
				Some(Zone::Trash(_)) => Some("the trash"),
				_ => None,
			},
			equipment: it
				.and_then(object)
				.is_some_and(|object| object.attached_to.is_some()),
			thing: self.card_type(source) == Some(CardType::Gear),
			player,
			shown: player && resolving,
			units: !kept.is_empty()
				&& kept
					.iter()
					.all(|card| self.card_type(*card) == Some(CardType::Unit)),
			banished: Some(banished),
			excess: object(source)
				.map(|object| self.state.player(object.controller).this_turn.excess_damage)
				.filter(|excess| *excess > 0),
			names: Vec::new(),
			before: Vec::new(),
		}
	}

	/// An effect in words, with the names of what it is about: "ready Bram".
	pub fn effect(&self, effect: &Effect) -> String {
		self.effect_about(effect, self.about())
	}

	/// `effect`, with what is already known of it.
	fn effect_about(&self, effect: &Effect, mut about: About) -> String {
		// The battlefield replaced is the one of the ability.
		let replaces = effect
			.parts()
			.iter()
			.any(|part| matches!(part, Effect::ReplaceBattlefield { .. }));
		if replaces
			&& about.it.is_none()
			&& let Some(Prompt::UseAbility(trigger)) = &self.state.prompt
		{
			about.it = trigger.here.map(|here| self.battlefield(here));
		}
		about.names.extend(self.names_in(effect));
		effect_text_about(effect, &about)
	}

	/// The names of the cards an effect holds by their id.
	pub(super) fn names_in(&self, effect: &Effect) -> Vec<(CardId, String)> {
		let held = effect.parts().into_iter().filter_map(|part| match part {
			Effect::AddLegend { card }
			| Effect::ReplaceBattlefield {
				with: Some(card), ..
			} => Some(card),
			_ => None,
		});
		held.filter_map(|card| Some((card.clone(), self.pool.get(card)?.name.clone())))
			.collect()
	}

	/// The instructions left once the question asked now is answered, in words.
	fn after(&self) -> Option<String> {
		let resume = self.state.resume.as_ref()?;
		if resume.steps.is_empty() || !resume.players.is_empty() {
			return None;
		}
		let left = Effect::Then {
			steps: resume.steps.clone(),
		};
		Some(self.effect(&left)).filter(|text| !text.is_empty())
	}

	/// The question of a discard: "Discard 1, then draw a card".
	pub fn discard_question(&self, count: u32) -> String {
		match self.after() {
			Some(after) => format!("discard {count}, then {after}"),
			None => format!("discard {count}"),
		}
	}

	/// The question of a target chosen as its effect resolves.
	pub fn resolving_question(&self, effect: &Effect) -> String {
		if let Some(open) = crate::timing::open_token_instead(self.pool, self.state) {
			let place = open
				.place
				.map_or_else(String::new, |place| format!(" to {}", self.location(place)));
			return format!(
				"play {}{place} instead of {}",
				self.token_words(&open.instead, open.count),
				self.token_words(&open.token, open.count)
			);
		}
		let text = self.effect(effect);
		let Some(Prompt::Resolve(resolving)) = &self.state.prompt else {
			return text;
		};
		let (steps, left) = self.times_left(effect);
		let count = |done: usize| match done + 1 + left {
			1 => String::new(),
			total => format!(", {}/{total}", done + 1),
		};
		let item = &resolving.item;
		let objects = &self.state.objects;
		match effect {
			// "Each player chooses 2 units, …. Recycle the rest."
			Effect::Spare { target } => {
				let kept = objects.iter().filter(|object| {
					object.chosen_by == Some(item.card)
						&& object.controller == item.controller
						&& self.kept_as(object.id, target.what)
				});
				let count = count(kept.count());
				let rest = steps.iter().find_map(|step| match step {
					Effect::TheRest { recycle: true } => Some(": the rest are recycled"),
					Effect::TheRest { recycle: false } => Some(": the rest are killed"),
					_ => None,
				});
				format!("{text}{count}{}", rest.unwrap_or_default())
			}
			// "Banish that many units you control, then for each, its owner plays it."
			Effect::Put {
				to: PutTo::BanishmentKept,
				..
			} => {
				let gone = objects.iter().filter(|object| {
					object.chosen_by == Some(item.card)
						&& matches!(object.zone, Zone::Banishment(_))
				});
				let count = count(gone.count());
				let then = steps
					.last()
					.filter(|step| matches!(step, Effect::Each { .. }))
					.map_or_else(String::new, |step| {
						let then = effect_text(step);
						if count.is_empty() {
							format!(", then {}", then.replacen("each one's", "its", 1))
						} else {
							format!(", then {then}")
						}
					});
				format!("{text}{count}{then}")
			}
			_ => text,
		}
	}

	/// The steps that wait for the target asked now, and how many more times the same one is
	/// asked of the same player.
	fn times_left(&self, effect: &Effect) -> (&[Effect], usize) {
		fn inner(step: &Effect) -> &Effect {
			match step {
				Effect::EachPlayer { effect, .. } | Effect::ChooseOnResolve { effect } => {
					inner(effect)
				}
				step => step,
			}
		}
		let Some(resume) = &self.state.resume else {
			return (&[], 0);
		};
		// The other players' turn at this one comes first.
		let steps =
			&resume.steps[usize::from(!resume.players.is_empty()).min(resume.steps.len())..];
		let left = match steps.first() {
			Some(Effect::Times {
				count: Amount::Fixed(left),
				effect: step,
			}) if inner(step) == effect => *left as usize,
			_ => 0,
		};
		(steps, left)
	}

	/// Whether a card kept from "the rest" was kept as one of `what`.
	fn kept_as(&self, id: ObjectId, what: Chooses) -> bool {
		let hand = matches!(self.state.object(id).zone, Zone::Hand(_));
		match what {
			Chooses::Card => hand,
			Chooses::Unit => !hand && self.card_type(id) == Some(CardType::Unit),
			Chooses::Gear => !hand && self.card_type(id) == Some(CardType::Gear),
			_ => !hand && self.card_type(id) == Some(CardType::Rune),
		}
	}

	/// "a 3 Might Mech unit token", "2 Sand Soldier unit tokens".
	fn token_words(&self, card: &CardId, count: u32) -> String {
		let def = self.pool.get(card);
		let name = def.map_or("", |def| def.name.as_str());
		let might = def
			.and_then(|def| def.might)
			.map_or_else(String::new, |might| format!("{might} Might "));
		match count {
			1 => format!("a {might}{name} unit token"),
			count => format!("{count} {might}{name} unit tokens"),
		}
	}

	/// The answer that leaves out the target asked as an effect resolves, when it is a choice
	/// of its own: "Play the Sand Soldier".
	pub fn skip_words(&self) -> Option<String> {
		let open = crate::timing::open_token_instead(self.pool, self.state)?;
		Some(format!(
			"Play {}",
			self.token_words(&open.token, open.count)
		))
	}

	/// ": ready a gear" after the name of a card with several activated abilities, so two of
	/// them never read alike.
	fn which_ability(&self, source: ObjectId, index: u8) -> String {
		let abilities = crate::timing::activated_abilities(self.pool, self.state, source);
		match abilities.get(index as usize) {
			Some(ability) if abilities.len() > 1 => {
				let said = |text: String| match self.card_type(source) {
					Some(card_type) => said_by(card_type, &text),
					None => text,
				};
				// An ability that takes its own card says so.
				let effect = effect_text(&ability.effect);
				let effect = match (ability.kill_self, ability.banish_self) {
					(true, _) => paid_for("kill this", &effect),
					(_, true) => paid_for("banish this", &effect),
					_ => effect,
				};
				// Two costs of one effect ("Equip: [Rainbow] or exhaust a friendly unit").
				let alike = abilities
					.iter()
					.filter(|other| other.effect == ability.effect)
					.count()
					> 1;
				if alike {
					let domains = self
						.pool
						.get(&self.state.object(source).card)
						.map_or(&[][..], |def| &def.domains);
					format!(": {}", said(ability_text(ability, domains)))
				} else {
					format!(": {}", said(effect))
				}
			}
			_ => String::new(),
		}
	}

	/// "Soldier [P2]".
	pub fn unit(&self, id: ObjectId) -> String {
		let controller = self
			.state
			.objects
			.get(id.0 as usize)
			.map(|object| object.controller);
		match controller {
			Some(controller) => format!("{} [{controller}]", self.card(id)),
			None => self.card(id),
		}
	}

	/// "BF1 Windy Pass".
	pub fn battlefield(&self, index: u8) -> String {
		let name = self
			.state
			.battlefields
			.get(index as usize)
			.map(|battlefield| self.card(battlefield.object))
			.unwrap_or_default();
		format!("BF{} {name}", index + 1)
	}

	/// "your base", "P2's base", or a battlefield.
	pub fn location(&self, location: Location) -> String {
		match location {
			Location::Base(player) if self.viewer == Viewer::Player(player) => "your base".into(),
			Location::Base(player) => format!("{player}'s base"),
			Location::Battlefield(index) => self.battlefield(index),
		}
	}

	/// Where a card is: an attached gear is where its unit is.
	fn location_of(&self, id: ObjectId) -> Option<Location> {
		let object = self.state.objects.get(id.0 as usize)?;
		match object.attached_to {
			Some(unit) => self.state.objects.get(unit.0 as usize)?.zone.location(),
			None => object.zone.location(),
		}
	}

	/// Where a unit currently is.
	pub fn place_of(&self, id: ObjectId) -> String {
		if self
			.state
			.objects
			.get(id.0 as usize)
			.is_some_and(|object| object.zone == Zone::Chain)
		{
			return "on the chain".into();
		}
		match self
			.state
			.objects
			.get(id.0 as usize)
			.and_then(|object| object.zone.location())
		{
			Some(location) => self.location(location),
			None => "off the board".into(),
		}
	}

	/// Where a target is, to follow its name: " at BF1 …" on the board, " on Ada at BF1 …" for
	/// an attached gear, " on the chain", " in the trash", " in hand", " (banished)"; nothing for one that is nowhere a player
	/// would name.
	fn whereabouts(&self, id: ObjectId) -> String {
		let Some(object) = self.state.objects.get(id.0 as usize) else {
			return String::new();
		};
		match object.zone {
			Zone::Chain => " on the chain".into(),
			Zone::Trash(_) => " in the trash".into(),
			Zone::Hand(_) => " in hand".into(),
			Zone::Banishment(_) => " (banished)".into(),
			_ => self.location_of(id).map_or_else(String::new, |location| {
				let on = object
					.attached_to
					.map_or_else(String::new, |unit| format!(" on {}", self.card(unit)));
				format!("{on} at {}", self.location(location))
			}),
		}
	}

	/// "Ada at your base": a card that is aimed at, with where it is.
	pub fn target(&self, id: ObjectId) -> String {
		format!("{}{}", self.card(id), self.whereabouts(id))
	}

	/// What tells a waiting trigger from the others of the same card: what it is about, what it
	/// does, where its source is, else its number.
	fn which_trigger(&self, source: ObjectId, nth: u8) -> String {
		let waiting = &self.state.pending_triggers;
		let mine: Vec<_> = waiting
			.iter()
			.filter(|trigger| trigger.source == source)
			.collect();
		let nth = usize::from(nth);
		if mine.len() > 1 {
			let about = |at: usize| mine.get(at).and_then(|trigger| trigger.it);
			let same = (0..mine.len()).any(|other| other != nth && about(other) == about(nth));
			return match about(nth).filter(|it| *it != source && !same) {
				Some(it) => format!(" for {}", self.unit(it)),
				None => {
					let says = |at: usize| {
						mine.get(at).map(|trigger| {
							let text = effect_text(&trigger.effect);
							self.card_type(source)
								.map_or_else(|| text.clone(), |kind| said_by(kind, &text))
						})
					};
					let alike =
						(0..mine.len()).any(|other| other != nth && says(other) == says(nth));
					match says(nth).filter(|text| !text.is_empty() && !alike) {
						Some(text) => format!(" ({text})"),
						None => format!(" {}", nth + 1),
					}
				}
			};
		}
		let card = |id: ObjectId| {
			self.state
				.objects
				.get(id.0 as usize)
				.map(|object| &object.card)
		};
		let twin = waiting
			.iter()
			.any(|trigger| trigger.source != source && card(trigger.source) == card(source));
		if twin {
			self.whereabouts(source)
		} else {
			String::new()
		}
	}

	/// Short label for a choice, as a menu entry.
	pub fn choice(&self, choice: &Choice) -> String {
		match choice {
			Choice::Mulligan { set_aside } if set_aside.is_empty() => "Keep this hand".into(),
			Choice::Mulligan { set_aside } => {
				let names: Vec<String> = set_aside.iter().map(|id| self.card(*id)).collect();
				format!("Mulligan {}", names.join(" + "))
			}
			Choice::EndTurn => "End turn".into(),
			Choice::Pass => "Pass".into(),
			Choice::Take { card } => {
				let verb = match &self.state.prompt {
					Some(Prompt::Dig(digging)) => take_words(digging).0,
					_ => "Take",
				};
				format!("{verb} {}", self.card(*card))
			}
			Choice::TakeNone => match &self.state.prompt {
				Some(Prompt::Dig(digging)) => none_words(digging).into(),
				_ => "Take none".into(),
			},
			Choice::Play { card } => {
				let verb = match self.card_type(*card) {
					Some(CardType::Spell) => "Cast",
					_ => "Play",
				};
				format!("{verb} {}{}", self.card(*card), self.play_source(*card))
			}
			Choice::Destination { to } if self.play_step() == Some(PlayStep::Location) => {
				let more = match (&self.state.prompt, to) {
					(Some(Prompt::Play(draft)), Location::Battlefield(index)) => self
						.state
						.objects
						.get(draft.card.0 as usize)
						.map_or(0, |card| {
							let player = card.controller;
							let (pool, state) = (self.pool, self.state);
							crate::timing::opened_power(pool, state, player, draft.card, *index)
						}),
					_ => 0,
				};
				let more = match more {
					0 => String::new(),
					more => format!(" (for {more} Power more)"),
				};
				format!("Play it → {}{more}", self.location(*to))
			}
			Choice::Target { unit } if self.play_step() == Some(PlayStep::RepeatTarget) => {
				format!("Repeat → {}{}", self.unit(*unit), self.whereabouts(*unit))
			}
			Choice::NoTarget => self.skip_words().unwrap_or_else(|| "No target".into()),
			Choice::Player { player } => {
				if self.viewer == Viewer::Player(*player) {
					"Choose yourself".into()
				} else {
					format!("Choose {player}")
				}
			}
			Choice::OptionalCost { pay } => self.optional_cost(*pay),
			Choice::CancelPlay => "Cancel".into(),
			Choice::StartMove { to } => format!("Move units → {}", self.location(*to)),
			Choice::SelectMover { unit } => {
				format!("+ {} (from {})", self.card(*unit), self.place_of(*unit))
			}
			Choice::Discard { card } => format!("Discard {}", self.card(*card)),
			Choice::ConfirmMove => "Confirm move".into(),
			Choice::CancelMove => "Cancel move".into(),
			Choice::ChooseFight { battlefield } => {
				format!("Start the fight at {}", self.battlefield(*battlefield))
			}
			Choice::AssignTo { unit } => format!("Assign damage → {}", self.unit(*unit)),
			Choice::PutTrigger { source, nth } => format!(
				"Put {}'s ability{} on the chain",
				self.card(*source),
				self.which_trigger(*source, *nth)
			),
			Choice::Replacement { source } => format!("{} first", self.card(*source)),
			Choice::Target { unit }
				if let Some(cost) = crate::timing::open_activation(self.pool, self.state)
					.and_then(|open| open.cost)
					.filter(|cost| cost.asked) =>
			{
				format!(
					"{} {}{}",
					cost.verb,
					self.unit(*unit),
					self.whereabouts(*unit)
				)
			}
			Choice::Target { .. }
				if let Some(open) = crate::timing::open_token_instead(self.pool, self.state) =>
			{
				format!("Play {}", self.token_words(&open.instead, open.count))
			}
			Choice::Target { unit } if matches!(self.state.prompt, Some(Prompt::Replace(_))) => {
				format!("Kill {}{}", self.unit(*unit), self.whereabouts(*unit))
			}
			Choice::Target { unit } => {
				format!("Target → {}{}", self.unit(*unit), self.whereabouts(*unit))
			}
			Choice::Activate {
				source,
				index,
				target: Some(target),
			} => format!(
				"Use {}{} → {}{}",
				self.card(*source),
				self.which_ability(*source, *index),
				self.unit(*target),
				self.whereabouts(*target)
			),
			Choice::Destination { to } => {
				let to = self.location(*to);
				match crate::timing::open_place(self.pool, self.state) {
					Some(OpenPlace::Move { units }) if units.len() > 1 => {
						format!("Move them → {to}")
					}
					Some(OpenPlace::Token { .. }) => format!("Play it → {to}"),
					Some(OpenPlace::Battlefield { effect, .. }) => match *effect {
						Effect::Token { count: 1, .. } => format!("Play it → {to}"),
						Effect::Token { .. } => format!("Play them → {to}"),
						_ => format!("Choose {to}"),
					},
					_ => format!("Move it → {to}"),
				}
			}
			Choice::Activate { source, index, .. } => format!(
				"Use {}{}",
				self.card(*source),
				self.which_ability(*source, *index)
			),
			Choice::Use => self.use_label(),
			Choice::Decline => match &self.state.prompt {
				Some(Prompt::Unless(_)) => "Let it be countered".into(),
				Some(Prompt::Replace(_)) if self.saves_one() => "Not this one".into(),
				Some(Prompt::Replace(_)) => "Let it die".into(),
				Some(Prompt::PayOr {
					effect: Effect::PayOr { otherwise, .. },
					..
				}) if !does_nothing(otherwise) => {
					format!("Don't pay: {}", self.effect(otherwise))
				}
				_ => "Don't use it".into(),
			},
			Choice::Mode { index } => capitalized(match &self.state.prompt {
				Some(Prompt::Mode(PendingTrigger {
					effect: Effect::Choose { one, .. },
					..
				})) if (*index as usize) < one.len() => {
					let mode = &one[*index as usize];
					let source = self.about_source();
					// "[Buff] me": it holds one buff at most.
					let held = matches!(mode, Effect::GiveBuff { target } if *target == TargetKind::ME)
						&& source.is_some_and(|source| self.state.object(source).buffed);
					if held {
						"buff me (already buffed)".into()
					} else {
						self.effect(mode)
					}
				}
				// "You may play this again for [Rainbow]."
				Some(Prompt::Pick(picking)) if replay_price(&picking.modes).is_some() => {
					let card = self.state.object(picking.item.card);
					let domains = self
						.pool
						.get(&card.card)
						.map_or(&[][..], |def| &def.domains);
					match (*index, replay_price(&picking.modes)) {
						(0, Some(price)) => {
							format!("Play it again{}", replay_words(price, domains))
						}
						_ => "Don't play it again".into(),
					}
				}
				// One of the ways an effect offers ("ready up to 2 runes": 2, 1 or none).
				Some(Prompt::Pick(picking)) if (*index as usize) < picking.modes.len() => {
					let mode = &picking.modes[*index as usize];
					if picking.player == picking.item.controller {
						self.effect(mode)
					} else {
						self.picked(mode, picking.player, picking.item.controller)
					}
				}
				Some(Prompt::Play(_)) if self.play_step() == Some(PlayStep::Amount) => {
					format!("Pay {index} Power")
				}
				Some(Prompt::Play(draft)) => match self
					.pool
					.get(&self.state.object(draft.card).card)
					.and_then(|def| def.effect.as_ref())
				{
					Some(Effect::Choose { one, .. }) if (*index as usize) < one.len() => {
						effect_text(&one[*index as usize])
					}
					_ => format!("Mode {}", index + 1),
				},
				_ => format!("Mode {}", index + 1),
			}),
			Choice::NameTag { tag } => format!("Name {tag}"),
			Choice::Recycle => "Recycle it (to the bottom of your deck)".into(),
			Choice::KeepOnTop => "Keep it on top".into(),
			Choice::Hide { card, battlefield } => format!(
				"Hide {} facedown at {}",
				self.card(*card),
				self.battlefield(*battlefield)
			),
			Choice::PayPower {
				recycle,
				less_power,
			} => {
				// rules: cost.either. Two prices: each says its Energy.
				let energy = crate::timing::payment_price(self.pool, self.state, true)
					.filter(|(_, power)| {
						crate::timing::payment_price(self.pool, self.state, false)
							.is_some_and(|(_, other)| other.len() != power.len())
					})
					.and_then(|_| crate::timing::payment_price(self.pool, self.state, *less_power))
					.map(|(energy, _)| format!("Pay {energy} Energy"));
				let names: Vec<String> =
					recycle.iter().map(|domain| format!("{domain:?}")).collect();
				let runes = (!names.is_empty() || energy.is_none()).then(|| {
					format!(
						"{} {} rune{}",
						if energy.is_some() {
							"recycle"
						} else {
							"Recycle"
						},
						names.join(" + "),
						if recycle.len() == 1 { "" } else { "s" }
					)
				});
				energy
					.into_iter()
					.chain(runes)
					.collect::<Vec<_>>()
					.join(", ")
			}
		}
	}

	/// What using the ability asked about is called: its price ("Pay 2 Energy", "Exhaust
	/// this"), else what it is.
	fn use_label(&self) -> String {
		let (effect, source) = match &self.state.prompt {
			Some(Prompt::Unless(unless)) => return format!("Pay {} Energy", unless.energy),
			Some(Prompt::Replace(deaths)) => {
				let asking = deaths.asking.as_ref();
				if self.saves_one() {
					let unit = asking.map_or_else(|| "it".into(), |asking| self.card(asking.unit));
					return format!("Save {unit}");
				}
				(
					crate::timing::open_replacement(self.pool, self.state),
					asking.map(|asking| asking.source),
				)
			}
			Some(Prompt::UseAbility(trigger)) => {
				(Some(trigger.effect.clone()), Some(trigger.source))
			}
			Some(Prompt::PayOr { item, effect }) => (Some(effect.clone()), Some(item.card)),
			_ => (None, None),
		};
		let price = effect
			.zip(source)
			.map(|(effect, source)| priced(&effect, self.domains(source)).0)
			.unwrap_or_default();
		if price.is_empty() {
			"Use it".into()
		} else {
			capitalized(price.join(" and "))
		}
	}

	/// What an effect a player picked does, when another player controls it: "you draw 2 cards".
	pub(super) fn picked(&self, effect: &Effect, by: PlayerId, controller: PlayerId) -> String {
		let mut about = self.about();
		about.chosen &= about.it.is_some();
		let (chooser, does) = if self.viewer == Viewer::Player(by) {
			("you", "they")
		} else if self.viewer == Viewer::Player(controller) {
			("they", "you")
		} else {
			("they", "its controller")
		};
		picked_text(effect, &about, chooser, does)
	}

	/// The question of a "choose one" as an effect resolves or an ability is used.
	pub fn pick_question(&self) -> String {
		match &self.state.prompt {
			Some(Prompt::Pick(picking)) if picking.amounts => "choose how much to pay".into(),
			Some(Prompt::Pick(picking)) if replay_price(&picking.modes).is_some() => {
				match self.damage_again(picking.item.card) {
					Some(damage) => {
						format!("play it again from the trash? It deals {damage} now")
					}
					None => "play it again from the trash?".into(),
				}
			}
			Some(Prompt::Pick(picking)) if runes_readied(&picking.modes).is_some() => {
				match runes_readied(&picking.modes) {
					Some((most, true)) => {
						format!(
							"ready up to {most} rune{}",
							if most == 1 { "" } else { "s" }
						)
					}
					Some((1, _)) => "ready which rune?".into(),
					Some((count, _)) => format!("ready which {count} runes?"),
					None => "choose one".into(),
				}
			}
			Some(Prompt::Mode(PendingTrigger {
				effect: Effect::Choose { fresh: true, .. },
				..
			})) => "choose one that hasn't been chosen this turn".into(),
			_ => "choose one".into(),
		}
	}

	/// The object whose mode is being chosen.
	fn about_source(&self) -> Option<ObjectId> {
		match &self.state.prompt {
			Some(Prompt::Mode(trigger)) => Some(trigger.source),
			_ => None,
		}
	}

	/// What a spell that deals more "for each time this spell has dealt damage this turn"
	/// deals if it is played again now.
	fn damage_again(&self, spell: ObjectId) -> Option<u32> {
		let card = &self.state.objects.get(spell.0 as usize)?.card;
		let plus = self
			.pool
			.get(card)?
			.effect
			.as_ref()?
			.parts()
			.iter()
			.find_map(|part| match part {
				Effect::Deal {
					amount: Amount::Plus {
						plus,
						count: Count::SpellHits,
					},
					..
				} => Some(*plus),
				_ => None,
			})?;
		let hits = &self.state.spell_hits;
		let hits = hits.iter().find(|(other, _)| other == card);
		Some(plus + hits.map_or(0, |(_, times)| *times))
	}

	/// The replacement asked about must save one of the units dying ("kill this instead"): the
	/// question is which.
	fn saves_one(&self) -> bool {
		crate::timing::open_replacement(self.pool, self.state)
			.is_some_and(|instead| !matches!(instead, Effect::Pay { .. }))
			&& matches!(&self.state.prompt, Some(Prompt::Replace(deaths))
				if deaths.asking.as_ref().is_some_and(|asking| asking.victims.is_empty()))
	}

	/// The domains of an object's card, for the Power "of its domain".
	fn domains(&self, id: ObjectId) -> &[Domain] {
		self.state
			.objects
			.get(id.0 as usize)
			.and_then(|object| self.pool.get(&object.card))
			.map_or(&[][..], |def| &def.domains)
	}

	/// The question of an optional ability of `source`: its price and what it does ("Exhaust
	/// this to draw a card?"), or what it does alone ("Use it? Draw a card.").
	pub fn use_question(&self, source: ObjectId, effect: &Effect) -> String {
		let (price, rest) = priced(effect, self.domains(source));
		if price.is_empty() {
			return format!("Use it? {}.", capitalized(self.effect(rest)));
		}
		let otherwise = match effect {
			Effect::PayOr { otherwise, .. } if !does_nothing(otherwise) => {
				let mut about = self.about();
				// Named in the question already.
				if about.chosen && about.it.is_some() {
					about.it = Some("it".into());
				}
				format!(" Otherwise, {}.", self.effect_about(otherwise, about))
			}
			_ => String::new(),
		};
		format!(
			"{}?{otherwise}",
			paid_for(&capitalized(price.join(" and ")), &self.effect(rest))
		)
	}

	/// The question of a "you may … instead" replacement for the death of `unit`.
	pub fn save_question(&self, unit: ObjectId, source: ObjectId, victims: bool) -> String {
		let name = self.card(unit);
		let instead = crate::timing::open_replacement(self.pool, self.state);
		let about = About {
			it: Some(name.clone()),
			..About::default()
		};
		if victims {
			let after = instead.map_or_else(String::new, |instead| {
				// The unit's own words, said of it.
				let words = effect_text_about(&instead, &about);
				let words: Vec<&str> = words
					.split(' ')
					.map(|word| match word {
						"me" => "it",
						"me," => "it,",
						word => word,
					})
					.collect();
				format!(": {}", words.join(" "))
			});
			return format!("Kill a friendly unit to save {name}{after}?");
		}
		if self.saves_one()
			&& let (Some(instead), Some(Prompt::Replace(deaths))) = (&instead, &self.state.prompt)
		{
			let dying: Vec<String> = deaths
				.units
				.iter()
				.filter(|(unit, zone)| self.state.object(*unit).zone == *zone)
				.filter(|(unit, _)| !deaths.replaced.contains(unit))
				// It saves its controller's alone.
				.filter(|(unit, _)| {
					self.state.object(*unit).controller == self.state.object(source).controller
				})
				.map(|(unit, _)| self.card(*unit))
				.collect();
			return format!(
				"{} would die, and this saves one. Save {name}: {}?",
				listed(&dying),
				effect_text_about(instead, &about).replacen("kill me", "kill this", 1)
			);
		}
		match instead {
			Some(instead) => {
				let (mut price, rest) = priced(&instead, self.domains(source));
				// "Spend its buff" is part of the price.
				let after = match rest {
					Effect::Then { steps }
						if matches!(
							steps.first(),
							Some(Effect::RemoveBuff {
								target: TargetKind::IT
							})
						) =>
					{
						price.push("spend its buff".into());
						std::borrow::Cow::Owned(Effect::Then {
							steps: steps[1..].to_vec(),
						})
					}
					rest => std::borrow::Cow::Borrowed(rest),
				};
				format!(
					"{name} would die. {} to {} instead?",
					capitalized(listed(&price)),
					effect_text(&after)
				)
			}
			None => format!("Save {name} instead of letting it die?"),
		}
	}

	/// The question of a player to choose: who may be chosen, and what for.
	pub fn player_question(&self, effect: &Effect) -> String {
		// The battlefield is a question of its own.
		let asked = About {
			player: true,
			..self.about()
		};
		let text = self.effect_about(effect, asked);
		let text = match (effect, text.split_once(": ")) {
			(Effect::AtBattlefield { .. }, Some((_, rest))) => {
				rest.replacen(" there", " at the battlefield", 1)
			}
			_ => text,
		};
		let who = match effect.player_choice() {
			Some(Side::Enemy) => "an opponent",
			_ => "a player",
		};
		format!("Choose {who}: {text}")
	}

	/// What an ability whose target is asked does to its own card after: ", then recycle me".
	pub fn aftermath(&self) -> String {
		crate::timing::open_aftermath(self.pool, self.state).map_or_else(String::new, |effect| {
			format!(", then {}", effect_text(&effect))
		})
	}

	/// What a choice makes the card being played cost less: "costs {2} less if you choose a
	/// Bird, Cat, Dog or Poro".
	pub fn choice_discount(&self, card: ObjectId) -> Option<String> {
		let def = self
			.pool
			.get(&self.state.objects.get(card.0 as usize)?.card)?;
		let change = def
			.cost_changes
			.iter()
			.find(|change| change.me && change.energy < 0 && !change.chooses_tags.is_empty())?;
		let tags = match change.chooses_tags.as_slice() {
			[first @ .., last] if !first.is_empty() => format!("{} or {last}", first.join(", ")),
			tags => tags.concat(),
		};
		Some(format!(
			"this costs {{{}}} less if you choose a {tags}",
			change.energy.unsigned_abs()
		))
	}

	/// What a place is asked for: "Play a Recruit token", "Choose where Ada moves", "Choose a
	/// battlefield".
	pub fn place_question(&self) -> Option<String> {
		let tokens = |count: usize, name: &str| match count {
			1 if name.starts_with(['A', 'E', 'I', 'O', 'U']) => format!("Play an {name} token"),
			1 => format!("Play a {name} token"),
			count => format!("Play {count} {name} tokens"),
		};
		Some(match crate::timing::open_place(self.pool, self.state)? {
			OpenPlace::Token {
				token,
				readied,
				doubler,
				..
			} => {
				let name = self.pool.get(&token).map_or("", |card| card.name.as_str());
				let after = if readied { ", then ready it" } else { "" };
				let copy = doubler.map_or_else(String::new, |unit| {
					format!(", the additional one from {}", self.card(unit))
				});
				format!("{}{after}{copy}", tokens(1, name))
			}
			OpenPlace::Move { units } => {
				let names: Vec<String> = units.iter().map(|unit| self.card(*unit)).collect();
				match names.as_slice() {
					[] => "Choose where it moves".into(),
					[one] => format!("Choose where {one} moves"),
					names => format!("Choose where {} move", listed(names)),
				}
			}
			OpenPlace::Battlefield {
				whole,
				effect,
				moves,
			} => match &*effect {
				Effect::Token { token, count, .. } => {
					format!("{} to a battlefield", tokens(*count as usize, &token.name))
				}
				_ => {
					let asked = About {
						player: true,
						..self.about()
					};
					let text = self.effect_about(&whole, asked);
					let (place, rest) = text.split_once(": ").unwrap_or((text.as_str(), ""));
					// What it is for, less the choices asked on their own.
					let rest = match rest.split_once(": ") {
						Some((chosen, rest)) if chosen.starts_with("choose ") => rest,
						_ => rest,
					};
					let moved: Vec<String> = moves.iter().map(|unit| self.card(*unit)).collect();
					let moved = match moved.len() {
						0 => String::new(),
						1 => format!("{} moves there, then ", moved[0]),
						_ => format!("{} move there, then ", listed(&moved)),
					};
					if rest.is_empty() || rest.starts_with("choose ") {
						capitalized(place.to_string())
					} else {
						capitalized(format!("{place}: {moved}{rest}"))
					}
				}
			},
		})
	}

	/// The question of a card to take among those looked at or revealed: what may be taken,
	/// what happens to it and to the rest.
	pub fn dig_question(&self, digging: &crate::state::Digging) -> String {
		use crate::cards::{DigRest, DigTake};
		if digging.take == DigTake::Top {
			return "Put which one on top?".into();
		}
		let (verb, after) = take_words(digging);
		let mut picked = super::phrases::card_words(digging.what, digging.filter.as_ref());
		if let Some(owner) = digging.owner {
			picked.push_str(if self.viewer == Viewer::Player(owner) {
				" from your hand"
			} else {
				" from their hand"
			});
		}
		let mut text = if digging.may {
			format!("You may {} {picked}{after}.", verb.to_lowercase())
		} else {
			format!("{verb} {picked}{after}.")
		};
		if let Some(most) = digging.max_might {
			text.push_str(&format!(" It has {most} Might or less."));
		}
		// "Each player plays those cards, ignoring Energy costs."
		let played = self.state.resume.as_ref().is_some_and(|resume| {
			resume
				.steps
				.iter()
				.flat_map(Effect::parts)
				.filter_map(Effect::target_kind)
				.any(|kind| kind.place == TargetPlace::Chosen)
		});
		if digging.take == DigTake::Keep && played {
			text.push_str(" You then play it, ignoring its Energy cost.");
		}
		// A revealed hand keeps its other cards.
		if digging.owner.is_none() && digging.cards.len() > 1 {
			text.push_str(match digging.rest {
				DigRest::Recycle => " The rest are recycled.",
				DigRest::Trash => " The rest go to the trash.",
				DigRest::Top => " The rest stay on top.",
				DigRest::Banish => " The rest are banished.",
				DigRest::Hand => " The rest are drawn.",
			});
		}
		text
	}

	/// The question of a "Choose one —" of a card being played: how many are chosen, and
	/// which one this is.
	fn mode_question(&self) -> String {
		let Some(Prompt::Play(draft)) = &self.state.prompt else {
			return "choose one".into();
		};
		let Some(Effect::Choose { count, fresh, .. }) = self
			.pool
			.get(&self.state.object(draft.card).card)
			.and_then(|def| def.effect.as_ref())
		else {
			return "choose one".into();
		};
		let (again, chosen) = match draft.repeats.last() {
			Some(repeat) => ("repeat, ", repeat.modes.len()),
			None => ("", draft.modes.len()),
		};
		match count {
			1 if *fresh && !again.is_empty() => {
				"repeat, choose one you haven't already chosen".into()
			}
			1 => format!("{again}choose one"),
			2 => format!("{again}choose two, {}/2", chosen + 1),
			count => format!("{again}choose {count}, {}/{count}", chosen + 1),
		}
	}

	/// The step of the card being played, if one is.
	pub(super) fn play_step(&self) -> Option<PlayStep> {
		match &self.state.prompt {
			Some(Prompt::Play(draft)) => crate::timing::next_step(self.pool, self.state, draft),
			_ => None,
		}
	}

	pub(super) fn card_type(&self, card: ObjectId) -> Option<CardType> {
		self.state
			.objects
			.get(card.0 as usize)
			.and_then(|object| self.pool.get(&object.card))
			.map(|def| def.card_type)
	}

	/// " (Flow, from your trash)" when it has a Flow cost, " (from your trash)", " (from facedown)".
	pub(super) fn play_source(&self, card: ObjectId) -> &'static str {
		let object = self.state.objects.get(card.0 as usize);
		match object.map(|object| object.zone) {
			Some(Zone::Trash(_)) => {
				let printed = object
					.and_then(|object| self.pool.get(&object.card))
					.is_some_and(has_flow);
				if printed || crate::timing::given_flow(self.state, card) {
					" (Flow, from your trash)"
				} else {
					" (from your trash)"
				}
			}
			Some(Zone::Facedown(_)) => " (from facedown)",
			_ => "",
		}
	}

	/// "Pay Accelerate [1][C] (enters ready)", "Don't repeat it", ….
	pub(super) fn optional_cost(&self, pay: bool) -> String {
		let Some(Prompt::Play(draft)) = &self.state.prompt else {
			return if pay { "Pay" } else { "Don't pay" }.into();
		};
		let def = self
			.state
			.objects
			.get(draft.card.0 as usize)
			.and_then(|object| self.pool.get(&object.card));
		let cost = |cost: Option<&crate::cards::Cost>| match (cost, def) {
			(Some(cost), Some(def)) => {
				cost_said(&price_words(cost.energy, &cost.power, 0, &def.domains))
			}
			_ => String::new(),
		};
		match (self.play_step(), pay) {
			(Some(PlayStep::Accelerate), true) => format!(
				"Pay Accelerate{}: enters ready",
				cost_said(&price_words(
					1,
					&[Power::Card],
					0,
					def.map_or(&[][..], |def| &def.domains)
				))
			),
			(Some(PlayStep::Accelerate), false) => "No Accelerate: enters exhausted".into(),
			(Some(PlayStep::Repeat), true) => {
				let nth = draft.repeat.len();
				let costs = crate::timing::repeat_costs(self.pool, self.state, draft);
				let mut price = costs.get(nth).map_or_else(Vec::new, |cost| {
					let domains = def.map_or(&[][..], |def| &def.domains);
					let (energy, power) =
						crate::timing::repeat_price(self.pool, self.state, draft.player, cost);
					price_words(energy, &power, 0, domains)
				});
				// "[Repeat] — Discard 1": the first one's price is that action too.
				if nth == 0
					&& let Some(action) = def.and_then(|def| def.repeat_action.as_ref())
				{
					price.push(action_words(&action.action));
				}
				format!("Repeat it{}", cost_said(&price))
			}
			(Some(PlayStep::Repeat), false) => "Don't repeat it".into(),
			(Some(PlayStep::Additional), pay) => {
				let price = def.map_or_else(Vec::new, additional_price);
				match (price.is_empty(), pay) {
					(true, true) => "Yes".into(),
					(true, false) => "No".into(),
					(false, true) => format!("Pay the additional cost{}", cost_said(&price)),
					(false, false) => "Don't pay the additional cost".into(),
				}
			}
			// From the trash the other cost is its [Flow] (rules: play.from-trash-any).
			(Some(PlayStep::Alternative), true) => match def {
				Some(def) if def.alternative.is_none() && has_flow(def) => {
					format!("Pay its Flow cost{}", cost(def.flow.as_ref()))
				}
				_ => format!(
					"Play it for its other cost{}",
					cost(def.and_then(|def| def.alternative.as_ref().or(def.flow.as_ref())))
				),
			},
			(Some(PlayStep::Alternative), false) => format!(
				"Pay its usual cost{}",
				def.map_or_else(String::new, |def| cost_said(&price_words(
					def.energy_cost,
					&def.power_symbols(),
					0,
					&def.domains
				)))
			),
			(Some(PlayStep::Exhaust), true) => {
				match crate::timing::spell_exhaust(self.pool, self.state, draft.player) {
					Some((_, cost)) => format!("Exhaust them: costs {} less", cost.reduce),
					None => "Exhaust them".into(),
				}
			}
			(Some(PlayStep::Exhaust), false) => "Pay the full cost".into(),
			(_, true) => "Pay".into(),
			(_, false) => "Don't pay".into(),
		}
	}

	/// The card a step of a play is about: the card being played, or the legend whose cost
	/// the step offers ("exhaust me and three friendly units").
	pub fn step_source(&self, card: ObjectId, step: PlayStep) -> ObjectId {
		let legend = || {
			let player = self.state.objects.get(card.0 as usize)?.controller;
			crate::timing::spell_exhaust(self.pool, self.state, player)
		};
		match step {
			PlayStep::Exhaust | PlayStep::ExhaustUnit => {
				legend().map_or(card, |(legend, _)| legend)
			}
			_ => card,
		}
	}

	/// The cost of `card`, being played, that acts on an object ("kill a friendly unit"), and
	/// whether one was already chosen for it ("any number": more may follow).
	fn cost_asked(&self, card: ObjectId) -> Option<(&crate::cards::CostAction, bool)> {
		let def = self
			.pool
			.get(&self.state.objects.get(card.0 as usize)?.card)?;
		let draft = match &self.state.prompt {
			Some(Prompt::Play(draft)) if draft.card == card => Some(draft),
			_ => None,
		};
		let cost = def.cost_action.as_ref().or_else(|| {
			draft
				.filter(|draft| draft.repeated())
				.and(def.repeat_action.as_ref())
		})?;
		Some((cost, draft.is_some_and(|draft| draft.cost_object.is_some())))
	}

	/// What paying the optional cost of `card` that acts on an object gives: "If you do, I cost
	/// {2} less".
	pub fn cost_gain(&self, card: ObjectId) -> Option<String> {
		let def = self
			.pool
			.get(&self.state.objects.get(card.0 as usize)?.card)?;
		def.cost_action.as_ref().filter(|cost| cost.optional)?;
		let me = if def.card_type == CardType::Spell {
			"This costs"
		} else {
			"I cost"
		};
		// "Reduce my cost by [Order] for each killed this way."
		if let Some(each) = def
			.discounts
			.iter()
			.find(|discount| discount.per == Some(Count::CostCount))
		{
			let now = crate::timing::open_play_cost(self.pool, self.state)
				.map_or_else(String::new, |(energy, power)| {
					format!(" (now {})", cost_marks(energy, &power, &def.domains))
				});
			return Some(format!(
				"{me} {} less for each{now}",
				cost_marks(each.energy, &each.power, &def.domains)
			));
		}
		paid_gain(def).map(|gain| format!("If you do, {gain}"))
	}

	/// What leaving a play's cost object out is called: "Don't kill", "Don't exhaust", or
	/// "Done" once one was chosen (`Choice::NoTarget` at `PlayStep::CostAction`).
	pub fn cost_skip(&self, card: ObjectId) -> String {
		match self.cost_asked(card) {
			Some((_, true)) => "Done".into(),
			Some((cost, false)) => {
				let text = effect_text(&cost.action);
				format!("Don't {}", text.split(' ').next().unwrap_or("pay"))
			}
			None => "Skip".into(),
		}
	}

	/// The question of a step of a card being played (`Decision::Play`).
	pub fn play_question(
		&self,
		card: ObjectId,
		step: PlayStep,
		to: Option<Location>,
		targets: &[Option<ObjectId>],
	) -> String {
		let def = self
			.state
			.objects
			.get(card.0 as usize)
			.and_then(|object| self.pool.get(&object.card));
		let verb = match def.map(|def| def.card_type) {
			Some(CardType::Spell) => "Cast",
			_ => "Play",
		};
		let name = self.card(card);
		// What the card named or gained as it is played: nothing on it says so.
		let named = match &self.state.prompt {
			Some(Prompt::Play(draft)) => draft.named_tag.as_ref(),
			_ => None,
		}
		.map_or_else(String::new, |named| format!(" (naming {named})"));
		match step {
			PlayStep::Location => format!("{verb} {name}: choose where it goes{named}."),
			PlayStep::Target { slot } => {
				let effect = def.and_then(|def| def.effect.as_ref());
				let total = effect.map_or(1, |effect| effect.slots().len());
				let which = if total > 1 {
					format!("target {} of {total}", slot + 1)
				} else {
					"its target".into()
				};
				match effect {
					Some(effect) => {
						format!("{verb} {name}: choose {which} ({}).", effect_text(effect))
					}
					None => format!("{verb} {name}: choose {which}."),
				}
			}
			PlayStep::Destination if self.place_question().is_some() => {
				format!("{name}: {}", self.place_question().unwrap_or_default())
			}
			// A later move's destination once the first is chosen ("then move an enemy unit").
			PlayStep::Destination => match def
				.and_then(|def| def.effect.as_ref())
				.map(Effect::destination_slots)
				.and_then(|slots| slots.get(usize::from(to.is_some())).copied())
				.and_then(|slot| targets.get(slot).copied().flatten())
				.or_else(|| targets.first().copied().flatten())
			{
				Some(unit) => format!("{verb} {name}: choose where {} moves.", self.unit(unit)),
				None => format!("{verb} {name}: choose where it moves."),
			},
			PlayStep::Accelerate => format!("{verb} {name}: pay Accelerate so it enters ready?"),
			PlayStep::Repeat => match def.and_then(|def| def.effect.as_ref()) {
				Some(Effect::Choose { fresh: true, .. }) => {
					format!("{verb} {name}: pay Repeat to choose another one?")
				}
				_ => format!("{verb} {name}: pay Repeat to do it again?"),
			},
			PlayStep::RepeatTarget => format!("{verb} {name}: choose the target of the repeat."),
			PlayStep::Additional => match def {
				// Nothing to pay ("You may have me enter ready. If you do, …"): the card's words.
				Some(def) if additional_price(def).is_empty() => {
					let text = def.text.as_deref().unwrap_or_default();
					match text.lines().find(|line| line.starts_with("You may ")) {
						Some(line) => format!("{name}: {line}"),
						None => format!("{verb} {name}: use its option?"),
					}
				}
				_ => match def.and_then(paid_gain) {
					Some(gain) => {
						format!("{verb} {name}: pay its additional cost? If you do, {gain}.")
					}
					None => format!("{verb} {name}: pay its additional cost?"),
				},
			},
			PlayStep::Alternative => format!("{verb} {name}: play it for its other cost?"),
			PlayStep::ShowOff => {
				let show = def.and_then(|def| def.show_off);
				let what = super::phrases::card_words(
					show.and_then(|show| show.what),
					show.as_ref().and_then(|show| show.filter.as_ref()),
				);
				format!(
					"{verb} {name}: show off {what} (reveal one from your hand or pick a friendly one)?"
				)
			}
			PlayStep::Player => match def.and_then(|def| def.effect.as_ref()) {
				Some(effect) => {
					let modes = match &self.state.prompt {
						Some(Prompt::Play(draft)) => &draft.modes[..],
						_ => &[],
					};
					let chosen = effect.mode(modes);
					let effect = chosen.as_deref().unwrap_or(effect);
					format!("{name}: {}", self.player_question(effect))
				}
				None => format!("{verb} {name}: choose a player."),
			},
			PlayStep::Mode => format!("{verb} {name}: {}.", self.mode_question()),
			PlayStep::NameTag if def.is_some_and(|def| def.name_spell) => {
				format!("{verb} {name}: name a spell.")
			}
			PlayStep::NameTag if def.is_some_and(|def| !def.gains_tag.is_empty()) => {
				format!("{verb} {name}: choose the tag it gains.")
			}
			PlayStep::NameTag => format!("{verb} {name}: name a tag."),
			PlayStep::Exhaust | PlayStep::ExhaustUnit => {
				let legend = self.step_source(card, step);
				let cost = self
					.state
					.objects
					.get(card.0 as usize)
					.and_then(|object| {
						crate::timing::spell_exhaust(self.pool, self.state, object.controller)
					})
					.map(|(_, cost)| cost);
				match (step, cost) {
					(PlayStep::Exhaust, Some(cost)) => format!(
						"{}: exhaust me and {} friendly unit{}? {name} costs {} less.",
						self.card(legend),
						cost.units,
						if cost.units == 1 { "" } else { "s" },
						cost.reduce
					),
					(PlayStep::Exhaust, None) => {
						format!("{verb} {name}: exhaust your legend and units to pay less?")
					}
					(_, cost) => {
						let chosen = match &self.state.prompt {
							Some(Prompt::Play(draft)) => draft.exhausted.len(),
							_ => 0,
						};
						let count = cost.map_or_else(String::new, |cost| {
							format!(", {}/{}", chosen + 1, cost.units)
						});
						format!(
							"{}: choose a unit to exhaust for {name}{count}.",
							self.card(legend)
						)
					}
				}
			}
			// A line of its own, under a label a table draws as a tag: what is paid, apart
			// from what the card does.
			PlayStep::CostAction => match self.cost_asked(card) {
				Some((cost, more)) => {
					let label = if cost.optional {
						"[Optional cost]"
					} else {
						"[Cost]"
					};
					let text = capitalized(effect_text(&cost.action));
					let gain = self
						.cost_gain(card)
						.map_or_else(String::new, |gain| format!(" {gain}."));
					if more {
						format!("{label} {text}: another one, or stop.{gain}")
					} else {
						format!("{label} {text}.{gain}")
					}
				}
				None => format!("{verb} {name}: choose what its cost acts on."),
			},
			PlayStep::Amount => match def.and_then(|def| def.effect.as_ref()) {
				Some(effect) => format!(
					"{verb} {name}: pay how much Power? {}.",
					capitalized(effect_text(effect))
				),
				None => format!("{verb} {name}: pay how much Power?"),
			},
		}
	}

	/// The card a choice is about, if any (for detail panes).
	pub fn choice_card(&self, choice: &Choice) -> Option<ObjectId> {
		match choice {
			Choice::Play { card, .. } => Some(*card),
			Choice::SelectMover { unit }
			| Choice::AssignTo { unit }
			| Choice::Target { unit }
			| Choice::PutTrigger { source: unit, .. }
			| Choice::Replacement { source: unit }
			| Choice::Activate { source: unit, .. } => Some(*unit),
			Choice::Mulligan { set_aside } => set_aside.first().copied(),
			_ => None,
		}
	}

	/// One line for an event, with the cards it names, or `None` for bookkeeping that isn't
	/// worth showing.
	pub fn event(&self, event: &Event) -> Option<Line> {
		let mut line = self.event_line(event)?;
		line.cards = self.event_cards(event);
		Some(line)
	}

	/// The cards an event names: objects the viewer can see (or that already left play), and
	/// the card ids it carries. Events are redacted first, so hidden cards carry none.
	pub fn event_cards(&self, event: &Event) -> Vec<CardId> {
		let mut cards = Vec::new();
		if let Ok(value) = serde_json::to_value(event) {
			self.collect_cards(&value, &mut cards);
		}
		cards
	}

	pub(super) fn collect_cards(&self, value: &serde_json::Value, cards: &mut Vec<CardId>) {
		use serde_json::Value;
		let object = |id: &Value, cards: &mut Vec<CardId>| {
			let Some(id) = id.as_u64() else {
				return;
			};
			let Some(object) = self.state.objects.get(id as usize) else {
				return;
			};
			if (object.zone == Zone::Gone || can_see(self.viewer, object))
				&& !cards.contains(&object.card)
			{
				cards.push(object.card.clone());
			}
		};
		match value {
			Value::Array(items) => {
				for item in items {
					self.collect_cards(item, cards);
				}
			}
			Value::Object(map) => {
				for (key, field) in map {
					match (key.as_str(), field) {
						("object" | "unit" | "source" | "target" | "spell" | "gear", id) => {
							object(id, cards);
						}
						("units" | "later_targets", Value::Array(ids)) => {
							for id in ids {
								object(id, cards);
							}
						}
						("card", Value::String(id)) => {
							let id = CardId::new(id.as_str());
							if self.pool.get(&id).is_some() && !cards.contains(&id) {
								cards.push(id);
							}
						}
						("repeat_targets", Value::Array(repeats)) => {
							for id in repeats.iter().filter_map(Value::as_array).flatten() {
								object(id, cards);
							}
						}
						(_, nested @ (Value::Array(_) | Value::Object(_))) => {
							self.collect_cards(nested, cards);
						}
						_ => {}
					}
				}
			}
			_ => {}
		}
	}
}

/// A price in words, a part each: "pay 2 Energy", "pay 1 Fury Power", "spend 2 XP".
fn price_words(energy: u32, power: &[Power], xp: u32, domains: &[Domain]) -> Vec<String> {
	let mut paid = Vec::new();
	if energy > 0 {
		paid.push(format!("{energy} Energy"));
	}
	let mut kinds: Vec<(String, u32)> = Vec::new();
	for symbol in power {
		let kind = match symbol {
			Power::Domain(domain) => format!("{domain:?} Power"),
			Power::Card if !domains.is_empty() => {
				let names: Vec<String> =
					domains.iter().map(|domain| format!("{domain:?}")).collect();
				format!("{} Power", names.join("/"))
			}
			Power::Card | Power::Any => "Power of any domain".into(),
		};
		match kinds.iter_mut().find(|(seen, _)| *seen == kind) {
			Some((_, count)) => *count += 1,
			None => kinds.push((kind, 1)),
		}
	}
	paid.extend(
		kinds
			.into_iter()
			.map(|(kind, count)| format!("{count} {kind}")),
	);
	let mut parts = Vec::new();
	if !paid.is_empty() {
		parts.push(format!("pay {}", paid.join(" and ")));
	}
	if xp > 0 {
		parts.push(format!("spend {xp} XP"));
	}
	parts
}

/// A price after the name of a cost: " (2 Energy and 1 Fury Power)", nothing for no price.
fn cost_said(price: &[String]) -> String {
	if price.is_empty() {
		return String::new();
	}
	let words = price.join(", ");
	format!(" ({})", words.strip_prefix("pay ").unwrap_or(&words))
}

/// What a card's additional cost takes in Energy, Power and XP.
fn additional_price(def: &CardDef) -> Vec<String> {
	let cost = def.additional.as_ref();
	price_words(
		cost.map_or(0, |cost| cost.energy),
		cost.map_or(&[][..], |cost| &cost.power),
		def.additional_xp,
		&def.domains,
	)
}

/// What paying a card's additional cost gives, in its own words: "I cost {2} less", "draw a
/// card".
pub(super) fn paid_gain(def: &CardDef) -> Option<String> {
	const PAID: Condition = Condition::Is(Check::PaidAdditional);
	let spell = def.card_type == CardType::Spell;
	let mut gains = Vec::new();
	let mut less = Vec::new();
	for discount in &def.discounts {
		let cost = cost_marks(discount.energy, &discount.power, &def.domains);
		match (&discount.per, &discount.condition) {
			(Some(Count::CostEnergy), _) => {
				less.push(format!("{cost} less for each Energy it costs"))
			}
			(Some(Count::CostPower), _) => {
				less.push(format!("{cost} less for each Power it costs"))
			}
			(None, Some(PAID)) if spell && discount.energy >= def.energy_cost => {
				gains.push("ignore this spell's cost".to_string());
			}
			(None, Some(PAID)) => less.push(format!("{cost} less")),
			_ => {}
		}
	}
	if !less.is_empty() {
		let me = if spell { "this costs" } else { "I cost" };
		gains.push(format!("{me} {}", less.join(" and ")));
	}
	let ready = |aura: &Aura| {
		aura.conditions.contains(&PAID)
			&& aura
				.grant
				.keywords
				.iter()
				.any(|keyword| keyword == crate::cards::Keyword::EntersReady.name())
	};
	if def.auras.iter().any(ready) {
		gains.push("I enter ready".into());
	}
	for trigger in &def.triggers {
		match &trigger.effect {
			effect if trigger.condition == Some(PAID) => gains.push(effect_text(effect)),
			Effect::If {
				condition: PAID,
				effect,
				otherwise,
			} => gains.push(either_way(effect, otherwise.as_deref())),
			_ => {}
		}
	}
	match &def.effect {
		Some(Effect::If {
			condition: PAID,
			effect,
			otherwise,
		}) => gains.push(either_way(effect, otherwise.as_deref())),
		// "Choose any enemy unit at a battlefield instead."
		Some(Effect::Where { filter, effect }) if filter.or_paid => {
			if let Some(slot) = effect.slots().first() {
				gains.push(format!(
					"choose any {}",
					slot_text(slot)
						.trim_start_matches("an ")
						.trim_start_matches("a ")
				));
			}
		}
		Some(Effect::Then { steps }) => {
			if let Some(Effect::If {
				condition: PAID,
				effect,
				..
			}) = steps.first()
			{
				// The target it is about comes after it.
				let target = steps[1..].iter().flat_map(Effect::slots).next();
				let about = About {
					it: target.map(|slot| {
						let what = slot_text(&slot);
						let what = what.trim_start_matches("an ").trim_start_matches("a ");
						format!("the {what}")
					}),
					..About::default()
				};
				gains.push(effect_text_about(effect, &about));
			}
		}
		_ => {}
	}
	(!gains.is_empty()).then(|| gains.join(", then "))
}

/// What a paid cost does, and what is done without it.
fn either_way(effect: &Effect, otherwise: Option<&Effect>) -> String {
	// "Deal 5 to it": the target is that of the other way.
	let about = About {
		it: (effect.target_kind() == Some(TargetKind::IT))
			.then(|| otherwise?.slots().first().map(slot_text))
			.flatten(),
		..About::default()
	};
	let paid = effect_text_about(effect, &about);
	match otherwise {
		Some(otherwise) => {
			let otherwise = match effect_text(otherwise) {
				text if about.it.is_some() => {
					text.replacen(about.it.as_deref().unwrap_or_default(), "it", 1)
				}
				text => text,
			};
			format!("{paid}; otherwise {otherwise}")
		}
		None => paid,
	}
}

/// Whether a card's cost from the trash is its [Flow]: another keyword may give one too
/// ("[Legion] You may play me from your trash for …").
pub(super) fn has_flow(def: &CardDef) -> bool {
	def.flow.is_some() && def.flow_if.is_none()
}

/// The price of "you may play this again", when that is what a pick offers.
fn replay_price(modes: &[Effect]) -> Option<PlayCost> {
	match modes {
		[
			Effect::Play {
				target: TargetKind::ME,
				cost,
				..
			},
			nothing,
		] if does_nothing(nothing) => Some(*cost),
		_ => None,
	}
}

/// That price in words, after "play it again".
fn replay_words(cost: PlayCost, domains: &[Domain]) -> String {
	match cost {
		PlayCost::Pay => ", paying its cost".into(),
		PlayCost::Ignore => ", ignoring its cost".into(),
		PlayCost::IgnoreEnergy => ", ignoring its Energy cost".into(),
		PlayCost::Power(power) => cost_said(&price_words(0, &[power], 0, domains)),
		PlayCost::For {
			energy,
			power,
			symbols,
		} => cost_said(&price_words(
			energy,
			&vec![power; symbols as usize],
			0,
			domains,
		)),
	}
}

/// "Ada, Mira and Tilly".
fn listed(names: &[String]) -> String {
	match names {
		[first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
		names => names.concat(),
	}
}

/// A cost that acts on a card, in words: "discard 1".
fn action_words(action: &Effect) -> String {
	match action {
		Effect::DiscardCard { target } if target.what == Chooses::Card => "discard 1".into(),
		action => effect_text(action),
	}
}

/// The price an optional ability starts with, in words, and what it is paid for.
fn priced<'e>(effect: &'e Effect, domains: &[Domain]) -> (Vec<String>, &'e Effect) {
	let (mut price, rest) = match effect {
		Effect::Pay {
			energy,
			power,
			exhaust,
			xp,
			effect,
		} => {
			let mut price = price_words(*energy, power, *xp, domains);
			if *exhaust {
				price.push("exhaust this".into());
			}
			(price, &**effect)
		}
		Effect::PayOr {
			energy,
			power,
			xp,
			effect,
			..
		} => return (price_words(*energy, power, *xp, domains), effect),
		Effect::IfYouDo {
			action,
			effect,
			cost: true,
		} => (vec![action_words(action)], &**effect),
		Effect::May { effect } => return priced(effect, domains),
		effect => return (Vec::new(), effect),
	};
	let (more, rest) = priced(rest, domains);
	price.extend(more);
	(price, rest)
}

/// How many runes a pick readies, and whether fewer may be, when that is what it offers.
fn runes_readied(modes: &[Effect]) -> Option<(u32, bool)> {
	let mut counts = Vec::new();
	for mode in modes {
		match mode {
			Effect::ReadyRunes {
				count: Some(count), ..
			} => counts.push(*count),
			mode if does_nothing(mode) => counts.push(0),
			_ => return None,
		}
	}
	let most = counts.iter().copied().max().filter(|most| *most > 0)?;
	Some((most, counts.iter().any(|count| *count < most)))
}

/// The answer that takes no card of a dig: "Play none", "Don't play it" for a lone card.
fn none_words(digging: &crate::state::Digging) -> &'static str {
	use crate::cards::DigTake;
	match digging.take {
		DigTake::Play | DigTake::PlayFree | DigTake::PlayIgnoringEnergy => {
			if digging.cards.len() == 1 {
				"Don't play it"
			} else {
				"Play none"
			}
		}
		DigTake::OwnerPlays => "Choose none",
		DigTake::Discard | DigTake::Recycle => "Choose none",
		_ => "Take none",
	}
}

/// What is done with the card a dig takes: the verb before it, and the words after it.
fn take_words(digging: &crate::state::Digging) -> (&'static str, String) {
	use crate::cards::DigTake;
	let after = match digging.take {
		DigTake::Hand => " into your hand".into(),
		DigTake::Play if digging.reduce > 0 => {
			format!(", then play it for {} Energy less", digging.reduce)
		}
		DigTake::Play => ", then play it".into(),
		DigTake::PlayFree => ", then play it, ignoring its cost".into(),
		DigTake::PlayIgnoringEnergy => {
			", ignoring its Energy cost (you must still pay its Power cost)".into()
		}
		DigTake::BanishUntilHold => " until its owner holds".into(),
		DigTake::Permit => ": you may play it until your next Ending Phase".into(),
		DigTake::OwnerPlays => ": they play it, ignoring its cost".into(),
		DigTake::Discard if digging.owner.is_some_and(|owner| owner != digging.player) => {
			": they discard it".into()
		}
		DigTake::Recycle | DigTake::Discard | DigTake::Keep | DigTake::Top => String::new(),
	};
	let verb = match digging.take {
		DigTake::Hand => "Take",
		DigTake::PlayIgnoringEnergy => "Play",
		DigTake::OwnerPlays => "Choose",
		DigTake::Recycle => "Recycle",
		DigTake::Discard if digging.owner.is_some_and(|owner| owner != digging.player) => "Choose",
		DigTake::Discard => "Discard",
		DigTake::Top => "Put on top:",
		DigTake::Play
		| DigTake::PlayFree
		| DigTake::BanishUntilHold
		| DigTake::Permit
		| DigTake::Keep => "Banish",
	};
	(verb, after)
}

/// `text` with its first letter in upper case (a button's label).
pub(super) fn capitalized(text: String) -> String {
	let mut letters = text.chars();
	letters
		.next()
		.map(|first| first.to_uppercase().chain(letters).collect())
		.unwrap_or_default()
}
