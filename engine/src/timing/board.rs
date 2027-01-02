//! Read-only queries on the board: card types, units and gear, effective cards, auras, Might.

use super::*;

/// Card type of an object.
pub(crate) fn card_type(pool: &CardPool, state: &GameState, id: ObjectId) -> Option<CardType> {
	pool.get(&state.object(id).card).map(|card| card.card_type)
}

/// Whether a legend of `player`'s passes `test`.
pub(super) fn legend_has(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	test: impl Fn(&CardDef) -> bool,
) -> bool {
	state
		.player(player)
		.legend_zone
		.iter()
		.filter_map(|legend| pool.get(&state.object(*legend).card))
		.any(test)
}

/// A unit: printed as one, or a gear on the board that is also a unit (rule 178; rules:
/// effect.unit-gear).
pub fn is_unit(pool: &CardPool, state: &GameState, id: ObjectId) -> bool {
	let object = state.object(id);
	card_type(pool, state, id) == Some(CardType::Unit)
		|| (object.unit_by.is_some() && object.zone.is_board())
}

/// Units at a location (filters runes and gear out of bases).
pub(crate) fn units_at(pool: &CardPool, state: &GameState, location: Location) -> Vec<ObjectId> {
	arbiter_x_kernel::prof!("units_at");
	state
		.objects_at(location)
		.iter()
		.copied()
		.filter(|id| is_unit(pool, state, *id))
		.collect()
}

/// Gear at a location (at a battlefield: gear with Deploy).
pub(crate) fn gear_at(pool: &CardPool, state: &GameState, location: Location) -> Vec<ObjectId> {
	state
		.objects_at(location)
		.iter()
		.copied()
		.filter(|id| card_type(pool, state, *id) == Some(CardType::Gear))
		.collect()
}

/// Units a player controls at a location.
pub(crate) fn units_of_at(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	location: Location,
) -> Vec<ObjectId> {
	units_at(pool, state, location)
		.into_iter()
		.filter(|id| state.object(*id).controller == player)
		.collect()
}

/// Every unit on the board.
/// rules: keyword.deathknell-twice. "Your [Deathknell] effects trigger an additional time":
/// once, and once more for each such unit `player` has on the board.
pub(super) fn deathknell_times(pool: &CardPool, state: &GameState, player: PlayerId) -> usize {
	1 + keyword_units(pool, state, player, Keyword::DeathknellTwice).len()
}

/// rules: keyword.temporary-held. "Your [Temporary] effects at my battlefield don't trigger":
/// `player` has such a unit at battlefield `here`.
pub(super) fn temporary_held(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	here: u8,
) -> bool {
	prohibited(pool, state, Act::TriggerTemporary, player, None, Some(here))
}

/// Whether a prohibition on the board forbids `cant` (rules: prohibition): for `object` (its
/// own "I can't …", and those of others that bind it), done by or to `player` (the object's
/// controller, the player playing or scoring), at battlefield `at`.
pub(crate) fn prohibited(
	pool: &CardPool,
	state: &GameState,
	cant: Act,
	player: PlayerId,
	object: Option<ObjectId>,
	at: Option<u8>,
) -> bool {
	if !pool.prohibits() {
		return false;
	}
	let holds_for = |source: ObjectId, prohibition: &crate::cards::Prohibition| {
		prohibition.condition.as_ref().is_none_or(|condition| {
			let facts = Facts {
				source,
				it: object,
				from_hand: false,
				paid: false,
				shown: false,
			};
			let controller = static_side(state, source).unwrap_or(state.object(source).controller);
			holds(pool, state, controller, facts, condition)
		})
	};
	// "I can't …".
	if let Some(object) = object
		&& let Some(card) = effective_card(pool, state, object)
		&& card.prohibitions.iter().any(|prohibition| {
			prohibition.cant == cant
				&& prohibition.whose.is_none()
				&& (prohibition.before_turn == 0
					|| state.player(player).turns_taken < prohibition.before_turn)
				&& holds_for(object, prohibition)
		}) {
		return true;
	}
	if !pool.prohibits_others(cant) {
		return false;
	}
	// Those that bind others: "Units can't be played here.", "Enemy units here with less Might
	// than me don't deal combat damage."
	let binds = |prohibition: &crate::cards::Prohibition| {
		prohibition.cant == cant && prohibition.whose.is_some()
	};
	let granted = |grant: &Grant| grant.prohibitions.iter().any(binds);
	let granters = if pool.grants_others(cant) {
		granters(pool, state, granted)
	} else {
		Vec::new()
	};
	state
		.objects
		.iter()
		.filter(|source| source.zone.is_board())
		.filter(|source| {
			source.copy_of.is_some()
				|| source.turn_grant.prohibitions.iter().any(binds)
				|| source.grant.prohibitions.iter().any(binds)
				|| pool.get(&source.card).is_some_and(|printed| {
					printed.prohibitions.iter().any(binds)
						|| (source.empowered
							&& printed
								.empowered
								.as_ref()
								.is_some_and(|grant| grant.prohibitions.iter().any(binds)))
				})
				|| (!granters.is_empty() && granted_by(pool, state, source.id, &granters, granted))
		})
		.any(|source| {
			let Some(card) = effective_card(pool, state, source.id) else {
				return false;
			};
			let side = static_side(state, source.id);
			card.prohibitions.iter().any(|prohibition| {
				let Some(whose) = prohibition.whose else {
					return false;
				};
				let fits = match whose {
					Side::Any => true,
					Side::Friendly => side == Some(player),
					Side::Enemy => side.is_some_and(|side| side != player),
				};
				binds(prohibition)
					&& fits
					// rules: prohibition.named. The spell played has the name the source named.
					&& (cant != Act::PlayNamed
						|| object.is_some_and(|played| {
							let named = source.named_tag.as_deref();
							pool.get(&state.object(played).card)
								.is_some_and(|card| Some(card.name.as_str()) == named)
						}))
					&& (!prohibition.here
						|| at.is_some_and(|at| battlefield_of(state, source.id) == Some(at)))
					&& (!prohibition.weaker
						|| object.is_some_and(|object| {
							might(pool, state, object) < might(pool, state, source.id)
						}))
					&& (prohibition.before_turn == 0
						|| state.player(player).turns_taken < prohibition.before_turn)
					&& holds_for(source.id, prohibition)
			})
		})
}

