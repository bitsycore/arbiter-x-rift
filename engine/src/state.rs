//! Full (omniscient) game state. Never send this to a client: use [`crate::Game::view`].

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::cards::{Domain, Grant};
use arbiter_x_kernel::{CardId, Hashed, ObjectId, PlayerId, Privacy, Revised, Revision};

mod prompts;

pub use self::prompts::*;

/// Mode of play. Only `Duel` is implemented in the vertical slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
	/// 1v1, best of one, each player randomly selects one of their three battlefields.
	Duel,
}

impl Mode {
	pub fn player_count(self) -> usize {
		match self {
			Mode::Duel => 2,
		}
	}

	pub fn victory_score(self) -> u32 {
		match self {
			Mode::Duel => 8,
		}
	}
}

/// Turn phases and steps (plus setup and game over).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
	Setup,
	Awaken,
	Beginning,
	Scoring,
	Channel,
	Draw,
	Main,
	Ending,
	Expiration,
	GameOver,
}

/// Zones. Board zones: base, battlefields (and facedown zones, legend zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
	MainDeck(PlayerId),
	RuneDeck(PlayerId),
	Hand(PlayerId),
	Base(PlayerId),
	Trash(PlayerId),
	Banishment(PlayerId),
	ChampionZone(PlayerId),
	LegendZone(PlayerId),
	/// Index into `GameState::battlefields`.
	Battlefield(u8),
	/// The Facedown Zone of a battlefield (rules 107.3): hidden cards, private to their owner.
	Facedown(u8),
	/// The chain (spells and abilities waiting to resolve).
	Chain,
	/// The object no longer exists (it changed zones and became a new object).
	Gone,
}

impl Phase {
	/// Parses a snake_case phase name (`"main"`, `"channel"`...).
	pub fn parse(text: &str) -> Option<Phase> {
		Some(match text {
			"setup" => Phase::Setup,
			"awaken" => Phase::Awaken,
			"beginning" => Phase::Beginning,
			"scoring" => Phase::Scoring,
			"channel" => Phase::Channel,
			"draw" => Phase::Draw,
			"main" => Phase::Main,
			"ending" => Phase::Ending,
			"expiration" => Phase::Expiration,
			"game_over" => Phase::GameOver,
			_ => return None,
		})
	}
}

impl Zone {
	/// Default information level of the zone (core rules: zones and privacy).
	pub fn privacy(self) -> Privacy {
		match self {
			// Facedown cards: only their owner knows them (`known_to`).
			Zone::MainDeck(_) | Zone::RuneDeck(_) | Zone::Gone | Zone::Facedown(_) => {
				Privacy::Secret
			}
			Zone::Hand(owner) => Privacy::Private(owner),
			_ => Privacy::Public,
		}
	}

	/// Parses `"hand:P1"`, `"battlefield:0"`... (`battlefield_count` bounds the index).
	pub fn parse(text: &str, battlefield_count: usize) -> Option<Zone> {
		let (name, owner) = text.split_once(':')?;
		if name == "battlefield" || name == "facedown" {
			let index: u8 = owner.parse().ok()?;
			let zone = if name == "facedown" {
				Zone::Facedown(index)
			} else {
				Zone::Battlefield(index)
			};
			return ((index as usize) < battlefield_count).then_some(zone);
		}
		let player = PlayerId::parse(owner)?;
		Some(match name {
			"main_deck" => Zone::MainDeck(player),
			"rune_deck" => Zone::RuneDeck(player),
			"hand" => Zone::Hand(player),
			"base" => Zone::Base(player),
			"trash" => Zone::Trash(player),
			"banishment" => Zone::Banishment(player),
			"champion_zone" => Zone::ChampionZone(player),
			"legend_zone" => Zone::LegendZone(player),
			_ => return None,
		})
	}

	/// The board location of a board zone.
	pub fn location(self) -> Option<Location> {
		match self {
			Zone::Base(player) => Some(Location::Base(player)),
			Zone::Battlefield(index) => Some(Location::Battlefield(index)),
			_ => None,
		}
	}

	/// True for zones on the board (where control matters).
	pub fn is_board(self) -> bool {
		matches!(
			self,
			Zone::Base(_) | Zone::Battlefield(_) | Zone::LegendZone(_)
		)
	}
}

/// A place on the board where units can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
	Base(PlayerId),
	Battlefield(u8),
}

impl Location {
	pub fn zone(self) -> Zone {
		match self {
			Location::Base(player) => Zone::Base(player),
			Location::Battlefield(index) => Zone::Battlefield(index),
		}
	}
}

