//! Per-viewer redacted views. Hidden information never leaves the engine through here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use arbiter_x_kernel::{CardId, ObjectId, Pending, PlayerId, Viewer};

use crate::cards::CardPool;
use crate::decision::Decision;
use crate::event::Event;
use crate::state::{GameObject, GameState, Phase, RunePool, Showdown, Zone};

/// Can `viewer` see the identity of `object`?
pub fn can_see(viewer: Viewer, object: &GameObject) -> bool {
	viewer.sees(object.zone.privacy(), object.known_to)
}

/// A state `viewer` cannot tell from `state`, made from what the viewer may know only. Its own
/// Main Deck and rune deck: the cards it does not see, drawn again among themselves. Each
/// other player's hand, Main Deck, rune deck and facedown cards: drawn from a deck made for
/// that player's legend, less the cards the viewer saw of it. That deck comes from the best
/// knowledge there is: a deck known for the legend (`CardPool::known_lists`) while one holds
/// every card the viewer saw of the deck, else how often the legend's decks play each card
/// (`CardPool::known_usage`), else the cards of the legend's domains. That order was measured
/// (`arbiter-x-kernel-rift-cli guess`): a list keeps which cards go together, and a card no list has
/// says the deck is another one. One card in ten is any card of the domains (`OFF_LIST`).
/// The cards really there are not read. Cards the viewer sees and cards a question in progress
/// names (a dig, a Predict, a play from a deck) stay.
pub fn imagine(state: &GameState, pool: &CardPool, viewer: PlayerId, seed: u64) -> GameState {
	let mut imagined = state.clone();
	imagined.touch();
	let mut rng = arbiter_x_kernel::GameRng::from_seed(seed);
	let pinned = named_by_prompt(state);
	let sees = |object: &GameObject| {
		pinned.contains(&object.id) || can_see(Viewer::Player(viewer), object)
	};
	let unseen = |ids: &[ObjectId]| -> Vec<ObjectId> {
		let mut ids: Vec<ObjectId> = ids
			.iter()
			.copied()
			.filter(|id| !sees(state.object(*id)))
			.collect();
		ids.sort();
		ids
	};
	for player in &state.players {
		let mut main = unseen(&player.main_deck);
		let runes = unseen(&player.rune_deck);
		if player.id == viewer {
			for objects in [main, runes] {
				let cards: Vec<CardId> = objects
					.iter()
					.map(|id| state.object(*id).card.clone())
					.collect();
				let cards = rng.deal_again(cards);
				for (id, card) in objects.into_iter().zip(cards) {
					imagined.object_mut(id).card = card;
				}
			}
			continue;
		}
		main.extend(unseen(&player.hand));
		main.sort();
		let facedown: Vec<ObjectId> = state
			.battlefields
			.iter()
			.flat_map(|field| field.facedown.iter().copied())
			.filter(|id| state.object(*id).owner == player.id && !sees(state.object(*id)))
			.collect();
		let seen: Vec<&CardId> = state
			.objects
			.iter()
			.filter(|object| object.owner == player.id && object.zone != Zone::Gone && sees(object))
			.map(|object| &object.card)
			.collect();
		let mut guess = Guess::of(state, pool, player.id, &seen, &mut rng);
		let hidden = |card: &CardId| {
			pool.get(card)
				.is_some_and(|def| def.has_keyword(crate::cards::Keyword::Hidden))
		};
		for id in facedown {
			if let Some(card) = guess.main.take(&mut rng, &hidden) {
				imagined.object_mut(id).card = card;
			}
		}
		for id in main {
			if let Some(card) = guess.card(&mut rng) {
				imagined.object_mut(id).card = card;
			}
		}
		for id in runes {
			if let Some(card) = guess.runes.take(&mut rng, &|_| true) {
				imagined.object_mut(id).card = card;
			}
		}
	}
	imagined
}