/// Every rune on the board (in the players' bases).
pub(super) fn board_runes(pool: &CardPool, state: &GameState) -> Vec<ObjectId> {
	state
		.players
		.iter()
		.flat_map(|player| player.base.iter().copied())
		.filter(|id| {
			pool.get(&state.object(*id).card)
				.is_some_and(|card| card.card_type == CardType::Rune)
		})
		.collect()
}

/// The units `player` controls on the board that have `keyword`.
pub(crate) fn keyword_units(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	keyword: Keyword,
) -> Vec<ObjectId> {
	board_units(pool, state)
		.into_iter()
		.filter(|unit| state.object(*unit).controller == player)
		.filter(|unit| {
			effective_card(pool, state, *unit).is_some_and(|card| card.has_keyword(keyword))
		})
		.collect()
}

/// Whether `player` controls a unit on the board with `keyword` (printed or granted).
pub(crate) fn controls_keyword(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	keyword: Keyword,
) -> bool {
	board_units(pool, state).into_iter().any(|unit| {
		state.object(unit).controller == player
			&& effective_card(pool, state, unit).is_some_and(|card| card.has_keyword(keyword))
	})
}

/// True if a unit or gear `player` controls on the board has `keyword` printed ("Skip your Draw
/// Phase.", "You may play cards from your trash.").
pub(crate) fn permanent_has(
	pool: &CardPool,
	state: &GameState,
	player: PlayerId,
	keyword: Keyword,
) -> bool {
	arbiter_x_kernel::prof!("permanent_has");
	pool.changes_trash()
		&& board_places(state).any(|id| {
			let object = state.object(id);
			object.controller == player
				&& pool
					.get(&object.card)
					.is_some_and(|card| card.has_keyword(keyword))
				&& (is_unit(pool, state, id) || is_gear(pool, state, id))
		})
}

pub(crate) fn board_units(pool: &CardPool, state: &GameState) -> Vec<ObjectId> {
	arbiter_x_kernel::prof!("board_units");
	// What is a unit is printed, or the object's own: no aura changes it, so the list is kept
	// while an aura's condition is checked too.
	super::KEPT_BOARD_UNITS
		.with(|kept| {
			kept.get_or(state.revision.id(), || {
				std::rc::Rc::new(read_board_units(pool, state))
			})
		})
		.to_vec()
}

fn read_board_units(pool: &CardPool, state: &GameState) -> Vec<ObjectId> {
	board_places(state)
		.filter(|id| is_unit(pool, state, *id))
		.collect()
}

/// Every object in a base or at a battlefield.
fn board_places(state: &GameState) -> impl Iterator<Item = ObjectId> + '_ {
	state
		.players
		.iter()
		.flat_map(|player| player.base.iter())
		.chain(
			state
				.battlefields
				.iter()
				.flat_map(|battlefield| battlefield.units.iter()),
		)
		.copied()
}

/// Every unit and gear on the board, once each (a unit gear is both; rules: effect.unit-gear).
pub(crate) fn board_objects(pool: &CardPool, state: &GameState) -> Vec<ObjectId> {
	let mut objects = board_units(pool, state);
	for gear in board_gear(pool, state) {
		if !objects.contains(&gear) {
			objects.push(gear);
		}
	}
	objects
}

