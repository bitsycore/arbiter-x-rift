//! `When` and `Trigger`: what a triggered ability waits for.

use super::*;

/// What happens for a trigger to fire (rules: trigger.*): an event, to `who` (see `When`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum On {
	/// It is played (enters the board from being played).
	Played,
	/// "When you play me from face down" (from [Hidden]; rules: trigger.played-facedown).
	PlayedFromFacedown,
	/// It becomes an attacker (combat starts).
	Attack,
	/// It becomes a defender (combat starts).
	Defend,
	/// Its controller conquers the battlefield where it is.
	Conquer,
	/// It dies (Deathknell, rule 808, is "when I die"; rules: trigger.unit-dies).
	Dies,
	/// The start of its controller's turn (Beginning Phase, before Scoring).
	StartOfTurn,
	/// Its controller holds the battlefield where it is (Scoring step).
	Hold,
	/// The end of its controller's turn (Ending Phase, before Expiration).
	EndOfTurn,
	/// A showdown (or a combat, which opens with one) starts at its battlefield.
	ShowdownStart,
	/// It moves (after the move, once per move).
	Move,
	/// It moves to a battlefield (not back to its base).
	MoveToBattlefield,
	/// "When I win a combat" (I remain and no enemy does), "When you win a combat" (legends),
	/// "When you win a combat here" (gear with Deploy): rules: trigger.win-combat.
	WinCombat,
	/// "When you play a spell", "When you play a card with Energy cost {7} or more": its
	/// controller plays another card that passes the filter (rules: trigger.you-play).
	YouPlay(PlayFilter),
	/// "When an opponent plays a unit": an opponent of its controller plays a card that passes
	/// the filter; "it" is the played card (rules: trigger.opponent-plays).
	OpponentPlays(PlayFilter),
	/// "When I become exhausted": a ready unit or gear becomes exhausted (a move, an exhaust
	/// cost, "exhaust me"); not when it enters exhausted (rules: trigger.exhausted).
	Exhausted,
	/// "When you hide a card here" (battlefields): the player who hid it controls the trigger
	/// (rules: trigger.hide-here).
	HideHere,
	/// "When you choose me": a spell or ability of its controller chooses it, as it goes on
	/// the chain (rules: trigger.chosen).
	Chosen,
	/// "When you ready me": its controller readies it, by an effect or in their Awaken Phase
	/// (rules: trigger.chosen).
	Readied,
	/// "When combat starts here" (battlefields): the attacker controls the trigger (rules:
	/// trigger.combat-start-here).
	CombatStart,
	/// "When a combat that I was in ends": after the combat's cleanup, for each unit that was in
	/// it and is still on the board (rules: trigger.combat-end).
	CombatEnd,
	/// "When you buff a friendly unit": an effect of its controller buffs it (a buffed unit
	/// buffed again is not; rules: trigger.buffed).
	Buffed,
	/// "When you discard me": its owner discards it, from the trash where it went (rules:
	/// trigger.discarded).
	Discarded,
	/// "When a unit you control becomes [Mighty]": its Might goes from less than 5 to 5 or more
	/// while it is on the board (rules: trigger.mighty, rule 709).
	BecameMighty,
	/// "When I conquer an open battlefield": a conquest of a battlefield no player controlled,
	/// with no fight (rules: trigger.conquer-open).
	ConquerOpen,
	/// "When a player plays a unit here" (battlefields): a unit (a token too) is played to it;
	/// the player who played it controls the trigger ("they") and "it" is the unit (rules:
	/// trigger.played-here).
	PlayedHere,
	/// "When a unit here is returned to a player's hand" (battlefields): that player (its owner)
	/// controls the trigger (rules: trigger.returned-here).
	ReturnedHere,
	/// "When you [Stun] an enemy unit at a battlefield": an effect of its controller stuns it
	/// (rules: trigger.by-you).
	YouStun,
	/// "When you move an enemy unit": an effect of its controller moves it (rules:
	/// trigger.by-you).
	YouMove,
	/// "When you reduce the Might of an enemy unit here by 1 or more": an effect of its
	/// controller gives it -Might, 1 or more taken (rules: trigger.by-you).
	YouWeaken,
	/// "When I become [Empowered]": it was not Empowered and becomes so (rules:
	/// trigger.empowered).
	BecameEmpowered,
	/// "When you banish a card you own": its controller banishes one of their own cards (an
	/// effect, a cost, a Flow spell; rules: trigger.you-banish).
	YouBanish,
	/// "When you empower something else": an effect or ability of its controller's empowers
	/// another object (rules: trigger.you-empower).
	YouEmpowerOther,
	/// "When you hide a card": its controller hides a card anywhere (rules: trigger.you-hide).
	YouHide,
	/// "When a unit dies here" (battlefields): its controller controls the trigger (rules:
	/// trigger.dies-here).
	DiesHere,
	/// "When I become ready": it was exhausted and is readied, by an effect or at the start of
	/// its controller's turn (rules: trigger.ready).
	BecameReady,
	/// "At the start of your Main Phase" (rules: trigger.main-phase).
	StartOfMain,
	/// "When a unit moves from here" (battlefields): its controller controls the trigger, "it"
	/// is the unit, now where it moved (rules: trigger.move-from-here).
	MoveFromHere,
	/// "When a player plays a spell" (battlefields): any player plays a card that passes the
	/// filter; that player controls the trigger ("they") and "it" is the card (rules:
	/// trigger.player-plays).
	PlayerPlays(PlayFilter),
	/// "When you draw your second card each turn": its controller draws a second card this
	/// turn (rules: trigger.second-draw).
	SecondDraw,
	/// "At the start of each player's Beginning Phase" (battlefields): every turn, controlled by
	/// the turn player ("that player"; rules: trigger.each-turn).
	EachStartOfTurn,
	/// "When this leaves the board": it goes from the board to any other zone, by dying or not
	/// (rules: trigger.leaves-board).
	LeftBoard,
	/// "When you spend a buff": its controller spends the buff of one of their units, as a cost
	/// or by an effect (rules: trigger.you-spend-buff).
	YouSpendBuff,
	/// "When you discard one or more cards": its controller discards, once for the cards of one
	/// cost or effect (rules: trigger.you-discard).
	YouDiscard,
	/// "When you recycle one or more cards": its controller puts cards on the bottom of a Main
	/// Deck, once for the cards of one cost or effect; runes are not cards (rules:
	/// trigger.you-recycle).
	YouRecycle,
	/// "When an opponent scores": another player gains one or more points (rules:
	/// trigger.opponent-scores).
	OpponentScores,
	/// "When you play a token unit": its controller plays a unit token (rules:
	/// trigger.you-play-token).
	YouPlayToken,
	/// "When you recycle a rune": its controller recycles a rune to pay Power (rules:
	/// trigger.you-recycle-rune).
	YouRecycleRune,
	/// "When you attach an Equipment to me": an Equipment becomes attached to this unit
	/// (rules: trigger.equipped).
	Equipped,
	/// "As this is attached to a unit": this Equipment becomes attached (rules:
	/// trigger.attached).
	Attached,
	/// "When you choose me with a spell": a spell of its controller's chooses it (rules:
	/// trigger.chosen-by-spell).
	ChosenBySpell,
	/// "When you draw 1 or more cards": its controller draws (once for all one effect draws;
	/// rules: trigger.you-draw).
	YouDraw,
	/// "When you defend at a battlefield": its controller defends in a combat, once for that
	/// combat (rules: trigger.you-defend).
	YouDefend,
	/// "When I score": its controller scores a point by conquering or holding with this unit
	/// there (rules: trigger.scored).
	Scored,
	/// "When my Might becomes 10 or more": this unit's Might goes from less to that much
	/// (rules: trigger.might-reached).
	MightReached(u32),
	/// "When you use an activated ability of a gear": the gear whose ability its controller
	/// uses (rules: trigger.you-use-gear).
	YouUseGear,
	/// "When an opponent moves to a battlefield": the units that moved to a battlefield
	/// together, once for the move (rules: trigger.move-together).
	MoveTogether,
	/// "When you kill a stunned enemy unit": a unit dies by an effect of the watcher's
	/// controller, or in a combat against them (rules: trigger.you-kill).
	YouKill,
	/// "When you kill a unit with a spell".
	YouKillWithSpell,
}