/// The cards the question in progress names: an imagined state keeps them.
pub fn named_by_prompt(state: &GameState) -> Vec<ObjectId> {
	use crate::state::{PaidAction, Prompt};
	match &state.prompt {
		Some(Prompt::Dig(digging)) => digging.cards.clone(),
		Some(Prompt::Predict { card, next, .. }) => {
			std::iter::once(*card).chain(next.iter().copied()).collect()
		}
		Some(Prompt::Play(draft)) => vec![draft.card],
		Some(Prompt::Pay(payment)) => match &payment.action {
			PaidAction::Play(draft) => vec![draft.card],
			_ => Vec::new(),
		},
		_ => Vec::new(),
	}
}

/// Cards to draw from: those left of a list first, then the whole list again.
struct Stock {
	left: Vec<CardId>,
	all: Vec<CardId>,
}

impl Stock {
	/// `all` less one copy for each card of `seen`, shuffled.
	fn new(all: Vec<CardId>, seen: &[&CardId], rng: &mut arbiter_x_kernel::GameRng) -> Stock {
		let mut left = all.clone();
		for card in seen {
			if let Some(index) = left.iter().position(|held| held == *card) {
				left.remove(index);
			}
		}
		rng.shuffle(&mut left);
		Stock { left, all }
	}

	/// The next card `wanted` accepts (else the next card); none only from an empty list.
	fn take(
		&mut self,
		rng: &mut arbiter_x_kernel::GameRng,
		wanted: &dyn Fn(&CardId) -> bool,
	) -> Option<CardId> {
		if self.left.is_empty() {
			self.left = self.all.clone();
			rng.shuffle(&mut self.left);
		}
		let index = self
			.left
			.iter()
			.rposition(wanted)
			.or(self.left.len().checked_sub(1))?;
		Some(self.left.remove(index))
	}
}

/// Out of 10 hidden cards of another player's hand and Main Deck, how many are drawn from
/// any card of its legend's domains: what is known of a legend's decks is a hint, not a rule.
const OFF_LIST: u32 = 1;

/// What a player's hidden cards are drawn from.
struct Guess {
	main: Stock,
	runes: Stock,
	/// Any card of the legend's domains.
	any: Stock,
}

