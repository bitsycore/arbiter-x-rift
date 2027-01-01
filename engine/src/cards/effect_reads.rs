//! What the rules ask of an `Effect` before running it: its parts, targets, slots and choices.

use super::*;

impl Effect {
	/// A group whose instruction is written for a unit while the group holds gear ("kill all
	/// gear" as "each gear: kill a unit"): it would do nothing to them.
	pub fn misses_its_group(&self) -> bool {
		self.parts().iter().any(|part| {
			let Effect::Each { group, effect, .. } = part else {
				return false;
			};
			let misses = |kind: &TargetKind| match group.what {
				Chooses::Gear | Chooses::Equipment => kind.what == Chooses::Unit,
				Chooses::UnitOrGear => matches!(kind.what, Chooses::Unit | Chooses::Gear),
				Chooses::Unit => kind.what == Chooses::Gear,
				_ => false,
			};
			effect.kinds().first().is_some_and(misses)
		})
	}

	/// An ability that Adds resources resolves at once (rules 430.2): an `add`, alone, counted,
	/// or for an amount paid ("Pay any amount of Energy to [Add] that much [Rainbow].").
	pub fn adds(&self) -> bool {
		match self {
			Effect::Add { .. } => true,
			Effect::PayAny { effect, .. }
			| Effect::Times { effect, .. }
			| Effect::Combatants { effect }
			| Effect::Pay { effect, .. } => effect.adds(),
			// "[Legion] — [Add] {1}.", "If this is [Empowered], [Add] {2} instead."
			Effect::If {
				effect, otherwise, ..
			} => effect.adds() && otherwise.as_ref().is_none_or(|other| other.adds()),
			_ => false,
		}
	}

	/// Its own instructions and the ones it contains (sequences, groups, wrappers).
	pub fn parts(&self) -> Vec<&Effect> {
		let mut parts = vec![self];
		match self {
			Effect::Then { steps } => parts.extend(steps.iter().flat_map(Effect::parts)),
			Effect::PayOr {
				effect, otherwise, ..
			} => {
				parts.extend(effect.parts());
				parts.extend(otherwise.parts());
			}
			Effect::Each { effect, .. }
			| Effect::Where { effect, .. }
			| Effect::May { effect }
			| Effect::Pay { effect, .. }
			| Effect::ThisCombat { effect }
			| Effect::SameBattlefield { effect }
			| Effect::Times { effect, .. }
			| Effect::UpTo { effect, .. }
			| Effect::ChosenPlayer { effect, .. }
			| Effect::EachPlayer { effect, .. }
			| Effect::ChooseOnResolve { effect }
			| Effect::AtEndOfTurn { effect }
			| Effect::DoThis { effect, .. }
			| Effect::BanishWithMe { effect, .. }
			| Effect::Later { effect, .. }
			| Effect::IfKillsIt { effect }
			| Effect::InsteadOfDying { effect, .. }
			| Effect::ItsController { effect, .. }
			| Effect::Combatants { effect }
			| Effect::AtBattlefield { effect, .. } => parts.extend(effect.parts()),
			Effect::IfYouDo { action, effect, .. } => {
				parts.extend(action.parts());
				parts.extend(effect.parts());
			}
			Effect::If {
				effect, otherwise, ..
			} => {
				parts.extend(effect.parts());
				parts.extend(otherwise.iter().flat_map(|otherwise| otherwise.parts()));
			}
			Effect::Choose { one, .. } | Effect::Picks { one, .. } => {
				parts.extend(one.iter().flat_map(Effect::parts))
			}
			Effect::RevealRune { cases } => {
				parts.extend(cases.iter().flat_map(|case| case.effect.parts()))
			}
			Effect::PayAny { effect, .. } => parts.extend(effect.parts()),
			Effect::Burn {
				unit: Some(effect), ..
			} => parts.extend(effect.parts()),
			Effect::Split { per_kill, .. } => {
				parts.extend(per_kill.iter().flat_map(|effect| effect.parts()))
			}
			Effect::Deal { .. }
			| Effect::Guess { .. }
			| Effect::RevealTop { .. }
			| Effect::RevealContest
			| Effect::MightBy { .. }
			| Effect::Replay { .. }
			| Effect::PickUp { .. }
			| Effect::Draw { .. }
			| Effect::Stun { .. }
			| Effect::Might { .. }
			| Effect::DoubleMight { .. }
			| Effect::KillSelf
			| Effect::BanishSelf
			| Effect::GainXp { .. }
			| Effect::Predict { .. }
			| Effect::Score { .. }
			| Effect::Burn { .. }
			| Effect::Kill { .. }
			| Effect::Spare { .. }
			| Effect::Disempower { .. }
			| Effect::BaseMight { .. }
			| Effect::Prevent { .. }
			| Effect::DoubleDamage { .. }
			| Effect::Heal { .. }
			| Effect::TakeControl { .. }
			| Effect::ReturnControl { .. }
			| Effect::RemoveBuff { .. }
			| Effect::ReplaceBattlefield { .. }
			| Effect::Borrow { .. }
			| Effect::BecomeCopy { .. }
			| Effect::Exhaust { .. }
			| Effect::Empower { .. }
			| Effect::PlayAnywhere
			| Effect::PreventSpellDamage
			| Effect::RecycleRunes { .. }
			| Effect::NextCostsLess { .. }
			| Effect::Equip { .. }
			| Effect::Attach { .. }
			| Effect::Ready { .. }
			| Effect::UnitGear { .. }
			| Effect::Weaponmaster { .. }
			| Effect::Put { .. }
			| Effect::Play { .. }
			| Effect::Dig { .. }
			| Effect::RevealHand { .. }
			| Effect::LookFacedown
			| Effect::ExtraTurn
			| Effect::BuffsGiveMore { .. }
			| Effect::DiscardCard { .. }
			| Effect::MightFrom { .. }
			| Effect::Detach { .. }
			| Effect::WinGame
			| Effect::ReadyRunes { .. }
			| Effect::ReadyLegend
			| Effect::ExhaustLegend
			| Effect::RevealUntil { .. }
			| Effect::TheRest { .. }
			| Effect::ChooseLegend
			| Effect::AddLegend { .. }
			| Effect::Token { .. }
			| Effect::Add { .. }
			| Effect::Discard { .. }
			| Effect::GiveBuff { .. }
			| Effect::Channel { .. }
			| Effect::GiveKeywords { .. }
			| Effect::DoubleKeyword { .. }
			| Effect::Counter { .. }
			| Effect::TakeSpell { .. }
			| Effect::KillWeaker { .. }
			| Effect::MightTo { .. }
			| Effect::Move { .. }
			| Effect::SwapPlaces { .. }
			| Effect::Trade { .. }
			| Effect::SwapMight { .. }
			| Effect::UnitsEnterReady
			| Effect::FreeHides
			| Effect::SpendBuff
			| Effect::ReturnChampion
			| Effect::ConquerEffects
			| Effect::CantPlay { .. } => {}
		}
		parts
	}