/// A spell or a triggered ability on the chain.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChainItem {
	/// The card object in `Zone::Chain`.
	pub card: ObjectId,
	pub controller: PlayerId,
	/// Chosen target, if the effect needs one.
	pub target: Option<ObjectId>,
	/// The targets chosen after the first, in order ("a friendly unit and an enemy unit",
	/// "Do this 6 times: …"); `None` for an optional one left out.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub later_targets: Vec<Option<ObjectId>>,
	/// Set for a triggered ability (its source is `card`, which is not on the chain).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub ability: Option<crate::cards::Effect>,
	/// Each Repeat cost paid: the effect runs once more per repeat, with its own mode and
	/// targets, in order (rules: keyword.repeat).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub repeats: Vec<Repeat>,
	/// "Recycle that spell after you play it.": recycled instead of going to the trash.
	#[serde(default, skip_serializing_if = "is_false")]
	pub recycle: bool,
	/// Played for its Flow cost: banished instead of going to the trash.
	#[serde(default, skip_serializing_if = "is_false")]
	pub flow: bool,
	/// Its targets must be at this battlefield ("here", or played from facedown there).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub here: Option<u8>,
	/// The destination chosen for a `move` (rule 355.4).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub to: Option<Location>,
	/// The destinations of the later moves ("then move an enemy unit"), in order.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub later_to: Vec<Location>,
	/// A spell played from its controller's hand ("If you played this from your hand").
	#[serde(default, skip_serializing_if = "is_false")]
	pub from_hand: bool,
	/// Its optional additional cost was paid ("If you paid the additional cost").
	#[serde(default, skip_serializing_if = "is_false")]
	pub paid_additional: bool,
	/// The card shown off as it was played (rules: keyword.show-off).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub shown: Option<ObjectId>,
	/// The player it chose ("Choose an opponent. They …").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub chosen_player: Option<PlayerId>,
	/// The modes of a spell's "Choose one —" (rules: play.mode).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modes: Vec<u8>,
	/// The unit exhausted to pay for an ability ("the location of the unit you exhausted to pay
	/// for this ability"; rules: cost.exhaust-unit).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub paid_with: Option<ObjectId>,
	/// An activated ability: its Energy cost ("when you use an ability" triggers once it has
	/// resolved, rule 377.2.a).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub activated: Option<u32>,
	/// The amount paid for the spell's "pay any amount of Power" cost (rules: cost.any-amount).
	#[serde(default, skip_serializing_if = "is_zero_u8")]
	pub amount: u8,
	/// A triggered ability whose cost in its instructions was paid as it went on the chain
	/// ("you may discard 1 to …"; rules: trigger.cost).
	#[serde(default, skip_serializing_if = "is_false")]
	pub cost_paid: bool,
}

impl ChainItem {
	/// A chain item with no optional cost paid.
	pub fn new(
		card: ObjectId,
		controller: PlayerId,
		target: Option<ObjectId>,
		ability: Option<crate::cards::Effect>,
	) -> Self {
		ChainItem {
			card,
			controller,
			target,
			later_targets: Vec::new(),
			ability,
			repeats: Vec::new(),
			recycle: false,
			flow: false,
			here: None,
			to: None,
			later_to: Vec::new(),
			from_hand: false,
			paid_additional: false,
			shown: None,
			chosen_player: None,
			modes: Vec::new(),
			paid_with: None,
			activated: None,
			amount: 0,
			cost_paid: false,
		}
	}

	/// Every object its repeats chose.
	pub(crate) fn repeat_targets(&self) -> impl Iterator<Item = ObjectId> + '_ {
		self.repeats
			.iter()
			.flat_map(|repeat| repeat.targets.iter().copied().flatten())
	}

	/// Every chosen target, in order.
	pub(crate) fn chosen(&self) -> impl Iterator<Item = Option<ObjectId>> + '_ {
		std::iter::once(self.target).chain(self.later_targets.iter().copied())
	}

	/// The same item seen from its target number `skip` (0 = the first): that target first, the
	/// ones after it next ("Do this 6 times": each time takes the next one).
	pub(crate) fn shifted(&self, skip: usize) -> ChainItem {
		let mut chosen = self.chosen().skip(skip);
		ChainItem {
			target: chosen.next().flatten(),
			later_targets: chosen.collect(),
			..self.clone()
		}
	}

	/// The same item seen from its second target (`trade`, `deal` with the Might of another).
	pub(crate) fn second(&self) -> ChainItem {
		self.shifted(1)
	}
}

fn is_zero_i32(value: &i32) -> bool {
	*value == 0
}

fn is_false(value: &bool) -> bool {
	!*value
}

/// Combat damage assignment in progress.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DamageStep {
	/// Player currently assigning (attacker first, then defender).
	pub assigner: PlayerId,
	pub remaining: u32,
	/// Damage still to assign by the defender once the attacker is done.
	pub defender_total: u32,
	/// Assigned so far (unit, amount). Dealt simultaneously at the end.
	pub assigned: Vec<(ObjectId, u32)>,
}

/// A combat (always exactly two players).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Combat {
	pub attacker: PlayerId,
	pub defender: PlayerId,
	pub damage: Option<DamageStep>,
	/// The units already designated attacker or defender in this combat: their "When I attack"
	/// or "When I defend" was checked (once per combat; rules: combat.join).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub designated: Vec<ObjectId>,
}

