//! `Effect`: the instructions of spells and abilities, with their parameters.

use super::*;

/// What one instruction of a spell or an ability does (`games/riftbound/docs/CARD_FORMAT.md`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Effect {
	/// Deal damage to one target unit: a number, a count ("Deal 1 for each …"), or a unit's
	/// Might: "deal damage equal to my Might to an enemy unit here" (`{ might_of: me }`), "It
	/// deals damage equal to its Might to …" (`{ might_of: it }`, the unit an earlier
	/// instruction chose; then the unit dealing it is chosen first). The Might is read as it
	/// resolves; ignored if that unit has left the board.
	Deal { amount: Amount, target: TargetKind },
	/// The controller draws cards.
	Draw { count: u32 },
	/// Stun one target unit: it deals no combat damage until the end of turn (rules: stun).
	Stun { target: TargetKind },
	/// "Its base Might becomes 5 this turn" (rules: effect.base-might): its printed Might is
	/// replaced until the end of the turn; bonuses still add to it.
	BaseMight { amount: Amount, target: TargetKind },
	/// "Prevent the next 7 damage that would be dealt to it this turn" (rules: damage.prevent):
	/// a shield used up by the damage it stops, gone at the end of the turn. No `amount`: "The
	/// next time that unit would be dealt damage this turn, prevent it." (rules:
	/// damage.prevent-next), all of it, once.
	Prevent {
		#[serde(default, skip_serializing_if = "is_zero")]
		amount: u32,
		target: TargetKind,
	},
	/// Give one target unit +`amount` Might this turn, or -`amount` if negative (Disarm; Might
	/// never goes below 0). `minimum`: "to a minimum of N Might": it takes no more than what
	/// leaves the unit N Might.
	Might {
		amount: i32,
		target: TargetKind,
		#[serde(default, skip_serializing_if = "is_zero")]
		minimum: u32,
	},
	/// "Double a unit's Might this turn": +its current Might this turn. With `of`, +the Might of
	/// that unit instead ("Kill a friendly unit to give +Might equal to its Might to another
	/// friendly unit this turn"): `of` is chosen first; `it` is read even once it has died (its
	/// own bonuses, without auras).
	DoubleMight {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		of: Option<TargetKind>,
	},
	/// Kill the ability's own source (Temporary).
	KillSelf,
	/// Banish the ability's own source from wherever it is ("As you look at or reveal me from
	/// the top of your deck, you may banish me."; rules: trigger.seen). Not written in a card.
	BanishSelf,
	/// The controller gains XP (Hunt).
	GainXp { amount: u32 },
	/// "[Predict N]": look at the top `count` cards of your Main Deck, recycle any of them, one
	/// at a time; the rest stay on top (rules: keyword.predict; Vision is Predict 1).
	Predict {
		#[serde(default = "one_amount", skip_serializing_if = "is_one_amount")]
		count: Amount,
	},
	/// "You score 1 point." (rule 445: points from an effect).
	Score { points: u32 },
	/// "You win the game." (rules: win.effect): the controller wins at once.
	WinGame,
	/// "Take a turn after this one." (rules: turn.extra): the controller takes the next turn.
	ExtraTurn,
	/// "[Burn 2]": the controller puts the top cards of their Main Deck into their trash, one
	/// at a time; an empty Main Deck burns out first (rules: burn-out).
	Burn {
		count: u32,
		/// "When you burn a unit this way, do this: Give a friendly unit +Might equal to the
		/// burned card's Might this turn." (rules: burn.unit): for each unit burned, its
		/// printed Might is noted (`burned_might`) and this is done, its target chosen as it
		/// resolves.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		unit: Option<Box<Effect>>,
	},
	/// Kill one target unit.
	Kill { target: TargetKind },
	/// "Heal it": its damage is removed (rules: replacement.die).
	Heal { target: TargetKind },
	/// "Exhaust it" (an effect, not a cost).
	Exhaust { target: TargetKind },
	/// "The next time it would die this turn, heal it, exhaust it, and recall it instead.", "If
	/// it would die this turn, banish it instead.": the target keeps `effect` until the end of
	/// the turn; its next death is replaced by it ("it" is that unit; rules: replacement.die).
	InsteadOfDying {
		target: TargetKind,
		effect: Box<Effect>,
	},
	/// "Disempower it": the target permanent stops being Empowered (rules: keyword.empower).
	Disempower { target: TargetKind },
	/// Empower the source, or a target ("empower something here"; rules: keyword.empower). Its
	/// `empowered` grant becomes active.
	Empower {
		#[serde(default = "me_kind", skip_serializing_if = "is_me_kind")]
		target: TargetKind,
	},
	/// Attach the source gear to a unit you control (rules: keyword.equip).
	Equip { target: TargetKind },
	/// "Attach an Equipment you control to a unit you control." (rules: ability.granted-attach):
	/// the Equipment `target` is attached to the unit `to`. Ignored unless both are still legal.
	Attach {
		target: TargetKind,
		to: TargetKind,
		/// "Attach that Equipment to that unit or detach that Equipment from that unit.": an
		/// Equipment attached to that unit is detached instead; both have the same controller
		/// (rules: attachment.attach-or-detach).
		#[serde(default, skip_serializing_if = "is_false")]
		or_detach: bool,
	},
	/// Ready one target unit (or `me`).
	Ready { target: TargetKind },
	/// "It becomes a unit gear with Might equal to its Energy cost until you choose another gear
	/// with me." (rules: effect.unit-gear): the gear is also a unit, with that Might, until the
	/// source chooses another gear; it detaches from what it was attached to.
	UnitGear { target: TargetKind },
	/// Weaponmaster (rules: keyword.weaponmaster): pay the chosen Equipment's Equip cost, [A]
	/// less, to attach it to the source unit.
	Weaponmaster { target: TargetKind },
	/// Put one target card in a zone, not as a move and not as a death (rules: zone.put): its
	/// owner's hand ("Return a unit to its owner's hand", once `bounce`), its controller's base
	/// ("Recall", once `recall`), its owner's trash or banishment ("Banish a unit", "Banish
	/// this"), or the top or bottom of its owner's Main Deck ("Recycle it"). `target: me` on a
	/// spell is the spell itself as it resolves.
	Put { target: TargetKind, to: PutTo },
	/// Apply `effect` to every unit of a group ("deal 2 to all enemy units here"); `effect` is
	/// written for one unit (`target: any_unit`).
	Each {
		group: Query,
		effect: Box<Effect>,
		/// "Choose a friendly unit and a battlefield. Move all enemy units at that battlefield with
		/// less Might than the chosen unit …": a target chosen as it is played; only members with
		/// less Might than it, as it resolves (rules: target.less-might).
		#[serde(default, skip_serializing_if = "Option::is_none")]
		weaker_than: Option<TargetKind>,
	},
	/// Instructions in order ("Deal 3 to a unit. Draw 1."). At most one of them chooses a target.
	Then { steps: Vec<Effect> },
	/// Play `count` tokens (rules 179-187): to the controller's base, or "here" (the source's
	/// battlefield). `ready`: `None` = the type's default (units exhausted, gear ready).
	Token {
		token: TokenSpec,
		#[serde(default = "one")]
		count: u32,
		#[serde(default, skip_serializing_if = "is_false")]
		here: bool,
		/// "When I move from a location, play … there": where the source was before it last
		/// moved (rules: token.there).
		#[serde(default, skip_serializing_if = "is_false")]
		there: bool,
		/// A unit token with no place named: its player chooses their base or a battlefield
		/// they control as it is played (rules: token.place). "To your base" leaves it out.
		#[serde(default, skip_serializing_if = "is_false")]
		choose: bool,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		ready: Option<bool>,
		/// "Play a 2 Might Sand Soldier unit token for each Equipment you control": `count`
		/// tokens for each one counted (rules: token.per).
		#[serde(default, skip_serializing_if = "Option::is_none")]
		per: Option<Count>,
		/// "Then ready two of them": the first ones played enter ready.
		#[serde(default, skip_serializing_if = "is_zero")]
		ready_first: u32,
	},
	/// Add Energy and Power to the controller's rune pool (rules 430: an ability that adds
	/// resolves at once, without the chain). [A] can pay Power of any domain.
	Add {
		#[serde(default)]
		energy: u32,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		power: Vec<Power>,
		/// "Use only to play spells." (rules: add.spells-only), "Use only to play gear or use
		/// gear abilities." (Power only): what it may pay for.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		only: Option<AddOnly>,
	},
	/// The controller discards `count` cards of their choice (all of them if they have no more).
	Discard { count: u32 },
	/// Buff one target unit (rules: buff): it gets a +1 Might buff if it has none. The buff
	/// stays until the unit leaves the board.
	GiveBuff { target: TargetKind },
	/// The controller channels `count` runes from the top of their Rune Deck (rules: channel),
	/// ready unless `exhausted`.
	Channel {
		#[serde(default = "one")]
		count: u32,
		#[serde(default, skip_serializing_if = "is_false")]
		exhausted: bool,
	},
	/// Give one target unit keywords this turn ("Give a unit [Assault 3] this turn"), or with
	/// no end if `lasting` ("Give it [Temporary].").
	GiveKeywords {
		keywords: Vec<String>,
		target: TargetKind,
		#[serde(default, skip_serializing_if = "is_false")]
		lasting: bool,
		/// Cost changes given with the keywords (rules: cost.change).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		cost_changes: Vec<CostChange>,
		/// Prohibitions given with the keywords ("It can't be chosen by enemy spells and
		/// abilities this turn"; rules: prohibition).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		prohibitions: Vec<Prohibition>,
		/// Triggered abilities given with them ("This turn, that unit has "When I conquer, you
		/// may move me to my base.""; rules: ability.granted).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		triggers: Vec<Trigger>,
		/// Activated abilities given with them ("give it "[Rainbow][Rainbow]: Ready me."").
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		activated: Vec<Activated>,
		/// "[Assault] this turn equal to its Might": each keyword given with this value.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		amount: Option<Amount>,
		/// "give a friendly unit my keywords": the source's keywords, as it has them now.
		#[serde(default, skip_serializing_if = "is_false")]
		mine: bool,
	},
	/// "double the [Shield] of a unit you control here this turn": the unit gets as much of the
	/// keyword again this turn as it has now (rules: effect.double-keyword).
	DoubleKeyword {
		keyword: Keyword,
		target: TargetKind,
	},
	/// `effect`, on a unit that also passes `filter` ("Kill a unit with 3 Might or less").
	Where {
		filter: TargetFilter,
		effect: Box<Effect>,
	},
	/// "You may …": its chosen target may be left out. Played with no target, it does nothing.
	May { effect: Box<Effect> },
	/// "You may pay {1} to draw 1.", "you may exhaust me to …": a cost paid as it resolves (its
	/// controller pays, the source exhausts); nothing happens if it can't be paid. Triggers
	/// with it are optional and asked only when it can be paid.
	Pay {
		#[serde(default, skip_serializing_if = "is_zero")]
		energy: u32,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		power: Vec<Power>,
		#[serde(default, skip_serializing_if = "is_false")]
		exhaust: bool,
		/// "you may spend 3 XP to …".
		#[serde(default, skip_serializing_if = "is_zero")]
		xp: u32,
		effect: Box<Effect>,
	},
	/// "Choose a friendly unit. Kill an enemy unit with less Might than it." (rules:
	/// target.less-might): `than` first, then `target`, which must have less Might than it, as
	/// it is chosen and as it resolves.
	KillWeaker {
		than: TargetKind,
		target: TargetKind,
	},
	/// "Gain control of a spell. You may make new choices for it." (rules: control.spell): the
	/// chosen spell on the chain changes controller; its new controller may choose its targets
	/// again, slot by slot (`Decision::ChooseTarget`); its modes and destinations are kept.
	TakeSpell { target: TargetKind },
	/// "You may pay [Rainbow]. If you do, … Otherwise, …" (rules: cost.pay-or): asked as it
	/// resolves (`Decision::UseAbility`); `effect` once paid, `otherwise` if declined or if it
	/// can't be paid. The targets are `effect`'s; `otherwise` acts on the same ones.
	PayOr {
		#[serde(default, skip_serializing_if = "is_zero")]
		energy: u32,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		power: Vec<Power>,
		/// "You may pay 2 XP to …" (rules: cost.xp).
		#[serde(default, skip_serializing_if = "is_zero")]
		xp: u32,
		effect: Box<Effect>,
		otherwise: Box<Effect>,
	},
	/// Counter one target spell on the chain (rule 426): it does nothing and goes to its owner's
	/// trash; no cost is refunded.
	Counter {
		target: TargetKind,
		/// "Return it to its owner's hand instead of putting it in their trash."
		#[serde(default, skip_serializing_if = "is_false")]
		to_hand: bool,
		/// "Counter a spell unless its controller pays {2}.": that player may pay this much
		/// Energy as it resolves to keep the spell (rules: counter.unless).
		#[serde(default, skip_serializing_if = "is_zero")]
		unless_pays: u32,
		/// "Choose a friendly unit at a battlefield. Counter an enemy spell or ability that
		/// chooses it and no other friendly unit.": this is chosen first, and the spell must
		/// choose it and no other of the controller's units or gear (rules: counter.chooses-only).
		#[serde(default, skip_serializing_if = "Option::is_none")]
		chooses: Option<TargetKind>,
	},
	/// "Move me to its location and it to my original location.": the source and one target unit
	/// trade places (two moves, rules 421, 451); nothing happens if they are together, and a unit
	/// that can't move stays (rules: move.swap). With `other` ("Choose a unit you control and
	/// another unit you control at a different location. … move each to the other's
	/// location."), the two targets trade places instead, and with `either` only if at least
	/// one of them has that keyword.
	SwapPlaces {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		other: Option<TargetKind>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		either: Option<Keyword>,
	},
	/// Move one target unit (rules 421, 451): not a Standard Move, so no exhaust and no Ganking
	/// needed. `to`: a destination chosen as the spell is played (rule 355.4), its base, or the
	/// source's battlefield.
	Move {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "MoveTo::is_chosen")]
		to: MoveTo,
	},
	/// `effect` (a draw, a token) for the controller of the target chosen earlier in the
	/// sequence ("Kill a gear. Its controller draws 2."); `owner`: for its owner ("then its
	/// owner plays it": not who controlled it, after a control change).
	ItsController {
		effect: Box<Effect>,
		#[serde(default, skip_serializing_if = "is_false")]
		owner: bool,
	},
	/// `effect` for the attacker, then for the defender of the combat at the source's
	/// battlefield ("the attacker and defender each [Add] {1}"; rules:
	/// trigger.combat-start-here). No combat there: Ignored.
	Combatants { effect: Box<Effect> },
	/// `effect` at a battlefield chosen as it is played ("Deal 3 to all enemy units at a
	/// battlefield."): its "here" is that battlefield (rules: effect.at-battlefield).
	AtBattlefield {
		/// "Choose a battlefield where you have units": only those.
		#[serde(default, skip_serializing_if = "is_false")]
		with_your_units: bool,
		/// Chosen apart from the moves before it ("Move a friendly unit, then play a Bomb gear
		/// token to a battlefield."); otherwise it is the battlefield a move before it chose
		/// ("You may move up to one enemy unit to that battlefield.").
		#[serde(default, skip_serializing_if = "is_false")]
		apart: bool,
		/// "Choose an occupied enemy battlefield": only one an opponent controls (rules:
		/// battlefield.enemy).
		#[serde(default, skip_serializing_if = "is_false")]
		enemy: bool,
		effect: Box<Effect>,
	},
	/// `effect` if the condition holds as it resolves, else `otherwise` ("If you played this
	/// from your hand, draw 1.", "If I'm [Empowered], deal 2 instead.").
	If {
		condition: Condition,
		effect: Box<Effect>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		otherwise: Option<Box<Effect>>,
	},
	/// Two units deal damage equal to their Mights to each other, at the same time ("Choose a
	/// friendly unit and an enemy unit. They deal damage equal to their Mights to each other.",
	/// "We deal damage …": `target: me`). Ignored unless both are still legal and different.
	Trade {
		target: TargetKind,
		other: TargetKind,
	},
	/// "Swap the Mights of two units at the same battlefield this turn.": two different units of
	/// `target`, the second at the first one's battlefield; each gets, this turn, the Might the
	/// other had. Ignored unless both are still legal, different and together.
	SwapMight { target: TargetKind },
	/// "You may kill a gear. If you do, buff me.": `effect` only if `action` was carried out
	/// (not Ignored); the targets of both are chosen together, the action's first.
	///
	/// `cost`: "you may discard 1 to …", "kill me to …". At the start of a triggered ability it
	/// is the ability's cost, paid as it is put on the chain (rules: trigger.cost).
	IfYouDo {
		action: Box<Effect>,
		effect: Box<Effect>,
		#[serde(default, skip_serializing_if = "is_false")]
		cost: bool,
	},
	/// "Units you play this turn enter ready.", "Friendly units enter ready this turn."
	UnitsEnterReady,
	/// "You can hide ignoring costs this turn." (rules: effect.free-hides).
	FreeHides,
	/// "Return your Chosen Champion from your trash to your Champion Zone if it is empty."
	/// (rules: effect.return-champion).
	ReturnChampion,
	/// "Activate the conquer effects of units here." (rules: trigger.conquer-effects): each
	/// unit at the source's battlefield, of the effect's controller, triggers its "When I
	/// conquer" abilities.
	ConquerEffects,
	/// "Opponents can't play spells this turn." (`spells`), "opponents can't play cards this
	/// turn."; `who: friendly` for its controller ("Its controller can't play spells this
	/// turn." after `its_controller`).
	CantPlay {
		spells: bool,
		#[serde(default = "enemy_side", skip_serializing_if = "is_enemy_side")]
		who: Side,
	},
	/// "Choose one — • … • …": its controller chooses one mode as it goes on the chain (rules
	/// 355.3, 403.2), then that mode is the ability (targets follow).
	Choose {
		one: Vec<Effect>,
		/// "Choose two —": that many different modes, done in the printed order.
		#[serde(default = "one", skip_serializing_if = "is_one_u32")]
		count: u32,
		/// "Choose one you haven't already chosen —": each repeat of the spell takes a mode
		/// not taken before (rules: keyword.repeat, play.mode).
		#[serde(default, skip_serializing_if = "is_false")]
		fresh: bool,
	},
	/// The instruction, `count` times. A number: "Do this 2 times: Deal 3 to a unit. (You can
	/// choose different units)", each time on its own target chosen as it is played, a later
	/// one may choose the same unit again; up to two targets (`Choice::Play` holds two). A
	/// count: "Draw 1 for each of your [Mighty] units", the instruction (without a target) runs
	/// once per counted thing, counted as it resolves.
	Times { count: Amount, effect: Box<Effect> },
	/// "Buff up to four friendly units", "Move up to 2 friendly units to base": the
	/// instruction on each of up to `count` different targets, chosen as it is played or goes on
	/// the chain. Each one may be left out; once one is, so are the rest. `same_location`: "up
	/// to three units at the same location": the later ones where the first one is.
	/// `total_might`: "at a battlefield with total Might 4 or less": all at the first one's
	/// battlefield, their Might added at most this as they are chosen.
	UpTo {
		count: u32,
		#[serde(default, skip_serializing_if = "is_false")]
		same_location: bool,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		total_might: Option<u32>,
		/// "up to one enemy unit at each location": each at a location the others are not.
		#[serde(default, skip_serializing_if = "is_false")]
		each_location: bool,
		effect: Box<Effect>,
	},
	/// "Choose an opponent. They score 1 point.", "Choose a player. They [Burn 1].": a player of
	/// `side` (seen by the controller) is chosen as it is played or goes on the chain, then
	/// `effect` (nothing to choose) is done by that player ("they").
	ChosenPlayer {
		#[serde(default)]
		side: Side,
		effect: Box<Effect>,
	},
	/// "Discard a card as an additional cost" (rules: discard): the controller discards the card
	/// `target` names in their hand (a discard: it triggers "When you discard me").
	DiscardCard { target: TargetKind },
	/// "Spend a buff" (rules: buff.spend): the controller removes the buff of one of their
	/// units, asked when several have one, not a target (rule 355.10.c.1); Ignored if none has
	/// a buff. "You may spend a buff to draw 1" has it as the cost of an `IfYouDo`: such a
	/// trigger is asked only when a buff can be spent.
	SpendBuff,
	/// "Spend a buff as an additional cost", "spend its buff": the target's buff is removed
	/// (rules: buff.spend); Ignored if it has none.
	RemoveBuff { target: TargetKind },
	/// "replace that battlefield with a Brush battlefield token", "replace this with the
	/// battlefield it replaced" (rules: battlefield.replace): the battlefield `target` names
	/// (`it`: the one a legend's conquest or hold saw; `me`: this battlefield) gets the token
	/// `with` in its place, or (none) the battlefield it replaced, back from banishment.
	ReplaceBattlefield {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		with: Option<CardId>,
	},
	/// "Move an enemy gear to your base. You control it until I leave the board. If it's an
	/// Equipment, attach it to me." (rules: control.until-leaves): the controller takes it
	/// while the source stays on the board; then it goes back to the base of the player who
	/// controlled it.
	Borrow { target: TargetKind },
	/// "It becomes a copy of that unit." (rules: effect.copy): "it" (the token played just
	/// before) takes the printed characteristics of the unit `of`; with `attached`, "The equipped
	/// unit becomes a copy of that unit for as long as this is attached to it." (the unit this
	/// Equipment is attached to, while it is).
	BecomeCopy {
		of: TargetKind,
		#[serde(default, skip_serializing_if = "is_false")]
		attached: bool,
	},
	/// "Buffs give an additional +1 Might to friendly units this turn." (rules: buff): each buff
	/// on the controller's units gives `amount` more Might until the turn ends.
	BuffsGiveMore { amount: u32 },
	/// "Double my Might this combat": the Might the instruction gives lasts until the combat ends
	/// instead of the turn (`GameObject.combat_bonus`; rules: effect.this-combat).
	ThisCombat { effect: Box<Effect> },
	/// "Stun a friendly unit and an enemy unit at the same battlefield": every target after the
	/// first is at the first one's battlefield (rules: target.same-battlefield).
	SameBattlefield { effect: Box<Effect> },
	/// "Give that unit +Might equal to that spell's Energy cost this turn": the printed `value`
	/// of `from` (bound first; read even once it has left), as Might for `target` this turn.
	MightFrom {
		from: TargetKind,
		value: ShownValue,
		target: TargetKind,
	},
	/// "Detach an Equipment from it" (a unit: one of its Equipment, chosen as it resolves when
	/// several) or "detach it" (an Equipment); `may`: "you may" (asked as it resolves; rules:
	/// attachment.detach).
	Detach {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "is_false")]
		may: bool,
		/// "you may attach one of its Equipment to me": the Equipment goes to the source instead
		/// (rules: attachment.take).
		#[serde(default, skip_serializing_if = "is_false")]
		to_me: bool,
	},
	/// "Each player kills one of their units.", "Each player draws 1." (rules:
	/// effect.each-player): each player in turn order, from the turn player, does `effect` as its
	/// controller. Its target ("one of their units": a friendly unit) is chosen by that player as
	/// it resolves, not as it is played; with none, that player does nothing. `from_next`:
	/// "Starting with the next player", from the player after its controller. A "may" effect
	/// can be declined by each player in turn.
	EachPlayer {
		effect: Box<Effect>,
		#[serde(default, skip_serializing_if = "is_false")]
		from_next: bool,
		/// "Each opponent …": only the players other than its controller.
		#[serde(default, skip_serializing_if = "is_false")]
		opponents: bool,
	},
	/// "Then you may do this: Choose a unit in their trash and play it" (rules:
	/// effect.choose-on-resolve): the controller chooses `effect`'s target as it resolves, not as
	/// it is played; with none, nothing happens.
	ChooseOnResolve { effect: Box<Effect> },
	/// "Play a unit from your trash, ignoring its Energy cost.", "Banish a friendly unit, then
	/// play it to base, ignoring its cost." (rules: play.by-effect): the controller plays
	/// `target` now, as this resolves, from where it is and at any speed, its cost changed by
	/// `cost`; a unit or gear goes to base if `to_base`, else where they choose. Its choices
	/// are asked as for any play; it is not played if it can't be (Ignored).
	Play {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "PlayCost::is_pay")]
		cost: PlayCost,
		#[serde(default, skip_serializing_if = "is_false")]
		to_base: bool,
		/// "… plays it to any battlefield": a unit may go to any battlefield, held or not.
		#[serde(default, skip_serializing_if = "is_false")]
		anywhere: bool,
		/// "Reduce its Energy cost by the Might of the unit you recycled": read as it resolves.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		reduce: Option<Amount>,
		/// "Recycle that spell after you play it.": it goes to the bottom of its owner's Main
		/// Deck instead of the trash as it resolves.
		#[serde(default, skip_serializing_if = "is_false")]
		recycle: bool,
		/// "… plays it to the same location": a unit or gear goes where "it" was before it left
		/// the board.
		#[serde(default, skip_serializing_if = "is_false")]
		same_place: bool,
		/// "… back to the same location or to their base": with `same_place`, its player
		/// chooses between the two.
		#[serde(default, skip_serializing_if = "is_false")]
		or_base: bool,
		/// "play a unit from hand to a battlefield you control": only to one its player controls
		/// (rules: play.by-effect).
		#[serde(default, skip_serializing_if = "is_false")]
		to_yours: bool,
		/// "play a card with [Hidden] from your hand here": a unit may also go to the source's
		/// battlefield (rules: play.by-effect).
		#[serde(default, skip_serializing_if = "is_false")]
		here: bool,
		/// "a unit with less Might than that unit had": only a card whose printed Might is
		/// below this, read as it resolves (rules: effect.returned-might).
		#[serde(default, skip_serializing_if = "Option::is_none")]
		under: Option<Amount>,
	},
	/// "Look at the top 3 cards of your Main Deck. You may reveal a unit from among them and
	/// draw it. Recycle the rest." (rules: effect.dig): the controller looks at the top `count`
	/// cards (all players see them if `reveal`), takes one of them that is `what` (any card if
	/// none) and passes `filter` (`may`: or none), into the hand or to play it (`take`), and
	/// the rest are recycled or trashed (`rest`).
	Dig {
		count: u32,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		what: Option<Chooses>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		filter: Option<TargetFilter>,
		#[serde(default, skip_serializing_if = "is_false")]
		may: bool,
		#[serde(default, skip_serializing_if = "DigTake::is_hand")]
		take: DigTake,
		#[serde(default, skip_serializing_if = "DigRest::is_recycle")]
		rest: DigRest,
		#[serde(default, skip_serializing_if = "is_false")]
		reveal: bool,
		/// "You may play one of them, reducing its cost by {2}." (`take: play`): its Energy cost
		/// is that much less (rules: effect.dig).
		#[serde(default, skip_serializing_if = "is_zero")]
		reduce: u32,
		/// "If the played card is a unit, you may play it here.": it may also go to the source's
		/// battlefield.
		#[serde(default, skip_serializing_if = "is_false")]
		here: bool,
		/// "Each opponent reveals the top card of their Main Deck. Choose one …": the cards are
		/// the top ones of an opponent's Main Deck; its controller takes and plays the card
		/// (rules: effect.dig-opponent).
		#[serde(default, skip_serializing_if = "is_false")]
		opponent: bool,
		/// "Each opponent reveals …": they do, not its controller (rules:
		/// replacement.peek-before-reveal).
		#[serde(default, skip_serializing_if = "is_false")]
		they_reveal: bool,
		/// "that has Might up to 1 more than the killed unit": only a card whose printed Might
		/// is at most the Might "it" had plus this (rules: effect.dig).
		#[serde(default, skip_serializing_if = "Option::is_none")]
		might_over_it: Option<u32>,
	},
	/// "Choose an opponent. They reveal their hand. Choose a non-unit card from it, and recycle
	/// that card." (rules: effect.reveal-hand): the controller (the chosen player, "they")
	/// reveals their hand; then, if `take` is set, the source's controller chooses a card of
	/// it that is `what` (any card if none) and passes `filter` (`may`: or none), and it is
	/// recycled or discarded (`take`). `again`: the hand an earlier instruction revealed; the
	/// choice alone, nothing is revealed a second time.
	RevealHand {
		#[serde(default, skip_serializing_if = "is_false")]
		again: bool,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		what: Option<Chooses>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		filter: Option<TargetFilter>,
		#[serde(default, skip_serializing_if = "is_false")]
		may: bool,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		take: Option<DigTake>,
	},
	/// "You can look at their facedown cards this turn." (rules: effect.look-facedown): the
	/// source's controller knows the controller's facedown cards (the chosen player's).
	LookFacedown,
	/// "Ready 2 runes", "ready up to 2 runes" (`count`), "ready your runes" (no count): the
	/// controller's exhausted runes become ready (rules: effect.ready-runes).
	ReadyRunes {
		#[serde(default, skip_serializing_if = "Option::is_none")]
		count: Option<u32>,
		/// "Ready up to 2 runes": the controller chooses how many, none included.
		#[serde(default, skip_serializing_if = "is_false")]
		up_to: bool,
		/// The domains chosen, one per rune, when the exhausted runes differ (the engine's own:
		/// a card never writes it).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		domains: Vec<Domain>,
	},
	/// "Ready your legend." (rules: effect.ready-legend): the controller's legend becomes ready.
	ReadyLegend,
	/// "… exhaust a legend" (after "choose a player"; rules: effect.ready-legend): the
	/// controller's legend becomes exhausted.
	ExhaustLegend,
	/// "Reveal cards from the top of your Main Deck until you reveal a unit. Play it, ignoring
	/// its cost, and recycle the rest." (rules: effect.reveal-until).
	RevealUntil { what: Chooses },
	/// "Take control of it and recall it.": the unit goes to the base of the player the effect
	/// belongs to, who controls it from now on; its Equipment stays behind, detached (rules:
	/// control.take).
	/// With `stay` ("Take control of an enemy unit at a battlefield.": rules: control.take-here),
	/// it stays where it is: its battlefield becomes contested by its new controller.
	TakeControl {
		target: TargetKind,
		#[serde(default, skip_serializing_if = "is_false")]
		stay: bool,
	},
	/// "Lose control of that unit and recall it" (rules: control.take-here): a unit its owner
	/// does not control goes back to them, in their base.
	ReturnControl { target: TargetKind },
	/// "Each player chooses a unit they control.": the unit is kept by `the_rest` (rules:
	/// effect.kill-rest).
	Spare { target: TargetKind },
	/// "Kill the rest.": every unit on the board no `spare` of this source kept is killed.
	/// `recycle`: "Each player chooses 2 units, 2 gear, 2 runes, and 2 cards in their hands.
	/// Recycle the rest." (rules: effect.recycle-rest): every unit, gear and rune on the board
	/// and every card in a hand not kept goes to the bottom of its deck.
	TheRest {
		#[serde(default, skip_serializing_if = "is_false")]
		recycle: bool,
	},
	/// "When you play a spell, … you may banish it. Then, if there are four spells banished
	/// with me, put each in its trash, …" (rules: effect.banish-with-me): the spell that made
	/// this trigger, still on the chain, is banished with the source once it has resolved
	/// (not if it is countered or put itself elsewhere). As the `at`th is banished with it,
	/// they all go to their owners' trashes and `effect` runs for the source's controller.
	BanishWithMe { at: u32, effect: Box<Effect> },
	/// "… at the end of this turn", "Disempower it at end of turn" (rules: effect.end-of-turn):
	/// the effect waits and triggers in this turn's Ending Phase, for the same controller; "it"
	/// is still the unit chosen before.
	AtEndOfTurn { effect: Box<Effect> },
	/// "Then if you revealed a Poro, do this: [Buff] a friendly unit.", "Then you may do this:
	/// Empower it." (rules: trigger.reflexive): a new ability goes on the chain once this one
	/// has resolved, its targets chosen then; `optional` ("you may") is decided as it is put
	/// there. "It" is still the unit chosen or played before.
	DoThis {
		effect: Box<Effect>,
		#[serde(default, skip_serializing_if = "is_false")]
		optional: bool,
	},
	/// "When I hold, at the start of your next Main Phase, you may move an enemy unit to this
	/// battlefield", "the next time you play a unit this turn, ready it and [Buff] it" (rules:
	/// effect.later): the effect waits for that moment (`play` filters the card played), for the
	/// same controller, and lapses at the end of the turn.
	Later {
		at: Moment,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		play: Option<PlayFilter>,
		/// "The next three times you play a unit this turn": it waits again until used this many
		/// times.
		#[serde(default = "one", skip_serializing_if = "is_one_u32")]
		times: u32,
		effect: Box<Effect>,
	},
	/// "The next unit you play this turn (even from face down) can be played to any battlefield."
	/// (rules: effect.play-anywhere).
	PlayAnywhere,
	/// "Prevent all spell and ability damage this turn." (rules: damage.prevent-spells): no
	/// spell or ability deals damage to a unit for the rest of the turn; combat damage still
	/// does.
	PreventSpellDamage,
	/// "Recycle all your runes" (rules: effect.recycle-runes). `one`: "Recycle one of your
	/// runes." (rules: effect.recycle-rune): the controller chooses one of their runes as it
	/// resolves; it goes to the bottom of their Rune Deck.
	RecycleRunes {
		#[serde(default, skip_serializing_if = "is_false")]
		one: bool,
	},
	/// "Double all damage that would be dealt to it this turn." (rules: damage.double).
	DoubleDamage { target: TargetKind },
	/// "Your next card costs {2}[Rainbow][Rainbow] less.", "the next spell you play this turn
	/// costs {5} less" (rules: cost.next): the controller's next card that passes `play` costs
	/// that much less; `this_turn`: unused, it lapses at the end of the turn.
	NextCostsLess {
		#[serde(default, skip_serializing_if = "is_zero")]
		energy: u32,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		power: Vec<Power>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		play: Option<PlayFilter>,
		#[serde(default, skip_serializing_if = "is_false")]
		this_turn: bool,
		/// "The next unit you play this turn has [Accelerate].", "The next spell you play this
		/// turn deals 1 Bonus Damage.": keywords that card has as it is played, and this turn
		/// (rules: effect.next-has).
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		keywords: Vec<String>,
	},
	/// "If this kills it, do this: draw 1." (rules: trigger.if-kills): a reflexive ability that
	/// triggers if "it" (the unit just dealt damage) dies in the next cleanup.
	IfKillsIt { effect: Box<Effect> },
	/// "It deals damage equal to its Might split among enemy units at battlefields. Then for
	/// each unit this kills, do this: Gain 1 XP." (rules: damage.split): the unit `from` (chosen
	/// as it is played) deals its Might, each point given as it resolves to a `target` (one
	/// question per point; all of it to the only one there is), all at once; `per_kill` waits
	/// for each unit it damaged to die in the next cleanup.
	Split {
		from: TargetKind,
		target: TargetKind,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		per_kill: Option<Box<Effect>>,
		/// "deal 5 damage split among any number of enemy units here": this much instead of
		/// the Might of `from`.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		amount: Option<u32>,
		/// "any number of": none may be chosen (rule 355.13).
		#[serde(default, skip_serializing_if = "is_false")]
		or_none: bool,
	},
	/// "Choose a friendly unit. This turn, increase its Might to the Might of another friendly
	/// unit." (rules: effect.might-to): `target` first, then `from`; `target` gets the
	/// difference this turn, read as it resolves (nothing if it is not lower).
	MightTo {
		target: TargetKind,
		from: TargetKind,
	},
	/// "Deal 6 to it unless its controller has you draw 2.", "Each other player chooses Cards or
	/// Runes.", "They guess a card type." (rules: effect.picks): as it resolves, a player
	/// chooses one of `one` (`Decision::ChooseMode`), and it is done for the effect's
	/// controller. `by: enemy`: an opponent (the controller of its enemy target, the player it
	/// chose, else the next one); `friendly`: its controller.
	Picks { by: Side, one: Vec<Effect> },
	/// "Pay any amount of [Rainbow] to deal that much damage …", "Pay any amount of Energy to
	/// [Add] that much [Rainbow]." (rules: cost.any-amount): as it resolves, its controller
	/// chooses how much to pay (Power of any domain if `power`, else Energy; one mode per
	/// amount they can pay), pays, and `effect` reads the amount as the count `paid`.
	PayAny {
		#[serde(default, skip_serializing_if = "is_false")]
		power: bool,
		effect: Box<Effect>,
	},
	/// "Reveal the top card of your Main Deck. If it has that type, recycle it. Otherwise, draw
	/// it." (rules: effect.guess): `what` is the type guessed.
	Guess { what: Chooses },
	/// "Reveal the top 5 cards of your Main Deck. … for each card with [Hidden], then recycle
	/// them." (rules: effect.reveal-top): the cards that pass `filter` are counted (the count
	/// `revealed`), then all go to the bottom of the deck.
	RevealTop {
		count: u32,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		filter: Option<TargetFilter>,
	},
	/// "Each player reveals the top card of their Main Deck. If you revealed a card with the
	/// lowest Energy cost, draw it. Recycle the rest." (rules: effect.reveal-contest).
	RevealContest,
	/// "Reveal the top rune of your rune deck, then recycle it. Do one of the following based on
	/// its domain: …" (rules: effect.reveal-rune): the case of its domain, if any.
	RevealRune { cases: Vec<RuneCase> },
	/// "Give a friendly unit +Might equal to the burned card's Might this turn.": +`amount`
	/// Might this turn, read as it resolves (rules: effect.might-by).
	MightBy { amount: Amount, target: TargetKind },
	/// "You may play this from your trash for [Rainbow]." (a spell, as it resolves; rules:
	/// effect.replay): once it is in the trash, its controller may play it again for `cost`.
	/// With `by_target` ("Its controller may play this spell again for [Rainbow]."), the
	/// controller of the unit it chose may.
	Replay {
		cost: PlayCost,
		#[serde(default, skip_serializing_if = "is_false")]
		by_target: bool,
	},
	/// "Choose one of those legends and add it to your Legend Zone while I'm on the board.":
	/// one of the extra legends of its controller's deck, asked as modes (rules:
	/// effect.add-legend).
	ChooseLegend,
	/// The legend chosen: it is in its controller's Legend Zone until the source leaves the
	/// board (rules: effect.add-legend).
	AddLegend { card: CardId },
	/// "Put a (tag) unit you own into your hand from your Champion Zone or the board." (rules:
	/// effect.pick-up): a unit with one of `tags` that its controller owns, on the board or in
	/// their Champion Zone, chosen as it resolves when there are several.
	PickUp { tags: Vec<String> },
}

impl Effect {
	/// "Return a unit to its owner's hand."
	pub const fn bounce(target: TargetKind) -> Self {
		Effect::Put {
			target,
			to: PutTo::Hand,
		}
	}

	/// "Recall a unit" (to its controller's base, not a move).
	pub const fn recall(target: TargetKind) -> Self {
		Effect::Put {
			target,
			to: PutTo::Base,
		}
	}
}