/// Gear: printed as one, or a unit printed as gear too (rules: card.unit-gear).
pub(crate) fn is_gear(pool: &CardPool, state: &GameState, id: ObjectId) -> bool {
	pool.get(&state.object(id).card)
		.is_some_and(CardDef::is_gear)
}

/// Every gear on the board (in bases and at battlefields, attached or not).
pub(crate) fn board_gear(pool: &CardPool, state: &GameState) -> Vec<ObjectId> {
	let mut locations: Vec<Location> = state
		.players
		.iter()
		.map(|player| Location::Base(player.id))
		.collect();
	locations.extend((0..state.battlefields.len()).map(|index| Location::Battlefield(index as u8)));
	locations
		.into_iter()
		.flat_map(|location| state.objects_at(location).to_vec())
		.filter(|id| is_gear(pool, state, *id))
		.collect()
}

/// A card as it is now (`effective_card`): the pool's own when nothing is granted, else the
/// changed card, shared with what is kept for the state (no copy on a read).
#[derive(Debug, Clone)]
pub enum Card<'a> {
	Printed(&'a CardDef),
	Changed(std::rc::Rc<CardDef>),
}

impl std::ops::Deref for Card<'_> {
	type Target = CardDef;

	fn deref(&self) -> &CardDef {
		match self {
			Card::Printed(card) => card,
			Card::Changed(card) => card,
		}
	}
}

impl<'a> Card<'a> {
	fn of(card: Cow<'a, CardDef>) -> Self {
		match card {
			Cow::Borrowed(card) => Card::Printed(card),
			Cow::Owned(card) => Card::Changed(std::rc::Rc::new(card)),
		}
	}

	/// The card, to change (its own copy from then on).
	pub fn to_mut(&mut self) -> &mut CardDef {
		if let Card::Printed(card) = self {
			*self = Card::Changed(std::rc::Rc::new(card.clone()));
		}
		match self {
			Card::Changed(card) => std::rc::Rc::make_mut(card),
			Card::Printed(_) => unreachable!("made its own above"),
		}
	}
}

/// A card on the board as it is now: its printed characteristics plus what it gains while
/// Empowered and from attached Equipment (rules: keyword.empowered, attachment). Borrowed when
/// nothing is granted.
pub fn effective_card<'a>(pool: &'a CardPool, state: &GameState, id: ObjectId) -> Option<Card<'a>> {
	arbiter_x_kernel::prof!("effective_card");
	if !super::keeps() {
		return read_effective_card(pool, state, id).map(Card::of);
	}
	let key = state.revision.id();
	let slot = id.0 as usize;
	let kept = super::KEPT_CARDS.with(|kept| {
		kept.borrow()
			.get(slot)
			.filter(|(read_at, _)| *read_at == key)
			.map(|(_, card)| card.clone())
	});
	match kept {
		Some(super::KeptCard::None) => None,
		Some(super::KeptCard::Own) => pool.get(&state.object(id).card).map(Card::Printed),
		Some(super::KeptCard::Printed(card)) => pool.get(&card).map(Card::Printed),
		Some(super::KeptCard::Changed(card)) => Some(Card::Changed(card)),
		None => {
			let card = read_effective_card(pool, state, id).map(Card::of);
			let found = match &card {
				None => super::KeptCard::None,
				Some(Card::Printed(card)) if card.id == state.object(id).card => {
					super::KeptCard::Own
				}
				Some(Card::Printed(card)) => super::KeptCard::Printed(card.id.clone()),
				Some(Card::Changed(card)) => super::KeptCard::Changed(card.clone()),
			};
			super::KEPT_CARDS.with(|kept| {
				let mut kept = kept.borrow_mut();
				if kept.len() <= slot {
					kept.resize(slot + 1, (u64::MAX, super::KeptCard::None));
				}
				kept[slot] = (key, found);
			});
			card
		}
	}
}