impl Guess {
	/// From what is public of `player`: its legend, and `seen`, its cards the viewer sees.
	fn of(
		state: &GameState,
		pool: &CardPool,
		player: PlayerId,
		seen: &[&CardId],
		rng: &mut arbiter_x_kernel::GameRng,
	) -> Guess {
		use crate::cards::{CardType, KnownList, UsedCard};
		let legend = state
			.player(player)
			.legend_zone
			.first()
			.map(|id| &state.object(*id).card);
		// The cards of the legend's domains (every card when none fits).
		let identity = legend
			.and_then(|legend| pool.get(legend))
			.map(|def| &def.domains);
		let of_type = |types: &[CardType]| -> Vec<CardId> {
			let cards = |fitting: bool| -> Vec<CardId> {
				pool.iter()
					.filter(|def| types.contains(&def.card_type))
					.filter(|def| {
						!fitting
							|| identity.is_none_or(|identity| {
								def.domains.iter().all(|domain| identity.contains(domain))
							})
					})
					.map(|def| def.id.clone())
					.collect()
			};
			let fitting = cards(true);
			if fitting.is_empty() {
				cards(false)
			} else {
				fitting
			}
		};
		let any = of_type(&[CardType::Unit, CardType::Gear, CardType::Spell]);
		// The lists that hold the most of what was seen; one of them by the seed.
		let lists = legend.map_or(&[][..], |legend| pool.known_lists(legend));
		let fit = |list: &KnownList| {
			let mut left: Vec<&CardId> = list.main.iter().collect();
			seen.iter()
				.filter(|card| {
					left.iter()
						.position(|held| held == *card)
						.map(|index| left.swap_remove(index))
						.is_some()
				})
				.count()
		};
		let best = lists.iter().map(fit).max();
		let fitting: Vec<&KnownList> = lists
			.iter()
			.filter(|list| Some(fit(list)) == best)
			.collect();
		// A list is trusted while it holds every card seen of the deck; a card no list has
		// says the deck is another one, and the usage table knows more of those.
		let shown = seen.iter().filter(|card| any.contains(card)).count();
		let usage = legend.and_then(|legend| pool.known_usage(legend));
		let listed = !fitting.is_empty() && (usage.is_none() || best == Some(shown));
		let mut known = None;
		if listed {
			let list = fitting[rng.below(fitting.len() as u32) as usize];
			known = Some((list.main.clone(), list.runes.clone()));
		} else if let Some(usage) = usage {
			// A deck by usage: each card in or out by its share of decks, with its usual
			// copies, and every card seen in at least the copies seen.
			let mut deck = |cards: &[UsedCard]| -> Vec<CardId> {
				let mut deck = Vec::new();
				for used in cards {
					let plays = rng.below(100) < used.share;
					let more = rng.below(10) < used.copies % 10;
					let held = seen.iter().filter(|card| ***card == used.card).count() as u32;
					let copies = if plays {
						(used.copies / 10 + u32::from(more)).max(1)
					} else {
						0
					};
					for _ in 0..copies.max(held) {
						deck.push(used.card.clone());
					}
				}
				deck
			};
			let (main, runes) = (deck(&usage.main), deck(&usage.runes));
			if !main.is_empty() && !runes.is_empty() {
				known = Some((main, runes));
			}
		}
		if known.is_none()
			&& let Some(list) = fitting.first()
		{
			known = Some((list.main.clone(), list.runes.clone()));
		}
		let (main, runes) = known.unwrap_or_else(|| (any.clone(), of_type(&[CardType::Rune])));
		Guess {
			main: Stock::new(main, seen, rng),
			runes: Stock::new(runes, seen, rng),
			any: Stock::new(any, &[], rng),
		}
	}

	/// A card of the hand or the Main Deck: mostly of the deck guessed, now and then any card.
	fn card(&mut self, rng: &mut arbiter_x_kernel::GameRng) -> Option<CardId> {
		let off_list = rng.below(10) < OFF_LIST;
		if off_list && let Some(card) = self.any.take(rng, &|_| true) {
			return Some(card);
		}
		self.main.take(rng, &|_| true)
	}
}

/// Can `viewer` see what is in `zone` (by default)?
pub fn zone_visible(viewer: Viewer, zone: Zone) -> bool {
	viewer.sees(zone.privacy(), 0)
}

/// A visible card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
	pub id: ObjectId,
	pub card: CardId,
	pub controller: PlayerId,
	pub exhausted: bool,
	pub damage: u32,
	/// Current Might (units only), including Assault/Shield in combat.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub might: Option<u32>,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub stunned: bool,
	/// Might added (or taken) "this turn" (already counted in `might`).
	#[serde(default, skip_serializing_if = "is_zero_i32")]
	pub might_bonus: i32,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub empowered: bool,
	/// Has a +1 Might buff (already counted in `might`).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub buffed: bool,
	/// Keywords given "this turn".
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub turn_keywords: Vec<String>,
	/// Keywords given with no end ("Give it [Temporary].").
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub keywords: Vec<String>,
	/// What it can't do "this turn", given by an effect ("They can't move it this turn"; rules:
	/// prohibition).
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub turn_prohibitions: Vec<crate::cards::Act>,
	/// Equipment: the unit it is attached to.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub attached_to: Option<ObjectId>,
	/// The card it is a copy of (rules: effect.copy).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub copy_of: Option<CardId>,
	/// The tag or the spell named as it was played, or the tag it gained.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub named: Option<String>,
	/// A card in hand whose cost to play is not its printed one now: its Energy and its
	/// Power. Filled by `GameView::with_costs` only: a search builds views by the thousand
	/// and reads no cost in them.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cost: Option<(u32, Vec<crate::cards::Power>)>,
}

