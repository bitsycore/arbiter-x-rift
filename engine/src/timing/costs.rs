//! Costs: what playing a card, using an ability or hiding a card costs (Deflect, Repeat and
//! additional costs included), and whether a player can pay it.

use super::*;

/// Deflect (rules: keyword.deflect): each time a spell or ability of `player` chooses an
/// opponent's permanent with Deflect N, it costs N more Power of any domain.
pub(super) fn deflect_power(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	targets: impl IntoIterator<Item = ObjectId>,
) -> Vec<Power> {
	arbiter_x_kernel::prof!("deflect_power");
	let mut power = Vec::new();
	let ignored_at = deflect_ignored(pool, state, player);
	for target in targets {
		let deflect = deflect_of(pool, state, player, &ignored_at, target);
		power.extend(std::iter::repeat_n(Power::Any, deflect));
	}
	power
}

/// rules: keyword.deflect-here. "Players ignore [Deflect] while paying for spells and
/// abilities choosing something here.": the battlefields where `player` ignores it.
pub(super) fn deflect_ignored(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<u8> {
	cost_changes(pool, state, player, CostOf::Deflect)
		.iter()
		.filter(|(_, change)| change.here)
		.filter_map(|(source, _)| battlefield_of(state, *source))
		.collect()
}

/// The Power choosing `target` costs `player` more (see `deflect_power`).
pub(super) fn deflect_of(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	ignored_at: &[u8],
	target: ObjectId,
) -> usize {
	let object = state.object(target);
	if object.controller == player {
		return 0;
	}
	if let Zone::Battlefield(index) = object.zone
		&& ignored_at.contains(&index)
	{
		return 0;
	}
	effective_card(pool, state, target)
		.map_or(0, |card| card.keyword_value(Keyword::Deflect) as usize)
}

/// The Power [Deflect] adds to what `player` pays for `card` when it chooses `target`, as a host
/// says it: what the unit has now, given by auras, Equipment and effects too.
pub fn deflect_added(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	card: &CardId,
	target: ObjectId,
) -> u32 {
	if pool.get(card).is_some_and(ignores_own_deflect) {
		return 0;
	}
	deflect_power(pool, state, player, [target]).len() as u32
}

/// The total cost of playing a card: its base cost, or its Flow cost from
/// the trash; plus Accelerate ([1][C]), Repeat, the additional cost and Deflect, as far as the
/// draft has chosen them (so a draft's cost only grows as it is completed). `None` if it can't
/// be played so.
pub(crate) fn play_cost(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
) -> Option<TotalCost> {
	arbiter_x_kernel::prof!("play_cost");
	let (player, card) = (draft.player, draft.card);
	let def = pool.get(&state.object(card).card)?;
	let (mut energy, mut power) = match (draft.by_effect, state.object(card).zone) {
		// rules: play.by-effect. "Ignoring its cost", "ignoring its Energy cost".
		(Some(PlayCost::Ignore), _) => (0, Vec::new()),
		(Some(PlayCost::IgnoreEnergy), _) => (0, def.power_symbols()),
		(Some(PlayCost::Power(symbol)), _) => (0, vec![symbol]),
		(
			Some(PlayCost::For {
				energy,
				power,
				symbols,
			}),
			_,
		) => (energy, vec![power; symbols as usize]),
		(Some(PlayCost::Pay), _) => (def.energy_cost, def.power_symbols()),
		(None, Zone::Trash(_)) => {
			// A card given [Flow] equal to its cost that has a Flow of its own has two.
			let any = permanent_has(pool, state, draft.player, Keyword::PlayFromTrash)
				|| given_flow(state, card);
			match &def.flow {
				// rules: play.from-trash-any. Its Flow cost only when the player chose it.
				Some(flow) if !any || draft.alternative == Some(true) => {
					(flow.energy, flow.power.clone())
				}
				// "Give a spell in your trash [Flow] equal to its cost this turn."
				_ if any => (def.energy_cost, def.power_symbols()),
				_ => return None,
			}
		}
		// rules: keyword.hidden. "You may play this, ignoring its base cost."
		(None, Zone::Facedown(_)) => (0, Vec::new()),
		// rules: cost.alternative. "You may play me for [Mind]."
		(None, Zone::Hand(_)) if draft.alternative == Some(true) => {
			let cost = def.alternative.as_ref()?;
			(cost.energy, cost.power.clone())
		}
		(None, _) => (def.energy_cost, def.power_symbols()),
	};
	// "Reduce its Energy cost by …" (rules: play.by-effect).
	energy = energy.saturating_sub(draft.reduce);
	// rules: cost.exhaust-units. "… to reduce the cost of that spell by {2}".
	if draft.exhaust == Some(true)
		&& let Some((_, cost)) = spell_exhaust(pool, state, player)
	{
		energy = energy.saturating_sub(cost.reduce);
	}
	// rules: cost.change. "Optional additional costs you pay cost {1} or [Rainbow] less.": each
	// optional cost on its own.
	let mut optional = |extra: u32, symbols: &[Power], repeat: bool| {
		let (extra, symbols) = optional_price(pool, state, player, extra, symbols, repeat);
		energy += extra;
		power.extend(symbols);
	};
	if draft.accelerated() {
		if !may_accelerate(pool, state, draft, def) {
			return None;
		}
		// rules: keyword.accelerate. "[1][C]": Power of one of the unit's domains.
		optional(1, &[Power::Card], false);
	}
	// rules: keyword.repeat. Each Repeat cost paid, on its own.
	let repeats = repeat_costs(pool, state, draft);
	for index in draft.paid_repeats() {
		let repeat = repeats.get(index)?;
		optional(repeat.energy, &repeat.power, true);
	}
	if draft.additional == Some(true) {
		let additional = def.additional.as_ref()?;
		optional(additional.energy, &additional.power, false);
	}
	// rules: cost.any-amount. "As an additional cost to play this, pay any amount of Power."
	if let Some(amount) = draft.amount {
		power.extend(std::iter::repeat_n(Power::Any, amount as usize));
	}
	// rules: cost.change. The changes to playing it: increases first ("Opponents' spells cost
	// {1} more"), then its own discounts, then the other reductions.
	// A card's own change that reads what it chooses ("This costs {2} less if you choose a
	// Bird, Cat, Dog, or Poro.") applies wherever it is played from.
	let own = def
		.cost_changes
		.iter()
		.filter(|change| change.me && change.of == CostOf::Play && !change.chooses_tags.is_empty())
		.filter(|_| !state.object(card).zone.is_board())
		.map(|change| (card, change.clone()));
	let board = cost_changes(pool, state, player, CostOf::Play);
	let changes: Vec<CostChange> = board
		.iter()
		.filter(|(source, change)| play_change_applies(pool, state, draft, def, *source, change))
		.map(|(_, change)| change.clone())
		.chain(
			own.filter(|(source, change)| {
				play_change_applies(pool, state, draft, def, *source, change)
			})
			.map(|(_, change)| change),
		)
		.collect();
	// rules: cost.change. "Ignore [Deflect] while paying this spell's cost." Deflect is an
	// additional cost: it is added before what raises a cost and before the discounts, which
	// may take it away (rules: keyword.deflect).
	if !ignores_own_deflect(def) {
		power.extend(deflect_power(
			pool,
			state,
			player,
			draft
				.targets
				.iter()
				.flatten()
				.copied()
				.chain(draft.repeat_targets()),
		));
	}
	for change in changes.iter().filter(|change| change.raises()) {
		change_cost(change, &mut energy, &mut power, 1, state.less_power.0);
	}
	let paid = draft.paid_additional();
	discount(
		pool,
		state,
		player,
		card,
		def,
		paid,
		&mut energy,
		&mut power,
	);
	// rules: cost.action. "I cost {1} less for each Energy it costs and [Order] less for each
	// Power it costs": the object the cost action acts on.
	if let Some(paid_with) = draft
		.cost_object
		.flatten()
		.and_then(|object| cost_card(pool, state, object))
	{
		for discount in &def.discounts {
			let times = match discount.per {
				Some(Count::CostEnergy) => paid_with.energy_cost,
				Some(Count::CostPower) => paid_with.power_cost,
				// rules: cost.any-number. "for each killed this way".
				Some(Count::CostCount) => draft.cost_objects().count() as u32,
				_ => continue,
			};
			energy = energy.saturating_sub(discount.energy.saturating_mul(times));
			for symbol in discount
				.power
				.iter()
				.cycle()
				.take(discount.power.len() * (times as usize).min(power.len()))
			{
				let position = power
					.iter()
					.position(|own| own == symbol)
					.or_else(|| power.iter().position(|own| *own == Power::Card))
					.or_else(|| power.iter().position(|own| *own == Power::Any));
				if let Some(position) = position {
					power.remove(position);
				}
			}
		}
	}
	for change in changes.iter().filter(|change| !change.raises()) {
		change_cost(change, &mut energy, &mut power, 1, state.less_power.0);
	}
	// rules: cost.next. "Your next card costs {2}[Rainbow][Rainbow] less."
	for next in next_costs(pool, state, player, card) {
		energy = energy.saturating_sub(next.energy);
		for symbol in &next.power {
			let position = power
				.iter()
				.position(|own| own == symbol)
				.or_else(|| power.iter().position(|own| *own == Power::Card))
				.or_else(|| power.iter().position(|own| *own == Power::Any))
				.or((*symbol == Power::Any && !power.is_empty()).then_some(0));
			if let Some(position) = position {
				power.remove(position);
			}
		}
	}
	Some((energy, power, def.domains.clone()))
}

/// What changes the cost of playing a card (`cost_now`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostSource {
	/// A card on the board whose text changes it ("Your Mechs cost {1} less").
	Card(ObjectId),
	/// A reduction waiting for the player's next card (rules: cost.next).
	Next,
	/// The card's own text ("I cost {2} less if …").
	Own,
}