fn read_effective_card<'a>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
) -> Option<Cow<'a, CardDef>> {
	arbiter_x_kernel::prof!("read_effective_card");
	let object = state.object(id);
	let card = pool.get(&object.card)?;
	if !object.zone.is_board() {
		// rules: aura.hand. "Your gear with [Deploy] have [Action]": an aura on cards in hand.
		if matches!(object.zone, Zone::Hand(_))
			&& pool.has_auras()
			&& !aura_bearers(pool, state).1.is_empty()
		{
			let grants = aura_grants(pool, state, id);
			if !grants.is_empty() {
				let mut card = card.clone();
				for grant in grants {
					card.apply(grant);
				}
				return Some(Cow::Owned(card));
			}
		}
		return Some(Cow::Borrowed(card));
	}
	// rules: effect.copy. A copy has the printed characteristics of the card it copies (a
	// token copy stays a token).
	let copied = copied_card(state, id).and_then(|copied| pool.get(&copied));
	let token_copy = card.token && copied.is_some_and(|copied| !copied.token);
	let card = copied.unwrap_or(card);
	// rules: effect.unit-gear. "It becomes a unit gear with Might equal to its Energy cost."
	let unit_gear = object.unit_by.is_some();
	let is_unit = card.card_type == CardType::Unit || unit_gear;
	let mut grants = Vec::new();
	// rules: equipment.double. The Might its Equipment gives, once more.
	let mut doubled = 0;
	// rules: equipment.copies-text. The unit's printed text, once more per such Equipment.
	let mut copies = 0;
	if object.empowered {
		grants.extend(card.empowered.as_ref());
	}
	// Units, and gear when an aura reaches gear ("Your gear have [Deflect]").
	if (is_unit && pool.has_auras()) || (card.is_gear() && pool.has_gear_auras()) {
		grants.extend(aura_grants(pool, state, id));
	}
	if is_unit {
		{
			for &(gear, unit) in &aura_bearers(pool, state).2 {
				if unit == id
					&& let Some(def) = pool.get(&state.object(gear).card)
				{
					grants.extend(def.equipment.as_ref());
					if def.has_keyword(Keyword::CopiesText) {
						copies += 1;
					}
					if card.has_keyword(Keyword::DoubleEquipment) {
						doubled += def.equipment.as_ref().map_or(0, |grant| grant.might);
					}
					// "Your Equipment each give [Assault]." (`sfd-183-221`)
					if def.is_equipment()
						&& legend_has(pool, state, state.object(gear).controller, |legend| {
							legend.has_keyword(Keyword::EquipmentGiveAssault)
						}) {
						grants.push(&EQUIPMENT_ASSAULT);
					}
					// rules: keyword.equip. "[Level 3][>] I have an additional +1 Might.": an
					// Equipment's own conditional bonus, for the unit it is attached to.
					let facts = Facts {
						source: gear,
						it: Some(id),
						from_hand: false,
						paid: false,
						shown: false,
					};
					let controller = state.object(gear).controller;
					grants.extend(own_auras(pool, state, controller, facts, def));
				}
			}
		}
	}
	// Given by an effect, this turn or with no end (rules: cost.change).
	for granted in [&object.turn_grant, &object.grant] {
		if !granted.is_empty() {
			grants.push(granted);
		}
	}
	// rules: play.gains-tag. "I gain that tag."
	let gained = object
		.named_tag
		.as_ref()
		.filter(|_| !card.gains_tag.is_empty());
	if grants.is_empty()
		&& gained.is_none()
		&& doubled == 0
		&& copies == 0
		&& object.turn_keywords.is_empty()
		&& object.combat_keywords.is_empty()
		&& object.keywords.is_empty()
		&& !token_copy
		&& !unit_gear
	{
		return Some(Cow::Borrowed(card));
	}
	let printed = card;
	let mut card = card.clone();
	for _ in 0..copies {
		card.keywords.extend(printed.keywords.iter().cloned());
		card.triggers.extend(printed.triggers.iter().cloned());
		card.activated.extend(printed.activated.iter().cloned());
		card.cost_changes
			.extend(printed.cost_changes.iter().cloned());
		card.prohibitions
			.extend(printed.prohibitions.iter().cloned());
	}
	card.tags.extend(gained.cloned());
	card.token |= token_copy;
	if unit_gear {
		card.card_type = CardType::Unit;
		card.might = Some(card.energy_cost);
	}
	let less: u32 = grants.iter().map(|grant| grant.less).sum();
	// "to a minimum of 1 Might".
	let minimum = grants.iter().map(|grant| grant.minimum).max().unwrap_or(0);
	for grant in grants {
		card.apply(grant);
	}
	if let Some(might) = &mut card.might {
		*might += doubled;
		if less > 0 {
			*might = might.saturating_sub(less).max(minimum.min(*might));
		}
	}
	card.keywords.extend(object.turn_keywords.iter().cloned());
	card.keywords.extend(object.combat_keywords.iter().cloned());
	card.keywords.extend(object.keywords.iter().cloned());
	Some(Cow::Owned(card))
}

/// The card whose cost an effect reads: the printed one, or the copied one for a copy (rule
/// 206).
pub(crate) fn cost_card<'a>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
) -> Option<&'a CardDef> {
	copied_card(state, id)
		.and_then(|copied| pool.get(&copied))
		.or_else(|| pool.get(&state.object(id).card))
}