	/// The target kind written on this single instruction (`me` and `it` included), if it has
	/// exactly one. Wrappers and sequences have none of their own.
	pub fn target_kind(&self) -> Option<TargetKind> {
		match self {
			// The unit whose Might it deals is written too.
			Effect::Deal {
				amount: Amount::MightOf { .. },
				..
			}
			| Effect::DoubleMight { of: Some(_), .. }
			| Effect::BecomeCopy { .. } => None,
			Effect::Deal { target, .. }
			| Effect::Stun { target }
			| Effect::Might { target, .. }
			| Effect::DoubleMight { target, of: None }
			| Effect::Split { from: target, .. }
			| Effect::Kill { target }
			| Effect::Spare { target }
			| Effect::Disempower { target }
			| Effect::Empower { target }
			| Effect::BaseMight { target, .. }
			| Effect::Prevent { target, .. }
			| Effect::DoubleDamage { target }
			| Effect::Heal { target }
			| Effect::TakeControl { target, .. }
			| Effect::ReturnControl { target }
			| Effect::RemoveBuff { target }
			| Effect::ReplaceBattlefield { target, .. }
			| Effect::Borrow { target }
			| Effect::Exhaust { target }
			| Effect::InsteadOfDying { target, .. }
			| Effect::Ready { target }
			| Effect::UnitGear { target }
			| Effect::Weaponmaster { target }
			| Effect::Put { target, .. }
			| Effect::Play { target, .. }
			| Effect::GiveBuff { target }
			| Effect::GiveKeywords { target, .. }
			| Effect::DoubleKeyword { target, .. }
			| Effect::Counter { target, .. }
			| Effect::TakeSpell { target }
			| Effect::Move { target, .. }
			| Effect::SwapPlaces {
				target,
				other: None,
				..
			}
			| Effect::DiscardCard { target }
			| Effect::Detach { target, .. }
			| Effect::MightBy { target, .. }
			| Effect::Equip { target } => Some(*target),
			Effect::Draw { .. }
			| Effect::Picks { .. }
			| Effect::PayAny { .. }
			| Effect::Guess { .. }
			| Effect::RevealTop { .. }
			| Effect::RevealContest
			| Effect::RevealRune { .. }
			| Effect::Replay { .. }
			| Effect::PickUp { .. }
			| Effect::Dig { .. }
			| Effect::RevealHand { .. }
			| Effect::LookFacedown
			| Effect::ExtraTurn
			| Effect::BuffsGiveMore { .. }
			| Effect::WinGame
			| Effect::ReadyRunes { .. }
			| Effect::ReadyLegend
			| Effect::ExhaustLegend
			| Effect::RevealUntil { .. }
			| Effect::TheRest { .. }
			| Effect::ChooseLegend
			| Effect::AddLegend { .. }
			| Effect::AtEndOfTurn { .. }
			| Effect::DoThis { .. }
			| Effect::Later { .. }
			| Effect::BanishWithMe { .. }
			| Effect::IfKillsIt { .. }
			| Effect::KillSelf
			| Effect::BanishSelf
			| Effect::GainXp { .. }
			| Effect::Predict { .. }
			| Effect::Score { .. }
			| Effect::Burn { .. }
			| Effect::PlayAnywhere
			| Effect::PreventSpellDamage
			| Effect::RecycleRunes { .. }
			| Effect::NextCostsLess { .. }
			| Effect::Token { .. }
			| Effect::Add { .. }
			| Effect::Discard { .. }
			| Effect::Channel { .. }
			| Effect::UnitsEnterReady
			| Effect::FreeHides
			| Effect::ReturnChampion
			| Effect::ConquerEffects
			| Effect::CantPlay { .. }
			| Effect::Each { .. }
			| Effect::Then { .. }
			| Effect::Where { .. }
			| Effect::May { .. }
			| Effect::Pay { .. }
			| Effect::PayOr { .. }
			| Effect::SpendBuff
			| Effect::ThisCombat { .. }
			| Effect::SameBattlefield { .. }
			| Effect::MightFrom { .. }
			| Effect::KillWeaker { .. }
			| Effect::MightTo { .. }
			| Effect::ItsController { .. }
			| Effect::Combatants { .. }
			| Effect::AtBattlefield { .. }
			| Effect::If { .. }
			| Effect::Trade { .. }
			| Effect::SwapMight { .. }
			| Effect::IfYouDo { .. }
			| Effect::Times { .. }
			| Effect::UpTo { .. }
			| Effect::ChosenPlayer { .. }
			| Effect::EachPlayer { .. }
			| Effect::ChooseOnResolve { .. }
			| Effect::Attach { .. }
			| Effect::SwapPlaces { other: Some(_), .. }
			| Effect::Choose { .. } => None,
		}
	}