/// When a triggered ability fires: something happens (`on`) to `who`, seen from the source
/// ("me" by default; "a friendly unit", "another friendly unit", "an enemy unit here": rules:
/// trigger.watch), passing a filter (`where`: "a buffed unit you control"). `together`: "one or
/// more … die" fires once for all the objects it happens to at once. In card files a name
/// (`attack`, `friendly_unit_dies`, see `When::NAMED`), `{ you_play: { card_type: spell } }`,
/// or the parts `{ on: attack, who: friendly_unit, where: { … }, together: true }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct When {
	pub on: On,
	pub who: TargetKind,
	pub filter: TargetFilter,
	/// 0: one trigger per object. N: one trigger once N or more of them at once ("one or
	/// more … die": 1; "when you exhaust three or more friendly units at the same time": 3).
	pub together: u8,
}

impl When {
	/// Something that happens to the source itself.
	pub const fn me(on: On) -> Self {
		When {
			on,
			who: TargetKind::ME,
			filter: TargetFilter::NONE,
			together: 0,
		}
	}

	/// Something that happens to the objects `who` (one trigger each).
	pub const fn watch(on: On, who: TargetKind) -> Self {
		When {
			on,
			who,
			filter: TargetFilter::NONE,
			together: 0,
		}
	}

	/// Something that happens to one or more objects `who` at once (one trigger).
	pub const fn together(on: On, who: TargetKind) -> Self {
		When::at_once(on, who, 1)
	}