/// The card a unit on the board is a copy of, while the copy lasts (rules: effect.copy).
pub fn copied_card(state: &GameState, id: ObjectId) -> Option<CardId> {
	arbiter_x_kernel::prof!("copied_card");
	let object = state.object(id);
	let lasts = object.copy_while.is_none_or(|gear| {
		let gear = state.object(gear);
		gear.attached_to == Some(id) && gear.zone.is_board()
	});
	(object.zone.is_board() && lasts)
		.then(|| object.copy_of.clone())
		.flatten()
}

/// The activated abilities of object `id`: its own, then, for a unit on the board that has "all
/// [Exhaust] abilities of all friendly legends, units, and gear" (rules: ability.borrowed), the
/// printed Exhaust abilities of its controller's other legends, units and gear on the board.
pub(crate) fn activated_abilities<'a>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
) -> Abilities<'a> {
	arbiter_x_kernel::prof!("activated_abilities");
	let object = state.object(id);
	// Its own and those granted ("Units here have "Exhaust: Gain 1 XP."").
	let Some(card) = effective_card(pool, state, id) else {
		return Abilities::default();
	};
	// Most cards have only their own: the list is copied only to add to it.
	let borrows = object.zone.is_board() && card.has_keyword(Keyword::BorrowExhaust);
	if card.card_type != CardType::Legend && !borrows {
		return Abilities {
			card: Some(card),
			more: Vec::new(),
		};
	}
	let mut abilities = card.activated.clone();
	// rules: ability.granted-attach. "While you control this battlefield, friendly legends have
	// "[Exhaust]: Attach an Equipment you control to a unit you control.""
	if card.card_type == CardType::Legend {
		let granted = state
			.battlefields
			.iter()
			.filter(|battlefield| battlefield.controller == Some(object.controller))
			.filter(|battlefield| {
				pool.get(&state.object(battlefield.object).card)
					.is_some_and(|card| card.has_keyword(Keyword::LegendsAttach))
			})
			.count();
		abilities.extend((0..granted).map(|_| Activated {
			exhaust: true,
			..Activated::new(Effect::Attach {
				or_detach: false,
				target: TargetKind::FRIENDLY_EQUIPMENT,
				to: TargetKind::FRIENDLY_UNIT,
			})
		}));
	}
	// rules: ability.legend-gains. "Friendly legends have "[Exhaust]: Give a unit +3 Might this
	// turn."": from each such card of its controller's on the board.
	if card.card_type == CardType::Legend && pool.gives_legend_abilities() {
		for other in &state.objects {
			if other.controller == object.controller
				&& other.zone.is_board()
				&& let Some(def) = pool.get(&other.card)
			{
				abilities.extend(def.legend_abilities.iter().cloned());
			}
		}
	}
	if borrows {
		for other in &state.objects {
			if other.id != id
				&& other.controller == object.controller
				&& other.zone.is_board()
				&& let Some(def) = pool.get(&other.card)
				&& matches!(
					def.card_type,
					CardType::Legend | CardType::Unit | CardType::Gear
				) {
				abilities.extend(
					def.activated
						.iter()
						.filter(|ability| ability.exhaust)
						.cloned(),
				);
			}
		}
	}
	if abilities.len() == card.activated.len() {
		return Abilities {
			card: Some(card),
			more: Vec::new(),
		};
	}
	Abilities {
		card: None,
		more: abilities,
	}
}

/// The activated abilities of an object (`activated_abilities`): its card's own list, read
/// where it is, or a longer one when something adds to it.
#[derive(Default)]
pub(crate) struct Abilities<'a> {
	card: Option<Card<'a>>,
	more: Vec<Activated>,
}

impl std::ops::Deref for Abilities<'_> {
	type Target = [Activated];

	fn deref(&self) -> &[Activated] {
		match &self.card {
			Some(card) => &card.activated,
			None => &self.more,
		}
	}
}

/// The grants of the auras on the board that apply to unit `id` (rules: static abilities).
pub(super) fn aura_grants<'a>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
) -> Vec<&'a Grant> {
	arbiter_x_kernel::prof!("aura_grants");
	aura_sources(pool, state, id)
		.into_iter()
		.map(|(_, grant)| grant)
		.collect()
}

/// What there is to know of a card on the table that its own state does not say, for a host to
/// show on it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableMarks {
	/// How many buffs it has, and the Might each gives now (rules: buff).
	pub buffs: u32,
	pub buff_might: u32,
	/// How many times it is [Empowered].
	pub empowered: u32,
	/// The keywords auras and its own [Empowered] text give it now.
	pub gained: Vec<String>,
	/// The cards whose effect waits for something this turn, with the times left: about this
	/// card, or, on a legend, about its player.
	pub waiting: Vec<(CardId, u32)>,
	/// On a legend: what its player's next cards get (rules: cost.next).
	pub next: Vec<crate::state::NextCost>,
}