/// What a card costs to play now, when that is not its printed cost, with what changes it:
/// its Energy and Power before anything the play chooses (a target's Deflect, Accelerate, an
/// additional cost). `None`: its printed cost, or it can't be played from where it is. For
/// hosts that show a changed cost on a card in hand, and why.
pub fn cost_now(
	pool: &CardPool,
	state: &GameState,
	card: ObjectId,
) -> Option<(u32, Vec<Power>, Vec<CostSource>)> {
	let object = state.object(card);
	let Zone::Hand(player) = object.zone else {
		return None;
	};
	let def = pool.get(&object.card)?;
	let draft = PlayDraft::new(player, card);
	let (energy, power, _) = play_cost(pool, state, &draft)?;
	let sorted = |symbols: &[Power]| {
		let mut names: Vec<String> = symbols.iter().map(|symbol| format!("{symbol:?}")).collect();
		names.sort();
		names
	};
	if energy == def.energy_cost && sorted(&power) == sorted(&def.power_symbols()) {
		return None;
	}
	let mut sources: Vec<CostSource> = Vec::new();
	for (source, change) in cost_changes(pool, state, player, CostOf::Play).iter() {
		if play_change_applies(pool, state, &draft, def, *source, change)
			&& !sources.contains(&CostSource::Card(*source))
		{
			sources.push(CostSource::Card(*source));
		}
	}
	if next_costs(pool, state, player, card)
		.iter()
		.any(|next| next.energy > 0 || !next.power.is_empty())
	{
		sources.push(CostSource::Next);
	}
	if !def.discounts.is_empty() || def.cost_changes.iter().any(|change| change.me) {
		sources.push(CostSource::Own);
	}
	Some((energy, power, sources))
}