	/// Something that happens to `count` or more objects `who` at once (one trigger).
	pub const fn at_once(on: On, who: TargetKind, count: u8) -> Self {
		When {
			on,
			who,
			filter: TargetFilter::NONE,
			together: count,
		}
	}

	pub const fn you_play(filter: PlayFilter) -> Self {
		When::me(On::YouPlay(filter))
	}

	pub const fn opponent_plays(filter: PlayFilter) -> Self {
		When::me(On::OpponentPlays(filter))
	}

	/// It happens to the source itself (not to the objects it watches).
	pub fn is_mine(&self) -> bool {
		self.who == TargetKind::ME && self.together == 0
	}

	pub const PLAYED: When = When::me(On::Played);
	pub const PLAYED_FROM_FACEDOWN: When = When::me(On::PlayedFromFacedown);
	pub const ATTACK: When = When::me(On::Attack);
	pub const DEFEND: When = When::me(On::Defend);
	pub const CONQUER: When = When::me(On::Conquer);
	pub const DIES: When = When::me(On::Dies);
	pub const START_OF_TURN: When = When::me(On::StartOfTurn);
	/// "At the start of each player's Beginning Phase" (battlefields).
	pub const EACH_START_OF_TURN: When = When::me(On::EachStartOfTurn);
	pub const HOLD: When = When::me(On::Hold);
	/// "When you draw your second card each turn".
	pub const SECOND_DRAW: When = When::me(On::SecondDraw);
	pub const END_OF_TURN: When = When::me(On::EndOfTurn);
	pub const SHOWDOWN_START: When = When::me(On::ShowdownStart);
	pub const MOVE: When = When::me(On::Move);
	pub const MOVE_TO_BATTLEFIELD: When = When::me(On::MoveToBattlefield);
	pub const WIN_COMBAT: When = When::me(On::WinCombat);
	pub const COMBAT_END: When = When::me(On::CombatEnd);
	pub const EXHAUSTED: When = When::me(On::Exhausted);
	pub const CHOSEN: When = When::me(On::Chosen);
	pub const READIED: When = When::me(On::Readied);
	/// "When you buff me".
	pub const BUFFED: When = When::me(On::Buffed);
	/// "When you discard me".
	pub const DISCARDED: When = When::me(On::Discarded);
	/// "When I become [Mighty]".
	pub const BECOMES_MIGHTY: When = When::me(On::BecameMighty);
	/// "When a unit you control becomes [Mighty]" ("it" is that unit).
	pub const FRIENDLY_UNIT_BECOMES_MIGHTY: When =
		When::watch(On::BecameMighty, TargetKind::FRIENDLY_UNIT);
	/// "When I conquer an open battlefield".
	pub const CONQUER_OPEN: When = When::me(On::ConquerOpen);
	/// "When a player plays a unit here" (battlefields; "it" is that unit).
	pub const PLAYED_HERE: When = When::watch(
		On::PlayedHere,
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Here, false),
	);
	/// "When a unit here is returned to a player's hand" (battlefields).
	pub const RETURNED_HERE: When = When::watch(
		On::ReturnedHere,
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Here, false),
	);
	/// "When I become [Empowered]".
	pub const BECOMES_EMPOWERED: When = When::me(On::BecameEmpowered);
	/// "When this leaves the board" (rules: trigger.leaves-board).
	pub const LEAVES_BOARD: When = When::me(On::LeftBoard);
	/// "When I become ready" (rules: trigger.ready).
	pub const BECOMES_READY: When = When::me(On::BecameReady);
	/// "At the start of your Main Phase".
	pub const START_OF_MAIN: When = When::me(On::StartOfMain);
	/// "When a unit moves from here" (battlefields; rules: trigger.move-from-here).
	pub const MOVES_FROM_HERE: When = When::watch(
		On::MoveFromHere,
		TargetKind::new(Chooses::Unit, Side::Any, TargetPlace::Here, false),
	);
	/// "When you banish a card you own".
	pub const YOU_BANISH: When = When::me(On::YouBanish);
	/// "When you empower something else".
	pub const YOU_EMPOWER_OTHER: When = When::me(On::YouEmpowerOther);
	pub const YOU_HIDE: When = When::me(On::YouHide);
	/// "When you spend a buff".
	pub const YOU_SPEND_BUFF: When = When::me(On::YouSpendBuff);
	/// "When you discard one or more cards".
	pub const YOU_DISCARD: When = When::me(On::YouDiscard);
	/// "When you recycle one or more cards".
	pub const YOU_RECYCLE: When = When::me(On::YouRecycle);
	/// "When an opponent scores".
	pub const OPPONENT_SCORES: When = When::me(On::OpponentScores);
	/// "When you play a token unit".
	pub const YOU_PLAY_TOKEN: When = When::me(On::YouPlayToken);
	/// "When you recycle a rune".
	pub const YOU_RECYCLE_RUNE: When = When::me(On::YouRecycleRune);
	/// "When you attach an Equipment to me".
	pub const EQUIPPED: When = When::me(On::Equipped);
	/// "As this is attached to a unit".
	pub const ATTACHED: When = When::me(On::Attached);
	/// "When I score".
	pub const SCORED: When = When::me(On::Scored);
	/// "When you draw 1 or more cards".
	pub const YOU_DRAW: When = When::me(On::YouDraw);
	pub const YOU_DEFEND: When = When::me(On::YouDefend);
	pub const CHOSEN_BY_SPELL: When = When::me(On::ChosenBySpell);
	pub const YOU_USE_GEAR: When = When::watch(On::YouUseGear, TargetKind::FRIENDLY_GEAR);
	/// "When you buff a friendly unit" ("it" is that unit).
	pub const FRIENDLY_UNIT_BUFFED: When = When::watch(On::Buffed, TargetKind::FRIENDLY_UNIT);
	pub const HIDE_HERE: When = When::me(On::HideHere);
	pub const COMBAT_START: When = When::me(On::CombatStart);
	/// "When a friendly unit dies" (this one included).
	pub const FRIENDLY_UNIT_DIES: When = When::watch(On::Dies, TargetKind::FRIENDLY_UNIT);
	/// "When another friendly unit dies".
	pub const OTHER_FRIENDLY_UNIT_DIES: When =
		When::watch(On::Dies, TargetKind::OTHER_FRIENDLY_UNIT);
	/// "When an enemy unit here dies" (at the source's battlefield).
	pub const ENEMY_UNIT_DIES_HERE: When = When::watch(On::Dies, TargetKind::ENEMY_UNIT_HERE);
	/// "When one or more friendly units die": once for units dying together.
	pub const FRIENDLY_UNITS_DIE: When = When::together(On::Dies, TargetKind::FRIENDLY_UNIT);
	/// "When one or more enemy units die": once for units dying together.
	pub const ENEMY_UNITS_DIE: When = When::together(On::Dies, TargetKind::ENEMY_UNIT);

	/// The triggers with a name, as packs write them.
	pub const NAMED: [(&'static str, When); 55] = [
		("played", When::PLAYED),
		("played_from_facedown", When::PLAYED_FROM_FACEDOWN),
		("attack", When::ATTACK),
		("defend", When::DEFEND),
		("conquer", When::CONQUER),
		("dies", When::DIES),
		("start_of_turn", When::START_OF_TURN),
		("each_start_of_turn", When::EACH_START_OF_TURN),
		("second_draw", When::SECOND_DRAW),
		("hold", When::HOLD),
		("end_of_turn", When::END_OF_TURN),
		("showdown_start", When::SHOWDOWN_START),
		("move", When::MOVE),
		("move_to_battlefield", When::MOVE_TO_BATTLEFIELD),
		("win_combat", When::WIN_COMBAT),
		("combat_end", When::COMBAT_END),
		("friendly_unit_dies", When::FRIENDLY_UNIT_DIES),
		("other_friendly_unit_dies", When::OTHER_FRIENDLY_UNIT_DIES),
		("enemy_unit_dies_here", When::ENEMY_UNIT_DIES_HERE),
		("friendly_units_die", When::FRIENDLY_UNITS_DIE),
		("enemy_units_die", When::ENEMY_UNITS_DIE),
		("exhausted", When::EXHAUSTED),
		("chosen", When::CHOSEN),
		("readied", When::READIED),
		("buffed", When::BUFFED),
		("discarded", When::DISCARDED),
		("becomes_mighty", When::BECOMES_MIGHTY),
		(
			"friendly_unit_becomes_mighty",
			When::FRIENDLY_UNIT_BECOMES_MIGHTY,
		),
		("conquer_open", When::CONQUER_OPEN),
		("played_here", When::PLAYED_HERE),
		("returned_here", When::RETURNED_HERE),
		("becomes_empowered", When::BECOMES_EMPOWERED),
		("leaves_board", When::LEAVES_BOARD),
		("you_banish", When::YOU_BANISH),
		("you_empower_other", When::YOU_EMPOWER_OTHER),
		("you_hide", When::YOU_HIDE),
		("you_spend_buff", When::YOU_SPEND_BUFF),
		("you_discard", When::YOU_DISCARD),
		("you_recycle", When::YOU_RECYCLE),
		("opponent_scores", When::OPPONENT_SCORES),
		("you_play_token", When::YOU_PLAY_TOKEN),
		("you_recycle_rune", When::YOU_RECYCLE_RUNE),
		("equipped", When::EQUIPPED),
		("attached", When::ATTACHED),
		("scored", When::SCORED),
		("you_draw", When::YOU_DRAW),
		("you_defend", When::YOU_DEFEND),
		("chosen_by_spell", When::CHOSEN_BY_SPELL),
		("you_use_gear", When::YOU_USE_GEAR),
		("becomes_ready", When::BECOMES_READY),
		("start_of_main", When::START_OF_MAIN),
		("moves_from_here", When::MOVES_FROM_HERE),
		("friendly_unit_buffed", When::FRIENDLY_UNIT_BUFFED),
		("hide_here", When::HIDE_HERE),
		("combat_start", When::COMBAT_START),
	];

	/// The trigger with this name (`deathknell` is `dies`).
	pub fn named(name: &str) -> Option<When> {
		if name == "deathknell" {
			return Some(When::DIES);
		}
		When::NAMED
			.iter()
			.find(|(known, _)| *known == name)
			.map(|(_, when)| *when)
	}

	/// Its name, if it has one.
	pub fn name(self) -> Option<&'static str> {
		When::NAMED
			.iter()
			.find(|(_, when)| *when == self)
			.map(|(name, _)| *name)
	}
}