/// An ongoing showdown at a battlefield (combat showdown if `combat` is set).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Showdown {
	pub battlefield: u8,
	pub focus: PlayerId,
	/// Consecutive Focus passes; the showdown ends when every player passed in sequence.
	pub focus_passes: u8,
	pub combat: Option<Combat>,
	/// Combat opened; attackers and defenders are designated (and their triggers fire) once
	/// the start-of-showdown triggers are on the chain (rules: trigger.showdown-start).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub designation_pending: bool,
	/// The triggers pending came from designating attackers and defenders: the attacker puts
	/// its own on the chain first, the defender last (rules: combat.triggers).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub attacker_first: bool,
}

/// One card instance in one zone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GameObject {
	pub id: ObjectId,
	pub card: CardId,
	pub owner: PlayerId,
	pub controller: PlayerId,
	pub zone: Zone,
	pub exhausted: bool,
	pub damage: u32,
	/// The players whose damage is marked on it, one bit a seat (rule 142.3: damage is kept
	/// per player; rules: damage.any-kills).
	#[serde(default, skip_serializing_if = "is_zero_u8")]
	pub damaged_by: u8,
	/// Stunned: deals no combat damage; cleared at the end of turn (rules: stun).
	#[serde(default)]
	pub stunned: bool,
	/// Dealt damage this turn (kept after combat removes the damage; rules: damage.this-turn).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub damaged: bool,
	/// At a battlefield its controller conquered this turn (rules: conquer.this-turn).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub conquered: bool,
	/// Might added (or taken, Disarm) "this turn"; expires in the Expiration step (rules:
	/// turn.ending.expiration).
	#[serde(default, skip_serializing_if = "is_zero_i32")]
	pub might_bonus: i32,
	/// Might added "this combat"; cleared as the combat ends (rules: effect.this-combat).
	#[serde(default, skip_serializing_if = "is_zero_i32")]
	pub combat_bonus: i32,
	/// Keywords given "this combat"; cleared as the combat ends (rules: effect.this-combat).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub combat_keywords: Vec<String>,
	/// Bit `n` set = player `n` knows this object's identity despite the zone's privacy
	/// (looked at / revealed). Cleared on zone change because the object is new.
	pub known_to: u8,
	/// Empowered (rules: keyword.empower).
	#[serde(default, skip_serializing_if = "is_false")]
	pub empowered: bool,
	/// "It becomes a copy of that unit": the card whose printed characteristics it has (rules:
	/// effect.copy), while `copy_while` (an Equipment) is attached to it, if set.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub copy_of: Option<CardId>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub copy_while: Option<ObjectId>,
	/// Times Empowered beyond the first ("I can be [Empowered] up to three times.").
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub empowered_more: u32,
	/// Equipment: the unit this gear is attached to (rules: attachment).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub attached_to: Option<ObjectId>,
	/// Equipment: the turn it was last attached ("If this was attached to me this turn").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub attached_turn: Option<u32>,
	/// Facedown: the turn it was hidden (it can be played from the next turn on).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub hidden_turn: Option<u32>,
	/// Has a +1 Might buff (rules: buff). One at most; gone when the unit leaves the board.
	#[serde(default, skip_serializing_if = "is_false")]
	pub buffed: bool,
	/// Buffs beyond the first ("I can have any number of buffs."; rules: buff.many).
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub buffs_more: u32,
	/// Keywords given "this turn"; they expire in the Expiration step.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub turn_keywords: Vec<String>,
	/// Keywords given with no end ("Give it [Temporary]."); gone when it leaves the board.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub keywords: Vec<String>,
	/// What else it was given "this turn" with keywords (cost changes; rules: cost.change); it
	/// expires with `turn_keywords`.
	#[serde(default, skip_serializing_if = "Grant::is_empty")]
	pub turn_grant: Grant,
	/// The same, given with no end, as `keywords`.
	#[serde(default, skip_serializing_if = "Grant::is_empty")]
	pub grant: Grant,
	/// Played with its optional additional cost paid ("When you play me, if you paid the
	/// additional cost"). Gone when it changes zones.
	#[serde(default, skip_serializing_if = "is_false")]
	pub paid_additional: bool,
	/// The card shown off as it was played (rules: keyword.show-off).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub shown: Option<ObjectId>,
	/// The tag named as it was played (rules: play.name-tag).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub named_tag: Option<String>,
	/// A gear that is also a unit, made one by this source ("It becomes a unit gear …"; rules:
	/// effect.unit-gear).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub unit_by: Option<ObjectId>,
	/// "The next time it would die this turn, … instead" (rules: replacement.die): used up by
	/// the first death it replaces, gone at the end of the turn.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub shields: Vec<Shield>,
	/// "Its base Might becomes 5 this turn" (rules: effect.base-might).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub base_might: Option<u32>,
	/// Damage still to prevent this turn (rules: damage.prevent).
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub prevent: u32,
	/// The next damage it would be dealt this turn is prevented (rules: damage.prevent-next).
	#[serde(default, skip_serializing_if = "is_false")]
	pub prevent_next: bool,
	/// Damage dealt to it this turn is doubled (rules: damage.double).
	#[serde(default, skip_serializing_if = "is_false")]
	pub double_damage: bool,
	/// How many times it moved this turn ("an enemy unit that moved this turn", "the third time
	/// I move in a turn").
	#[serde(default, skip_serializing_if = "is_zero_u8")]
	pub moves: u8,
	/// Played from face down (rules: keyword.hidden): "if I was played from face down".
	#[serde(default, skip_serializing_if = "is_false")]
	pub from_facedown: bool,
	/// The Energy spent to play it (rules: count.spent): "if you spent {4} or more".
	pub spent: u32,
	/// Gone from the board: where it was ("… plays it to the same location").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub left_from: Option<Zone>,
	/// Gone to another zone: the object it became there (a move makes a new object).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub moved_to: Option<ObjectId>,
	/// "You may banish it" (`Effect::BanishWithMe`): on the chain, the spell goes to banishment
	/// with this object once it resolves; in banishment, it was banished with it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub banished_with: Option<ObjectId>,
	/// Chosen by this card's dig and left on top of its Main Deck for a later instruction ("each
	/// player plays those cards"; rules: effect.dig-keep). A new object (after a move) has none.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub chosen_by: Option<ObjectId>,
	/// The Equipment attached to this unit as it died ("[Deathknell] — Banish me." given by an
	/// Equipment: the unit is banished with it; rules: effect.banish-kept).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub wore: Vec<ObjectId>,
}