/// "Ignore [Deflect] while paying this spell's cost." (rules: cost.change).
pub(super) fn ignores_own_deflect(def: &CardDef) -> bool {
	def.cost_changes
		.iter()
		.any(|change| change.of == CostOf::Deflect && change.me)
}

/// The keyword of a card promised "[Repeat] equal to its cost" (rules: keyword.repeat.given).
pub const REPEAT_OWN_COST: &str = "repeat-own-cost";

/// rules: keyword.repeat, keyword.repeat.given. The [Repeat] costs of the card a draft plays:
/// its printed ones, then the ones given to it ("your spells have [Repeat] {2}[Chaos]", "Give
/// the next spell you play this turn [Repeat] equal to its cost").
pub(crate) fn repeat_costs(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
) -> Vec<crate::cards::Cost> {
	let Some(def) = pool.get(&state.object(draft.card).card) else {
		return Vec::new();
	};
	let mut costs = def.repeat.clone();
	if def.card_type != CardType::Spell {
		return costs;
	}
	for (source, change) in cost_changes(pool, state, draft.player, CostOf::Play)
		.iter()
		.map(|(source, change)| (*source, change))
	{
		if let Some(cost) = &change.gives_repeat
			&& play_change_applies(pool, state, draft, def, source, change)
		{
			costs.push(cost.clone());
		}
	}
	let promised = next_costs(pool, state, draft.player, draft.card)
		.iter()
		.filter(|next| next.keywords.iter().any(|name| name == REPEAT_OWN_COST))
		.count();
	for _ in 0..promised {
		costs.push(crate::cards::Cost {
			energy: def.energy_cost,
			power: def.power_symbols(),
		});
	}
	costs
}