/// The marks of `id`, on the board or in a Legend Zone.
pub fn table_marks(pool: &CardPool, state: &GameState, id: ObjectId) -> TableMarks {
	let object = state.object(id);
	let player = state.player(object.controller);
	let legend = matches!(object.zone, Zone::LegendZone(_));
	let mut marks = TableMarks {
		buffs: if object.buffed {
			object.buffs_more + 1
		} else {
			0
		},
		buff_might: 1 + player.this_turn.buff_bonus,
		empowered: if object.empowered {
			object.empowered_more + 1
		} else {
			0
		},
		..TableMarks::default()
	};
	if object.zone.is_board()
		&& let Some(card) = pool.get(&object.card)
	{
		let own = card.empowered.as_ref().filter(|_| object.empowered);
		let auras = match is_unit(pool, state, id) || card.is_gear() {
			true => aura_grants(pool, state, id),
			false => Vec::new(),
		};
		// One that adds up is shown though it is printed too ("[Deflect]", and one more).
		let adds = [Keyword::Deflect, Keyword::Assault, Keyword::Shield];
		for keyword in own
			.into_iter()
			.chain(auras)
			.flat_map(|grant| &grant.keywords)
		{
			let name = keyword.split(':').next().unwrap_or(keyword);
			let printed = card.keywords.contains(keyword)
				&& !adds.iter().any(|keyword| keyword.name() == name);
			if !printed && !marks.gained.contains(keyword) {
				marks.gained.push(keyword.clone());
			}
		}
	}
	for trigger in &state.delayed {
		let on_board = |it: ObjectId| state.object(it).zone.is_board();
		let about = match trigger.it.filter(|it| on_board(*it)) {
			Some(it) => it == id,
			None => legend && trigger.controller == object.controller,
		};
		if about {
			let times = match &trigger.effect {
				Effect::Later { times, .. } if *times < Effect::ANY_NUMBER => *times,
				_ => 1,
			};
			marks
				.waiting
				.push((state.object(trigger.source).card.clone(), times));
		}
	}
	if legend {
		marks.next = player
			.next_costs
			.iter()
			.chain(&player.this_turn.next_costs)
			.cloned()
			.collect();
	}
	marks
}

/// What an attached Equipment, `facts.source` with the card `def`, gives its unit by its own auras
/// whose conditions hold.
fn own_auras<'a>(
	pool: &'a CardPool,
	state: &GameState,
	controller: PlayerId,
	facts: Facts,
	def: &'a CardDef,
) -> Vec<&'a Grant> {
	super::begin_auras();
	if !super::may_look_at(def.auras.len()) {
		return Vec::new();
	}
	let holds = |aura: &crate::cards::Aura| {
		let mut conditions = aura.conditions.iter();
		conditions.all(|condition| holds(pool, state, controller, facts, condition))
	};
	def.auras
		.iter()
		.enumerate()
		.filter(|(_, aura)| aura.to.is_me())
		.filter(|(index, aura)| {
			super::checking_aura((facts.source, *index), || holds(aura)).unwrap_or(false)
		})
		.map(|(_, aura)| &aura.grant)
		.collect()
}

/// What changes a unit's Might besides its printed value and its own counters, source by
/// source: auras (a battlefield, another unit, a legend), its Equipment, and Empowered. Each
/// source once, with the Might it gives (less taken off); zero ones left out. For hosts that
/// show where a unit's Might comes from.
pub fn might_sources(pool: &CardPool, state: &GameState, id: ObjectId) -> Vec<(ObjectId, i64)> {
	let object = state.object(id);
	let mut sources: Vec<(ObjectId, i64)> = Vec::new();
	let mut add = |source: ObjectId, grant: &Grant| {
		let amount = grant.might as i64 - grant.less as i64;
		if amount == 0 {
			return;
		}
		match sources.iter_mut().find(|(seen, _)| *seen == source) {
			Some((_, total)) => *total += amount,
			None => sources.push((source, amount)),
		}
	};
	if !object.zone.is_board() {
		return Vec::new();
	}
	if object.empowered
		&& let Some(grant) = pool
			.get(&object.card)
			.and_then(|card| card.empowered.as_ref())
	{
		add(id, grant);
	}
	if pool.has_auras() {
		for (source, grant) in aura_sources(pool, state, id) {
			add(source, grant);
		}
	}
	for player in &state.players {
		for &gear in &player.base {
			if state.object(gear).attached_to != Some(id) {
				continue;
			}
			let Some(def) = pool.get(&state.object(gear).card) else {
				continue;
			};
			if let Some(grant) = def.equipment.as_ref() {
				add(gear, grant);
			}
			let facts = Facts {
				source: gear,
				it: Some(id),
				from_hand: false,
				paid: false,
				shown: false,
			};
			let controller = state.object(gear).controller;
			for grant in own_auras(pool, state, controller, facts, def) {
				add(gear, grant);
			}
		}
	}
	sources
}