fn is_zero_i32(value: &i32) -> bool {
	*value == 0
}

fn is_zero(value: &u32) -> bool {
	*value == 0
}

/// A chain item as seen by everyone (the chain is public).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainItemView {
	pub id: ObjectId,
	pub card: CardId,
	pub controller: PlayerId,
	pub target: Option<ObjectId>,
	/// The targets chosen after the first, those of each Repeat too, in order.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub later: Vec<ObjectId>,
	/// True for a triggered ability (`id` is its source, not a card on the chain).
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub ability: bool,
}

impl ChainItemView {
	/// Every target chosen, in order, each once.
	pub fn targets(&self) -> Vec<ObjectId> {
		let mut targets: Vec<ObjectId> = Vec::new();
		for target in self.target.iter().chain(&self.later) {
			if !targets.contains(target) {
				targets.push(*target);
			}
		}
		targets
	}
}

/// A zone as seen by a viewer: the count is public, `cards` lists only what the viewer may see.
/// Not yet (docs/TODO.md, "How the bots see the other player"): per-viewer ids re-randomized on entering
/// hidden zones, so ids can't be tracked through shuffles; until then hidden cards expose no
/// id at all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneView {
	pub count: usize,
	pub cards: Vec<CardView>,
}

impl ZoneView {
	pub fn is_empty(&self) -> bool {
		self.count == 0
	}
}

/// A player as seen by a viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
	pub points: u32,
	pub conceded: bool,
	pub legend: ZoneView,
	pub champion_zone: ZoneView,
	pub base: ZoneView,
	pub hand: ZoneView,
	pub main_deck: ZoneView,
	pub rune_deck: ZoneView,
	pub trash: ZoneView,
	pub banishment: ZoneView,
	pub rune_pool: RunePool,
	/// Experience (public).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub xp: u32,
	/// Cards played this turn (public; Legion).
	#[serde(default, skip_serializing_if = "is_zero")]
	pub played_this_turn: u32,
}

/// A battlefield as seen by a viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattlefieldView {
	pub card: CardId,
	pub controller: Option<PlayerId>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub contested_by: Option<PlayerId>,
	pub units: ZoneView,
	/// The Facedown Zone: its count is public, the card only for its owner.
	#[serde(default)]
	pub facedown: ZoneView,
}

/// The redacted game as seen by a viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameView {
	pub viewer: Viewer,
	pub turn: u32,
	pub turn_player: PlayerId,
	pub phase: Phase,
	pub victory_score: u32,
	pub turn_order: Vec<PlayerId>,
	/// Keyed by `"P1"`, `"P2"`... for readable paths in scenarios and agents.
	pub players: BTreeMap<String, PlayerView>,
	pub battlefields: Vec<BattlefieldView>,
	/// The chain, oldest first (empty = Open state).
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub chain: Vec<ChainItemView>,
	/// Who holds priority while the chain is non-empty.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub priority: Option<PlayerId>,
	/// The ongoing showdown (and combat), if any.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub showdown: Option<Showdown>,
	/// Decisions are public (who must act and what kind), never the hidden options.
	pub pending: Pending<Decision>,
	pub winner: Option<PlayerId>,
}

impl GameView {
	/// Any card the viewer can see, wherever it is.
	pub fn find(&self, id: ObjectId) -> Option<&CardView> {
		let zones = self.players.values().flat_map(|player| {
			[
				&player.hand,
				&player.base,
				&player.legend,
				&player.champion_zone,
				&player.main_deck,
				&player.trash,
				&player.banishment,
				&player.rune_deck,
			]
		});
		let fields = self
			.battlefields
			.iter()
			.flat_map(|field| [&field.units, &field.facedown]);
		zones
			.chain(fields)
			.flat_map(|zone| zone.cards.iter())
			.find(|card| card.id == id)
	}