/// A replacement given to one unit by a spell or ability (`Effect::InsteadOfDying`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shield {
	pub source: ObjectId,
	pub controller: PlayerId,
	pub instead: crate::cards::Effect,
}

impl GameObject {
	/// Gives it `more` Might for the turn (below zero: takes it).
	pub(crate) fn add_might(&mut self, more: i64) {
		let most = i64::from(crate::timing::MIGHT_MAX);
		self.might_bonus = (i64::from(self.might_bonus) + more).clamp(-most, most) as i32;
	}

	/// The object as a state holds it: shared with the state's copies, its hash kept.
	pub fn shared(self) -> Arc<Hashed<GameObject>> {
		Arc::new(Hashed::new(self))
	}

	/// Whether the Expiration step changes it: damage, or something given "this turn".
	pub fn expires(&self) -> bool {
		self.damage != 0
			|| self.stunned
			|| self.damaged
			|| self.conquered
			|| self.might_bonus != 0
			|| !self.turn_keywords.is_empty()
			|| !self.combat_keywords.is_empty()
			|| self.turn_grant != Default::default()
			|| !self.shields.is_empty()
			|| self.base_might.is_some()
			|| self.prevent != 0
			|| self.prevent_next
			|| self.double_damage
			|| self.moves != 0
	}

	/// A fresh object (no status).
	pub fn new(
		id: ObjectId,
		card: CardId,
		owner: PlayerId,
		controller: PlayerId,
		zone: Zone,
	) -> Self {
		GameObject {
			double_damage: false,
			prevent_next: false,
			id,
			card,
			owner,
			controller,
			zone,
			exhausted: false,
			damage: 0,
			damaged_by: 0,
			stunned: false,
			damaged: false,
			conquered: false,
			might_bonus: 0,
			combat_bonus: 0,
			combat_keywords: Vec::new(),
			known_to: 0,
			empowered: false,
			empowered_more: 0,
			buffs_more: 0,
			copy_of: None,
			copy_while: None,
			attached_to: None,
			hidden_turn: None,
			buffed: false,
			turn_keywords: Vec::new(),
			keywords: Vec::new(),
			turn_grant: Grant::default(),
			grant: Grant::default(),
			paid_additional: false,
			shown: None,
			named_tag: None,
			unit_by: None,
			shields: Vec::new(),
			base_might: None,
			prevent: 0,
			moves: 0,
			from_facedown: false,
			spent: 0,
			banished_with: None,
			chosen_by: None,
			wore: Vec::new(),
			left_from: None,
			moved_to: None,
			attached_turn: None,
		}
	}
}

/// A player's rune pool (Energy and per-domain Power).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunePool {
	pub energy: u32,
	pub power: BTreeMap<Domain, u32>,
	/// [A]: Power of any domain (rule 135.2.e.5.b), e.g. from a Gold token.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub any: u32,
	/// Energy that pays only for playing spells ("[Add] {2}. Use only to play spells."; rules:
	/// add.spells-only). Spent first on a spell's cost.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub spell_energy: u32,
	/// [A] that pays only for playing spells.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub spell_any: u32,
	/// [A] that pays only for playing gear or using gear abilities.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub gear_any: u32,
	/// Energy spent only during showdowns ("Spend this Energy only during showdowns."; rules:
	/// add.showdown-only). Spent first while a showdown is going on.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub showdown_energy: u32,
	/// [A] that pays only for playing units or gear (rules: add.units-or-gear).
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub unit_gear_any: u32,
	/// Energy that pays only for playing units or using units' abilities (rules:
	/// add.units-only). Spent first on such a cost.
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub unit_energy: u32,
}