	/// The target kinds written on it, in order, `me` and `it` included: one per targeting
	/// instruction, two for `trade`; a sequence lists its steps' kinds.
	///
	/// Not counted, by design (the recognizer only builds them without a target of their own):
	/// the unit instruction of `each` (each member is its target), the one done by
	/// `its_controller`, and what follows `if_you_do`.
	pub fn kinds(&self) -> Vec<TargetKind> {
		match self {
			Effect::Counter {
				target,
				chooses: Some(first),
				..
			} => vec![*first, *target],
			Effect::Trade { target, other } => vec![*target, *other],
			Effect::BecomeCopy { of, attached: true } => vec![*of],
			Effect::BecomeCopy {
				of,
				attached: false,
			} => vec![TargetKind::IT, *of],
			Effect::SwapPlaces {
				target,
				other: Some(other),
				..
			} => vec![*target, *other],
			Effect::Attach { target, to, .. } => vec![*target, *to],
			// rules: move.first-target. It also sees the first target chosen.
			Effect::Move {
				target,
				to: MoveTo::First,
			} => vec![*target, TargetKind::FIRST],
			// The unit that deals it, then the units it is split among (rule 355.14).
			Effect::Split {
				from,
				target,
				amount,
				..
			} => (*from != TargetKind::ME)
				.then_some(*from)
				.into_iter()
				.chain((0..amount.unwrap_or(Effect::SPLIT_UNITS)).map(|_| *target))
				.collect(),
			Effect::SwapMight { target } => vec![*target, *target],
			Effect::Times {
				count: Amount::Fixed(count),
				effect,
			}
			| Effect::UpTo { count, effect, .. } => {
				let kinds = effect.kinds();
				(0..*count).flat_map(|_| kinds.clone()).collect()
			}
			// Counted as it resolves: its target, if any, is chosen once and done that many
			// times ("Give a unit -1 Might this turn for each …").
			Effect::Times { effect, .. } => effect.kinds(),
			// `me` is the source: it takes no target, so a group can give each member as the
			// target ("to all enemy units here").
			Effect::Deal {
				amount: Amount::MightOf {
					might_of: TargetKind::ME,
				},
				target,
			} => vec![*target],
			Effect::Deal {
				amount: Amount::MightOf { might_of },
				target,
			} => vec![*might_of, *target],
			// "Choose a friendly gear. Deal damage equal to its Energy cost to …".
			Effect::Deal {
				amount: Amount::EnergyCost { energy_cost },
				target,
			} if energy_cost.what == Chooses::Gear => vec![*energy_cost, *target],
			// "deal damage equal to its [Shield] to …": the unit read, then the unit hit.
			Effect::Deal {
				amount: Amount::KeywordOf { keyword_of, .. },
				target,
			} if *keyword_of != TargetKind::ME => vec![*keyword_of, *target],
			Effect::DoubleMight {
				target,
				of: Some(of),
			} => vec![*of, *target],
			Effect::MightFrom { from, target, .. } => vec![*from, *target],
			Effect::KillWeaker { than, target } => vec![*than, *target],
			Effect::MightTo { target, from } => vec![*target, *from],
			Effect::Then { steps } => steps.iter().flat_map(Effect::kinds).collect(),
			Effect::Where { effect, .. }
			| Effect::May { effect }
			| Effect::Pay { effect, .. }
			| Effect::PayOr { effect, .. }
			| Effect::ThisCombat { effect }
			| Effect::SameBattlefield { effect }
			| Effect::PayAny { effect, .. }
			| Effect::AtBattlefield { effect, .. } => effect.kinds(),
			// The target a mode acts on is chosen before the choice.
			Effect::Picks { one, .. } => one.iter().flat_map(Effect::kinds).collect(),
			Effect::IfYouDo { action, effect, .. } => {
				let mut kinds = action.kinds();
				kinds.extend(effect.kinds());
				kinds
			}
			Effect::If {
				effect, otherwise, ..
			} => {
				let kinds = effect.kinds();
				match otherwise {
					Some(otherwise) if kinds.is_empty() => otherwise.kinds(),
					_ => kinds,
				}
			}
			Effect::Each {
				weaker_than: Some(than),
				..
			} => vec![*than],
			// A mode's targets are chosen once it is the ability.
			Effect::Each { .. }
			| Effect::ItsController { .. }
			| Effect::Combatants { .. }
			| Effect::ChosenPlayer { .. }
			| Effect::EachPlayer { .. }
			| Effect::ChooseOnResolve { .. }
			| Effect::RevealRune { .. }
			| Effect::Choose { .. } => Vec::new(),
			Effect::Deal { .. }
			| Effect::Guess { .. }
			| Effect::RevealTop { .. }
			| Effect::RevealContest
			| Effect::MightBy { .. }
			| Effect::Replay { .. }
			| Effect::PickUp { .. }
			| Effect::Draw { .. }
			| Effect::Stun { .. }
			| Effect::Might { .. }
			| Effect::DoubleMight { .. }
			| Effect::KillSelf
			| Effect::BanishSelf
			| Effect::GainXp { .. }
			| Effect::Predict { .. }
			| Effect::Score { .. }
			| Effect::Burn { .. }
			| Effect::Kill { .. }
			| Effect::Spare { .. }
			| Effect::Disempower { .. }
			| Effect::BaseMight { .. }
			| Effect::Prevent { .. }
			| Effect::DoubleDamage { .. }
			| Effect::Heal { .. }
			| Effect::TakeControl { .. }
			| Effect::ReturnControl { .. }
			| Effect::RemoveBuff { .. }
			| Effect::ReplaceBattlefield { .. }
			| Effect::Borrow { .. }
			| Effect::Exhaust { .. }
			| Effect::InsteadOfDying { .. }
			| Effect::Empower { .. }
			| Effect::PlayAnywhere
			| Effect::PreventSpellDamage
			| Effect::RecycleRunes { .. }
			| Effect::NextCostsLess { .. }
			| Effect::Equip { .. }
			| Effect::Ready { .. }
			| Effect::UnitGear { .. }
			| Effect::Weaponmaster { .. }
			| Effect::Put { .. }
			| Effect::Play { .. }
			| Effect::Dig { .. }
			| Effect::RevealHand { .. }
			| Effect::LookFacedown
			| Effect::ExtraTurn
			| Effect::BuffsGiveMore { .. }
			| Effect::DiscardCard { .. }
			| Effect::Detach { .. }
			| Effect::WinGame
			| Effect::ReadyRunes { .. }
			| Effect::ReadyLegend
			| Effect::ExhaustLegend
			| Effect::RevealUntil { .. }
			| Effect::TheRest { .. }
			| Effect::ChooseLegend
			| Effect::AddLegend { .. }
			| Effect::AtEndOfTurn { .. }
			| Effect::DoThis { .. }
			| Effect::Later { .. }
			| Effect::BanishWithMe { .. }
			| Effect::IfKillsIt { .. }
			| Effect::Token { .. }
			| Effect::Add { .. }
			| Effect::Discard { .. }
			| Effect::GiveBuff { .. }
			| Effect::Channel { .. }
			| Effect::GiveKeywords { .. }
			| Effect::DoubleKeyword { .. }
			| Effect::Counter { .. }
			| Effect::TakeSpell { .. }
			| Effect::Move { .. }
			| Effect::SwapPlaces { .. }
			| Effect::UnitsEnterReady
			| Effect::FreeHides
			| Effect::SpendBuff
			| Effect::ReturnChampion
			| Effect::ConquerEffects
			| Effect::CantPlay { .. } => self.target_kind().into_iter().collect(),
		}
	}