	/// The view with the changed costs of the cards in `player`'s hand (`CardView::cost`,
	/// `timing::cost_now`), for a host that shows them to that player.
	#[must_use]
	pub fn with_costs(mut self, pool: &CardPool, state: &GameState, player: PlayerId) -> Self {
		if let Some(seat) = self.players.get_mut(&player.to_string()) {
			for card in &mut seat.hand.cards {
				card.cost = crate::timing::cost_now(pool, state, card.id)
					.map(|(energy, power, _)| (energy, power));
			}
		}
		self
	}
}

fn zone_view(pool: &CardPool, state: &GameState, zone: Zone, viewer: Viewer) -> ZoneView {
	let ids = state.zone_list(zone).map(Vec::as_slice).unwrap_or(&[]);
	let cards = ids
		.iter()
		.map(|id| state.object(*id))
		.filter(|object| can_see(viewer, object))
		.map(|object| {
			let might = crate::timing::is_unit(pool, state, object.id)
				.then(|| crate::timing::might(pool, state, object.id));
			CardView {
				id: object.id,
				card: object.card.clone(),
				controller: object.controller,
				exhausted: object.exhausted,
				damage: object.damage,
				might,
				stunned: object.stunned,
				might_bonus: object.might_bonus,
				empowered: object.empowered,
				buffed: object.buffed,
				turn_keywords: object
					.turn_keywords
					.iter()
					.chain(&object.combat_keywords)
					.cloned()
					.collect(),
				keywords: object.keywords.clone(),
				turn_prohibitions: object
					.turn_grant
					.prohibitions
					.iter()
					.map(|prohibition| prohibition.cant)
					.collect(),
				attached_to: object.attached_to.filter(|_| object.zone.is_board()),
				copy_of: crate::timing::copied_card(state, object.id),
				named: object.named_tag.clone(),
				cost: None,
			}
		})
		.collect();
	ZoneView {
		count: ids.len(),
		cards,
	}
}

pub(crate) fn build(
	pool: &CardPool,
	state: &GameState,
	pending: &Pending<Decision>,
	viewer: Viewer,
) -> GameView {
	let players = state
		.players
		.iter()
		.map(|player| {
			let id = player.id;
			let view = PlayerView {
				points: player.points,
				xp: player.xp,
				played_this_turn: player.this_turn.played.len() as u32,
				conceded: player.conceded,
				legend: zone_view(pool, state, Zone::LegendZone(id), viewer),
				champion_zone: zone_view(pool, state, Zone::ChampionZone(id), viewer),
				base: zone_view(pool, state, Zone::Base(id), viewer),
				hand: zone_view(pool, state, Zone::Hand(id), viewer),
				main_deck: zone_view(pool, state, Zone::MainDeck(id), viewer),
				// Open question (core rules ambiguity): rune deck count is treated as public.
				rune_deck: zone_view(pool, state, Zone::RuneDeck(id), viewer),
				trash: zone_view(pool, state, Zone::Trash(id), viewer),
				banishment: zone_view(pool, state, Zone::Banishment(id), viewer),
				rune_pool: player.rune_pool.clone(),
			};
			(id.to_string(), view)
		})
		.collect();
	let battlefields = state
		.battlefields
		.iter()
		.enumerate()
		.map(|(index, battlefield)| BattlefieldView {
			card: state.object(battlefield.object).card.clone(),
			controller: battlefield.controller,
			contested_by: battlefield.contested_by,
			units: zone_view(pool, state, Zone::Battlefield(index as u8), viewer),
			facedown: zone_view(pool, state, Zone::Facedown(index as u8), viewer),
		})
		.collect();
	GameView {
		viewer,
		turn: state.turn.number,
		turn_player: state.turn.player,
		phase: state.turn.phase,
		victory_score: state.victory_score,
		turn_order: state.turn_order.clone(),
		players,
		battlefields,
		chain: state
			.chain
			.iter()
			.map(|item| ChainItemView {
				id: item.card,
				card: state.object(item.card).card.clone(),
				controller: item.controller,
				target: item.target,
				later: item
					.later_targets
					.iter()
					.chain(item.repeats.iter().flat_map(|repeat| &repeat.targets))
					.flatten()
					.copied()
					.collect(),
				ability: item.ability.is_some(),
			})
			.collect(),
		priority: state.priority,
		showdown: state.showdown.clone(),
		pending: redact_pending(state, pending, viewer),
		winner: state.winner,
	}
}