/// The auras that apply to `id`, each with its source.
pub(super) fn aura_sources<'a>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
) -> Vec<(ObjectId, &'a Grant)> {
	let bearers = aura_bearers(pool, state);
	// A card in a hand: only an aura on hands reaches it.
	let sources = if matches!(state.object(id).zone, Zone::Hand(_)) {
		&bearers.1
	} else {
		&bearers.0
	};
	let sources = sources.iter().filter_map(|source| {
		let object = state.object(*source);
		pool.get(&object.card).map(|def| (object, def))
	});
	aura_sources_where(pool, state, id, sources, |_| true)
}

/// The objects on the board whose printed card has an aura, in board order, those of them
/// with an aura on cards in a hand (rules: aura.hand), and the attached gear of the bases with
/// its unit: kept for one content of the state (who is on the board does not depend on what
/// auras give).
fn aura_bearers(pool: &CardPool, state: &GameState) -> super::AuraBearers {
	super::KEPT_AURA_BEARERS.with(|kept| {
		kept.get_or(state.revision.id(), || {
			let mut bearers = (Vec::new(), Vec::new(), Vec::new());
			for player in &state.players {
				for &gear in &player.base {
					if let Some(unit) = state.object(gear).attached_to {
						bearers.2.push((gear, unit));
					}
				}
			}
			for (object, def) in board_defs(pool, state) {
				if def.auras.is_empty() {
					continue;
				}
				bearers.0.push(object.id);
				if def.auras.iter().any(|aura| {
					matches!(aura.to.place, TargetPlace::Hand | TargetPlace::Everywhere)
				}) {
					bearers.1.push(object.id);
				}
			}
			std::rc::Rc::new(bearers)
		})
	})
}

/// The objects on the board with their printed cards.
pub(super) fn board_defs<'a, 'b>(
	pool: &'a CardPool,
	state: &'b GameState,
) -> impl Iterator<Item = (&'b crate::state::GameObject, &'a CardDef)> {
	board_ids(state).into_iter().filter_map(|id| {
		let object = state.object(id);
		pool.get(&object.card).map(|def| (object, def))
	})
}

/// Every object on the board (a base, a battlefield and its card, a Legend Zone), in the order
/// they were made: read from the zones' lists, not from every object of the game. (A
/// battlefield card being replaced is not one of them while it leaves.)
pub(super) fn board_ids(state: &GameState) -> Vec<ObjectId> {
	let mut ids = Vec::with_capacity(64);
	for player in &state.players {
		ids.extend_from_slice(&player.base);
		ids.extend_from_slice(&player.legend_zone);
	}
	for battlefield in &state.battlefields {
		ids.extend_from_slice(&battlefield.units);
		ids.push(battlefield.object);
	}
	ids.retain(|id| state.object(*id).zone.is_board());
	ids.sort_unstable();
	ids.dedup();
	debug_assert!(
		state
			.objects
			.iter()
			.filter(|object| object.zone.is_board())
			.all(|object| ids.contains(&object.id)
				|| (matches!(object.zone, Zone::Battlefield(_))
					&& state
						.battlefields
						.iter()
						.all(|at| !at.units.contains(&object.id)))),
		"an object on the board is in no zone's list"
	);
	ids
}

/// [`aura_sources`], only for the auras of `sources` (board objects and their printed cards)
/// whose grant `wanted` keeps (the others are not looked at: their conditions are not
/// evaluated).
pub(super) fn aura_sources_where<'a, 'b>(
	pool: &'a CardPool,
	state: &GameState,
	id: ObjectId,
	sources: impl IntoIterator<Item = (&'b crate::state::GameObject, &'a CardDef)>,
	wanted: impl Fn(&Grant) -> bool,
) -> Vec<(ObjectId, &'a Grant)> {
	arbiter_x_kernel::prof!("aura_sources_where");
	super::begin_auras();
	let mut grants = Vec::new();
	for (source, def) in sources {
		if !super::may_look_at(def.auras.len()) {
			break;
		}
		// rules: equipment.copies-text. The unit's auras once more per such Equipment on it.
		// Counted only for an aura that reaches `id`: it reads every object.
		let copies = || {
			if !pool.copies_text() {
				return 0;
			}
			state
				.objects
				.iter()
				.filter(|gear| gear.attached_to == Some(source.id) && gear.zone.is_board())
				.filter(|gear| {
					pool.get(&gear.card)
						.is_some_and(|card| card.has_keyword(Keyword::CopiesText))
				})
				.count() as u32
		};
		for (index, aura) in def.auras.iter().enumerate() {
			if !wanted(&aura.grant) {
				continue;
			}
			let scope = &aura.to;
			// "I have …": nobody else's.
			if scope.is_me() && source.id != id {
				continue;
			}
			let facts = Facts {
				source: source.id,
				// "While a friendly unit defends alone, it gets +2 Might": "it" is the unit.
				it: Some(id),
				from_hand: false,
				// "If you do, I enter ready": what its own play paid.
				paid: source.paid_additional,
				// "I enter ready if you showed off".
				shown: source.shown.is_some(),
			};
			// Whom it reaches is read without it too ("Units here with [Tank] have +1 Might":
			// a filter may read what other auras give), and first: most auras reach few.
			// An Equipment's "Your units here": where the unit it is attached to is.
			let here = battlefield_of(state, source.id).or_else(|| {
				source
					.attached_to
					.and_then(|unit| battlefield_of(state, unit))
			});
			let read = || {
				let applies = in_query(pool, state, source.controller, source.id, here, scope, id)
					&& aura
						.conditions
						.iter()
						.all(|condition| holds(pool, state, source.controller, facts, condition));
				match &aura.per {
					_ if !applies => 0,
					Some(count) => counted(pool, state, source.controller, source.id, count),
					None => 1,
				}
			};
			let times = super::checking_aura((source.id, index), read).unwrap_or(0);
			if times > 0 {
				grants.extend(std::iter::repeat_n(
					(source.id, &aura.grant),
					times.min(GRANTS_MAX) as usize * (1 + copies()) as usize,
				));
			}
		}
	}
	grants
}