/// An optional cost with what changes it ("Optional additional costs you pay cost {1} or
/// [Rainbow] less."; rules: cost.change).
fn optional_price(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	mut energy: u32,
	symbols: &[Power],
	repeat: bool,
) -> (u32, Vec<Power>) {
	let mut symbols = symbols.to_vec();
	for (_, change) in cost_changes(pool, state, player, CostOf::Optional).iter() {
		// "friendly [Repeat] costs cost {1} less": those only.
		if !change.repeat || repeat {
			change_cost(change, &mut energy, &mut symbols, 1, state.less_power.0);
		}
	}
	(energy, symbols)
}

/// What a Repeat cost takes now, for hosts that say it.
pub fn repeat_price(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	cost: &crate::cards::Cost,
) -> (u32, Vec<Power>) {
	optional_price(pool, state, player, cost.energy, &cost.power, true)
}

/// The reductions waiting for `player`'s next card that apply to `card` (rules: cost.next).
pub(super) fn next_costs<'a>(
	pool: &CardPool,
	state: &'a GameState,
	player: PlayerId,
	card: ObjectId,
) -> Vec<&'a crate::state::NextCost> {
	let Some(def) = pool.get(&state.object(card).card) else {
		return Vec::new();
	};
	let facedown = matches!(state.object(card).zone, Zone::Facedown(_));
	let from_hand = matches!(state.object(card).zone, Zone::Hand(_));
	let opponent_turn = state.turn.player != player;
	let owner = state.player(player);
	owner
		.next_costs
		.iter()
		.chain(&owner.this_turn.next_costs)
		.filter(|next| {
			next.play.is_none_or(|play| {
				play.passes(
					def,
					facedown,
					opponent_turn,
					from_hand,
					state.showdown.is_some(),
				)
			})
		})
		.collect()
}

/// The total cost of activating ability `index` of `source` (with Deflect for its target).
pub(crate) fn activate_cost(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	index: u8,
	targets: impl IntoIterator<Item = ObjectId>,
) -> Option<TotalCost> {
	let def = pool.get(&state.object(source).card)?;
	let ability = activated_abilities(pool, state, source)
		.get(index as usize)?
		.clone();
	let targets: Vec<ObjectId> = targets.into_iter().collect();
	let mut energy = ability.energy;
	if ability.reduce_by_might
		&& let Some(first) = targets.first()
	{
		energy = energy.saturating_sub(might(pool, state, *first));
	}
	if let Some(count) = &ability.reduce_per {
		energy = energy.saturating_sub(counted(pool, state, player, source, count));
	}
	let mut power = ability.power.clone();
	// rules: keyword.weaponmaster. Its Equip cost, [A] less; the rest of the cost is whole
	// (rule 821.1.c).
	if state.weaponmaster.is_some_and(|(gear, _)| gear == source) {
		let any = power.iter().position(|symbol| *symbol == Power::Any);
		if let Some(at) = any.or((!power.is_empty()).then_some(0)) {
			power.remove(at);
		}
	}
	// rules: cost.empower-here. "[Empower] costs of your units here cost {1} or [Rainbow] less."
	if matches!(ability.effect, Effect::Empower { .. }) {
		for (from, change) in cost_changes(pool, state, player, CostOf::Empower)
			.iter()
			.map(|(source, change)| (*source, change))
		{
			let at = battlefield_of(state, source);
			if (!change.here || (at.is_some() && at == battlefield_of(state, from)))
				&& (!change.me || from == source)
			{
				change_cost(change, &mut energy, &mut power, 1, state.less_power.0);
			}
		}
	}
	// rules: cost.first-gear. "The first friendly gear activated ability played each turn costs
	// {1} less."
	for (_, change) in cost_changes(pool, state, player, CostOf::Activate).iter() {
		if change.what.is_none_or(|what| what.fits(def))
			&& (!change.first
				|| (def.is_gear() && state.player(player).this_turn.gear_abilities == 0))
		{
			change_cost(change, &mut energy, &mut power, 1, state.less_power.0);
		}
	}
	if !ignores_own_deflect(def) {
		power.extend(deflect_power(pool, state, player, targets));
	}
	Some((energy, power, def.domains.clone()))
}

/// "I can be [Empowered] up to three times.": an Empowered unit that can be Empowered again.
pub(super) fn empower_again(pool: &CardPool, state: &GameState, object: ObjectId) -> bool {
	state.object(object).empowered_more < 2
		&& effective_card(pool, state, object)
			.is_some_and(|card| card.has_keyword(Keyword::EmpowerThrice))
}