/// The id shown in place of a hidden card in another player's decision: it names no object.
pub const HIDDEN_OBJECT: ObjectId = ObjectId(u32::MAX);

/// The pending decision as `viewer` may see it: who decides and what kind of question is
/// public, but the deck cards a dig or a Predict looks at are known to the deciding player only
/// (rules: effect.dig, keyword.vision). Others see no dig card and `HIDDEN_OBJECT` for the
/// predicted card.
fn redact_pending(
	state: &GameState,
	pending: &Pending<Decision>,
	viewer: Viewer,
) -> Pending<Decision> {
	let Pending::Awaiting { player, decision } = pending else {
		return pending.clone();
	};
	let sees = match viewer {
		Viewer::Omniscient => true,
		Viewer::Player(viewer) => viewer == *player,
		Viewer::Spectator => false,
	};
	if sees {
		return pending.clone();
	}
	let decision = match decision {
		Decision::Dig { take, may, .. } => Decision::Dig {
			cards: Vec::new(),
			take: *take,
			may: *may,
		},
		Decision::Predict { .. } => Decision::Predict {
			card: HIDDEN_OBJECT,
		},
		// A card played from the top of a deck stays there while it is played: its object is
		// not shown to the others, like a dig's cards.
		Decision::Play {
			card,
			step,
			to,
			targets,
		} if matches!(
			state.object(*card).zone,
			Zone::MainDeck(_) | Zone::RuneDeck(_)
		) =>
		{
			Decision::Play {
				card: HIDDEN_OBJECT,
				step: *step,
				to: *to,
				targets: targets.clone(),
			}
		}
		// The card a "you may" comes from went into a deck while the question waited: it is
		// not pointed at there.
		Decision::UseAbility { source, effect }
			if matches!(
				state.object(*source).zone,
				Zone::MainDeck(_) | Zone::RuneDeck(_)
			) =>
		{
			Decision::UseAbility {
				source: HIDDEN_OBJECT,
				effect: effect.clone(),
			}
		}
		Decision::ChooseMode { source, modes }
			if matches!(
				state.object(*source).zone,
				Zone::MainDeck(_) | Zone::RuneDeck(_)
			) =>
		{
			Decision::ChooseMode {
				source: HIDDEN_OBJECT,
				modes: modes.clone(),
			}
		}
		other => other.clone(),
	};
	Pending::Awaiting {
		player: *player,
		decision,
	}
}