fn is_zero_u8(value: &u8) -> bool {
	*value == 0
}

fn is_zero_u32(value: &u32) -> bool {
	*value == 0
}

impl RunePool {
	pub fn is_empty(&self) -> bool {
		self.energy == 0
			&& self.any == 0
			&& self.spell_energy == 0
			&& self.spell_any == 0
			&& self.gear_any == 0
			&& self.showdown_energy == 0
			&& self.unit_gear_any == 0
			&& self.unit_energy == 0
			&& self.power.values().all(|amount| *amount == 0)
	}
}

/// What effects noted for a player this turn, for the counts that read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Noted {
	/// What the last `pay_any` was paid.
	pub paid: u32,
	/// The cards the last `reveal_top` counted.
	pub revealed: u32,
	/// The printed Might of the unit burned last by a `burn` that reads it.
	pub burned_might: u32,
	/// The Might of the unit put from the board into a hand last, as it left.
	pub returned_might: u32,
	/// The objects the effect resolving killed with `kill` ("play that many Bomb tokens").
	#[serde(default, skip_serializing_if = "is_zero_u32")]
	pub killed: u32,
	/// The card the effect resolving took from a dig: "it" for the rest ("Empower it.").
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub taken: Option<ObjectId>,
}

/// What a combat still does after its lethal damage: heal, recall, its winner and control.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CombatRest {
	pub battlefield: u8,
	pub attacker: PlayerId,
	pub defender: PlayerId,
	/// The units in the combat before damage (for "when a combat that I was in ends").
	pub fighters: Vec<ObjectId>,
}

/// A combat in its Resolution Step (rules: combat.resolution).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CombatEnding {
	pub rest: CombatRest,
	pub next: CombatStage,
	/// Attackers were recalled because defenders remained: no result (rules: combat.no-result).
	pub recalled: bool,
}

/// What a combat's Resolution Step does next; each waits for the chain of the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatStage {
	/// Who won (rule 468.3).
	Result,
	/// Control and conquest (rule 468.5).
	Control,
	/// The combat ends (rule 468.7).
	End,
}

/// Per-player state. Ordered zones keep index 0 as the **top**.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerState {
	pub id: PlayerId,
	pub main_deck: Vec<ObjectId>,
	pub rune_deck: Vec<ObjectId>,
	pub hand: Vec<ObjectId>,
	pub base: Vec<ObjectId>,
	pub trash: Vec<ObjectId>,
	pub banishment: Vec<ObjectId>,
	pub champion_zone: Vec<ObjectId>,
	/// The card of this player's Chosen Champion (rules: effect.return-champion).
	pub chosen_champion: Option<CardId>,
	pub legend_zone: Vec<ObjectId>,
	pub points: u32,
	pub rune_pool: RunePool,
	pub mulligan_done: bool,
	pub conceded: bool,
	pub turns_taken: u32,
	/// Experience, public (rules: keyword.hunt, keyword.level).
	pub xp: u32,
	/// The legends chosen with the deck besides the starting one (rules: deck.extra-legends).
	pub extra_legends: Vec<CardId>,
	/// What lasts until the next turn starts (reset in one place, `begin_turn`).
	pub this_turn: TurnFlags,
	/// "Your next card costs {2}[Rainbow][Rainbow] less.": until that card is played.
	pub next_costs: Vec<NextCost>,
	/// Ask this player even a question with one answer (a target, a player, the card a dig
	/// must take) instead of answering it for them: a person sees what was chosen (hosts set
	/// it with `GameSetup.ask_single`; bots go without).
	pub ask_single: AskSingle,
}

/// `PlayerState.ask_single`, `GameState.less_power`: off, it adds nothing to the state hash
/// (games without it keep their hashes).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AskSingle(pub bool);

impl std::hash::Hash for AskSingle {
	fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
		if self.0 {
			state.write_u8(1);
		}
	}
}

/// A count of the turn few games use: at 0 it adds nothing to the state hash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RareCount(pub u32);

impl std::hash::Hash for RareCount {
	fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
		if self.0 > 0 {
			state.write_u32(self.0);
		}
	}
}

/// A cost reduction waiting for the player's next card (`Effect::NextCostsLess`; rules:
/// cost.next).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NextCost {
	pub energy: u32,
	pub power: Vec<crate::cards::Power>,
	pub play: Option<crate::cards::PlayFilter>,
	/// Keywords the card has as it is played, and this turn (rules: effect.next-has).
	pub keywords: Vec<String>,
}