	/// The instruction a spell runs: the chosen modes of "Choose one —" / "Choose two —"
	/// (`None` until all are chosen), in the printed order, else the effect itself (rules:
	/// play.mode).
	pub fn mode(&self, modes: &[u8]) -> Option<std::borrow::Cow<'_, Effect>> {
		use std::borrow::Cow;
		match self {
			Effect::Choose { one, count, .. } => {
				if modes.len() < *count as usize {
					return None;
				}
				let mut chosen: Vec<u8> = modes.to_vec();
				chosen.sort_unstable();
				match chosen.as_slice() {
					[only] => one.get(*only as usize).map(Cow::Borrowed),
					_ => Some(Cow::Owned(Effect::Then {
						steps: chosen
							.iter()
							.filter_map(|mode| one.get(*mode as usize).cloned())
							.collect(),
					})),
				}
			}
			_ => Some(Cow::Borrowed(self)),
		}
	}

	/// The units a unit's Might may be split among at most (the amount is not known as the
	/// targets are chosen).
	pub const SPLIT_UNITS: u32 = 8;

	/// "any number of" targets: `up_to` this many, more than a location ever holds in play.
	pub const ANY_NUMBER: u32 = 40;

	/// The targets chosen as it is played, in order (at most two are offered). The single
	/// source of what an effect chooses: `target`, `filter` and `optional_target` read it.
	pub fn slots(&self) -> Vec<TargetSlot> {
		match self {
			// rule 355.14: the units damage is split among are targets, chosen as it is played:
			// one at least (none for "any number of"), no more than the damage there is.
			Effect::Split { from, or_none, .. } => {
				let dealer = usize::from(*from != TargetKind::ME);
				self.kinds()
					.into_iter()
					.enumerate()
					.map(|(index, kind)| TargetSlot {
						kind,
						filter: None,
						optional: index > dealer || (*or_none && index == dealer),
						pairing: Pairing::Distinct,
						group: index > dealer,
						level: 0,
						arrives: None,
					})
					.collect()
			}
			Effect::MightTo { target, from } => {
				// "Increase my Might to its Might": the source is not chosen.
				[(*target, Pairing::Distinct), (*from, Pairing::Distinct)]
					.into_iter()
					.filter(|(kind, _)| *kind != TargetKind::ME)
					.map(|(kind, pairing)| TargetSlot {
						kind,
						filter: None,
						optional: false,
						pairing,
						group: false,
						level: 0,
						arrives: None,
					})
					.collect()
			}
			Effect::KillWeaker { than, target } => {
				[(*than, Pairing::Distinct), (*target, Pairing::LessMight)]
					.map(|(kind, pairing)| TargetSlot {
						kind,
						filter: None,
						optional: false,
						pairing,
						group: false,
						level: 0,
						arrives: None,
					})
					.to_vec()
			}
			Effect::Counter {
				target,
				chooses: Some(first),
				..
			} => [
				(*first, Pairing::Distinct),
				(*target, Pairing::ChoosesFirst),
			]
			.map(|(kind, pairing)| TargetSlot {
				kind,
				filter: None,
				optional: false,
				pairing,
				group: false,
				level: 0,
				arrives: None,
			})
			.to_vec(),
			Effect::Attach {
				target,
				to,
				or_detach: true,
			} => [(*target, Pairing::Distinct), (*to, Pairing::SameController)]
				.map(|(kind, pairing)| TargetSlot {
					kind,
					filter: None,
					optional: false,
					pairing,
					group: false,
					level: 0,
					arrives: None,
				})
				.to_vec(),
			Effect::SwapPlaces {
				target,
				other: Some(other),
				..
			} => [
				(*target, Pairing::Distinct),
				(*other, Pairing::OtherLocation),
			]
			.map(|(kind, pairing)| TargetSlot {
				kind,
				filter: None,
				optional: false,
				pairing,
				group: false,
				level: 0,
				arrives: None,
			})
			.to_vec(),
			Effect::SwapMight { target } => [Pairing::Distinct, Pairing::SameBattlefield]
				.map(|pairing| TargetSlot {
					kind: *target,
					filter: None,
					optional: false,
					pairing,
					group: false,
					level: 0,
					arrives: None,
				})
				.to_vec(),
			Effect::Times {
				count: Amount::Fixed(count),
				effect,
			} => {
				let slots = effect.slots();
				// "Recycle 3 from your trash": a card that left is not there for the next time;
				// "Do this 2 times: Deal 3 to a unit" may choose the same one.
				let leaves = matches!(**effect, Effect::Put { .. });
				(0..*count)
					.flat_map(|time| {
						slots.iter().map(move |slot| TargetSlot {
							pairing: if time == 0 {
								slot.pairing
							} else if leaves {
								Pairing::Distinct
							} else {
								Pairing::MaySame
							},
							group: leaves && time > 0,
							..*slot
						})
					})
					.collect()
			}
			Effect::UpTo {
				count,
				same_location,
				total_might,
				each_location,
				effect,
			} => {
				let slots = effect.slots();
				(0..*count)
					.flat_map(|time| {
						slots.iter().map(move |slot| TargetSlot {
							optional: true,
							pairing: if let Some(most) = total_might {
								Pairing::TotalMight(*most)
							} else if *same_location && time > 0 {
								Pairing::SameLocation
							} else if *each_location {
								Pairing::EachLocation
							} else {
								Pairing::Distinct
							},
							group: time > 0,
							..*slot
						})
					})
					.collect()
			}
			Effect::Then { steps } => steps.iter().flat_map(Effect::slots).collect(),
			Effect::SameBattlefield { effect } => effect
				.slots()
				.into_iter()
				.enumerate()
				.map(|(index, slot)| TargetSlot {
					pairing: if index == 0 {
						slot.pairing
					} else {
						Pairing::SameBattlefield
					},
					..slot
				})
				.collect(),
			Effect::Pay { effect, .. }
			| Effect::PayOr { effect, .. }
			| Effect::ThisCombat { effect }
			| Effect::AtBattlefield { effect, .. }
			| Effect::PayAny { effect, .. }
			| Effect::ChosenPlayer { effect, .. } => effect.slots(),
			Effect::Picks { one, .. } => one.iter().flat_map(Effect::slots).collect(),
			Effect::IfYouDo { action, effect, .. } => {
				let mut slots = action.slots();
				slots.extend(effect.slots());
				slots
			}
			Effect::May { effect } => effect
				.slots()
				.into_iter()
				.map(|slot| TargetSlot {
					optional: true,
					..slot
				})
				.collect(),
			// The filter is the first target's ("an equipped friendly unit"), checked again as
			// it resolves.
			Effect::Where { filter, effect } => effect
				.slots()
				.into_iter()
				.enumerate()
				.map(|(index, slot)| TargetSlot {
					filter: if index == 0 {
						Some(*filter)
					} else {
						slot.filter
					},
					..slot
				})
				.collect(),
			// rules: keyword.level. "[Level 6] — Stun an enemy unit.": chosen with 6 XP only.
			Effect::If {
				condition: Logic::Is(Check::Level { xp }),
				effect,
				otherwise: None,
			} => effect
				.slots()
				.into_iter()
				.map(|slot| TargetSlot {
					level: *xp,
					// An instruction of its own, which does not say "another": the one an
					// earlier instruction chose too ("Move an enemy unit." before it).
					pairing: Pairing::MaySame,
					..slot
				})
				.collect(),
			Effect::If {
				effect, otherwise, ..
			} => {
				let slots = effect.slots();
				match otherwise {
					Some(otherwise) if slots.is_empty() => otherwise.slots(),
					_ => slots,
				}
			}
			Effect::Deal { .. }
			| Effect::Guess { .. }
			| Effect::RevealTop { .. }
			| Effect::RevealContest
			| Effect::RevealRune { .. }
			| Effect::MightBy { .. }
			| Effect::Replay { .. }
			| Effect::PickUp { .. }
			| Effect::Draw { .. }
			| Effect::Stun { .. }
			| Effect::Might { .. }
			| Effect::DoubleMight { .. }
			| Effect::KillSelf
			| Effect::BanishSelf
			| Effect::GainXp { .. }
			| Effect::Predict { .. }
			| Effect::Score { .. }
			| Effect::Burn { .. }
			| Effect::Kill { .. }
			| Effect::Spare { .. }
			| Effect::Disempower { .. }
			| Effect::BaseMight { .. }
			| Effect::Prevent { .. }
			| Effect::DoubleDamage { .. }
			| Effect::Heal { .. }
			| Effect::TakeControl { .. }
			| Effect::ReturnControl { .. }
			| Effect::RemoveBuff { .. }
			| Effect::ReplaceBattlefield { .. }
			| Effect::Borrow { .. }
			| Effect::BecomeCopy { .. }
			| Effect::Exhaust { .. }
			| Effect::InsteadOfDying { .. }
			| Effect::Empower { .. }
			| Effect::PlayAnywhere
			| Effect::PreventSpellDamage
			| Effect::RecycleRunes { .. }
			| Effect::NextCostsLess { .. }
			| Effect::Equip { .. }
			| Effect::Ready { .. }
			| Effect::UnitGear { .. }
			| Effect::Weaponmaster { .. }
			| Effect::Put { .. }
			| Effect::Play { .. }
			| Effect::Dig { .. }
			| Effect::RevealHand { .. }
			| Effect::LookFacedown
			| Effect::ExtraTurn
			| Effect::BuffsGiveMore { .. }
			| Effect::DiscardCard { .. }
			| Effect::MightFrom { .. }
			| Effect::Detach { .. }
			| Effect::WinGame
			| Effect::ReadyRunes { .. }
			| Effect::ReadyLegend
			| Effect::ExhaustLegend
			| Effect::RevealUntil { .. }
			| Effect::TheRest { .. }
			| Effect::ChooseLegend
			| Effect::AddLegend { .. }
			| Effect::AtEndOfTurn { .. }
			| Effect::DoThis { .. }
			| Effect::Later { .. }
			| Effect::BanishWithMe { .. }
			| Effect::IfKillsIt { .. }
			| Effect::Each { .. }
			| Effect::Token { .. }
			| Effect::Add { .. }
			| Effect::Discard { .. }
			| Effect::GiveBuff { .. }
			| Effect::Channel { .. }
			| Effect::GiveKeywords { .. }
			| Effect::DoubleKeyword { .. }
			| Effect::Counter { .. }
			| Effect::TakeSpell { .. }
			| Effect::Move { .. }
			| Effect::SwapPlaces { .. }
			| Effect::ItsController { .. }
			| Effect::Combatants { .. }
			| Effect::EachPlayer { .. }
			| Effect::ChooseOnResolve { .. }
			| Effect::Choose { .. }
			| Effect::Trade { .. }
			| Effect::Attach { .. }
			| Effect::UnitsEnterReady
			| Effect::FreeHides
			| Effect::SpendBuff
			| Effect::ReturnChampion
			| Effect::ConquerEffects
			| Effect::CantPlay { .. }
			| Effect::Times { .. } => self
				.kinds()
				.into_iter()
				.filter(|kind| {
					!matches!(*kind, TargetKind::ME | TargetKind::IT | TargetKind::FIRST)
				})
				.map(|kind| TargetSlot {
					kind,
					filter: None,
					optional: false,
					pairing: Pairing::Distinct,
					group: false,
					level: 0,
					arrives: match self {
						Effect::Move {
							to: to @ (MoveTo::Here | MoveTo::Base),
							..
						} => Some(*to),
						_ => None,
					},
				})
				.collect(),
		}
	}

	/// Whether one of its instructions is done on "it", what made its ability trigger.
	pub fn acts_on_it(&self) -> bool {
		self.parts().iter().any(|part| {
			matches!(
				part,
				Effect::ItsController { .. }
					| Effect::Later { .. }
					| Effect::BanishWithMe { .. }
					| Effect::IfKillsIt { .. }
					| Effect::Move {
						to: MoveTo::There | MoveTo::WithIt,
						..
					}
					| Effect::BaseMight {
						amount: Amount::EnergyCost {
							energy_cost: TargetKind::IT
						},
						..
					}
			) || part.parts().len() == 1 && part.kinds().contains(&TargetKind::IT)
		})
	}

	/// Refers to its source ("me") or the source's battlefield ("here"): only for permanents.
	/// A spell may still put itself somewhere ("Banish this.").
	pub fn needs_source(&self) -> bool {
		self.refers_to_source(false)
	}

	/// Like `needs_source`, for a battlefield's own abilities: a target it chooses "here" is at
	/// that battlefield ("you may move a friendly unit here to base").
	pub fn needs_source_beyond_here(&self) -> bool {
		self.refers_to_source(true)
	}

	fn refers_to_source(&self, chosen_here: bool) -> bool {
		// "… at a battlefield": the chosen battlefield is "here" for a group in it.
		if let Effect::AtBattlefield { effect, .. } = self
			&& let Effect::Each { group, effect, .. } = &**effect
			&& !group.other
		{
			return effect.refers_to_source(chosen_here);
		}
		self.parts().iter().any(|part| {
			// Single instructions only: a wrapper's kinds are its parts', checked on their own.
			let single = part.parts().len() == 1;
			let itself =
				matches!(part, Effect::Put { target: TargetKind::ME, to } if *to != PutTo::Base);
			single
				&& !itself
				&& part.kinds().into_iter().any(|kind| {
					kind == TargetKind::ME || (kind.here() && !chosen_here) || kind.other()
				})
				|| matches!(part, Effect::Each { group, .. } if group.place == TargetPlace::Here || group.other)
				|| matches!(part, Effect::Pay { exhaust: true, .. })
				|| matches!(
					part,
					Effect::Deal {
						amount: Amount::MightOf {
							might_of: TargetKind::ME
						},
						..
					}
				)
		})
	}

	/// The kind of the first target it chooses (never `me` or `it`).
	pub fn target(&self) -> Option<TargetKind> {
		self.slots().first().map(|slot| slot.kind)
	}

	/// The filter on the first target it chooses, if it has one.
	pub fn filter(&self) -> Option<TargetFilter> {
		self.slots().first().and_then(|slot| slot.filter)
	}

	/// A battlefield is chosen as it is played ("… all enemy units at a battlefield").
	pub fn chooses_battlefield(&self) -> bool {
		let parts = self.parts();
		// "At end of turn, play … to a single battlefield": chosen then, not now.
		let later = parts.iter().any(
			|part| matches!(part, Effect::AtEndOfTurn { effect } if effect.chooses_battlefield()),
		);
		!later
			&& parts
				.iter()
				.any(|part| matches!(part, Effect::AtBattlefield { .. }))
	}

	/// Its battlefield is chosen after the moves' destinations, not shared with them.
	pub fn battlefield_apart(&self) -> bool {
		self.chooses_battlefield()
			&& self
				.parts()
				.iter()
				.any(|part| matches!(part, Effect::AtBattlefield { apart: true, .. }))
	}

	/// For each move whose destination is chosen as it is played, in order, the target slot of
	/// the unit it moves ("Move a friendly unit, then move an enemy unit.": 0 and 1; rule 355.4).
	pub fn destination_slots(&self) -> Vec<usize> {
		let Effect::Then { steps } = self else {
			return if self.chooses_destination() {
				vec![0]
			} else {
				Vec::new()
			};
		};
		let mut slots = Vec::new();
		let mut slot: usize = 0;
		for step in steps {
			if step.chooses_destination() {
				// "Move it": the unit chosen last.
				let chosen = step.kinds().first().is_some_and(|kind| {
					![TargetKind::IT, TargetKind::ME, TargetKind::FIRST].contains(kind)
				});
				slots.push(if chosen { slot } else { slot.saturating_sub(1) });
			}
			slot += step.slots().len();
		}
		slots
	}

	/// "You may move any number of your token units here.": with every target left out, it does
	/// nothing at all, and it costs nothing.
	pub fn only_acts_on_optional_targets(&self) -> bool {
		match self {
			Effect::UpTo { effect, .. } => effect.acts_on_its_target_alone(),
			Effect::Where { effect, .. } | Effect::May { effect } => {
				effect.only_acts_on_optional_targets()
			}
			_ => false,
		}
	}

	/// One instruction on a chosen target, and nothing else.
	fn acts_on_its_target_alone(&self) -> bool {
		match self {
			Effect::Where { effect, .. } => effect.acts_on_its_target_alone(),
			_ => self.parts().len() == 1 && self.slots().len() == 1,
		}
	}

	/// "They must move a unit they control to my battlefield": its source must be at one
	/// (rule 355.4).
	pub fn moves_here(&self) -> bool {
		self.parts().iter().any(|part| {
			matches!(
				part,
				Effect::Move {
					to: MoveTo::Here,
					..
				}
			)
		})
	}

	/// A destination is chosen as it is played ("Move an enemy unit.").
	pub fn chooses_destination(&self) -> bool {
		self.parts().iter().any(|part| {
			matches!(
				part,
				Effect::Move {
					to: MoveTo::Chosen
						| MoveTo::YourBattlefield
						| MoveTo::WithYourUnits
						| MoveTo::Open
						| MoveTo::Battlefield
						| MoveTo::Enemy
						| MoveTo::Outmatched
						| MoveTo::WithAllies
						| MoveTo::ToOrFromBase,
					..
				}
			)
		})
	}

	/// "Move me to an occupied enemy battlefield": its own source goes to a place it chooses.
	pub fn moves_me(&self) -> bool {
		self.chooses_destination()
			&& self.parts().iter().any(
				|part| matches!(part, Effect::Move { target, .. } if *target == TargetKind::ME),
			)
	}

	/// The rule of the destination it chooses (`MoveTo::Chosen`: any).
	pub fn destination_rule(&self) -> MoveTo {
		self.parts()
			.iter()
			.find_map(|part| match part {
				Effect::Move {
					to:
						to @ (MoveTo::YourBattlefield
						| MoveTo::WithYourUnits
						| MoveTo::Open
						| MoveTo::Battlefield
						| MoveTo::Enemy
						| MoveTo::Outmatched
						| MoveTo::WithAllies
						| MoveTo::ToOrFromBase),
					..
				} => Some(*to),
				_ => None,
			})
			.unwrap_or(MoveTo::Chosen)
	}

	/// One of its targets may be left out ("You may kill a gear. Draw 1.").
	/// The side of the player it chooses ("choose an opponent": enemy), if it chooses one.
	pub fn player_choice(&self) -> Option<Side> {
		self.parts().iter().find_map(|part| match part {
			Effect::ChosenPlayer { side, .. } => Some(*side),
			_ => None,
		})
	}

	pub fn optional_target(&self) -> bool {
		self.slots().iter().any(|slot| slot.optional)
	}
}