pub(crate) fn redact_event(event: &Event, viewer: Viewer) -> Event {
	match event {
		Event::Drew {
			player,
			object,
			card,
		} => {
			let visible = zone_visible(viewer, Zone::Hand(*player));
			Event::Drew {
				player: *player,
				object: *object,
				card: if visible { card.clone() } else { None },
			}
		}
		Event::Dug {
			player,
			count,
			looked,
			deck,
			revealed,
		} => Event::Dug {
			player: *player,
			count: *count,
			deck: *deck,
			revealed: *revealed,
			looked: if zone_visible(viewer, Zone::Hand(*player)) {
				looked.clone()
			} else {
				Vec::new()
			},
		},
		Event::Recycled {
			player,
			count,
			cards,
			public,
		} => Event::Recycled {
			player: *player,
			count: *count,
			cards: if *public || zone_visible(viewer, Zone::Hand(*player)) {
				cards.clone()
			} else {
				Vec::new()
			},
			public: *public,
		},
		Event::ManualMove {
			by,
			object,
			from,
			to,
			card,
		} => {
			let visible = zone_visible(viewer, *from) || zone_visible(viewer, *to);
			Event::ManualMove {
				by: *by,
				object: *object,
				from: *from,
				to: *to,
				card: if visible { card.clone() } else { None },
			}
		}
		// Every other event names only cards in public zones, or none: shown as it is. Listed
		// one by one, so a new event can't skip this decision.
		Event::GameStarted { .. }
		| Event::Shuffled { .. }
		| Event::BattlefieldSelected { .. }
		| Event::BattlefieldAdded { .. }
		| Event::BattlefieldReplaced { .. }
		| Event::Burned { .. }
		| Event::Mulliganed { .. }
		| Event::TurnStarted { .. }
		| Event::PhaseEntered { .. }
		| Event::ReadiedAll { .. }
		| Event::Channeled { .. }
		| Event::RunePoolsEmptied
		| Event::BurnedOut { .. }
		| Event::PointsGained { .. }
		| Event::UnitsHealed
		| Event::TurnEnded { .. }
		| Event::Conceded { .. }
		| Event::GameWon { .. }
		| Event::Played { .. }
		| Event::Paid { .. }
		| Event::PriorityPassed { .. }
		| Event::Triggered { .. }
		| Event::Activated { .. }
		| Event::Stunned { .. }
		| Event::DamagePrevented { .. }
		| Event::BaseMightSet { .. }
		| Event::Predicted { .. }
		| Event::XpGained { .. }
		| Event::XpSpent { .. }
		| Event::Buffed { .. }
		| Event::BuffGiven { .. }
		| Event::BuffSpent { .. }
		| Event::KeywordsGiven { .. }
		| Event::Promised { .. }
		| Event::NotScored { .. }
		| Event::Weakened { .. }
		| Event::AbilityDeclined { .. }
		| Event::ModeChosen { .. }
		| Event::TriggerSkipped { .. }
		| Event::Resolved { .. }
		| Event::DamageDealt { .. }
		| Event::Readied { .. }
		| Event::Exhausted { .. }
		| Event::MoveStopped { .. }
		| Event::BecameUnit { .. }
		| Event::DeathReplaced { .. }
		| Event::Healed { .. }
		| Event::Shielded { .. }
		| Event::Empowered { .. }
		| Event::Disempowered { .. }
		| Event::BecameCopy { .. }
		| Event::ControlTaken { .. }
		| Event::Equipped { .. }
		| Event::Detached { .. }
		| Event::Hid { .. }
		| Event::FacedownTrashed { .. }
		| Event::RuneRecycled { .. }
		| Event::RuneReturned { .. }
		| Event::PaidUnless { .. }
		| Event::PaidPower { .. }
		| Event::UnitKilled { .. }
		| Event::DestinationChosen { .. }
		| Event::Countered { .. }
		| Event::SpellTaken { .. }
		| Event::Rechosen { .. }
		| Event::MightsSwapped { .. }
		| Event::Moved { .. }
		| Event::Recalled { .. }
		| Event::TokenPlayed { .. }
		| Event::LegendAdded { .. }
		| Event::LegendLeft { .. }
		| Event::Added { .. }
		| Event::Discarded { .. }
		| Event::ReturnedToHand { .. }
		| Event::Put { .. }
		| Event::PutFromHand { .. }
		| Event::Contested { .. }
		| Event::ShowdownStarted { .. }
		| Event::FocusPassed { .. }
		| Event::CombatStarted { .. }
		| Event::DamageAssigned { .. }
		| Event::ShowdownEnded { .. }
		| Event::ControlChanged { .. }
		| Event::Conquered { .. }
		| Event::FinalPointDenied { .. }
		| Event::ScoreReplaced { .. }
		| Event::ManualEdit { .. }
		| Event::Revealed { .. } => event.clone(),
	}
}