/// The written parts of a `When`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WhenParts {
	on: On,
	#[serde(default = "me_kind", skip_serializing_if = "is_me_kind")]
	who: TargetKind,
	#[serde(default, rename = "where", skip_serializing_if = "is_no_filter")]
	filter: TargetFilter,
	#[serde(default, skip_serializing_if = "is_zero_u8")]
	together: u8,
}

pub(super) fn me_kind() -> TargetKind {
	TargetKind::ME
}

pub(super) fn is_me_kind(kind: &TargetKind) -> bool {
	*kind == TargetKind::ME
}

/// The card-file form of `When`.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum WhenRepr {
	Named(String),
	YouPlay { you_play: PlayFilter },
	OpponentPlays { opponent_plays: PlayFilter },
	PlayerPlays { player_plays: PlayFilter },
	MightReached { might_reached: u32 },
	Parts(WhenParts),
}

impl Serialize for When {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		let repr = match (self.name(), self.on) {
			(Some(name), _) => WhenRepr::Named(name.to_string()),
			(None, On::YouPlay(you_play)) if self.is_mine() && is_no_filter(&self.filter) => {
				WhenRepr::YouPlay { you_play }
			}
			(None, On::OpponentPlays(opponent_plays))
				if self.is_mine() && is_no_filter(&self.filter) =>
			{
				WhenRepr::OpponentPlays { opponent_plays }
			}
			(None, On::PlayerPlays(player_plays))
				if self.is_mine() && is_no_filter(&self.filter) =>
			{
				WhenRepr::PlayerPlays { player_plays }
			}
			(None, On::MightReached(might_reached))
				if self.is_mine() && is_no_filter(&self.filter) =>
			{
				WhenRepr::MightReached { might_reached }
			}
			_ => WhenRepr::Parts(WhenParts {
				on: self.on,
				who: self.who,
				filter: self.filter,
				together: self.together,
			}),
		};
		repr.serialize(serializer)
	}
}