/// A player's per-turn record: all of it is reset as each turn starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct TurnFlags {
	/// Cards this player played this turn, as they are on the board or the chain (rules:
	/// keyword.legion).
	pub played: Vec<ObjectId>,
	/// Once-per-turn triggers of this player's that triggered this turn: (source, index of the
	/// trigger on its card) (rules: trigger.once).
	pub fired: Vec<(ObjectId, u8)>,
	/// Once-per-turn activated abilities used this turn: (source, index of the ability).
	pub used: Vec<(ObjectId, u8)>,
	/// "Buffs give an additional +1 Might to friendly units this turn" (rules: buff).
	pub buff_bonus: u32,
	/// The card this player discarded last, in its trash ("Deal its Energy cost …").
	pub last_discarded: Option<ObjectId>,
	/// The unit this player's effect recycled last, as it was on the board ("Reduce its Energy
	/// cost by the Might of the unit you recycled").
	pub last_recycled: Option<ObjectId>,
	/// Spells and unit abilities of this player's that chose enemy units or gear (rules:
	/// count.chose-enemies).
	pub chose_enemies: u32,
	/// Spells and abilities of this player's that chose enemy units (rules:
	/// count.chose-enemy-units).
	pub chose_enemy_units: RareCount,
	/// The battlefields where this player chose a friendly unit with a spell this turn (rules:
	/// trigger.chosen-here).
	pub chose_at: Vec<u8>,
	/// Numbers effects noted this turn (the counts `paid`, `revealed`, …).
	pub noted: Noted,
	/// The card of the object this player's last cost action acted on (the counts `cost_energy`
	/// and `cost_power`).
	pub cost_card: Option<CardId>,
	/// The most Energy this player spent to play one spell this turn, countered or not (rules:
	/// count.spent; Unleashed FAQ).
	pub spell_spent: u32,
	/// Units and gear this player controlled that died this turn.
	pub units_died: u32,
	pub gear_died: u32,
	/// "Units you play this turn enter ready."
	pub units_enter_ready: bool,
	/// "You can hide ignoring costs this turn." (rules: effect.free-hides).
	pub free_hides: bool,
	/// "The next unit you play this turn can be played to any battlefield."
	pub play_anywhere: bool,
	/// "Prevent all spell and ability damage this turn." (rules: damage.prevent-spells).
	pub spell_damage_prevented: bool,
	/// "If you've played a unit or gear to a battlefield this turn" (rules:
	/// condition.played-to-battlefield).
	pub played_to_battlefield: bool,
	/// Cards this player discarded this turn ("If you've discarded a card this turn").
	pub discarded: u32,
	/// Cards this player drew this turn ("When you draw your second card each turn").
	pub drawn: u32,
	/// The combat damage this player assigned beyond lethal in the combat ending now (read by
	/// its conquest triggers, then 0; rules: combat.excess).
	pub excess_damage: u32,
	/// "Opponents can't play spells / cards this turn."
	pub cant_play_spells: bool,
	pub cant_play_cards: bool,
	/// "The next spell you play this turn costs {5} less." (rules: cost.next).
	pub next_costs: Vec<NextCost>,
	/// Battlefields where this player played a unit or gear this turn ("the first unit or gear
	/// they play here").
	pub played_at: Vec<u8>,
	/// Battlefields this player conquered this turn (rules: count.conquered).
	pub conquered: u32,
	/// Points this player scored from holding this turn (rules: count.hold-points).
	pub hold_points: u32,
	/// Power this player paid this turn (rules: count.power-spent).
	pub power_spent: u32,
	/// XP this player gained this turn (rules: count.xp-gained).
	pub xp_gained: u32,
	/// One of this player's units died during the Beginning Phase of their turn.
	pub died_in_beginning: bool,
	/// The modes taken this turn of "choose one that hasn't been chosen this turn", by source
	/// (rules: effect.modes.fresh).
	pub taken_modes: Vec<(ObjectId, crate::cards::Effect)>,
	/// The battlefields this player conquered this turn (rules: play.only-conquered).
	pub conquered_at: Vec<u8>,
	/// The activated abilities of gear this player used this turn (rules: cost.first-gear).
	pub gear_abilities: u32,
}

impl PlayerState {
	pub(crate) fn new(id: PlayerId) -> Self {
		PlayerState {
			id,
			main_deck: Vec::new(),
			rune_deck: Vec::new(),
			hand: Vec::new(),
			base: Vec::new(),
			trash: Vec::new(),
			banishment: Vec::new(),
			champion_zone: Vec::new(),
			chosen_champion: None,
			legend_zone: Vec::new(),
			extra_legends: Vec::new(),
			points: 0,
			rune_pool: RunePool::default(),
			mulligan_done: false,
			conceded: false,
			turns_taken: 0,
			xp: 0,
			this_turn: TurnFlags::default(),
			next_costs: Vec::new(),
			ask_single: AskSingle(false),
		}
	}
}

/// A battlefield in play.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BattlefieldState {
	pub object: ObjectId,
	pub controller: Option<PlayerId>,
	pub units: Vec<ObjectId>,
	/// Players who already scored this battlefield this turn (once per player per turn).
	pub scored_this_turn: Vec<PlayerId>,
	/// The player who applied Contested, if any.
	pub contested_by: Option<PlayerId>,
	/// The Facedown Zone (at most one card).
	pub facedown: Vec<ObjectId>,
	/// The battlefield a token here replaced, now in banishment ("swapped back when scored";
	/// rules: battlefield.replace).
	pub replaced: Option<ObjectId>,
}

