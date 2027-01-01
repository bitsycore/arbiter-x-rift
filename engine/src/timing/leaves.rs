//! Effects that do one thing (`deal`, `draw`, `put`, `move`, `token`, …): `execute_leaf`.

use super::*;

impl Ctx<'_> {
	/// Executes one instruction that holds no other (a leaf of `execute`); `true` if it was
	/// Ignored (no legal target).
	pub(super) fn execute_leaf(&mut self, item: &ChainItem, effect: &Effect) -> bool {
		match effect {
			Effect::Deal { .. }
			| Effect::KillSelf
			| Effect::BanishSelf
			| Effect::Stun { .. }
			| Effect::Kill { .. }
			| Effect::Heal { .. }
			| Effect::InsteadOfDying { .. }
			| Effect::DoubleDamage { .. }
			| Effect::Prevent { .. }
			| Effect::KillWeaker { .. }
			| Effect::Split { .. }
			| Effect::IfKillsIt { .. }
			| Effect::PreventSpellDamage => self.leaf_damage(item, effect),
			Effect::Might { .. }
			| Effect::DoubleMight { .. }
			| Effect::RemoveBuff { .. }
			| Effect::BaseMight { .. }
			| Effect::Disempower { .. }
			| Effect::Empower { .. }
			| Effect::GiveKeywords { .. }
			| Effect::DoubleKeyword { .. }
			| Effect::MightTo { .. }
			| Effect::SwapMight { .. }
			| Effect::Weaponmaster { .. }
			| Effect::GiveBuff { .. }
			| Effect::BuffsGiveMore { .. }
			| Effect::MightFrom { .. }
			| Effect::MightBy { .. } => self.leaf_might(item, effect),
			Effect::Draw { .. }
			| Effect::ReturnChampion
			| Effect::Burn { .. }
			| Effect::Predict { .. }
			| Effect::TakeSpell { .. }
			| Effect::Dig { .. }
			| Effect::RevealHand { .. }
			| Effect::RevealUntil { .. }
			| Effect::Spare { .. }
			| Effect::TheRest { .. }
			| Effect::BanishWithMe { .. }
			| Effect::Put { .. }
			| Effect::Discard { .. }
			| Effect::DiscardCard { .. }
			| Effect::Guess { .. }
			| Effect::RevealTop { .. }
			| Effect::RevealContest
			| Effect::PickUp { .. } => self.leaf_cards(item, effect),
			Effect::Borrow { .. }
			| Effect::BecomeCopy { .. }
			| Effect::ReplaceBattlefield { .. }
			| Effect::Exhaust { .. }
			| Effect::TakeControl { .. }
			| Effect::ReturnControl { .. }
			| Effect::Equip { .. }
			| Effect::SwapPlaces { .. }
			| Effect::Move { .. }
			| Effect::Attach { .. }
			| Effect::Trade { .. }
			| Effect::LookFacedown
			| Effect::Token { .. }
			| Effect::Ready { .. }
			| Effect::UnitGear { .. }
			| Effect::Detach { .. } => self.leaf_board(item, effect),
			Effect::CantPlay { .. }
			| Effect::FreeHides
			| Effect::Counter { .. }
			| Effect::Play { .. }
			| Effect::ReadyRunes { .. }
			| Effect::PlayAnywhere
			| Effect::RecycleRunes { .. }
			| Effect::NextCostsLess { .. }
			| Effect::Add { .. }
			| Effect::Channel { .. }
			| Effect::Replay { .. } => self.leaf_plays(item, effect),
			Effect::ConquerEffects
			| Effect::UnitsEnterReady
			| Effect::ExtraTurn
			| Effect::WinGame
			| Effect::Score { .. }
			| Effect::GainXp { .. }
			| Effect::ExhaustLegend
			| Effect::ChooseLegend
			| Effect::AddLegend { .. }
			| Effect::ReadyLegend
			| Effect::Later { .. }
			| Effect::DoThis { .. }
			| Effect::AtEndOfTurn { .. } => self.leaf_turn(item, effect),
			Effect::Then { .. }
			| Effect::Picks { .. }
			| Effect::PayAny { .. }
			| Effect::RevealRune { .. }
			| Effect::Each { .. }
			| Effect::Where { .. }
			| Effect::May { .. }
			| Effect::Pay { .. }
			| Effect::PayOr { .. }
			| Effect::SpendBuff
			| Effect::IfYouDo { .. }
			| Effect::Times { .. }
			| Effect::ThisCombat { .. }
			| Effect::SameBattlefield { .. }
			| Effect::UpTo { .. }
			| Effect::ChosenPlayer { .. }
			| Effect::EachPlayer { .. }
			| Effect::ChooseOnResolve { .. }
			| Effect::ItsController { .. }
			| Effect::Combatants { .. }
			| Effect::AtBattlefield { .. }
			| Effect::If { .. } => unreachable!("wrappers run in `execute`"),
			// The mode was chosen as it went on the chain: the chain item holds that mode.
			Effect::Choose { .. } => true,
		}
	}
}