impl<'de> Deserialize<'de> for When {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		match WhenRepr::deserialize(deserializer)? {
			WhenRepr::Named(name) => When::named(&name).ok_or_else(|| {
				serde::de::Error::custom(format!(
					"unknown trigger `{name}` (a name or {{ on, who, where, together }})"
				))
			}),
			WhenRepr::YouPlay { you_play } => Ok(When::you_play(you_play)),
			WhenRepr::OpponentPlays { opponent_plays } => Ok(When::opponent_plays(opponent_plays)),
			WhenRepr::PlayerPlays { player_plays } => Ok(When::me(On::PlayerPlays(player_plays))),
			WhenRepr::MightReached { might_reached } => {
				Ok(When::me(On::MightReached(might_reached)))
			}
			WhenRepr::Parts(parts) => Ok(When {
				on: parts.on,
				who: parts.who,
				filter: parts.filter,
				together: parts.together,
			}),
		}
	}
}

/// Which played cards a "When you play …" trigger watches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayFilter {
	/// "a spell", "a unit", "a gear" (none: "a card").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub card_type: Option<CardType>,
	/// "that costs {5} or more", "with Energy cost {7} or more": the printed Energy cost.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_energy: Option<u32>,
	/// "with Power cost [A][A] or more": the printed Power cost.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_power: Option<u32>,
	/// "from face down", "from [Hidden]".
	#[serde(default, skip_serializing_if = "is_false")]
	pub facedown: bool,
	/// "on an opponent's turn".
	#[serde(default, skip_serializing_if = "is_false")]
	pub opponent_turn: bool,
	/// "a unit or gear": not a spell.
	#[serde(default, skip_serializing_if = "is_false")]
	pub permanent: bool,
	/// "or activated ability": using an activated ability (its Energy cost is checked against
	/// `min_energy`) passes too (rules: trigger.you-play).
	#[serde(default, skip_serializing_if = "is_false")]
	pub ability: bool,
	/// "from anywhere other than your hand".
	#[serde(default, skip_serializing_if = "is_false")]
	pub not_from_hand: bool,
	/// "a gear with Energy cost no more than {7}".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_energy: Option<u32>,
	/// "a gear with [Deploy]": a printed keyword.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub keyword: Option<Keyword>,
	/// "When you play another unit": not the watcher's own play (rules: trigger.you-play).
	#[serde(default, skip_serializing_if = "is_false")]
	pub other: bool,
	/// "during a showdown": while a showdown is open (rules: trigger.you-play).
	#[serde(default, skip_serializing_if = "is_false")]
	pub showdown: bool,
}