/// Turn bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TurnInfo {
	pub number: u32,
	pub player: PlayerId,
	pub phase: Phase,
}

/// The complete game state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameState {
	/// Which content this is, for what is kept between two changes (`timing`). Code that changes a state
	/// outside the rules' own entry points calls [`GameState::touch`] first.
	pub revision: Revision,
	pub mode: Mode,
	pub victory_score: u32,
	/// Turn order, starting with the first player.
	pub turn_order: Vec<PlayerId>,
	pub turn: TurnInfo,
	pub players: Vec<PlayerState>,
	pub battlefields: Vec<BattlefieldState>,
	/// Arena of every object ever created (objects that left are `Zone::Gone`). Each is
	/// shared with the states this one was copied from or to, until one of them changes it
	/// (`object_mut`): a search copies a state per line it tries, and a line changes few
	/// objects.
	pub objects: Vec<Arc<Hashed<GameObject>>>,
	pub winner: Option<PlayerId>,
	/// Card objects in `Zone::Chain`, oldest first.
	pub chain_cards: Vec<ObjectId>,
	/// The chain, oldest first (index 0 resolves last).
	pub chain: Vec<ChainItem>,
	/// Player with priority while the chain is not empty.
	pub priority: Option<PlayerId>,
	/// Consecutive priority passes; the newest item resolves when every player passed.
	pub passes: u8,
	/// Whether the current chain was started by a played card (Focus passes when it empties).
	pub chain_from_play: bool,
	pub showdown: Option<Showdown>,
	/// A combat whose Resolution Step is going on: what it does next, once the chain is empty
	/// (rules: combat.resolution).
	pub combat_ending: Option<CombatEnding>,
	/// Triggered abilities waiting to be put on the chain, in the order they triggered.
	pub pending_triggers: Vec<PendingTrigger>,
	/// "… at the end of this turn": abilities that trigger in this turn's Ending Phase (rules:
	/// effect.end-of-turn).
	pub delayed: Vec<PendingTrigger>,
	/// Banished cards that return to their owner's hand when that player next holds (rules:
	/// effect.banish-until-hold).
	pub until_hold: Vec<ObjectId>,
	/// The card the last dig took (in its new zone), for "Then if you revealed a Bird, …"
	/// (rules: condition.dug).
	pub dug: Option<ObjectId>,
	/// Banished cards a player may play until their next Ending Phase begins (rules:
	/// play.permit).
	pub permits: Vec<(PlayerId, ObjectId)>,
	/// Spells that may be played again from the trash once they have resolved: (controller,
	/// spell on the chain, cost) (rules: effect.replay).
	pub replays: Vec<(PlayerId, ObjectId, crate::cards::PlayCost)>,
	/// The top card was looked at before the reveal now waiting (rules:
	/// replacement.peek-before-reveal).
	pub peeked: bool,
	/// "{1} or [Rainbow] less" is taken off the Power of what is being paid, as its player chose
	/// (rules: cost.either); else off the Energy.
	pub less_power: AskSingle,
	/// The answer to "you may play a 3 Might Mech unit token … instead" for the tokens the
	/// instruction now resolving plays (rules: token.instead).
	pub mech_instead: Option<bool>,
	/// The player whose turn comes once the extra turns are taken (rules: turn.extra; rule
	/// 737: an extra turn does not change the turn order).
	pub turn_after_extra: Option<PlayerId>,
	/// "Activate the conquer effects of units here" is queueing them: no conquer happened
	/// (rule 383.4.g.2).
	pub conquer_activated: bool,
	/// The times a spell of each card dealt damage this turn (rules: effect.spell-hits).
	pub spell_hits: Vec<(CardId, u32)>,
	/// The Might of each unit shown off, as it was shown (rule 832.1.d.1: checked when the
	/// card is shown, not as the effect resolves).
	pub shown_might: Vec<(ObjectId, u32)>,
	/// Weaponmaster's Equip being paid: the Equipment and the unit it goes on (rules:
	/// keyword.weaponmaster). Its Equip ability is paid as an activation, [A] less, and
	/// attaches at once.
	pub weaponmaster: Option<(ObjectId, ObjectId)>,
	/// Who kills the units that die now: the player whose effect is resolving and whether it
	/// is a spell; no player in a combat, where each side kills the other's (rules:
	/// trigger.you-kill).
	pub killer: Option<(Option<PlayerId>, bool)>,
	/// "You control it until I leave the board": (object, the player it goes back to, the
	/// source) (rules: control.until-leaves).
	pub borrowed: Vec<(ObjectId, PlayerId, ObjectId)>,
	/// "If this kills it, do this: …": reflexive abilities waiting for "it" to die in the next
	/// cleanup (rules: trigger.if-kills).
	pub if_kills: Vec<PendingTrigger>,
	/// "Take a turn after this one": the players who take the next turns, the last one first
	/// (rules: turn.extra).
	pub extra_turns: Vec<PlayerId>,
	/// The Expiration Step is waiting for what it put on the chain; then it starts again
	/// (rules: turn.ending.expiration; rule 317.2.f).
	pub expiring: bool,
	/// How many times this turn's Expiration Step started again (a guard against a loop).
	pub expirations: u8,
	/// The units on the board at the last cleanup and whether they were [Mighty] then: a unit
	/// that was not and is now "becomes Mighty" (rules: trigger.mighty).
	pub might_seen: Vec<(ObjectId, bool)>,
	/// The Might, at the last cleanup, of the units that watch their own Might ("When my Might
	/// becomes 10 or more"; rules: trigger.might-reached).
	pub might_reached: Vec<(ObjectId, u32)>,
	/// The question the game waits on, if any.
	pub prompt: Option<Prompt>,
	/// The open mode question is a "choose one that hasn't been chosen this turn" of this
	/// source and player: the answer is noted (rules: effect.modes.fresh).
	pub fresh_mode: Option<(ObjectId, PlayerId)>,
	/// The rest of a sequence interrupted by `prompt` while resolving.
	pub resume: Option<Resume>,
}

