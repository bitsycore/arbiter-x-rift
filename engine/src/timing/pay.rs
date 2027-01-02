//! Paying costs (Energy, Power, payment prompts) and Hide.

use super::*;

impl Ctx<'_> {
	/// Pays a cost (rules: cost.pay): Energy, then Power, recycling runes of the `recycle`
	/// domains (one of `power_options`). Runes recycled for Power are exhausted for Energy first,
	/// so the runes that stay keep their Energy for later.
	pub(super) fn pay_cost(
		&mut self,
		player: PlayerId,
		energy: u32,
		symbols: &[Power],
		card_domains: &[Domain],
		recycle: &[Domain],
	) {
		self.pay_cost_for(
			player,
			energy,
			symbols,
			card_domains,
			recycle,
			Paying::Other,
		);
	}

	/// `pay_cost` for a cost that pays for `paying`: restricted [A] goes first.
	pub(super) fn pay_cost_for(
		&mut self,
		player: PlayerId,
		energy: u32,
		symbols: &[Power],
		card_domains: &[Domain],
		recycle: &[Domain],
		paying: Paying,
	) {
		let (from_pool, mut any, _) =
			pool_power(&self.state, player, symbols, card_domains, paying);
		let rune_pool = &mut self.state.player_mut(player).rune_pool;
		// rules: add.units-or-gear. [A] only for gear is spent before [A] for units or gear.
		if matches!(paying, Paying::GearPlay | Paying::UnitGear) {
			let used = rune_pool.gear_any.min(any);
			rune_pool.gear_any -= used;
			any -= used;
		}
		let restricted = match paying {
			Paying::Spell => Some(&mut rune_pool.spell_any),
			Paying::Gear | Paying::UnitGearAbility => Some(&mut rune_pool.gear_any),
			Paying::GearPlay | Paying::Unit | Paying::UnitGear => {
				Some(&mut rune_pool.unit_gear_any)
			}
			Paying::UnitAbility | Paying::Other => None,
		};
		if let Some(restricted) = restricted {
			let used = (*restricted).min(any);
			*restricted -= used;
			any -= used;
		}
		rune_pool.any -= any;
		// rules: add.units-only. Energy only for units and their abilities goes first.
		let mut energy = energy;
		if paying.unit() {
			let used = rune_pool.unit_energy.min(energy);
			rune_pool.unit_energy -= used;
			energy -= used;
			if used > 0 {
				self.events.push(Event::Paid {
					player,
					energy: used,
				});
			}
		}
		let runes = runes_to_recycle(self.pool, &self.state, player, recycle);
		let first: Vec<ObjectId> = runes.iter().map(|(rune, _)| *rune).collect();
		self.pay_energy(player, energy, &first);
		for (rune, domain) in &runes {
			// rules: rune.gives-both. Exhausted for its Energy, then recycled: what this cost
			// does not take stays in the pool.
			if !self.state.object(*rune).exhausted {
				self.state.object_mut(*rune).exhausted = true;
				self.state.player_mut(player).rune_pool.energy += 1;
			}
			// rules: rune.recycle → the bottom of its owner's Rune Deck. "Add [C]".
			let owner = self.state.object(*rune).owner;
			self.move_object(*rune, Zone::RuneDeck(owner), Position::Bottom);
			*self
				.state
				.player_mut(player)
				.rune_pool
				.power
				.entry(*domain)
				.or_default() += 1;
			self.events.push(Event::RuneRecycled {
				player,
				domain: *domain,
			});
		}
		// rules: trigger.you-recycle-rune. Once per rune.
		for _ in &runes {
			self.you_did(player, When::YOU_RECYCLE_RUNE);
		}
		let paid: Vec<Domain> = from_pool
			.into_iter()
			.chain(runes.iter().map(|(_, domain)| *domain))
			.collect();
		self.state.player_mut(player).this_turn.power_spent += paid.len() as u32;
		for domain in &paid {
			let power = &mut self.state.player_mut(player).rune_pool.power;
			if let Some(amount) = power.get_mut(domain) {
				*amount -= 1;
				if *amount == 0 {
					power.remove(domain);
				}
			}
		}
		if !paid.is_empty() {
			self.events.push(Event::PaidPower {
				player,
				power: paid,
			});
		}
	}

	/// Starts paying for a play or activation: with one way to pay the Power it is paid at once,
	/// with several the player chooses (`Decision::PayPower`). Returns the runes' domains when
	/// paid now.
	pub(super) fn start_payment(
		&mut self,
		player: PlayerId,
		action: PaidAction,
	) -> Option<Vec<Domain>> {
		let payment = Payment { player, action };
		let (_, symbols, domains) = payment_cost(self.pool, &self.state, &payment);
		let paying = Paying::of(self.pool, &self.state, &payment.action);
		let mut options =
			power_options_for(self.pool, &self.state, player, &symbols, &domains, paying);
		// rules: cost.pay-with-abilities. An ability that could add to it: the player chooses.
		// A person is also asked before the one way to pay recycles a rune.
		if options.len() == 1
			&& payment_ready(self.pool, &self.state, &payment)
			&& payment_sources(self.pool, &self.state, &payment).is_empty()
			&& less_power_options(self.pool, &self.state, &payment).is_empty()
			&& !(self.asks_single(player) && !options[0].is_empty())
		{
			return options.pop();
		}
		self.state.prompt = Some(Prompt::Pay(payment));
		None
	}

	/// Pays a cost met while resolving and does what it buys. With one way to pay the Power it
	/// happens now and returns whether the instruction was Ignored; with several the payment
	/// waits for `Decision::PayPower` (`None`), and the steps after it wait too (see `Then`).
	pub(super) fn pay_resolving(
		&mut self,
		item: &ChainItem,
		energy: u32,
		power: Vec<Power>,
		domains: Vec<Domain>,
		exhaust: bool,
		paid: Paid,
	) -> Option<bool> {
		let player = item.controller;
		let mut options = power_options(self.pool, &self.state, player, &power, &domains);
		let payment = Payment {
			player,
			action: PaidAction::Resolving {
				item: Box::new(item.clone()),
				energy,
				power: power.clone(),
				domains: domains.clone(),
				exhaust,
				paid: paid.clone(),
			},
		};
		if options.len() == 1
			&& payment_sources(self.pool, &self.state, &payment).is_empty()
			&& !(self.asks_single(player) && !options[0].is_empty())
		{
			let recycle = options.pop().unwrap_or_default();
			self.pay_cost(player, energy, &power, &domains, &recycle);
			return Some(self.resolve_paid(item, exhaust, &paid));
		}
		self.state.prompt = Some(Prompt::Pay(payment));
		None
	}

	/// What a cost paid while resolving buys, once paid; `true` if the instruction was Ignored.
	pub(super) fn resolve_paid(&mut self, item: &ChainItem, exhaust: bool, paid: &Paid) -> bool {
		if exhaust {
			self.exhaust(item.card);
		}
		match paid {
			Paid::Effect(effect) => self.execute(item, Some(effect)),
			// rules: effect.unit-gear. A unit cannot be attached (Weaponmaster on a unit gear).
			Paid::Equip { gear, .. } if is_unit(self.pool, &self.state, *gear) => true,
			Paid::Equip { gear, unit } => {
				self.attach(*gear, *unit);
				false
			}
		}
	}

	/// A payment is open (`Decision::PayPower`).
	pub(crate) fn paying(&self) -> bool {
		matches!(self.state.prompt, Some(Prompt::Pay(_)))
	}

	/// While paying, a resource ability is used (rules: cost.pay-with-abilities): it adds at
	/// once and asks nothing, and the payment goes on.
	pub(crate) fn use_source(&mut self, player: PlayerId, source: ObjectId, index: u8) {
		let Some(payment) = take_prompt!(self.state, Prompt::Pay(payment) => payment) else {
			return;
		};
		self.activate(player, source, index, None);
		debug_assert!(
			self.state.prompt.is_none(),
			"a resource ability asked something"
		);
		if self.state.prompt.is_none() {
			let gone = payment_cost_left(self.pool, &self.state, &payment).is_none();
			self.state.prompt = Some(Prompt::Pay(payment));
			if gone {
				self.give_up_payment();
			}
		}
	}

	/// A payment nothing can pay anymore is given up (rules: cost.pay-with-abilities): nothing
	/// of the action was paid yet, so the card played, hidden or used stays as it was; what was
	/// added stays in the pool. A cost met while resolving is not paid, and the rest goes on.
	pub(crate) fn give_up_payment(&mut self) {
		let Some(payment) = take_prompt!(self.state, Prompt::Pay(payment) => payment) else {
			return;
		};
		let resumes = match &payment.action {
			PaidAction::Play(draft) => draft.by_effect.is_some(),
			PaidAction::Resolving { .. } => true,
			// Weaponmaster's Equip cost, not paid: the rest of its effect goes on.
			PaidAction::Activate { .. } => self.state.weaponmaster.take().is_some(),
			_ => false,
		};
		if resumes {
			self.resume();
		}
		self.cleanup();
	}

	/// The answer to `Decision::PayPower`: finish the play, activation or instruction.
	pub(crate) fn answer_payment(&mut self, recycle: &[Domain], less_power: bool) {
		self.state.less_power.0 = less_power;
		self.finish_payment(recycle);
		self.state.less_power.0 = false;
		// Recycling a rune can lower a Might ("while you have 8+ runes"): check lethal damage.
		self.cleanup();
	}

	fn finish_payment(&mut self, recycle: &[Domain]) {
		let Some(payment) = take_prompt!(self.state, Prompt::Pay(payment) => payment) else {
			return;
		};
		match payment.action {
			PaidAction::Play(draft) => self.play_paid(*draft, recycle),
			PaidAction::Activate {
				source,
				index,
				target,
				later_targets,
				chosen_player,
				cost_cards,
			} => self.activate_paid(
				payment.player,
				source,
				index,
				ActivationChoices {
					target,
					later_targets,
					chosen_player,
					cost_cards,
				},
				recycle,
			),
			PaidAction::Hide { card, battlefield } => {
				self.hide_paid(payment.player, card, battlefield, recycle)
			}
			PaidAction::Move(draft) => self.move_paid(draft, recycle),
			PaidAction::Trigger { trigger, target } => self.trigger_paid(*trigger, target, recycle),
			PaidAction::Resolving {
				item,
				energy,
				power,
				domains,
				exhaust,
				paid,
			} => {
				self.pay_cost(payment.player, energy, &power, &domains, recycle);
				self.resolve_paid(&item, exhaust, &paid);
				self.resume();
			}
		}
	}

	/// Hides a card (choice already validated): pays [A], or asks how first.
	pub(crate) fn hide(&mut self, player: PlayerId, card: ObjectId, battlefield: u8) {
		let action = PaidAction::Hide { card, battlefield };
		if let Some(recycle) = self.start_payment(player, action) {
			self.hide_paid(player, card, battlefield, &recycle);
			self.cleanup();
		}
	}

	/// Puts the card facedown at the battlefield; only its owner knows it.
	pub(super) fn hide_paid(
		&mut self,
		player: PlayerId,
		card: ObjectId,
		battlefield: u8,
		recycle: &[Domain],
	) {
		let (energy, power, domains) =
			hide_cost(self.pool, &self.state, card).expect("validated cost");
		self.pay_cost(player, energy, &power, &domains, recycle);
		let hidden = self.move_object(card, Zone::Facedown(battlefield), Position::Bottom);
		let turn = self.state.turn.number;
		let object = self.state.object_mut(hidden);
		object.known_to |= 1 << player.0;
		object.hidden_turn = Some(turn);
		self.events.push(Event::Hid {
			player,
			battlefield,
		});
		// rules: trigger.hide-here. The battlefield's ability belongs to the player who hid.
		if let Some(here) = self.state.battlefields.get(battlefield as usize) {
			self.queue_triggers_for(here.object, When::HIDE_HERE, player);
		}
		// rules: trigger.you-hide.
		self.you_did(player, When::YOU_HIDE);
	}

	/// The pending `Decision::PayPower`, if a player is choosing how to pay.
	pub(super) fn pay_step(&self) -> Option<Pending<Decision>> {
		let Some(Prompt::Pay(payment)) = &self.state.prompt else {
			return None;
		};
		let (energy, power, _) = payment_cost(self.pool, &self.state, payment);
		Some(Pending::Awaiting {
			player: payment.player,
			decision: Decision::PayPower { energy, power },
		})
	}

	/// Pays an Energy cost: rune pool first, then exhaust ready runes, `first` ones first, then
	/// in base order.
	pub(super) fn pay_energy(&mut self, player: PlayerId, amount: u32, first: &[ObjectId]) {
		if amount == 0 {
			return;
		}
		// rules: add.showdown-only. Energy only for showdowns goes first during one.
		let mut amount = amount;
		if self.state.showdown.is_some() {
			let pool = &mut self.state.player_mut(player).rune_pool;
			let used = pool.showdown_energy.min(amount);
			pool.showdown_energy -= used;
			amount -= used;
			if used > 0 {
				self.events.push(Event::Paid {
					player,
					energy: used,
				});
			}
			if amount == 0 {
				return;
			}
		}
		let mut missing = amount.saturating_sub(self.state.player(player).rune_pool.energy);
		let mut base = self.state.player(player).base.clone();
		base.sort_by_key(|rune| !first.contains(rune));
		for rune in base {
			if missing == 0 {
				break;
			}
			if card_type(self.pool, &self.state, rune) == Some(CardType::Rune)
				&& !self.state.object(rune).exhausted
			{
				self.state.object_mut(rune).exhausted = true;
				self.state.player_mut(player).rune_pool.energy += 1;
				missing -= 1;
			}
		}
		self.state.player_mut(player).rune_pool.energy -= amount;
		self.events.push(Event::Paid {
			player,
			energy: amount,
		});
	}
}