impl PlayFilter {
	/// Whether playing `card` (from face down or not, on an opponent's turn or not, from the
	/// hand or not, during a showdown or not) passes.
	pub fn passes(
		&self,
		card: &CardDef,
		facedown: bool,
		opponent_turn: bool,
		from_hand: bool,
		showdown: bool,
	) -> bool {
		self.card_type.is_none_or(|kind| card.is(kind))
			// A token played is a unit or a gear played, not a card played (rules 185, 185.2).
			&& (!card.token || self.card_type.is_some() || self.permanent)
			&& (!self.showdown || showdown)
			&& self
				.min_energy
				.is_none_or(|least| card.energy_cost >= least)
			&& self.min_power.is_none_or(|least| card.power_cost >= least)
			&& self.max_energy.is_none_or(|most| card.energy_cost <= most)
			&& (!self.facedown || facedown)
			&& (!self.opponent_turn || opponent_turn)
			&& (!self.permanent || card.card_type != CardType::Spell)
			&& (!self.not_from_hand || !from_hand)
			&& self
				.keyword
				.is_none_or(|keyword| card.keyword_value(keyword) > 0)
	}

	/// Whether using an activated ability with this Energy cost passes ("or activated ability").
	pub fn passes_ability(&self, energy: u32) -> bool {
		self.ability && self.min_energy.is_none_or(|least| energy >= least)
	}
}

/// A triggered ability.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Trigger {
	pub when: When,
	pub effect: Effect,
	/// "You may …": the controller chooses whether to use it as it triggers.
	#[serde(default, skip_serializing_if = "is_false")]
	pub optional: bool,
	/// "When you play me, if …": checked as it triggers, part of the trigger condition (rule
	/// 383.2.a.1); not checked again as it resolves. "[Legion]" and "[Level N]" are checks
	/// here too.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub condition: Option<Condition>,
	/// "The first time I move each turn", "Once each turn, when …": triggers once per turn at
	/// most (rules: trigger.once).
	#[serde(default, skip_serializing_if = "is_false")]
	pub once_per_turn: bool,
}