impl Revised for GameState {
	#[inline]
	fn revision(&self) -> Revision {
		self.revision
	}

	#[inline]
	fn touch(&mut self) {
		GameState::touch(self);
	}
}

impl GameState {
	/// The state is about to change: what was kept about it is no longer true.
	#[inline]
	pub fn touch(&mut self) {
		self.revision = Revision::fresh();
	}

	pub fn player(&self, id: PlayerId) -> &PlayerState {
		&self.players[id.index()]
	}

	pub fn player_mut(&mut self, id: PlayerId) -> &mut PlayerState {
		&mut self.players[id.index()]
	}

	pub fn object(&self, id: ObjectId) -> &GameObject {
		&self.objects[id.0 as usize]
	}

	pub fn object_mut(&mut self, id: ObjectId) -> &mut GameObject {
		Arc::make_mut(&mut self.objects[id.0 as usize]).change()
	}

	/// True while a chain exists (Closed state).
	pub fn is_closed(&self) -> bool {
		!self.chain.is_empty()
	}

	/// Objects at a location (units, and in a base also runes and gear).
	pub fn objects_at(&self, location: Location) -> &[ObjectId] {
		match location {
			Location::Base(player) => &self.player(player).base,
			Location::Battlefield(index) => &self.battlefields[index as usize].units,
		}
	}

	/// Players in turn order after `player` (wrapping), skipping conceded players.
	pub fn next_active_after(&self, player: PlayerId) -> PlayerId {
		arbiter_x_kernel::next_seat(&self.turn_order, player, |candidate| {
			!self.player(candidate).conceded
		})
	}

	/// Players still in the game, in turn order.
	pub fn active_players(&self) -> impl Iterator<Item = PlayerId> {
		self.turn_order
			.iter()
			.copied()
			.filter(|id| !self.player(*id).conceded)
	}

	/// The id list backing a zone (`None` for `Zone::Gone`).
	pub fn zone_list(&self, zone: Zone) -> Option<&Vec<ObjectId>> {
		Some(match zone {
			Zone::MainDeck(p) => &self.player(p).main_deck,
			Zone::RuneDeck(p) => &self.player(p).rune_deck,
			Zone::Hand(p) => &self.player(p).hand,
			Zone::Base(p) => &self.player(p).base,
			Zone::Trash(p) => &self.player(p).trash,
			Zone::Banishment(p) => &self.player(p).banishment,
			Zone::ChampionZone(p) => &self.player(p).champion_zone,
			Zone::LegendZone(p) => &self.player(p).legend_zone,
			Zone::Battlefield(index) => &self.battlefields[index as usize].units,
			Zone::Facedown(index) => &self.battlefields[index as usize].facedown,
			Zone::Chain => &self.chain_cards,
			Zone::Gone => return None,
		})
	}

	/// Mutable variant of [`GameState::zone_list`].
	pub fn zone_list_mut(&mut self, zone: Zone) -> Option<&mut Vec<ObjectId>> {
		Some(match zone {
			Zone::MainDeck(p) => &mut self.player_mut(p).main_deck,
			Zone::RuneDeck(p) => &mut self.player_mut(p).rune_deck,
			Zone::Hand(p) => &mut self.player_mut(p).hand,
			Zone::Base(p) => &mut self.player_mut(p).base,
			Zone::Trash(p) => &mut self.player_mut(p).trash,
			Zone::Banishment(p) => &mut self.player_mut(p).banishment,
			Zone::ChampionZone(p) => &mut self.player_mut(p).champion_zone,
			Zone::LegendZone(p) => &mut self.player_mut(p).legend_zone,
			Zone::Battlefield(index) => &mut self.battlefields[index as usize].units,
			Zone::Facedown(index) => &mut self.battlefields[index as usize].facedown,
			Zone::Chain => &mut self.chain_cards,
			Zone::Gone => return None,
		})
	}
}