/// Hiding costs [A] (rules: keyword.hidden).
pub(super) fn hide_cost(pool: &CardPool, state: &GameState, card: ObjectId) -> Option<TotalCost> {
	let def = pool.get(&state.object(card).card)?;
	// rules: effect.free-hides. "You can hide ignoring costs this turn."
	if state.player(state.object(card).owner).this_turn.free_hides {
		return Some((0, Vec::new(), def.domains.clone()));
	}
	// rules: keyword.hidden.for-energy. "You may pay {1} to hide a card with [Hidden] instead
	// of [Rainbow]": Energy while the player has some, the rune kept.
	let owner = state.object(card).owner;
	let energy = (1, Vec::new(), def.domains.clone());
	if legend_has(pool, state, owner, |legend| {
		legend.has_keyword(Keyword::HideForEnergy)
	}) && affordable(pool, state, owner, &energy)
	{
		return Some(energy);
	}
	Some((0, vec![Power::Any], def.domains.clone()))
}

/// Hide choices: a card with Hidden in hand or Champion Zone, on your turn in an Open state,
/// to a battlefield you control with an empty Facedown Zone (rules: keyword.hidden).
pub(super) fn hide_choices(pool: &CardPool, state: &GameState, player: PlayerId) -> Vec<Choice> {
	let mut choices = Vec::new();
	let cards = state
		.player(player)
		.hand
		.iter()
		.chain(&state.player(player).champion_zone);
	for &card in cards {
		let hidden = pool
			.get(&state.object(card).card)
			.is_some_and(|def| def.has_keyword(Keyword::Hidden));
		if !hidden
			|| !payable_for(
				pool,
				state,
				player,
				|state| hide_cost(pool, state, card),
				Paying::Other,
				None,
			) {
			continue;
		}
		for (index, battlefield) in state.battlefields.iter().enumerate() {
			if battlefield.controller == Some(player)
				&& battlefield.facedown.len() < hide_slots(pool, state, player, index as u8)
			{
				choices.push(Choice::Hide {
					card,
					battlefield: index as u8,
				});
			}
		}
	}
	choices
}

/// How many cards `player` may have hidden at a battlefield (rules: keyword.hidden): one, and one
/// more for the battlefield's "You may hide an additional card here." and for each of their gear
/// there that gives it.
pub(super) fn hide_slots(pool: &CardPool, state: &GameState, player: PlayerId, index: u8) -> usize {
	let battlefield = &state.battlefields[index as usize];
	let extra = |id: ObjectId| {
		effective_card(pool, state, id).is_some_and(|card| card.has_keyword(Keyword::ExtraHide))
	};
	1 + usize::from(extra(battlefield.object))
		+ state
			.objects
			.iter()
			.filter(|object| {
				object.zone == Zone::Battlefield(index)
					&& object.controller == player
					&& card_type(pool, state, object.id) == Some(CardType::Gear)
					&& extra(object.id)
			})
			.count()
}

/// Whether `player` can pay a "you may pay … to" cost now; `exhaust`: the source is on the
/// board and ready.
pub(crate) fn can_pay(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	source: ObjectId,
	energy: u32,
	power: &[Power],
	exhaust: bool,
) -> bool {
	let source_ok = !exhaust || {
		let object = state.object(source);
		(object.zone.is_board() || matches!(object.zone, Zone::LegendZone(_))) && !object.exhausted
	};
	source_ok
		&& affordable(
			pool,
			state,
			player,
			&(energy, power.to_vec(), card_domains(pool, state, source)),
		)
}

/// The cost at the beginning of a trigger's effect ("you may pay {1} to …", "exhaust me to
/// …"): the ability's own cost, paid to put it on the chain (rules 383.3.b, 740.4.a.2), with
/// what it buys. Energy, Power, exhausting the source, XP.
pub(crate) fn trigger_base(effect: &Effect) -> Option<(u32, &[Power], bool, u32, &Effect)> {
	match effect {
		Effect::Pay {
			energy,
			power,
			exhaust,
			xp,
			effect,
		} => Some((*energy, power, *exhaust, *xp, effect)),
		Effect::May { effect } => trigger_base(effect),
		_ => None,
	}
}