/// Current Might: printed Might, plus "this turn" bonuses, plus Assault while attacking, plus Shield while defending.
pub fn might(pool: &CardPool, state: &GameState, id: ObjectId) -> u32 {
	arbiter_x_kernel::prof!("might");
	let object = state.object(id);
	let Some(card) = effective_card(pool, state, id) else {
		return 0;
	};
	// rules: effect.base-might. The printed Might replaced; what is granted still adds.
	let printed = card.might.unwrap_or(0) as i64;
	let base = match object.base_might {
		Some(base) => {
			let own = pool
				.get(&object.card)
				.and_then(|own| own.might)
				.unwrap_or(0) as i64;
			printed - own + base as i64
		}
		None => printed,
	};
	// rules: might.floor. Every increase is added before a decrease is taken: the floor at 0
	// is the total's, never a step's.
	let mut value = base + object.might_bonus as i64 + object.combat_bonus as i64;
	// rules: buff. A +1 Might counter ("Buffs give an additional +1 Might": more this turn).
	if object.buffed {
		value += i64::from(
			(1 + object.buffs_more) * (1 + state.player(object.controller).this_turn.buff_bonus),
		);
	}
	if let (Some((battlefield, attacker, defender)), Zone::Battlefield(index)) =
		(combat_sides(state), object.zone)
		&& battlefield == index
	{
		if object.controller == attacker {
			value += i64::from(card.keyword_value(Keyword::Assault));
			// "I have [Assault] equal to my [Shield]".
			if card.keyword_value(Keyword::AssaultFromShield) > 0 {
				value += i64::from(card.keyword_value(Keyword::Shield));
			}
		} else if object.controller == defender {
			value += i64::from(card.keyword_value(Keyword::Shield));
		}
	}
	value.clamp(0, i64::from(MIGHT_MAX)) as u32
}

/// The objects on the board that could grant something `wanted` keeps to others, through
/// their printed auras or as Equipment, with their printed cards. Aura sources and Equipment are
/// read from the printed card, so when none is on the board, an object only has what it, its
/// Empowered text, a copy or an effect gives it, and the costlier [`effective_card`] is not
/// needed to find it.
pub(super) fn granters<'a, 'b>(
	pool: &'a CardPool,
	state: &'b GameState,
	wanted: impl Fn(&Grant) -> bool,
) -> Vec<(&'b crate::state::GameObject, &'a CardDef)> {
	board_defs(pool, state)
		.filter(|(_, def)| {
			def.equipment.as_ref().is_some_and(&wanted)
				|| def.auras.iter().any(|aura| wanted(&aura.grant))
		})
		.collect()
}

/// Whether object `id` on the board may be granted something `wanted` keeps by one of
/// `granters`: as its attached Equipment (what it gives or its own auras) or by an aura that
/// applies to it now. A superset of the grants [`effective_card`] merges from others, without
/// building the card.
pub(super) fn granted_by(
	pool: &CardPool,
	state: &GameState,
	id: ObjectId,
	granters: &[(&crate::state::GameObject, &CardDef)],
	wanted: impl Fn(&Grant) -> bool,
) -> bool {
	granters
		.iter()
		.any(|(gear, _)| gear.attached_to == Some(id))
		|| (pool.has_auras()
			&& !aura_sources_where(pool, state, id, granters.iter().copied(), &wanted).is_empty())
}