/// A trigger's "you may pay … to" cost (also under an "if"), if it has one.
pub(crate) fn trigger_cost(effect: &Effect) -> Option<(u32, &[Power], bool)> {
	match effect {
		Effect::Pay {
			energy,
			power,
			exhaust,
			..
		} => Some((*energy, power, *exhaust)),
		Effect::If { effect, .. } | Effect::May { effect } => trigger_cost(effect),
		_ => None,
	}
}

/// A play's cost can be paid, with what the player's resource abilities can add (rules:
/// cost.pay-with-abilities).
pub(super) fn play_affordable(pool: &CardPool, state: &GameState, draft: &PlayDraft) -> bool {
	arbiter_x_kernel::prof!("play_affordable");
	let Some(cost) = play_cost(pool, state, draft) else {
		return false;
	};
	play_affordable_now(pool, state, draft, &cost)
		|| pays_with_sources(
			pool,
			state,
			draft.player,
			None,
			|more| play_cost(pool, more, draft),
			|more, cost| play_affordable_now(pool, more, draft, cost),
		)
		// rules: cost.either.
		|| less_power(pool, state, draft.player)
			.is_some_and(|other| play_affordable(pool, &other, draft))
}

/// A play's cost can be paid now: a spell may also use Energy that only plays spells.
fn play_affordable_now(
	pool: &CardPool,
	state: &GameState,
	draft: &PlayDraft,
	cost: &TotalCost,
) -> bool {
	let (energy, power, domains) = cost;
	let spell_energy = if is_spell(pool, state, draft.card) {
		state.player(draft.player).rune_pool.spell_energy
	} else {
		0
	};
	*energy
		<= energy_available(pool, state, draft.player)
			+ spell_energy
			+ Paying::play(pool, state, draft.card).own_energy(state, draft.player)
		&& !power_options_for(
			pool,
			state,
			draft.player,
			power,
			domains,
			Paying::play(pool, state, draft.card),
		)
		.is_empty()
}

pub(super) fn is_spell(pool: &CardPool, state: &GameState, card: ObjectId) -> bool {
	card_type(pool, state, card) == Some(CardType::Spell)
}

pub(super) fn affordable(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	cost: &TotalCost,
) -> bool {
	affordable_for(pool, state, player, cost, Paying::Other)
}

/// `affordable`, for a cost that pays for `paying`.
pub(super) fn affordable_for(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	cost: &TotalCost,
	paying: Paying,
) -> bool {
	arbiter_x_kernel::prof!("affordable_for");
	let (energy, power, domains) = cost;
	*energy <= energy_available(pool, state, player) + paying.own_energy(state, player)
		&& !power_options_for(pool, state, player, power, domains, paying).is_empty()
}

/// What a pending payment costs.
pub(super) fn payment_cost(pool: &CardPool, state: &GameState, payment: &Payment) -> TotalCost {
	payment_cost_left(pool, state, payment).expect("validated cost")
}

/// `payment_cost`; none once what is paid for is gone ("This has "[1]: …"", from a gear that
/// left to pay for it).
pub(super) fn payment_cost_left(
	pool: &CardPool,
	state: &GameState,
	payment: &Payment,
) -> Option<TotalCost> {
	match payment.action.clone() {
		PaidAction::Play(draft) => play_cost(pool, state, &draft),
		PaidAction::Activate {
			source,
			index,
			target,
			later_targets,
			..
		} => activate_cost(
			pool,
			state,
			payment.player,
			source,
			index,
			target
				.into_iter()
				.chain(later_targets.into_iter().flatten()),
		),
		PaidAction::Hide { card, .. } => hide_cost(pool, state, card),
		PaidAction::Move(draft) => {
			let (energy, power) = move_tax(
				pool,
				state,
				draft.player,
				draft.to,
				draft.selected.len() as u32,
			);
			Some((energy, power, Vec::new()))
		}
		// Every chosen target's Deflect (`target` alone for a trigger from before targets were
		// kept).
		PaidAction::Trigger { trigger, target } => {
			let mut power = if trigger.targets.is_empty() {
				deflect_power(pool, state, payment.player, target)
			} else {
				deflect_power(
					pool,
					state,
					payment.player,
					trigger.targets.iter().copied().flatten(),
				)
			};
			match trigger_base(&trigger.effect) {
				Some((energy, base, ..)) => {
					power.extend(base.iter().copied());
					Some((energy, power, card_domains(pool, state, trigger.source)))
				}
				None => Some((0, power, Vec::new())),
			}
		}
		PaidAction::Resolving {
			energy,
			power,
			domains,
			..
		} => Some((energy, power, domains)),
	}
}
